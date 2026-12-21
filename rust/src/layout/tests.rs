use super::*;
use crate::model::{Diagram, Edge, Node, Props};

fn node(kind: &str, id: &str, label: &str, props: &[(&str, &str)]) -> Node {
    Node {
        id: id.to_string(),
        kind: kind.to_string(),
        label: label.to_string(),
        props: props
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect::<Props>(),
        line: 1,
        ..Node::default()
    }
}

fn edge(from: &str, to: &str, label: &str) -> Edge {
    Edge {
        from: from.to_string(),
        to: to.to_string(),
        label: label.to_string(),
        ..Edge::default()
    }
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect { x, y, w, h }
}

#[test]
fn text_advance_matches_go_freetype() {
    // Values from Go fonts.TextAdvance at the same commit.
    let cases = [
        ("API Gateway", 14.0, Weight::Medium, 85.46875),
        ("Retry on failure", 14.0, Weight::Medium, 102.265625),
        ("Wijzig ÄÖÜ ß", 14.0, Weight::Medium, 88.4375),
        ("iiiiWWWW", 11.9, Weight::Regular, 58.5),
        ("Hello, World!", 11.9, Weight::Regular, 72.453125),
        ("Database", 24.0, Weight::Bold, 110.796875),
    ];
    for (text, size, weight, want) in cases {
        assert_eq!(
            text_advance(text, size, weight),
            want,
            "{text} {size} {weight:?}"
        );
    }
    assert_eq!(text_width("API Gateway", 14.0, false), 86.0);
    assert_eq!(text_width("Database", 24.0, true), 111.0);
    assert_eq!(text_width("", 14.0, false), 0.0);
}

#[test]
fn relative_placement_example_matches_go() {
    // examples/relative-placement.kdl
    let mut d = Diagram {
        title: "Order processing".into(),
        layout: "auto".into(),
        gap: 36.0,
        nodes: vec![
            node("box", "api", "API Gateway", &[("icon", "api")]),
            node(
                "box",
                "queue",
                "Job Queue",
                &[("rightOf", "api"), ("icon", "queue")],
            ),
            node(
                "box",
                "worker",
                "Worker",
                &[("rightOf", "queue"), ("icon", "server")],
            ),
            node(
                "cylinder",
                "db",
                "Database",
                &[("below", "worker"), ("icon", "database")],
            ),
            node(
                "callout",
                "note",
                "Retry on failure",
                &[("near", "queue"), ("icon", "info")],
            ),
        ],
        edges: vec![
            edge("api", "queue", ""),
            edge("queue", "worker", ""),
            edge("worker", "db", ""),
        ],
        ..Diagram::default()
    };
    let issues = place(&mut d);
    assert!(issues.is_empty(), "{issues:?}");
    let got: Vec<Rect> = d.nodes.iter().map(|n| n.rect).collect();
    assert_eq!(
        got,
        vec![
            rect(36.0, 100.0, 180.0, 56.0),
            rect(304.0, 100.0, 164.0, 56.0),
            rect(622.0, 100.0, 140.0, 56.0),
            rect(556.0, 192.0, 272.0, 96.0),
            rect(288.0, 212.0, 196.0, 56.0),
        ]
    );
    let slots: Vec<(i32, i32)> = d.nodes.iter().map(|n| (n.column, n.row)).collect();
    assert_eq!(slots, vec![(0, 0), (1, 0), (2, 0), (2, 1), (1, 1)]);
}

#[test]
fn free_layout_requires_coordinates() {
    let mut d = Diagram {
        layout: "free".into(),
        nodes: vec![
            node("box", "a", "A", &[("x", "10"), ("y", "20")]),
            node("box", "b", "B", &[]),
        ],
        ..Diagram::default()
    };
    let issues = place(&mut d);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].code, "missing_position");
    assert_eq!(issues[0].nodes, vec!["b".to_string()]);
    assert!(!issues[0].warning);
}

