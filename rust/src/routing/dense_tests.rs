//! Dense routing against the Go reference algorithm.
//!
//! `go_reference` is a direct port of Go `RouteEdges` followed by the
//! `RerouteCollidingEdges` passes of `pipeline.Build`: it recomputes every
//! lane on every attempt and has no work cap. The cached Rust reroute must
//! produce the same geometry, and any cap it hits must be reported.

use super::*;

fn node(id: &str, x: f64, y: f64) -> Node {
    Node {
        id: id.into(),
        kind: "box".into(),
        label: id.into(),
        rect: Rect {
            x,
            y,
            w: 110.0,
            h: 56.0,
        },
        row: -1,
        ..Default::default()
    }
}

fn edge(from: &str, to: &str, line: usize) -> Edge {
    Edge {
        from: from.into(),
        to: to.into(),
        line,
        ..Default::default()
    }
}

/// Small deterministic generator so the cases need no `rand` dependency.
struct Lcg(u64);

impl Lcg {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) % n as u64) as usize
    }
}

/// A `side`×`side` grid where every node sends `per_node` connectors to
/// random grid nodes, followed by a small cluster to the right whose
/// connectors come last in source order. The grid cannot be untangled, so it
/// spends reroute work before the cluster's turn, which is when the former
/// attempt cap left fixable crossings in place.
fn dense_with_tail(side: usize, per_node: usize, tail: usize, seed: u64) -> Diagram {
    let mut rng = Lcg(seed);
    let mut nodes = Vec::new();
    for i in 0..side * side {
        let (c, r) = (i % side, i / side);
        nodes.push(node(&format!("n{i}"), c as f64 * 170.0, r as f64 * 120.0));
    }
    let tail_x = (side + 1) as f64 * 170.0;
    for i in 0..tail {
        let (c, r) = (i % 3, i / 3);
        nodes.push(node(
            &format!("t{i}"),
            tail_x + c as f64 * 170.0,
            r as f64 * 120.0,
        ));
    }
    let mut edges = Vec::new();
    let grid = side * side;
    for i in 0..grid {
        for _ in 0..per_node {
            let j = rng.below(grid);
            if j != i {
                edges.push(edge(&format!("n{i}"), &format!("n{j}"), edges.len() + 2));
            }
        }
    }
    for _ in 0..tail * 2 {
        let (a, b) = (rng.below(tail), rng.below(tail));
        if a != b {
            edges.push(edge(&format!("t{a}"), &format!("t{b}"), edges.len() + 2));
        }
    }
    Diagram {
        gap: 32.0,
        padding: 24.0,
        nodes,
        edges,
        ..Default::default()
    }
}

/// Lane attempts and successful reroutes the reference made, in order.
#[derive(Default)]
struct Trace {
    attempts: usize,
    late_fixes: usize,
}

/// The former Rust cap on lane attempts, kept to prove the regression case.
const FORMER_ATTEMPT_CAP: usize = 6_000;

/// Go `RouteEdges` + up to eight `RerouteCollidingEdges` passes, uncapped.
fn go_reference(d: &Diagram) -> (Vec<Vec<Point>>, Trace) {
    let mut r = Router::new(
        d,
        Limits {
            search: u64::MAX,
            reroute: u64::MAX,
        },
    );
    r.route_all();
    let mut trace = Trace::default();
    for _ in 0..REROUTE_PASSES {
        let collisions = r.edge_collisions();
        let mut seen = vec![false; r.routed.len()];
        let mut fixed = 0;
        for c in collisions {
            if seen[c.route] {
                continue;
            }
            seen[c.route] = true;
            if go_reroute_edge(&mut r, c.route, &mut trace) {
                fixed += 1;
            }
        }
        if fixed == 0 {
            break;
        }
    }
    let mut points = vec![Vec::new(); d.edges.len()];
    for re in &r.routed {
        points[re.edge] = re.points.clone();
    }
    (points, trace)
}

/// Go `rerouteEdge`: every attempt recomputes the lane from scratch.
fn go_reroute_edge(r: &mut Router, ri: usize, trace: &mut Trace) -> bool {
    let gap = r.gap();
    let (a, b, fs, ts) = {
        let re = &r.routed[ri];
        (re.from, re.to, re.from_side, re.to_side)
    };
    let p = &r.routed[ri].points;
    let (start, end) = (p[0], p[p.len() - 1]);
    let obstacles = r.obstacles(a, b);
    for lane in 0..REROUTE_LANES {
        trace.attempts += 1;
        let pts = r.route_with_lane(start, end, &obstacles, gap, lane as f64 * gap * 0.5, fs, ts);
        let pts = collapse_jogs(&pts, JOG_TOLERANCE);
        if obstacles
            .iter()
            .any(|o| path_hits_rect(&pts, *o, ROUTE_BORDER_CLEARANCE))
        {
            continue;
        }
        let conflicts = r
            .routed
            .iter()
            .enumerate()
            .any(|(j, other)| j != ri && paths_cross(&pts, &other.points));
        if !conflicts {
            r.routed[ri].points = pts;
            if trace.attempts > FORMER_ATTEMPT_CAP {
                trace.late_fixes += 1;
            }
            return true;
        }
    }
    false
}

