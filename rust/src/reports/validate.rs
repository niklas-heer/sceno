//! Go `diag.Report`: the `validate` schema, agent next steps and
//! recommendations, also the validation half of `advise`.
use super::catalog;
use super::scene::Diagnostic;
use super::{Facts, list, put, quote_path};
use serde_json::{Map, Value, json};
use std::collections::{BTreeSet, HashSet};
use std::ops::Bound::{Included, Unbounded};

const PARSE_EXAMPLE: &str =
    "diagram title=\"Test\" layout=auto gap=32 {\n  shape box a \"A\" at=0,0\n}";
const HINT: &str = "Run `sceno docs guide --json` for full spec, shapes, icons, and workflow.";

/// Go `diag.Recommendation`.
#[derive(Debug, Clone)]
pub struct Recommendation {
    pub priority: u8,
    pub category: &'static str,
    pub code: String,
    pub message: String,
    pub fix: String,
    pub example: String,
}

impl Recommendation {
    pub fn json(&self) -> Value {
        let mut m = Map::new();
        m.insert("priority".into(), json!(self.priority));
        m.insert("category".into(), json!(self.category));
        put(&mut m, "code", json!(self.code));
        m.insert("message".into(), json!(self.message));
        m.insert("fix".into(), json!(self.fix));
        put(&mut m, "example", json!(self.example));
        Value::Object(m)
    }
}

/// Go `diag.Report` after `Enrich` and `EnrichRecommendations`.
pub struct Diag {
    pub ok: bool,
    pub input: String,
    pub(super) command_input: String,
    pub version: String,
    pub errors: Vec<Diagnostic>,
    pub warnings: Vec<Diagnostic>,
    pub recommendations: Vec<Recommendation>,
    pub nodes: usize,
    pub edges: usize,
    pub slides: usize,
    pub collisions: usize,
    pub summary: String,
    pub next_steps: Vec<String>,
}

impl Diag {
    pub fn new(facts: &Facts, input: &str, version: &str) -> Self {
        let r = facts.report;
        let multi = facts.multi();
        let prefix = |mut d: Diagnostic| {
            if multi && d.slide_index > 0 {
                d.message = format!("slide {}: {}", d.slide_index, d.message);
            }
            d
        };
        let (mut errors, mut warnings) = (Vec::new(), Vec::new());
        // Parsing can fail within a numbered slide before layout produces any slides.
        for ((issue, repairs), error) in r
            .errors
            .iter()
            .zip(&facts.error_repairs)
            .map(|x| (x, true))
            .chain(
                r.warnings
                    .iter()
                    .zip(&facts.warning_repairs)
                    .map(|x| (x, false)),
            )
        {
            if issue.slide_index != 0 && issue.slide_index <= r.slides.len() {
                continue;
            }
            let mut d = Diagnostic::from_issue(None, issue, repairs.clone());
            if d.code == "parse_error" && r.syntax_error {
                d.example = PARSE_EXAMPLE.into();
            }
            if error {
                errors.push(d)
            } else {
                warnings.push(d)
            }
        }
        let mut collisions = 0;
        for s in &facts.slides {
            for c in &s.collisions {
                collisions += 1;
                errors.push(prefix(c.clone()));
            }
        }
        for s in &facts.slides {
            for f in &s.findings {
                let d = prefix(f.issue.clone());
                if f.severity == "error" {
                    errors.push(d)
                } else {
                    warnings.push(d)
                }
            }
            for o in &s.other {
                let d = prefix(o.clone());
                if o.error {
                    errors.push(d)
                } else {
                    warnings.push(d)
                }
            }
        }
        let mut diag = Diag {
            ok: r.ok,
            input: input.into(),
            command_input: {
                use sceno_rs::engine::RenderStyle;
                let suffix = match r.style_override {
                    Some(RenderStyle::Illustrated) => " --style illustrated",
                    Some(RenderStyle::Polished) => " --style polished",
                    Some(RenderStyle::Sketch) => " --style sketch",
                    None => "",
                };
                format!("{}{suffix}", quote_path(input))
            },
            version: version.into(),
            errors,
            warnings,
            recommendations: Vec::new(),
            nodes: r.slides.iter().map(|d| d.nodes.len()).sum(),
            edges: r.slides.iter().map(|d| d.edges.len()).sum(),
            slides: r.slides.len(),
            collisions,
            summary: String::new(),
            next_steps: Vec::new(),
        };
        diag.enrich();
        diag.recommendations = diag.build_recommendations();
        diag.enrich_recommendations();
        diag
    }