#[test]
fn fixed_nodes_keep_coordinates_in_hybrid_layout() {
    let mut d = Diagram {
        layout: "hybrid".into(),
        nodes: vec![
            node("box", "a", "A", &[]),
            node("box", "b", "B", &[("x", "500"), ("y", "300")]),
        ],
        edges: vec![edge("a", "b", "")],
        ..Diagram::default()
    };
    assert!(place(&mut d).is_empty());
    assert_eq!((d.nodes[1].rect.x, d.nodes[1].rect.y), (500.0, 300.0));
    assert_eq!(d.nodes[1].column, -1);
    assert_eq!((d.nodes[0].rect.x, d.nodes[0].rect.y), (28.0, 28.0));
}

#[test]
fn nudge_collision_is_reported() {
    let mut d = Diagram {
        nodes: vec![
            node("box", "a", "A", &[("at", "0,0")]),
            node("box", "b", "B", &[("at", "1,0"), ("dx", "-150")]),
        ],
        ..Diagram::default()
    };
    d.nodes[1].column = 1;
    let issues = place(&mut d);
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(issues[0].code, "collision");
    assert_eq!(issues[0].nodes, vec!["a".to_string(), "b".to_string()]);
    assert!(!issues[0].warning);

    d.nodes[1].props.insert("overlap".into(), "allow".into());
    assert!(place(&mut d).is_empty());
}

/// `overlap=allow allowOverlap=false` must not hide a collision: the parser's
/// canonical `allowOverlap` (last alias in source order) decides.
#[test]
fn overlap_alias_precedence_follows_the_parser_in_both_orders() {
    for (props, collides) in [
        ("overlap=allow allowOverlap=false", true),
        ("allowOverlap=false overlap=allow", false),
        ("allow-overlap=true allowOverlap=false", true),
        ("allowOverlap=true overlap=false", true),
    ] {
        let source = format!(
            "diagram layout=free {{\n shape box a \"A\" x=10 y=10\n shape box b \"B\" x=20 y=20 {props}\n}}"
        );
        let mut d = crate::parser::parse(&source)
            .expect("valid source")
            .remove(0);
        let issues = place(&mut d);
        assert_eq!(
            issues.iter().any(|i| i.code == "collision"),
            collides,
            "{props}: {issues:?}"
        );
    }
}

#[test]
fn relative_cycle_and_missing_target_are_blocking() {
    let mut d = Diagram {
        nodes: vec![
            node("box", "a", "A", &[("rightOf", "b")]),
            node("box", "b", "B", &[("below", "a")]),
            node("box", "c", "C", &[("near", "ghost")]),
        ],
        ..Diagram::default()
    };
    let issues = place(&mut d);
    let codes: Vec<&str> = issues.iter().map(|i| i.code.as_str()).collect();
    assert!(codes.contains(&"missing_node"), "{issues:?}");
    assert!(
        issues.iter().any(|i| i.message.contains("cycle")),
        "{issues:?}"
    );
}

#[test]
fn containers_fit_children() {
    let mut d = Diagram {
        nodes: vec![
            node("lane", "lane", "Lane", &[]),
            node("box", "a", "A", &[("parent", "lane")]),
            node("box", "b", "B", &[("parent", "lane")]),
        ],
        edges: vec![edge("a", "b", "")],
        ..Diagram::default()
    };
    assert!(place(&mut d).is_empty());
    let (lane, a, b) = (d.nodes[0].rect, d.nodes[1].rect, d.nodes[2].rect);
    assert_eq!(lane.x, a.x - 20.0);
    assert_eq!(lane.y, a.y.min(b.y) - 42.0);
    assert_eq!(lane.right(), b.right() + 20.0);
    assert_eq!(d.nodes[0].column, -1);
}

