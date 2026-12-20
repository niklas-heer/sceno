//! Go-compatible diagnostic reports for `validate`, `advise` and `describe`.
//!
//! A port of Go `internal/diag`, `internal/advise`, `internal/inspect` and the
//! report side of `internal/scene` onto the Rust engine's [`Report`]. Geometry
//! comes from the evaluated slides, so the JSON and text describe exactly what
//! render paints. Field names, nesting, `null` versus omitted values, message
//! formats and next steps follow the Go schema. Object keys are inserted in Go
//! field order; they print in that order only when `serde_json` keeps insertion
//! order.
use sceno_rs::engine::Report;
use sceno_rs::layout::{Weight, is_container, normalize_shape, text_width_weight};
use sceno_rs::model::{Diagram, Issue, Node, Rect};
use serde_json::{Map, Value, json};

mod advise;
mod catalog;
mod describe;
mod scene;
#[cfg(test)]
mod tests;
mod validate;

/// The Go-compatible JSON report for `validate`, `advise` or `describe`.
/// `input` is the display name of the source and `version` the tool version.
/// Any other command falls back to the validate schema.
pub fn json(command: &str, input: &str, version: &str, report: &Report) -> Value {
    let facts = Facts::new(report);
    match command {
        "advise" => advise::json(&facts, input, version),
        "describe" => describe::json(&facts, input, version),
        _ => validate::Diag::new(&facts, input, version).json(),
    }
}

/// The Go-compatible human-readable report for the same commands.
pub fn human(command: &str, input: &str, version: &str, report: &Report) -> String {
    let facts = Facts::new(report);
    match command {
        "advise" => advise::human(&facts, input, version),
        "describe" => describe::human(&facts, input, version),
        _ => validate::Diag::new(&facts, input, version).human(),
    }
}

/// Use the same clearances and measured content padding in the preview inspector.
pub(crate) fn spacing(d: &Diagram) -> Value {
    let slide = scene::Evaluation::new(d, 1, 0, Vec::new());
    slide.spacing_json(&slide.stack_items())
}

/// Everything the reports derive from one engine evaluation.
pub(crate) struct Facts<'a> {
    pub report: &'a Report,
    /// Repair suggestions aligned with `report.errors` and `report.warnings`.
    pub error_repairs: Vec<Vec<Value>>,
    pub warning_repairs: Vec<Vec<Value>>,
    pub slides: Vec<scene::Evaluation<'a>>,
}

impl<'a> Facts<'a> {
    fn new(report: &'a Report) -> Self {
        let repairs = |issue: &Issue| {
            report
                .suggestions(issue)
                .into_iter()
                .map(|r| json!(r))
                .collect()
        };
        let error_repairs = report.errors.iter().map(repairs).collect();
        let warning_repairs = report.warnings.iter().map(repairs).collect();
        let mut facts = Facts {
            report,
            error_repairs,
            warning_repairs,
            slides: Vec::new(),
        };
        facts.slides = report
            .slides
            .iter()
            .enumerate()
            .map(|(i, d)| {
                let score = report.slide_scores.get(i).copied().unwrap_or(0);
                let issues = facts.slide_issues(i + 1);
                scene::Evaluation::new(d, i + 1, score, issues)
            })
            .collect();
        facts
    }

    /// Engine issues of the 1-based `slide`, with their repair suggestions.
    fn slide_issues(&self, slide: usize) -> Vec<(&'a Issue, Vec<Value>)> {
        let r = self.report;
        r.errors
            .iter()
            .zip(&self.error_repairs)
            .chain(r.warnings.iter().zip(&self.warning_repairs))
            .filter(|(i, _)| i.slide_index == slide)
            .map(|(i, rep)| (i, rep.clone()))
            .collect()
    }

    pub fn multi(&self) -> bool {
        self.report.slides.len() > 1
    }
}

// ---------------------------------------------------------------------------
// Shared helpers

