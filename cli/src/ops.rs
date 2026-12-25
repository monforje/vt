//! Обслуживание: vt ps (контейнеры, слоты, serve), vt gc (старые прогоны, сироты, образы), vt diff-run (два прогона).
use crate::cap::with_run;
use crate::docker;
use crate::errors::*;
use crate::img;
use crate::util::*;
use anyhow::Result;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

fn docker_lines(args: &[&str]) -> Vec<String> {
    Command::new("docker").args(args).output().map(|o| String::from_utf8_lossy(&o.stdout).lines().map(String::from).collect()).unwrap_or_default()
}

pub fn ps(json_out: bool) -> Result<i32> {
    let repo = docker::repo();
    let mut rows = Vec::new();
    let scope = crate::platform::pid_scope();
    let fmt = "{{.Names}}\t{{.Image}}\t{{.RunningFor}}\t{{.Label \"vt.owner\"}}\t{{.Label \"vt.cwd\"}}\t{{.Label \"vt.role\"}}\t{{.Label \"vt.pidns\"}}";
    for l in docker_lines(&["ps", "--format", fmt]) {
        let f: Vec<&str> = l.split('\t').collect();
        if f.len() < 7 || !f[1].starts_with(&repo) { continue; }
        let role = if !f[5].is_empty() { f[5].to_string() } else if f[0].starts_with("vt-job") { "job".into() } else if f[0].starts_with("vt-server") { "serve".into() } else { "mcp/other".into() };
        let alive = docker::owner_alive(f[3], f[6], scope.as_deref());
        rows.push(json!({"name": f[0], "role": role, "image": f[1], "running_for": f[2], "owner_pid": f[3], "owner_alive": alive, "cwd": f[4]}));
    }
    let names: Vec<String> = rows.iter().filter_map(|r| r["name"].as_str().map(String::from)).collect();
    if !names.is_empty() {
        let mut args = vec!["stats", "--no-stream", "--format", "{{.Name}}\t{{.MemUsage}}\t{{.CPUPerc}}"];
        args.extend(names.iter().map(String::as_str));
        for l in docker_lines(&args) {
            let f: Vec<&str> = l.split('\t').collect();
            if let Some(r) = rows.iter_mut().find(|r| r["name"] == f[0]) { r["mem"] = json!(f.get(1)); r["cpu"] = json!(f.get(2)); }
        }
    }
    // слоты: занятость проверяем пробным flock
    let dir = docker::home().join(".cache/vibe-harness/vt/slots");
    let n = crate::slots::count();
    let busy = (0..n).filter(|i| std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(dir.join(format!("{i}.lock")))
        .map(|f| match f.try_lock() { Ok(()) => { let _ = f.unlock(); false } Err(_) => true }).unwrap_or(false)).count();
    let serve = if docker::serve_running() { docker::serve_status().and_then(|s| serde_json::from_str::<Value>(&s).ok()).unwrap_or(json!("running")) } else { json!(null) };
    let orphans = rows.iter().filter(|r| r["owner_alive"] == json!(false)).count();
    let v = json!({"containers": rows, "slots": {"total": n, "busy": busy}, "serve": serve, "orphans": orphans});
    emit(&v, json_out);
    Ok(0)
}

fn dur_secs(s: &str) -> Result<u64> {
    let s = s.trim();
    if let Some(d) = s.strip_suffix('d') { return d.parse::<u64>().map(|n| n * 86400).map_err(|_| usage(format!("--older {s}: нужен формат 7d / 12h / 30m"))); }
    crate::config::secs(&json!(s)).ok_or_else(|| usage(format!("--older {s}: нужен формат 7d / 12h / 30m")))
}

fn manifest(path: &Path) -> Option<Value> {
    serde_json::from_slice(&std::fs::read(path.join("manifest.json")).ok()?).ok()
}

fn directories() -> Vec<(std::time::SystemTime, PathBuf)> {
    let mut list: Vec<_> = std::fs::read_dir(".vt/runs").into_iter().flatten().flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| (e.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH), e.path())).collect();
    list.sort_by(|a, b| b.cmp(a));
    list
}

pub fn runs(group: Option<String>, limit: usize, json_out: bool) -> Result<i32> {
    let rows: Vec<Value> = directories().iter().filter_map(|(_, p)| manifest(p))
        .filter(|v| group.as_ref().is_none_or(|g| v["group"].as_str() == Some(g)))
        .take(limit).map(|v| json!({"run_id":v["run_id"], "cmd":v["cmd"], "group":v["group"], "exit":v["exit"],
            "duration_ms":v["duration_ms"], "run_dir":v["run_dir"]})).collect();
    emit(&json!({"runs": rows}), json_out);
    Ok(0)
}