#[test]
fn content_layout_is_inside_node() {
    let mut d = Diagram {
        nodes: vec![node("box", "a", "API Gateway", &[("icon", "api")])],
        ..Diagram::default()
    };
    place(&mut d);
    let cl = content_layout(&d.nodes[0]);
    assert!(cl.inline_icon);
    assert_eq!(cl.font_size, 14.0);
    assert!(cl.writable_x >= 0.0 && cl.writable_x + cl.writable_w <= d.nodes[0].rect.w);
    assert_eq!(text_overflow(&d.nodes[0]), (0.0, 0.0));
}

/// Go `validate -fix=false` skips only collision resolution: an overlap the
/// resolver would push apart stays in place and is reported instead.
#[test]
fn disabling_fix_keeps_overlap_and_reports_it() {
    let build = || Diagram {
        layout: "hybrid".into(),
        gap: 32.0,
        nodes: vec![
            node("box", "a", "A", &[("at", "0,0")]),
            node("box", "b", "B", &[("x", "50"), ("y", "40")]),
        ],
        ..Diagram::default()
    };
    let mut grid_only = build();
    grid_only.nodes.truncate(1);
    assert!(place(&mut grid_only).is_empty());
    let grid_a = grid_only.nodes[0].rect;

    let mut fixed = build();
    assert!(place(&mut fixed).is_empty());
    let mut kept = build();
    let issues = place_with_fix(&mut kept, false);
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(issues[0].code, "collision");
    assert!(!issues[0].warning);
    assert_eq!(issues[0].nodes, ["a", "b"]);

    // The fixed node never moves; only resolution moves the grid node.
    for d in [&fixed, &kept] {
        assert_eq!((d.nodes[1].rect.x, d.nodes[1].rect.y), (50.0, 40.0));
    }
    assert_eq!(kept.nodes[0].rect, grid_a);
    assert_ne!(fixed.nodes[0].rect, grid_a);
    // As in Go, the resolver pushes it left, clear of the fixed node.
    assert!(fixed.nodes[0].rect.right() + 16.0 <= 50.0 + 1e-9);
    assert_eq!(fixed.nodes[0].rect.y, grid_a.y);
}

fn placed_single(n: Node) -> Node {
    let mut d = Diagram {
        layout: "auto".into(),
        nodes: vec![n],
        ..Diagram::default()
    };
    let issues = place(&mut d);
    assert!(issues.is_empty(), "{issues:?}");
    d.nodes.remove(0)
}

fn illustrated(kind: &str, label: &str, subtitle: &str, extra: &[(&str, &str)]) -> Node {
    let mut props = vec![
        ("icon", "server"),
        ("iconPos", "top"),
        ("illustrated", "true"),
    ];
    props.extend_from_slice(extra);
    let mut n = node(kind, "card", label, &props);
    n.subtitle = subtitle.to_string();
    n
}

/// Checks the illustrated geometry contract and returns the content layout.
fn assert_illustrated_card(n: &Node) -> ContentLayout {
    let cl = content_layout(n);
    let r = n.rect;
    assert_eq!(cl.icon_size, 88.0);
    assert!(r.w >= 144.0, "card width {}", r.w);
    // Icon centered horizontally on the card, inside the writable region.
    assert!((cl.icon_x + 44.0 - r.w / 2.0).abs() < 0.5, "{cl:?} {r:?}");
    assert!(cl.icon_y >= cl.writable_y - 1e-9);
    let icon_bottom = cl.icon_y + 88.0;
    let fs = cl.font_size;
    // 10px between the icon and the label's cap height.
    let text_top = if cl.title_lines > 0 {
        cl.title_start_y - fs * 0.75
    } else {
        cl.subtitle_y - cl.subtitle_size * 0.75
    };
    assert!((text_top - icon_bottom - 10.0).abs() < 1e-9, "{cl:?}");
    // Balanced vertical padding around the icon + text group.
    let text_bottom = if cl.has_subtitle {
        assert!(cl.subtitle_y > cl.title_start_y);
        cl.subtitle_y + cl.subtitle_size * 0.25
    } else {
        cl.title_start_y + (cl.title_lines - 1) as f64 * cl.title_line_h + fs * 0.25
    };
    let top_pad = cl.icon_y - cl.writable_y;
    let bottom_pad = cl.writable_y + cl.writable_h - text_bottom;
    assert!(
        (top_pad - bottom_pad).abs() < 1e-6,
        "{top_pad} vs {bottom_pad}"
    );
    assert!(top_pad >= 12.0 - 1e-6, "{top_pad}");
    assert_eq!(text_overflow(n), (0.0, 0.0));
    cl
}

