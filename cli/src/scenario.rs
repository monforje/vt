//! Язык сценариев: YAML/JSON с открытым набором шагов. Здесь — раскрытие include/each/repeat и переменных {{…}},
//! проверка ключей (предупреждения; `--strict` делает их ошибками), JSON-схема и TS-типы, сгенерированные из одной
//! таблицы шагов. Исполняет шаги docker/capture.cts; matrix раскрывается там же (один вход, один браузер).
use crate::errors::usage;
use anyhow::Result;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

/// Тип аргумента: s — строка, n — число, b — булево, a — массив, o — объект, * — что угодно.
pub struct StepDef {
    pub name: &'static str,
    /// Короткая запись: тип скалярного значения шага (`click: '#btn'`), "" — только объект
    pub short: &'static str,
    pub args: &'static [(&'static str, &'static str)],
    pub doc: &'static str,
}

macro_rules! step { ($n:expr, $s:expr, [$(($a:expr, $t:expr)),*], $d:expr) => { StepDef { name: $n, short: $s, args: &[$(($a, $t)),*], doc: $d } }; }

pub const STEPS: &[StepDef] = &[
    step!("actor", "s", [], "Перейти на вкладку участника из actors"),
    step!("goto", "s", [("url", "s")], "Открыть URL (относительно base_url)"),
    step!("fill", "", [("selector", "s"), ("nth", "i"), ("value", "*")], "Заполнить поле"),
    step!("type", "", [("selector", "s"), ("nth", "i"), ("text", "s"), ("value", "s"), ("delay", "n")], "Ввести текст посимвольно"),
    step!("press", "s", [("selector", "s"), ("nth", "i"), ("key", "s")], "Нажать клавишу (в поле или на странице)"),
    step!("select", "", [("selector", "s"), ("nth", "i"), ("value", "*")], "Выбрать вариант в <select>"),
    step!("check", "s", [("selector", "s"), ("nth", "i")], "Отметить чекбокс"),
    step!("uncheck", "s", [("selector", "s"), ("nth", "i")], "Снять чекбокс"),
    step!("hover", "s", [("selector", "s"), ("nth", "i")], "Навести курсор"),
    step!("click", "s", [("selector", "s"), ("nth", "i")], "Клик"),
    step!("dblclick", "s", [("selector", "s"), ("nth", "i")], "Двойной клик"),
    step!("wait", "n", [("ms", "n")], "Пауза, мс"),
    step!("wait_for", "s", [("selector", "s"), ("nth", "i"), ("url", "s"), ("state", "s"), ("timeout", "n")], "Ждать элемент или URL"),
    step!("wait_http", "s", [("url", "s"), ("timeout", "n")], "Ждать, пока URL ответит 2xx/3xx"),
    step!("wait_for_stable", "s", [("selector", "s"), ("nth", "i"), ("ms", "n"), ("timeout", "n")], "Ждать, пока рамка элемента перестанет меняться"),
    step!("scroll_into_view", "s", [("selector", "s"), ("nth", "i")], "Прокрутить к элементу"),
    step!("expect_text", "s", [("text", "s"), ("exact", "b"), ("visible", "b"), ("selector", "s"), ("nth", "i"), ("timeout", "n")], "Текст виден (или есть в значении поля)"),
    step!("expect_visible", "s", [("selector", "s"), ("nth", "i"), ("timeout", "n")], "Элемент виден"),
    step!("expect_hidden", "s", [("selector", "s"), ("nth", "i"), ("timeout", "n")], "Элемент скрыт"),
    step!("expect_value", "", [("selector", "s"), ("nth", "i"), ("value", "*"), ("contains", "*"), ("timeout", "n")], "Значение поля"),
    step!("expect_focused", "s", [("selector", "s"), ("nth", "i"), ("timeout", "n")], "Фокус на элементе"),
    step!("expect_url", "s", [("contains", "s"), ("regex", "s"), ("timeout", "n")], "Текущий URL"),
    step!("expect_request", "s", [("method", "s"), ("path", "s"), ("url", "s"), ("status", "n"), ("timeout", "n")], "В журнале сети есть запрос"),
    step!("expect_no_console_errors", "", [("ignore", "a")], "Нет ошибок консоли с прошлой такой проверки"),
    step!("expect_no_http_errors", "", [("ignore", "a")], "Нет HTTP-ошибок с прошлой такой проверки"),
    step!("set_storage", "", [("key", "s"), ("value", "*"), ("items", "o"), ("session", "b"), ("reload", "b")], "Записать localStorage/sessionStorage"),
    step!("set_viewport", "s", [("size", "s")], "Сменить размер окна WxH"),
    step!("set_theme", "s", [("theme", "s"), ("reload", "b")], "Сменить тему (light/dark; хранение — из vt.yaml)"),
    step!("route", "", [("url", "s"), ("method", "s"), ("status", "n"), ("json", "*"), ("body", "s"), ("headers", "o"), ("delay", "n"), ("abort", "*"), ("times", "n"), ("passthrough", "b")], "Мок ответа"),
    step!("unroute", "s", [("url", "s")], "Снять мок"),
    step!("offline", "b", [], "Включить/выключить сеть"),
    step!("upload", "", [("selector", "s"), ("nth", "i"), ("files", "*"), ("file", "s")], "Загрузить файлы (пути внутри проекта)"),
    step!("eval", "s", [("script", "s"), ("as", "s"), ("expect", "*")], "JS-выражение в странице; значение — в values и {{as}}"),
    step!("script", "s", [("code", "s"), ("as", "s"), ("args", "*")], "JS с доступом к page/ctx (аварийный выход)"),
    step!("save_auth", "", [], "Сохранить сессию в файл --auth"),
    step!("snap", "s", [("selector", "s"), ("nth", "i"), ("interactive", "b"), ("dom", "b"), ("depth", "n"), ("max_chars", "n"), ("out", "s")], "Текстовый снимок"),
    step!("shot", "s", [("out", "s"), ("selector", "s"), ("nth", "i"), ("full", "b"), ("wait", "n"), ("highlight", "a"), ("anchors", "o"), ("crop_around", "s"), ("pad", "n"), ("title", "s"), ("caption", "s"), ("ready", "o")], "Скриншот"),
    step!("lint", "", [("rules", "a"), ("max", "n"), ("fail", "b"), ("selector", "s")], "Эвристики вёрстки"),
    step!("a11y", "", [("impact", "s"), ("tags", "a"), ("fail", "b")], "Доступность (axe-core)"),
    step!("matrix", "", [("viewports", "a"), ("themes", "a"), ("steps", "a")], "Шаги в каждой комбинации viewport × theme"),
    // раскрываются до запуска
    step!("include", "s", [("file", "s"), ("with", "o")], "Вставить шаги из файла"),
    step!("each", "", [("in", "*"), ("as", "s"), ("steps", "a")], "Повторить шаги для каждого значения"),
    step!("repeat", "n", [("times", "n"), ("as", "s"), ("steps", "a")], "Повторить шаги N раз"),
];

