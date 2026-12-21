//! Shared evaluation entry point for the native CLI and offline editor.
use crate::{
    layout,
    model::{Diagram, Issue},
    parser, render, routing,
};
use serde::Serialize;

#[derive(Default)]
pub struct Report {
    pub style_override: Option<RenderStyle>,
    pub ok: bool,
    /// A syntax error prevents inspection. Semantic issues still support advice.
    pub syntax_error: bool,
    pub visual_score: u8,
    pub slide_scores: Vec<u8>,
    pub errors: Vec<Issue>,
    pub warnings: Vec<Issue>,
    pub slides: Vec<Diagram>,
}

// Keep presentation-only candidates out of layout and routing. A candidate
// remains a suggestion until repair::apply verifies it against the current source.
impl Serialize for Report {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Diagnostic<'a> {
            #[serde(flatten)]
            issue: &'a Issue,
            #[serde(skip_serializing_if = "Vec::is_empty")]
            repairs: Vec<crate::repair::Repair>,
        }
        #[derive(Serialize)]
        struct Output<'a> {
            ok: bool,
            visual_score: u8,
            slide_scores: &'a [u8],
            errors: Vec<Diagnostic<'a>>,
            warnings: Vec<Diagnostic<'a>>,
            slides: &'a [Diagram],
        }
        let diagnostic = |issue| {
            let issue: &Issue = issue;
            let repairs = self.suggestions(issue);
            Diagnostic { issue, repairs }
        };
        Output {
            ok: self.ok,
            visual_score: self.visual_score,
            slide_scores: &self.slide_scores,
            errors: self.errors.iter().map(diagnostic).collect(),
            warnings: self.warnings.iter().map(diagnostic).collect(),
            slides: &self.slides,
        }
        .serialize(serializer)
    }
}

/// Evaluates `source` with collision resolution, as `validate` and `render`
/// do by default.
pub fn evaluate(source: &str) -> Report {
    evaluate_with_fix(source, true)
}

/// Evaluates `source`, resolving node collisions only when `fix_collisions`
/// is set. Off, it backs `validate -fix=false` and `render -no-fix`: nodes
/// keep their authored and grid positions and every overlap is an error.
pub fn evaluate_with_fix(source: &str, fix_collisions: bool) -> Report {
    evaluate_for_render(source, fix_collisions, None)
}

pub use crate::parser::RenderStyle;

pub fn evaluate_for_render(
    source: &str,
    fix_collisions: bool,
    style: Option<RenderStyle>,
) -> Report {
    let mut result = Report {
        style_override: style,
        ..Report::default()
    };
    let mut slides = match parser::parse_detailed(source, style) {
        Ok(slides) => slides,
        Err(failure) => {
            return Report {
                errors: failure.issues,
                style_override: style,
                syntax_error: failure.syntax,
                ..result
            };
        }
    };
    for (index, d) in slides.iter_mut().enumerate() {
        let mut findings = layout::place_with_fix(d, fix_collisions);
        // A collision still has complete geometry. Compare connector and
        // text findings both before and after a proposed move.
        let score = if findings.iter().all(|i| i.warning || i.code == "collision") {
            findings.extend(routing::route(d));
            let (score, additional) = crate::advice::analyze(d, &findings);
            findings.extend(additional);
            score
        } else {
            0
        };
        result.slide_scores.push(score);
        for mut issue in findings {
            issue.slide_index = index + 1;
            if issue.warning {
                result.warnings.push(issue)
            } else {
                result.errors.push(issue)
            }
        }
    }
    result.visual_score = result
        .slide_scores
        .iter()
        .min()
        .copied()
        .unwrap_or_default();
    result.ok = result.errors.is_empty() && !slides.is_empty();
    render::fit_deck(&mut slides);
    result.slides = slides;
    result
}

impl Report {
    /// Include manual suggestions in reports. Source edits must still pass repair::apply.
    pub fn suggestions(&self, issue: &Issue) -> Vec<crate::repair::Repair> {
        issue
            .slide_index
            .checked_sub(1)
            .and_then(|i| self.slides.get(i))
            .map(|d| crate::repair::suggestions(d, issue))
            .unwrap_or_default()
    }

    pub fn svgs(&self) -> Vec<String> {
        if self.ok {
            self.slides.iter().map(render::svg).collect()
        } else {
            Vec::new()
        }
    }
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn evaluate_kdl(source: &str) -> String {
    let report = evaluate(source);
    serde_json::to_string(&(&report, report.svgs())).expect("serializable report")
}

#[cfg(all(target_arch = "wasm32", feature = "morrow"))]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn expand_component(script: &str, input: &str) -> Result<String, String> {
    crate::components::expand(script, input)
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn apply_repair(source: &str, request: &str) -> Result<String, String> {
    #[derive(serde::Deserialize)]
    struct Request {
        slide_index: usize,
        nodes: Vec<String>,
        candidate: crate::repair::Repair,
    }
    let req: Request = serde_json::from_str(request).map_err(|e| e.to_string())?;
    crate::repair::apply(source, req.slide_index, &req.nodes, &req.candidate)
}

#[cfg(test)]
mod tests {
    use super::*;

    const OVERLAP: &str = "diagram layout=hybrid gap=32 {\n  shape box a \"A\" at=0,0\n  shape box b \"B\" x=50 y=40\n  edge a -> b\n}\n";

    #[test]
    fn evaluate_resolves_collisions_by_default() {
        let report = evaluate(OVERLAP);
        assert!(report.ok, "{:?}", report.errors);
        let with_fix = evaluate_with_fix(OVERLAP, true);
        assert_eq!(report.slides, with_fix.slides);
        assert_eq!(report.visual_score, with_fix.visual_score);
    }

    #[test]
    fn evaluate_without_fix_reports_the_overlap() {
        let report = evaluate_with_fix(OVERLAP, false);
        assert!(!report.ok);
        let codes: Vec<&str> = report.errors.iter().map(|i| i.code.as_str()).collect();
        assert_eq!(codes, ["collision"]);
        assert_eq!(report.errors[0].slide_index, 1);
        // Collisions keep complete geometry, so routing still ran.
        assert!(report.slides[0].edges.iter().all(|e| !e.points.is_empty()));
        assert_ne!(report.slides, evaluate(OVERLAP).slides);
    }
}
