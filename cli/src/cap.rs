//! Команды, которым нужен браузер: shot, grid, snap, check, lint, a11y. Съёмка идёт через Playwright в контейнере,
//! обработка картинок — нативно (img.rs). Все команды — частные случаи одного «задания»: контекст (Common) + действие.
use crate::auth::{self, Auth};
use crate::config;
use crate::docker::Spec;
use crate::errors::*;
use crate::img;
use crate::run::Run;
use crate::util::*;
use anyhow::{Context, Result};
use clap::Args;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::time::Duration;

/// Контекст браузера — общий для всех команд съёмки.
#[derive(Args, Clone, Default)]
pub struct Common {
    /// Размер окна WxH (по умолчанию defaults.viewport из vt.yaml или 1280x800)
    #[arg(long)]
    pub viewport: Option<String>,
    /// deviceScaleFactor (2 = retina). По умолчанию 1; у grid — 2 (чётче мелкий текст после уменьшения)
    #[arg(long)]
    pub scale: Option<f64>,
    /// Тема: light | dark. colorScheme + (по vt.yaml defaults.theme) ключ localStorage / атрибут / класс
    #[arg(long)]
    pub theme: Option<String>,
    /// То же, что --theme dark
    #[arg(long)]
    pub dark: bool,
    /// Записать в localStorage до загрузки страницы: --local-storage key=value (можно несколько раз)
    #[arg(long = "local-storage", value_name = "KEY=VALUE")]
    pub local_storage: Vec<String>,
    /// JS-файл, выполняемый до скриптов страницы (addInitScript)
    #[arg(long)]
    pub init_script: Option<String>,
    /// Доп. HTTP-заголовок: --header 'X-Debug: 1' (можно несколько раз)
    #[arg(long = "header", value_name = "NAME: VALUE")]
    pub headers: Vec<String>,
    /// Готовность: ждать появления селектора
    #[arg(long)]
    pub ready: Option<String>,
    /// Готовность: ждать, пока не останется видимых элементов по селектору (по умолчанию [aria-busy="true"])
    #[arg(long)]
    pub ready_not: Option<String>,
    /// Не ждать готовности (лоадеры), только load
    #[arg(long)]
    pub no_ready: bool,
    /// Моки: YAML/JSON-список [{url, status, json|body, delay, abort, method}]
    #[arg(long)]
    pub mock: Option<String>,
    /// Без сети (offline)
    #[arg(long)]
    pub offline: bool,
    /// Не отключать анимации (по умолчанию prefers-reduced-motion: reduce и animations: disabled на снимке)
    #[arg(long)]
    pub motion: bool,
    /// Записать Playwright trace в каталог прогона (смотреть: vt pw show-trace недоступен без окна — откройте trace.playwright.dev)
    #[arg(long)]
    pub trace: bool,
    /// Записать видео (сохраняется только при сбое; --video always — всегда)
    #[arg(long, num_args = 0..=1, default_missing_value = "fail")]
    pub video: Option<String>,
    /// Доп. ожидание после загрузки, мс
    #[arg(long, default_value_t = 0)]
    pub wait: u32,
    /// Ждать networkidle (до 10 с)
    #[arg(long)]
    pub settle: bool,
    /// Не проверять HTTPS-сертификаты (для localhost и *.localhost включено само)
    #[arg(long, alias = "insecure")]
    pub ignore_https_errors: bool,
    /// Профиль входа из vt.yaml или `.vt/auth/<имя>.json`, либо путь к storageState. Есть у ВСЕХ команд съёмки
    #[arg(long)]
    pub auth: Option<String>,
    /// Перезаписать файл --auth состоянием после успешного прогона (без флага существующий файл не трогаем)
    #[arg(long)]
    pub save_auth: bool,
    /// Что считать ошибкой (exit 1), через запятую: http,console,blank,overlay,lint,a11y. Без флага — только warnings
    #[arg(long)]
    pub fail_on: Option<String>,
    /// Группа для vt runs и vt gc (по умолчанию VT_RUN_GROUP)
    #[arg(long)]
    pub group: Option<String>,
    /// Имя каталога прогона вместо <дата>-<команда>-<хэш>
    #[arg(long)]
    pub run_name: Option<String>,
    /// Вывод в JSON (манифест vt/1)
    #[arg(long)]
    pub json: bool,
}

#[derive(Args)]
pub struct ShotArgs {
    pub url: String,
    /// Куда сохранить (.png или .jpg); по умолчанию .vt/runs/<id>/shots/01-shot.png
    #[arg(short, long)]
    pub out: Option<String>,
    /// Снимать только элемент по CSS-селектору
    #[arg(long)]
    pub selector: Option<String>,
    /// Индекс с нуля при нескольких совпадениях
    #[arg(long, requires = "selector")]
    pub nth: Option<u32>,
    /// Вся страница целиком (с внутренним скроллом: если прокручивается main, а не документ)
    #[arg(long)]
    pub full: bool,
    /// Уменьшить до ширины N px (экономит токены)
    #[arg(long)]
    pub max_width: Option<u32>,
    /// Не подгонять под разрешение модели (по умолчанию: ≤1568 px по длинной стороне и ≤~1.15 Мп)
    #[arg(long)]
    pub no_fit: bool,
    /// Качество JPEG 1..100
    #[arg(long, default_value_t = 80)]
    pub quality: u8,
    /// Обвести элемент рамкой с номером (CSS/text=… селектор; можно несколько раз). Координаты — в выводе `highlights`
    #[arg(long)]
    pub highlight: Vec<String>,
    /// Снять область вокруг элемента (селектор) с отступом --pad, а не весь экран
    #[arg(long)]
    pub crop_around: Option<String>,
    /// Отступ для --crop-around, px
    #[arg(long, default_value_t = 40)]
    pub pad: u32,
    /// Рамки без номеров
    #[arg(long)]
    pub no_numbers: bool,
    /// Матрица: размеры окон через запятую (один вход, один браузер, кадр на каждую комбинацию)
    #[arg(long)]
    pub viewports: Option<String>,
    /// Матрица: темы через запятую (light,dark)
    #[arg(long)]
    pub themes: Option<String>,
    /// Матрица из defaults.viewports × defaults.themes в vt.yaml
    #[arg(long)]
    pub matrix: bool,
    /// Имя кадра в шаблоне naming ({name}); по умолчанию — путь страницы
    #[arg(long)]
    pub name: Option<String>,
    #[command(flatten)]
    pub common: Common,
}

