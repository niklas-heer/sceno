//! The worker-outage Morrow example: a parameterized four-slide deck that must stay in sync
//! with its checked-in KDL, react to its numbers, reject bad input, and validate cleanly.
#![cfg(feature = "morrow")]

use std::{fs, path::PathBuf, process::Command};

use sceno_rs::components::expand;
use serde_json::Value;

const SCRIPT: &str = include_str!("../examples/worker-outage.mr");
const INPUT: &str = include_str!("../examples/worker-outage.input");
const KDL: &str = include_str!("../examples/worker-outage.kdl");
const SLIDES: [&str; 4] = [
    "Normal operation",
    "Worker offline",
    "Recovery",
    "Scale out",
];

fn report(command: &str, name: &str, kdl: &str) -> Value {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("worker-outage-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join(format!("{name}.kdl"));
    fs::write(&file, kdl).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_sceno"))
        .args([command, "--json", "-i", file.to_str().unwrap()])
        .output()
        .unwrap();
    serde_json::from_slice(&output.stdout).unwrap_or_else(|e| {
        panic!(
            "{command} {name}: {e}\n{}",
            String::from_utf8_lossy(&output.stderr)
        )
    })
}

/// Validate, then require a clean deck: no errors, only spacing hints, score at least 80,
/// four titled slides and identical geometry for every shared shape id.
fn assert_clean_deck(name: &str, kdl: &str) {
    let validate = report("validate", name, kdl);
    assert_eq!(validate["ok"], true, "{name}: {validate:#}");
    let listed = |key: &str| validate[key].as_array().cloned().unwrap_or_default();
    assert!(listed("errors").is_empty(), "{name}: {validate:#}");
    for warning in listed("warnings") {
        assert_eq!(warning["code"], "sparse_layout", "{name}: {warning:#}");
    }

    let advise = report("advise", name, kdl);
    let score = advise["visual_score"].as_f64().unwrap();
    assert!(score >= 80.0, "{name}: visual score {score}");

    let describe = report("describe", name, kdl);
    let slides = describe["slides"].as_array().unwrap();
    let titles: Vec<&str> = slides
        .iter()
        .map(|s| s["title"].as_str().unwrap())
        .collect();
    assert_eq!(titles, SLIDES, "{name}");
    for slide in slides {
        for node in slide["nodes"].as_array().unwrap() {
            let earlier = slides
                .iter()
                .flat_map(|s| s["nodes"].as_array().unwrap())
                .find(|n| n["id"] == node["id"])
                .unwrap();
            for axis in ["x", "y", "w", "h"] {
                let value = |n: &Value| n["bounds"][axis].as_f64().unwrap();
                assert!(
                    (value(node) - value(earlier)).abs() < 1e-6,
                    "{name}: {} changed {axis}",
                    node["id"]
                );
            }
        }
    }
}

fn with(key: &str, value: &str) -> String {
    INPUT
        .lines()
        .map(|line| {
            if line.split_whitespace().next() == Some(key) {
                format!("{key} {value}")
            } else {
                line.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn example_matches_checked_in_kdl() {
    assert_eq!(expand(SCRIPT, INPUT).unwrap(), KDL);
}

#[test]
fn example_is_a_clean_sixteen_by_nine_deck() {
    assert!(KDL.starts_with("diagram title=\"Worker outage\""), "{KDL}");
    assert!(KDL.contains(" slide=16x9 "), "{KDL}");
    assert!(KDL.contains(" layout=free "), "{KDL}");
    for title in SLIDES {
        assert!(
            KDL.contains(&format!("slide \"{title}\" caption=\"")),
            "{title}"
        );
    }
    assert_clean_deck("example", KDL);
}

#[test]
fn slides_tell_the_outage_story() {
    let slides: Vec<&str> = KDL.split("  slide ").skip(1).collect();
    assert_eq!(slides.len(), 4);
    for (slide, (from, to)) in slides.iter().zip([(0, 0), (0, 1200), (1200, 0), (1200, 0)]) {
        assert!(slide.contains(&format!("meter=\"Queued jobs\" start={from} end={to}")));
    }
    // Normal: the worker is busy but keeps up.
    assert!(
        slides[0].contains("80% of its 150 jobs/min"),
        "{}",
        slides[0]
    );
    assert!(slides[0].contains("edge queue -> worker-1 fromSide=right toSide=left\n"));
    // Offline: traffic to the worker stops (dashed) and the queue grows.
    assert!(
        slides[1].contains("1,200 jobs are waiting"),
        "{}",
        slides[1]
    );
    assert!(slides[1].contains("edge queue -> worker-1 fromSide=right toSide=left dashed=true"));
    assert!(
        slides[1].contains("fill=\"#fde3dd\""),
        "offline worker is coral"
    );
    // Recovery: only the headroom drains the backlog.
    assert!(slides[2].contains("30 jobs/min to spare"), "{}", slides[2]);
    assert!(slides[2].contains("Clears in 40 min"), "{}", slides[2]);
    // Scale out: indigo replicas above and below the first worker share the traffic.
    assert!(
        slides[3].contains("capacity to 450 jobs/min"),
        "{}",
        slides[3]
    );
    assert!(
        slides[3].contains("in 4 min instead of 40 min"),
        "{}",
        slides[3]
    );
    assert!(
        slides[3].contains("shape box worker-3 \"Replica 2\""),
        "{}",
        slides[3]
    );
    assert!(
        slides[3].contains("fill=\"#e5e7fb\""),
        "replicas are indigo"
    );
    assert!(slides[3].contains("Then 40 jobs/min"), "{}", slides[3]);
    assert!(slides[3].contains("edge queue -> worker-3 fromSide=right toSide=left"));
    assert_eq!(
        KDL.matches("dashed=true").count(),
        1,
        "only the offline link stops"
    );
    assert!(!KDL.contains("triangle"), "fan-out needs no splitter shape");
}

#[test]
fn input_changes_alter_metrics() {
    let longer = expand(SCRIPT, &with("outage", "30")).unwrap();
    assert!(
        longer.contains("After 30 min, 3,600 jobs are waiting"),
        "{longer}"
    );
    assert!(longer.contains("takes 120 min to clear"), "{longer}");
    assert!(longer.contains("in 11 min instead of 120 min"), "{longer}");

    let faster = expand(SCRIPT, &with("capacity", "200")).unwrap();
    assert!(faster.contains("60% of its 200 jobs/min"), "{faster}");
    assert!(faster.contains("80 jobs/min to spare"), "{faster}");

    let one = expand(SCRIPT, &with("replicas", "1")).unwrap();
    assert!(
        one.contains("1 replica lifts capacity to 300 jobs/min"),
        "{one}"
    );
    assert!(one.contains("1 spare replica\""), "{one}");
    assert!(one.contains("shape box worker-2 "), "{one}");
    assert!(!one.contains("worker-3"), "{one}");

    let uneven = expand(SCRIPT, &with("incoming", "121")).unwrap();
    assert_eq!(uneven.matches("Then 41 jobs/min").count(), 1);
    assert_eq!(uneven.matches("Then 40 jobs/min").count(), 2);

    // Every key is optional; the defaults match the checked-in input.
    assert_eq!(expand(SCRIPT, "").unwrap(), KDL);
}

#[test]
fn parameter_variants_stay_clean() {
    let cases = [
        ("one-replica", with("replicas", "1")),
        (
            "large",
            "incoming 99999\ncapacity 100000\noutage 1440\nreplicas 2\n".to_owned(),
        ),
        (
            "tiny",
            "incoming 1\ncapacity 2\noutage 1\nreplicas 1\n".to_owned(),
        ),
    ];
    for (name, input) in cases {
        assert_clean_deck(name, &expand(SCRIPT, &input).unwrap());
    }
}

#[test]
fn bad_input_is_reported_with_lines() {
    let err = |input: &str| expand(SCRIPT, input).unwrap_err();
    assert_eq!(
        err("incoming 120\nworkers 3\n"),
        "line 2: unknown key `workers`; use title, incoming, capacity, outage or replicas"
    );
    assert_eq!(err("outage ten\n"), "line 1: outage needs a whole number");
    assert_eq!(
        err("outage 0\n"),
        "line 1: outage must be between 1 and 1440"
    );
    assert_eq!(
        err("replicas 3\n"),
        "line 1: replicas must be between 1 and 2"
    );
    assert_eq!(
        err("incoming 1\nincoming 2\n"),
        "line 2: `incoming` is set twice"
    );
    assert_eq!(err("title\n"), "line 1: title needs text");
    assert!(err(&format!("title {}\n", "x".repeat(65))).contains("longer than 64"));
    assert_eq!(
        err("incoming 150\ncapacity 150\n"),
        "capacity (150) must be above incoming (150), or the queue never drains"
    );
}

#[test]
fn titles_are_escaped() {
    let kdl = expand(SCRIPT, "title Say \"hi\" \\ there\n").unwrap();
    assert!(
        kdl.starts_with("diagram title=\"Say \\\"hi\\\" \\\\ there\""),
        "{kdl}"
    );
}
