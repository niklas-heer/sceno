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

/// Two independent collisions (and occlusions) on one slide.
const TWO_COLLISIONS: &str = "diagram layout=free {\n shape box a \"A\" x=10 y=10\n shape box b \"B\" x=20 y=20\n shape box c \"C\" x=900 y=600\n shape box d \"D\" x=910 y=610\n}";

fn collision_for<'a>(report: &'a Report, nodes: [&str; 2]) -> Option<&'a Issue> {
    report
        .errors
        .iter()
        .find(|i| i.code == COLLISION && i.slide_index == 1 && i.nodes == nodes)
}

fn has_occlusion(report: &Report, nodes: [&str; 2]) -> bool {
    all_issues(report).any(|i| i.code == OCCLUDED && i.nodes == nodes)
}

/// Applies the first offered repair for `nodes` that verifies.
fn repair_pair(source: &str, nodes: [&str; 2]) -> String {
    let report = engine::evaluate(source);
    let issue = collision_for(&report, nodes).expect("targeted collision");
    let mut errors = Vec::new();
    for repair in candidates(&report.slides[0], issue) {
        match apply(source, 1, &issue.nodes, &repair) {
            Ok(updated) => return updated,
            Err(err) => errors.push(err),
        }
    }
    panic!("no repair for {nodes:?} verified: {errors:?}");
}

#[test]
fn unrelated_collision_and_occlusion_do_not_block_a_repair() {
    let before = engine::evaluate(TWO_COLLISIONS);
    for pair in [["a", "b"], ["c", "d"]] {
        assert!(
            collision_for(&before, pair).is_some(),
            "{:?}",
            before.errors
        );
        assert!(has_occlusion(&before, pair), "{:?}", before.warnings);
    }
    // Fixing a,b leaves c,d untouched; fixing c,d leaves a,b untouched.
    for (fix, other, line) in [(["a", "b"], ["c", "d"], 3), (["c", "d"], ["a", "b"], 5)] {
        let updated = repair_pair(TWO_COLLISIONS, fix);
        assert_eq!(changed_lines(TWO_COLLISIONS, &updated), [line]);
        let after = engine::evaluate(&updated);
        assert!(collision_for(&after, fix).is_none());
        assert!(!has_occlusion(&after, fix));
        assert!(collision_for(&after, other).is_some());
        assert!(has_occlusion(&after, other));
    }
}

#[test]
fn two_collisions_resolve_when_moves_apply_sequentially() {
    let first = repair_pair(TWO_COLLISIONS, ["a", "b"]);
    let second = repair_pair(&first, ["c", "d"]);
    assert_eq!(changed_lines(TWO_COLLISIONS, &second), [3, 5]);
    let after = engine::evaluate(&second);
    assert!(after.ok, "{:?}", after.errors);
    assert!(
        !all_issues(&after).any(|i| i.code == COLLISION || i.code == OCCLUDED),
        "{:?} {:?}",
        after.errors,
        after.warnings
    );
    // The reverse order reaches a clean slide too.
    let reverse = repair_pair(&repair_pair(TWO_COLLISIONS, ["c", "d"]), ["a", "b"]);
    assert!(engine::evaluate(&reverse).ok);
}

#[test]
fn occlusion_evidence_is_local_but_tracks_its_participants() {
    let report = engine::evaluate(TWO_COLLISIONS);
    let issue = all_issues(&report)
        .find(|i| i.code == OCCLUDED && i.nodes == ["c", "d"])
        .expect("occluded c,d")
        .clone();
    let base = evidence(&issue, report.slides.first());
    let moved = |id: &str, by: f64| {
        let mut d = report.slides[0].clone();
        d.nodes.iter_mut().find(|n| n.id == id).unwrap().rect.x += by;
        evidence(&issue, Some(&d))
    };
    assert_eq!(
        moved("b", 300.0),
        base,
        "an unrelated move keeps the evidence"
    );
    assert_ne!(moved("d", 5.0), base, "a participant move changes it");
    let (Some(old), (_, Some(grown))) = (base.1, moved("d", -5.0)) else {
        panic!("occlusion evidence carries an area");
    };
    assert!(grown > old, "moving d onto c grows the overlap");
}

#[test]
fn a_structural_regression_elsewhere_still_refuses_the_repair() {
    // A repaired b that lands on c trades one collision for another.
    let (_, repairs) = offered(COLLISION_CASE, 1);
    let x_repair = repairs
        .iter()
        .find(|r| r.properties.contains_key("x"))
        .unwrap();
    let report = engine::evaluate(COLLISION_CASE);
    let b = node(&report.slides[0], "b").unwrap().rect;
    let new_x: f64 = x_repair.properties["x"].parse().unwrap();
    let c_x = format_number((b.right() + 30.0).max(new_x + 4.0));
    let source = format!(
        "diagram layout=free {{\n shape box a \"A\" x=10 y=10\n shape box b \"B\" x=20 y=20\n shape box c \"C\" x={c_x} y=20\n shape box e \"E\" x=900 y=600\n shape box f \"F\" x=910 y=610\n}}"
    );
    let before = engine::evaluate(&source);
    let issue = collision_for(&before, ["a", "b"]).expect("a,b collision");
    let err = apply(&source, 1, &issue.nodes, x_repair).unwrap_err();
    assert!(err.contains("structural finding"), "{err}");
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
    let proposed = review(&source, &before, 1, &collisions[0].nodes, x_repair).unwrap();
    assert_ne!(proposed.source, source);
    assert!(!proposed.reasons.is_empty());
    assert!(collision_for(&proposed.report, ["b", "c"]).is_some());
    let err = apply(&source, 1, &collisions[0].nodes, x_repair).unwrap_err();
    assert!(err.contains("structural finding"), "{err}");
}

#[test]
fn edits_kind_named_ids_keyed_ids_and_unicode_spaces() {
    for declaration in [
        r#"shape box box "B""#,
        r#"shape note note "B""#,
        r#"shape box "B" id=b"#,
        "shape\u{00a0}box b \"B\"",
    ] {
        let source = format!(
            "diagram layout=free {{\n shape box a \"A\" x=10 y=10\n {declaration} x=20 y=20 // keep\n}}"
        );
        let (nodes, repairs) = offered(&source, 1);
        let result = apply(&source, 1, &nodes, &repairs[0]).unwrap();
        assert!(result.contains(declaration) && result.contains("// keep"));
        assert!(engine::evaluate(&result).ok);
    }
}