    /// Go `Report.Enrich`.
    fn enrich(&mut self) {
        let input = &self.command_input;
        if self.ok {
            self.summary = "Spec is valid; safe to render.".into();
            self.next_steps = vec![
                format!("sceno advise -i {input} --json"),
                format!("sceno describe -i {input} --json"),
                format!("sceno render -i {input} -o output/sceno"),
            ];
            if self.slides > 1 {
                self.next_steps.push(format!(
                    "sceno render -i {input} -o output/deck.slides.html -format slides"
                ));
            }
            return;
        }
        let mut parts = Vec::new();
        if !self.errors.is_empty() {
            parts.push(format!("{} error(s)", self.errors.len()));
        }
        if !self.warnings.is_empty() {
            parts.push(format!("{} warning(s)", self.warnings.len()));
        }
        self.summary = format!("{} — fix errors before render.", parts.join(", "));
        for issue in self.errors.iter_mut().chain(self.warnings.iter_mut()) {
            if let Some((fix, example)) = catalog::catalog(&issue.code) {
                if issue.fix.is_empty() {
                    issue.fix = fix.into();
                }
                if issue.example.is_empty() {
                    issue.example = example.into();
                }
            }
        }
        for (i, e) in self.errors.iter().enumerate() {
            let mut step = format!("Fix error {} ({})", i + 1, e.code);
            if !e.message.is_empty() {
                step.push_str(&format!(": {}", e.message));
            }
            if !e.fix.is_empty() {
                step.push_str(&format!(" — {}", e.fix));
            }
            self.next_steps.push(step);
        }
        self.next_steps
            .push(format!("Run: sceno validate -i {input} --json"));
        self.next_steps.push(format!(
            "When ok is true: sceno render -i {input} -o output/sceno"
        ));
    }

