//! Every default build checks the public engine against the committed Go corpus.
use sceno_rs::engine::evaluate;
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};

fn coordinates(actual: &[f64], expected: &Value, name: &str) {
    let want = expected.as_array().unwrap();
    assert_eq!(actual.len(), want.len(), "{name}");
    for (a, b) in actual.iter().zip(want) {
        assert!(
            (a - b.as_f64().unwrap()).abs() <= 1e-6,
            "{name}: {a} != {b}"
        );
    }
}

fn findings(issues: &Value) -> Vec<Value> {
    issues
        .as_array()
        .unwrap()
        .iter()
        .map(|issue| {
            let mut row = vec![
                issue["code"].clone(),
                json!(issue["slide_index"].as_u64().unwrap_or(0)),
            ];
            if let Some(repairs) = issue["repairs"].as_array() {
                row.extend(
                    repairs
                        .iter()
                        .map(|r| json!([r["target"], r["properties"]])),
                );
            }
            Value::Array(row)
        })
        .collect()
}

// The renderer emits one text element per positioned run. Whitespace-only
// tokens contribute to the next run's advance but have no visible ink.
fn text_runs(svg: &str, reference: &Value, name: &str) {
    let mut expected = reference.as_array().unwrap().iter();
    for run in svg.split("<text ").skip(1) {
        let (attrs, rest) = run.split_once('>').unwrap();
        let text = rest.split_once("</text>").unwrap().0;
        if text.trim().is_empty() {
            continue;
        }
        let want = expected.next().unwrap();
        let attr = |prefix| {
            attrs
                .split_once(prefix)
                .unwrap()
                .1
                .split_once('"')
                .unwrap()
                .0
                .parse::<f64>()
                .unwrap()
        };
        assert_eq!(attr("x=\""), want[0].as_f64().unwrap(), "{name}: {text}");
        assert_eq!(attr("y=\""), want[1].as_f64().unwrap(), "{name}: {text}");
        assert_eq!(
            text.replace("&#34;", "&quot;").replace("&#39;", "&apos;"),
            want[2],
            "{name}"
        );
    }
    assert!(expected.next().is_none(), "{name}: missing text");
}

#[test]
fn repository_corpus_matches_go() {
    let contract: Value = serde_json::from_str(include_str!("contract.json")).unwrap();
    let mut count = 0;
    for (name, expected) in contract.as_object().unwrap() {
        let source = match expected["source"].as_str() {
            Some(source) => source.to_owned(),
            None => fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(name))
                .unwrap(),
        };
        let report = evaluate(&source);
        assert_eq!(report.ok, expected["ok"], "{name}: {:?}", report.errors);
        let serialized = serde_json::to_value(&report).unwrap();
        for key in ["errors", "warnings"] {
            assert_eq!(
                Value::Array(findings(&serialized[key])),
                expected[key],
                "{name} {key}"
            );
        }
        if !report.ok {
            assert!(report.svgs().is_empty(), "{name}");
            assert!(expected.get("slides").is_none());
            continue;
        }
        assert_eq!(report.visual_score, expected["score"], "{name}");
        let slides = expected["slides"].as_array().unwrap();
        assert_eq!(report.slides.len(), slides.len(), "{name}");
        for ((d, svg), reference) in report.slides.iter().zip(report.svgs()).zip(slides) {
            let bounds = svg
                .split_once("viewBox=\"")
                .unwrap()
                .1
                .split_once('"')
                .unwrap()
                .0;
            let canvas: Vec<f64> = bounds
                .split_whitespace()
                .map(|n| n.parse().unwrap())
                .collect();
            let want: Vec<f64> = serde_json::from_value(reference["canvas"].clone()).unwrap();
            assert_eq!(canvas, want, "{name}");
            text_runs(&svg, &reference["text"], name);
            let interiors = reference["interiors"].as_object().unwrap();
            assert_eq!(
                d.nodes.iter().filter(|n| n.interior.is_some()).count(),
                interiors.len(),
                "{name}"
            );
            let nodes = reference["nodes"].as_object().unwrap();
            assert_eq!(d.nodes.len(), nodes.len(), "{name}");
            for n in &d.nodes {
                count += 1;
                let spec = nodes[&n.id].as_array().unwrap();
                assert_eq!(n.kind, spec[0], "{name}: {}", n.id);
                assert_eq!(n.label.replace('\n', " / "), spec[1], "{name}: {}", n.id);
                if let Some(i) = n.interior {
                    coordinates(
                        &[
                            i.writable_x,
                            i.writable_y,
                            i.writable_w,
                            i.writable_h,
                            i.font_size,
                            i.title_x,
                            i.title_start_y,
                            i.subtitle_y,
                            i.icon_x,
                            i.icon_y,
                        ],
                        &interiors[&n.id],
                        name,
                    );
                }
                let r = n.rect;
                for (v, want) in [r.x, r.y, r.w, r.h].iter().zip(&spec[2..]) {
                    assert!(
                        (v - want.as_f64().unwrap()).abs() <= 0.5,
                        "{name}: {} {v} != {want}",
                        n.id
                    )
                }
            }
            let edges = reference["edges"].as_array().unwrap();
            assert_eq!(d.edges.len(), edges.len(), "{name}");
            let routes = reference["routes"].as_array().unwrap();
            assert_eq!(routes.len(), edges.len());
            for ((edge, want), route) in d.edges.iter().zip(edges).zip(routes) {
                let points = route["points"].as_array().unwrap();
                assert_eq!(edge.points.len(), points.len(), "{name}");
                for (p, point) in edge.points.iter().zip(points) {
                    coordinates(&[p.x, p.y], point, name);
                }
                match edge.label_rect {
                    Some(r) => coordinates(&[r.x, r.y, r.w, r.h], &route["label"], name),
                    None => assert!(route["label"].is_null(), "{name}"),
                }
                assert_eq!(
                    serde_json::json!([edge.from, edge.to, edge.label]),
                    *want,
                    "{name}"
                );
                assert!(edge.points.len() >= 2, "{name}");
                assert_eq!(edge.label_rect.is_some(), !edge.label.is_empty(), "{name}");
            }
        }
    }
    assert!(count >= 154);
}

#[test]
fn invalid_edit_blocks_export_and_keeps_source_line() {
    let r = evaluate(
        "diagram layout=free {\n shape box a \"A\" x=10 y=10\n shape box b \"B\" x=20 y=20\n}",
    );
    assert!(!r.ok);
    assert!(r.svgs().is_empty());
    assert_eq!(r.errors[0].code, "collision");
    assert_eq!(r.errors[0].line, 3);
}

#[test]
fn refuse_overwriting_a_source_or_link() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("paths-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let kdl = dir.join("input.kdl");
    let source = include_str!("../examples/orders.kdl");
    fs::write(&kdl, source).unwrap();
    let reject = |dest: &Path| {
        let result = Command::new(env!("CARGO_BIN_EXE_sceno"))
            .args(["render", "-format", "svg", "-i"])
            .arg(&kdl)
            .arg("-o")
            .arg(dest)
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(2));
        assert_eq!(fs::read_to_string(&kdl).unwrap(), source);
    };
    reject(&kdl);
    reject(&dir.join("other.KDL"));
    #[cfg(unix)]
    {
        let link = dir.join("out.svg");
        std::os::unix::fs::symlink(&kdl, &link).unwrap();
        reject(&dir.join("out"));
        fs::remove_file(&link).unwrap();
        fs::hard_link(&kdl, &link).unwrap();
        reject(&link);
    }
    fs::remove_dir_all(dir).unwrap();
}