pub const META: &[&str] = &["destructive", "note", "soft", "name", "timeout", "on_error"];
pub const TOP: &[&str] = &["base_url", "viewport", "viewports", "themes", "scale", "dark", "theme", "steps", "timeout", "attach_timeout", "job_timeout",
    "allow_stale", "guide", "title", "vars", "name", "description", "on_error", "ready", "routes", "offline", "headers", "local_storage", "settle", "wait", "auth", "actors"];

pub fn def(name: &str) -> Option<&'static StepDef> { STEPS.iter().find(|s| s.name == name) }

/// Плагины шагов: `.vt/plugins/<шаг>.js` (и пути из `plugins:` в vt.yaml). Имя шага — имя файла.
pub fn plugins() -> Vec<(String, PathBuf)> {
    let cfg = crate::config::get();
    let mut dirs = vec![cfg.root.join(".vt/plugins")];
    for p in crate::config::list_of(&cfg.v["plugins"]) { dirs.push(cfg.path(&p)); }
    let mut out = Vec::new();
    for d in dirs {
        let files: Vec<PathBuf> = if d.is_file() { vec![d.clone()] } else { std::fs::read_dir(&d).map(|r| r.flatten().map(|e| e.path()).collect()).unwrap_or_default() };
        for f in files {
            if f.extension().map(|e| e == "js" || e == "cjs").unwrap_or(false) {
                let name = f.file_stem().unwrap().to_string_lossy().to_string();
                if !out.iter().any(|(n, _): &(String, PathBuf)| *n == name) { out.push((name, f)); }
            }
        }
    }
    out.sort();
    out
}

