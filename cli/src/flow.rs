//! `vt flow` / `vt guide` / `vt login`: сценарий (YAML или JSON) → серия действий в браузере, скриншоты,
//! опционально — собранное руководство (PDF/HTML). Раскрытие и проверка — scenario.rs, исполнение — docker/capture.cts.
use crate::auth;
use crate::cap::{self, push_unique, Common};
use crate::config;
use crate::errors::*;
use crate::img;
use crate::run::Run;
use crate::scenario;
use crate::util::*;
use anyhow::{Context, Result};
use clap::Args;
use serde_json::{json, Value};

#[derive(Args)]
pub struct FlowArgs {
    /// Файл сценария (.yaml / .yml / .json)
    pub file: String,
    /// Краткая строка JSON, полный манифест остаётся на диске
    #[arg(long, conflicts_with = "json")]
    pub agent: bool,
    /// Продолжать работу на вкладке vt session start <имя>
    #[arg(long)]
    pub session: Option<String>,
    /// Шаг с единицы после include/each/repeat. Пропущенные действия не выполняются
    #[arg(long, requires = "session")]
    pub from_step: Option<usize>,
    /// Именованная сессия и так сохраняется до stop, в том числе при ошибке
    #[arg(long, requires = "session")]
    pub keep_on_error: bool,
    /// Базовый URL для относительных goto (перекрывает base_url из файла и vt.yaml)
    #[arg(long)]
    pub base_url: Option<String>,
    /// Выполнять шаги с destructive: true (без флага сценарий останавливается перед таким шагом)
    #[arg(long)]
    pub allow_destructive: bool,
    /// Каталог скриншотов (по умолчанию .vt/runs/<id>/shots)
    #[arg(long)]
    pub out_dir: Option<String>,
    /// Неизвестные ключи и предупреждения проверки — ошибка до запуска (exit 2)
    #[arg(long)]
    pub strict: bool,
    /// Переменная сценария: --var name=value (доступна как {{name}})
    #[arg(long = "var", value_name = "NAME=VALUE")]
    pub vars: Vec<String>,
    #[command(flatten)]
    pub common: Common,
}

#[derive(Args)]
pub struct GuideArgs {
    #[command(flatten)]
    pub flow: FlowArgs,
    /// Макет для "vt guide build layout.yaml --from-run ID"
    #[arg(requires = "from_run")]
    pub layout: Option<String>,
    /// Собрать документ из сохранённых кадров, без выполнения шагов
    #[arg(long)]
    pub from_run: Option<String>,
    /// Куда сохранить руководство: .pdf или .html
    #[arg(short, long, default_value = ".vt/guide.pdf")]
    pub out: String,
    /// Заголовок (по умолчанию title из сценария)
    #[arg(long)]
    pub title: Option<String>,
}

