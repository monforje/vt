//! Типизированные ошибки с кодом выхода (протокол vt/1).
use std::fmt;

pub const EXIT_CHECK: i32 = 1;
pub const EXIT_USAGE: i32 = 2;
pub const EXIT_PAGE: i32 = 3;
pub const EXIT_INFRA: i32 = 4;
pub const EXIT_SLOT: i32 = 5;

pub fn exit_name(code: i32) -> &'static str {
    match code {
        0 => "ok",
        EXIT_CHECK => "check_failed",
        EXIT_USAGE => "usage",
        EXIT_PAGE => "page_error",
        EXIT_INFRA => "infra",
        EXIT_SLOT => "slot_timeout",
        130 => "interrupted",
        _ => "error",
    }
}

#[derive(Debug)]
pub struct VtError {
    pub code: i32,
    pub msg: String,
}

impl fmt::Display for VtError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str(&self.msg) }
}
impl std::error::Error for VtError {}

pub fn err(code: i32, msg: impl Into<String>) -> anyhow::Error {
    anyhow::Error::new(VtError { code, msg: msg.into() })
}
pub fn usage(msg: impl Into<String>) -> anyhow::Error { err(EXIT_USAGE, msg) }
pub fn infra(msg: impl Into<String>) -> anyhow::Error { err(EXIT_INFRA, msg) }

/// Код выхода для произвольной ошибки: VtError несёт свой, остальное — ошибка использования.
pub fn code_of(e: &anyhow::Error) -> i32 {
    e.downcast_ref::<VtError>().map(|v| v.code).unwrap_or(EXIT_USAGE)
}
