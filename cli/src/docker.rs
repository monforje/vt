use crate::errors::*;
use crate::slots;
use anyhow::{bail, Context, Result};
use std::io::{IsTerminal, Read};
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

const DOCKERFILE: &str = include_str!("../docker/Dockerfile");
const CAPTURE: &str = include_str!("../docker/capture.cts");
const SERVER: &str = include_str!("../docker/server.cts");
const CLIENT: &str = include_str!("../docker/client.cts");
const PW_DEFAULT: &str = include_str!("../docker/playwright.default.cjs");
const INSPECT: &str = include_str!("../docker/inspect.cts");
const IDLE_WRAP: &str = include_str!("../../mcp/idle-wrap.cjs");

/// Репозиторий образа. VT_REPO позволяет вести разработку vt рядом с рабочей версией, не трогая её образ и сервер.
pub fn repo() -> String { std::env::var("VT_REPO").unwrap_or_else(|_| "vibe-harness/vt".into()) }

pub fn hash() -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for part in [DOCKERFILE, CAPTURE, SERVER, CLIENT, PW_DEFAULT, INSPECT, IDLE_WRAP] {
        for b in part.bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
    }
    format!("{h:016x}")[..12].to_string()
}

pub fn tag() -> String { format!("{}:{}", repo(), hash()) }
pub fn latest() -> String { format!("{}:latest", repo()) }

pub fn home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/tmp".into()))
}

/// Каталог chrome-headless-shell по умолчанию. Тот же путь зашит в `.mcp.json` плагина.
pub fn chrome_home() -> PathBuf {
    home().join(".cache/vibe-harness/chrome-headless-shell")
}

fn has_bin(dir: &std::path::Path) -> bool {
    dir.join("chrome-headless-shell").exists()
}

/// Порядок: $VT_CHROME_DIR → ~/.cache/vibe-harness/chrome-headless-shell → PATH.
pub fn chrome_dir() -> Result<(PathBuf, &'static str)> {
    if let Ok(v) = std::env::var("VT_CHROME_DIR") {
        let p = PathBuf::from(v);
        if has_bin(&p) {
            return Ok((p, "VT_CHROME_DIR"));
        }
        return Err(infra(format!("VT_CHROME_DIR={} не содержит chrome-headless-shell", p.display())));
    }
    if has_bin(&chrome_home()) {
        return Ok((chrome_home(), "cache"));
    }
    if let Some(path) = std::env::var_os("PATH") {
        for d in std::env::split_paths(&path) {
            let bin = d.join("chrome-headless-shell");
            if bin.exists() {
                if let Some(parent) = std::fs::canonicalize(&bin)?.parent() {
                    return Ok((parent.to_path_buf(), "PATH"));
                }
            }
        }
    }
    Err(infra("chrome-headless-shell не найден: выполните `vt chrome install` (или `vt chrome use <dir>`, или задайте VT_CHROME_DIR)"))
}

fn docker() -> Command {
    Command::new("docker")
}

// ── прерывание и тайм-ауты ───────────────────────────────────────────────────────────────────────────────
static INTERRUPTED: AtomicBool = AtomicBool::new(false);
static SIGNALS: AtomicU32 = AtomicU32::new(0);

pub fn interrupted() -> bool { INTERRUPTED.load(Ordering::SeqCst) }

/// Ctrl-C / SIGTERM: все ожидающие циклы видят флаг и убивают свой контейнер; второй сигнал — немедленный выход.
pub fn install_signal_handler() {
    let _ = ctrlc::set_handler(|| {
        INTERRUPTED.store(true, Ordering::SeqCst);
        if SIGNALS.fetch_add(1, Ordering::SeqCst) >= 1 {
            std::process::exit(130);
        }
    });
}

pub struct Out {
    pub code: Option<i32>,
    pub stdout: Vec<u8>,
    pub timed_out: bool,
}

fn kill_container(name: &str) {
    let _ = docker().args(["kill", name]).stdout(Stdio::null()).stderr(Stdio::null()).status();
}

