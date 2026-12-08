//! Lighthouse: запуск в контейнере и компактная сводка вместо мегабайтного JSON.
use crate::docker::Spec;
use crate::util::*;
use anyhow::{bail, Context, Result};
use base64::Engine;
use serde_json::{json, Value};

pub fn run(mut args: Vec<String>) -> Result<i32> {
    let raw = take_flag(&mut args, "--raw");
    let json_out = take_flag(&mut args, "--json");
    let min: Option<f64> = take_opt(&mut args, "--min")?.map(|s| s.parse()).transpose().context("--min: число 0..100")?;
    if !args.iter().any(|a| a.starts_with("--chrome-flags")) {
        args.push("--chrome-flags=--headless --no-sandbox".into());
    }
    if let Some(url) = args.first_mut() { *url = crate::docker::host_url(url); }
    if raw {
        let mut full = vec!["lighthouse".to_string()];
        full.extend(args);
        return Spec { args: full, ..Default::default() }.run();
    }
    if args.is_empty() || args[0].starts_with('-') {
        bail!("usage: vt lh <url> [--min N] [--raw] [флаги lighthouse]");
    }
    ensure_vt()?;
    std::fs::create_dir_all(".vt/lh")?;
    let report = format!(".vt/lh/report-{}.json", ts());
    let mut full = vec!["lighthouse".to_string()];
    full.extend(args);
    full.extend(["--output=json".into(), format!("--output-path={report}"), "--quiet".into()]);
    let code = Spec { args: full, ..Default::default() }.run()?;
    if code != 0 {
        bail!("lighthouse завершился с кодом {code}");
    }
    let rep: Value = serde_json::from_slice(&std::fs::read(&report)?).context("не разобрать отчёт lighthouse")?;
    let (summary, lowest) = summarize(&rep);
    let mut out = summary;
    // скриншот страницы, как её видел Lighthouse
    if let Some(data) = rep["audits"]["final-screenshot"]["details"]["data"].as_str() {
        if let Some((_, b64)) = data.split_once(',') {
            let bytes = base64::engine::general_purpose::STANDARD.decode(b64)?;
            let shot = report.replace(".json", ".jpg");
            std::fs::write(&shot, bytes)?;
            out["screenshot"] = json!(abs(&shot));
        }
    }
    out["report"] = json!(abs(&report));
    emit(&out, json_out);
    Ok(match min {
        Some(m) if lowest < m => 1,
        _ => 0,
    })
}

/// Возвращает сводку и минимальную оценку категорий (0..100).
pub fn summarize(rep: &Value) -> (Value, f64) {
    let mut scores = serde_json::Map::new();
    let mut lowest = 100.0_f64;
    if let Some(cats) = rep["categories"].as_object() {
        for (id, c) in cats {
            if let Some(s) = c["score"].as_f64() {
                let p = (s * 100.0).round();
                lowest = lowest.min(p);
                scores.insert(id.clone(), json!(p));
            }
        }
    }
    let mut metrics = serde_json::Map::new();
    for (k, id) in [("FCP", "first-contentful-paint"), ("LCP", "largest-contentful-paint"), ("TBT", "total-blocking-time"),
                    ("CLS", "cumulative-layout-shift"), ("SI", "speed-index")] {
        if let Some(d) = rep["audits"][id]["displayValue"].as_str() {
            metrics.insert(k.into(), json!(d.replace('\u{a0}', " ")));
        }
    }
    let mut failing: Vec<(f64, Value)> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    if let Some(cats) = rep["categories"].as_object() {
        for c in cats.values() {
            for r in c["auditRefs"].as_array().into_iter().flatten() {
                let id = r["id"].as_str().unwrap_or("");
                if r["weight"].as_f64().unwrap_or(0.0) <= 0.0 || !seen.insert(id.to_string()) { continue; }
                let a = &rep["audits"][id];
                if let Some(s) = a["score"].as_f64() {
                    if s < 0.9 {
                        failing.push((s, json!({"id": id, "score": (s * 100.0).round(), "title": a["title"], "value": a["displayValue"]})));
                    }
                }
            }
        }
    }
    failing.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    let failing: Vec<Value> = failing.into_iter().take(10).map(|(_, v)| v).collect();
    (json!({"scores": scores, "metrics": metrics, "failing": failing}), lowest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_extracts_scores_and_failures() {
        let rep = json!({
            "categories": {"performance": {"score": 0.95, "auditRefs": [{"id": "a", "weight": 1}]},
                           "seo": {"score": 0.82, "auditRefs": [{"id": "b", "weight": 1}, {"id": "c", "weight": 0}]}},
            "audits": {"a": {"score": 1, "title": "A"}, "b": {"score": 0, "title": "B", "displayValue": "bad"},
                       "c": {"score": 0, "title": "C"}, "first-contentful-paint": {"displayValue": "0.3\u{a0}s"}}
        });
        let (s, lowest) = summarize(&rep);
        assert_eq!(lowest, 82.0);
        assert_eq!(s["scores"]["performance"], 95.0);
        assert_eq!(s["metrics"]["FCP"], "0.3 s");
        assert_eq!(s["failing"].as_array().unwrap().len(), 1); // c имеет weight 0
        assert_eq!(s["failing"][0]["id"], "b");
    }
}
