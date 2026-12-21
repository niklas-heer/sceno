//! The traffic Morrow example: a one-second request-queue simulation that a host steps
//! live. Each call returns a JSON state line plus a three-card diagram whose geometry never
//! moves, and every tick must conserve requests.
#![cfg(feature = "morrow")]

use std::{
    fs,
    path::PathBuf,
    process::Command,
    time::{Duration, Instant},
};

use sceno_rs::components::expand;
use serde_json::Value;

const SCRIPT: &str = include_str!("../examples/traffic.mr");
const INPUT: &str = include_str!("../examples/traffic.input");
const KDL: &str = include_str!("../examples/traffic.kdl");
const CORAL: &str = "fill=\"#fde3dd\"";
const AMBER: &str = "fill=\"#fdefd3\"";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct State {
    traffic: i64,
    capacity: i64,
    workers: i64,
    queued: i64,
    processed: i64,
    utilization: i64,
}

fn input(
    traffic: i64,
    capacity: i64,
    workers: i64,
    queued: i64,
    seconds: i64,
    auto: i64,
) -> String {
    format!(
        "traffic {traffic}\ncapacity {capacity}\nworkers {workers}\nqueued {queued}\nseconds {seconds}\nauto {auto}\n"
    )
}

/// The first line is `// ` plus a JSON object with exactly the six documented integer keys.
fn state(kdl: &str) -> State {
    let first = kdl.lines().next().unwrap();
    let json = first
        .strip_prefix("// ")
        .unwrap_or_else(|| panic!("{first}"));
    let value: Value = serde_json::from_str(json).unwrap_or_else(|e| panic!("{e}: {json}"));
    let object = value.as_object().unwrap();
    let keys: Vec<&str> = object.keys().map(String::as_str).collect();
    let mut expected = vec![
        "capacity",
        "processed",
        "queued",
        "traffic",
        "utilization",
        "workers",
    ];
    let mut sorted = keys.clone();
    sorted.sort_unstable();
    expected.sort_unstable();
    assert_eq!(sorted, expected, "{json}");
    let int = |key: &str| {
        object[key]
            .as_i64()
            .unwrap_or_else(|| panic!("{key}: {json}"))
    };
    State {
        traffic: int("traffic"),
        capacity: int("capacity"),
        workers: int("workers"),
        queued: int("queued"),
        processed: int("processed"),
        utilization: int("utilization"),
    }
}

fn tick(traffic: i64, capacity: i64, workers: i64, queued: i64, seconds: i64, auto: i64) -> State {
    state(
        &expand(
            SCRIPT,
            &input(traffic, capacity, workers, queued, seconds, auto),
        )
        .unwrap(),
    )
}

fn report(command: &str, name: &str, kdl: &str) -> Value {
    let dir =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("traffic-{}", std::process::id()));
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

/// Bounds of each node in source order, as `(id, [x, y, w, h])`.
fn geometry(name: &str, kdl: &str) -> Vec<(String, [f64; 4])> {
    let describe = report("describe", name, kdl);
    let slides = describe["slides"].as_array().unwrap();
    assert_eq!(slides.len(), 1, "{name}: one canvas, no deck");
    let slide = &slides[0];
    assert!(
        slide["title"].as_str().unwrap_or("").is_empty(),
        "{name}: no title"
    );
    let edges = slide["edges"].as_array().unwrap();
    assert_eq!(edges.len(), 2, "{name}");
    slide["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| {
            let b = |axis: &str| n["bounds"][axis].as_f64().unwrap();
            (
                n["id"].as_str().unwrap().to_owned(),
                [b("x"), b("y"), b("w"), b("h")],
            )
        })
        .collect()
}