    /// Go `diag.BuildRecommendations`.
    fn build_recommendations<'a>(&'a self) -> Vec<Recommendation> {
        let mut out: Vec<Recommendation> = Vec::new();
        let mut seen = HashSet::new();
        let mut add = |priority,
                       category: &'static str,
                       code: &'a str,
                       message: &'a str,
                       fix: &str,
                       example: &str| {
            if !seen.insert((category, code, message)) {
                return;
            }
            out.push(Recommendation {
                priority,
                category,
                code: code.into(),
                message: message.into(),
                fix: fix.into(),
                example: example.into(),
            });
        };
        for w in &self.warnings {
            add(
                catalog::priority_for_code(&w.code),
                catalog::category_for_code(&w.code),
                &w.code,
                &w.message,
                &w.fix,
                &w.example,
            );
        }
        let input = &self.command_input;
        if self.ok && self.warnings.is_empty() {
            add(
                3,
                "workflow",
                "render_ready",
                "Spec validates cleanly — layout looks good from geometry checks.",
                &format!(
                    "Run sceno describe -i {input} --json, then sceno render -i {input} -o output/sceno."
                ),
                &format!("sceno render -i {input} -o output/sceno"),
            );
        }
        if let Some(e) = self.errors.first().filter(|_| !self.ok) {
            add(
                1,
                "validation",
                &e.code,
                "Fix blocking errors before render.",
                &e.fix,
                &e.example,
            );
        }
        out.sort_by(|a, b| {
            a.priority
                .cmp(&b.priority)
                .then_with(|| a.message.cmp(&b.message))
        });
        out
    }

    /// Go `Report.EnrichRecommendations`.
    fn enrich_recommendations(&mut self) {
        // Preserve the Go prefix rule. In sorted order, the first step at
        // or after the prefix tells us whether any matching step exists.
        let mut seen: BTreeSet<_> = self.next_steps.iter().cloned().collect();
        let mut added = Vec::new();
        for rec in &self.recommendations {
            if rec.priority > 2 {
                continue;
            }
            let mut step = rec.message.clone();
            if !rec.fix.is_empty() {
                step.push_str(&format!(" — {}", rec.fix));
            }
            let prefix = step.split(" — ").next().unwrap_or_default();
            if seen
                .range::<str, _>((Included(prefix), Unbounded))
                .next()
                .is_some_and(|s| s.starts_with(prefix))
            {
                continue;
            }
            seen.insert(step.clone());
            added.push(step);
        }
        added.reverse();
        added.append(&mut self.next_steps);
        self.next_steps = added;
    }

    pub fn json(&self) -> Value {
        let mut stats = Map::new();
        stats.insert("nodes".into(), json!(self.nodes));
        stats.insert("edges".into(), json!(self.edges));
        put(&mut stats, "slides", json!(self.slides));
        stats.insert("collisions".into(), json!(self.collisions));
        let mut agent = Map::new();
        agent.insert("tool".into(), json!("sceno"));
        put(&mut agent, "version", json!(self.version));
        agent.insert("render_ready".into(), json!(self.ok));
        put(&mut agent, "summary", json!(self.summary));
        put(&mut agent, "next_steps", json!(self.next_steps));
        agent.insert("hint".into(), json!(HINT));
        let mut m = Map::new();
        m.insert("ok".into(), json!(self.ok));
        m.insert("input".into(), json!(self.input));
        m.insert(
            "errors".into(),
            list(self.errors.iter().map(Diagnostic::json).collect()),
        );
        m.insert(
            "warnings".into(),
            list(self.warnings.iter().map(Diagnostic::json).collect()),
        );
        put(
            &mut m,
            "recommendations",
            Value::Array(
                self.recommendations
                    .iter()
                    .map(Recommendation::json)
                    .collect(),
            ),
        );
        m.insert("stats".into(), Value::Object(stats));
        m.insert("agent".into(), Value::Object(agent));
        Value::Object(m)
    }

    /// Go `Report.WriteHuman`.
    pub fn human(&self) -> String {
        let mut w = String::new();
        if self.ok {
            w.push_str("ok — ready to render\n");
            if self.nodes > 0 || self.slides > 0 {
                w.push_str(&format!("  nodes: {}  edges: {}", self.nodes, self.edges));
                if self.slides > 0 {
                    w.push_str(&format!("  slides: {}", self.slides));
                }
                w.push('\n');
            }
            if let Some(step) = self.next_steps.first() {
                w.push_str(&format!("  next: {step}\n"));
            }
            return w;
        }
        w.push_str(&format!("{}\n\n", self.summary));
        for (kind, issues) in [("error", &self.errors), ("warn", &self.warnings)] {
            for e in issues {
                w.push_str(&format!("{kind}: {}: {}\n", e.code, e.message));
                if !e.fix.is_empty() {
                    w.push_str(&format!("  fix: {}\n", e.fix));
                }
                if !e.example.is_empty() {
                    w.push_str("  example:\n");
                    for line in e.example.split('\n') {
                        w.push_str(&format!("    {line}\n"));
                    }
                }
            }
        }
        if !self.next_steps.is_empty() {
            w.push_str("\nnext steps:\n");
            for s in &self.next_steps {
                w.push_str(&format!("  • {s}\n"));
            }
        }
        w.push_str("\nhint: sceno docs guide --json\n");
        w
    }
}
