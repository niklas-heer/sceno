use super::*;

/// The `collision` case from `rust/tools/compare.mjs`.
const COLLISION_CASE: &str =
    "diagram layout=free {\n shape box a \"A\" x=10 y=10\n shape box b \"B\" x=20 y=20\n}";

fn collision(report: &Report, slide_index: usize) -> &Issue {
    report
        .errors
        .iter()
        .find(|i| i.code == COLLISION && i.slide_index == slide_index)
        .expect("collision issue")
}

fn offered(source: &str, slide_index: usize) -> (Vec<String>, Vec<Repair>) {
    let report = engine::evaluate(source);
    let issue = collision(&report, slide_index);
    let repairs = candidates(&report.slides[slide_index - 1], issue);
    (issue.nodes.clone(), repairs)
}

fn changed_lines(before: &str, after: &str) -> Vec<usize> {
    let (a, b): (Vec<_>, Vec<_>) = (before.split('\n').collect(), after.split('\n').collect());
    assert_eq!(a.len(), b.len(), "line count changed");
    (0..a.len())
        .filter(|&i| a[i] != b[i])
        .map(|i| i + 1)
        .collect()
}

#[test]
fn collision_case_offers_minimum_fixed_moves_matching_the_fix() {
    let report = engine::evaluate(COLLISION_CASE);
    let issue = collision(&report, 1);
    assert_eq!(issue.nodes, ["a", "b"]);
    let repairs = candidates(&report.slides[0], issue);
    assert_eq!(repairs.len(), 2);
    let keys: Vec<_> = repairs
        .iter()
        .flat_map(|r| r.properties.keys().cloned())
        .collect();
    assert_eq!(keys, ["x", "y"]);
    for r in &repairs {
        assert_eq!(r.action, "set_property");
        assert_eq!(r.target, "b");
        assert!(!r.properties.contains_key("overlap"));
        let (key, value) = r.properties.iter().next().unwrap();
        // The engine's prose fix and the structured repair must agree.
        assert!(
            issue.fix.contains(&format!("{key}={value}")),
            "{} vs {:?}",
            issue.fix,
            r
        );
    }
}

#[test]
fn each_collision_case_repair_applies_and_resolves() {
    let (nodes, repairs) = offered(COLLISION_CASE, 1);
    for repair in &repairs {
        let updated = apply(COLLISION_CASE, 1, &nodes, repair).expect("verified repair");
        assert_eq!(changed_lines(COLLISION_CASE, &updated), [3]);
        let (key, value) = repair.properties.iter().next().unwrap();
        assert!(updated.contains(&format!("{key}={value}")));
        assert!(updated.contains("shape box b \"B\""));
        let after = engine::evaluate(&updated);
        assert!(after.ok, "{:?}", after.errors);
    }
}

#[test]
fn repairs_round_trip_through_json() {
    let (_, repairs) = offered(COLLISION_CASE, 1);
    let json = serde_json::to_string(&repairs).unwrap();
    assert!(json.contains("\"action\":\"set_property\""));
    let back: Vec<Repair> = serde_json::from_str(&json).unwrap();
    assert_eq!(back, repairs);
}

#[test]
fn fabricated_or_unsafe_repairs_are_rejected() {
    let (nodes, repairs) = offered(COLLISION_CASE, 1);
    let good = repairs[0].clone();
    let changed = |f: &dyn Fn(&mut Repair)| {
        let mut r = good.clone();
        f(&mut r);
        apply(COLLISION_CASE, 1, &nodes, &r)
    };
    assert!(
        changed(&|r| {
            r.properties.insert("x".into(), "500".into());
        })
        .is_err()
    );
    assert!(
        changed(&|r| r.properties = BTreeMap::from([("overlap".into(), "allow".into())])).is_err()
    );
    assert!(changed(&|r| r.properties = BTreeMap::from([("label".into(), "Z".into())])).is_err());
    assert!(changed(&|r| r.target = "a".into()).is_err());
    assert!(changed(&|r| r.action = "remove_node".into()).is_err());
    assert!(changed(&|r| r.properties.clear()).is_err());
    // The reason is prose and does not authorize anything by itself.
    assert!(changed(&|r| r.reason = "anything".into()).is_ok());
}

#[test]
fn stale_or_misdirected_requests_are_rejected() {
    let (nodes, repairs) = offered(COLLISION_CASE, 1);
    let reversed: Vec<String> = nodes.iter().rev().cloned().collect();
    assert!(apply(COLLISION_CASE, 1, &reversed, &repairs[0]).is_err());
    assert!(apply(COLLISION_CASE, 0, &nodes, &repairs[0]).is_err());
    assert!(apply(COLLISION_CASE, 2, &nodes, &repairs[0]).is_err());
    let resolved = apply(COLLISION_CASE, 1, &nodes, &repairs[0]).unwrap();
    assert!(
        apply(&resolved, 1, &nodes, &repairs[0]).is_err(),
        "no collision remains"
    );
    assert!(apply("diagram {", 1, &nodes, &repairs[0]).is_err());
}

