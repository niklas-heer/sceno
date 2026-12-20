//! Go `advise.Report`: validation, the deck-merged stack engine, every
//! slide's engine and prioritized recommendations.
use super::catalog;
use super::scene::{Finding, dedupe};
use super::validate::{Diag, Recommendation};
use super::{Facts, list, num, quote_path};
use serde_json::{Map, Value, json};

const HINT: &str = "Stack validation uses layered 2D planes (lanes→structure→edges→annotations→nodes→labels). Run sceno docs guide --json for shape catalog.";

/// Go `scene.MergeEvaluations(...).EngineReport()` plus the fields advise
/// reads from it.
struct Merged {
    engine: Value,
    score: u8,
    summary: String,
    findings: Vec<Finding>,
    representative: usize,
}

fn merged(facts: &Facts) -> Merged {
    let slides = &facts.slides;
    let Some(first) = slides.first() else {
        return Merged {
            engine: json!({
                "stack": {"plane_order": null, "counts": null},
                "scene_stack": {"canvas": {"x": 0, "y": 0, "w": 0, "h": 0}, "planes": null},
                "spacing": {
                    "units": "", "bounds_basis": "", "required_clearance": 0,
                    "pair_selection": "", "pair_limit": 0, "total_pairs": 0,
                    "candidate_pairs": 0, "truncated": false, "pairs": null, "nodes": null,
                    "canvas": {"bounds": {"x": 0, "y": 0, "w": 0, "h": 0}},
                },
                "rules_run": null,
                "findings": null,
                "summary": "",
                "score": 0,
                "visual_rules": catalog::visual_rules(),
            }),
            score: 0,
            summary: String::new(),
            findings: Vec::new(),
            representative: 0,
        };
    };
    let mut rep = first;
    for s in slides {
        if s.score < rep.score {
            rep = s;
        }
    }
    if slides.len() == 1 {
        return Merged {
            engine: first.engine_json(),
            score: first.score,
            summary: first.summary(),
            findings: first.findings.clone(),
            representative: 1,
        };
    }
    let mut findings = Vec::new();
    for s in slides {
        for f in &s.findings {
            let mut f = f.clone();
            f.issue.slide_index = s.index;
            f.issue.message = format!("slide {}: {}", s.index, f.issue.message);
            findings.push(f);
        }
    }
    dedupe(&mut findings);
    let summary = format!(
        "{} slides evaluated; deck score {}/100; {} finding(s)",
        slides.len(),
        rep.score,
        findings.len()
    );
    let mut engine = rep.engine_json();
    if let Value::Object(m) = &mut engine {
        m.insert(
            "findings".into(),
            list(findings.iter().map(|f| f.json(true)).collect()),
        );
        let issues: Vec<Value> = findings
            .iter()
            .filter(|f| f.severity != "hint")
            .map(|f| f.issue_json(true))
            .collect();
        if issues.is_empty() {
            m.remove("issues");
        } else {
            m.insert("issues".into(), Value::Array(issues));
        }
        m.insert("summary".into(), json!(summary));
        m.insert("score".into(), json!(rep.score));
    }
    Merged {
        engine,
        score: rep.score,
        summary,
        findings,
        representative: rep.index,
    }
}

/// Go `scene.EngineNarrative`.
fn narrative(m: &Merged) -> String {
    let mut parts = vec![m.summary.clone()];
    let mut kinds: Vec<&str> = Vec::new();
    for f in &m.findings {
        if matches!(f.severity, "error" | "warning") && !kinds.contains(&f.rule_id) {
            kinds.push(f.rule_id);
        }
    }
    if !kinds.is_empty() {
        parts.push(format!("rules: {}", kinds.join(", ")));
    }
    parts.join("; ")
}

struct Advice {
    diag: Diag,
    merged: Merged,
    recommendations: Vec<Recommendation>,
    summary: String,
    next_steps: Vec<String>,
}