#[derive(clap::Args)]
pub struct Inspect {
    /// Только ошибка и soft-сбои
    #[arg(long)] error: bool,
    /// Снимки прогона
    #[arg(long)] shots: bool,
    /// Последние N шагов
    #[arg(long)] steps: Option<usize>,
    /// Ошибки HTTP и сети
    #[arg(long)] network_errors: bool,
    /// Журнал консоли
    #[arg(long)] console: bool,
    #[arg(long)] json: bool,
}

pub fn inspect(id: &str, a: Inspect) -> Result<i32> {
    let dir = run_path(id)?;
    let v = manifest(&dir).ok_or_else(|| usage(format!("нет манифеста прогона {id}")))?;
    let mut out = json!({"run_id":v["run_id"],"run_dir":v["run_dir"],"exit":v["exit"]});
    if !(a.error || a.shots || a.steps.is_some() || a.network_errors || a.console) { out = crate::run::summary(&v); }
    if a.error {
        for key in ["error","failed","soft_failures","warnings","reason"] {
            if let Some(value) = v.get(key) { out[key] = value.clone(); }
        }
    }
    if a.shots { out["shots"] = json!(v["artifacts"].as_array().into_iter().flatten().filter(|a| a["kind"] == "shot").collect::<Vec<_>>()); }
    if let Some(n) = a.steps {
        let steps = v["steps"].as_array().map_or(&[][..], |s| &s[s.len().saturating_sub(n)..]);
        out["steps"] = json!(steps);
    }
    if a.network_errors {
        out["network_errors"] = json!(jsonl(&dir.join("network.jsonl")).into_iter().filter(|e| e["status"].as_u64().unwrap_or(0) >= 400 || (e["error"].is_string() && e["aborted"] != true)).collect::<Vec<_>>());
    }
    if a.console { out["console"] = jsonl(&dir.join("console.jsonl")).into(); }
    emit(&out, a.json);
    Ok(0)
}

pub fn gc(keep: Option<usize>, older: Option<String>, group: Option<String>, dry: bool, images: bool, json_out: bool) -> Result<i32> {
    if group.as_ref().is_some_and(|g| g.trim().is_empty()) { return Err(usage("нужна непустая группа")); }
    let older = older.map(|o| dur_secs(&o)).transpose()?;
    let keep = keep.unwrap_or_else(|| if group.is_none() { 20 } else if older.is_some() { usize::MAX } else { 0 });
    let latest = crate::run::latest_path();
    let all = directories();
    let list: Vec<_> = all.iter().filter(|(_, p)| group.as_ref().is_none_or(|g| {
        manifest(p).is_some_and(|v| v["group"].as_str() == Some(g) && v["run_id"].as_str() == p.file_name().and_then(|x| x.to_str()))
    })).collect();
    let now = std::time::SystemTime::now();
    let mut removed = Vec::new();
    let mut freed = 0u64;
    for (i, (t, p)) in list.iter().copied().enumerate() {
        let age = now.duration_since(*t).map(|d| d.as_secs()).unwrap_or(0);
        if (group.is_none() && latest.as_ref() == Some(p)) || p.join(".alive").exists() { continue; }
        if i >= keep || older.map(|o| age > o).unwrap_or(false) {
            freed += dir_size(p);
            removed.push(p.display().to_string());
            if !dry { std::fs::remove_dir_all(p)?; }
        }
    }
    // сироты: контейнеры vt без живого клиента
    if !dry && group.is_none() { docker::reap_orphans(); }
    if !dry && latest.as_ref().is_some_and(|p| removed.contains(&p.display().to_string())) && crate::run::latest_path() == latest {
        let next = all.iter().find(|(_, p)| p.is_dir() && p.join("manifest.json").is_file());
        crate::run::set_latest(next.and_then(|(_, p)| p.file_name()?.to_str()))?;
    }
    let mut imgs = Vec::new();
    if images {
        let keep_tags = [docker::tag(), docker::latest()];
        for l in docker_lines(&["images", &docker::repo(), "--format", "{{.Repository}}:{{.Tag}}"]) {
            if !keep_tags.contains(&l) {
                imgs.push(l.clone());
                if !dry { let _ = Command::new("docker").args(["rmi", &l]).output(); }
            }
        }
    }
    let v = json!({"dry_run": dry, "runs_removed": removed.len(), "runs_kept": list.len() - removed.len(), "freed_mb": (freed as f64 / 1048576.0 * 10.0).round() / 10.0,
        "images_removed": imgs, "removed": removed});
    emit(&v, json_out);
    Ok(0)
}

fn dir_size(p: &Path) -> u64 {
    std::fs::read_dir(p).map(|r| r.flatten().map(|e| { if e.path().is_symlink() { return 0; } let m = e.metadata(); if e.path().is_dir() { dir_size(&e.path()) } else { m.map(|m| m.len()).unwrap_or(0) } }).sum()).unwrap_or(0)
}

