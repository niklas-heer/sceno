//! Compile the website's finite set of note positions with the native engine.
//! Every offered edit passes the same source and geometry checks as preview.
#[allow(dead_code)]
mod publication;
#[allow(dead_code)]
mod reports;
use sceno_rs::{engine::evaluate, render, repair};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, VecDeque};

const SOURCE: &str = include_str!("../../website/scenes/checkout.kdl");
const TEXTS: [&str; 2] = [
    r"Fraud check\nin May",
    r"Fraud check for large\norders from May",
];
const START: Edit = Edit(0, 264, 96);
const X: [i32; 2] = [24, 288];
const Y: [i32; 2] = [96, 432];
const STEP: usize = 24;

#[derive(Clone, Copy, PartialEq)]
struct Edit(usize, i32, i32);
impl Edit {
    fn key(self) -> String {
        format!("{},{},{}", self.0, self.1, self.2)
    }
    fn line(self) -> String {
        format!(
            r#"shape note plan "{}" x={} y={}"#,
            TEXTS[self.0], self.1, self.2
        )
    }
    fn source(self) -> String {
        SOURCE.replacen(&START.line(), &self.line(), 1)
    }
}

fn bounds(svg: &str) -> [f64; 4] {
    svg.split_once("viewBox=\"")
        .unwrap()
        .1
        .split_once('"')
        .unwrap()
        .0
        .split_whitespace()
        .map(|s| s.parse().unwrap())
        .collect::<Vec<_>>()
        .try_into()
        .unwrap()
}

fn main() {
    // The host page loads Inter once. Avoid writing four embedded fonts to a
    // temporary file for every individual shape and icon in the handbook.
    if std::env::args().nth(1).as_deref() == Some("--svg") {
        let source = std::io::read_to_string(std::io::stdin()).expect("read the example KDL");
        let report = evaluate(&source);
        assert!(report.ok, "invalid website example: {:?}", report.errors);
        assert_eq!(report.slides.len(), 1, "expected one diagram");
        print!("{}", render::svg(&report.slides[0]));
        return;
    }
    let mut queue = VecDeque::new();
    for t in 0..TEXTS.len() {
        for y in (Y[0]..=Y[1]).step_by(STEP) {
            for x in (X[0]..=X[1]).step_by(STEP) {
                queue.push_back(Edit(t, x, y))
            }
        }
    }
    assert!(SOURCE.contains(&START.line()));
    let mut scenes = BTreeMap::new();
    let mut pieces = Vec::new();
    let mut ids = HashMap::new();
    let [mut left, mut top, mut right, mut bottom] = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    let mut clearance = None;
    while let Some(edit) = queue.pop_front() {
        if scenes.contains_key(&edit.key()) {
            continue;
        }
        let source = edit.source();
        let report = evaluate(&source);
        let d = &report.slides[0];
        let details = reports::json(
            "validate",
            "checkout.kdl",
            include_str!("../../internal/version/VERSION").trim(),
            &report,
        );
        let rect = d.nodes.iter().find(|n| n.id == "plan").unwrap().rect;
        clearance.get_or_insert(d.gap / 2.);
        let mut fixes = Vec::new();
        for (i, issue) in report.errors.iter().enumerate() {
            for candidate in repair::candidates(d, issue)
                .into_iter()
                .filter(|r| r.target == "plan")
            {
                let mut fix =
                    json!({"issue":i,"properties":candidate.properties,"move":[0,0],"ok":false});
                if let Ok(after) = repair::apply(&source, 1, &issue.nodes, &candidate) {
                    let mut next = edit;
                    for (key, value) in &candidate.properties {
                        let n = value.parse().expect("integral demo coordinates");
                        match key.as_str() {
                            "x" => next.1 = n,
                            "y" => next.2 = n,
                            _ => panic!("only move the note"),
                        }
                    }
                    assert_eq!(next.source(), after);
                    if evaluate(&after).ok {
                        fix["ok"] = json!(true);
                        fix["move"] = json!([next.1 - edit.1, next.2 - edit.2]);
                        fix["to"] = json!(next.key());
                        queue.push_back(next);
                    }
                }
                fixes.push(fix);
            }
        }
        let svg = render::svg(d);
        let [x, y, w, h] = bounds(&svg);
        if (X[0]..=X[1]).contains(&edit.1) && (Y[0]..=Y[1]).contains(&edit.2) {
            left = left.min(x);
            top = top.min(y);
            right = right.max(x + w);
            bottom = bottom.max(y + h);
        }
        let mut indexes = Vec::new();
        for piece in svg.replacen('>', ">{{fonts}}", 1).split_inclusive('>') {
            let id = *ids.entry(piece.to_owned()).or_insert_with(|| {
                pieces.push(piece.to_owned());
                pieces.len() - 1
            });
            indexes.push(id);
        }
        let warnings: Vec<_> = details["warnings"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|w| json!({"code":w["code"],"message":w["message"]}))
            .collect();
        scenes.insert(
            edit.key(),
            json!({"ok":report.ok,"score":report.visual_score,"rect":rect,
            "errors":details["errors"].as_array().cloned().unwrap_or_default(),"warnings":warnings,
            "repairs":fixes,"box":[x,y,w,h],"svg":indexes}),
        );
    }
    let starter = evaluate(include_str!(
        "../../internal/starter/templates/service-architecture.kdl"
    ));
    assert!(starter.ok);
    let mut parts = publication::font_parts();
    parts[0].insert_str(0, "<style>");
    parts[4].push_str("</style>");
    let data: Value = json!({"step":STEP,"start":START.key(),"x":X,"y":Y,"texts":TEXTS,"source":SOURCE,
        "scenes":scenes,"fontCSS":parts,"pieces":pieces,"clearance":clearance,"box":[left,top,right-left,bottom-top],
        "starter":render::svg(&starter.slides[0])});
    println!("{data}");
}
