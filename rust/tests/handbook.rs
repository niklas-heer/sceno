//! End-to-end checks for `sceno docs` and `sceno init` through the binary.
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

const TOPICS: &[&str] = &[
    "guide",
    "architecture",
    "spec",
    "goals",
    "practices",
    "visual",
    "stack",
    "validation",
    "shapes",
    "icons",
    "errors",
];

fn sceno(dir: &Path, args: &[&str], code: i32) -> Output {
    let output = Command::new(env!("CARGO_BIN_EXE_sceno"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(code),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

fn json(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout).unwrap()
}

fn directory(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("handbook-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn docs_lists_topics_and_renders_each_one() {
    let dir = directory("docs");
    let usage = stdout(&sceno(&dir, &["docs"], 0));
    assert!(usage.starts_with("sceno docs — self-documentation for humans and AI agents\n"));
    let catalog = json(&sceno(&dir, &["docs", "--json"], 0));
    assert_eq!(catalog["start_here"], "sceno docs guide --json");
    let version = catalog["version"].as_str().unwrap().to_string();
    assert!(!version.is_empty());
    for topic in TOPICS {
        assert!(
            usage.contains(&format!("\n  {topic:<14} ")),
            "{topic} listed"
        );
        assert!(catalog["topics"][topic].is_string(), "{topic} described");
        let text = stdout(&sceno(&dir, &["docs", topic], 0));
        assert!(text.ends_with('\n'), "{topic}");
        let value = json(&sceno(&dir, &["docs", topic, "--json"], 0));
        assert_eq!(value["tool"], "sceno", "{topic}");
        assert_eq!(value["version"], version.as_str(), "{topic}");
    }
    // --json may come first, as in Go.
    assert_eq!(
        sceno(&dir, &["docs", "--json", "Guide"], 0).stdout,
        sceno(&dir, &["docs", "guide", "--json"], 0).stdout
    );
}

#[test]
fn docs_accepts_legacy_json_flags() {
    let dir = directory("legacy-json");
    let expected = sceno(&dir, &["docs", "guide", "--json"], 0).stdout;
    for args in [
        &["guide", "-json"][..],
        &["docs", "guide", "-json"],
        &["docs", "-json", "guide"],
        &["docs", "guide", "--json=true"],
    ] {
        assert_eq!(sceno(&dir, args, 0).stdout, expected, "{args:?}");
    }
    assert_eq!(
        sceno(&dir, &["docs", "guide", "-json=false"], 0).stdout,
        sceno(&dir, &["docs", "guide"], 0).stdout
    );
    let out = sceno(&dir, &["docs", "guide", "--frob"], 2);
    assert!(String::from_utf8_lossy(&out.stderr).contains("unknown option --frob for docs"));
}

#[test]
fn docs_json_keeps_the_go_contract() {
    let dir = directory("contract");
    let guide = sceno(&dir, &["docs", "guide", "--json"], 0);
    let raw = stdout(&guide);
    // Go's encoder escapes HTML characters and ends with a newline.
    assert!(raw.contains("\\u003e") && !raw.contains("->"));
    assert!(raw.ends_with("}\n"));
    let guide = json(&guide);
    let keys: Vec<&str> = guide
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    let mut sorted = keys.clone();
    sorted.sort();
    assert_eq!(keys, sorted, "serde_json maps sort keys");
    assert!(raw.starts_with("{\n  \"tool\": \"sceno\",\n  \"version\": "));
    assert_eq!(guide["templates"][0]["name"], "service-architecture");
    assert_eq!(guide["icons"].as_array().unwrap().len(), 32);
    assert!(guide["error_codes"]["collision"]["fix"].is_string());

    let spec = stdout(&sceno(&dir, &["docs", "spec", "--json"], 0));
    assert!(
        spec.starts_with("{\n  \"format\": \"kdl\",\n  \"spec\": \"# Sceno — KDL specification")
    );
    let icons = json(&sceno(&dir, &["docs", "icons", "--json"], 0));
    assert_eq!(icons["icons"][0]["default_icon_pos"], "top-left");
    assert_eq!(
        icons["by_category"]["data"][0]["id"],
        icons["icons"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["category"] == "data")
            .unwrap()["id"]
    );
}

#[test]
fn unknown_docs_topic_fails() {
    let dir = directory("unknown");
    let out = sceno(&dir, &["docs", "bogus"], 2);
    assert!(out.stdout.is_empty());
    assert!(
        String::from_utf8_lossy(&out.stderr)
            .contains("unknown docs topic \"bogus\" — run sceno docs for topics")
    );
}

#[test]
fn init_lists_templates_without_writing() {
    let dir = directory("list");
    let text = stdout(&sceno(&dir, &["init", "--list"], 0));
    assert!(text.starts_with("service-architecture — Service architecture\n  "));
    let list = json(&sceno(&dir, &["init", "--list", "--json"], 0));
    let names: Vec<&str> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "service-architecture",
            "deployment-pipeline",
            "request-flow",
            "presentation"
        ]
    );
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
}

#[test]
fn init_writes_valid_starters_and_protects_existing_files() {
    let dir = directory("write");
    let out = stdout(&sceno(&dir, &["init"], 0));
    assert_eq!(
        out,
        "wrote sceno.kdl\nnext: sceno preview 'sceno.kdl'\nthen: sceno validate -i 'sceno.kdl' --json\n"
    );
    let first = fs::read_to_string(dir.join("sceno.kdl")).unwrap();
    sceno(&dir, &["validate", "-i", "sceno.kdl", "--json"], 0);

    fs::write(dir.join("sceno.kdl"), "edited").unwrap();
    let refused = sceno(&dir, &["init"], 2);
    assert!(
        String::from_utf8_lossy(&refused.stderr)
            .contains("init: sceno.kdl already exists; use --force to overwrite it")
    );
    assert_eq!(fs::read_to_string(dir.join("sceno.kdl")).unwrap(), "edited");
    sceno(&dir, &["init", "--force"], 0);
    assert_eq!(fs::read_to_string(dir.join("sceno.kdl")).unwrap(), first);

    for name in ["deployment-pipeline", "request-flow", "presentation"] {
        let created = json(&sceno(
            &dir,
            &[
                "init",
                "--template",
                name,
                "-o",
                &format!("nested/{name}"),
                "--json",
            ],
            0,
        ));
        let path = format!("nested/{name}.kdl");
        assert_eq!(created["path"], path.as_str());
        assert_eq!(created["template"]["name"], name);
        assert_eq!(
            created["next_steps"][1],
            format!("sceno validate -i '{path}' --json").as_str()
        );
        sceno(&dir, &["validate", "-i", &path, "--json"], 0);
    }

    let quoted = json(&sceno(
        &dir,
        &["init", "-o", "it's", "--template=default", "--json"],
        0,
    ));
    assert_eq!(quoted["next_steps"][0], "sceno preview 'it'\"'\"'s.kdl'");
    assert_eq!(quoted["template"]["name"], "service-architecture");
}

#[test]
fn init_rejects_bad_arguments() {
    let dir = directory("reject");
    for (args, message) in [
        (
            &["init", "--template", "nope"][..],
            "unknown template \"nope\"",
        ),
        (
            &["init", "extra"][..],
            "init: unexpected argument \"extra\"; use -o for the output path",
        ),
        (
            &["init", "-o", ""][..],
            "init: output path must not be empty",
        ),
        (
            &["init", "-bogus"][..],
            "flag provided but not defined: -bogus",
        ),
    ] {
        let out = sceno(&dir, args, 2);
        assert!(
            String::from_utf8_lossy(&out.stderr).contains(message),
            "{args:?}"
        );
    }
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
    let help = stdout(&sceno(&dir, &["init", "-h"], 0));
    assert!(help.starts_with("Usage of init:\n"));
}

#[test]
#[cfg(unix)]
fn forced_init_does_not_replace_linked_files() {
    let dir = directory("linked");
    let source = dir.join("original.kdl");
    fs::write(&source, "original").unwrap();
    std::os::unix::fs::symlink(&source, dir.join("soft.kdl")).unwrap();
    fs::hard_link(&source, dir.join("hard.kdl")).unwrap();
    for file in ["soft.kdl", "hard.kdl"] {
        sceno(&dir, &["init", "--force", "-o", file], 2);
        assert_eq!(fs::read_to_string(&source).unwrap(), "original");
        assert_eq!(fs::read_to_string(dir.join(file)).unwrap(), "original");
    }
    fs::remove_dir_all(dir).unwrap();
}