pub fn run_path(s: &str) -> Result<PathBuf> {
    let missing = || usage(format!("прогон {s} не найден (id из .vt/runs, путь или latest)"));
    let p = if s == "latest" { crate::run::latest_path().ok_or_else(missing)? } else if Path::new(s).components().count() == 1 && Path::new(".vt/runs").join(s).is_dir() { Path::new(".vt/runs").join(s) } else { PathBuf::from(s) };
    let p = std::fs::canonicalize(&p).map_err(|_| missing())?;
    Ok(p)
}

fn pngs(root: &Path, dir: &Path, out: &mut BTreeSet<String>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() { pngs(root, &p, out); } else if p.extension().map(|x| x == "png").unwrap_or(false) {
            out.insert(p.strip_prefix(root).unwrap_or(&p).display().to_string());
        }
    }
}

fn jsonl(p: &Path) -> Vec<Value> {
    std::fs::read_to_string(p).map(|t| t.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()).unwrap_or_default()
}

fn net_keys(dir: &Path) -> BTreeSet<String> {
    jsonl(&dir.join("network.jsonl")).iter().filter(|e| e["url"].is_string() && e["aborted"] != json!(true)).map(|e| {
        let u = e["url"].as_str().unwrap_or("");
        let path = u.split_once("://").map(|(_, r)| r.split_once('/').map(|(_, p)| format!("/{p}")).unwrap_or("/".into())).unwrap_or(u.to_string());
        let path = path.split('?').next().unwrap_or("").to_string();
        format!("{} {} {}", e["method"].as_str().unwrap_or("?"), path, e["status"].as_u64().map(|s| s.to_string()).unwrap_or_else(|| e["error"].as_str().unwrap_or("?").to_string()))
    }).collect()
}

fn console_keys(dir: &Path) -> BTreeSet<String> {
    jsonl(&dir.join("console.jsonl")).iter().filter(|e| e["level"] != "warning").map(|e| e["text"].as_str().unwrap_or("").chars().take(160).collect()).collect()
}

/// vt diff-run A B: кадры по имени (пиксельный дифф), разница сети и консоли.
pub fn diff_run(a: String, b: String, tol: u8, max_diff: f64, json_out: bool) -> Result<i32> {
    // пути — до создания прогона: Run::new перенаправит .vt/latest на сам diff-run
    let (pa, pb) = (run_path(&a)?, run_path(&b)?);
    with_run("diff-run", None, None, false, json_out, |run| {
        let (mut sa, mut sb) = (BTreeSet::new(), BTreeSet::new());
        pngs(&pa, &pa.join("shots"), &mut sa);
        pngs(&pb, &pb.join("shots"), &mut sb);
        let mut frames = Vec::new();
        let mut changed = 0;
        for f in sa.intersection(&sb) {
            let (ia, ib) = (img::load(&pa.join(f).display().to_string())?, img::load(&pb.join(f).display().to_string())?);
            let d = img::diff(&ia, &ib, tol);
            let pct = (d.ratio * 100.0 * 1000.0).round() / 1000.0;
            let bad = pct > max_diff || d.size_mismatch;
            let mut fr = json!({"frame": f, "changed_pct": pct, "size_mismatch": d.size_mismatch, "status": if bad { "changed" } else { "same" }});
            if bad {
                changed += 1;
                let out = run.p(&format!("diff/{}", f.replace('/', "__")));
                img::save(&img::resize_width(&img::overlay(&ib, &d), 1000), &out, 90)?;
                fr["diff_image"] = json!(abs(&out));
            }
            frames.push(fr);
        }
        let only_a: Vec<&String> = sa.difference(&sb).collect();
        let only_b: Vec<&String> = sb.difference(&sa).collect();
        let (na, nb) = (net_keys(&pa), net_keys(&pb));
        let (ca, cb) = (console_keys(&pa), console_keys(&pb));
        let net_new: Vec<&String> = nb.difference(&na).take(30).collect();
        let net_gone: Vec<&String> = na.difference(&nb).take(30).collect();
        let con_new: Vec<&String> = cb.difference(&ca).take(20).collect();
        let differs = changed > 0 || !only_a.is_empty() || !only_b.is_empty() || !net_new.is_empty() || !con_new.is_empty();
        let v = json!({"a": pa.display().to_string(), "b": pb.display().to_string(), "frames_compared": frames.len(), "frames_changed": changed,
            "frames": frames, "only_in_a": only_a, "only_in_b": only_b,
            "network": {"new_in_b": net_new, "gone_in_b": net_gone}, "console": {"new_errors_in_b": con_new}, "warnings": []});
        Ok(run.finish(v, if differs { EXIT_CHECK } else { 0 }, json_out))
    })
}