#[test]
fn illustrated_box_reserves_large_top_icon() {
    let n = placed_single(illustrated("box", "API", "", &[]));
    let cl = assert_illustrated_card(&n);
    assert_eq!(n.rect.w, 144.0);
    assert!(!cl.inline_icon);
    assert!(n.rect.h >= 88.0 + 10.0 + 24.0);
}

#[test]
fn illustrated_card_with_subtitle_and_wide_label() {
    let n = placed_single(illustrated(
        "box",
        "Payment Orchestration Service",
        "handles retries and refunds",
        &[],
    ));
    assert_illustrated_card(&n);
    let width = text_width("Payment Orchestration Service", 14.0, false);
    assert!(n.rect.w > 144.0 && n.rect.w >= width, "{:?}", n.rect);
}

#[test]
fn illustrated_actor_and_multiline_label() {
    let n = placed_single(illustrated("actor", "Customer\nSupport", "", &[]));
    let cl = assert_illustrated_card(&n);
    assert_eq!(cl.title_lines, 2);
    let n = placed_single(illustrated("person", "", "Ops on call", &[]));
    assert_illustrated_card(&n);
}

#[test]
fn illustrated_card_honors_minimum_width_over_explicit_size() {
    let n = placed_single(illustrated("box", "DB", "", &[("w", "100"), ("h", "200")]));
    assert_illustrated_card(&n);
    assert_eq!((n.rect.w, n.rect.h), (144.0, 200.0));
    let n = placed_single(illustrated("box", "DB", "", &[("w", "200"), ("h", "200")]));
    assert_illustrated_card(&n);
    assert_eq!((n.rect.w, n.rect.h), (200.0, 200.0));
}

#[test]
fn illustrated_card_keeps_exact_geometry_in_hybrid_layout() {
    let mut d = Diagram {
        layout: "hybrid".into(),
        nodes: vec![illustrated("box", "Edge", "", &[("x", "37"), ("y", "53")])],
        ..Diagram::default()
    };
    assert!(place(&mut d).is_empty());
    let n = &d.nodes[0];
    assert_eq!((n.rect.x, n.rect.y), (37.0, 53.0));
    assert_illustrated_card(n);
}

#[test]
fn illustrated_prop_is_ignored_outside_its_contract() {
    let plain = |kind: &str, props: &[(&str, &str)]| {
        let mut with = props.to_vec();
        with.push(("illustrated", "true"));
        let a = placed_single(node(kind, "card", "Label", props));
        let b = placed_single(node(kind, "card", "Label", &with));
        assert_eq!(a.rect, b.rect, "{kind} {props:?}");
        assert_eq!(content_layout(&a), content_layout(&b), "{kind} {props:?}");
        assert_eq!(content_layout(&b).icon_size, 20.0);
    };
    plain("cylinder", &[("icon", "database"), ("iconPos", "top")]);
    plain("box", &[("icon", "server"), ("iconPos", "top-left")]);
    plain("box", &[("iconPos", "top")]);
    plain("actor", &[("icon", "user"), ("iconPos", "bottom")]);
    let n = placed_single(node(
        "box",
        "card",
        "Label",
        &[
            ("icon", "server"),
            ("iconPos", "top"),
            ("illustrated", "false"),
        ],
    ));
    assert_eq!(content_layout(&n).icon_size, 20.0);
}
