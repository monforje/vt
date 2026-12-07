//! Конфиг проекта `vt.yaml` (или `.vt/config.yaml`), ищется вверх от cwd. Ядро vt ничего не знает о проекте:
//! форма входа, учётки, тема, раскладка экранов, лимиты — только здесь. Формат свободный (неизвестные ключи не мешают),
//! схема — `vt schema config`.
use crate::errors::usage;
use anyhow::Result;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub struct Config {
    pub v: Value,
    /// Каталог, где лежит конфиг (пути внутри конфига — относительно него)
    pub root: PathBuf,
    pub file: Option<PathBuf>,
}

static CFG: OnceLock<Config> = OnceLock::new();

pub fn find(start: &Path) -> Option<PathBuf> {
    for d in start.ancestors() {
        for name in ["vt.yaml", "vt.yml", ".vt/config.yaml", ".vt/config.yml"] {
            let p = d.join(name);
            if p.is_file() { return Some(p); }
        }
    }
    None
}

pub fn load() -> Result<()> {
    let cwd = crate::util::cwd();
    let cfg = if std::env::var_os("VT_NO_CONFIG").is_some() { None } else { find(&cwd) };
    let c = match cfg {
        Some(p) => {
            let text = std::fs::read_to_string(&p).map_err(|e| usage(format!("{}: {e}", p.display())))?;
            let v: Value = serde_yaml::from_str(&text).map_err(|e| usage(format!("{}: неверный YAML: {e}", p.display())))?;
            if !v.is_object() && !v.is_null() { return Err(usage(format!("{}: конфиг должен быть словарём", p.display()))); }
            let root = p.parent().map(|d| if d.ends_with(".vt") { d.parent().unwrap_or(d) } else { d }).unwrap_or(&cwd).to_path_buf();
            Config { v: if v.is_null() { json!({}) } else { v }, root, file: Some(p) }
        }
        None => Config { v: json!({}), root: cwd, file: None },
    };
    apply_limits(&c.v);
    let _ = CFG.set(c);
    Ok(())
}

pub fn get() -> &'static Config {
    CFG.get_or_init(|| Config { v: json!({}), root: crate::util::cwd(), file: None })
}

/// "120s" | "2m" | 120 → секунды
pub fn secs(v: &Value) -> Option<u64> {
    if let Some(n) = v.as_u64() { return Some(n); }
    let s = v.as_str()?.trim();
    let (num, mul) = if let Some(x) = s.strip_suffix("ms") { (x, 0) } else if let Some(x) = s.strip_suffix('s') { (x, 1) } else if let Some(x) = s.strip_suffix('m') { (x, 60) } else if let Some(x) = s.strip_suffix('h') { (x, 3600) } else { (s, 1) };
    let n: f64 = num.trim().parse().ok()?;
    Some(if mul == 0 { (n / 1000.0).ceil() as u64 } else { (n * mul as f64) as u64 })
}

/// limits из конфига → переменные окружения (если пользователь не задал их сам)
fn apply_limits(v: &Value) {
    let l = &v["limits"];
    let set = |env: &str, val: Option<String>| {
        if let Some(val) = val { if std::env::var_os(env).is_none() { std::env::set_var(env, val); } }
    };
    set("VT_SLOTS", l["slots"].as_u64().map(|n| n.to_string()));
    set("VT_MEMORY", l["memory"].as_str().map(String::from));
    set("VT_CPUS", l["cpus"].as_f64().map(|n| n.to_string()).or_else(|| l["cpus"].as_str().map(String::from)));
    set("VT_JOB_TIMEOUT", secs(&l["job_timeout"]).map(|n| n.to_string()));
    set("VT_SLOT_TIMEOUT", secs(&l["slot_timeout"]).map(|n| n.to_string()));
}

impl Config {
    pub fn defaults(&self) -> &Value { &self.v["defaults"] }
    pub fn base_url(&self) -> Option<String> { std::env::var("VT_BASE_URL").ok().or_else(|| self.v["base_url"].as_str().map(String::from)) }
    pub fn path(&self, p: &str) -> PathBuf { let pb = PathBuf::from(p); if pb.is_absolute() { pb } else { self.root.join(pb) } }
    pub fn profile(&self, name: &str) -> Option<&Value> { self.v["auth"].get(name).filter(|p| p.is_object()) }
    /// Список из defaults: строка "a,b" или массив
    pub fn list(&self, key: &str) -> Vec<String> { list_of(&self.defaults()[key]) }
}

pub fn list_of(v: &Value) -> Vec<String> {
    match v {
        Value::String(s) => s.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect(),
        Value::Array(a) => a.iter().filter_map(|x| x.as_str().map(String::from)).collect(),
        _ => vec![],
    }
}

/// URL относительно base_url проекта: `/settings` → `https://app.localhost/settings`.
pub fn resolve_url(u: &str) -> Result<String> {
    if u.contains("://") || u.starts_with("data:") || u.starts_with("about:") { return Ok(u.to_string()); }
    match get().base_url() {
        Some(b) => Ok(format!("{}/{}", b.trim_end_matches('/'), u.trim_start_matches('/'))),
        None if u.starts_with('/') => Err(usage(format!("относительный URL {u}: задайте base_url в vt.yaml (или VT_BASE_URL)"))),
        None => Ok(format!("http://{u}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn durations() {
        assert_eq!(secs(&json!("120s")), Some(120));
        assert_eq!(secs(&json!("2m")), Some(120));
        assert_eq!(secs(&json!(30)), Some(30));
        assert_eq!(secs(&json!("1500ms")), Some(2));
    }
}
