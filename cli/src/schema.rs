//! Схемы vt/1 и минимальный валидатор JSON Schema (type, const, enum, required, properties, additionalProperties,
//! items, anyOf, minimum, pattern-free). Без внешних зависимостей: схемы свои, подмножество известно.
use serde_json::Value;

pub const MANIFEST: &str = include_str!("../schema/manifest-vt1.json");
pub const CONFIG: &str = include_str!("../schema/config.json");

fn type_ok(t: &str, v: &Value) -> bool {
    match t {
        "object" => v.is_object(), "array" => v.is_array(), "string" => v.is_string(), "boolean" => v.is_boolean(),
        "null" => v.is_null(), "number" => v.is_number(), "integer" => v.is_i64() || v.is_u64(), _ => true,
    }
}

pub fn validate(schema: &Value, v: &Value, path: &str, errs: &mut Vec<String>) {
    if let Some(t) = schema.get("type") {
        let ok = match t { Value::String(s) => type_ok(s, v), Value::Array(a) => a.iter().any(|x| x.as_str().map(|s| type_ok(s, v)).unwrap_or(false)), _ => true };
        if !ok { errs.push(format!("{}: ожидался тип {t}, получено {}", or_root(path), short(v))); return; }
    }
    if let Some(c) = schema.get("const") { if c != v { errs.push(format!("{}: должно быть {c}", or_root(path))); } }
    if let Some(Value::Array(e)) = schema.get("enum") { if !e.contains(v) { errs.push(format!("{}: {} не из {}", or_root(path), short(v), Value::Array(e.clone()))); } }
    if let (Some(min), Some(x)) = (schema.get("minimum").and_then(|m| m.as_f64()), v.as_f64()) { if x < min { errs.push(format!("{}: {x} < {min}", or_root(path))); } }
    if let Some(Value::Array(any)) = schema.get("anyOf") {
        if !any.iter().any(|s| { let mut e = Vec::new(); validate(s, v, path, &mut e); e.is_empty() }) { errs.push(format!("{}: не подходит ни под один вариант", or_root(path))); }
    }
    if let Value::Object(m) = v {
        if let Some(Value::Array(req)) = schema.get("required") {
            for r in req { if let Some(k) = r.as_str() { if !m.contains_key(k) { errs.push(format!("{}: нет обязательного поля {k}", or_root(path))); } } }
        }
        let props = schema.get("properties").and_then(|p| p.as_object());
        for (k, x) in m {
            let sub = format!("{path}/{k}");
            match props.and_then(|p| p.get(k)) {
                Some(s) => validate(s, x, &sub, errs),
                None => match schema.get("additionalProperties") {
                    Some(Value::Bool(false)) => errs.push(format!("{sub}: лишнее поле")),
                    Some(s @ Value::Object(_)) => validate(s, x, &sub, errs),
                    _ => {}
                },
            }
        }
    }
    if let (Value::Array(a), Some(items)) = (v, schema.get("items")) {
        for (i, x) in a.iter().enumerate() { validate(items, x, &format!("{path}/{i}"), errs); }
    }
}

fn or_root(p: &str) -> &str { if p.is_empty() { "/" } else { p } }
fn short(v: &Value) -> String { let s = v.to_string(); if s.len() > 40 { format!("{}…", &s[..s.char_indices().nth(40).map(|c| c.0).unwrap_or(s.len())]) } else { s } }

pub fn check(schema_src: &str, v: &Value) -> Vec<String> {
    let schema: Value = serde_json::from_str(schema_src).expect("встроенная схема — валидный JSON");
    let mut errs = Vec::new();
    validate(&schema, v, "", &mut errs);
    errs
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn manifest_schema() {
        let good = json!({"schema": "vt/1", "cmd": "shot", "ok": true, "exit": "ok", "exit_code": 0, "warnings": [], "artifacts": [{"kind": "shot", "file": "/a.png", "w": 1, "h": 1}]});
        assert!(check(MANIFEST, &good).is_empty(), "{:?}", check(MANIFEST, &good));
        let bad = json!({"schema": "vt/2", "cmd": "shot", "ok": "yes", "exit": "ok", "exit_code": 0});
        assert_eq!(check(MANIFEST, &bad).len(), 3, "{:?}", check(MANIFEST, &bad));
    }
}