#[derive(clap::Subcommand)]
pub enum SessionCmd {
    /// Зарезервировать имя в текущем проекте и при необходимости запустить serve
    Start { name: String },
    /// Снять дерево текущей вкладки
    Snap { name: String, #[arg(long)] dom: bool },
    /// Явно выполнить один клик на текущей вкладке
    Click { name: String, selector: String, #[arg(long)] nth: Option<u32> },
    /// Закрыть все контексты этой сессии
    Stop { name: String },
}

pub fn session(cmd: SessionCmd) -> Result<i32> {
    let (name, op, steps) = match cmd {
        SessionCmd::Start { name } => (name, "start", json!([])),
        SessionCmd::Stop { name } => (name, "stop", json!([])),
        SessionCmd::Snap { name, dom } => (name, "inspect", json!([{"snap":{"dom":dom}}])),
        SessionCmd::Click { name, selector, nth } => {
            let mut click = json!({"selector":selector});
            if let Some(n) = nth { click["nth"] = json!(n); }
            (name, "inspect", json!([{"click":click}]))
        }
    };
    if name.trim().is_empty() { return Err(usage("нужно имя сессии")); }
    if op == "start" && !crate::docker::serve_running() {
        if crate::docker::serve_exists_any() { return Err(infra("запущен другой vt serve, проверьте vt serve status")); }
        crate::docker::serve_start()?;
    }
    cap::with_run("session", None, None, false, true, |run| {
        let spec = json!({"mode":"flow","session":name,"session_op":op,"steps":steps});
        let v = cap::submit_env(run, spec, &[])?;
        let code = if v["ok"] == true { 0 } else { EXIT_CHECK };
        Ok(run.finish(v, code, true))
    })
}

pub fn flow(a: FlowArgs) -> Result<i32> { run(a, None, None) }

pub fn guide(a: GuideArgs) -> Result<i32> {
    let Some(id) = a.from_run else { return run(a.flow, Some(a.out), a.title); };
    let layout = match (a.flow.file.as_str(), a.layout.as_deref()) {
        ("build", Some(file)) => file,
        (_, None) => &a.flow.file,
        _ => return Err(usage("vt guide build layout.yaml --from-run ID")),
    };
    // Сначала latest, потом создание нового прогона.
    let dir = crate::ops::run_path(&id)?;
    let source: Value = serde_json::from_slice(&std::fs::read(dir.join("manifest.json"))?)?;
    let shots = source["shots"].as_array().filter(|s| !s.is_empty()).ok_or_else(|| usage("в прогоне нет кадров flow"))?;
    let ext = match a.out.rsplit('.').next() {
        Some(ext @ ("html" | "htm" | "pdf")) => ext,
        _ => return Err(usage("выберите .html или .pdf")),
    };
    let mut g: Value = serde_yaml::from_str(&std::fs::read_to_string(layout)?)?;
    if !g.is_object() { return Err(usage("макет должен быть словарём с pages")); }
    if let Some(title) = a.title { g["title"] = json!(title); }
    cap::with_run("guide", a.flow.common.run_name.as_deref(), a.flow.common.group.as_deref(), a.flow.agent, a.flow.common.json, |run| {
        let staged = run.p(&format!("guide.{ext}"));
        g["out"] = json!(staged);
        let spec = json!({"mode":"guide_build","guide":g,"shots":shots});
        cap::submit_env(run, spec, &[])?;
        if let Some(p) = std::path::Path::new(&a.out).parent() { std::fs::create_dir_all(p)?; }
        std::fs::copy(&staged, &a.out)?;
        Ok(run.finish(json!({"guide":abs(&a.out),"from_run":source["run_id"],
            "artifacts":[{"kind":"guide","file":abs(&a.out)}]}), 0, a.flow.common.json))
    })
}

fn run(a: FlowArgs, guide_out: Option<String>, title: Option<String>) -> Result<i32> {
    let json = a.common.json;
    let name = a.common.run_name.clone();
    cap::with_run(if guide_out.is_some() { "guide" } else { "flow" }, name.as_deref(), a.common.group.clone().as_deref(), a.agent, json, |run| run_inner(run, a, guide_out, title))
}

pub fn cli_vars(list: &[String]) -> Result<Vec<(String, String)>> {
    list.iter().map(|s| s.split_once('=').map(|(k, v)| (k.trim().to_string(), v.to_string())).ok_or_else(|| usage(format!("--var: нужен формат name=value, получено {s}")))).collect()
}

/// Проверка сценария: ошибки — всегда exit 2 до запуска; предупреждения — в warnings (со --strict — тоже exit 2).
pub fn check_scenario(spec: &Value, strict: bool) -> Result<Vec<String>> {
    let plugins: Vec<String> = scenario::plugins().into_iter().map(|p| p.0).collect();
    let (errs, warns) = scenario::lint(spec, &plugins);
    if !errs.is_empty() { return Err(usage(format!("сценарий не прошёл проверку:\n  {}", errs.join("\n  ")))); }
    if strict && !warns.is_empty() { return Err(usage(format!("--strict: {}", warns.join("; ")))); }
    Ok(warns)
}

pub fn env_vars(spec: &Value) -> Vec<String> {
    let mut vars = Vec::new();
    collect_vars(spec, &mut vars);
    vars.sort();
    vars.dedup();
    vars
}

fn run_inner(run: &Run, a: FlowArgs, guide_out: Option<String>, title: Option<String>) -> Result<i32> {
    let json = a.json_flag();
    let mut spec = scenario::load(&a.file, &cli_vars(&a.vars)?)?;
    let mut warnings = check_scenario(&spec, a.strict)?;
    // Внутренние поля управления приходят только из CLI.
    for k in ["session", "session_op", "from_step", "allow_destructive", "storage_in", "storage_out", "save_state"] {
        spec.as_object_mut().unwrap().remove(k);
    }
    if let Some(name) = &a.session {
        if name.trim().is_empty() { return Err(usage("нужно имя сессии")); }
        if a.common.trace || a.common.video.is_some() { return Err(usage("trace и video требуют закрытия контекста, запустите без --session")); }
        spec["session"] = json!(name);
        if let Some(from) = a.from_step {
            let steps = spec["steps"].as_array().unwrap();
            if from == 0 || from > steps.len() { return Err(usage(format!("--from-step должен быть в диапазоне 1..={}", steps.len()))); }
            if steps.iter().any(|s| s.get("matrix").is_some()) { return Err(usage("продолжение matrix не поддерживается, вынесите её в отдельный flow")); }
            spec["from_step"] = json!(from);
        }
    }
    let file_routes = spec["routes"].as_array().cloned().unwrap_or_default();
    let cfg = config::get();
    // контекст: тема, localStorage, заголовки, готовность, моки… (флаги перекрывают vt.yaml)
    cap::ctx_fields(&a.common, &mut spec)?;
    let o = spec.as_object_mut().unwrap();
    if !file_routes.is_empty() { let mut r = file_routes; r.extend(o.get("routes").and_then(|x| x.as_array()).cloned().unwrap_or_default()); o.insert("routes".into(), json!(r)); }
    o.insert("mode".into(), json!("flow"));
    if let Some(v) = a.base_url.clone().or_else(|| if o.contains_key("base_url") { None } else { cfg.base_url() }) { o.insert("base_url".into(), json!(v)); }
    let vp = a.common.viewport.clone().or_else(|| o.get("viewport").and_then(|v| v.as_str()).map(String::from)).or_else(|| cfg.defaults()["viewport"].as_str().map(String::from));
    if let Some(v) = vp { parse_wh(&v)?; o.insert("viewport".into(), json!(v)); }
    for k in ["viewports", "themes"] { if !o.contains_key(k) { let d = cfg.list(k); if !d.is_empty() { o.insert(k.into(), json!(d)); } } }
    if let Some(v) = a.common.scale { o.insert("scale".into(), json!(v)); }
    if let Some(t) = o.get("job_timeout").and_then(config::secs) { o.insert("job_timeout".into(), json!(t)); }
    let out_dir = a.out_dir.clone().unwrap_or_else(|| run.p("shots"));
    if !inside_cwd(&out_dir) { return Err(usage(format!("--out-dir {out_dir}: должен быть внутри текущего каталога (контейнер видит только его)"))); }
    o.insert("out_dir".into(), json!(out_dir));
    if a.allow_destructive { o.insert("allow_destructive".into(), json!(true)); }
    let auth_arg = a.common.auth.clone().or_else(|| o.get("auth").and_then(|v| v.as_str()).map(String::from));
    if o.contains_key("actors") && auth_arg.is_some() {
        return Err(usage("задайте auth для каждого участника в actors, без общего --auth"));
    }
    // Отдельная временная копия состояния на роль. Auth удалит её и при раннем выходе.
    let mut actor_auth = Vec::new();
    for (i, (name, actor)) in o.get_mut("actors").and_then(Value::as_object_mut).into_iter().flatten().enumerate() {
        let profile = actor["auth"].as_str().map(String::from);
        if let Some(au) = auth::prepare_for(&profile, run, &format!("actor-{i}-"))? {
            if !au.existed {
                au.can_relogin().map_err(|why| usage(format!("actor {name}: {why}")))?;
                cap::relogin(run, &au)?;
            }
            actor["storage_in"] = json!(au.staged_in_path());
            warnings.extend(au.warnings.clone());
            actor_auth.push(au);
        }
    }
    let auth = auth::prepare(&auth_arg, run)?;
    if let Some(au) = &auth {
        o.insert("auth".into(), json!(au.name));
        if let Some(i) = &au.staged_in { o.insert("storage_in".into(), json!(i)); }
        o.insert("storage_out".into(), json!(au.staged_out));
        o.insert("save_state".into(), json!(a.common.save_auth || !au.existed));
        warnings.extend(au.warnings.clone());
    }
    let mut final_guide: Option<String> = None;
    if let Some(out) = guide_out {
        // контейнер пишет только в cwd: вне его — через каталог прогона, затем копируем
        let staged = if inside_cwd(&out) { out.clone() } else {
            final_guide = Some(out.clone());
            run.p(&format!("guide.{}", out.rsplit('.').next().filter(|e| e.len() <= 4).unwrap_or("pdf")))
        };
        let g = o.entry("guide").or_insert_with(|| json!({}));
        if !g.is_object() { *g = json!({}); }
        g["out"] = json!(staged);
        if let Some(t) = title { g["title"] = json!(t); }
    } else if o.get("guide").is_some() {
        // guide: в файле без `vt guide` — по умолчанию кладём в каталог прогона
        if o["guide"]["out"].is_null() { o["guide"]["out"] = json!(run.p("guide.pdf")); }
        // out из файла вне проекта: собираем в каталоге прогона и копируем сами (как с -o), а не пишем из контейнера
        let out = o["guide"]["out"].as_str().unwrap_or("").to_string();
        let out = if let Some(rest) = out.strip_prefix("~/") { crate::docker::home().join(rest).display().to_string() } else { out };
        if !inside_cwd(&out) {
            final_guide = Some(out.clone());
            o["guide"]["out"] = json!(run.p(&format!("guide.{}", out.rsplit('.').next().filter(|e| e.len() <= 4).unwrap_or("pdf"))));
        }
    }

    let start = a.from_step.unwrap_or(1) - 1;
    let vars = env_vars(&json!({"steps": &spec["steps"].as_array().unwrap()[start..], "base_url": spec["base_url"], "routes": spec["routes"], "headers": spec["headers"]}));
    let missing: Vec<&String> = vars.iter().filter(|n| std::env::var_os(n).is_none()).collect();
    if !missing.is_empty() {
        return Err(usage(format!("в сценарии используются ${{…}}, но не заданы переменные окружения: {}", missing.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", "))));
    }
    let mut v = cap::submit_auth(run, spec, &vars, &auth, &mut warnings)?;
    cap_warnings(&mut warnings, &v["warnings"]);
    // пути → абсолютные, кадры → artifacts; пустой кадр — по пикселям
    let mut arts = Vec::new();
    if let Some(shots) = v["shots"].as_array_mut() {
        for s in shots {
            if let Some(f) = s["file"].as_str().map(String::from) {
                if let Ok(im) = img::load(&f) { if img::is_blank(&im) { push_unique(&mut warnings, format!("blank_frame: {} (шаг {})", abs(&f), s["step"])); } }
                s["file"] = json!(abs(&f));
                let (w, h) = (s["w"].as_u64().unwrap_or(0) as u32, s["h"].as_u64().unwrap_or(0) as u32);
                let mut art = json!({"kind": "shot", "file": abs(&f), "w": w, "h": h, "tokens": est_tokens(w, h), "step": s["step"]});
                for k in ["viewport", "theme", "anchors", "anchor_units", "actor"] { if !s[k].is_null() { art[k] = s[k].clone(); } }
                arts.push(art);
            }
        }
    }
    for s in v["snaps"].as_array_mut().into_iter().flatten() { if let Some(f) = s["file"].as_str().map(String::from) { s["file"] = json!(abs(&f)); arts.push(json!({"kind": "snap", "file": abs(&f), "step": s["step"]})); } }
    if let Some(g) = v["guide"].as_str() {
        let g = g.to_string();
        if let Some(dest) = final_guide {
            if let Some(d) = std::path::Path::new(&dest).parent().filter(|d| !d.as_os_str().is_empty()) { std::fs::create_dir_all(d)?; }
            std::fs::copy(&g, &dest).with_context(|| format!("не могу записать {dest}"))?;
            let _ = std::fs::remove_file(&g);
            v["guide"] = json!(abs(&dest));
        } else {
            v["guide"] = json!(abs(&g));
        }
        arts.push(json!({"kind": "guide", "file": v["guide"]}));
    }
    if let Some(t) = v["trace"].as_str().map(String::from) { v["trace"] = json!(abs(&t)); arts.push(json!({"kind": "trace", "file": abs(&t)})); }
    for k in ["screenshot", "dom"] {
        if let Some(f) = v["failed"][k].as_str() { v["failed"][k] = json!(abs(f)); }
    }
    if let Some(st) = v["stopped"]["step"].as_u64() {
        push_unique(&mut warnings, format!("stopped_before_destructive: шаг {st} и дальше не выполнены (нужен --allow-destructive)"));
    }
    let ok = v["ok"].as_bool() == Some(true);
    let stale = warnings.iter().any(|w| w == "auth_stale") && !ok || v["failed"]["kind"] == "auth_stale";
    if stale { push_unique(&mut warnings, "auth_stale"); }
    // 3 — страница/сеть/протухший вход; 1 — проверка сценария не прошла; 2 — ошибка в сценарии
    let mut code = if ok { 0 } else if stale || v["failed"]["kind"] == "page" { EXIT_PAGE } else if v["failed"]["kind"] == "usage" { EXIT_USAGE } else if v["failed"]["kind"] == "infra" { EXIT_INFRA } else { EXIT_CHECK };
    if code == 0 {
        let fo = a.common.fail_on.clone().or_else(|| cfg.defaults()["fail_on"].as_str().map(String::from)).unwrap_or_default();
        let set: Vec<&str> = fo.split(',').map(str::trim).collect();
        if set.contains(&"http") && v["http_errors"].as_u64().unwrap_or(0) + v["failed_requests"].as_u64().unwrap_or(0) > 0 { code = EXIT_CHECK; }
        if set.contains(&"console") && v["console_errors"].as_array().map(|a| !a.is_empty()).unwrap_or(false) { code = EXIT_CHECK; }
        if set.contains(&"blank") && warnings.iter().any(|w| w.starts_with("blank_")) { code = EXIT_CHECK; }
        if set.contains(&"overlay") && warnings.iter().any(|w| w.starts_with("dev_error_overlay")) { code = EXIT_CHECK; }
        if set.contains(&"lint") && v["lint"].as_array().map(|a| !a.is_empty()).unwrap_or(false) { code = EXIT_CHECK; }
        if set.contains(&"a11y") && v["a11y"].as_array().map(|a| !a.is_empty()).unwrap_or(false) { code = EXIT_CHECK; }
    }
    if code == EXIT_CHECK && ok { v["reason"] = json!("fail_on"); }
    if let Some(au) = &auth {
        if let Some(n) = au.promote(a.common.save_auth, ok, stale) { warnings.push(n); }
    }
    let list = |k: &str| v[k].as_array().cloned().unwrap_or_default();
    let console: Vec<Value> = list("console_errors").into_iter().map(|t| json!({"level": "error", "text": t})).collect();
    v["diagnostics"] = cap::diagnostics(run, list("http_error_list"), list("failed_list"), v["aborted_requests"].as_u64().unwrap_or(0), console, list("lint"), list("a11y"));
    v["artifacts"] = json!(arts);
    v["context"] = json!({"viewport": v.get("viewport").cloned().unwrap_or(Value::Null), "theme": cap::theme_of(&a.common), "auth": auth_arg});
    v["warnings"] = json!(warnings);
    Ok(run.finish(v, code, json))
}

fn cap_warnings(w: &mut Vec<String>, v: &Value) { for x in v.as_array().cloned().unwrap_or_default() { if let Some(s) = x.as_str() { push_unique(w, s); } } }

impl FlowArgs { fn json_flag(&self) -> bool { self.common.json } }

/// vt login <профиль>: войти по сценарию из vt.yaml (auth.<профиль>.login) и сохранить состояние.
pub fn login(profile: String, json: bool) -> Result<i32> {
    cap::with_run("login", None, None, false, json, |run| {
        let a = auth::prepare(&Some(profile.clone()), run)?.context("нет профиля")?;
        a.can_relogin().map_err(usage)?;
        cap::relogin(run, &a)?;
        let _ = std::fs::remove_file(a.staged_in_path());
        Ok(run.finish(json!({"profile": profile, "file": abs(&a.dest), "warnings": [format!("auth_saved: {}", a.dest)]}), 0, json))
    })
}

/// Имена `${VAR}` во всех строках значения.
fn collect_vars(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s) => {
            let mut rest = s.as_str();
            while let Some(i) = rest.find("${") {
                rest = &rest[i + 2..];
                if let Some(j) = rest.find('}') {
                    let n = &rest[..j];
                    if !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !n.starts_with(|c: char| c.is_ascii_digit()) {
                        out.push(n.to_string());
                    }
                    rest = &rest[j..];
                }
            }
        }
        Value::Array(a) => a.iter().for_each(|x| collect_vars(x, out)),
        Value::Object(m) => m.values().for_each(|x| collect_vars(x, out)),
        _ => {}
    }
}