/// Validate, then require only spacing hints, a score of at least 80, and the same three
/// equal cards in one row as the checked-in example.
fn assert_clean(name: &str, kdl: &str) {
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

    let nodes = geometry(name, kdl);
    let ids: Vec<&str> = nodes.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(ids, ["ingress", "queue", "pool"], "{name}");
    let [_, y, w, h] = nodes[0].1;
    for (id, [x, ny, nw, nh]) in &nodes {
        assert_eq!((*ny, *nw, *nh), (y, w, h), "{name}: {id} breaks the row");
        assert!(x.is_finite());
    }
    assert!(
        nodes[0].1[0] < nodes[1].1[0] && nodes[1].1[0] < nodes[2].1[0],
        "{name}"
    );
    assert_eq!(nodes, geometry("example", KDL), "{name}: geometry moved");
}

#[test]
fn example_matches_checked_in_kdl() {
    assert_eq!(expand(SCRIPT, INPUT).unwrap(), KDL);
    // Every key is optional; the defaults match the checked-in input.
    assert_eq!(expand(SCRIPT, "").unwrap(), KDL);
    // Same input, same bytes.
    assert_eq!(
        expand(SCRIPT, INPUT).unwrap(),
        expand(SCRIPT, INPUT).unwrap()
    );
}

#[test]
fn first_line_is_the_state_after_the_step() {
    assert_eq!(
        KDL.lines().next().unwrap(),
        r#"// {"traffic":2400,"capacity":1000,"workers":3,"queued":0,"processed":2400,"utilization":80}"#
    );
    assert_eq!(
        state(KDL),
        State {
            traffic: 2400,
            capacity: 1000,
            workers: 3,
            queued: 0,
            processed: 2400,
            utilization: 80
        }
    );
}

#[test]
fn example_is_a_clean_three_card_row() {
    let body: Vec<&str> = KDL.lines().skip(1).collect();
    assert!(
        body[0].starts_with("diagram theme=light layout=free style=illustrated "),
        "{KDL}"
    );
    assert!(body[0].contains(" background=\"#ffffff\" "), "white canvas");
    for absent in [" title=", "\n  title ", "slide", "label=", "dashed"] {
        assert!(!KDL.contains(absent), "{absent} in {KDL}");
    }
    assert!(KDL.contains("shape box ingress \"Ingress\" subtitle=\"2,400 req/s\" icon=globe "));
    assert!(KDL.contains("shape box queue \"Queue\" subtitle=\"Empty\" icon=queue "));
    assert!(KDL.contains(
        "shape box pool \"3 workers\" subtitle=\"3 × 1,000 req/s · 80% busy\" icon=server "
    ));
    assert_eq!(KDL.matches(" w=224 h=184").count(), 3);
    assert!(KDL.contains("  edge ingress -> queue fromSide=right toSide=left\n"));
    assert!(KDL.contains("  edge queue -> pool fromSide=right toSide=left\n"));
    assert!(!KDL.contains(CORAL) && !KDL.contains(AMBER), "calm at 80%");
    assert_clean("example", KDL);
}

#[test]
fn extremes_keep_geometry_and_stay_clean() {
    let cases = [
        ("smallest", input(1, 250, 1, 0, 1, 1)),
        ("largest-pool", input(10000, 2500, 6, 0, 1, 0)),
        ("widest-pool-text", input(10000, 2500, 6, 100_000, 1, 1)),
        ("near-limit", input(10000, 250, 6, 999_990_000, 1, 1)),
        ("full-snapshot", input(10000, 2222, 6, 1_000_000_000, 0, 1)),
        (
            "single-overloaded",
            input(10000, 1000, 1, 123_456_789, 1, 0),
        ),
    ];
    for (name, input) in cases {
        let kdl = expand(SCRIPT, &input).unwrap();
        assert_clean(name, &kdl);
    }
}

