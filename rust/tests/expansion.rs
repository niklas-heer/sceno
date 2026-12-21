//! `sceno expand`: component scripts must generate parseable ids, and invalid generated KDL
//! must be reported as generated output rather than as a problem in the `.mr` script.
#![cfg(feature = "morrow")]

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

use sceno_rs::components::expand;

const DEPLOY_SCRIPT: &str = include_str!("../examples/deploy-flow.mr");
const DEPLOY_INPUT: &str = include_str!("../examples/deploy-flow.input");
const DEPLOY_KDL: &str = include_str!("../examples/deploy-flow.kdl");

/// Emits a shape whose id `code` is a Sceno statement word, so the KDL does not parse.
const BROKEN_SCRIPT: &str = "pub fn expand(input: String) -> String {\n\
    \"diagram title=\\\"T\\\" layout=auto {\\n  shape box code \\\"Code\\\"\\n}\\n\"\n\
}\n";

fn directory(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("expansion-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn sceno(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sceno"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}

#[test]
fn deploy_flow_example_is_unchanged() {
    assert_eq!(expand(DEPLOY_SCRIPT, DEPLOY_INPUT).unwrap(), DEPLOY_KDL);
}

#[test]
fn deploy_flow_prefixes_reserved_ids() {
    let labels = [
        "Diagram", "Title", "Subtitle", "Layout", "Style", "Gap", "Padding", "Slide", "Shape",
        "Node", "Edge", "Code", "Theme", "True", "False", "Null", "NaN", "Inf", "Infinity",
        "Note 1", "42",
    ];
    let mut input = String::from("wrap 8\n");
    for label in labels {
        input.push_str(&format!("stage {label}\n"));
    }
    input.push_str("stage S Code\nlink Code -> Edge | back\nnote Edge | edge note\n");
    let kdl = expand(DEPLOY_SCRIPT, &input).unwrap();
    for (id, label) in [
        ("s-code", "Code"),
        ("s-edge", "Edge"),
        ("s-node", "Node"),
        ("s-theme", "Theme"),
        ("s-true", "True"),
        ("s-false", "False"),
        ("s-null", "Null"),
        ("s-nan", "NaN"),
        ("s-inf", "Inf"),
        ("s-note-1", "Note 1"),
        ("s-42", "42"),
        ("s-code-2", "S Code"),
    ] {
        assert!(
            kdl.contains(&format!("shape box {id} \"{label}\"")),
            "{id}: {kdl}"
        );
    }
    assert!(
        kdl.contains("shape note note-1 \"edge note\" near=s-edge"),
        "{kdl}"
    );
    assert!(
        kdl.contains("edge s-code -> s-edge fromSide=bottom"),
        "{kdl}"
    );

    // The generated KDL validates through the binary.
    let dir = directory("reserved");
    fs::write(dir.join("reserved.kdl"), &kdl).unwrap();
    let out = sceno(&dir, &["validate", "-i", "reserved.kdl", "--json"]);
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["ok"], true, "{report:#}");
}

#[test]
fn expand_reports_invalid_generated_kdl_without_printing_it() {
    let dir = directory("invalid");
    fs::write(dir.join("broken.mr"), BROKEN_SCRIPT).unwrap();
    fs::write(dir.join("data.input"), "x\n").unwrap();
    let out = sceno(&dir, &["expand", "-i", "broken.mr", "--data", "data.input"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty(), "{}", text(&out.stdout));
    let err = text(&out.stderr);
    assert!(
        err.contains("broken.mr generated invalid KDL from data.input"),
        "{err}"
    );
    assert!(
        err.contains("generated line 2: shape box code \"Code\""),
        "{err}"
    );
    assert!(
        err.contains("sceno expand -i broken.mr --data data.input --raw > generated.kdl"),
        "{err}"
    );
    assert!(
        err.contains("sceno validate -i generated.kdl --json"),
        "{err}"
    );
    // The script is not KDL: never suggest validating or rendering it.
    assert!(!err.contains("validate -i broken.mr"), "{err}");
    assert!(!err.contains("render -i broken.mr"), "{err}");
}

#[test]
fn expand_raw_prints_invalid_generated_kdl() {
    let dir = directory("raw");
    fs::write(dir.join("broken.mr"), BROKEN_SCRIPT).unwrap();
    fs::write(dir.join("data.input"), "x\n").unwrap();
    let out = sceno(
        &dir,
        &["expand", "-i", "broken.mr", "--data", "data.input", "--raw"],
    );
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        text(&out.stdout),
        "diagram title=\"T\" layout=auto {\n  shape box code \"Code\"\n}\n"
    );
    let err = text(&out.stderr);
    assert!(err.contains("generated line 2"), "{err}");
    assert!(!err.contains("--raw >"), "{err}");
}

#[test]
fn expand_raw_matches_default_for_valid_output() {
    let dir = directory("valid");
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    let script = examples.join("deploy-flow.mr");
    let data = examples.join("deploy-flow.input");
    let args = [
        "expand",
        "-i",
        script.to_str().unwrap(),
        "--data",
        data.to_str().unwrap(),
    ];
    let plain = sceno(&dir, &args);
    let raw = sceno(&dir, &[&args[..], &["--raw"]].concat());
    for out in [&plain, &raw] {
        assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
        assert_eq!(text(&out.stdout), DEPLOY_KDL);
    }
}