/// Go prints whole floats without a fraction; keep that in JSON numbers.
pub(crate) fn num(v: f64) -> Value {
    if v.is_finite() && v.fract() == 0.0 && v.abs() < 9.0e15 {
        Value::from(v as i64)
    } else if v.is_finite() {
        Value::from(v)
    } else {
        Value::Null
    }
}

pub(crate) fn rect(r: Rect) -> Value {
    json!({"x": num(r.x), "y": num(r.y), "w": num(r.w), "h": num(r.h)})
}

/// Go `%.0f`.
pub(crate) fn f0(v: f64) -> String {
    let s = format!("{v:.0}");
    if s == "-0" { "0".into() } else { s }
}

/// Go `%q` for the identifiers and labels reports quote.
pub(crate) fn q(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if c.is_control() => out.push_str(&format!("\\x{:02x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Go `diag.quote`: wrap paths containing blanks; name a default when empty.
pub(crate) fn quote_path(s: &str) -> String {
    if s.is_empty() {
        "sceno.kdl".into()
    } else if s.contains([' ', '\t']) {
        format!("\"{s}\"")
    } else {
        s.into()
    }
}

/// Inserts `value` unless it is empty (Go `omitempty`).
pub(crate) fn put(map: &mut Map<String, Value>, key: &str, value: Value) {
    let empty = match &value {
        Value::Null => true,
        Value::Bool(b) => !b,
        Value::String(s) => s.is_empty(),
        Value::Array(a) => a.is_empty(),
        Value::Object(o) => o.is_empty(),
        Value::Number(n) => n.as_f64() == Some(0.0),
    };
    if !empty {
        map.insert(key.into(), value);
    }
}

/// A Go nil slice prints as `null`.
pub(crate) fn list(items: Vec<Value>) -> Value {
    if items.is_empty() {
        Value::Null
    } else {
        Value::Array(items)
    }
}

pub(crate) fn strings(items: &[String]) -> Value {
    Value::Array(items.iter().cloned().map(Value::from).collect())
}

pub(crate) fn gap(d: &Diagram) -> f64 {
    if d.gap > 0.0 && d.gap.is_finite() {
        d.gap
    } else {
        28.0
    }
}

fn padding(d: &Diagram) -> f64 {
    if d.padding > 0.0 && d.padding.is_finite() {
        d.padding
    } else {
        20.0
    }
}

pub(crate) fn prop<'n>(n: &'n Node, key: &str) -> Option<&'n str> {
    n.props.get(key).map(|s| s.trim()).filter(|s| !s.is_empty())
}

pub(crate) fn prop_num(n: &Node, key: &str) -> Option<f64> {
    prop(n, key)
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|v| v.is_finite())
}

/// Shapes placed with both `x` and `y`.
pub(crate) fn fixed(n: &Node) -> bool {
    prop_num(n, "x").is_some() && prop_num(n, "y").is_some()
}

pub(crate) fn container(n: &Node) -> bool {
    container_kind(&n.kind)
}

pub(crate) fn container_kind(kind: &str) -> bool {
    is_container(kind) || is_container(&normalize_shape(kind))
}

/// Go `model.Node.Layer`: the resolved column for relative placement,
/// otherwise the authored layer.
pub(crate) fn layer(d: &Diagram, n: &Node) -> i32 {
    let relative = d.nodes.iter().any(|n| {
        ["rightOf", "leftOf", "above", "below", "near"]
            .iter()
            .any(|k| prop(n, k).is_some())
    });
    if relative && n.column >= 0 {
        return n.column;
    }
    prop(n, "at")
        .and_then(|at| at.split(',').next())
        .or_else(|| ["layer", "col", "column"].iter().find_map(|k| prop(n, k)))
        .and_then(|s| s.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v >= 0.0)
        .map(|v| v.min(10_001.0) as i32)
        .unwrap_or(0)
}

/// Grouping column: the grid column, or the layer without a grid slot.
pub(crate) fn group_column(d: &Diagram, n: &Node) -> i32 {
    if n.column < 0 { layer(d, n) } else { n.column }
}