/// Запуск дочернего процесса с тайм-аутом и реакцией на Ctrl-C. По тайм-ауту/прерыванию убивает контейнер `name`.
pub fn exec(mut c: Command, name: Option<&str>, timeout: Duration, pipe_stdout: bool) -> Result<Out> {
    if pipe_stdout { c.stdout(Stdio::piped()); }
    let mut child: Child = c.spawn().map_err(|e| infra(format!("не удалось запустить docker: {e}")))?;
    let reader = child.stdout.take().map(|mut s| std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = s.read_to_end(&mut buf);
        buf
    }));
    let start = Instant::now();
    let mut timed_out = false;
    let status = loop {
        if let Some(st) = child.try_wait()? { break Some(st); }
        let stop = interrupted();
        if stop || start.elapsed() > timeout {
            timed_out = !stop;
            if let Some(n) = name { kill_container(n); }
            let _ = child.kill();
            let _ = child.wait();
            if stop { return Err(err(130, "прервано (Ctrl-C/SIGTERM), контейнер остановлен")); }
            break None;
        }
        std::thread::sleep(Duration::from_millis(40));
    };
    let stdout = reader.map(|h| h.join().unwrap_or_default()).unwrap_or_default();
    Ok(Out { code: status.and_then(|s| s.code()), stdout, timed_out })
}

/// Контейнеры vt-job-*, чей клиент (процесс vt) умер, — убиваем. Страховка на случай SIGKILL клиента.
/// PID-namespace процесса: сироту можно опознать по /proc/<pid> только в своём namespace
/// (агенты в разных песочницах не видят процессы друг друга и не должны убивать чужие задания).
pub fn pidns() -> String {
    std::fs::read_link("/proc/self/ns/pid").map(|p| p.display().to_string().replace(['[', ']', ':'], "")).unwrap_or_default()
}

/// Имена контейнеров vt-job-*, чей клиент (процесс vt в нашем PID-namespace) завершился.
pub fn orphans() -> Vec<(String, String)> {
    let Ok(o) = docker().args(["ps", "--filter", "label=vt.owner", "--format", "{{.Names}} {{.Label \"vt.owner\"}} {{.Label \"vt.pidns\"}}"]).stderr(Stdio::null()).output() else { return vec![] };
    let me = pidns();
    String::from_utf8_lossy(&o.stdout).lines().filter_map(|l| {
        let mut it = l.split_whitespace();
        let (n, p, ns) = (it.next()?, it.next()?, it.next().unwrap_or(""));
        // чужой namespace (или старая версия без метки) — не наш, судить не можем: его добьёт пульс
        (ns == me && !std::path::Path::new(&format!("/proc/{p}")).exists()).then(|| (n.to_string(), p.to_string()))
    }).collect()
}

/// Контейнеры vt-job-*, чей клиент умер, — убиваем. Страховка на случай SIGKILL клиента (основная — пульс).
pub fn reap_orphans() {
    for (name, pid) in orphans() {
        eprintln!("vt: убиваю осиротевший контейнер {name} (клиент {pid} завершился)");
        kill_container(&name);
    }
}

// ── образ ─────────────────────────────────────────────────────────────────────────────────────────────────
pub fn image_exists(tag: &str) -> bool {
    docker().args(["image", "inspect", tag]).stdout(Stdio::null()).stderr(Stdio::null())
        .status().map(|s| s.success()).unwrap_or(false)
}

fn build_inner() -> Result<()> {
    let dir = std::env::temp_dir().join(format!("vt-build-{}-{}", hash(), std::process::id()));
    std::fs::create_dir_all(dir.join("lib"))?;
    std::fs::write(dir.join("Dockerfile"), DOCKERFILE)?;
    std::fs::write(dir.join("lib/capture.cts"), CAPTURE)?;
    std::fs::write(dir.join("lib/server.cts"), SERVER)?;
    std::fs::write(dir.join("lib/client.cts"), CLIENT)?;
    std::fs::write(dir.join("lib/playwright.default.cjs"), PW_DEFAULT)?;
    std::fs::write(dir.join("lib/inspect.cts"), INSPECT)?;
    std::fs::write(dir.join("lib/idle-wrap.cjs"), IDLE_WRAP)?;
    let mut c = docker();
    c.args(["build", "--progress=plain", "-t", &tag(), "-t", &latest()]).arg(&dir);
    c.stdout(Stdio::null());
    let out = exec(c, None, Duration::from_secs(1800), false);
    let _ = std::fs::remove_dir_all(&dir);
    match out?.code {
        Some(0) => Ok(()),
        _ => Err(infra("docker build завершился с ошибкой")),
    }
}