#[derive(Args)]
pub struct GridArgs {
    /// Один или несколько URL (строки сетки)
    #[arg(required = true)]
    pub urls: Vec<String>,
    /// Размеры колонок через запятую (по умолчанию defaults.viewports или 375x667,768x1024,1280x800)
    #[arg(long)]
    pub viewports: Option<String>,
    /// Темы через запятую: каждая — отдельная строка сетки
    #[arg(long)]
    pub themes: Option<String>,
    /// Одинаковая ширина ячеек, px (по умолчанию: пропорционально вьюпортам, сетка ≤1568 px)
    #[arg(long)]
    pub cell_width: Option<u32>,
    /// Макс. высота ячейки (длинные страницы обрезаются)
    #[arg(long, default_value_t = 700)]
    pub max_cell_height: u32,
    /// Полностраничные скриншоты в ячейках
    #[arg(long)]
    pub full: bool,
    #[arg(short, long)]
    pub out: Option<String>,
    /// Качество JPEG, если --out *.jpg
    #[arg(long, default_value_t = 80)]
    pub quality: u8,
    #[command(flatten)]
    pub common: Common,
}

#[derive(Args)]
pub struct SnapArgs {
    pub url: String,
    /// Ограничить поддеревом по CSS-селектору
    #[arg(long)]
    pub selector: Option<String>,
    /// Индекс с нуля при нескольких совпадениях
    #[arg(long, requires = "selector")]
    pub nth: Option<u32>,
    /// Компактный DOM вместо a11y-дерева
    #[arg(long)]
    pub dom: bool,
    /// Только интерактивные элементы (a11y-режим)
    #[arg(long)]
    pub interactive: bool,
    /// Глубина (DOM-режим)
    #[arg(long, default_value_t = 12)]
    pub depth: u32,
    /// Максимум символов в выводе
    #[arg(long, default_value_t = 8000)]
    pub max_chars: usize,
    #[command(flatten)]
    pub common: Common,
}

#[derive(Args)]
pub struct CheckArgs {
    pub url: String,
    /// Имя эталона (файл .vt/baselines/<name>.png)
    #[arg(long)]
    pub name: String,
    /// Каталог эталонов (для коммита в git, например test/baselines)
    #[arg(long, default_value = ".vt/baselines")]
    pub baseline_dir: String,
    #[arg(long)]
    pub selector: Option<String>,
    /// Индекс с нуля при нескольких совпадениях
    #[arg(long, requires = "selector")]
    pub nth: Option<u32>,
    #[arg(long)]
    pub full: bool,
    /// Допуск по каналу (0..255)
    #[arg(long, default_value_t = 8)]
    pub tol: u8,
    /// Допустимая доля изменённых пикселей, %
    #[arg(long, default_value_t = 0.1)]
    pub max_diff: f64,
    /// Перезаписать эталон текущим снимком
    #[arg(long)]
    pub update: bool,
    #[command(flatten)]
    pub common: Common,
}

#[derive(Args)]
pub struct LintArgs {
    /// CSS-селектор области проверки (контейнер и его потомки)
    #[arg(long)]
    pub selector: Option<String>,
    #[command(flatten)]
    pub inspect: InspectArgs,
}

