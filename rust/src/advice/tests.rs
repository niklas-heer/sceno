use super::*;
use crate::model::Props;

fn node(id: &str, kind: &str, x: f64, y: f64, w: f64, h: f64, column: i32) -> Node {
    Node {
        id: id.into(),
        kind: kind.into(),
        label: id.to_uppercase(),
        rect: Rect { x, y, w, h },
        column,
        ..Node::default()
    }
}

fn edge(from: &str, to: &str, points: &[(f64, f64)]) -> Edge {
    Edge {
        from: from.into(),
        to: to.into(),
        points: points.iter().map(|&(x, y)| Point { x, y }).collect(),
        ..Edge::default()
    }
}

fn diagram(nodes: Vec<Node>, edges: Vec<Edge>) -> Diagram {
    Diagram {
        gap: 40.0,
        nodes,
        edges,
        ..Diagram::default()
    }
}

fn codes(issues: &[Issue]) -> Vec<&str> {
    issues.iter().map(|i| i.code.as_str()).collect()
}

/// Placed and routed like the real pipeline, so content sizes are tight.
fn evaluated(source: &str) -> Diagram {
    let mut slides = crate::parser::parse(source).expect("valid source");
    let mut d = slides.remove(0);
    assert!(crate::layout::place(&mut d).iter().all(|i| i.warning));
    crate::routing::route(&mut d);
    d
}

#[test]
fn clean_pipeline_scores_100() {
    let d = evaluated("diagram {\n shape box a \"A\"\n shape box b \"B\"\n edge a -> b\n}");
    let (score, issues) = analyze(&d, &[]);
    assert_eq!(score, 100, "{issues:?}");
    assert!(issues.is_empty(), "{issues:?}");
}

#[test]
fn single_node_columns_suggest_compact_as_hints() {
    let d = evaluated(
        "diagram {\n shape box a \"A\" at=0,0\n shape box b \"B\" at=0,1\n shape box c \"C\" at=1,0\n shape box e \"E\" at=2,0\n}",
    );
    let (score, issues) = analyze(&d, &[]);
    let compact: Vec<&str> = issues
        .iter()
        .filter(|i| i.code == "suggest_compact")
        .map(|i| i.message.as_str())
        .collect();
    assert_eq!(
        compact,
        ["column 1 has only one node", "column 2 has only one node"]
    );
    assert!(issues.iter().all(|i| i.warning));
    assert_eq!(score, 96);
}

#[test]
fn dense_layout_costs_warning_and_aesthetic_penalty() {
    let d = diagram(
        vec![
            node("a", "box", 0.0, 0.0, 100.0, 100.0, 0),
            node("b", "box", 100.0, 0.0, 100.0, 100.0, 1),
        ],
        vec![],
    );
    let (score, issues) = analyze(&d, &[]);
    assert!(codes(&issues).contains(&"dense_layout"));
    // Overlap-free but full: -10 aesthetics, -8 warning, plus content hints.
    let hints = issues.iter().filter(|i| i.code != "dense_layout").count() as i32;
    assert_eq!(i32::from(score), 100 - 10 - 8 - 2 * hints, "{issues:?}");
}

#[test]
fn sparse_layout_hint_needs_more_than_three_nodes() {
    let nodes = (0..4)
        .map(|i| {
            node(
                &format!("n{i}"),
                "box",
                i as f64 * 1000.0,
                i as f64 * 1000.0,
                10.0,
                10.0,
                i,
            )
        })
        .collect();
    let (_, issues) = analyze(&diagram(nodes, vec![]), &[]);
    assert!(
        issues
            .iter()
            .any(|i| i.message.starts_with("layout is very sparse"))
    );
}