/// Сборка образа под блокировкой: два параллельных первых запуска не собирают образ дважды.
pub fn build() -> Result<()> {
    let dir = home().join(".cache/vibe-harness/vt");
    std::fs::create_dir_all(&dir)?;
    let lock = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(dir.join("build.lock"))?;
    lock.lock().context("не могу взять build.lock")?;
    if image_exists(&tag()) { return Ok(()); }
    build_inner()
}

pub fn ensure_image() -> Result<()> {
    if !image_exists(&tag()) {
        let up = docker().args(["info", "--format", "{{.ServerVersion}}"]).stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false);
        if !up { return Err(infra("docker недоступен: демон не запущен или у пользователя нет прав на сокет (vt doctor)")); }
        eprintln!("vt: образ {} не найден, собираю (первый запуск, несколько минут)…", tag());
        build()?;
    }
    Ok(())
}

/// Параметры запуска контейнера.
#[derive(Default)]
pub struct Spec {
    pub interactive: bool,
    pub no_chrome: bool,
    pub mounts: Vec<String>,
    /// Имена переменных окружения, пробрасываемых в контейнер (`-e NAME`: значение не попадает в argv)
    pub env: Vec<String>,
    pub args: Vec<String>,
    /// Потолок времени задания; по нему контейнер убивается
    pub timeout: Option<Duration>,
}

fn limits() -> Vec<String> {
    let mem = std::env::var("VT_MEMORY").unwrap_or_else(|_| "3g".into());
    let cpus = std::env::var("VT_CPUS").unwrap_or_else(|_| "4".into());
    vec!["--memory".into(), mem.clone(), "--memory-swap".into(), mem, "--cpus".into(), cpus, "--pids-limit".into(), "1024".into()]
}

pub fn job_timeout_default() -> Duration { Duration::from_secs(slots::env_num("VT_JOB_TIMEOUT", 180)) }

impl Spec {
    pub fn cmd(args: &[&str]) -> Self {
        Spec { args: args.iter().map(|s| s.to_string()).collect(), ..Default::default() }
    }
    fn docker_args(&self, tty: bool, name: &str) -> Result<Vec<String>> {
        let meta = std::fs::metadata("/proc/self")?;
        let mut a: Vec<String> = vec!["run".into(), "--rm".into(), "--init".into(), "--name".into(), name.into(),
            "--label".into(), format!("vt.owner={}", std::process::id()),
            "--label".into(), format!("vt.pidns={}", pidns()),
            "--label".into(), format!("vt.cwd={}", crate::util::cwd().display())];
        if self.interactive {
            a.push("-i".into());
        } else if tty && std::io::stdin().is_terminal() && std::io::stdout().is_terminal() {
            a.push("-t".into());
        }
        a.extend(["--network", "host", "--shm-size=1g"].map(String::from));
        a.extend(limits());
        a.extend(["--user".into(), format!("{}:{}", meta.uid(), meta.gid())]);
        a.extend(["-v".into(), format!("{}:/work", crate::util::cwd().display()), "-w".into(), "/work".into()]);
        if !self.no_chrome {
            let (dir, _) = chrome_dir()?;
            a.extend(["-v".into(), format!("{}:/opt/chrome:ro", dir.display())]);
        }
        for m in &self.mounts {
            a.extend(["-v".into(), m.clone()]);
        }
        for n in &self.env {
            a.extend(["-e".into(), n.clone()]);
        }
        if std::env::var_os("BASE_URL").is_some() {
            a.extend(["-e".into(), "BASE_URL".into()]);
        }
        if let Some(t) = self.timeout {
            a.extend(["-e".into(), format!("VT_JOB_TIMEOUT_MS={}", t.as_millis())]);
        }
        a.push(tag());
        a.extend(self.args.iter().cloned());
        Ok(a)
    }

    fn prepare(&self) -> Result<Option<slots::Slot>> {
        ensure_image()?;
        if self.no_chrome { return Ok(None); }
        reap_orphans();
        Ok(Some(slots::acquire()?))
    }