pub(crate) fn edge_key(d: &Diagram, i: usize) -> String {
    let e = &d.edges[i];
    format!("{}-{}-{}", e.from, e.to, i)
}

/// Go `composition.Bounds`: the exported canvas around nodes, routes and
/// title chrome.
pub(crate) fn canvas(d: &Diagram) -> Rect {
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (1e9f64, 1e9f64, -1e9f64, -1e9f64);
    let mut expand = |x: f64, y: f64| {
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
    };
    for n in &d.nodes {
        expand(n.rect.x, n.rect.y);
        expand(n.rect.right(), n.rect.bottom());
    }
    for e in &d.edges {
        for p in &e.points {
            expand(p.x, p.y);
        }
    }
    if min_x > 1e8 {
        return Rect {
            x: 0.,
            y: 0.,
            w: 800.,
            h: 600.,
        };
    }
    let pad = padding(d).max(16.) + 20.;
    min_x -= pad;
    max_x += pad;
    max_y += pad;
    min_y -= if !d.subtitle.is_empty() {
        108.
    } else if !d.title.is_empty() {
        84.
    } else {
        pad
    };
    let required = title_width(d) + 64.;
    if required > max_x - min_x {
        let center = (min_x + max_x) / 2.;
        min_x = center - required / 2.;
        max_x = center + required / 2.;
    }
    Rect {
        x: min_x,
        y: min_y,
        w: max_x - min_x,
        h: max_y - min_y,
    }
}

fn title_width(d: &Diagram) -> f64 {
    let mut w: f64 = 0.;
    if !d.title.is_empty() {
        w = text_width_weight(&d.title, 28., Weight::Bold);
    }
    if !d.subtitle.is_empty() {
        w = w.max(text_width_weight(&d.subtitle, 14., Weight::Regular));
    }
    w
}

/// Go `composition.ChromeBounds`: the title and subtitle band.
pub(crate) fn chrome(d: &Diagram, canvas: Rect) -> Option<Rect> {
    if d.title.is_empty() && d.subtitle.is_empty() {
        return None;
    }
    let (mut top, mut bottom) = (f64::INFINITY, f64::NEG_INFINITY);
    if !d.title.is_empty() {
        top = canvas.y + 36. - 28.;
        bottom = canvas.y + 36. + 4.;
    }
    if !d.subtitle.is_empty() {
        top = top.min(canvas.y + 64. - 14.);
        bottom = bottom.max(canvas.y + 64. + 4.);
    }
    Some(Rect {
        x: canvas.x + 32.,
        y: top,
        w: title_width(d),
        h: bottom - top,
    })
}

/// Go `inspect.region`: a 3×3 canvas cell name.
pub(crate) fn region(cx: f64, cy: f64, c: Rect) -> &'static str {
    if c.w < 1. || c.h < 1. {
        return "center";
    }
    let cell = |v: f64, start: f64, len: f64| {
        let mut i = 0;
        if v > start + len / 3. {
            i = 1;
        }
        if v > start + 2. * len / 3. {
            i = 2;
        }
        i
    };
    const NAMES: [[&str; 3]; 3] = [
        ["top-left", "top-center", "top-right"],
        ["middle-left", "center", "middle-right"],
        ["bottom-left", "bottom-center", "bottom-right"],
    ];
    NAMES[cell(cy, c.y, c.h)][cell(cx, c.x, c.w)]
}

pub(crate) fn intersection(a: Rect, b: Rect) -> Rect {
    let x = a.x.max(b.x);
    let y = a.y.max(b.y);
    Rect {
        x,
        y,
        w: (a.right().min(b.right()) - x).max(0.),
        h: (a.bottom().min(b.bottom()) - y).max(0.),
    }
}

pub(crate) fn union(current: Option<Rect>, next: Rect) -> Rect {
    match current {
        None => next,
        Some(c) => {
            let x = c.x.min(next.x);
            let y = c.y.min(next.y);
            Rect {
                x,
                y,
                w: c.right().max(next.right()) - x,
                h: c.bottom().max(next.bottom()) - y,
            }
        }
    }
}
