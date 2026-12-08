//! Свойства хоста, а не Linux-контейнера Docker.
use std::path::{Path, PathBuf};

pub fn home() -> PathBuf {
    let vars = if cfg!(windows) { ["USERPROFILE", "HOME"] } else { ["HOME", "USERPROFILE"] };
    vars.into_iter().filter_map(std::env::var_os).find(|v| !v.is_empty())
        .map(PathBuf::from).unwrap_or_else(std::env::temp_dir)
}

pub fn docker_user() -> std::io::Result<Option<String>> {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt;
        let meta = std::fs::metadata("/proc/self")?;
        Ok(Some(format!("{}:{}", meta.uid(), meta.gid())))
    }
    #[cfg(not(target_os = "linux"))]
    Ok(None)
}

/// Не считаем PID чужого контейнера своим (в том числе при общем Docker-контексте).
pub fn pid_scope() -> Option<String> {
    #[cfg(target_os = "linux")]
    let scope = std::fs::read_link("/proc/self/ns/pid").ok()?
        .display().to_string().replace(['[', ']', ':'], "");
    #[cfg(target_os = "macos")]
    let scope = {
        let out = std::process::Command::new("hostname").output().ok()?;
        if !out.status.success() { return None; }
        format!("darwin-{}", String::from_utf8_lossy(&out.stdout).trim())
    };
    #[cfg(windows)]
    let scope = format!("windows-{}", std::env::var("COMPUTERNAME").ok()?);
    Some(scope)
}

/// None — не удалось проверить; такой процесс нельзя объявлять сиротой.
pub fn process_alive(pid: u32) -> Option<bool> {
    if pid == 0 || pid > i32::MAX as u32 { return None; }
    #[cfg(target_os = "linux")]
    {
        match std::fs::metadata(format!("/proc/{pid}")) {
            Ok(_) => Some(true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(false),
            Err(_) => None,
        }
    }
    #[cfg(target_os = "macos")]
    {
        // SAFETY: положительный PID; сигнал 0 только проверяет существование процесса.
        if unsafe { libc::kill(pid as libc::pid_t, 0) } == 0 { return Some(true); }
        match std::io::Error::last_os_error().raw_os_error() {
            Some(libc::EPERM) => Some(true),
            Some(libc::ESRCH) => Some(false),
            _ => None,
        }
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, ERROR_INVALID_PARAMETER, WAIT_OBJECT_0, WAIT_TIMEOUT};
        use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
        // SAFETY: handle проверяется и закрывается, нулевой тайм-аут не блокирует поток.
        unsafe {
            let handle = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
            if handle.is_null() {
                return match std::io::Error::last_os_error().raw_os_error().map(|e| e as u32) {
                    Some(ERROR_INVALID_PARAMETER) => Some(false),
                    Some(ERROR_ACCESS_DENIED) => Some(true),
                    _ => None,
                };
            }
            let result = WaitForSingleObject(handle, 0);
            CloseHandle(handle);
            match result {
                WAIT_OBJECT_0 => Some(false),
                WAIT_TIMEOUT => Some(true),
                _ => None,
            }
        }
    }
}

pub fn docker_path(path: &Path) -> String {
    let s = path.to_string_lossy();
    // canonicalize() на Windows возвращает расширенный путь, не пригодный для Docker Desktop.
    #[cfg(windows)]
    {
        if let Some(unc) = s.strip_prefix(r"\\?\UNC\") { return format!(r"\\{unc}"); }
        if let Some(drive) = s.strip_prefix(r"\\?\") { return drive.to_string(); }
    }
    s.into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_process_is_alive() {
        assert_eq!(process_alive(std::process::id()), Some(true));
        assert_eq!(process_alive(0), None);
    }

    #[cfg(windows)]
    #[test]
    fn docker_path_strips_verbatim_prefix() {
        assert_eq!(docker_path(Path::new(r"\\?\C:\Users\test project")), r"C:\Users\test project");
        assert_eq!(docker_path(Path::new(r"\\?\UNC\host\share")), r"\\host\share");
    }
}