#[test]
fn existing_findings_are_not_repeated_but_count_towards_score() {
    let d = diagram(
        vec![
            node("a", "box", 0.0, 0.0, 100.0, 100.0, 0),
            node("b", "box", 100.0, 0.0, 100.0, 100.0, 1),
        ],
        vec![],
    );
    let (base, issues) = analyze(&d, &[]);
    let dense = issues
        .iter()
        .find(|i| i.code == "dense_layout")
        .unwrap()
        .clone();
    let (score, again) = analyze(&d, &[dense]);
    assert_eq!(score, base);
    assert!(!codes(&again).contains(&"dense_layout"));

    let crossing = |n: usize| Issue {
        code: "edge_collision".into(),
        message: format!("e{n} crosses f{n} (edge_crossing)"),
        warning: true,
        ..Issue::default()
    };
    let (crossed, extra) = analyze(&d, &[crossing(1), crossing(2)]);
    assert!(
        extra
            .iter()
            .any(|i| i.message == "2 connector paths cross each other")
    );
    assert_eq!(crossed, base.saturating_sub(8 + 8 + 8));
}

#[test]
fn occlusion_and_plane_overlap() {
    let d = diagram(
        vec![
            node("a", "box", 0.0, 0.0, 100.0, 60.0, -1),
            node("b", "box", 50.0, 30.0, 100.0, 60.0, -1),
        ],
        vec![],
    );
    let (score, issues) = analyze(&d, &[]);
    let occluded: Vec<&Issue> = issues.iter().filter(|i| i.code == "occluded").collect();
    assert_eq!(occluded.len(), 1);
    assert_eq!(occluded[0].nodes, ["a", "b"]);
    assert!(score <= 100 - 20 - 8);

    let mut allowed = d.clone();
    allowed.nodes[1]
        .props
        .insert("overlap".into(), "allow".into());
    let (_, issues) = analyze(&allowed, &[]);
    assert!(!codes(&issues).contains(&"occluded"));
}

/// The parser resolves overlap aliases in source order into the canonical
/// `allowOverlap`; advice must follow that, not any truthy alias.
#[test]
fn overlap_alias_precedence_follows_the_parser_in_both_orders() {
    let source = |props: &str| {
        format!(
            "diagram layout=free {{\n shape box a \"A\" x=10 y=10\n shape box b \"B\" x=20 y=20 {props}\n}}"
        )
    };
    for (props, allowed) in [
        ("overlap=allow allowOverlap=false", false),
        ("allowOverlap=false overlap=allow", true),
        ("allow-overlap=true allowOverlap=false", false),
        ("allowOverlap=true overlap=false", false),
    ] {
        let mut d = crate::parser::parse(&source(props))
            .expect("valid source")
            .remove(0);
        assert_eq!(d.nodes[1].allows_overlap(), allowed, "{props}");
        crate::layout::place(&mut d);
        crate::routing::route(&mut d);
        let (_, issues) = analyze(&d, &[]);
        assert_eq!(
            codes(&issues).contains(&"occluded"),
            !allowed,
            "{props}: {issues:?}"
        );
    }
}

#[test]
fn column_misalignment_is_a_warning() {
    let d = diagram(
        vec![
            node("a", "box", 0.0, 0.0, 100.0, 56.0, 0),
            node("b", "box", 60.0, 200.0, 100.0, 56.0, 0),
        ],
        vec![],
    );
    let (_, issues) = analyze(&d, &[]);
    let m = issues.iter().find(|i| i.code == "misaligned").unwrap();
    assert_eq!(
        m.message,
        "column 0 nodes are not vertically aligned (60px spread)"
    );
    assert!(m.warning);
}

#[test]
fn hidden_edge_lowers_visibility() {
    let d = diagram(
        vec![
            node("a", "box", 0.0, 0.0, 60.0, 40.0, 0),
            node("x", "box", 100.0, 0.0, 300.0, 40.0, 1),
            node("b", "box", 500.0, 0.0, 60.0, 40.0, 2),
        ],
        vec![edge("a", "b", &[(60.0, 20.0), (500.0, 20.0)])],
    );
    let (_, issues) = analyze(&d, &[]);
    let hidden = issues.iter().find(|i| i.code == "edge_hidden").unwrap();
    assert!(hidden.message.starts_with("edge a→b is ~"));
}