#[derive(Args)]
pub struct InspectArgs {
    pub url: String,
    /// lint: только эти правила через запятую (page-h-scroll,element-h-scroll,offscreen,covered,overlap,truncated-no-title,word-break-mid,contrast,duplicate-name,status-in-name)
    #[arg(long)]
    pub rules: Option<String>,
    /// lint: максимум нарушений
    #[arg(long, default_value_t = 60)]
    pub max: u32,
    /// a11y: минимальная серьёзность (minor|moderate|serious|critical)
    #[arg(long, default_value = "serious")]
    pub impact: String,
    /// a11y: только эти теги axe (wcag2a,wcag2aa,…)
    #[arg(long)]
    pub tags: Option<String>,
    /// Кадр с рамками вокруг нарушений (по умолчанию да; --no-shot — без него)
    #[arg(long)]
    pub no_shot: bool,
    /// Снимок всей страницы
    #[arg(long)]
    pub full: bool,
    #[command(flatten)]
    pub common: Common,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Shot {
    url: String, final_url: String, file: String, w: u32, h: u32, status: Option<u32>, title: String, theme: String, viewport: String,
    console_errors: Vec<String>, failed_requests: u32, http_errors: u32, aborted_requests: u32,
    http_error_list: Vec<Value>, failed_list: Vec<Value>, highlights: Vec<Value>, highlight_missing: Vec<String>,
    lint: Vec<Value>, a11y: Vec<Value>, warnings: Vec<String>, error: Option<String>, kind: Option<String>, failed: Option<Value>,
}

#[derive(Clone, Default)]
struct Item { url: String, w: u32, h: u32, selector: Option<String>, nth: Option<u32>, full: bool, out: String, highlight: Vec<String>, crop_around: Option<String>, pad: u32, theme: Option<String> }

struct Cap { shots: Vec<Shot>, warnings: Vec<String> }

/// Оборачивает команду в каталог прогона: любая ошибка превращается в манифест на stdout с нужным кодом выхода.
pub fn with_run(cmd: &str, name: Option<&str>, group: Option<&str>, agent: bool, json: bool, f: impl FnOnce(&Run) -> Result<i32>) -> Result<i32> {
    let run = Run::new(cmd, name, group, agent)?;
    match f(&run) {
        Ok(c) => Ok(c),
        Err(e) => {
            let code = code_of(&e);
            if code == 130 { return Err(e); }
            Ok(run.finish(json!({"error": format!("{e:#}")}), code, json))
        }
    }
}

pub fn push_unique(w: &mut Vec<String>, s: impl Into<String>) { let s = s.into(); if !w.contains(&s) { w.push(s); } }
fn merge_warnings(w: &mut Vec<String>, v: &Value) { for x in v.as_array().cloned().unwrap_or_default() { if let Some(s) = x.as_str() { push_unique(w, s); } } }

fn kv(list: &[String], sep: char, what: &str) -> Result<Map<String, Value>> {
    let mut m = Map::new();
    for s in list {
        let (k, v) = s.split_once(sep).ok_or_else(|| usage(format!("{what}: нужен формат key{sep}value, получено {s}")))?;
        m.insert(k.trim().to_string(), json!(v.trim()));
    }
    Ok(m)
}

pub fn theme_of(c: &Common) -> Option<String> {
    c.theme.clone().or_else(|| c.dark.then(|| "dark".to_string()))
}

pub fn viewport_of(c: &Common) -> String {
    c.viewport.clone().or_else(|| config::get().defaults()["viewport"].as_str().map(String::from)).unwrap_or_else(|| "1280x800".into())
}

/// Поля контекста браузера для задания: тема, localStorage, init-скрипт, заголовки, готовность, моки, сеть, trace.
pub fn ctx_fields(c: &Common, spec: &mut Value) -> Result<()> {
    let cfg = config::get();
    let d = cfg.defaults();
    let o = spec.as_object_mut().unwrap();
    if let Some(lint) = cfg.v.get("lint") {
        let errors = crate::schema::check(crate::schema::CONFIG, &json!({"lint": lint}));
        if !errors.is_empty() { return Err(usage(format!("vt.yaml: {}", errors.join("; ")))); }
        if let Some(ignore) = lint.get("ignore") { o.insert("lint_ignore".into(), ignore.clone()); }
    }
    if let Some(t) = theme_of(c) {
        if !["light", "dark"].contains(&t.as_str()) && d["theme"]["storage"]["values"].get(&t).is_none() && d["theme"]["attr"]["values"].get(&t).is_none() {
            eprintln!("vt: тема '{t}' не light/dark и не описана в vt.yaml defaults.theme.*.values — передаю как есть");
        }
        o.insert("theme".into(), json!(t));
    }
    if d["theme"].is_object() { o.insert("theme_cfg".into(), d["theme"].clone()); }
    let mut ls = d["local_storage"].as_object().cloned().unwrap_or_default();
    ls.extend(kv(&c.local_storage, '=', "--local-storage")?);
    if !ls.is_empty() { o.insert("local_storage".into(), Value::Object(ls)); }
    let init = c.init_script.clone().map(std::path::PathBuf::from).or_else(|| d["init_script"].as_str().map(|p| cfg.path(p)));
    if let Some(p) = init {
        o.insert("init_script".into(), json!(std::fs::read_to_string(&p).map_err(|e| usage(format!("--init-script {}: {e}", p.display())))?));
    }
    let mut hd = d["headers"].as_object().cloned().unwrap_or_default();
    hd.extend(kv(&c.headers, ':', "--header")?);
    if !hd.is_empty() { o.insert("headers".into(), Value::Object(hd)); }
    let mut ready = d["ready"].as_object().cloned().unwrap_or_default();
    if let Some(s) = &c.ready { ready.insert("selector".into(), json!(s)); }
    if let Some(s) = &c.ready_not { ready.insert("not".into(), json!(s)); }
    if c.no_ready { ready.insert("not".into(), Value::Null); ready.remove("selector"); }
    if !ready.is_empty() { o.insert("ready".into(), Value::Object(ready)); }
    let mut routes = d["routes"].as_array().cloned().unwrap_or_default();
    if let Some(m) = &c.mock {
        let text = std::fs::read_to_string(m).map_err(|e| usage(format!("--mock {m}: {e}")))?;
        let v: Value = serde_yaml::from_str(&text).map_err(|e| usage(format!("--mock {m}: {e}")))?;
        routes.extend(v.as_array().cloned().or_else(|| v["routes"].as_array().cloned()).ok_or_else(|| usage("--mock: нужен список [{url, status, json…}]"))?);
    }
    if !routes.is_empty() { o.insert("routes".into(), json!(routes)); }
    if c.offline { o.insert("offline".into(), json!(true)); }
    if c.motion { o.insert("motion".into(), json!(true)); }
    if c.trace { o.insert("trace".into(), json!(true)); }
    if let Some(v) = &c.video { o.insert("video".into(), json!(v)); }
    if c.settle { o.insert("settle".into(), json!(true)); }
    if c.wait > 0 { o.insert("wait".into(), json!(c.wait)); }
    if c.ignore_https_errors { o.insert("insecure".into(), json!(true)); }
    Ok(())
}

fn attach_auth(spec: &mut Value, c: &Common, auth: &Option<Auth>) {
    if let Some(a) = auth {
        if let Some(i) = &a.staged_in { spec["storage_in"] = json!(i); }
        spec["storage_out"] = json!(a.staged_out);
        spec["save_state"] = json!(c.save_auth || !a.existed);
    }
}

/// Запуск задания и разбор ответа. Ошибки контейнера превращаются в типизированные (код 3/4).
pub fn submit_env(run: &Run, mut spec: Value, env: &[String]) -> Result<Value> {
    let timeout = spec["job_timeout"].as_u64().map(Duration::from_secs).unwrap_or_else(crate::docker::job_timeout_default);
    spec["job_timeout"] = json!(timeout.as_secs());
    if spec["run_dir"].is_null() { spec["run_dir"] = json!(run.dir); }
    // абсолютные пути хоста внутри проекта контейнер переводит сам (холодный режим видит проект как /work)
    spec["host_cwd"] = json!(cwd().display().to_string());
    let alive = run.p(".alive");
    spec["alive"] = json!(alive);
    let plugins = crate::scenario::plugins();
    if !plugins.is_empty() && spec["mode"] == "flow" {
        let list: Vec<Value> = plugins.iter().map(|(n, p)| Ok(json!({"name": n, "file": p.display().to_string(), "source": std::fs::read_to_string(p)?}))).collect::<Result<_>>()?;
        spec["plugins"] = json!(list);
    }
    // задание — файлом в каталоге прогона: одна строка argv ограничена 128 КБ (init_script, плагины, длинные сценарии)
    let spec_file = run.p("spec.json");
    std::fs::write(&spec_file, spec.to_string()).map_err(|e| infra(format!("не могу записать {spec_file}: {e}")))?;
    let job = Spec::capture_job(&format!("@{spec_file}"), env, timeout, &alive, spec["session"].is_string())?;
    *run.mode.borrow_mut() = job.mode.into();
    if job.out.timed_out {
        return Err(infra(format!("тайм-аут задания ({} с): контейнер остановлен (VT_JOB_TIMEOUT=N, limits.job_timeout в vt.yaml или job_timeout в сценарии)", timeout.as_secs())));
    }
    // ответ — одна строка JSON; если чужой код всё же написал в stdout, берём последнюю JSON-строку
    let parsed = serde_json::from_slice::<Value>(&job.out.stdout).ok().or_else(|| String::from_utf8_lossy(&job.out.stdout).lines().rev()
        .find_map(|l| serde_json::from_str::<Value>(l.trim()).ok().filter(|v| v.is_object())));
    let v: Value = match parsed {
        Some(v) => v,
        None => {
            let hint = if job.out.code == Some(137) { " (убит по памяти? лимит VT_MEMORY / limits.memory, по умолчанию 3g)" } else { "" };
            return Err(infra(format!("контейнер завершился с кодом {:?} без JSON-ответа{hint}; подробности в stderr выше", job.out.code)));
        }
    };
    if v["ok"].as_bool() == Some(false) && v["error"].is_string() && v["shots"].is_null() && v["failed"].is_null() {
        let code = match v["kind"].as_str() { Some("page") => EXIT_PAGE, Some("usage") => EXIT_USAGE, Some("auth_stale") => EXIT_PAGE, _ => EXIT_INFRA };
        return Err(err(code, v["error"].as_str().unwrap_or("ошибка").to_string()));
    }
    Ok(v)
}

pub fn is_stale(v: &Value) -> bool {
    let has = |w: &Value| w.as_array().map(|a| a.iter().any(|x| x == "auth_stale")).unwrap_or(false);
    has(&v["warnings"]) || v["failed"]["kind"] == "auth_stale" || v["shots"].as_array().map(|a| a.iter().any(|s| has(&s["warnings"]) || s["kind"] == "auth_stale")).unwrap_or(false)
}

/// Вход по профилю vt.yaml: прогоняет сценарий входа и записывает состояние в файл профиля.
pub fn relogin(run: &Run, a: &Auth) -> Result<()> {
    let p = a.profile.as_ref().ok_or_else(|| usage(format!("профиль {} не описан в vt.yaml (auth.{}.login)", a.name, a.name)))?;
    let cfg = config::get();
    let login = p["login"].as_str().ok_or_else(|| usage(format!("auth.{}.login: нужен путь к сценарию входа", a.name)))?;
    let file = cfg.path(login);
    let missing: Vec<String> = config::list_of(&p["env"]).into_iter().filter(|n| std::env::var_os(n).is_none()).collect();
    if !missing.is_empty() { return Err(usage(format!("вход по профилю {}: не заданы переменные окружения {}", a.name, missing.join(", ")))); }
    let mut spec = crate::scenario::load(&file.display().to_string(), &[])?;
    let o = spec.as_object_mut().unwrap();
    o.insert("mode".into(), json!("flow"));
    if o.get("base_url").is_none() { if let Some(b) = cfg.base_url() { o.insert("base_url".into(), json!(b)); } }
    let out = run.p("login/auth.json");
    o.insert("run_dir".into(), json!(run.p("login")));
    o.insert("storage_out".into(), json!(out));
    o.insert("save_state".into(), json!(true));
    o.insert("allow_stale".into(), json!(true));
    let vars = crate::flow::env_vars(&spec);
    eprintln!("vt: вход по профилю {} ({})", a.name, file.display());
    let v = submit_env(run, spec, &vars)?;
    if v["ok"].as_bool() != Some(true) {
        return Err(err(EXIT_PAGE, format!("вход по профилю {} не удался: {} (кадр: {})", a.name, v["failed"]["message"].as_str().unwrap_or("?"), abs(v["failed"]["screenshot"].as_str().unwrap_or("")))));
    }
    a.install(&out)?;
    Ok(())
}

/// Задание с проверкой сессии: auth.check до работы; протухла — повторный вход по профилю и повтор задания.
pub fn submit_auth(run: &Run, mut spec: Value, env: &[String], auth: &Option<Auth>, warnings: &mut Vec<String>) -> Result<Value> {
    if let Some(a) = auth {
        if let Some(c) = a.check_spec(&spec)? { spec["auth_check"] = c; }
        if a.staged_in.is_none() && a.can_relogin().is_ok() {
            relogin(run, a)?;
            spec["storage_in"] = json!(a.staged_in_path());
            push_unique(warnings, format!("auth_login: файла сессии не было, выполнен вход по профилю {}", a.name));
        }
    }
    let v = submit_env(run, spec.clone(), env)?;
    if let Some(a) = auth {
        // успешный flow, который сам вошёл (allow_stale), повторять нельзя: шаги (и destructive) выполнились бы дважды
        let recovered = spec["mode"] == "flow" && (v["ok"] == json!(true) || v["steps_run"].as_u64().unwrap_or(0) > 0);
        if recovered && is_stale(&v) && v["ok"] != true {
            push_unique(warnings, "auth_stale: сценарий уже начат, действия не повторялись");
        }
        if is_stale(&v) && !recovered {
            match a.can_relogin() {
                Ok(()) => {
                    relogin(run, a)?;
                    spec["storage_in"] = json!(a.staged_in_path());
                    push_unique(warnings, format!("auth_relogin: сессия протухла, выполнен повторный вход по профилю {}", a.name));
                    return submit_env(run, spec, env);
                }
                Err(why) => push_unique(warnings, format!("auth_relogin_unavailable: {why}")),
            }
        }
    }
    Ok(v)
}

fn capture(run: &Run, items: &[Item], c: &Common, default_scale: f64, no_numbers: bool, auth: &Option<Auth>, extra: Value) -> Result<Cap> {
    let mut spec = json!({
        "mode": "shots", "scale": c.scale.unwrap_or(default_scale), "no_numbers": no_numbers, "concurrency": crate::slots::env_num("VT_CONCURRENCY", 2),
        "items": items.iter().map(|i| json!({"url": i.url, "w": i.w, "h": i.h, "selector": i.selector, "nth": i.nth, "full": i.full, "out": i.out, "highlight": i.highlight, "crop_around": i.crop_around, "pad": i.pad, "theme": i.theme})).collect::<Vec<_>>(),
    });
    ctx_fields(c, &mut spec)?;
    if let Value::Object(e) = extra { spec.as_object_mut().unwrap().extend(e); }
    attach_auth(&mut spec, c, auth);
    // большая матрица/сетка не должна упираться в общий тайм-аут: ~25 с на кадр с учётом параллельности
    let conc = crate::slots::env_num("VT_CONCURRENCY", 2).max(1);
    let need = 60 + 25 * (items.len() as u64).div_ceil(conc);
    if need > crate::docker::job_timeout_default().as_secs() { spec["job_timeout"] = json!(need); }
    let mut warnings: Vec<String> = auth.as_ref().map(|a| a.warnings.clone()).unwrap_or_default();
    let v = submit_auth(run, spec, &[], auth, &mut warnings)?;
    let shots: Vec<Shot> = serde_json::from_value(v["shots"].clone()).context("неожиданный ответ capture.cts")?;
    merge_warnings(&mut warnings, &v["warnings"]);
    for s in &shots { for w in &s.warnings { push_unique(&mut warnings, w.clone()); } }
    // пустой кадр (белый/однотонный экран) — по пикселям, а не по DOM
    for s in &shots {
        if s.error.is_none() && !s.file.is_empty() {
            if let Ok(im) = img::load(&s.file) { if img::is_blank(&im) { push_unique(&mut warnings, format!("blank_frame: {}", abs(&s.file))); } }
        }
    }
    Ok(Cap { shots, warnings })
}

fn fail_set(c: &Common) -> Vec<String> {
    let f = c.fail_on.clone().or_else(|| config::get().defaults()["fail_on"].as_str().map(String::from)).unwrap_or_default();
    f.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
}

/// Код выхода по итогам съёмки (протокол vt/1): 3 — страница/сеть/протухший вход, 1 — сработал --fail-on.
fn verdict(c: &Common, shots: &[Shot], warnings: &mut Vec<String>) -> i32 {
    let mut code = 0;
    // вид ошибки кадра: usage → 2, infra → 4, остальное (страница, сеть, вход) → 3
    for s in shots.iter().filter(|s| s.error.is_some()) {
        let c = match s.kind.as_deref() { Some("step") => EXIT_CHECK, Some("usage") => EXIT_USAGE, Some("infra") => EXIT_INFRA, _ => EXIT_PAGE };
        code = code.max(c);
    }
    if warnings.iter().any(|w| w == "auth_stale") { code = EXIT_PAGE; }
    if shots.iter().any(|s| s.status.map(|x| x >= 400).unwrap_or(false)) {
        push_unique(warnings, "document_http_error");
        code = EXIT_PAGE;
    }
    if code == 0 {
        let set = fail_set(c);
        let has = |k: &str| set.iter().any(|s| s == k);
        if has("http") && shots.iter().any(|s| s.http_errors > 0 || s.failed_requests > 0) { code = EXIT_CHECK; }
        if has("console") && shots.iter().any(|s| !s.console_errors.is_empty()) { code = EXIT_CHECK; }
        if has("blank") && warnings.iter().any(|w| w.starts_with("blank_")) { code = EXIT_CHECK; }
        if has("overlay") && warnings.iter().any(|w| w.starts_with("dev_error_overlay")) { code = EXIT_CHECK; }
        if has("lint") && shots.iter().any(|s| !s.lint.is_empty()) { code = EXIT_CHECK; }
        if has("a11y") && shots.iter().any(|s| !s.a11y.is_empty()) { code = EXIT_CHECK; }
    }
    code
}

fn finalize_auth(auth: &Option<Auth>, c: &Common, code: i32, warnings: &mut Vec<String>) {
    if let Some(a) = auth {
        let stale = warnings.iter().any(|w| w == "auth_stale");
        if let Some(note) = a.promote(c.save_auth, code == 0, stale) { warnings.push(note); }
    }
}

/// Блок diagnostics манифеста vt/1 + пути журналов прогона.
pub fn diagnostics(run: &Run, http: Vec<Value>, failed: Vec<Value>, aborted: u64, console: Vec<Value>, lint: Vec<Value>, a11y: Vec<Value>) -> Value {
    let mut d = json!({"http_errors": http, "failed_requests": failed, "aborted_requests": aborted, "console": console, "lint": lint, "a11y": a11y});
    for (k, f) in [("network_log", "network.jsonl"), ("console_log", "console.jsonl"), ("steps_log", "steps.jsonl")] {
        let p = run.p(f);
        if std::path::Path::new(&p).exists() { d[k] = json!(abs(&p)); }
    }
    d
}

fn shots_diag(run: &Run, shots: &[Shot]) -> Value {
    let cat = |f: &dyn Fn(&Shot) -> Vec<Value>| shots.iter().flat_map(f).collect::<Vec<_>>();
    diagnostics(run, cat(&|s| s.http_error_list.clone()), cat(&|s| s.failed_list.clone()), shots.iter().map(|s| s.aborted_requests as u64).sum(),
        cat(&|s| s.console_errors.iter().map(|t| json!({"level": "error", "text": t, "url": s.url})).collect()), cat(&|s| s.lint.clone()), cat(&|s| s.a11y.clone()))
}

fn diag(s: &Shot) -> Value {
    let mut v = json!({"status": s.status, "title": s.title, "console_errors": s.console_errors,
           "failed_requests": s.failed_requests, "http_errors": s.http_errors, "aborted_requests": s.aborted_requests,
           "page": {"url": if s.final_url.is_empty() { &s.url } else { &s.final_url }, "http_status": s.status, "title": s.title}});
    if !s.http_error_list.is_empty() { v["http_error_list"] = json!(s.http_error_list); }
    if !s.failed_list.is_empty() { v["failed_list"] = json!(s.failed_list); }
    if !s.highlights.is_empty() { v["highlights"] = json!(s.highlights); }
    if !s.highlight_missing.is_empty() { v["highlight_missing"] = json!(s.highlight_missing); }
    v
}

fn errors_of(shots: &[Shot]) -> Vec<Value> {
    shots.iter().filter(|s| s.error.is_some()).map(|s| json!({"url": s.url, "error": s.error})).collect()
}

fn url_slug(u: &str) -> String {
    let path = u.split_once("://").map(|(_, r)| r).unwrap_or(u).split_once('/').map(|(_, p)| p).unwrap_or("");
    let path = path.split(['?', '#']).next().unwrap_or("");
    let s: String = path.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect();
    let s = s.trim_matches('-').to_string();
    if s.is_empty() { "root".into() } else { s }
}

fn list_arg(flag: &Option<String>, cfg_key: &str, matrix: bool) -> Vec<String> {
    match flag {
        Some(s) => config::list_of(&json!(s)),
        None if matrix => config::get().list(cfg_key),
        None => vec![],
    }
}

pub fn shot(a: ShotArgs) -> Result<i32> {
    let json = a.common.json;
    with_run("shot", a.common.run_name.as_deref(), a.common.group.as_deref(), false, json, |run| {
        let url = config::resolve_url(&a.url)?;
        let vps = list_arg(&a.viewports, "viewports", a.matrix);
        let ths = list_arg(&a.themes, "themes", a.matrix);
        if !vps.is_empty() || !ths.is_empty() { return shot_matrix(run, &a, &url, vps, ths); }
        let (w, h) = parse_wh(&viewport_of(&a.common))?;
        let ext = a.out.as_deref().and_then(|o| o.rsplit('.').next()).unwrap_or("png");
        let want_jpeg = matches!(ext, "jpg" | "jpeg");
        let final_out = a.out.clone().unwrap_or_else(|| run.p("shots/01-shot.png"));
        // снимаем всегда в PNG, затем подгоняем под модель / ужимаем / конвертируем
        // контейнер видит только текущий каталог: вне его пишем сами (через каталог прогона и копирование)
        let post = a.max_width.is_some() || want_jpeg || !a.no_fit || !inside_cwd(&final_out);
        let raw = if post { run.p("tmp/raw.png") } else { final_out.clone() };
        let auth = auth::prepare(&a.common.auth, run)?;
        let cap = capture(run, &[Item { url: url.clone(), w, h, selector: a.selector.clone(), nth: a.nth, full: a.full, out: raw.clone(), highlight: a.highlight.clone(), crop_around: a.crop_around.clone(), pad: a.pad, theme: None }], &a.common, 1.0, a.no_numbers, &auth, json!({}))?;
        let mut warnings = cap.warnings;
        let s = cap.shots.into_iter().next().context("пустой результат")?;
        let code = verdict(&a.common, std::slice::from_ref(&s), &mut warnings);
        finalize_auth(&auth, &a.common, code, &mut warnings);
        if let Some(e) = &s.error {
            return Ok(run.finish(json!({"error": e, "failed":s.failed, "url": s.url, "warnings": warnings}), code, json));
        }
        let (mut fw, mut fh) = (s.w, s.h);
        if raw != final_out {
            let mut im = img::load(&raw)?;
            if let Some(mw) = a.max_width { im = img::resize_width(&im, mw); }
            if !a.no_fit { im = img::fit_for_model(&im); }
            img::save(&im, &final_out, a.quality)?;
            let _ = std::fs::remove_file(&raw);
            let _ = std::fs::remove_dir(run.p("tmp"));
            (fw, fh) = im.dimensions();
            for w in warnings.iter_mut() { if w.starts_with("blank_frame") { *w = format!("blank_frame: {}", abs(&final_out)); } }
        }
        let mut v = json!({"file": abs(&final_out), "size": format!("{fw}x{fh}"), "tokens": est_tokens(fw, fh), "warnings": warnings,
            "artifacts": [{"kind": "shot", "file": abs(&final_out), "w": fw, "h": fh, "tokens": est_tokens(fw, fh), "viewport": format!("{w}x{h}"), "theme": s.theme}],
            "context": {"viewport": format!("{w}x{h}"), "theme": s.theme, "auth": a.common.auth}});
        v.as_object_mut().unwrap().extend(diag(&s).as_object().unwrap().clone());
        v["diagnostics"] = shots_diag(run, std::slice::from_ref(&s));
        Ok(run.finish(v, code, json))
    })
}

/// Матрица viewports × themes: одно задание, один браузер, одна сессия; кадры по шаблону naming.
fn shot_matrix(run: &Run, a: &ShotArgs, url: &str, vps: Vec<String>, ths: Vec<String>) -> Result<i32> {
    let json = a.common.json;
    let vps = if vps.is_empty() { vec![viewport_of(&a.common)] } else { vps };
    let ths = if ths.is_empty() { vec![theme_of(&a.common).unwrap_or_else(|| "light".into())] } else { ths };
    let naming = config::get().v["naming"].as_str().unwrap_or("{name}/{viewport}-{theme}.png").to_string();
    let name = a.name.clone().unwrap_or_else(|| url_slug(url));
    let mut items = Vec::new();
    let mut i = 0;
    for vp in &vps {
        let (w, h) = parse_wh(vp)?;
        for th in &ths {
            i += 1;
            let rel = naming.replace("{name}", &name).replace("{viewport}", vp).replace("{theme}", th).replace("{i}", &format!("{i:02}"));
            if rel.contains("..") || rel.starts_with('/') { return Err(usage(format!("naming: путь {rel} должен быть относительным, без .."))); }
            items.push(Item { url: url.to_string(), w, h, selector: a.selector.clone(), nth: a.nth, full: a.full, out: run.p(&format!("shots/{rel}")), highlight: a.highlight.clone(), crop_around: a.crop_around.clone(), pad: a.pad, theme: Some(th.clone()) });
        }
    }
    let auth = auth::prepare(&a.common.auth, run)?;
    let cap = capture(run, &items, &a.common, 1.0, a.no_numbers, &auth, json!({}))?;
    let mut warnings = cap.warnings;
    let code = verdict(&a.common, &cap.shots, &mut warnings);
    finalize_auth(&auth, &a.common, code, &mut warnings);
    let mut arts = Vec::new();
    for s in &cap.shots {
        if s.error.is_some() { continue; }
        let mut im = img::load(&s.file)?;
        if let Some(mw) = a.max_width { im = img::resize_width(&im, mw); }
        if !a.no_fit { im = img::fit_for_model(&im); }
        img::save(&im, &s.file, a.quality)?;
        let (w, h) = im.dimensions();
        arts.push(json!({"kind": "shot", "file": abs(&s.file), "w": w, "h": h, "tokens": est_tokens(w, h), "viewport": s.viewport, "theme": s.theme, "status": s.status, "url": s.final_url}));
    }
    let errs = errors_of(&cap.shots);
    let v = json!({"frames": arts.len(), "artifacts": arts, "warnings": warnings, "failed_frames": errs,
        "context": {"viewports": vps, "themes": ths, "auth": a.common.auth, "naming": naming},
        "tokens": arts.iter().map(|x| x["tokens"].as_u64().unwrap_or(0)).sum::<u64>(),
        "diagnostics": shots_diag(run, &cap.shots)});
    Ok(run.finish(v, code, json))
}

pub fn grid(a: GridArgs) -> Result<i32> {
    let json = a.common.json;
    with_run("grid", a.common.run_name.as_deref(), a.common.group.as_deref(), false, json, |run| {
        let vps_s = a.viewports.clone().map(|s| config::list_of(&json!(s))).filter(|v| !v.is_empty())
            .unwrap_or_else(|| { let d = config::get().list("viewports"); if d.is_empty() { vec!["375x667".into(), "768x1024".into(), "1280x800".into()] } else { d } });
        let vps: Vec<(u32, u32)> = vps_s.iter().map(|s| parse_wh(s.trim())).collect::<Result<_>>()?;
        let ths: Vec<Option<String>> = match &a.themes { Some(t) => config::list_of(&json!(t)).into_iter().map(Some).collect(), None => vec![None] };
        let mut items = Vec::new();
        let mut labels = Vec::new();
        let mut rows = 0;
        for (ui, raw) in a.urls.iter().enumerate() {
            let url = config::resolve_url(raw)?;
            for (ti, th) in ths.iter().enumerate() {
                rows += 1;
                for (vi, (w, h)) in vps.iter().enumerate() {
                    items.push(Item { url: url.clone(), w: *w, h: *h, full: a.full, out: run.p(&format!("tmp/{ui}-{ti}-{vi}.png")), theme: th.clone(), ..Default::default() });
                    let path = url.split_once("://").map(|(_, r)| r).unwrap_or(&url).split_once('/').map(|(_, p)| format!("/{p}")).unwrap_or_else(|| "/".into());
                    labels.push(img::Label { main: path, dim: match th { Some(t) => format!("{w}x{h} {t}"), None => format!("{w}x{h}") } });
                }
            }
        }
        let _ = rows;
        let auth = auth::prepare(&a.common.auth, run)?;
        let cap = capture(run, &items, &a.common, 2.0, false, &auth, json!({}))?; // x2 и Lanczos-уменьшение: мелкий текст в ячейках чётче
        let mut warnings = cap.warnings;
        let shots = cap.shots;
        let code = verdict(&a.common, &shots, &mut warnings);
        finalize_auth(&auth, &a.common, code, &mut warnings);
        let errs = errors_of(&shots);
        if !errs.is_empty() {
            return Ok(run.finish(json!({"error": "часть ячеек не снята", "failed_cells": errs, "warnings": warnings}), code.max(EXIT_USAGE), json));
        }
        let cells: Vec<_> = shots.iter().zip(labels).map(|(s, l)| Ok((img::load(&s.file)?, l))).collect::<Result<_>>()?;
        let col_w = match a.cell_width {
            Some(w) => vec![w],
            None => img::proportional_widths(&vps.iter().map(|v| v.0).collect::<Vec<_>>()),
        };
        let g = img::fit_for_model(&img::grid(&cells, vps.len(), &col_w, a.max_cell_height));
        let out = a.out.clone().unwrap_or_else(|| run.p("shots/grid.png"));
        img::save(&g, &out, a.quality)?;
        for s in &shots { let _ = std::fs::remove_file(&s.file); }
        let problems: Vec<Value> = shots.iter().filter(|s| !s.console_errors.is_empty() || s.failed_requests + s.http_errors > 0)
            .map(|s| json!({"title": s.title, "url": s.url, "console_errors": s.console_errors.len(), "failed": s.failed_requests, "http_errors": s.http_errors,
                "http_error_list": s.http_error_list, "failed_list": s.failed_list})).collect();
        let v = json!({"file": abs(&out), "size": format!("{}x{}", g.width(), g.height()),
            "tokens": est_tokens(g.width(), g.height()), "cells": cells.len(), "problems": problems, "warnings": warnings,
            "artifacts": [{"kind": "grid", "file": abs(&out), "w": g.width(), "h": g.height(), "tokens": est_tokens(g.width(), g.height())}],
            "diagnostics": shots_diag(run, &shots)});
        Ok(run.finish(v, code, json))
    })
}

fn single_spec(c: &Common, mode: &str, url: &str, w: u32, h: u32, extra: Value) -> Result<Value> {
    let mut spec = json!({"mode": mode, "url": url, "w": w, "h": h, "scale": c.scale.unwrap_or(1.0)});
    ctx_fields(c, &mut spec)?;
    if let Value::Object(e) = extra { spec.as_object_mut().unwrap().extend(e); }
    Ok(spec)
}

fn shot_of(v: &Value) -> Shot {
    Shot { status: v["status"].as_u64().map(|x| x as u32), http_errors: v["http_errors"].as_u64().unwrap_or(0) as u32, failed_requests: v["failed_requests"].as_u64().unwrap_or(0) as u32,
        console_errors: serde_json::from_value(v["console_errors"].clone()).unwrap_or_default(), lint: serde_json::from_value(v["lint"].clone()).unwrap_or_default(),
        a11y: serde_json::from_value(v["a11y"].clone()).unwrap_or_default(), http_error_list: serde_json::from_value(v["http_error_list"].clone()).unwrap_or_default(),
        failed_list: serde_json::from_value(v["failed_list"].clone()).unwrap_or_default(), aborted_requests: v["aborted_requests"].as_u64().unwrap_or(0) as u32,
        url: v["url"].as_str().unwrap_or("").into(), ..Default::default() }
}

pub fn snap(a: SnapArgs) -> Result<i32> {
    let json = a.common.json;
    with_run("snap", a.common.run_name.as_deref(), a.common.group.as_deref(), false, json, |run| {
        let (w, h) = parse_wh(&viewport_of(&a.common))?;
        let url = config::resolve_url(&a.url)?;
        let auth = auth::prepare(&a.common.auth, run)?;
        let mut spec = single_spec(&a.common, "snap", &url, w, h, json!({"selector": a.selector, "nth": a.nth, "dom": a.dom, "interactive": a.interactive, "depth": a.depth, "max_chars": a.max_chars}))?;
        attach_auth(&mut spec, &a.common, &auth);
        let mut warnings: Vec<String> = auth.as_ref().map(|x| x.warnings.clone()).unwrap_or_default();
        let mut v = submit_auth(run, spec, &[], &auth, &mut warnings)?;
        merge_warnings(&mut warnings, &v["warnings"]);
        let st = shot_of(&v);
        let mut code = verdict(&a.common, std::slice::from_ref(&st), &mut warnings);
        if v["failed"]["kind"] == "step" { code = EXIT_CHECK; }
        if v["failed"]["kind"] == "auth_stale" { code = EXIT_PAGE; }
        finalize_auth(&auth, &a.common, code, &mut warnings);
        v["warnings"] = json!(warnings);
        v["page"] = json!({"url": v["final_url"].as_str().or(v["url"].as_str()), "http_status": v["status"], "title": v["title"]});
        v["diagnostics"] = shots_diag(run, std::slice::from_ref(&st));
        if let Some(t) = v["text"].as_str() { let f = run.p("snaps/01-snap.txt"); std::fs::create_dir_all(run.p("snaps"))?; std::fs::write(&f, t)?; v["artifacts"] = json!([{"kind": "snap", "file": abs(&f)}]); }
        if json {
            return Ok(run.finish(v, code, true));
        }
        outln!("# {} (status {}, {} символов{})", v["title"].as_str().unwrap_or(""), v["status"],
            v["chars"], if v["truncated"].as_bool() == Some(true) { ", ОБРЕЗАНО" } else { "" });
        outln!("{}", v["text"].as_str().unwrap_or(""));
        if let Some(scrollable) = v["scrollable"].as_array().filter(|a| !a.is_empty()) {
            let hints: Vec<String> = scrollable.iter().map(|s| format!("{} ({}/{}, scrollTop={})", s["selector"].as_str().unwrap_or(""), s["height"], s["scroll_height"], s["top"])).collect();
            eprintln!("vt: внутренний скролл: {}. Виртуализированный список может показывать только текущий срез.", hints.join("; "));
        }
        if let Some(m) = v["failed"]["message"].as_str() { outln!("ОШИБКА: {m}"); }
        if !warnings.is_empty() { eprintln!("vt: warnings: {}", warnings.join("; ")); }
        Ok(run.finish_quiet(v, code))
    })
}

pub fn check(a: CheckArgs) -> Result<i32> {
    let json = a.common.json;
    with_run("check", a.common.run_name.as_deref(), a.common.group.as_deref(), false, json, |run| {
        let (w, h) = parse_wh(&viewport_of(&a.common))?;
        let url = config::resolve_url(&a.url)?;
        let name = &a.name;
        let base = format!("{}/{}.png", a.baseline_dir, name);
        let cur = run.p(&format!("shots/{name}.png"));
        let auth = auth::prepare(&a.common.auth, run)?;
        let cap = capture(run, &[Item { url, w, h, selector: a.selector.clone(), nth: a.nth, full: a.full, out: cur.clone(), ..Default::default() }], &a.common, 1.0, false, &auth, json!({}))?;
        let mut warnings = cap.warnings;
        let s = cap.shots.into_iter().next().context("пустой результат")?;
        let pcode = verdict(&a.common, std::slice::from_ref(&s), &mut warnings);
        finalize_auth(&auth, &a.common, pcode, &mut warnings);
        if pcode != 0 {
            return Ok(run.finish(json!({"error": s.error.clone().unwrap_or_else(|| "страница не прошла проверку состояния (см. warnings)".into()),
                "name": name, "warnings": warnings, "page": {"url": s.url, "http_status": s.status}}), pcode, json));
        }
        let art = json!([{"kind": "shot", "file": abs(&cur), "w": s.w, "h": s.h}]);
        if a.update || !std::path::Path::new(&base).exists() {
            if let Some(d) = std::path::Path::new(&base).parent() { std::fs::create_dir_all(d)?; }
            std::fs::copy(&cur, &base)?;
            let v = json!({"status": "baseline-created", "name": name, "baseline": abs(&base), "size": format!("{}x{}", s.w, s.h), "warnings": warnings, "artifacts": art});
            return Ok(run.finish(v, 0, json));
        }
        // байт-в-байт одинаково — декодировать и сравнивать пиксели незачем
        if matches!((std::fs::read(&base), std::fs::read(&cur)), (Ok(x), Ok(y)) if x == y) {
            return Ok(run.finish(json!({"status": "pass", "name": name, "changed_pct": 0.0, "size_mismatch": false, "identical": true,
                "baseline": abs(&base), "current": abs(&cur), "warnings": warnings, "artifacts": art}), 0, json));
        }
        let (ia, ib) = (img::load(&base)?, img::load(&cur)?);
        let d = img::diff(&ia, &ib, a.tol);
        let pct = d.ratio * 100.0;
        let pass = pct <= a.max_diff && !d.size_mismatch;
        let mut v = json!({
            "status": if pass { "pass" } else { "fail" }, "name": name,
            "changed_pct": (pct * 1000.0).round() / 1000.0, "size_mismatch": d.size_mismatch,
            "baseline": abs(&base), "current": abs(&cur), "warnings": warnings, "artifacts": art,
        });
        if !pass {
            let ov = img::resize_width(&img::overlay(&ib, &d), 1000);
            let ov_path = run.p(&format!("diff/{name}.png"));
            img::save(&ov, &ov_path, 90)?;
            let mut regs = Vec::new();
            for (i, r) in d.regions.iter().take(3).enumerate() {
                let p = run.p(&format!("diff/{name}-r{}.png", i + 1));
                let pair = img::resize_width(&img::region_pair(&ia, &ib, r, 24), 900);
                img::save(&pair, &p, 90)?;
                regs.push(json!({"x": r.x, "y": r.y, "w": r.w, "h": r.h, "px": r.px, "image": abs(&p)}));
            }
            let o = v.as_object_mut().unwrap();
            o.insert("diff_image".into(), json!(abs(&ov_path)));
            o.insert("regions".into(), json!(regs));
            o.insert("regions_total".into(), json!(d.regions.len()));
        }
        Ok(run.finish(v, if pass { 0 } else { EXIT_CHECK }, json))
    })
}

/// vt lint / vt a11y: нарушения + кадр с рамками вокруг них. exit 1, если нарушения есть.
pub fn inspect(a: InspectArgs, what: &str, selector: Option<String>) -> Result<i32> {
    let json = a.common.json;
    with_run(what, a.common.run_name.as_deref(), a.common.group.as_deref(), false, json, |run| {
        let (w, h) = parse_wh(&viewport_of(&a.common))?;
        let url = config::resolve_url(&a.url)?;
        let auth = auth::prepare(&a.common.auth, run)?;
        let out = run.p(&format!("shots/{what}.png"));
        let mut extra = json!({"full": a.full});
        if !a.no_shot { extra["out"] = json!(out); }
        if what == "lint" { extra["lint"] = json!({"rules": a.rules.as_ref().map(|r| config::list_of(&json!(r))).unwrap_or_default(), "max": a.max, "selector": selector}); }
        else { extra["a11y"] = json!({"impact": a.impact, "tags": a.tags.as_ref().map(|t| config::list_of(&json!(t)))}); }
        let mut spec = single_spec(&a.common, "inspect", &url, w, h, extra)?;
        attach_auth(&mut spec, &a.common, &auth);
        let mut warnings: Vec<String> = auth.as_ref().map(|x| x.warnings.clone()).unwrap_or_default();
        let mut v = submit_auth(run, spec, &[], &auth, &mut warnings)?;
        merge_warnings(&mut warnings, &v["warnings"]);
        let st = shot_of(&v);
        let mut code = verdict(&a.common, std::slice::from_ref(&st), &mut warnings);
        if v["failed"]["kind"] == "auth_stale" { code = EXIT_PAGE; }
        let found = v[what].as_array().map(|x| x.len()).unwrap_or(0);
        if code == 0 && found > 0 { code = EXIT_CHECK; }
        finalize_auth(&auth, &a.common, code, &mut warnings);
        v["violations"] = json!(found);
        v["warnings"] = json!(warnings);
        v["page"] = json!({"url": v["final_url"], "http_status": v["status"], "title": v["title"]});
        v["diagnostics"] = shots_diag(run, std::slice::from_ref(&st));
        if let Some(f) = v["file"].as_str().map(String::from) {
            let mut im = img::load(&f)?;
            im = img::fit_for_model(&im);
            img::save(&im, &f, 85)?;
            let (iw, ih) = im.dimensions();
            v["file"] = json!(abs(&f));
            v["artifacts"] = json!([{"kind": "shot", "file": abs(&f), "w": iw, "h": ih, "tokens": est_tokens(iw, ih)}]);
        }
        for k in ["text", "highlights", "w", "h"] { v.as_object_mut().unwrap().remove(k); }
        Ok(run.finish(v, code, json))
    })
}
