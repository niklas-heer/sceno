//! Public input compatibility with the last shipped Go version. The current
//! Go reference already contains later fixes and cannot stand in for v0.5.4.
use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};

fn report(name: &str, source: &str, command: &str) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_sceno"))
        .args([command, "-i", "-", "--json"])
        .env_remove("SCENO_ENGINE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(source.as_bytes())
        .unwrap();
    let result = child.wait_with_output().unwrap();
    assert!(
        result.status.success(),
        "{name} {command}: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    serde_json::from_slice(&result.stdout).unwrap()
}

fn select(value: &Value, fields: &[&str]) -> Value {
    let mut out = json!({});
    for &field in fields {
        if let Some(v) = value.get(field) {
            out[field] = v.clone();
        }
    }
    out
}

fn scene(slide: &Value) -> Value {
    let mut out = select(slide, &["title", "subtitle"]);
    let mut nodes: Vec<_> = slide["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| {
            let mut item = select(n, &["id", "kind", "label", "icon", "subtitle", "fill"]);
            let b = &n["bounds"];
            item["bounds"] = json!([b["x"], b["y"], b["w"], b["h"]]);
            item
        })
        .collect();
    nodes.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    out["nodes"] = Value::Array(nodes);
    out["edges"] = Value::Array(
        slide["edges"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|e| select(e, &["from", "to", "label"]))
            .collect(),
    );
    out
}

// Keep the original bounds in the fixture. The Go engine fixed grid snapping
// and first-column callout alignment after v0.5.4, before the Rust switch.
// Pin both sides of each change so any further movement requires review.
fn reviewed_bounds(name: &str, index: usize, node: &mut Value) {
    let (old, new) = match (name, index, node["id"].as_str().unwrap()) {
        ("examples/shapes-demo.kdl", 1, "n") => ([848, 258, 160, 60], [848, 256, 164, 64]),
        ("examples/shapes-demo.kdl", 1, "m") => ([880, 120, 96, 56], [882, 120, 96, 56]),
        ("examples/shapes-demo.kdl", 1, "lane") => ([1064, 92, 180, 120], [1068, 92, 180, 120]),
        ("examples/shapes-demo.kdl", 1, "group") => ([1074, 240, 160, 100], [1078, 240, 160, 100]),
        ("examples/slides-demo.kdl", 3, "policy") => ([36, 128, 208, 68], [36, 100, 208, 68]),
        _ => return,
    };
    assert_eq!(node["bounds"], json!(old));
    node["bounds"] = json!(new);
}

#[test]
fn shipped_files_and_documented_examples_preserve_diagrams() {
    let cases: Value = serde_json::from_str(include_str!("v0.5.4.json")).unwrap();
    let cases = cases.as_object().unwrap();
    assert_eq!(cases.len(), 27);
    for (name, case) in cases {
        let source = case["source"].as_str().unwrap();
        let validation = report(name, source, "validate");
        assert_eq!(validation["ok"], true, "{name}");
        assert_eq!(validation["agent"]["render_ready"], true, "{name}");
        let advice = report(name, source, "advise");
        assert_eq!(advice["validation_ok"], true, "{name}");
        // An edge meeting its own callout no longer counts as an obstruction.
        let score = match (name.as_str(), case["score"].as_u64().unwrap()) {
            ("examples/fixtures/multi-lane.kdl", 86) => 94,
            ("examples/fixtures/security-lane.kdl", 92) => 100,
            ("examples/slides-demo.kdl", 90) => 98,
            (_, score) => score,
        };
        assert_eq!(advice["visual_score"], score, "{name}");
        let description = report(name, source, "describe");
        assert_eq!(description["validation_ok"], true, "{name}");
        assert_eq!(description["render_ready"], true, "{name}");
        let slides = description["slides"].as_array().unwrap();
        let expected = case["slides"].as_array().unwrap();
        assert_eq!(slides.len(), expected.len(), "{name}");
        for (i, (slide, original)) in slides.iter().zip(expected).enumerate() {
            let mut want = original.clone();
            for node in want["nodes"].as_array_mut().unwrap() {
                reviewed_bounds(name, i + 1, node);
            }
            assert_eq!(scene(slide), want, "{name} slide {}", i + 1);
        }
    }
}