#[test]
fn overload_turns_warm_and_recovery_cools() {
    // One worker against 10,000 req/s: the queue grows and both cards turn coral.
    let over = expand(SCRIPT, &input(10000, 1000, 1, 0, 1, 0)).unwrap();
    assert_eq!(over.matches(CORAL).count(), 2, "{over}");
    assert!(over.contains("subtitle=\"9,000 waiting\""), "{over}");
    assert!(over.contains("shape box pool \"1 worker\" subtitle=\"1 × 1,000 req/s · 100% busy\""));

    // A slider change updates rates without advancing the clock.
    for (incoming, color) in [(8500, CORAL), (2000, AMBER), (1500, AMBER)] {
        let snapshot = expand(SCRIPT, &input(incoming, 1000, 2, 6000, 0, 1)).unwrap();
        assert_eq!(state(&snapshot).queued, 6000);
        assert!(
            snapshot.contains(&format!("icon=queue {color}")),
            "{snapshot}"
        );
    }

    // Draining: the queue shrinks, so it is amber while the saturated pool stays coral.
    let draining = expand(SCRIPT, &input(1000, 1000, 2, 5000, 1, 0)).unwrap();
    assert_eq!(state(&draining).queued, 4000);
    assert!(
        draining.contains(&format!("subtitle=\"4,000 waiting\" icon=queue {AMBER}")),
        "{draining}"
    );
    assert!(
        draining.contains(&format!("icon=server {CORAL}")),
        "{draining}"
    );

    // Busy without a queue is amber, not coral.
    let busy = expand(SCRIPT, &input(900, 1000, 1, 0, 1, 0)).unwrap();
    assert!(busy.contains(&format!("icon=server {AMBER}")), "{busy}");
    assert!(!busy.contains(CORAL), "{busy}");
}