fn get_path<'a>(vars: &'a Map<String, Value>, name: &str) -> Option<&'a Value> {
    let mut it = name.split('.');
    let mut cur = vars.get(it.next()?)?;
    for k in it { cur = cur.get(k).or_else(|| k.parse::<usize>().ok().and_then(|i| cur.get(i)))?; }
    Some(cur)
}

/// {{name}} → значение переменной (известной на этапе раскрытия). Строка целиком из одного {{x}} сохраняет тип.
pub fn subst(v: &Value, vars: &Map<String, Value>) -> Value {
    match v {
        Value::String(s) => {
            let t = s.trim();
            if t.starts_with("{{") && t.ends_with("}}") && t.matches("{{").count() == 1 {
                if let Some(x) = get_path(vars, t[2..t.len() - 2].trim()) { return x.clone(); }
            }
            let mut out = String::new();
            let mut rest = s.as_str();
            while let Some(i) = rest.find("{{") {
                out.push_str(&rest[..i]);
                let after = &rest[i + 2..];
                match after.find("}}") {
                    Some(j) => {
                        let name = after[..j].trim();
                        match get_path(vars, name) {
                            Some(Value::String(x)) => out.push_str(x),
                            Some(x) => out.push_str(&x.to_string()),
                            None => { out.push_str("{{"); out.push_str(&after[..j]); out.push_str("}}"); }
                        }
                        rest = &after[j + 2..];
                    }
                    None => { out.push_str(&rest[i..]); rest = ""; }
                }
            }
            out.push_str(rest);
            Value::String(out)
        }
        Value::Array(a) => Value::Array(a.iter().map(|x| subst(x, vars)).collect()),
        Value::Object(m) => Value::Object(m.iter().map(|(k, x)| (k.clone(), subst(x, vars))).collect()),
        other => other.clone(),
    }
}

fn read_yaml(p: &Path) -> Result<Value> {
    let text = std::fs::read_to_string(p).map_err(|e| usage(format!("не могу прочитать {}: {e}", p.display())))?;
    serde_yaml::from_str(&text).map_err(|e| usage(format!("{}: неверный YAML/JSON: {e}", p.display())))
}

fn action(st: &Map<String, Value>) -> Option<&str> {
    st.keys().map(String::as_str).find(|k| !META.contains(k) && def(k).is_some())
        .or_else(|| st.keys().map(String::as_str).find(|k| !META.contains(k)))
}

