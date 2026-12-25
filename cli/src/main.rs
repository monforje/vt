// std::print! и std::println! паникуют, когда получатель закрыл канал.
macro_rules! out {
    ($($arg:tt)*) => { $crate::util::write_stdout(format_args!($($arg)*)) };
}
macro_rules! outln {
    ($($arg:tt)*) => { out!("{}\n", format_args!($($arg)*)) };
}

mod auth;
mod cap;
mod config;
mod docker;
mod errors;
mod flow;
mod img;
mod lh;
mod ops;
mod platform;
mod run;
mod scenario;
mod schema;
mod setup;
mod slots;
mod util;

use anyhow::{bail, Context, Result};
use errors::*;
use clap::{Args, Parser, Subcommand};
use docker::Spec;
use serde_json::json;
use util::*;

#[derive(Parser)]
#[command(name = "vt", version, about = "Visual testing: Playwright, Lighthouse, k6 в Docker + скриншоты/сетки/дифф для AI-агентов")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Проверить docker, образ и Chrome
    Doctor { #[arg(long)] json: bool },
    /// Установить skill vt для AI-агентов (Claude, Antigravity, Codex, Cursor, OpenCode) и показать MCP-конфиг
    Setup(setup::SetupArgs),
    /// Запустить chrome-devtools MCP-сервер (stdio) в Docker
    Mcp(docker::McpArgs),
    /// Собрать Docker-образ (обычно не нужно: собирается при первом запуске)
    Build,
    /// Управление chrome-headless-shell
    Chrome { #[command(subcommand)] cmd: ChromeCmd },
    /// Держать браузер запущенным: start | stop | status. Команды shot/grid/snap/check/flow/guide станут быстрее (без холодного старта)
    Serve { #[command(subcommand)] cmd: ServeCmd },
    /// Сохранённые вкладки в vt serve для пошагового продолжения flow
    Session { #[command(subcommand)] cmd: flow::SessionCmd },
    /// Результат последнего прогона
    Last(ops::Inspect),
    /// Результат по ID или пути к каталогу прогона
    Inspect { id: String, #[command(flatten)] options: ops::Inspect },
    /// Последние прогоны проекта
    Runs { #[arg(long)] group: Option<String>, #[arg(long, default_value_t = 10)] limit: usize, #[arg(long)] json: bool },
    /// Playwright CLI целиком (test, codegen, screenshot, pdf, show-trace…)
    #[command(trailing_var_arg = true, allow_hyphen_values = true)]
    Pw { args: Vec<String> },
    /// Lighthouse: сводка + скриншот (--raw для «сырого» вывода, --min N для порога)
    #[command(trailing_var_arg = true, allow_hyphen_values = true)]
    Lh { args: Vec<String> },
    /// k6 (включая browser-модуль)
    #[command(trailing_var_arg = true, allow_hyphen_values = true)]
    K6 { args: Vec<String> },
    /// Выполнить произвольную команду в образе
    #[command(trailing_var_arg = true, allow_hyphen_values = true)]
    Run { args: Vec<String> },
    /// Скриншот страницы или элемента
    Shot(cap::ShotArgs),
    /// Сетка скриншотов: страницы × вьюпорты в одной картинке
    Grid(cap::GridArgs),
    /// Текстовый снимок страницы (a11y-дерево или компактный DOM)
    Snap(cap::SnapArgs),
    /// Визуальная регрессия: снимок против эталона
    Check(cap::CheckArgs),
    /// Сценарий из YAML/JSON: goto, fill, click, wait_for, shot… (с сохранением авторизации)
    Flow(flow::FlowArgs),
    /// Руководство (PDF/HTML) по сценарию: скриншоты с подсветкой и подписями
    Guide(flow::GuideArgs),
    /// Войти по профилю из vt.yaml (auth.<профиль>.login) и сохранить сессию
    Login { profile: String, #[arg(long)] json: bool },
    /// Эвристики вёрстки: переполнение, обрезка, перекрытия, одинаковые имена, контраст (exit 1 при нарушениях)
    Lint(cap::LintArgs),
    /// Доступность через axe-core (exit 1 при нарушениях serious+)
    A11y(cap::InspectArgs),
    /// Схема: manifest (vt/1) | flow | config; --ts — TS-типы сценария
    Schema { #[arg(default_value = "manifest")] what: String, #[arg(long)] ts: bool },
    /// Проверить сценарий / vt.yaml / manifest.json до запуска (--strict: предупреждения = ошибки)
    Validate { file: String, #[arg(long)] strict: bool, #[arg(long = "var")] vars: Vec<String>, #[arg(long)] json: bool },
    /// Сравнить два прогона: кадры по имени, сеть, консоль (id из .vt/runs, путь или latest)
    DiffRun { a: String, b: String, #[arg(long, default_value_t = 8)] tol: u8, #[arg(long, default_value_t = 0.1)] max_diff: f64, #[arg(long)] json: bool },
    /// Уборка: старые прогоны .vt/runs, осиротевшие контейнеры, (--images) старые образы
    Gc { #[arg(long)] keep: Option<usize>, #[arg(long, conflicts_with = "images")] group: Option<String>, #[arg(long)] older: Option<String>, #[arg(long)] dry_run: bool, #[arg(long)] images: bool, #[arg(long)] json: bool },
    /// Контейнеры vt (задания, serve, MCP), слоты, сироты
    Ps { #[arg(long)] json: bool },
    /// Сравнить две картинки
    Diff(DiffArgs),
    /// Операции над готовыми картинками (без браузера)
    Img { #[command(subcommand)] cmd: ImgCmd },
}

#[derive(Subcommand)]
enum ChromeCmd {
    /// Скачать chrome-headless-shell (Chrome for Testing) в ~/.cache/vibe-harness
    Install { #[arg(long)] version: Option<String> },
    /// Использовать уже установленный каталог (создаёт симлинк в кэше)
    Use { dir: String },
    /// Показать, какой Chrome будет использован
    Path,
}

#[derive(Subcommand)]
enum ServeCmd {
    /// Запустить vt-server (контейнер с браузером; работает для проектов внутри $HOME)
    Start,
    /// Остановить
    Stop,
    /// Состояние
    Status,
}

#[derive(Args)]
struct DiffArgs {
    a: String,
    b: String,
    #[arg(long, default_value_t = 8)] tol: u8,
    /// Допустимая доля изменённых пикселей, %
    #[arg(long, default_value_t = 0.1)] max_diff: f64,
    /// Куда сохранить картинку с подсветкой (по умолчанию .vt/diff/<ts>.png)
    #[arg(short, long)] out: Option<String>,
    #[arg(long)] json: bool,
}

#[derive(Subcommand)]
enum ImgCmd {
    /// Собрать картинки в сетку
    Grid {
        files: Vec<String>,
        #[arg(long, default_value_t = 3)] cols: usize,
        #[arg(long)] cell_width: Option<u32>,
        #[arg(long, default_value_t = 900)] max_cell_height: u32,
        /// Подписи через запятую (по умолчанию имена файлов)
        #[arg(long)] labels: Option<String>,
        #[arg(short, long)] out: Option<String>,
        #[arg(long)] json: bool,
    },
    /// Вырезать несколько областей по YAML/JSON со списком crops (file, out, x, y, w, h)
    Batch { file: String, #[arg(long)] json: bool },
    /// Вырезать прямоугольник
    Crop { file: String, x: u32, y: u32, w: u32, h: u32, #[arg(short, long)] out: Option<String>, #[arg(long)] json: bool },
    /// Уменьшить / сменить формат
    Resize {
        file: String,
        #[arg(long)] max_width: u32,
        #[arg(short, long)] out: Option<String>,
        #[arg(long, default_value_t = 80)] quality: u8,
        #[arg(long)] json: bool,
    },
}

fn passthrough(prog: &str, args: Vec<String>) -> Result<i32> {
    let mut full = vec![prog.to_string()];
    full.extend(args);
    Spec { args: full, ..Default::default() }.run()
}

fn pw(mut args: Vec<String>) -> Result<i32> {
    // `vt pw test` без конфига → конфиг по умолчанию (executablePath уже настроен)
    let has_cfg = args.iter().any(|a| a == "-c" || a.starts_with("--config"))
        || std::fs::read_dir(".").map(|d| d.flatten().any(|e| e.file_name().to_string_lossy().starts_with("playwright.config."))).unwrap_or(false);
    if args.first().map(|s| s == "test") == Some(true) && !has_cfg {
        args.splice(1..1, ["-c".to_string(), "/usr/local/lib/vt/playwright.default.cjs".to_string()]);
    }
    if matches!(args.first().map(String::as_str), Some("screenshot" | "pdf")) && !args.iter().any(|a| a == "--ignore-https-errors") {
        args.insert(1, "--ignore-https-errors".into());
    }
    passthrough("playwright", args)
}

fn out_path(out: &Option<String>, ext: &str) -> String {
    out.clone().unwrap_or_else(|| format!("{}/out/{}.{ext}", vt_base(), ts()))
}

fn img_cmd(cmd: ImgCmd) -> Result<i32> {
    ensure_vt()?;
    match cmd {
        ImgCmd::Grid { files, cols, cell_width, max_cell_height, labels, out, json } => {
            if files.is_empty() { bail!("нужен хотя бы один файл"); }
            let labels: Vec<String> = match labels {
                Some(l) => l.split(',').map(|s| s.trim().to_string()).collect(),
                None => files.iter().map(|f| std::path::Path::new(f).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()).collect(),
            };
            let cells: Vec<_> = files.iter().enumerate().map(|(i, f)| Ok((img::load(f)?, img::Label { main: labels.get(i).cloned().unwrap_or_default(), dim: String::new() }))).collect::<Result<_>>()?;
            let g = img::fit_for_model(&img::grid(&cells, cols, &[cell_width.unwrap_or_else(|| img::auto_cell_width(cols))], max_cell_height));
            let o = out_path(&out, "png");
            img::save(&g, &o, 85)?;
            emit(&json!({"file": abs(&o), "size": format!("{}x{}", g.width(), g.height()), "tokens": est_tokens(g.width(), g.height())}), json);
        }
        ImgCmd::Batch { file, json } => {
            let results = img::batch(&file)?;
            emit(&json!({"ok":true,"crops":results}), json);
        }
        ImgCmd::Crop { file, x, y, w, h, out, json } => {
            let c = img::crop_safe(&img::load(&file)?, x, y, w, h);
            let o = out_path(&out, "png");
            img::save(&c, &o, 85)?;
            emit(&json!({"file": abs(&o), "size": format!("{}x{}", c.width(), c.height()), "tokens": est_tokens(c.width(), c.height())}), json);
        }
        ImgCmd::Resize { file, max_width, out, quality, json } => {
            let r = img::resize_width(&img::load(&file)?, max_width);
            let ext = out.as_deref().and_then(|o| o.rsplit('.').next()).unwrap_or("png").to_string();
            let o = out_path(&out, &ext);
            img::save(&r, &o, quality)?;
            emit(&json!({"file": abs(&o), "size": format!("{}x{}", r.width(), r.height()), "tokens": est_tokens(r.width(), r.height())}), json);
        }
    }
    Ok(0)
}

fn diff_cmd(a: DiffArgs) -> Result<i32> {
    ensure_vt()?;
    let (ia, ib) = (img::load(&a.a)?, img::load(&a.b)?);
    let d = img::diff(&ia, &ib, a.tol);
    let pct = d.ratio * 100.0;
    let pass = pct <= a.max_diff && !d.size_mismatch;
    let mut v = json!({"status": if pass { "pass" } else { "fail" }, "changed_pct": (pct * 1000.0).round() / 1000.0,
        "size_mismatch": d.size_mismatch, "regions_total": d.regions.len()});
    if !d.regions.is_empty() {
        let o = a.out.clone().unwrap_or_else(|| format!("{}/diff/{}.png", vt_base(), ts()));
        img::save(&img::resize_width(&img::overlay(&ib, &d), 1000), &o, 90)?;
        v["diff_image"] = json!(abs(&o));
        v["regions"] = json!(d.regions.iter().take(8).collect::<Vec<_>>());
    }
    emit(&v, a.json);
    Ok(if pass { 0 } else { 1 })
}

fn doctor(json: bool) -> Result<i32> {
    let docker_v = std::process::Command::new("docker").args(["version", "--format", "{{.Server.Version}}"]).output();
    let (docker_ok, docker_ver) = match docker_v {
        Ok(o) if o.status.success() => (true, String::from_utf8_lossy(&o.stdout).trim().to_string()),
        _ => (false, "недоступен (docker не запущен или нет прав)".into()),
    };
    let image_ok = docker_ok && docker::image_exists(&docker::tag());
    let chrome = docker::chrome_dir();
    let (chrome_ok, chrome_info) = match &chrome {
        Ok((d, src)) => {
            let ver = std::fs::read_to_string(d.join("VERSION")).map(|s| s.trim().to_string()).unwrap_or_else(|_| {
                if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
                    std::process::Command::new(d.join("chrome-headless-shell")).arg("--version").output()
                        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
                } else { String::new() }
            });
            (true, json!({"dir": d.display().to_string(), "source": src, "version": ver}))
        }
        Err(e) => (false, json!({"error": e.to_string()})),
    };
    let ok = docker_ok && image_ok && chrome_ok;
    let mut hints = Vec::new();
    if !docker_ok { hints.push("запустите docker и проверьте доступ пользователя".to_string()); }
    if docker_ok && !image_ok { hints.push("образ соберётся при первом запуске или вручную: vt build".into()); }
    if !chrome_ok { hints.push("vt chrome install  (или vt chrome use <dir>)".into()); }
    let cfg = config::get();
    let orphans = if docker_ok { docker::orphans() } else { vec![] };
    if !orphans.is_empty() { hints.push(format!("осиротевшие контейнеры ({}): vt gc уберёт", orphans.len())); }
    if docker_ok && docker::serve_exists_any() && !docker::serve_running() { hints.push("vt-server от старой версии: vt serve start".into()); }
    emit(&json!({"ok": ok, "config": cfg.file.as_ref().map(|p| p.display().to_string()), "slots": slots::count(), "orphans": orphans, "docker": {"ok": docker_ok, "version": docker_ver},
        "image": {"ok": image_ok, "tag": docker::tag()}, "chrome": chrome_info, "hints": hints}), json);
    Ok(if ok { 0 } else { 1 })
}

const CHROME_INSTALL: &str = r#"set -e
v="${VT_VER:-$(curl -fsS https://googlechromelabs.github.io/chrome-for-testing/last-known-good-versions.json | jq -r .channels.Stable.version)}"
echo "chrome-headless-shell $v" >&2
curl -fsSL -o /tmp/c.zip "https://storage.googleapis.com/chrome-for-testing-public/$v/linux64/chrome-headless-shell-linux64.zip"
unzip -q /tmp/c.zip -d /tmp/x
find /out -mindepth 1 -delete
cp -r /tmp/x/chrome-headless-shell-linux64/. /out/
rm -f /out/ABOUT /out/LICENSE.headless_shell /out/rpm.deps
echo "$v" > /out/VERSION"#;

fn chrome(cmd: ChromeCmd) -> Result<i32> {
    match cmd {
        ChromeCmd::Install { version } => {
            let home = docker::chrome_home();
            if home.is_symlink() {
                #[cfg(unix)]
                std::fs::remove_file(&home)?;
                #[cfg(windows)]
                std::fs::remove_dir(&home)?;
            }
            std::fs::create_dir_all(&home)?;
            let mut spec = Spec { no_chrome: true, mounts: vec![(home.clone(), "/out".into())], ..Default::default() };
            spec.args = vec!["env".into(), format!("VT_VER={}", version.unwrap_or_default()), "sh".into(), "-c".into(), CHROME_INSTALL.into()];
            let code = spec.run()?;
            if code == 0 {
                #[cfg(windows)]
                if docker::chrome_pointer().exists() { std::fs::remove_file(docker::chrome_pointer())?; }
                outln!("{}", home.display());
            }
            Ok(code)
        }
        ChromeCmd::Use { dir } => {
            let target = std::fs::canonicalize(&dir).with_context(|| format!("нет каталога {dir}"))?;
            if !target.join("chrome-headless-shell").exists() { bail!("{} не содержит chrome-headless-shell", target.display()); }
            let home = docker::chrome_home();
            std::fs::create_dir_all(home.parent().unwrap())?;
            #[cfg(unix)]
            {
                if home.is_symlink() { std::fs::remove_file(&home)?; } else if home.exists() { bail!("{} уже существует и это не симлинк", home.display()); }
                std::os::unix::fs::symlink(&target, &home)?;
                outln!("{} -> {}", home.display(), target.display());
            }
            #[cfg(windows)]
            {
                let pointer = docker::chrome_pointer();
                std::fs::write(&pointer, platform::docker_path(&target))?;
                outln!("{} -> {}", pointer.display(), target.display());
            }
            Ok(0)
        }
        ChromeCmd::Path => {
            let (d, src) = docker::chrome_dir()?;
            outln!("{} ({src})", d.display());
            Ok(0)
        }
    }
}

fn run() -> Result<i32> {
    let cli = Cli::parse();
    if !matches!(cli.cmd, Cmd::Mcp(_)) { config::load()?; }
    match cli.cmd {
        Cmd::Doctor { json } => doctor(json),
        Cmd::Setup(a) => setup::run(a),
        Cmd::Mcp(a) => docker::mcp(a),
        Cmd::Build => { docker::build()?; outln!("{}", docker::tag()); Ok(0) }
        Cmd::Chrome { cmd } => chrome(cmd),
        Cmd::Serve { cmd } => match cmd {
            ServeCmd::Start => { docker::serve_start()?; outln!("vt-server запущен: команды съёмки идут через него (VT_NO_SERVE=1 — отключить)"); Ok(0) }
            ServeCmd::Stop => { docker::serve_stop(); outln!("vt-server остановлен"); Ok(0) }
            ServeCmd::Status => {
                let r = docker::serve_running();
                outln!("{}", if r { "running" } else if docker::serve_exists_any() { "stale (старая версия vt, перезапустите: vt serve start)" } else { "stopped" });
                if r { if let Some(s) = docker::serve_status() { outln!("{s}"); } }
                Ok(if r { 0 } else { 1 })
            }
        },
        Cmd::Session { cmd } => flow::session(cmd),
        Cmd::Last(a) => ops::inspect("latest", a),
        Cmd::Inspect { id, options } => ops::inspect(&id, options),
        Cmd::Runs { group, limit, json } => ops::runs(group, limit, json),
        Cmd::Pw { args } => pw(args),
        Cmd::Lh { args } => lh::run(args),
        Cmd::K6 { args } => passthrough("k6", args),
        Cmd::Run { args } => {
            if args.is_empty() { bail!("usage: vt run <команда…>"); }
            Spec { args, ..Default::default() }.run()
        }
        Cmd::Shot(a) => cap::shot(a),
        Cmd::Grid(a) => cap::grid(a),
        Cmd::Snap(a) => cap::snap(a),
        Cmd::Check(a) => cap::check(a),
        Cmd::Flow(a) => flow::flow(a),
        Cmd::Guide(a) => flow::guide(a),
        Cmd::Login { profile, json } => flow::login(profile, json),
        Cmd::Lint(a) => cap::inspect(a.inspect, "lint", a.selector),
        Cmd::A11y(a) => cap::inspect(a, "a11y", None),
        Cmd::Schema { what, ts } => schema_cmd(&what, ts),
        Cmd::Validate { file, strict, vars, json } => validate_cmd(&file, strict, &vars, json),
        Cmd::DiffRun { a, b, tol, max_diff, json } => ops::diff_run(a, b, tol, max_diff, json),
        Cmd::Gc { keep, older, group, dry_run, images, json } => ops::gc(keep, older, group, dry_run, images, json),
        Cmd::Ps { json } => ops::ps(json),
        Cmd::Diff(a) => diff_cmd(a),
        Cmd::Img { cmd } => img_cmd(cmd),
    }
}

fn main() {
    docker::install_signal_handler();
    match run() {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            let code = code_of(&e);
            let args: Vec<String> = std::env::args().collect();
            if args.iter().any(|a| a == "--agent") {
                outln!("{}", run::summary(&run::error_manifest("flow", code, &format!("{e:#}"))));
            } else if args.iter().any(|a| a == "--json") {
                // протокол vt/1: результат всегда в stdout, даже при сбое
                outln!("{}", run::error_manifest(args.get(1).map(String::as_str).unwrap_or(""), code, &format!("{e:#}")));
            } else {
                eprintln!("vt: {e:#}");
            }
            std::process::exit(code);
        }
    }
}

fn schema_cmd(what: &str, ts: bool) -> Result<i32> {
    if ts { out!("{}", scenario::ts_types()); return Ok(0); }
    let v: serde_json::Value = match what {
        "manifest" | "vt/1" => serde_json::from_str(schema::MANIFEST)?,
        "config" => serde_json::from_str(schema::CONFIG)?,
        "flow" | "scenario" => scenario::flow_schema(),
        "steps" => json!(scenario::STEPS.iter().map(|d| json!({"step": d.name, "doc": d.doc, "short": d.short, "args": d.args.iter().map(|a| a.0).collect::<Vec<_>>()})).collect::<Vec<_>>()),
        _ => return Err(usage(format!("vt schema {what}: есть manifest | flow | config | steps (и --ts)"))),
    };
    outln!("{}", serde_json::to_string_pretty(&v)?);
    Ok(0)
}

fn validate_cmd(file: &str, strict: bool, vars: &[String], json_out: bool) -> Result<i32> {
    let text = std::fs::read_to_string(file).map_err(|e| usage(format!("{file}: {e}")))?;
    let raw: serde_json::Value = serde_yaml::from_str(&text).map_err(|e| usage(format!("{file}: неверный YAML/JSON: {e}")))?;
    let name = std::path::Path::new(file).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let (kind, errors, warnings) = if raw["schema"].is_string() {
        ("manifest", schema::check(schema::MANIFEST, &raw), vec![])
    } else if name.starts_with("vt.y") || name.starts_with("config.y") || (raw["steps"].is_null() && !raw.is_array()) {
        ("config", schema::check(schema::CONFIG, &raw), vec![])
    } else {
        let spec = scenario::load(file, &flow::cli_vars(vars)?)?;
        let plugins: Vec<String> = scenario::plugins().into_iter().map(|p| p.0).collect();
        // шаги плагинов — открытый набор: структурную схему к ним не применяем
        let mut core = spec.clone();
        if let Some(a) = core["steps"].as_array_mut() { a.retain(|s| !s.as_object().map(|m| m.keys().any(|k| plugins.contains(k))).unwrap_or(false)); }
        let mut e = schema::check(&scenario::flow_schema().to_string(), &core);
        let (le, lw) = scenario::lint(&spec, &plugins);
        e.extend(le);
        ("flow", e, lw)
    };
    let ok = errors.is_empty() && (!strict || warnings.is_empty());
    let v = json!({"ok": ok, "file": abs(file), "kind": kind, "errors": errors, "warnings": warnings, "strict": strict});
    emit(&v, json_out);
    Ok(if ok { 0 } else { EXIT_USAGE })
}