#[test]
fn every_tick_conserves_requests() {
    let mut checked = 0;
    for traffic in [1, 999, 2400, 7777, 10000] {
        for capacity in [250, 1000, 2500] {
            for workers in 1..=6 {
                for queued in [0, 1, 4321, 1_000_000] {
                    for auto in [0, 1] {
                        for seconds in [0, 1] {
                            let s = tick(traffic, capacity, workers, queued, seconds, auto);
                            assert_eq!(
                                queued + traffic * seconds,
                                s.processed * seconds + s.queued
                            );
                            assert_eq!((s.traffic, s.capacity), (traffic, capacity));
                            assert!((1..=6).contains(&s.workers));
                            assert!((s.workers - workers).abs() <= 1, "{s:?}");
                            assert!(s.processed <= s.workers * capacity);
                            assert_eq!(s.processed, (traffic + queued).min(s.workers * capacity));
                            assert!((0..=100).contains(&s.utilization));
                            assert_eq!(s.utilization, s.processed * 100 / (s.workers * capacity));
                            if auto == 0 || seconds == 0 {
                                assert_eq!(s.workers, workers);
                            }
                            if seconds == 0 {
                                assert_eq!(s.queued, queued, "snapshot leaves the queue alone");
                            }
                            checked += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!(checked, 5 * 3 * 6 * 4 * 2 * 2);
}

/// Feed each tick's output back in, as the live host does.
fn run(traffic: &[i64], capacity: i64, workers: i64, queued: i64) -> Vec<State> {
    let mut w = workers;
    let mut q = queued;
    traffic
        .iter()
        .map(|&t| {
            let s = tick(t, capacity, w, q, 1, 1);
            w = s.workers;
            q = s.queued;
            s
        })
        .collect()
}

#[test]
fn autoscaling_steps_one_worker_and_settles() {
    // Steady load settles on the fewest workers that keep up and then never moves.
    let steady = run(&[2400; 12], 1000, 1, 0);
    let workers: Vec<i64> = steady.iter().map(|s| s.workers).collect();
    assert_eq!(workers, [2, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3]);
    assert_eq!(steady.last().unwrap().queued, 0);
    // Under-provisioned ticks queue the excess and the next ticks drain it.
    assert_eq!(steady[0].queued, 400);
    assert_eq!(steady[1].queued, 0);

    // A spike builds a backlog, the pool climbs to six, drains it, then steps back down.
    let mut traffic = vec![9000; 4];
    traffic.extend([1000; 16]);
    let spike = run(&traffic, 1000, 2, 0);
    let workers: Vec<i64> = spike.iter().map(|s| s.workers).collect();
    assert_eq!(workers.iter().max(), Some(&6));
    assert!(
        workers.windows(2).all(|p| (p[1] - p[0]).abs() <= 1),
        "{workers:?}"
    );
    let last = spike.last().unwrap();
    assert_eq!((last.workers, last.queued), (2, 0), "{spike:?}");
    // Up then down, never back up: no oscillation.
    let mut turns = 0;
    let mut direction = 0;
    for pair in workers.windows(2) {
        let d = (pair[1] - pair[0]).signum();
        if d != 0 && d != direction {
            if direction != 0 {
                turns += 1;
            }
            direction = d;
        }
    }
    assert_eq!(turns, 1, "{workers:?}");

    // Load sitting between the thresholds holds the pool still.
    for workers in 1..=6 {
        for traffic in [100, 801, 1000, 1700, 2500, 4999, 6000] {
            let first = run(&[traffic; 30], 1000, workers, 0);
            let tail: Vec<i64> = first[20..].iter().map(|s| s.workers).collect();
            assert!(
                tail.windows(2).all(|p| p[0] == p[1]),
                "{traffic} from {workers}: {first:?}"
            );
        }
    }

    // Demand above six workers keeps the pool at six; auto=0 never scales.
    assert_eq!(tick(10000, 250, 6, 0, 1, 1).workers, 6);
    assert_eq!(tick(10000, 250, 1, 0, 1, 0).workers, 1);
    assert_eq!(tick(1, 2500, 6, 0, 1, 0).workers, 6);
}

#[test]
fn queue_limit_is_an_error() {
    assert_eq!(
        expand(SCRIPT, &input(10000, 250, 1, 1_000_000_000, 1, 0)).unwrap_err(),
        "queue limit exceeded: 1,000,009,750 requests would wait, above 1,000,000,000"
    );
    // Exactly at the limit is fine.
    let s = tick(250, 250, 1, 1_000_000_000, 1, 0);
    assert_eq!(s.queued, 1_000_000_000);
}

#[test]
fn bad_input_is_reported_with_lines() {
    let err = |input: &str| expand(SCRIPT, input).unwrap_err();
    assert_eq!(
        err("traffic 10\nreplicas 3\n"),
        "line 2: unknown key `replicas`; use traffic, capacity, workers, queued, seconds or auto"
    );
    assert_eq!(
        err("traffic fast\n"),
        "line 1: traffic needs a whole number"
    );
    assert_eq!(
        err("traffic 0\n"),
        "line 1: traffic must be between 1 and 10000"
    );
    assert_eq!(
        err("traffic 10001\n"),
        "line 1: traffic must be between 1 and 10000"
    );
    assert_eq!(
        err("capacity 249\n"),
        "line 1: capacity must be between 250 and 2500"
    );
    assert_eq!(
        err("capacity 2501\n"),
        "line 1: capacity must be between 250 and 2500"
    );
    assert_eq!(
        err("workers 0\n"),
        "line 1: workers must be between 1 and 6"
    );
    assert_eq!(
        err("workers 7\n"),
        "line 1: workers must be between 1 and 6"
    );
    assert_eq!(
        err("queued -1\n"),
        "line 1: queued must be between 0 and 1000000000"
    );
    assert_eq!(
        err("queued 1000000001\n"),
        "line 1: queued must be between 0 and 1000000000"
    );
    assert_eq!(
        err("seconds 2\n"),
        "line 1: seconds must be between 0 and 1"
    );
    assert_eq!(err("auto 2\n"), "line 1: auto must be between 0 and 1");
    assert_eq!(
        err("workers 2\nworkers 3\n"),
        "line 2: `workers` is set twice"
    );
}

#[test]
fn repeated_ticks_are_cheap() {
    const TICKS: u32 = 50;
    let started = Instant::now();
    let mut q = 0;
    let mut w = 1;
    for i in 0..TICKS {
        let traffic = if i % 10 < 5 { 9000 } else { 1500 };
        let s = tick(traffic, 1000, w, q, 1, 1);
        w = s.workers;
        q = s.queued;
    }
    let each = started.elapsed() / TICKS;
    eprintln!("traffic tick: {each:?} per expand averaged over {TICKS} ticks");
    // Generous for unoptimized test builds; a release build is far below this.
    assert!(each < Duration::from_millis(250), "{each:?} per tick");
}
