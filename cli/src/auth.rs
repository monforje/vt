//! Вход как профиль: `--auth app` → `.vt/auth/app.json` (или путь к файлу). Контейнер работает с копией внутри каталога
//! прогона (поэтому путь может быть любым и одинаково работает в холодном режиме и в serve), а оригинал перезаписывается
//! только явно (`--save-auth`) и только если прогон успешен и сессия не протухла.
use crate::run::Run;
use anyhow::Result;
use serde_json::Value;
use std::path::Path;

pub struct Auth {
    /// Имя профиля (как в --auth) и его описание из vt.yaml
    pub name: String,
    pub profile: Option<Value>,
    pub dest: String,
    pub existed: bool,
    /// Копия для контейнера (относительно cwd); None, если файла ещё нет
    pub staged_in: Option<String>,
    pub staged_out: String,
    pub warnings: Vec<String>,
}

pub fn resolve(arg: &str) -> String {
    if let Some(p) = crate::config::get().profile(arg) {
        return match p["file"].as_str() { Some(f) => crate::config::get().path(f).display().to_string(), None => crate::config::get().root.join(format!(".vt/auth/{arg}.json")).display().to_string() };
    }
    if arg.contains('/') || arg.ends_with(".json") { arg.to_string() } else { format!(".vt/auth/{arg}.json") }
}

pub fn prepare(arg: &Option<String>, run: &Run) -> Result<Option<Auth>> {
    prepare_for(arg, run, "")
}

pub fn prepare_for(arg: &Option<String>, run: &Run, prefix: &str) -> Result<Option<Auth>> {
    let Some(a) = arg else { return Ok(None) };
    let dest = resolve(a);
    let staged_out = run.p(&format!("{prefix}auth-out.json"));
    let mut warnings = Vec::new();
    let p = Path::new(&dest);
    let mut staged_in = None;
    let existed = p.exists();
    if existed {
        let text = std::fs::read_to_string(p).map_err(|e| crate::errors::usage(format!("не могу прочитать --auth {dest}: {e}")))?;
        let v: Value = serde_json::from_str(&text).map_err(|e| crate::errors::usage(format!("--auth {dest}: не storageState JSON ({e})")))?;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
        let cookies = v["cookies"].as_array().cloned().unwrap_or_default();
        let persistent: Vec<f64> = cookies.iter().filter_map(|c| c["expires"].as_f64()).filter(|e| *e > 0.0).collect();
        // все постоянные куки истекли и сессионных нет → вход заведомо мёртв
        if !cookies.is_empty() && persistent.len() == cookies.len() && persistent.iter().all(|e| *e < now) {
            warnings.push(format!("auth_cookies_expired: все cookie в {dest} истекли"));
        }
        let staged = run.p(&format!("{prefix}auth-in.json"));
        std::fs::write(&staged, &text)?;
        #[cfg(unix)]
        { use std::os::unix::fs::PermissionsExt; let _ = std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o600)); }
        staged_in = Some(staged);
    } else if crate::config::get().profile(a).is_none() {
        eprintln!("vt: --auth {dest} ещё нет — прогон стартует без сессии; при успехе состояние будет сохранено");
    }
    Ok(Some(Auth { name: a.clone(), profile: crate::config::get().profile(a).cloned(), dest, existed, staged_in, staged_out, warnings }))
}

impl Drop for Auth {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(self.staged_in_path());
        let _ = std::fs::remove_file(&self.staged_out);
    }
}

impl Auth {
    pub fn staged_in_path(&self) -> String { self.staged_out.replace("auth-out.json", "auth-in.json") }

