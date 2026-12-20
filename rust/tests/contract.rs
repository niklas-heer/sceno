//! Every default build checks the public engine against the committed Go corpus.
use sceno_rs::engine::evaluate;
use serde_json::Value;
use std::{fs, path::Path, process::Command};

#[test]
fn repository_corpus_matches_go() {
    let contract: Value = serde_json::from_str(include_str!("contract.json")).unwrap();
    let mut count = 0;
    for (name, expected) in contract.as_object().unwrap() {
        let Some(slides) = expected["slides"].as_array() else {
            continue;
        };
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(name);
        let source = fs::read_to_string(path).unwrap();
        let report = evaluate(&source);
        assert!(report.ok, "{name}: {:?}", report.errors);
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
            let nodes = reference["nodes"].as_object().unwrap();
            assert_eq!(d.nodes.len(), nodes.len(), "{name}");
            for n in &d.nodes {
                count += 1;
                let spec = nodes[&n.id].as_array().unwrap();
                assert_eq!(n.kind, spec[0], "{name}: {}", n.id);
                assert_eq!(n.label.replace('\n', " / "), spec[1], "{name}: {}", n.id);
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
            for (edge, want) in d.edges.iter().zip(edges) {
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
        let result = Command::new(env!("CARGO_BIN_EXE_sceno-rs"))
            .args(["render", "-i"])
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