/// Раскрыть include / each / repeat и известные {{vars}} (рекурсивно, до 10 уровней).
pub fn expand(steps: &[Value], dir: &Path, vars: &Map<String, Value>, depth: usize) -> Result<Vec<Value>> {
    if depth > 10 { return Err(usage("include/each: слишком глубокая вложенность (>10) — нет ли цикла?")); }
    let mut out = Vec::new();
    for st in steps {
        let Some(m) = st.as_object() else { return Err(usage(format!("шаг должен быть словарём, а не {st}"))) };
        let act = action(m).unwrap_or("");
        let arg = m.get(act).cloned().unwrap_or(Value::Null);
        match act {
            "include" => {
                let arg = subst(&arg, vars);
                let file = arg.as_str().map(String::from).or_else(|| arg["file"].as_str().map(String::from))
                    .ok_or_else(|| usage("include: нужен путь к файлу"))?;
                let p = if Path::new(&file).is_absolute() { PathBuf::from(&file) } else { dir.join(&file) };
                let inc = read_yaml(&p)?;
                let mut v2 = vars.clone();
                if let Some(o) = inc.get("vars").and_then(|x| x.as_object()) { for (k, x) in o { v2.entry(k.clone()).or_insert(x.clone()); } }
                if let Some(w) = arg.get("with").and_then(|x| x.as_object()) { for (k, x) in w { v2.insert(k.clone(), subst(x, vars)); } }
                let list = inc.as_array().cloned().or_else(|| inc["steps"].as_array().cloned())
                    .ok_or_else(|| usage(format!("include {}: файл должен быть списком шагов или словарём со steps", p.display())))?;
                out.extend(expand(&list, p.parent().unwrap_or(dir), &v2, depth + 1)?);
            }
            "each" | "repeat" => {
                let arg = subst(&arg, vars);
                let items: Vec<Value> = if act == "repeat" {
                    let n = arg.as_u64().or_else(|| arg["times"].as_u64()).ok_or_else(|| usage("repeat: нужно число times"))?;
                    (0..n).map(|i| json!(i)).collect()
                } else {
                    match &arg["in"] {
                        Value::Array(a) => a.clone(),
                        Value::String(s) => match get_path(vars, s.trim_matches(|c| c == '{' || c == '}' || c == ' ')) {
                            Some(Value::Array(a)) => a.clone(),
                            _ => s.split(',').map(|x| json!(x.trim())).collect(),
                        },
                        _ => return Err(usage("each: нужен список in")),
                    }
                };
                let name = arg["as"].as_str().unwrap_or(if act == "each" { "item" } else { "i" }).to_string();
                let body = arg["steps"].as_array().cloned().ok_or_else(|| usage(format!("{act}: нужен список steps")))?;
                for (i, it) in items.iter().enumerate() {
                    let mut v2 = vars.clone();
                    v2.insert(name.clone(), it.clone());
                    v2.insert("index".into(), json!(i));
                    out.extend(expand(&body, dir, &v2, depth + 1)?);
                }
            }
            "matrix" => {
                let mut m2 = m.clone();
                let mut a = subst(&arg, vars);
                if let Some(body) = arg["steps"].as_array() { a["steps"] = json!(expand(body, dir, vars, depth + 1)?); }
                m2.insert("matrix".into(), a);
                out.push(Value::Object(m2));
            }
            _ => out.push(subst(st, vars)),
        }
    }
    Ok(out)
}

/// Загрузить сценарий: разбор, переменные (`vars:` + `--var k=v`), раскрытие. Возвращает словарь сценария.
pub fn load(file: &str, cli_vars: &[(String, String)]) -> Result<Value> {
    let p = PathBuf::from(file);
    let mut spec = read_yaml(&p)?;
    if spec.is_array() { spec = json!({ "steps": spec }); }
    let o = spec.as_object_mut().ok_or_else(|| usage("сценарий должен быть словарём с ключом steps (или списком шагов)"))?;
    let mut vars: Map<String, Value> = o.get("vars").and_then(|v| v.as_object()).cloned().unwrap_or_default();
    for (k, v) in cli_vars { vars.insert(k.clone(), serde_yaml::from_str(v).unwrap_or(json!(v))); }
    let steps = o.get("steps").and_then(|s| s.as_array()).cloned().unwrap_or_default();
    if steps.is_empty() { return Err(usage("в сценарии нет steps (список шагов)")); }
    let dir = p.parent().map(|d| if d.as_os_str().is_empty() { Path::new(".") } else { d }).unwrap_or(Path::new("."));
    let expanded = expand(&steps, dir, &vars, 0)?;
    o.insert("steps".into(), json!(expanded));
    o.insert("vars".into(), Value::Object(vars));
    Ok(spec)
}

