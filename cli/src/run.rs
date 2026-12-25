//! Каталог прогона `.vt/runs/<id>/` и манифест vt/1. Каждая браузерная команда пишет артефакты только сюда,
//! поэтому параллельные агенты не перетирают друг друга.
use crate::errors::*;
use crate::util::*;
use anyhow::Result;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

pub struct Run {
    pub id: String,
    /// Путь от cwd: `.vt/runs/<id>`
    pub dir: String,
    pub cmd: String,
    group: Option<String>,
    agent: bool,
    start: Instant,
    pub mode: std::cell::RefCell<String>,
}

fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn stamp() -> String {
    let d = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let s = d.as_secs() as i64;
    let (y, m, day) = civil(s.div_euclid(86400));
    let t = s.rem_euclid(86400);
    format!("{y:04}{m:02}{day:02}-{:02}{:02}{:02}", t / 3600, t % 3600 / 60, t % 60)
}

pub fn latest_path() -> Option<PathBuf> { read_latest(Path::new(".vt/latest")) }

fn read_latest(pointer: &Path) -> Option<PathBuf> {
    #[cfg(unix)]
    let target = std::fs::read_link(pointer).ok()?;
    #[cfg(windows)]
    let target = {
        let id = std::fs::read_to_string(pointer).ok()?;
        let mut parts = Path::new(&id).components();
        if !matches!(parts.next(), Some(std::path::Component::Normal(_))) || parts.next().is_some() { return None; }
        Path::new("runs").join(id)
    };
    Some(pointer.parent()?.join(target))
}

fn update_latest(pointer: &Path, tmp: &Path, id: &str) -> std::io::Result<()> {
    #[cfg(unix)]
    std::os::unix::fs::symlink(format!("runs/{id}"), tmp)?;
    #[cfg(windows)]
    {
        use std::io::Write;
        std::fs::OpenOptions::new().write(true).create_new(true).open(tmp)?.write_all(id.as_bytes())?;
    }
    let res = std::fs::rename(tmp, pointer);
    if res.is_err() { let _ = std::fs::remove_file(tmp); }
    res
}

impl Run {
    pub fn new(cmd: &str, name: Option<&str>, group: Option<&str>, agent: bool) -> Result<Run> {
        ensure_vt()?;
        let group = group.map(String::from).or_else(|| std::env::var("VT_RUN_GROUP").ok().filter(|s| !s.is_empty()));
        if group.as_ref().is_some_and(|g| g.trim().is_empty()) { return Err(usage("нужна непустая группа")); }
        let rnd = (SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0) ^ (std::process::id() << 8)) & 0xffff;
        let id = match name {
            Some(n) => n.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' { c } else { '-' }).collect(),
            None => format!("{}-{cmd}-{rnd:04x}", stamp()),
        };
        if matches!(id.as_str(), "" | "." | ".." | "latest") { return Err(usage("некорректное имя прогона")); }
        let dir = format!(".vt/runs/{id}");
        std::fs::create_dir_all(".vt/runs")?;
        std::fs::create_dir(&dir).map_err(|e| usage(format!("не могу создать новый прогон {dir}: {e}")))?;
        // Best effort: атомарная подмена ссылки (Unix) или текстового указателя (Windows).
        let tmp = format!(".vt/.latest-{}-{}", std::process::id(), ts());
        let _ = update_latest(Path::new(".vt/latest"), Path::new(&tmp), &id);
        prune(&id);
        Ok(Run { id, dir, group, agent, cmd: cmd.into(), start: Instant::now(), mode: std::cell::RefCell::new(String::new()) })
    }

    /// Путь внутри каталога прогона (относительно cwd).
    pub fn p(&self, rel: &str) -> String { format!("{}/{rel}", self.dir) }

    /// Дополняет результат полями vt/1, пишет manifest.json и печатает. Возвращает код выхода.
    pub fn finish(&self, v: Value, code: i32, json: bool) -> i32 {
        let v = self.build(v, code);
        if self.agent {
            outln!("{}", summary(&v));
        } else if json {
            outln!("{v}");
        } else {
            let mut h = v.clone();
            let ho = h.as_object_mut().unwrap();
            for k in ["schema", "run_id", "cmd", "exit_code", "env", "duration_ms"] { ho.remove(k); }
            if ho.get("warnings").and_then(|w| w.as_array()).map(|a| a.is_empty()).unwrap_or(false) { ho.remove("warnings"); }
            emit(&h, false);
        }
        code
    }

    /// Только манифест на диск (вывод печатает сам вызывающий).
    pub fn finish_quiet(&self, v: Value, code: i32) -> i32 { self.build(v, code); code }

    fn build(&self, mut v: Value, code: i32) -> Value {
        if !v.is_object() { v = json!({ "result": v }); }
        let o = v.as_object_mut().unwrap();
        o.insert("schema".into(), json!("vt/1"));
        o.insert("run_id".into(), json!(self.id));
        o.insert("cmd".into(), json!(self.cmd));
        if let Some(g) = &self.group { o.insert("group".into(), json!(g)); }
        o.insert("ok".into(), json!(code == 0));
        o.insert("exit".into(), json!(exit_name(code)));
        o.insert("exit_code".into(), json!(code));
        o.insert("duration_ms".into(), json!(self.start.elapsed().as_millis() as u64));
        o.insert("run_dir".into(), json!(abs(&self.dir)));
        o.insert("env".into(), json!({"mode": self.mode.borrow().as_str(), "image": crate::docker::tag()}));
        o.entry("warnings").or_insert_with(|| json!([]));
        if let Ok(s) = serde_json::to_string_pretty(&v) {
            let _ = std::fs::write(self.p("manifest.json"), s);
        }
        v
    }
}