    /// auth.check профиля → {url, expect} с абсолютным URL (база — base_url проекта, сценария или первой страницы)
    pub fn check_spec(&self, spec: &Value) -> Result<Option<Value>> {
        let Some(c) = self.profile.as_ref().map(|p| &p["check"]).filter(|c| c.is_object()) else { return Ok(None) };
        let u = c["url"].as_str().ok_or_else(|| crate::errors::usage(format!("auth.{}.check: нужен url", self.name)))?;
        let url = if u.contains("://") { u.to_string() } else {
            let base = crate::config::get().base_url().or_else(|| spec["base_url"].as_str().map(String::from))
                .or_else(|| spec["url"].as_str().or(spec["items"][0]["url"].as_str()).and_then(|x| x.split_once("://").map(|(s, r)| format!("{s}://{}", r.split('/').next().unwrap_or("")))))
                .ok_or_else(|| crate::errors::usage("auth.check: относительный url без base_url"))?;
            format!("{}/{}", base.trim_end_matches('/'), u.trim_start_matches('/'))
        };
        Ok(Some(serde_json::json!({"url": url, "expect": c["expect"].as_u64().unwrap_or(200)})))
    }

    /// Можно ли войти заново автоматически (профиль с login и все переменные окружения заданы)
    pub fn can_relogin(&self) -> std::result::Result<(), String> {
        let p = self.profile.as_ref().ok_or_else(|| format!("профиль {} не описан в vt.yaml (auth.{}.login) — войдите вручную: vt flow <вход.yaml> --auth {} --save-auth", self.name, self.name, self.name))?;
        if p["login"].as_str().is_none() { return Err(format!("у профиля {} нет login", self.name)); }
        let missing: Vec<String> = crate::config::list_of(&p["env"]).into_iter().filter(|n| std::env::var_os(n).is_none()).collect();
        if !missing.is_empty() { return Err(format!("для входа по профилю {} не заданы {}", self.name, missing.join(", "))); }
        Ok(())
    }

    /// Новое состояние после входа: в файл профиля (атомарно) и в копию для следующего задания.
    pub fn install(&self, from: &str) -> Result<()> {
        if let Some(d) = Path::new(&self.dest).parent().filter(|d| !d.as_os_str().is_empty()) { std::fs::create_dir_all(d)?; }
        let tmp = format!("{}.tmp-{}", self.dest, std::process::id());
        std::fs::copy(from, &tmp)?;
        #[cfg(unix)]
        { use std::os::unix::fs::PermissionsExt; let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600)); }
        std::fs::rename(&tmp, &self.dest)?;
        std::fs::copy(from, self.staged_in_path())?;
        let _ = std::fs::remove_file(from);
        Ok(())
    }

    /// Переносит состояние из контейнера в `dest`. Чужой рабочий файл не затираем: только `--save-auth` или первое создание.
    pub fn promote(&self, save: bool, ok: bool, stale: bool) -> Option<String> {
        let out = Path::new(&self.staged_out);
        let res = if !out.exists() { None }
        else if !ok || stale { Some(format!("auth_not_saved: прогон не успешен или сессия протухла, {} не тронут", self.dest)) }
        else if std::fs::read_to_string(out).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).map(|v| !v["cookies"].is_array()).unwrap_or(true) { Some(format!("auth_not_saved: состояние из браузера повреждено, {} не тронут", self.dest)) }
        else if self.existed && !save { Some(format!("auth_kept: {} не перезаписан (нужен --save-auth)", self.dest)) }
        else {
            (|| -> Result<()> {
                if let Some(d) = Path::new(&self.dest).parent().filter(|d| !d.as_os_str().is_empty()) { std::fs::create_dir_all(d)?; }
                let tmp = format!("{}.tmp-{}", self.dest, std::process::id());
                std::fs::copy(out, &tmp)?;
                #[cfg(unix)]
                { use std::os::unix::fs::PermissionsExt; let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600)); }
                std::fs::rename(&tmp, &self.dest)?;
                Ok(())
            })().ok().map(|_| format!("auth_saved: {}", self.dest))
        };
        let _ = std::fs::remove_file(&self.staged_out);
        let _ = std::fs::remove_file(self.staged_in_path());
        res
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_or_path() {
        assert_eq!(resolve("app"), ".vt/auth/app.json");
        assert_eq!(resolve(".vt/auth.json"), ".vt/auth.json");
        assert_eq!(resolve("/tmp/x.json"), "/tmp/x.json");
        assert_eq!(resolve("x.json"), "x.json");
    }
}