#[test]
fn deck_repairs_stay_on_their_slide() {
    let source = "diagram {\n slide \"One\" {\n  shape box a \"A\" x=10 y=10\n  shape box b \"B\" x=400 y=10\n }\n slide \"Two\" {\n  shape box c \"C\" x=10 y=10\n  shape box d \"D\" x=20 y=20\n }\n}";
    let report = engine::evaluate(source);
    assert!(
        report.errors.iter().all(|i| i.slide_index == 2),
        "{:?}",
        report.errors
    );
    let (nodes, repairs) = offered(source, 2);
    assert_eq!(nodes, ["c", "d"]);
    assert!(
        apply(source, 1, &nodes, &repairs[0]).is_err(),
        "wrong slide"
    );
    let updated = apply(source, 2, &nodes, &repairs[0]).expect("verified repair");
    assert_eq!(changed_lines(source, &updated), [8]);
}

#[test]
fn same_ids_on_another_slide_are_not_edited() {
    let source = "diagram {\n slide \"One\" {\n  shape box a \"A\" x=10 y=10\n  shape box b \"B\" x=400 y=10\n }\n slide \"Two\" {\n  shape box a \"A\" x=10 y=10\n  shape box b \"B\" x=20 y=20\n }\n}";
    let report = engine::evaluate(source);
    assert!(!report.slides.is_empty(), "{:?}", report.errors);
    let (nodes, repairs) = offered(source, 2);
    let updated = apply(source, 2, &nodes, &repairs[0]).expect("verified repair");
    assert_eq!(changed_lines(source, &updated), [8]);
}

#[test]
fn edits_preserve_comments_strings_and_line_endings() {
    let source = "diagram layout=free {\r\n shape box a \"A\" x=10 y=10\r\n shape box b \"B // x=1 \\\" y=2\" x=20   y=20 // keep x=5 here\r\n}\r\n";
    let (nodes, repairs) = offered(source, 1);
    for repair in &repairs {
        let updated = apply(source, 1, &nodes, repair).expect("verified repair");
        let line = updated.split('\n').nth(2).unwrap();
        let (key, value) = repair.properties.iter().next().unwrap();
        let expected = if key == "x" {
            format!(" shape box b \"B // x=1 \\\" y=2\" x={value}   y=20 // keep x=5 here\r")
        } else {
            format!(" shape box b \"B // x=1 \\\" y=2\" x=20   y={value} // keep x=5 here\r")
        };
        assert_eq!(line, expected);
        assert_eq!(changed_lines(source, &updated), [3]);
    }
}

#[test]
fn unfixed_nodes_get_dx_dy_moves() {
    // A nudge applied after collision resolution can still cause a collision.
    let source = "diagram {\n shape box a \"A\"\n shape box b \"B\" rightOf=a dx=-60\n}";
    let report = engine::evaluate(source);
    let issue = report
        .errors
        .iter()
        .find(|i| i.code == COLLISION)
        .expect("nudge collision");
    let repairs = candidates(&report.slides[0], issue);
    let keys: Vec<_> = repairs
        .iter()
        .flat_map(|r| r.properties.keys().cloned())
        .collect();
    assert_eq!(keys, ["dx", "dy"]);
    let mut applied = 0;
    for repair in &repairs {
        let (key, value) = repair.properties.iter().next().unwrap();
        assert!(
            issue.fix.contains(&format!("{key}={value}")),
            "{} vs {:?}",
            issue.fix,
            repair
        );
        if let Ok(updated) = apply(source, 1, &issue.nodes, repair) {
            assert_eq!(changed_lines(source, &updated), [3]);
            applied += 1;
        }
    }
    assert!(applied > 0, "at least one minimum move should verify");
}

#[test]
fn shared_lines_and_duplicate_properties_are_refused() {
    let shared =
        "diagram layout=free {\n shape box a \"A\" x=10 y=10 shape box b \"B\" x=20 y=20\n}";
    let (nodes, repairs) = offered(shared, 1);
    let err = apply(shared, 1, &nodes, &repairs[0]).unwrap_err();
    assert!(err.contains("shares source line"), "{err}");
    let mut props = BTreeMap::new();
    props.insert("x".to_string(), "5".to_string());
    let err = set_node_properties(" shape box b \"B\" x=1 x=2\n", 1, "b", &props).unwrap_err();
    assert!(err.contains("repeats property"), "{err}");
    let err = set_node_properties(" edge a -> b\n", 1, "b", &props).unwrap_err();
    assert!(err.contains("not a single shape statement"), "{err}");
    assert_eq!(
        set_node_properties(" shape box b \"B\" // note\n", 1, "b", &props).unwrap(),
        " shape box b \"B\" x=5 // note\n"
    );
}

#[test]
fn a_repair_that_creates_another_collision_is_rejected() {
    let (_, repairs) = offered(COLLISION_CASE, 1);
    let x_repair = repairs
        .iter()
        .find(|r| r.properties.contains_key("x"))
        .unwrap();
    let new_x: f64 = x_repair.properties["x"].parse().unwrap();
    let report = engine::evaluate(COLLISION_CASE);
    let b = node(&report.slides[0], "b").unwrap().rect;
    // c sits clear of every current shape but exactly where b would move.
    let c_x = format_number((b.right() + 30.0).max(new_x + 4.0));
    let source = format!(
        "diagram layout=free {{\n shape box a \"A\" x=10 y=10\n shape box b \"B\" x=20 y=20\n shape box c \"C\" x={c_x} y=20\n}}"
    );
    let before = engine::evaluate(&source);
    let collisions: Vec<_> = before
        .errors
        .iter()
        .filter(|i| i.code == COLLISION)
        .collect();
    assert_eq!(collisions.len(), 1, "{:?}", before.errors);
    let err = apply(&source, 1, &collisions[0].nodes, x_repair).unwrap_err();
    assert!(err.contains("structural finding"), "{err}");
}
