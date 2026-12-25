use anyhow::{bail, Context, Result};
use serde_json::Value;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn cwd() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

/// Абсолютный путь для вывода агенту (его `Read` требует абсолютный путь).
pub fn abs(rel: &str) -> String {
    let p = PathBuf::from(rel);
    if p.is_absolute() { rel.to_string() } else { cwd().join(p).display().to_string() }
}

/// Лежит ли путь внутри текущего каталога (его одного видит контейнер).
pub fn inside_cwd(p: &str) -> bool {
    let p = PathBuf::from(p);
    if !p.is_absolute() {
        return !p.components().any(|c| matches!(c, std::path::Component::ParentDir));
    }
    p.starts_with(cwd())
}

pub fn ts() -> String {
    let d = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    format!("{}{:03}", d.as_secs(), d.subsec_millis())
}

/// Создаёт `.vt/` с `.gitignore` внутри (`*`), чтобы не трогать gitignore проекта.
pub fn ensure_vt() -> Result<()> {
    if vt_base() != ".vt" { return Ok(()); } // уже внутри .vt — не плодим вложенные
    std::fs::create_dir_all(".vt").context("не могу создать .vt/")?;
    let gi = std::path::Path::new(".vt/.gitignore");
    if !gi.exists() {
        std::fs::write(gi, "*\n")?;
    }
    Ok(())
}


/// Каталог `.vt` для команд без браузера (img, diff): если cwd уже внутри `.vt/…`, пишем в него, а не в `.vt/.vt/` (D15).
pub fn vt_base() -> String {
    let cwd = cwd();
    for a in cwd.ancestors() {
        if a.file_name().map(|n| n == ".vt").unwrap_or(false) { return a.display().to_string(); }
    }
    ".vt".into()
}

pub fn parse_wh(s: &str) -> Result<(u32, u32)> {
    let (w, h) = s.to_lowercase().split_once('x').map(|(a, b)| (a.to_string(), b.to_string()))
        .unwrap_or_default();
    match (w.parse::<u32>(), h.parse::<u32>()) {
        (Ok(w), Ok(h)) if w > 0 && h > 0 => Ok((w, h)),
        _ => bail!("неверный размер '{s}', нужен формат WxH (например 1280x800)"),
    }
}

/// Оценка токенов изображения (формула Anthropic: ~ w*h/750, после даунскейла до 1568px / ~1.15 Мп).
pub fn est_tokens(w: u32, h: u32) -> u32 {
    let (mut w, mut h) = (w as f64, h as f64);
    let long = w.max(h);
    if long > 1568.0 {
        let s = 1568.0 / long;
        w *= s;
        h *= s;
    }
    let mp = w * h;
    if mp > 1_150_000.0 {
        let s = (1_150_000.0 / mp).sqrt();
        w *= s;
        h *= s;
    }
    (w * h / 750.0).round() as u32
}

pub fn write_stdout(args: std::fmt::Arguments<'_>) {
    use std::io::{self, Write};
    let mut stdout = io::stdout().lock();
    if let Err(e) = stdout.write_fmt(args).and_then(|_| stdout.flush()) {
        // head закрыл канал. Даём команде закончить уборку и вернуть свой код.
        if e.kind() != io::ErrorKind::BrokenPipe {
            let _ = writeln!(io::stderr(), "vt: stdout: {e}");
            std::process::exit(crate::errors::EXIT_INFRA);
        }
    }
}

/// Вывод результата: `--json` — одна строка JSON, иначе читаемые `ключ: значение`.
pub fn emit(v: &Value, json: bool) {
    if json {
        outln!("{v}");
    } else {
        human(v, 0);
    }
}

fn scalar(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "-".into(),
        other => other.to_string(),
    }
}

fn human(v: &Value, ind: usize) {
    let pad = "  ".repeat(ind);
    match v {
        Value::Object(m) => {
            for (k, val) in m {
                match val {
                    Value::Object(_) => {
                        outln!("{pad}{k}:");
                        human(val, ind + 1);
                    }
                    Value::Array(a) if a.iter().any(|x| x.is_object()) => {
                        outln!("{pad}{k}:");
                        for item in a {
                            if let Value::Object(o) = item {
                                let line: Vec<String> = o.iter().map(|(k, v)| format!("{k}={}", scalar(v))).collect();
                                outln!("{pad}  - {}", line.join(" "));
                            } else {
                                outln!("{pad}  - {}", scalar(item));
                            }
                        }
                    }
                    Value::Array(a) => outln!("{pad}{k}: {}", a.iter().map(scalar).collect::<Vec<_>>().join(", ")),
                    Value::String(s) if s.contains('\n') => {
                        outln!("{pad}{k}:");
                        for l in s.lines() {
                            outln!("{pad}  {l}");
                        }
                    }
                    other => outln!("{pad}{k}: {}", scalar(other)),
                }
            }
        }
        other => outln!("{pad}{}", scalar(other)),
    }
}

/// Вынимает булев флаг (`--raw`) из списка аргументов passthrough-команды.
pub fn take_flag(args: &mut Vec<String>, name: &str) -> bool {
    let before = args.len();
    args.retain(|a| a != name);
    args.len() != before
}

/// Вынимает `--name value` или `--name=value`.
pub fn take_opt(args: &mut Vec<String>, name: &str) -> Result<Option<String>> {
    let eq = format!("{name}=");
    if let Some(i) = args.iter().position(|a| a == name) {
        if i + 1 >= args.len() {
            bail!("у {name} нет значения");
        }
        let v = args.remove(i + 1);
        args.remove(i);
        return Ok(Some(v));
    }
    if let Some(i) = args.iter().position(|a| a.starts_with(&eq)) {
        return Ok(Some(args.remove(i)[eq.len()..].to_string()));
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wh_parse() {
        assert_eq!(parse_wh("1280x800").unwrap(), (1280, 800));
        assert_eq!(parse_wh("375X667").unwrap(), (375, 667));
        assert!(parse_wh("abc").is_err());
        assert!(parse_wh("0x10").is_err());
    }

    #[test]
    fn tokens_clamped() {
        assert_eq!(est_tokens(750, 1000), 1000);
        assert!(est_tokens(4000, 4000) < 1700);
    }

    #[test]
    fn flags() {
        let mut a: Vec<String> = ["x", "--min", "90", "--raw", "--k=v"].iter().map(|s| s.to_string()).collect();
        assert!(take_flag(&mut a, "--raw"));
        assert_eq!(take_opt(&mut a, "--min").unwrap().as_deref(), Some("90"));
        assert_eq!(take_opt(&mut a, "--k").unwrap().as_deref(), Some("v"));
        assert_eq!(a, vec!["x"]);
        assert!(take_opt(&mut vec!["--min".to_string()], "--min").is_err());
    }
}
