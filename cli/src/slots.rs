//! Свой семафор слотов: N lock-файлов в ~/.cache/vibe-harness/vt/slots, flock снимается ядром при любой смерти процесса
//! (в том числе SIGKILL). Одновременно работает не больше VT_SLOTS браузерных контейнеров на всех агентов машины.
use crate::errors::*;
use anyhow::Result;
use std::fs::{File, OpenOptions, TryLockError};
use std::time::{Duration, Instant};

pub struct Slot {
    _f: File,
    #[allow(dead_code)]
    pub index: usize,
}

pub fn env_num(name: &str, default: u64) -> u64 {
    std::env::var(name).ok().and_then(|v| v.trim().parse().ok()).unwrap_or(default)
}

pub fn count() -> usize { env_num("VT_SLOTS", 2).clamp(1, 16) as usize }

pub fn acquire() -> Result<Slot> {
    let n = count();
    let dir = crate::docker::home().join(".cache/vibe-harness/vt/slots");
    std::fs::create_dir_all(&dir).map_err(|e| infra(format!("не могу создать {}: {e}", dir.display())))?;
    let wait = Duration::from_secs(env_num("VT_SLOT_TIMEOUT", 600));
    let start = Instant::now();
    let mut told = false;
    loop {
        for i in 0..n {
            let f = OpenOptions::new().create(true).truncate(false).write(true).open(dir.join(format!("{i}.lock")))
                .map_err(|e| infra(format!("слот {i}: {e}")))?;
            match f.try_lock() {
                Ok(()) => {
                    if told { eprintln!("vt: слот {i} получен (ждал {} с)", start.elapsed().as_secs()); }
                    return Ok(Slot { _f: f, index: i });
                }
                Err(TryLockError::WouldBlock) => {}
                Err(TryLockError::Error(e)) => return Err(infra(format!("flock: {e}"))),
            }
        }
        if crate::docker::interrupted() { return Err(err(130, "прервано")); }
        if !told {
            eprintln!("vt: все {n} слотов браузера заняты другими прогонами, жду (VT_SLOTS=N меняет число слотов, VT_SLOT_TIMEOUT — ожидание, с)…");
            told = true;
        }
        if start.elapsed() > wait {
            return Err(err(EXIT_SLOT, format!("не дождался слота за {} с (занято {n} из {n})", wait.as_secs())));
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}