/// Проверка ключей. Возвращает (ошибки, предупреждения): неизвестный шаг — ошибка всегда (его нечем выполнить),
/// неизвестные ключи — предупреждения (со --strict — ошибки).
pub fn lint(spec: &Value, plugins: &[String]) -> (Vec<String>, Vec<String>) {
    let (mut errs, mut warns) = (Vec::new(), Vec::new());
    if let Some(o) = spec.as_object() {
        for k in o.keys() { if !TOP.contains(&k.as_str()) && k != "mode" { warns.push(format!("unknown_key: {k} (верхний уровень)")); } }
    }
    let actors = &spec["actors"];
    if !actors.is_null() && !actors.is_object() { errs.push("actors: нужен словарь участников".into()); }
    for (name, a) in actors.as_object().into_iter().flatten() {
        if name.is_empty() || !a.is_object() || a.get("auth").is_some_and(|x| !x.is_string()) {
            errs.push(format!("actors.{name}: ожидается {{auth: профиль}} или {{}}"));
        }
        for key in a.as_object().into_iter().flat_map(|m| m.keys()) {
            if key != "auth" { errs.push(format!("actors.{name}: неизвестный ключ {key}")); }
        }
    }
    fn walk(steps: &[Value], actors: &Value, path: &str, plugins: &[String], errs: &mut Vec<String>, warns: &mut Vec<String>) {
        for (i, st) in steps.iter().enumerate() {
            let at = format!("{path}{}", i + 1);
            let Some(m) = st.as_object() else { errs.push(format!("шаг {at}: должен быть словарём")); continue };
            let mut acts: Vec<&String> = m.keys().filter(|k| !META.contains(&k.as_str())).collect();
            // действие — первый известный шаг (или плагин); остальное — лишние ключи
            acts.sort_by_key(|k| !(def(k).is_some() || plugins.iter().any(|p| p == *k)));
            let Some(act) = acts.first() else { errs.push(format!("шаг {at}: нет действия")); continue };
            for extra in acts.iter().skip(1) {
                let hint = if *extra == "nth" { format!("; пример: - {act}: {{selector: '#field', nth: 0}}") } else { String::new() };
                warns.push(format!("unknown_key: {extra} (шаг {at} {act}: лишний ключ, выполняется только {act}){hint}"));
            }
            if plugins.iter().any(|p| p == *act) { continue; }
            let Some(d) = def(act) else {
                let near: Vec<&str> = STEPS.iter().map(|s| s.name).filter(|n| n.contains(act.as_str()) || act.contains(n) || lev(n, act) <= 2).collect();
                errs.push(format!("шаг {at}: неизвестный шаг '{act}'{}", if near.is_empty() { String::new() } else { format!(" (может быть: {})", near.join(", ")) }));
                continue;
            };
            let v = &m[act.as_str()];
            if *act == "actor" && !v.as_str().is_some_and(|k| actors.get(k).is_some()) {
                errs.push(format!("шаг {at}: неизвестный actor {v}, объявите его в actors"));
            }
            match v {
                Value::Object(args) => {
                    for k in args.keys().filter(|k| !d.args.iter().any(|(a, _)| a == *k)) {
                        let hint = if META.contains(&k.as_str()) { format!("; пример: - {{ {act}: {{selector: '#field'}}, timeout: 1000, soft: true }}") } else { String::new() };
                        warns.push(format!("unknown_key: {k} (шаг {at} {act}; есть: {}){hint}", d.args.iter().map(|a| a.0).collect::<Vec<_>>().join(" ")));
                    }
                    if *act == "expect_text" {
                        if !v["text"].is_string() { errs.push(format!("шаг {at}: expect_text требует text")); }
                        for k in ["visible", "exact"] {
                            if args.get(k).is_some_and(|v| !v.is_boolean()) { errs.push(format!("шаг {at}: {k} должен быть true или false")); }
                        }
                    }
                    if *act == "shot" && args.get("anchors").is_some_and(|a| !a.is_object()) {
                        errs.push(format!("шаг {at}: anchors должен быть словарём"));
                    }
                    if let Some(n) = args.get("nth").filter(|_| d.args.iter().any(|a| a.0 == "nth")) {
                        if !args.contains_key("selector") && !["upload", "wait_for_stable"].contains(&d.name) && !args.contains_key("url") {
                            errs.push(format!("шаг {at} {act}: для nth нужен selector"));
                        }
                        let deferred = n.as_str().is_some_and(|s| s.contains("{{") || s.contains("${"));
                        if !deferred && !n.as_u64().is_some_and(|n| n <= 9_007_199_254_740_991) { errs.push(format!("шаг {at} {act}: nth должен быть целым числом ≥ 0")); }
                        if *act == "wait_for" && args.contains_key("url") { errs.push(format!("шаг {at} wait_for: nth применим только с selector, не с url")); }
                    }
                    if *act == "matrix" { if let Some(s) = v["steps"].as_array() { walk(s, actors, &format!("{at}."), plugins, errs, warns); } }
                }
                Value::Null if d.short.is_empty() && !d.args.is_empty() && !["expect_no_console_errors", "expect_no_http_errors", "lint", "a11y"].contains(&d.name) => errs.push(format!("шаг {at} {act}: нужны аргументы ({})", d.args.iter().map(|a| a.0).collect::<Vec<_>>().join(" "))),
                Value::Null => {}
                _ if d.short.is_empty() => errs.push(format!("шаг {at} {act}: нужен словарь ({})", d.args.iter().map(|a| a.0).collect::<Vec<_>>().join(" "))),
                _ => {}
            }
        }
    }
    let steps = spec["steps"].as_array().cloned().unwrap_or_default();
    walk(&steps, actors, "", plugins, &mut errs, &mut warns);
    (errs, warns)
}