fn advice(facts: &Facts, input: &str, version: &str) -> Advice {
    let diag = Diag::new(facts, input, version);
    let merged = merged(facts);
    let mut recommendations = diag.recommendations.clone();
    for f in &merged.findings {
        if !matches!(f.severity, "hint" | "warning") {
            continue;
        }
        recommendations.push(Recommendation {
            priority: if f.severity == "warning" { 2 } else { 3 },
            category: catalog::category_for_rule(f.rule_id),
            code: f.issue.code.clone(),
            message: f.issue.message.clone(),
            fix: f.issue.fix.clone(),
            example: f.issue.example.clone(),
        });
    }
    let mut seen = std::collections::BTreeSet::new();
    recommendations.retain(|r| seen.insert((r.category, r.message.clone())));
    let (summary, next_steps) = if diag.ok {
        let input = quote_path(input);
        let mut steps = vec![
            format!("sceno describe -i {input} --json"),
            format!("sceno render -i {input} -o output/sceno"),
        ];
        if let Some(f) = merged
            .findings
            .iter()
            .find(|f| f.severity == "warning" && !f.issue.fix.is_empty())
        {
            steps.insert(0, format!("{} — {}", f.issue.message, f.issue.fix));
        }
        (
            format!(
                "Valid spec; visual score {}/100. {}",
                merged.score,
                narrative(&merged)
            ),
            steps,
        )
    } else {
        (diag.summary.clone(), diag.next_steps.clone())
    };
    Advice {
        diag,
        merged,
        recommendations,
        summary,
        next_steps,
    }
}

pub fn json(facts: &Facts, input: &str, version: &str) -> Value {
    let a = advice(facts, input, version);
    let mut m = Map::new();
    m.insert("input".into(), json!(input));
    m.insert("tool".into(), json!("sceno"));
    m.insert("version".into(), json!(version));
    m.insert("validation_ok".into(), json!(a.diag.ok));
    m.insert("visual_score".into(), num(f64::from(a.merged.score)));
    m.insert(
        "stack".into(),
        a.merged.engine.get("stack").cloned().unwrap_or(Value::Null),
    );
    m.insert("engine".into(), a.merged.engine.clone());
    if a.merged.representative > 0 {
        m.insert("engine_slide_index".into(), json!(a.merged.representative));
    }
    let slides: Vec<Value> = facts
        .slides
        .iter()
        .map(|s| {
            let mut slide = Map::new();
            slide.insert("index".into(), json!(s.index));
            super::put(&mut slide, "title", json!(s.d.title));
            slide.insert("engine".into(), s.engine_json());
            Value::Object(slide)
        })
        .collect();
    m.insert("slides".into(), list(slides));
    m.insert("visual_rules".into(), catalog::visual_rules());
    m.insert(
        "recommendations".into(),
        list(a.recommendations.iter().map(Recommendation::json).collect()),
    );
    m.insert(
        "agent".into(),
        json!({"summary": a.summary, "next_steps": a.next_steps, "hint": HINT}),
    );
    Value::Object(m)
}

/// Go `advise.Report.WriteHuman`.
pub fn human(facts: &Facts, input: &str, version: &str) -> String {
    let a = advice(facts, input, version);
    let mut w = format!("{}\n\n", a.summary);
    w.push_str(&format!("visual score: {}/100\n", a.merged.score));
    // Go prints the plane counts with fmt's sorted map syntax.
    let counts = a
        .merged
        .engine
        .pointer("/stack/counts")
        .and_then(Value::as_object)
        .map(|c| {
            let mut pairs: Vec<String> = c.iter().map(|(k, v)| format!("{k}:{v}")).collect();
            pairs.sort();
            pairs.join(" ")
        })
        .unwrap_or_default();
    w.push_str(&format!("stack planes: map[{counts}]\n\n"));
    if !a.recommendations.is_empty() {
        w.push_str("recommendations:\n");
        for r in &a.recommendations {
            w.push_str(&format!("  [{}] {}\n", r.category, r.message));
            if !r.fix.is_empty() {
                w.push_str(&format!("    fix: {}\n", r.fix));
            }
        }
    }
    w
}