#[test]
fn short_final_approach_and_arrow_clusters() {
    let d = diagram(
        vec![
            node("a", "box", 0.0, 0.0, 60.0, 40.0, 0),
            node("c", "box", 0.0, 100.0, 60.0, 40.0, 0),
            node("b", "box", 300.0, 40.0, 60.0, 60.0, 1),
        ],
        vec![
            edge(
                "a",
                "b",
                &[(60.0, 20.0), (290.0, 20.0), (290.0, 65.0), (300.0, 65.0)],
            ),
            edge(
                "c",
                "b",
                &[(60.0, 120.0), (290.0, 120.0), (290.0, 75.0), (300.0, 75.0)],
            ),
        ],
    );
    let (_, issues) = analyze(&d, &[]);
    assert!(
        issues
            .iter()
            .any(|i| i.code == "arrow_detached" && i.message.contains("only 1px"))
    );
    let cluster = issues
        .iter()
        .find(|i| i.code == "arrowhead_cluster")
        .unwrap();
    assert_eq!(
        cluster.message,
        "arrowheads on \"b\" left side are only 10px apart (a→b and c→b)"
    );
}

#[test]
fn explicit_horizontal_sides_on_stacked_nodes() {
    let mut e = edge(
        "a",
        "b",
        &[(100.0, 20.0), (140.0, 20.0), (140.0, 220.0), (100.0, 220.0)],
    );
    e.props = Props::from([
        ("fromSide".into(), "right".into()),
        ("toSide".into(), "right".into()),
    ]);
    let d = diagram(
        vec![
            node("a", "box", 0.0, 0.0, 100.0, 40.0, 0),
            node("b", "box", 0.0, 200.0, 100.0, 40.0, 0),
        ],
        vec![e],
    );
    let (_, issues) = analyze(&d, &[]);
    assert!(issues.iter().any(|i| i.code == "edge_side_mismatch"
        && i.message
            == "edge a→b is vertical but uses side anchors (right→right); prefer top/bottom"));
}

#[test]
fn element_budget_hierarchy_and_slide_focus() {
    let nodes: Vec<Node> = (0..16)
        .map(|i| {
            node(
                &format!("n{i}"),
                "box",
                (i % 4) as f64 * 200.0,
                (i / 4) as f64 * 120.0,
                120.0,
                56.0,
                i % 4,
            )
        })
        .collect();
    let mut d = diagram(nodes, vec![]);
    d.aspect = "16x9".into();
    let (_, issues) = analyze(&d, &[]);
    let c = codes(&issues);
    for code in [
        "too_many_elements",
        "slide_crowded",
        "weak_hierarchy",
        "suggest_annotation",
    ] {
        assert!(c.contains(&code), "{code} missing from {c:?}");
    }
    d.title = "Platform".into();
    let (_, issues) = analyze(&d, &[]);
    assert!(!codes(&issues).contains(&"weak_hierarchy"));
}

#[test]
fn findings_are_sorted_by_severity_then_message() {
    let d = diagram(
        vec![
            node("a", "box", 0.0, 0.0, 100.0, 100.0, 0),
            node("b", "box", 100.0, 0.0, 100.0, 100.0, 1),
        ],
        vec![],
    );
    let (_, issues) = analyze(&d, &[]);
    assert_eq!(issues[0].code, "dense_layout");
    let hints: Vec<&String> = issues[1..].iter().map(|i| &i.message).collect();
    let mut sorted = hints.clone();
    sorted.sort();
    assert_eq!(hints, sorted);
}

#[test]
fn visible_fraction_clips_each_obstacle_once() {
    let nodes = vec![node("x", "box", 40.0, -10.0, 20.0, 20.0, 0)];
    let pts = [Point { x: 0.0, y: 0.0 }, Point { x: 100.0, y: 0.0 }];
    let frac = path_visible_fraction(&pts, "a", "b", &nodes, 0.0);
    assert!((frac - 0.8).abs() < 1e-9);
}

#[test]
fn detect_displaced_contacts_on_both_ends() {
    let mut d =
        evaluated("diagram {\n shape box a \"A\"\n shape box b \"B\" rightOf=a\n edge a -> b\n}");
    assert!(d.edges[0].sides.is_some());
    d.edges[0].points.first_mut().unwrap().x += 4.;
    d.edges[0].points.last_mut().unwrap().x -= 4.;
    let (_, issues) = analyze(&d, &[]);
    assert_eq!(
        issues
            .iter()
            .filter(|i| i.code == "arrow_detached" && !i.warning)
            .count(),
        3
    );
}