    fn launch(&self, tty: bool, pipe: bool) -> Result<Out> {
        let _slot = self.prepare()?;
        let name = format!("vt-job-{}-{:x}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0));
        let mut c = docker();
        c.args(self.docker_args(tty, &name)?);
        let t = self.timeout.unwrap_or_else(|| Duration::from_secs(slots::env_num("VT_RUN_TIMEOUT", 1800)));
        exec(c, Some(&name), t, pipe)
    }

    /// Запуск с унаследованным stdio. Возвращает код выхода.
    pub fn run(&self) -> Result<i32> {
        let o = self.launch(true, false)?;
        if o.timed_out { return Err(infra("тайм-аут задания, контейнер остановлен")); }
        Ok(o.code.unwrap_or(1))
    }
}

// ── vt serve: долгоживущий контейнер с запущенным браузером ──────────────────────────────────────────────
pub fn server_name() -> String {
    match std::env::var("VT_REPO") {
        Ok(r) if r != "vibe-harness/vt" => format!("vt-server-{}", r.replace(|c: char| !c.is_ascii_alphanumeric(), "-")),
        _ => "vt-server".into(),
    }
}
pub fn serve_port() -> u16 { slots::env_num("VT_PORT", 9333) as u16 }

/// Каталог, который смонтирован в сервер по тому же пути (задания работают только внутри него).
fn serve_root() -> PathBuf { home() }

fn serve_ps(extra: &[&str]) -> bool {
    let mut c = docker();
    c.args(["ps", "-q", "--filter", &format!("name=^{}$", server_name())]);
    c.args(extra);
    matches!(c.output(), Ok(o) if o.status.success() && !o.stdout.is_empty())
}

pub fn serve_running() -> bool { serve_ps(&["--filter", &format!("label=vt.hash={}", hash())]) }
pub fn serve_exists_any() -> bool { serve_ps(&[]) }

pub fn serve_stop() {
    let _ = docker().args(["rm", "-f", &server_name()]).stdout(Stdio::null()).stderr(Stdio::null()).status();
}

pub fn serve_status() -> Option<String> {
    let o = docker().args(["exec", &server_name(), "node", "-e",
        &format!("fetch('http://127.0.0.1:{}/status').then(r=>r.text()).then(console.log).catch(()=>process.exit(1))", serve_port())]).output().ok()?;
    if o.status.success() { Some(String::from_utf8_lossy(&o.stdout).trim().to_string()) } else { None }
}

pub fn serve_start() -> Result<()> {
    ensure_image()?;
    let (chrome, _) = chrome_dir()?;
    serve_stop();
    let meta = std::fs::metadata("/proc/self")?;
    let root = serve_root();
    let mem = std::env::var("VT_SERVE_MEMORY").unwrap_or_else(|_| "4g".into());
    let cpus = std::env::var("VT_CPUS").unwrap_or_else(|_| "4".into());
    let st = docker()
        .args(["run", "-d", "--init", "--rm", "--name", &server_name(), "--label", &format!("vt.hash={}", hash()), "--label", "vt.role=serve",
            "--label", &format!("vt.owner-cwd={}", crate::util::cwd().display()),
            "--network", "host", "--shm-size=1g", "--memory", &mem, "--memory-swap", &mem, "--cpus", &cpus, "--pids-limit", "2048",
            "-e", &format!("VT_PORT={}", serve_port()),
            "-e", &format!("VT_IDLE_MIN={}", slots::env_num("VT_IDLE_MIN", 30)),
            "-e", &format!("VT_RECYCLE_JOBS={}", slots::env_num("VT_RECYCLE_JOBS", 50)),
            "--user", &format!("{}:{}", meta.uid(), meta.gid()),
            "-v", &format!("{}:{}", root.display(), root.display()),
            "-v", &format!("{}:/opt/chrome:ro", chrome.display()), &tag(),
            "node", "/usr/local/lib/vt/server.cts"])
        .stdout(Stdio::null()).status().context("не удалось запустить docker")?;
    if !st.success() { return Err(infra("не удалось запустить vt-server")); }
    for _ in 0..50 {
        let logs = docker().args(["logs", &server_name()]).output()?;
        if String::from_utf8_lossy(&logs.stdout).contains("ready") { return Ok(()); }
        std::thread::sleep(Duration::from_millis(200));
    }
    bail!("vt-server не стал готов за 10 с (docker logs {})", server_name())
}

/// Пульс клиента: пока vt жив, файл `alive` обновляется раз в секунду. Контейнер (и клиент serve) выходят, если пульс пропал —
/// так SIGKILL клиента не оставляет работающих контейнеров.
pub struct Heartbeat { stop: std::sync::Arc<AtomicBool>, path: String }
impl Heartbeat {
    pub fn start(path: &str) -> Heartbeat {
        let stop = std::sync::Arc::new(AtomicBool::new(false));
        let (s, p) = (stop.clone(), path.to_string());
        let _ = std::fs::write(&p, "1");
        std::thread::spawn(move || { while !s.load(Ordering::SeqCst) { let _ = std::fs::write(&p, "1"); std::thread::sleep(Duration::from_millis(1000)); } });
        Heartbeat { stop, path: path.to_string() }
    }
}
impl Drop for Heartbeat {
    fn drop(&mut self) { self.stop.store(true, Ordering::SeqCst); let _ = std::fs::remove_file(&self.path); }
}

/// Результат задания capture.
pub struct JobOut {
    pub out: Out,
    pub mode: &'static str,
}

impl Spec {
    /// Задание capture: через vt-server (быстро, браузер уже запущен), если он запущен и cwd внутри $HOME; иначе — холодный `docker run`.
    /// Слот семафора берётся на оба режима. Любой путь внутри задания — относительно cwd (проверяется до вызова).
    pub fn capture_job(spec_json: &str, env_names: &[String], timeout: Duration, alive: &str) -> Result<JobOut> {
        let cwd = crate::util::cwd();
        ensure_image()?;
        let _slot = slots::acquire()?;
        reap_orphans();
        let _hb = Heartbeat::start(alive);
        if std::env::var_os("VT_NO_SERVE").is_none() && cwd.starts_with(serve_root()) {
            if serve_running() {
                let mut c = docker();
                c.args(["exec", "-i", "-w", &cwd.display().to_string(), "-e", &format!("VT_PORT={}", serve_port())]);
                for n in env_names { c.args(["-e", n]); }
                c.args([&server_name(), "node", "/usr/local/lib/vt/client.cts", spec_json, &cwd.display().to_string()]);
                c.args(env_names);
                // запас над тайм-аутом задания: сервер сам прервёт задание и ответит
                let out = exec(c, None, timeout + Duration::from_secs(20), true)?;
                if out.code != Some(97) { return Ok(JobOut { out, mode: "serve" }); }
                eprintln!("vt: сервер недоступен, запускаю холодно");
            } else if serve_exists_any() {
                eprintln!("vt: {} собран из старой версии vt — останавливаю его (запустите `vt serve start` заново)", server_name());
                serve_stop();
            }
        }
        let mut sp = Spec::cmd(&["node", "/usr/local/lib/vt/capture.cts", spec_json]);
        sp.env = env_names.to_vec();
        sp.timeout = Some(timeout);
        let name = format!("vt-job-{}-{:x}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0));
        let mut c = docker();
        c.args(sp.docker_args(false, &name)?);
        let out = exec(c, Some(&name), timeout + Duration::from_secs(10), true)?;
        Ok(JobOut { out, mode: "cold" })
    }
}

/// Запустить chrome-devtools MCP-сервер поверх stdio в Docker-контейнере (с idle-wrap).
pub fn mcp() -> Result<i32> {
    ensure_image()?;
    let (chrome, _) = chrome_dir()?;
    let meta = std::fs::metadata("/proc/self")?;
    let mem = std::env::var("VT_MCP_MEMORY").unwrap_or_else(|_| "2g".into());
    let cpus = std::env::var("VT_MCP_CPUS").unwrap_or_else(|_| "2".into());
    let mut c = docker();
    c.args([
        "run", "-i", "--rm", "--init", "--network", "host", "--shm-size=1g",
        "--memory", &mem, "--memory-swap", &mem, "--cpus", &cpus, "--pids-limit", "1024",
        "--label", "vt.role=mcp",
        "--label", &format!("vt.owner={}", std::process::id()),
        "--user", &format!("{}:{}", meta.uid(), meta.gid()),
        "-v", &format!("{}:/opt/chrome:ro", chrome.display()),
        "--entrypoint", "node",
        &tag(),
        "/usr/local/lib/vt/idle-wrap.cjs",
        "--executablePath", "/opt/chrome/chrome-headless-shell",
        "--headless", "--isolated", "--chromeArg=--no-sandbox",
        "--acceptInsecureCerts", "--no-usage-statistics", "--no-performance-crux",
    ]);
    let st = c.status().context("не удалось запустить docker для MCP")?;
    Ok(st.code().unwrap_or(1))
}
