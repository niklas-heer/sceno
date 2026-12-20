//! Shared evaluation entry point for the prototype CLI and offline editor.
use crate::{
    layout,
    model::{Diagram, Issue},
    parser, render, routing,
};
use serde::Serialize;

#[derive(Default)]
pub struct Report {
    pub ok: bool,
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
            let repairs = issue
                .slide_index
                .checked_sub(1)
                .and_then(|i| self.slides.get(i))
                .map(|d| crate::repair::suggestions(d, issue))
                .unwrap_or_default();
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

pub fn evaluate(source: &str) -> Report {
    let mut result = Report::default();
    let mut slides = match parser::parse(source) {
        Ok(slides) => slides,
        Err(errors) => return Report { errors, ..result },
    };
    for (index, d) in slides.iter_mut().enumerate() {
        let mut findings = layout::place(d);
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
    result.slides = slides;
    result
}

impl Report {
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