fn lev(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut cur = vec![i + 1];
        for (j, cb) in b.iter().enumerate() { cur.push((prev[j] + (ca != *cb) as usize).min(prev[j + 1] + 1).min(cur[j] + 1)); }
        prev = cur;
    }
    prev[b.len()]
}

fn jtype(t: &str) -> Value {
    match t { "s" => json!({"type": "string"}), "i" => json!({"type": "integer", "minimum": 0}), "n" => json!({"type": "number"}), "b" => json!({"type": "boolean"}), "a" => json!({"type": "array"}), "o" => json!({"type": "object"}), _ => json!({}) }
}
fn tstype(t: &str) -> &'static str {
    match t { "s" => "string", "n" | "i" => "number", "b" => "boolean", "a" => "unknown[]", "o" => "Record<string, unknown>", _ => "unknown" }
}

/// JSON-схема сценария, сгенерированная из таблицы шагов. Открытая: неизвестные ключи допустимы (их ловит lint/--strict).
pub fn flow_schema() -> Value {
    let steps: Vec<Value> = STEPS.iter().map(|d| {
        let props: Map<String, Value> = d.args.iter().map(|(a, t)| (a.to_string(), jtype(t))).collect();
        let obj = json!({"type": "object", "properties": props});
        let arg = if d.short.is_empty() { obj } else { json!({"anyOf": [jtype(d.short), obj]}) };
        json!({"type": "object", "description": d.doc, "required": [d.name], "properties": {d.name: arg}})
    }).collect();
    let meta: Map<String, Value> = [("destructive", "b"), ("note", "s"), ("soft", "b"), ("name", "s"), ("timeout", "n"), ("on_error", "s")].iter().map(|(k, t)| (k.to_string(), jtype(t))).collect();
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema", "$id": "vt/flow-1", "title": "vt flow scenario",
        "type": "object", "required": ["steps"],
        "properties": {
            "base_url": {"type": "string"}, "viewport": {"type": "string", "pattern": "^\\d+x\\d+$"}, "title": {"type": "string"},
            "vars": {"type": "object"}, "timeout": {"type": "number"}, "job_timeout": {"type": "number"}, "allow_stale": {"type": "boolean"},
            "on_error": {"enum": ["stop", "continue"]}, "viewports": {"type": "array"}, "themes": {"type": "array"}, "theme": {"type": "string"},
            "actors": {"type": "object", "additionalProperties": {"type": "object", "properties": {"auth": {"type": "string"}}}},
            "routes": {"type": "array"}, "guide": {"type": "object"},
            "steps": {"type": "array", "items": {"anyOf": steps, "properties": meta}}
        }
    })
}