pub fn set_latest(id: Option<&str>) -> Result<()> {
    let pointer = Path::new(".vt/latest");
    if let Some(id) = id {
        update_latest(pointer, &PathBuf::from(format!(".vt/.latest-{}-{}", std::process::id(), ts())), id)?;
    } else if pointer.is_symlink() || pointer.is_file() { std::fs::remove_file(pointer)?; }
    Ok(())
}

/// Одна строка для агента. Полный vt/1 (включая логи, DOM, контекст) остаётся на диске.
pub fn summary(v: &Value) -> Value {
    let mut out = json!({"ok": v["ok"], "exit": v["exit"], "run": v["run_id"], "run_dir":v["run_dir"],
        "warnings":v["warnings"], "http_errors": v["http_errors"].as_u64().unwrap_or(0),
        "failed_requests":v["failed_requests"].as_u64().unwrap_or(0),
        "console_errors": v["console_error_count"].as_u64().unwrap_or_else(|| v["console_errors"].as_array().map_or(0, Vec::len) as u64)});
    for k in ["group","session","error","stopped","progress","reason"] {
        if let Some(x) = v.get(k) { out[k] = x.clone(); }
    }
    if let Some(ops) = v["operations"].as_array() {
        out["operations"] = json!(ops.iter().rev().take(5).rev().collect::<Vec<_>>());
    }
    if let Some(f) = v.get("failed").filter(|f| f.is_object()) {
        let mut f = f.clone();
        if let Some(o) = f.as_object_mut() { o.remove("visible_on_page"); o.remove("url"); }
        out["failed"] = f;
    }
    if let Some(soft) = v["soft_failures"].as_array() {
        out["soft_failures"] = json!(soft.iter().take(3).map(|s| {
            let mut s = s.clone();
            if let Some(o) = s.as_object_mut() { o.remove("candidates"); }
            s
        }).collect::<Vec<_>>());
    }
    let shots: Vec<_> = v["artifacts"].as_array().into_iter().flatten().filter(|a| a["kind"] == "shot").map(|a| &a["file"]).collect();
    if !shots.is_empty() { out["shots"] = json!(shots); }
    out
}

/// Автоуборка: держим последние VT_KEEP_RUNS (по умолчанию 200) прогонов, старые удаляем. 0 — не трогать.
/// Прогоны младше часа не удаляются никогда: их может читать параллельный агент.
fn prune(current: &str) {
    let keep = crate::slots::env_num("VT_KEEP_RUNS", 200) as usize;
    if keep == 0 { return; }
    let Ok(rd) = std::fs::read_dir(".vt/runs") else { return };
    let mut list: Vec<(SystemTime, std::path::PathBuf)> = rd.flatten().filter(|e| e.path().is_dir() && e.file_name() != current)
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).collect();
    if list.len() < keep { return; }
    list.sort_by(|a, b| b.0.cmp(&a.0));
    let hour_ago = SystemTime::now() - std::time::Duration::from_secs(3600);
    for (t, p) in list.into_iter().skip(keep) {
        if t < hour_ago { let _ = std::fs::remove_dir_all(p); }
    }
}

/// Манифест для ошибки, случившейся вне прогона (usage, infra): всегда в stdout при --json.
pub fn error_manifest(cmd: &str, code: i32, msg: &str) -> Value {
    json!({"schema": "vt/1", "cmd": cmd, "ok": false, "exit": exit_name(code), "exit_code": code, "error": msg, "warnings": []})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_dates() {
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(20_775), (2026, 11, 18));
        assert_eq!(civil(19_782), (2024, 2, 29));
    }

    #[test]
    fn latest_pointer_can_be_replaced() {
        let root = std::env::temp_dir().join(format!("vt-test-latest-{}-{}", std::process::id(), ts()));
        std::fs::create_dir(&root).unwrap();
        let pointer = root.join("latest");
        let tmp = root.join("tmp");
        update_latest(&pointer, &tmp, "first").unwrap();
        update_latest(&pointer, &tmp, "second").unwrap();
        assert_eq!(read_latest(&pointer), Some(root.join("runs/second")));
        std::fs::remove_file(pointer).unwrap();
        std::fs::remove_dir(root).unwrap();
    }

    #[test]
    fn summary_preserves_failure_context() {
        let m = json!({"ok":false,"run_id":"test","failed":{"actor":"staff","step":2,"reason":"element_disabled",
            "visible_on_page":["a"],"url":"https://example.test/private"},"warnings":["auth_stale"]});
        let v = summary(&m);
        assert_eq!(v["run"], "test");
        assert_eq!(v["failed"], json!({"actor":"staff","step":2,"reason":"element_disabled"}));
        assert_eq!(v["warnings"], m["warnings"]);
        assert_eq!(summary(&error_manifest("flow", 2, "bad key"))["error"], "bad key");
    }

    #[test]
    fn exit_names() {
        assert_eq!(exit_name(0), "ok");
        assert_eq!(exit_name(3), "page_error");
        assert_eq!(exit_name(5), "slot_timeout");
    }
}