fn codes(issues: &[Issue]) -> Vec<&str> {
    issues.iter().map(|i| i.code.as_str()).collect()
}

#[test]
fn dense_routing_matches_uncapped_go_reference() {
    let base = dense_with_tail(7, 3, 6, 3);
    let (expected, trace) = go_reference(&base);
    // The case only guards the regression if Go fixes a connector after the
    // point where the former attempt cap stopped Rust.
    assert!(trace.attempts > FORMER_ATTEMPT_CAP, "{}", trace.attempts);
    assert!(
        trace.late_fixes > 0,
        "no reroute succeeded after the old cap"
    );

    let mut d = base.clone();
    let issues = route(&mut d);
    assert!(
        !codes(&issues).contains(&CODE_ROUTING_BUDGET),
        "default limits must cover this case: {issues:?}"
    );
    for (i, e) in d.edges.iter().enumerate() {
        assert_eq!(e.points, expected[i], "edge {i} {} -> {}", e.from, e.to);
    }
}

#[test]
fn dense_routing_is_deterministic_and_reports_crossings() {
    let base = dense_with_tail(5, 3, 6, 23);
    let (mut a, mut b) = (base.clone(), base);
    let ia = route(&mut a);
    let ib = route(&mut b);
    assert_eq!(a, b);
    assert_eq!(ia, ib);
    // A grid this tangled cannot be routed cleanly; the leftovers must be
    // reported, never silently dropped.
    let crossings = ia
        .iter()
        .filter(|i| i.code == CODE_EDGE_COLLISION && i.warning)
        .count();
    assert!(crossings > 0);
    assert!(a.edges.iter().all(|e| e.points.len() >= 2));
}

#[test]
fn exhausted_reroute_budget_is_reported() {
    let base = dense_with_tail(4, 3, 6, 5);
    let tiny = Limits {
        search: SEARCH_BUDGET,
        reroute: LANE_CANDIDATES * 40,
    };
    let mut d = base.clone();
    let issues = route_with_limits(&mut d, tiny);
    let budget: Vec<_> = issues
        .iter()
        .filter(|i| i.code == CODE_ROUTING_BUDGET)
        .collect();
    assert_eq!(budget.len(), 1, "{issues:?}");
    let issue = budget[0];
    assert!(issue.warning);
    assert!(
        issue.message.contains("not fully rerouted"),
        "{}",
        issue.message
    );
    assert!(!issue.nodes.is_empty());
    assert!(issue.line > 0);
    // Capped routes still connect their endpoints, and the result is stable.
    assert!(d.edges.iter().all(|e| e.points.len() >= 2));
    let mut again = base.clone();
    assert_eq!(route_with_limits(&mut again, tiny), issues);
    assert_eq!(again, d);

    let mut full = base;
    assert!(!codes(&route(&mut full)).contains(&CODE_ROUTING_BUDGET));
}

#[test]
fn exhausted_search_budget_is_reported() {
    // The target sits in a ring open at the bottom, inside an outer ring
    // open at the top. Reaching it takes more bends than any heuristic
    // candidate has, so only the fallback search avoids crossing a node.
    let rect = |id: &str, x: f64, y: f64, w: f64, h: f64| Node {
        rect: Rect { x, y, w, h },
        ..node(id, 0.0, 0.0)
    };
    let nodes = vec![
        rect("a", -400.0, -300.0, 80.0, 40.0),
        rect("b", 100.0, 140.0, 80.0, 40.0),
        rect("w1", 0.0, 0.0, 280.0, 60.0),
        rect("w2", 0.0, 60.0, 60.0, 200.0),
        rect("w3", 220.0, 60.0, 60.0, 200.0),
        rect("o1", -140.0, -140.0, 200.0, 40.0),
        rect("o2", 140.0, -140.0, 280.0, 40.0),
        rect("o3", -140.0, -100.0, 40.0, 540.0),
        rect("o4", 380.0, -100.0, 40.0, 540.0),
        rect("o5", -100.0, 400.0, 480.0, 40.0),
    ];
    let mut e = edge("a", "b", 7);
    e.props.insert("toSide".into(), "bottom".into());
    let base = Diagram {
        gap: 32.0,
        padding: 24.0,
        nodes,
        edges: vec![e],
        ..Default::default()
    };
    let mut full = base.clone();
    let issues = route(&mut full);
    assert!(issues.is_empty(), "{issues:?}");

    let mut d = base;
    let issues = route_with_limits(
        &mut d,
        Limits {
            search: 0,
            reroute: REROUTE_BUDGET,
        },
    );
    let issue = issues
        .iter()
        .find(|i| i.code == CODE_ROUTING_BUDGET)
        .unwrap_or_else(|| panic!("{issues:?}"));
    assert!(issue.warning);
    assert!(
        issue.message.contains("obstacle search"),
        "{}",
        issue.message
    );
    // Without the search the connector crosses the ring, which stays visible.
    assert!(
        issues
            .iter()
            .any(|i| i.code == CODE_EDGE_COLLISION && !i.warning),
        "{issues:?}"
    );
    assert!(d.edges[0].points.len() >= 2);
}