/// TS-типы сценария (для тех, кто пишет сценарии программно). Сгенерированы из той же таблицы.
pub fn ts_types() -> String {
    let mut s = String::from("// Сгенерировано `vt schema flow --ts`. Не править руками.\nexport interface StepMeta { destructive?: boolean; note?: string; soft?: boolean; name?: string; timeout?: number; on_error?: 'stop' | 'continue' }\n");
    let mut names = Vec::new();
    for d in STEPS {
        let ty = format!("{}Step", d.name.split('_').map(|w| { let mut c = w.chars(); c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default() }).collect::<String>());
        let obj = format!("{{ {} }}", d.args.iter().map(|(a, t)| format!("{a}?: {}", tstype(t))).collect::<Vec<_>>().join("; "));
        let arg = if d.short.is_empty() { obj } else { format!("{} | {obj}", tstype(d.short)) };
        s.push_str(&format!("/** {} */\nexport type {ty} = StepMeta & {{ {}: {arg} }};\n", d.doc, d.name));
        names.push(ty);
    }
    s.push_str(&format!("/** Шаг плагина: .vt/plugins/<имя>.js */\nexport type PluginStep = StepMeta & Record<string, unknown>;\nexport type Step = {} | PluginStep;\n", names.join(" | ")));
    s.push_str("export interface Flow { actors?: Record<string, { auth?: string }>; base_url?: string; viewport?: string; title?: string; vars?: Record<string, unknown>; timeout?: number; job_timeout?: number; allow_stale?: boolean; on_error?: 'stop' | 'continue'; steps: Step[]; [key: string]: unknown }\n");
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vars_and_loops() {
        let vars: Map<String, Value> = serde_json::from_value(json!({"u": {"name": "Ann"}, "n": 3})).unwrap();
        assert_eq!(subst(&json!("hi {{u.name}} {{missing}}"), &vars), json!("hi Ann {{missing}}"));
        assert_eq!(subst(&json!("{{n}}"), &vars), json!(3));
        let steps = vec![json!({"each": {"in": ["a", "b"], "as": "x", "steps": [{"click": "#{{x}}"}]}}), json!({"repeat": {"times": 2, "steps": [{"wait": 1}]}})];
        let out = expand(&steps, Path::new("."), &Map::new(), 0).unwrap();
        assert_eq!(out, vec![json!({"click": "#a"}), json!({"click": "#b"}), json!({"wait": 1}), json!({"wait": 1})]);
    }

    #[test]
    fn lint_keys() {
        let spec = json!({"steps": [{"click": "#a", "bogus": 1}, {"fill": {"selector": "#x", "valu": 1}}, {"clik": "#a"}], "foo": 1});
        let (e, w) = lint(&spec, &[]);
        assert_eq!(e.len(), 1, "{e:?}");
        assert!(e[0].contains("click"));
        assert_eq!(w.len(), 3, "{w:?}");
    }

    #[test]
    fn indexed_selectors_and_roles() {
        for step in STEPS.iter().filter(|s| s.name != "lint" && s.args.contains(&("selector", "s"))) {
            assert!(step.args.contains(&("nth", "i")), "{}", step.name);
            let spec = json!({"steps":[{(step.name):{"selector":"input", "nth":-1}}]});
            assert!(lint(&spec, &[]).0.iter().any(|s| s.contains("nth")));
        }
        let spec = json!({"actors":{"buyer":{}}, "steps":[{"actor":"buyer"},{"actor":"unknown"}]});
        let errors = lint(&spec, &[]).0;
        assert_eq!(errors.len(), 1);
        assert!(errors[0].contains("шаг 2"));
    }

    #[test]
    fn schema_covers_all_steps() {
        let s = flow_schema();
        assert_eq!(s["properties"]["steps"]["items"]["anyOf"].as_array().unwrap().len(), STEPS.len());
        assert!(ts_types().contains("export type GotoStep"));
    }
}
