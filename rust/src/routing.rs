//! Connector routing and edge label placement, ported from the Go engine
//! (`internal/layout/route*.go`, `internal/layout/edge_collision.go`,
//! `internal/geom/anchor.go`, `internal/geom/edge_label.go` and
//! `internal/composition/labels.go`).
//!
//! `route` fills every edge's `points` from source border to target border and
//! its `label_rect` when it carries a label. Routes are orthogonal, prefer the
//! sides implied by node positions, honour explicit `fromSide`/`toSide`, detour
//! around obstacles and fan sibling ports out along straight sides. Whatever
//! cannot be avoided is reported as an `Issue` instead of being hidden.
//!
//! Behaviour is deterministic: every choice breaks ties by score, bend count
//! and then coordinates, and no hash map iteration order leaks into results.
//! The fallback grid search is bounded per edge and per diagram.

use crate::layout::{Weight, text_width, text_width_weight};
use crate::model::{Diagram, Edge, Issue, Node, Point, Rect};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BinaryHeap};

/// Longest staircase residue (px) collapsed after routing.
const JOG_TOLERANCE: f64 = 8.0;
const MIN_INTERIOR_SEGMENT: f64 = 16.0;
/// Validation reports a connector closer than this to a foreign node.
const ROUTE_BORDER_CLEARANCE: f64 = 8.0;
/// Outweighs every aesthetic penalty a clean route can collect.
const NODE_CROSSING_PENALTY: f64 = 10_000_000.0;
/// Keeps distributed rectangular ports away from rounded corners.
const SLIDING_PORT_INSET: f64 = 12.0;
/// How far the arrowhead extends from the stroke end to the target border.
const ARROW_HEAD_DEPTH: f64 = 9.0;
/// Bounds the fallback search grid of one edge on very large diagrams.
const MAX_SEARCH_GRID_POINTS: usize = 250_000;
/// Bounds the total fallback search work of one `route` call.
const SEARCH_BUDGET: u64 = 40_000_000;
/// Collision-driven reroute passes, as in the Go pipeline.
const REROUTE_PASSES: usize = 8;
const REROUTE_LANES: usize = 48;
/// Bounds the lane candidates the reroute passes of one `route` call may
/// compute, in units of candidate paths scored against one obstacle (or one
/// candidate path when there are no obstacles). A lane is computed once per
/// edge and then reused, so this caps work rather than attempts. The densest
/// stress case compared with the uncapped Go engine (144 nodes, ~430
/// connectors) needs ~192M units and about one second natively; larger inputs
/// stop here and report `routing_budget_exhausted`.
const REROUTE_BUDGET: u64 = 200_000_000;
/// Candidate paths `route_with_lane` scores per lane, used to cost a lane.
const LANE_CANDIDATES: u64 = 62;

const CODE_ROUTING_BUDGET: &str = "routing_budget_exhausted";

const EDGE_LABEL_PAD_X: f64 = 6.0;
const EDGE_LABEL_PAD_Y: f64 = 2.0;
const EDGE_LABEL_LINE_MULT: f64 = 1.2;
/// Minimum visible connector on each side of a label.
const EDGE_LABEL_CLEAR_RUN: f64 = 18.0;
/// Minimum pill-to-node/chrome gap.
const EDGE_LABEL_OBSTACLE_CLEARANCE: f64 = 6.0;
const EDGE_LABEL_FONT_SIZE: f64 = 11.0;

// Canvas chrome geometry (theme.go), needed to keep labels off the title.
const TITLE_SIZE: f64 = 28.0;
const SUBTITLE_SIZE: f64 = 14.0;
const LANE_LABEL_SIZE: f64 = 10.0;
const CANVAS_TEXT_INSET: f64 = 32.0;
const CANVAS_PADDING_EXTRA: f64 = 20.0;
const HEADER_TITLE_BASELINE: f64 = 36.0;
const HEADER_SUBTITLE_BASELINE: f64 = 64.0;
const HEADER_TITLE_ONLY_HEIGHT: f64 = 84.0;
const HEADER_FULL_HEIGHT: f64 = 108.0;

const CODE_EDGE_COLLISION: &str = "edge_collision";
const CODE_EDGE_LABEL_OVERLAP: &str = "edge_label_overlap";
const CODE_EDGE_LABEL_CHROME: &str = "edge_label_chrome_overlap";

pub use crate::model::Side;

impl Side {
    /// Parses an edge `fromSide`/`toSide` value. `auto` and unknown values
    /// mean automatic placement.
    pub fn parse(value: &str) -> Option<Side> {
        match value.trim().to_ascii_lowercase().as_str() {
            "top" => Some(Side::Top),
            "right" => Some(Side::Right),
            "bottom" => Some(Side::Bottom),
            "left" => Some(Side::Left),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Side::Top => "top",
            Side::Right => "right",
            Side::Bottom => "bottom",
            Side::Left => "left",
        }
    }

    fn is_horizontal(self) -> bool {
        matches!(self, Side::Left | Side::Right)
    }
}

/// Routes every edge of `d` and places its label. Returns routing findings:
/// `edge_collision` for connectors that still cross a node (error) or another
/// connector (warning), label overlap warnings, and a
/// `routing_budget_exhausted` warning when a work cap stopped the search
/// before it was complete.
pub fn route(d: &mut Diagram) -> Vec<Issue> {
    route_with_limits(d, Limits::default())
}

/// Work caps of one `route` call. Tests lower them to exercise exhaustion.
#[derive(Debug, Clone, Copy)]
struct Limits {
    search: u64,
    reroute: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            search: SEARCH_BUDGET,
            reroute: REROUTE_BUDGET,
        }
    }
}

fn route_with_limits(d: &mut Diagram, limits: Limits) -> Vec<Issue> {
    let (results, issues) = {
        let mut router = Router::new(d, limits);
        router.route_all();
        for _ in 0..REROUTE_PASSES {
            if router.reroute_colliding() == 0 {
                break;
            }
        }
        let mut issues = router.collision_issues();
        issues.extend(router.budget_issue());
        let labels = router.place_labels(&mut issues);
        let results: Vec<_> = router
            .routed
            .into_iter()
            .zip(labels)
            .map(|(re, label)| (re.edge, re.points, label, [re.from_side, re.to_side]))
            .collect();
        (results, issues)
    };
    for e in d.edges.iter_mut() {
        e.points.clear();
        e.label_rect = None;
        e.sides = None;
    }
    for (index, points, label, sides) in results {
        let edge = &mut d.edges[index];
        edge.points = points;
        edge.label_rect = label;
        edge.sides = Some(sides);
    }
    issues
}

#[derive(Debug, Clone)]
struct Routed {
    edge: usize,
    from: usize,
    to: usize,
    from_side: Side,
    to_side: Side,
    key: String,
    points: Vec<Point>,
}

/// One reroute lane of one edge. Lanes depend only on the edge endpoints and
/// the fixed node obstacles, so they are computed once and reused by later
/// passes.
#[derive(Debug, Clone)]
struct Lane {
    points: Vec<Point>,
    hits_node: bool,
    /// The route that crossed this lane when it was last checked, with that
    /// route's change stamp. While the stamp is unchanged the lane still
    /// conflicts and needs no new check.
    blocker: Option<(usize, u64)>,
}

#[derive(Debug, Default)]
struct LaneCache {
    start: Point,
    end: Point,
    lanes: Vec<Lane>,
}

struct Router<'a> {
    d: &'a Diagram,
    nodes: &'a [Node],
    by_id: BTreeMap<&'a str, usize>,
    routed: Vec<Routed>,
    sketch: bool,
    budget: u64,
    /// Set when the fallback search stopped on `budget`.
    search_capped: bool,
    reroute_budget: u64,
    lane_cache: Vec<LaneCache>,
    /// Per route: the stamp of its last reroute (0 = never changed).
    route_stamp: Vec<u64>,
    stamp: u64,
    /// Routes whose reroute stopped on `reroute_budget`.
    reroute_capped: Vec<bool>,
}

impl<'a> Router<'a> {
    fn new(d: &'a Diagram, limits: Limits) -> Self {
        let mut by_id = BTreeMap::new();
        for (i, n) in d.nodes.iter().enumerate() {
            // The Go index keeps the last node for a duplicate ID.
            by_id.insert(n.id.as_str(), i);
        }
        let sketch = d
            .props
            .get("style")
            .is_some_and(|s| s.eq_ignore_ascii_case("sketch"));
        Router {
            d,
            nodes: &d.nodes,
            by_id,
            routed: Vec::with_capacity(d.edges.len()),
            sketch,
            budget: limits.search,
            search_capped: false,
            reroute_budget: limits.reroute,
            lane_cache: Vec::new(),
            route_stamp: Vec::new(),
            stamp: 0,
            reroute_capped: Vec::new(),
        }
    }

    fn gap(&self) -> f64 {
        if self.d.gap > 0.0 { self.d.gap } else { 32.0 }
    }

    fn route_pad(&self) -> f64 {
        (self.gap() * 0.75).max(12.0)
    }

    fn obstacles(&self, a: usize, b: usize) -> Vec<Rect> {
        let (ia, ib) = (&self.nodes[a].id, &self.nodes[b].id);
        self.nodes
            .iter()
            .filter(|n| &n.id != ia && &n.id != ib && !is_container(&n.kind))
            .map(|n| n.rect)
            .collect()
    }

    fn route_all(&mut self) {
        let pad = self.route_pad();
        let (d, nodes) = (self.d, self.nodes);
        for (i, e) in d.edges.iter().enumerate() {
            let (Some(&a), Some(&b)) = (
                self.by_id.get(e.from.as_str()),
                self.by_id.get(e.to.as_str()),
            ) else {
                continue;
            };
            let obstacles = self.obstacles(a, b);
            let explicit_from = edge_side(e, "fromSide");
            let explicit_to = edge_side(e, "toSide");
            let (fs, ts, mut pts) = self.choose_route(
                explicit_from,
                explicit_to,
                &nodes[a],
                &nodes[b],
                &obstacles,
                pad,
            );
            pts = collapse_jogs(&pts, JOG_TOLERANCE);
            if self.sketch && pts.len() >= 3 {
                let (start, end) = edge_anchors(&nodes[a], &nodes[b], fs, ts);
                pts = simplify_path(&smooth_path(&pts, 8));
                let last = pts.len() - 1;
                pts[0] = start;
                pts[last] = end;
            }
            self.routed.push(Routed {
                edge: i,
                from: a,
                to: b,
                from_side: fs,
                to_side: ts,
                key: format!("{}-{}-{}", e.from, e.to, i),
                points: pts,
            });
        }
        self.fan_out_shared_ports(pad);
    }

    fn choose_route(
        &mut self,
        explicit_from: Option<Side>,
        explicit_to: Option<Side>,
        a: &Node,
        b: &Node,
        obstacles: &[Rect],
        pad: f64,
    ) -> (Side, Side, Vec<Point>) {
        let (ideal_from, ideal_to) = best_sides(a, b);
        let mut best: Option<(Side, Side, Vec<Point>)> = None;
        let mut best_score = f64::INFINITY;
        for (fs, ts) in route_side_pairs(explicit_from, explicit_to, ideal_from, ideal_to) {
            let (start, end) = edge_anchors(a, b, fs, ts);
            let path = self.route_with_lane(start, end, obstacles, pad, 0.0, fs, ts);
            let mut score = score_path(&path, obstacles, start, end, pad, fs, ts);
            if fs != ideal_from {
                score += 240.0;
            }
            if ts != ideal_to {
                score += 240.0;
            }
            for routed in &self.routed {
                if paths_cross(&path, &routed.points) {
                    score += 20_000.0;
                }
            }
            score += self.endpoint_separation_penalty(start, fs, a, false);
            score += self.endpoint_separation_penalty(end, ts, b, true);
            let better = match &best {
                None => true,
                Some((_, _, bp)) => better_path(score, &path, best_score, bp),
            };
            if better {
                best = Some((fs, ts, path));
                best_score = score;
            }
        }
        best.expect("at least one side pair")
    }

    fn endpoint_separation_penalty(
        &self,
        point: Point,
        side: Side,
        node: &Node,
        target: bool,
    ) -> f64 {
        let multiplier = if supports_sliding_ports(&node.kind) {
            8.0
        } else {
            // Curved/tapered sides only touch the bbox at their midpoint, so
            // make an adjacent side decisively cheaper than a stacked endpoint.
            5000.0
        };
        let mut penalty = 0.0;
        for routed in &self.routed {
            let (n, s) = if target {
                (routed.to, routed.to_side)
            } else {
                (routed.from, routed.from_side)
            };
            if self.nodes[n].id != node.id || s != side || routed.points.is_empty() {
                continue;
            }
            let other = if target {
                routed.points[routed.points.len() - 1]
            } else {
                routed.points[0]
            };
            let distance = (point.x - other.x).hypot(point.y - other.y);
            if distance < 14.0 {
                penalty += (14.0 - distance) * multiplier;
            }
        }
        penalty
    }

    /// Distributes sibling endpoints over the straight usable span of a node
    /// side, sorted by counterpart position so sibling connectors never cross.
    fn fan_out_shared_ports(&mut self, pad: f64) {
        // (target, node, side) -> uses
        let mut groups: BTreeMap<(bool, usize, Side), Vec<PortUse>> = BTreeMap::new();
        for (i, re) in self.routed.iter().enumerate() {
            let (from, to) = (&self.nodes[re.from], &self.nodes[re.to]);
            if supports_sliding_ports(&from.kind) {
                groups
                    .entry((false, re.from, re.from_side))
                    .or_default()
                    .push(PortUse {
                        route: i,
                        target: false,
                        node: re.from,
                        counterpart: re.to,
                        side: re.from_side,
                    });
            }
            if supports_sliding_ports(&to.kind) {
                groups
                    .entry((true, re.to, re.to_side))
                    .or_default()
                    .push(PortUse {
                        route: i,
                        target: true,
                        node: re.to,
                        counterpart: re.from,
                        side: re.to_side,
                    });
            }
        }
        let n = self.routed.len();
        let mut starts = vec![Point::default(); n];
        let mut ends = vec![Point::default(); n];
        let mut changed = vec![false; n];
        for (i, re) in self.routed.iter().enumerate() {
            if re.points.len() >= 2 {
                starts[i] = re.points[0];
                ends[i] = re.points[re.points.len() - 1];
            }
        }
        for uses in groups.values_mut() {
            if uses.len() < 2 {
                continue;
            }
            let nodes = self.nodes;
            let routed = &self.routed;
            uses.sort_by(|x, y| {
                let (cx, cy) = (&nodes[x.counterpart].rect, &nodes[y.counterpart].rect);
                let (ox, oy, px, py) = if x.side.is_horizontal() {
                    (cx.cy(), cy.cy(), cx.cx(), cy.cx())
                } else {
                    (cx.cx(), cy.cx(), cx.cy(), cy.cy())
                };
                ox.total_cmp(&oy)
                    .then(px.total_cmp(&py))
                    .then_with(|| routed[x.route].key.cmp(&routed[y.route].key))
            });
            let node = &self.nodes[uses[0].node];
            let (lo, hi) = usable_side_span(node, uses[0].side);
            let count = uses.len();
            for (k, u) in uses.iter().enumerate() {
                let along = lo + (hi - lo) * k as f64 / (count - 1) as f64;
                let p = sliding_anchor(node, u.side, along).0;
                if u.target {
                    ends[u.route] = p;
                } else {
                    starts[u.route] = p;
                }
                changed[u.route] = true;
            }
        }
        for i in 0..n {
            if !changed[i] {
                continue;
            }
            let (a, b, fs, ts) = {
                let re = &self.routed[i];
                (re.from, re.to, re.from_side, re.to_side)
            };
            let obstacles = self.obstacles(a, b);
            let mut pts = self.route_with_lane(starts[i], ends[i], &obstacles, pad, 0.0, fs, ts);
            pts = collapse_jogs(&pts, JOG_TOLERANCE);
            if self.sketch && pts.len() >= 3 {
                pts = simplify_path(&smooth_path(&pts, 8));
                let last = pts.len() - 1;
                pts[0] = starts[i];
                pts[last] = ends[i];
            }
            self.routed[i].points = pts;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn route_with_lane(
        &mut self,
        start: Point,
        end: Point,
        obstacles: &[Rect],
        pad: f64,
        lane_off: f64,
        from_side: Side,
        to_side: Side,
    ) -> Vec<Point> {
        // Keep enough straight shaft before a corner and arrowhead.
        let stub = (ARROW_HEAD_DEPTH + EDGE_LABEL_CLEAR_RUN).max(pad.min(36.0));
        let inner_start = anchor_stub(start, from_side, stub);
        let inner_end = anchor_stub(end, to_side, stub);
        let mut candidates: Vec<Vec<Point>> = Vec::with_capacity(64);
        if lane_off == 0.0 && direct_route_compatible(start, end, from_side, to_side) {
            candidates.push(vec![start, end]);
        }
        let mut inner: Vec<Vec<Point>> = vec![
            elbow_hv(inner_start, inner_end),
            elbow_vh(inner_start, inner_end),
        ];
        for i in 0..10 {
            let off = pad + lane_off + pad * i as f64;
            inner.push(corridor_route(inner_start, inner_end, off, true));
            inner.push(corridor_route(inner_start, inner_end, off, false));
        }
        for i in -16i32..=16 {
            if i == 0 {
                continue;
            }
            let off = pad * i as f64 + lane_off;
            inner.push(horizontal_bus(inner_start, inner_end, off));
        }
        // Detour above/below when siblings share a column between endpoints.
        for mult in [1.5, 2.5, 3.5, 4.5] {
            let off = pad * mult;
            inner.push(vec![
                inner_start,
                pt(inner_start.x, inner_start.y - off),
                pt(inner_end.x, inner_start.y - off),
                inner_end,
            ]);
            inner.push(vec![
                inner_start,
                pt(inner_start.x, inner_start.y + off),
                pt(inner_end.x, inner_start.y + off),
                inner_end,
            ]);
        }
        for c in inner {
            let mut full = Vec::with_capacity(c.len() + 2);
            full.push(start);
            full.extend(c);
            full.push(end);
            candidates.push(full);
        }
        let mut best_index = 0;
        let mut best_score = f64::INFINITY;
        for (i, c) in candidates.iter().enumerate() {
            let sc = score_path_until(
                c, obstacles, start, end, pad, from_side, to_side, best_score,
            );
            if better_path(sc, c, best_score, &candidates[best_index]) {
                best_score = sc;
                best_index = i;
            }
        }
        let mut best = candidates.swap_remove(best_index);
        if best_score >= NODE_CROSSING_PENALTY && lane_off == 0.0 {
            // Every few-bend candidate crosses a node: search for a longer way
            // around instead of returning a route validation must reject.
            let margin = (2.0 * ROUTE_BORDER_CLEARANCE).max(pad * 0.5);
            if let Some(found) = self.search_route(
                start,
                end,
                inner_start,
                inner_end,
                from_side,
                to_side,
                obstacles,
                margin,
                pad,
            ) {
                let sc = score_path(&found, obstacles, start, end, pad, from_side, to_side);
                if sc < best_score {
                    best = found;
                }
            }
        }
        snap_path_ends(best, start, end)
    }

    /// Orthogonal path search over a sparse Hanan grid of obstacle borders,
    /// keeping `ROUTE_BORDER_CLEARANCE` from every obstacle. Bends cost
    /// `bend_cost` and the route never doubles back on itself.
    #[allow(clippy::too_many_arguments)]
    fn search_route(
        &mut self,
        start: Point,
        end: Point,
        inner_start: Point,
        inner_end: Point,
        from_side: Side,
        to_side: Side,
        obstacles: &[Rect],
        margin: f64,
        bend_cost: f64,
    ) -> Option<Vec<Point>> {
        if self.budget == 0 {
            self.search_capped = true;
            return None;
        }
        let blocked: Vec<Rect> = obstacles
            .iter()
            .map(|r| pad_rect(*r, ROUTE_BORDER_CLEARANCE))
            .collect();
        if !axis_segment_clear(start, inner_start, &blocked)
            || !axis_segment_clear(inner_end, end, &blocked)
        {
            return None;
        }
        let mut xs = vec![inner_start.x, inner_end.x];
        let mut ys = vec![inner_start.y, inner_end.y];
        for r in obstacles {
            xs.push(r.x - margin);
            xs.push(r.right() + margin);
            ys.push(r.y - margin);
            ys.push(r.bottom() + margin);
        }
        let xs = with_midpoints(xs);
        let ys = with_midpoints(ys);
        if xs.len() * ys.len() > MAX_SEARCH_GRID_POINTS {
            return None;
        }
        let w = xs.len();
        let cells = xs.len() * ys.len();
        self.budget = self.budget.saturating_sub(cells as u64);
        let grid = SearchGrid::new(&xs, &ys, &blocked);
        let free = &grid.free;
        let si = xs.partition_point(|v| *v < inner_start.x);
        let sj = ys.partition_point(|v| *v < inner_start.y);
        let ei = xs.partition_point(|v| *v < inner_end.x);
        let ej = ys.partition_point(|v| *v < inner_end.y);
        let start_cell = sj * w + si;
        let end_cell = ej * w + ei;
        if start_cell >= cells || end_cell >= cells || !free[start_cell] || !free[end_cell] {
            return None;
        }

        // Headings: 0 +x, 1 -x, 2 +y, 3 -y.
        const STEPS: [(i64, i64); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
        let outward = side_heading(from_side);
        let inward = opposite(side_heading(to_side));
        let mut dist = vec![f64::INFINITY; cells * 4];
        let mut prev = vec![-1i64; cells * 4];
        let mut pq = BinaryHeap::new();
        let start_state = start_cell * 4 + outward;
        dist[start_state] = 0.0;
        pq.push(QueueItem {
            cost: 0.0,
            state: start_state,
        });
        let mut best: Option<usize> = None;
        let mut best_cost = f64::INFINITY;
        while let Some(item) = pq.pop() {
            if self.budget == 0 {
                self.search_capped = true;
                return None;
            }
            self.budget -= 1;
            if item.cost > dist[item.state] || item.cost >= best_cost {
                continue;
            }
            let (cell, heading) = (item.state / 4, item.state % 4);
            if cell == end_cell && heading != opposite(inward) {
                let mut total = item.cost;
                if heading != inward {
                    total += bend_cost;
                }
                if total < best_cost {
                    best = Some(item.state);
                    best_cost = total;
                }
                continue;
            }
            let (ci, cj) = ((cell % w) as i64, (cell / w) as i64);
            for (h, step) in STEPS.iter().enumerate() {
                if h == opposite(heading) {
                    continue;
                }
                let (ni, nj) = (ci + step.0, cj + step.1);
                if ni < 0 || nj < 0 || ni >= w as i64 || nj >= ys.len() as i64 {
                    continue;
                }
                let next = nj as usize * w + ni as usize;
                if !free[next] {
                    continue;
                }
                let a = pt(xs[ci as usize], ys[cj as usize]);
                let b = pt(xs[ni as usize], ys[nj as usize]);
                if !grid.step_clear(ci.min(ni) as usize, cj.min(nj) as usize, h < 2) {
                    continue;
                }
                let mut cost = item.cost + (b.x - a.x).abs() + (b.y - a.y).abs();
                if h != heading {
                    cost += bend_cost;
                }
                let state = next * 4 + h;
                if cost < dist[state] {
                    dist[state] = cost;
                    prev[state] = item.state as i64;
                    pq.push(QueueItem { cost, state });
                }
            }
        }
        let best = best?;
        let mut cells_path = Vec::new();
        let mut state = best as i64;
        while state >= 0 {
            let cell = state as usize / 4;
            cells_path.push(pt(xs[cell % w], ys[cell / w]));
            state = prev[state as usize];
        }
        let mut path = Vec::with_capacity(cells_path.len() + 2);
        path.push(start);
        path.extend(cells_path.into_iter().rev());
        path.push(end);
        Some(drop_collinear(&path))
    }

    fn edge_collisions(&self) -> Vec<Collision> {
        let mut out = Vec::new();
        for (ri, re) in self.routed.iter().enumerate() {
            let (fid, tid) = (&self.nodes[re.from].id, &self.nodes[re.to].id);
            for (ni, n) in self.nodes.iter().enumerate() {
                if &n.id == fid || &n.id == tid || is_container(&n.kind) {
                    continue;
                }
                if path_hits_rect(&re.points, n.rect, ROUTE_BORDER_CLEARANCE) {
                    out.push(Collision {
                        route: ri,
                        with: With::Node(ni),
                    });
                }
            }
        }
        for i in 0..self.routed.len() {
            for j in i + 1..self.routed.len() {
                if paths_cross(&self.routed[i].points, &self.routed[j].points) {
                    out.push(Collision {
                        route: i,
                        with: With::Route(j),
                    });
                }
            }
        }
        out
    }

    /// Reroutes edges that hit obstacles or other connectors over outer lanes.
    /// Returns the number of routes changed.
    ///
    /// Equivalent to Go `RerouteCollidingEdges`, which recomputes every lane
    /// on every attempt: here a lane is computed once per edge and a lane that
    /// failed is only rechecked after the route that blocked it has changed.
    fn reroute_colliding(&mut self) -> usize {
        let n = self.routed.len();
        if self.lane_cache.len() != n {
            self.lane_cache.resize_with(n, LaneCache::default);
            self.route_stamp.resize(n, 0);
            self.reroute_capped.resize(n, false);
        }
        let collisions = self.edge_collisions();
        let mut seen = vec![false; n];
        let mut fixed = 0;
        for c in collisions {
            if seen[c.route] {
                continue;
            }
            seen[c.route] = true;
            if self.reroute_edge(c.route) {
                fixed += 1;
            }
        }
        fixed
    }

    fn reroute_edge(&mut self, ri: usize) -> bool {
        let gap = self.gap();
        let (a, b, fs, ts) = {
            let re = &self.routed[ri];
            (re.from, re.to, re.from_side, re.to_side)
        };
        let (mut start, mut end) = edge_anchors(&self.nodes[a], &self.nodes[b], fs, ts);
        if self.routed[ri].points.len() >= 2 {
            let p = &self.routed[ri].points;
            start = p[0];
            end = p[p.len() - 1];
        }
        {
            let cache = &mut self.lane_cache[ri];
            if cache.start != start || cache.end != end {
                *cache = LaneCache {
                    start,
                    end,
                    lanes: Vec::new(),
                };
            }
        }
        let mut obstacles: Option<Vec<Rect>> = None;
        for lane in 0..REROUTE_LANES {
            if lane == self.lane_cache[ri].lanes.len() {
                let obstacles = obstacles.get_or_insert_with(|| self.obstacles(a, b));
                // Crowded diagrams retry hundreds of edges; the shared work
                // cap keeps them bounded and deterministic, and is reported.
                let cost = LANE_CANDIDATES * (obstacles.len() as u64).max(1);
                if self.reroute_budget < cost {
                    self.reroute_budget = 0;
                    self.reroute_capped[ri] = true;
                    return false;
                }
                self.reroute_budget -= cost;
                let pts = self.route_with_lane(
                    start,
                    end,
                    obstacles,
                    gap,
                    lane as f64 * gap * 0.5,
                    fs,
                    ts,
                );
                let pts = collapse_jogs(&pts, JOG_TOLERANCE);
                // Containers are not obstacles, so the obstacle list is the
                // node set Go `pathHitsNodes` checks.
                let hits_node = obstacles
                    .iter()
                    .any(|r| path_hits_rect(&pts, *r, ROUTE_BORDER_CLEARANCE));
                self.lane_cache[ri].lanes.push(Lane {
                    points: pts,
                    hits_node,
                    blocker: None,
                });
            }
            let candidate = &self.lane_cache[ri].lanes[lane];
            if candidate.hits_node {
                continue;
            }
            if let Some((j, stamp)) = candidate.blocker
                && self.route_stamp[j] == stamp
            {
                continue;
            }
            let pts = &candidate.points;
            let blocker = self
                .routed
                .iter()
                .enumerate()
                .find(|(j, other)| *j != ri && paths_cross(pts, &other.points))
                .map(|(j, _)| j);
            match blocker {
                Some(j) => {
                    self.lane_cache[ri].lanes[lane].blocker = Some((j, self.route_stamp[j]));
                }
                None => {
                    self.routed[ri].points = pts.clone();
                    self.stamp += 1;
                    self.route_stamp[ri] = self.stamp;
                    return true;
                }
            }
        }
        false
    }

    /// A warning naming the connectors a work cap left unfinished, so a
    /// capped result is never mistaken for the best route the engine knows.
    fn budget_issue(&self) -> Option<Issue> {
        let capped: Vec<&Routed> = self
            .routed
            .iter()
            .zip(&self.reroute_capped)
            .filter(|(_, c)| **c)
            .map(|(re, _)| re)
            .collect();
        if capped.is_empty() && !self.search_capped {
            return None;
        }
        let mut nodes: Vec<String> = Vec::new();
        for re in &capped {
            let e = &self.d.edges[re.edge];
            for id in [&e.from, &e.to] {
                if !nodes.contains(id) {
                    nodes.push(id.clone());
                }
            }
        }
        let mut parts = Vec::new();
        if !capped.is_empty() {
            let keys: Vec<&str> = capped.iter().take(5).map(|re| re.key.as_str()).collect();
            let more = capped.len().saturating_sub(keys.len());
            parts.push(format!(
                "{} connector{} not fully rerouted ({}{})",
                capped.len(),
                if capped.len() == 1 { " was" } else { "s were" },
                keys.join(", "),
                if more > 0 {
                    format!(", +{more} more")
                } else {
                    String::new()
                }
            ));
        }
        if self.search_capped {
            parts.push("the obstacle search stopped early".to_string());
        }
        Some(Issue {
            code: CODE_ROUTING_BUDGET.to_string(),
            message: format!(
                "routing work limit reached: {}; reported connector crossings may be avoidable",
                parts.join(" and ")
            ),
            fix: "Split the slide, remove connectors, or increase gap so fewer connectors compete for the same lanes.".into(),
            line: capped.first().map_or(0, |re| self.d.edges[re.edge].line),
            slide_index: 0,
            nodes,
            warning: true,
        })
    }

    fn collision_issues(&self) -> Vec<Issue> {
        let mut issues = Vec::new();
        for c in self.edge_collisions() {
            let re = &self.routed[c.route];
            let edge = &self.d.edges[re.edge];
            let mut nodes = vec![edge.from.clone(), edge.to.clone()];
            let (message, warning, fix) = match c.with {
                With::Node(ni) => {
                    let n = &self.nodes[ni];
                    nodes.push(n.id.clone());
                    (
                        format!("{} crosses {} (node_crossing)", re.key, n.id),
                        false,
                        format!(
                            "Set fromSide/toSide on edge {} -> {}, increase gap, or move {} so the connector routes around it.",
                            edge.from, edge.to, n.id
                        ),
                    )
                }
                With::Route(j) => {
                    let other = &self.routed[j];
                    let oe = &self.d.edges[other.edge];
                    for id in [&oe.from, &oe.to] {
                        if !nodes.contains(id) {
                            nodes.push(id.clone());
                        }
                    }
                    (
                        format!("{} crosses {} (edge_crossing)", re.key, other.key),
                        true,
                        "Set fromSide/toSide, increase gap, or reorder layers so the connectors do not cross.".to_string(),
                    )
                }
            };
            issues.push(Issue {
                code: CODE_EDGE_COLLISION.to_string(),
                message,
                fix,
                line: edge.line,
                slide_index: 0,
                nodes,
                warning,
            });
        }
        issues
    }

    /// Places labels once after routing, reserving earlier labels in source
    /// order. If no clear alternative exists the original position stays so
    /// the overlap is reported rather than moved onto a shape.
    fn place_labels(&self, issues: &mut Vec<Issue>) -> Vec<Option<Rect>> {
        let chrome = self.chrome_bounds();
        let mut reserved: Vec<LabelObstacle> = Vec::new();
        let mut out = Vec::with_capacity(self.routed.len());
        for re in &self.routed {
            let edge = &self.d.edges[re.edge];
            let lines = split_label_lines(&edge.label);
            if lines.is_empty() || re.points.len() < 2 {
                out.push(None);
                continue;
            }
            let (from, to) = (&self.nodes[re.from], &self.nodes[re.to]);
            let mut avoid = Vec::new();
            for n in self.nodes {
                if is_container(&n.kind) {
                    let b = container_label_bounds(n);
                    if b.w > 0.0 {
                        avoid.push(LabelObstacle {
                            id: format!("{}:title", n.id),
                            chrome: true,
                            bounds: b,
                        });
                    }
                    continue;
                }
                if n.id != from.id && n.id != to.id {
                    avoid.push(LabelObstacle {
                        id: n.id.clone(),
                        chrome: false,
                        bounds: n.rect,
                    });
                }
            }
            if let Some(b) = chrome {
                avoid.push(LabelObstacle {
                    id: "diagram:title".into(),
                    chrome: true,
                    bounds: b,
                });
            }
            let pts = simplify_path(&re.points);
            let mut layout = layout_edge_label(&pts, &lines, from.rect, to.rect, &avoid);
            let mut bounds = layout.rect;
            if reserved.iter().any(|other| {
                label_rect_too_close(bounds, other.bounds, EDGE_LABEL_OBSTACLE_CLEARANCE)
            }) {
                avoid.extend(reserved.iter().cloned());
                let alt = layout_edge_label(&pts, &lines, from.rect, to.rect, &avoid);
                if alt.blocked.is_empty() {
                    layout = alt;
                    bounds = layout.rect;
                }
            }
            // The six-pixel margin guides placement. Two labels only collide
            // when their visible rectangles actually intersect.
            for other in &reserved {
                if label_rect_too_close(bounds, other.bounds, 0.) {
                    let target = other.id.strip_prefix("label:").unwrap_or(&other.id);
                    issues.push(Issue {
                        code: CODE_EDGE_LABEL_OVERLAP.into(),
                        message: format!("label {:?} on {} overlaps another edge label ({})",edge.label,re.key,target),
                        fix: "Route one edge with different fromSide/toSide anchors, increase gap, or shorten/remove one label, then re-run advise.".into(),
                        line:edge.line,
                        nodes:vec![edge.from.clone(),edge.to.clone()],
                        warning:true,
                        ..Issue::default()
                    });
                }
            }
            for b in &layout.blocked {
                let (code, what) = if b.chrome {
                    (CODE_EDGE_LABEL_CHROME, "chrome")
                } else {
                    (CODE_EDGE_COLLISION, "node")
                };
                issues.push(Issue {
                    code:code.into(),
                    message:format!("edge label {:?} on {}→{} cannot keep {:.0}px clearance from {what} {:?}",edge.label.trim(),edge.from,edge.to,EDGE_LABEL_OBSTACLE_CLEARANCE,b.id),
                    fix:"Increase gap, shorten the label, or move an endpoint so the pill has a clear path segment.".into(),
                    line:edge.line,
                    nodes:vec![edge.from.clone(),edge.to.clone(),b.id.clone()],
                    warning:true,
                    ..Issue::default()
                });
            }
            reserved.push(LabelObstacle {
                id: format!("label:{}", re.key),
                chrome: false,
                bounds,
            });
            out.push(Some(bounds));
        }
        out
    }

    /// Export viewport (composition.Bounds) after routing.
    fn canvas_bounds(&self) -> (f64, f64, f64, f64) {
        let (mut min_x, mut min_y, mut max_x, mut max_y) = (1e9f64, 1e9f64, -1e9f64, -1e9f64);
        let mut expand = |x: f64, y: f64| {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        };
        for n in self.nodes {
            expand(n.rect.x, n.rect.y);
            expand(n.rect.right(), n.rect.bottom());
        }
        for re in &self.routed {
            for p in &re.points {
                expand(p.x, p.y);
            }
        }
        if min_x > 1e8 {
            return (0.0, 0.0, 800.0, 600.0);
        }
        let d = self.d;
        let pad = d.padding.max(16.0) + CANVAS_PADDING_EXTRA;
        min_x -= pad;
        max_x += pad;
        max_y += pad;
        let header = if !d.subtitle.is_empty() {
            HEADER_FULL_HEIGHT
        } else if !d.title.is_empty() {
            HEADER_TITLE_ONLY_HEIGHT
        } else {
            pad
        };
        min_y -= header;
        let mut required = 0.0f64;
        if !d.title.is_empty() {
            required = text_width(&d.title, TITLE_SIZE, true);
        }
        if !d.subtitle.is_empty() {
            required = required.max(text_width_weight(
                &d.subtitle,
                SUBTITLE_SIZE,
                Weight::Regular,
            ));
        }
        let required_w = required + CANVAS_TEXT_INSET * 2.0;
        if required_w > max_x - min_x {
            let center = (min_x + max_x) / 2.0;
            min_x = center - required_w / 2.0;
            max_x = center + required_w / 2.0;
        }
        (min_x, min_y, max_x, max_y)
    }

    /// Painted title/subtitle region (composition.ChromeBounds).
    fn chrome_bounds(&self) -> Option<Rect> {
        let d = self.d;
        if d.title.is_empty() && d.subtitle.is_empty() {
            return None;
        }
        let (min_x, min_y, _, _) = self.canvas_bounds();
        let mut w = 0.0f64;
        let mut top = f64::INFINITY;
        let mut bottom = f64::NEG_INFINITY;
        if !d.title.is_empty() {
            w = text_width(&d.title, TITLE_SIZE, true);
            top = min_y + HEADER_TITLE_BASELINE - TITLE_SIZE;
            bottom = min_y + HEADER_TITLE_BASELINE + 4.0;
        }
        if !d.subtitle.is_empty() {
            w = w.max(text_width_weight(
                &d.subtitle,
                SUBTITLE_SIZE,
                Weight::Regular,
            ));
            top = top.min(min_y + HEADER_SUBTITLE_BASELINE - SUBTITLE_SIZE);
            bottom = bottom.max(min_y + HEADER_SUBTITLE_BASELINE + 4.0);
        }
        Some(Rect {
            x: min_x + CANVAS_TEXT_INSET,
            y: top,
            w,
            h: bottom - top,
        })
    }
}

#[derive(Debug, Clone, Copy)]
struct PortUse {
    route: usize,
    target: bool,
    node: usize,
    counterpart: usize,
    side: Side,
}

#[derive(Debug, Clone, Copy)]
enum With {
    Node(usize),
    Route(usize),
}

#[derive(Debug, Clone, Copy)]
struct Collision {
    route: usize,
    with: With,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct QueueItem {
    cost: f64,
    state: usize,
}

impl Eq for QueueItem {}

impl Ord for QueueItem {
    // BinaryHeap is a max-heap: invert so the cheapest (then lowest) state pops first.
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .cost
            .total_cmp(&self.cost)
            .then_with(|| other.state.cmp(&self.state))
    }
}

impl PartialOrd for QueueItem {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn pt(x: f64, y: f64) -> Point {
    Point { x, y }
}

fn edge_side(e: &Edge, key: &str) -> Option<Side> {
    e.props.get(key).and_then(|v| Side::parse(v))
}

use crate::parser::{is_container, normalize_kind};

/// Expected border contacts after the router has fanned out shared ports.
pub(crate) fn contacts(
    from: &Node,
    to: &Node,
    sides: [Side; 2],
    start: Point,
    end: Point,
) -> (Point, Point) {
    let [fs, ts] = sides;
    let (a, b) = edge_anchors(from, to, fs, ts);
    let at = |n: &Node, side: Side, p: Point, default| {
        let along = if side.is_horizontal() { p.y } else { p.x };
        match sliding_anchor(n, side, along) {
            (point, true) => point,
            _ => default,
        }
    };
    (at(from, fs, start, a), at(to, ts, end, b))
}

/// Curved and tapered silhouettes only touch their bbox side at the midpoint.
fn supports_sliding_ports(kind: &str) -> bool {
    !matches!(
        normalize_kind(kind).as_str(),
        "ellipse"
            | "circle"
            | "cloud"
            | "diamond"
            | "hexagon"
            | "octagon"
            | "triangle"
            | "cylinder"
    )
}

/// Border midpoint of a side. Every supported silhouette touches its bbox at
/// the side midpoints, so this holds for all shapes.
fn anchor(n: &Node, side: Side) -> Point {
    let r = n.rect;
    match side {
        Side::Top => pt(r.cx(), r.y),
        Side::Bottom => pt(r.cx(), r.bottom()),
        Side::Left => pt(r.x, r.cy()),
        Side::Right => pt(r.right(), r.cy()),
    }
}

/// Places a port along a straight side, clamped to the usable span.
fn sliding_anchor(n: &Node, side: Side, along: f64) -> (Point, bool) {
    let mut p = anchor(n, side);
    if !supports_sliding_ports(&n.kind) {
        return (p, false);
    }
    let r = n.rect;
    if side.is_horizontal() {
        p.y = (r.y + SLIDING_PORT_INSET).max(along.min(r.bottom() - SLIDING_PORT_INSET));
    } else {
        p.x = (r.x + SLIDING_PORT_INSET).max(along.min(r.right() - SLIDING_PORT_INSET));
    }
    (p, true)
}

fn usable_side_span(n: &Node, side: Side) -> (f64, f64) {
    let r = n.rect;
    if side.is_horizontal() {
        (r.y + SLIDING_PORT_INSET, r.bottom() - SLIDING_PORT_INSET)
    } else {
        (r.x + SLIDING_PORT_INSET, r.right() - SLIDING_PORT_INSET)
    }
}

/// True when nodes share a column band and are meaningfully separated on Y.
fn stacked_vertically(from: &Node, to: &Node) -> bool {
    let band = from.rect.w.min(to.rect.w) * 0.45 + 12.0;
    if (from.rect.cx() - to.rect.cx()).abs() > band {
        return false;
    }
    let min_h = from.rect.h.min(to.rect.h).max(1.0);
    (from.rect.cy() - to.rect.cy()).abs() > min_h * 0.25
}

/// Exit/entry sides implied by relative node positions.
fn best_sides(from: &Node, to: &Node) -> (Side, Side) {
    let dx = to.rect.cx() - from.rect.cx();
    let dy = to.rect.cy() - from.rect.cy();
    if stacked_vertically(from, to) || dy.abs() > dx.abs() * 0.85 {
        if dy >= 0.0 {
            return (Side::Bottom, Side::Top);
        }
        return (Side::Top, Side::Bottom);
    }
    if dx >= 0.0 {
        (Side::Right, Side::Left)
    } else {
        (Side::Left, Side::Right)
    }
}

/// Border attachment points. Same-row horizontal pipelines share a row
/// centerline so top-aligned mixed heights stay straight.
fn edge_anchors(from: &Node, to: &Node, fs: Side, ts: Side) -> (Point, Point) {
    if fs.is_horizontal() && ts.is_horizontal() && from.row == to.row && from.row >= 0 {
        let shared_top = from.rect.y.max(to.rect.y);
        let shared_bottom = from.rect.bottom().min(to.rect.bottom());
        if shared_top <= shared_bottom {
            let row_cy = (shared_top + shared_bottom) / 2.0;
            if row_anchor_fits(from, row_cy) && row_anchor_fits(to, row_cy) {
                let mut a = anchor(from, fs);
                let mut b = anchor(to, ts);
                a.y = row_cy;
                b.y = row_cy;
                return (a, b);
            }
        }
    }
    (
        projected_anchor(from, fs, pt(to.rect.cx(), to.rect.cy())),
        projected_anchor(to, ts, pt(from.rect.cx(), from.rect.cy())),
    )
}

fn projected_anchor(n: &Node, side: Side, toward: Point) -> Point {
    let along = if side.is_horizontal() {
        toward.y
    } else {
        toward.x
    };
    sliding_anchor(n, side, along).0
}

fn row_anchor_fits(n: &Node, y: f64) -> bool {
    if !supports_sliding_ports(&n.kind) {
        return true;
    }
    y >= n.rect.y + SLIDING_PORT_INSET && y <= n.rect.bottom() - SLIDING_PORT_INSET
}

fn candidate_sides(explicit: Option<Side>, ideal: Side) -> Vec<Side> {
    if let Some(s) = explicit {
        return vec![s];
    }
    let mut out = vec![ideal];
    for s in [Side::Right, Side::Bottom, Side::Left, Side::Top] {
        if s != ideal {
            out.push(s);
        }
    }
    out
}

fn route_side_pairs(
    explicit_from: Option<Side>,
    explicit_to: Option<Side>,
    ideal_from: Side,
    ideal_to: Side,
) -> Vec<(Side, Side)> {
    let from = candidate_sides(explicit_from, ideal_from);
    let to = candidate_sides(explicit_to, ideal_to);
    let mut out = Vec::with_capacity(from.len() * to.len());
    for &f in &from {
        for &t in &to {
            out.push((f, t));
        }
    }
    out
}

fn direct_route_compatible(start: Point, end: Point, fs: Side, ts: Side) -> bool {
    let (dx, dy) = (end.x - start.x, end.y - start.y);
    if dx.abs() > 1.0 && dy.abs() > 1.0 {
        return false;
    }
    let leaves = |side: Side, x: f64, y: f64| match side {
        Side::Left => x < 0.0,
        Side::Right => x > 0.0,
        Side::Top => y < 0.0,
        Side::Bottom => y > 0.0,
    };
    leaves(fs, dx, dy) && leaves(ts, -dx, -dy)
}

fn anchor_stub(mut p: Point, side: Side, distance: f64) -> Point {
    match side {
        Side::Left => p.x -= distance,
        Side::Right => p.x += distance,
        Side::Top => p.y -= distance,
        Side::Bottom => p.y += distance,
    }
    p
}

/// Lower score wins; ties prefer fewer points, then lexicographic coordinates.
fn better_path(sc: f64, c: &[Point], best_score: f64, best: &[Point]) -> bool {
    const EPS: f64 = 1e-6;
    if sc < best_score - EPS {
        return true;
    }
    if sc > best_score + EPS {
        return false;
    }
    if c.len() != best.len() {
        return c.len() < best.len();
    }
    for (p, q) in c.iter().zip(best) {
        if p.x != q.x {
            return p.x < q.x;
        }
        if p.y != q.y {
            return p.y < q.y;
        }
    }
    false
}

fn snap_path_ends(mut pts: Vec<Point>, start: Point, end: Point) -> Vec<Point> {
    if pts.is_empty() {
        return vec![start, end];
    }
    let last = pts.len() - 1;
    pts[0] = start;
    pts[last] = end;
    pts
}

fn elbow_hv(a: Point, b: Point) -> Vec<Point> {
    vec![a, pt(b.x, a.y), b]
}

fn elbow_vh(a: Point, b: Point) -> Vec<Point> {
    vec![a, pt(a.x, b.y), b]
}

fn horizontal_bus(start: Point, end: Point, y_off: f64) -> Vec<Point> {
    let mid_y = start.y + y_off;
    vec![start, pt(start.x, mid_y), pt(end.x, mid_y), end]
}

fn corridor_route(start: Point, end: Point, pad: f64, vertical: bool) -> Vec<Point> {
    if vertical {
        let mid_x = if start.x <= end.x {
            start.x.max(end.x) + pad
        } else {
            start.x.min(end.x) - pad
        };
        return vec![start, pt(mid_x, start.y), pt(mid_x, end.y), end];
    }
    let mid_y = if start.y <= end.y {
        start.y.max(end.y) + pad
    } else {
        start.y.min(end.y) - pad
    };
    vec![start, pt(start.x, mid_y), pt(end.x, mid_y), end]
}

fn score_path(
    pts: &[Point],
    obstacles: &[Rect],
    start: Point,
    end: Point,
    pad: f64,
    fs: Side,
    ts: Side,
) -> f64 {
    score_path_until(pts, obstacles, start, end, pad, fs, ts, f64::INFINITY)
}

/// Scores a candidate; stops early once nonnegative obstacle penalties put it
/// beyond `limit`.
#[allow(clippy::too_many_arguments)]
fn score_path_until(
    pts: &[Point],
    obstacles: &[Rect],
    start: Point,
    end: Point,
    pad: f64,
    fs: Side,
    ts: Side,
    limit: f64,
) -> f64 {
    if pts.len() < 2 {
        return f64::INFINITY;
    }
    let length = path_length(pts);
    let mut score = length;
    for i in 1..pts.len() {
        let seg = (pts[i].x - pts[i - 1].x).hypot(pts[i].y - pts[i - 1].y);
        if i > 1 && i < pts.len() - 1 && seg < MIN_INTERIOR_SEGMENT {
            score += (MIN_INTERIOR_SEGMENT - seg) * 1200.0;
        }
    }
    score += same_axis_reversals(pts) as f64 * 100_000.0;
    let dx = (end.x - start.x).abs();
    let dy = (end.y - start.y).abs();
    if fs.is_horizontal()
        && ts.is_horizontal()
        && dx > dy
        && pts.len() >= 3
        && (pts[0].y - pts[1].y).abs() > 2.0
    {
        score += 3000.0;
    }
    if !fs.is_horizontal()
        && !ts.is_horizontal()
        && dy > dx
        && pts.len() >= 3
        && (pts[0].x - pts[1].x).abs() > 2.0
    {
        score += 3000.0;
    }
    score += pts.len() as f64 * 60.0;
    if pts.len() == 2 && (pts[0].y - pts[1].y).abs() < 1.0 {
        score -= 800.0;
    }
    if pts.len() == 3 && (pts[0].y - pts[1].y).abs() < 1.0 && (pts[1].y - pts[2].y).abs() < 1.0 {
        score -= 400.0;
    }
    // Penalize routes that extend far beyond the endpoint span.
    let span = (end.x - start.x).hypot(end.y - start.y);
    if length > span * 1.8 + pad * 2.0 {
        score += 5000.0;
    }
    // Obstacles beyond this reach cannot add any penalty.
    let reach = pad.max(ROUTE_BORDER_CLEARANCE) + 1.0;
    let bbox = pad_rect(points_bbox(pts), reach);
    for r in obstacles {
        if score > limit + 1e-6 {
            return score;
        }
        if !rects_overlap(bbox, *r) {
            continue;
        }
        for i in 1..pts.len() {
            let (a, b) = (pts[i - 1], pts[i]);
            // A route within the validation clearance must lose to every clean one.
            if segment_hits_rect(a, b, *r, ROUTE_BORDER_CLEARANCE) {
                score += NODE_CROSSING_PENALTY;
                continue;
            }
            if segment_hits_rect(a, b, *r, pad) {
                score += 2000.0;
            }
            if a.x == b.x || a.y == b.y {
                continue;
            }
            let clearance = segment_rect_distance(a, b, *r);
            if clearance < ROUTE_BORDER_CLEARANCE {
                score += (ROUTE_BORDER_CLEARANCE - clearance) * 1500.0;
            }
        }
    }
    score
}

fn same_axis_reversals(pts: &[Point]) -> usize {
    let mut reversals = 0;
    let (mut last_x, mut last_y) = (0.0f64, 0.0f64);
    for i in 1..pts.len() {
        let (dx, dy) = (pts[i].x - pts[i - 1].x, pts[i].y - pts[i - 1].y);
        if dx.abs() >= dy.abs() && dx.abs() >= 0.5 {
            let dir = 1f64.copysign(dx);
            if last_x != 0.0 && dir != last_x {
                reversals += 1;
            }
            last_x = dir;
        } else if dy.abs() >= 0.5 {
            let dir = 1f64.copysign(dy);
            if last_y != 0.0 && dir != last_y {
                reversals += 1;
            }
            last_y = dir;
        }
    }
    reversals
}

fn segment_rect_distance(a: Point, b: Point, r: Rect) -> f64 {
    if (a.y - b.y).abs() < 0.5 {
        let dx = interval_gap(a.x.min(b.x), a.x.max(b.x), r.x, r.right());
        let dy = interval_gap(a.y, a.y, r.y, r.bottom());
        return dx.hypot(dy);
    }
    if (a.x - b.x).abs() < 0.5 {
        let dx = interval_gap(a.x, a.x, r.x, r.right());
        let dy = interval_gap(a.y.min(b.y), a.y.max(b.y), r.y, r.bottom());
        return dx.hypot(dy);
    }
    (a.x - r.cx())
        .hypot(a.y - r.cy())
        .min((b.x - r.cx()).hypot(b.y - r.cy()))
}

fn interval_gap(a_lo: f64, a_hi: f64, b_lo: f64, b_hi: f64) -> f64 {
    if a_hi < b_lo {
        b_lo - a_hi
    } else if b_hi < a_lo {
        a_lo - b_hi
    } else {
        0.0
    }
}

fn path_length(pts: &[Point]) -> f64 {
    pts.windows(2)
        .map(|w| (w[1].x - w[0].x).hypot(w[1].y - w[0].y))
        .sum()
}

fn points_bbox(pts: &[Point]) -> Rect {
    let (mut x0, mut y0, mut x1, mut y1) = (
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    );
    for p in pts {
        x0 = x0.min(p.x);
        y0 = y0.min(p.y);
        x1 = x1.max(p.x);
        y1 = y1.max(p.y);
    }
    Rect {
        x: x0,
        y: y0,
        w: x1 - x0,
        h: y1 - y0,
    }
}

fn rects_overlap(a: Rect, b: Rect) -> bool {
    a.x <= b.right() && b.x <= a.right() && a.y <= b.bottom() && b.y <= a.bottom()
}

fn pad_rect(r: Rect, pad: f64) -> Rect {
    Rect {
        x: r.x - pad,
        y: r.y - pad,
        w: r.w + pad * 2.0,
        h: r.h + pad * 2.0,
    }
}

fn point_in_rect(p: Point, r: Rect) -> bool {
    p.x >= r.x && p.x <= r.right() && p.y >= r.y && p.y <= r.bottom()
}

fn cross(a: Point, b: Point, c: Point) -> f64 {
    (c.x - a.x) * (b.y - a.y) - (c.y - a.y) * (b.x - a.x)
}

/// Proper intersection of two segments (touching or collinear does not count).
fn segments_intersect(a: Point, b: Point, c: Point, d: Point) -> bool {
    let d1 = cross(c, d, a);
    let d2 = cross(c, d, b);
    let d3 = cross(a, b, c);
    let d4 = cross(a, b, d);
    ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0))
        && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0))
}

/// True if segment ab intersects the rect padded by `pad`.
fn segment_hits_rect(a: Point, b: Point, r: Rect, pad: f64) -> bool {
    let r = pad_rect(r, pad);
    if (a.x < r.x && b.x < r.x)
        || (a.x > r.right() && b.x > r.right())
        || (a.y < r.y && b.y < r.y)
        || (a.y > r.bottom() && b.y > r.bottom())
    {
        return false;
    }
    if point_in_rect(a, r) || point_in_rect(b, r) {
        return true;
    }
    let corners = [
        pt(r.x, r.y),
        pt(r.right(), r.y),
        pt(r.right(), r.bottom()),
        pt(r.x, r.bottom()),
    ];
    (0..4).any(|i| segments_intersect(a, b, corners[i], corners[(i + 1) % 4]))
}

fn path_hits_rect(pts: &[Point], r: Rect, pad: f64) -> bool {
    pts.windows(2)
        .any(|w| segment_hits_rect(w[0], w[1], r, pad))
}

fn paths_cross(a: &[Point], b: &[Point]) -> bool {
    if a.len() < 2 || b.len() < 2 {
        return false;
    }
    // Every conflict needs the bounding boxes to meet (within the collinear
    // tolerance), so disjoint routes skip the pairwise segment test.
    if !rects_overlap(pad_rect(points_bbox(a), 1.0), points_bbox(b)) {
        return false;
    }
    for i in 1..a.len() {
        for j in 1..b.len() {
            if segments_conflict(a[i - 1], a[i], b[j - 1], b[j]) {
                return true;
            }
        }
    }
    false
}

fn segments_conflict(a1: Point, a2: Point, b1: Point, b2: Point) -> bool {
    if segments_intersect(a1, a2, b1, b2) {
        return true;
    }
    const EPS: f64 = 1.0;
    if (a1.y - a2.y).abs() < EPS && (b1.y - b2.y).abs() < EPS && (a1.y - b1.y).abs() < EPS {
        return interval_overlap(a1.x, a2.x, b1.x, b2.x) > EPS;
    }
    if (a1.x - a2.x).abs() < EPS && (b1.x - b2.x).abs() < EPS && (a1.x - b1.x).abs() < EPS {
        return interval_overlap(a1.y, a2.y, b1.y, b2.y) > EPS;
    }
    false
}

fn interval_overlap(a1: f64, a2: f64, b1: f64, b2: f64) -> f64 {
    a1.max(a2).min(b1.max(b2)) - a1.min(a2).max(b1.min(b2))
}

fn side_heading(side: Side) -> usize {
    match side {
        Side::Right => 0,
        Side::Left => 1,
        Side::Bottom => 2,
        Side::Top => 3,
    }
}

fn opposite(heading: usize) -> usize {
    heading ^ 1
}

fn with_midpoints(mut values: Vec<f64>) -> Vec<f64> {
    values.sort_by(f64::total_cmp);
    values.dedup();
    let mut out = Vec::with_capacity(values.len() * 2);
    for (i, &v) in values.iter().enumerate() {
        if i > 0 {
            out.push((values[i - 1] + v) / 2.0);
        }
        out.push(v);
    }
    out
}

/// Blocked grid points and grid steps of one search, precomputed per rect so
/// a search step costs O(1). Uses the same inclusive bounds as
/// `point_in_rect` and `axis_segment_clear`.
struct SearchGrid {
    w: usize,
    free: Vec<bool>,
    /// Step from (i, j) to (i + 1, j), indexed j * w + i.
    h_blocked: Vec<bool>,
    /// Step from (i, j) to (i, j + 1), indexed j * w + i.
    v_blocked: Vec<bool>,
}

impl SearchGrid {
    fn new(xs: &[f64], ys: &[f64], blocked: &[Rect]) -> Self {
        let (w, h) = (xs.len(), ys.len());
        let mut grid = SearchGrid {
            w,
            free: vec![true; w * h],
            h_blocked: vec![false; w * h],
            v_blocked: vec![false; w * h],
        };
        for r in blocked {
            let x_lo = xs.partition_point(|v| *v < r.x);
            let x_hi = xs.partition_point(|v| *v <= r.right());
            let y_lo = ys.partition_point(|v| *v < r.y);
            let y_hi = ys.partition_point(|v| *v <= r.bottom());
            for j in y_lo..y_hi {
                for i in x_lo..x_hi {
                    grid.free[j * w + i] = false;
                }
                for i in x_lo.saturating_sub(1)..x_hi.min(w.saturating_sub(1)) {
                    grid.h_blocked[j * w + i] = true;
                }
            }
            for j in y_lo.saturating_sub(1)..y_hi.min(h.saturating_sub(1)) {
                for i in x_lo..x_hi {
                    grid.v_blocked[j * w + i] = true;
                }
            }
        }
        grid
    }

    fn step_clear(&self, i: usize, j: usize, horizontal: bool) -> bool {
        if horizontal {
            !self.h_blocked[j * self.w + i]
        } else {
            !self.v_blocked[j * self.w + i]
        }
    }
}

/// Axis-aligned segment avoids every blocked rect (borders included).
fn axis_segment_clear(a: Point, b: Point, blocked: &[Rect]) -> bool {
    let (x1, x2) = (a.x.min(b.x), a.x.max(b.x));
    let (y1, y2) = (a.y.min(b.y), a.y.max(b.y));
    !blocked
        .iter()
        .any(|r| x2 >= r.x && x1 <= r.right() && y2 >= r.y && y1 <= r.bottom())
}

fn drop_collinear(pts: &[Point]) -> Vec<Point> {
    const EPS: f64 = 1e-9;
    let mut out: Vec<Point> = Vec::with_capacity(pts.len());
    for &p in pts {
        if let Some(last) = out.last()
            && (last.x - p.x).abs() < EPS
            && (last.y - p.y).abs() < EPS
        {
            continue;
        }
        let n = out.len();
        if n >= 2 {
            let (a, b) = (out[n - 2], out[n - 1]);
            if ((a.x - b.x).abs() < EPS && (b.x - p.x).abs() < EPS)
                || ((a.y - b.y).abs() < EPS && (b.y - p.y).abs() < EPS)
            {
                out[n - 1] = p;
                continue;
            }
        }
        out.push(p);
    }
    out
}

fn collinear(a: Point, b: Point, c: Point) -> bool {
    const EPS: f64 = 0.5;
    if (a.y - b.y).abs() < EPS && (b.y - c.y).abs() < EPS {
        return (b.x - a.x) * (c.x - b.x) >= 0.0;
    }
    if (a.x - b.x).abs() < EPS && (b.x - c.x).abs() < EPS {
        return (b.y - a.y) * (c.y - b.y) >= 0.0;
    }
    false
}

/// Removes collinear intermediate points.
fn simplify_path(pts: &[Point]) -> Vec<Point> {
    if pts.len() <= 2 {
        return pts.to_vec();
    }
    let mut out = vec![pts[0]];
    for i in 1..pts.len() - 1 {
        if !collinear(out[out.len() - 1], pts[i], pts[i + 1]) {
            out.push(pts[i]);
        }
    }
    out.push(pts[pts.len() - 1]);
    out
}

/// Removes tiny orthogonal staircase segments and fold-backs. Endpoints are
/// shape anchors and never move.
fn collapse_jogs(pts: &[Point], tol: f64) -> Vec<Point> {
    let mut out = simplify_path(pts);
    for _ in 0..32 {
        if remove_fold_back(&mut out) {
            out = simplify_path(&out);
            continue;
        }
        if !shift_tiny_jog(&mut out, tol) {
            break;
        }
        out = simplify_path(&out);
    }
    out
}

fn remove_fold_back(out: &mut Vec<Point>) -> bool {
    const EPS: f64 = 0.5;
    for i in 1..out.len().saturating_sub(1) {
        let (a, b, c) = (out[i - 1], out[i], out[i + 1]);
        let horizontal =
            (a.y - b.y).abs() < EPS && (b.y - c.y).abs() < EPS && (b.x - a.x) * (c.x - b.x) < 0.0;
        let vertical =
            (a.x - b.x).abs() < EPS && (b.x - c.x).abs() < EPS && (b.y - a.y) * (c.y - b.y) < 0.0;
        if horizontal || vertical {
            out.remove(i);
            return true;
        }
    }
    false
}

fn shift_tiny_jog(out: &mut [Point], tol: f64) -> bool {
    const EPS: f64 = 0.5;
    let n = out.len();
    if n < 4 {
        return false;
    }
    for i in 1..n - 2 {
        let (a, b) = (out[i], out[i + 1]);
        let (dx, dy) = ((b.x - a.x).abs(), (b.y - a.y).abs());
        let vertical = dx < EPS && dy > EPS && dy < tol;
        let horizontal = dy < EPS && dx > EPS && dx < tol;
        if !vertical && !horizontal {
            continue;
        }
        let get = |p: &Point| if vertical { p.y } else { p.x };
        let set = |p: &mut Point, v: f64| {
            if vertical { p.y = v } else { p.x = v }
        };
        let shift_prev = |out: &mut [Point]| -> bool {
            if i - 1 == 0 {
                return false;
            }
            set(&mut out[i], get(&b));
            set(&mut out[i - 1], get(&b));
            true
        };
        let shift_next = |out: &mut [Point]| -> bool {
            if i + 2 < n - 1 {
                set(&mut out[i + 1], get(&a));
                set(&mut out[i + 2], get(&a));
                return true;
            }
            if i + 2 == n - 1 && (get(&out[i + 2]) - get(&a)).abs() < EPS {
                set(&mut out[i + 1], get(&a));
                return true;
            }
            false
        };
        // Near the target, keep the final approach intact by shifting the
        // previous run first.
        let near_target = i + 2 >= n - 2;
        if (near_target && shift_prev(out)) || shift_next(out) || (!near_target && shift_prev(out))
        {
            return true;
        }
    }
    false
}

/// Catmull-Rom smoothing for sketch style; endpoint stubs stay straight.
fn smooth_path(pts: &[Point], samples: usize) -> Vec<Point> {
    if pts.len() <= 2 {
        return pts.to_vec();
    }
    let samples = samples.max(4);
    let mut out: Vec<Point> = Vec::new();
    for i in 0..pts.len() - 1 {
        let seg: Vec<Point> = if i == 0 || i == pts.len() - 2 {
            (0..=samples)
                .map(|k| {
                    let t = k as f64 / samples as f64;
                    pt(
                        pts[i].x + (pts[i + 1].x - pts[i].x) * t,
                        pts[i].y + (pts[i + 1].y - pts[i].y) * t,
                    )
                })
                .collect()
        } else {
            let (p0, p1, p2) = (pts[i - 1], pts[i], pts[i + 1]);
            let p3 = if i + 2 < pts.len() {
                pts[i + 2]
            } else {
                pts[i + 1]
            };
            (0..=samples)
                .map(|k| catmull_rom(p0, p1, p2, p3, k as f64 / samples as f64))
                .collect()
        };
        let skip = usize::from(!out.is_empty());
        out.extend(seg.into_iter().skip(skip));
    }
    if let Some(first) = out.first_mut() {
        *first = pts[0];
    }
    if let Some(last) = out.last_mut() {
        *last = pts[pts.len() - 1];
    }
    out
}

fn catmull_rom(p0: Point, p1: Point, p2: Point, p3: Point, t: f64) -> Point {
    let (t2, t3) = (t * t, t * t * t);
    let f = |a: f64, b: f64, c: f64, d: f64| {
        0.5 * ((2.0 * b)
            + (-a + c) * t
            + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2
            + (-a + 3.0 * b - 3.0 * c + d) * t3)
    };
    pt(f(p0.x, p1.x, p2.x, p3.x), f(p0.y, p1.y, p2.y, p3.y))
}

// ---------------------------------------------------------------------------
// Edge labels
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct LabelObstacle {
    id: String,
    chrome: bool,
    bounds: Rect,
}

#[derive(Debug, Clone)]
struct LabelLayout {
    rect: Rect,
    blocked: Vec<LabelObstacle>,
}

fn split_label_lines(label: &str) -> Vec<String> {
    let s = label.trim();
    if s.is_empty() {
        return Vec::new();
    }
    s.split('\n').map(str::to_string).collect()
}

/// Container title chrome (measure.ContainerLabelBounds).
fn container_label_bounds(n: &Node) -> Rect {
    if n.label.is_empty() {
        return Rect::default();
    }
    Rect {
        x: n.rect.x + 14.0,
        y: n.rect.y + 2.0,
        w: text_width_weight(&n.label, LANE_LABEL_SIZE, Weight::SemiBold),
        h: 16.0,
    }
}

fn label_box_rect(cx: f64, cy: f64, w: f64, h: f64) -> Rect {
    Rect {
        x: cx - w / 2.0,
        y: cy - h / 2.0,
        w,
        h,
    }
}

/// Label pill size and best position on the route (geom.LayoutEdgeLabel).
fn layout_edge_label(
    pts: &[Point],
    lines: &[String],
    from: Rect,
    to: Rect,
    avoid: &[LabelObstacle],
) -> LabelLayout {
    let font = EDGE_LABEL_FONT_SIZE;
    let line_h = font * EDGE_LABEL_LINE_MULT;
    let max_w = lines
        .iter()
        .map(|l| text_width(l, font, false))
        .fold(0.0f64, f64::max)
        .max(24.0);
    let box_w = max_w + EDGE_LABEL_PAD_X * 2.0;
    let n = lines.len() as f64;
    let mut box_h = font * n + EDGE_LABEL_PAD_Y * 2.0;
    if lines.len() > 1 {
        box_h += (line_h - font) * (n - 1.0);
    }
    let mut obstacles = Vec::with_capacity(avoid.len() + 2);
    if from.w > 0.0 && from.h > 0.0 {
        obstacles.push(LabelObstacle {
            id: "from".into(),
            chrome: false,
            bounds: from,
        });
    }
    if to.w > 0.0 && to.h > 0.0 {
        obstacles.push(LabelObstacle {
            id: "to".into(),
            chrome: false,
            bounds: to,
        });
    }
    obstacles.extend(avoid.iter().cloned());
    let (cx, cy, blocked) = best_label_position(pts, box_w, box_h, &obstacles);
    LabelLayout {
        rect: label_box_rect(cx, cy, box_w, box_h),
        blocked,
    }
}

fn best_label_position(
    pts: &[Point],
    box_w: f64,
    box_h: f64,
    obstacles: &[LabelObstacle],
) -> (f64, f64, Vec<LabelObstacle>) {
    let mut best_score = f64::INFINITY;
    let mut best: Option<(f64, f64, Vec<usize>)> = None;
    for i in 1..pts.len() {
        let (a, b) = (pts[i - 1], pts[i]);
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let horizontal = dx.abs() >= dy.abs();
        let length = dx.hypot(dy);
        if length < 1.0 {
            continue;
        }
        let (mid, lo, hi, half, cross_pos) = if horizontal {
            (
                (a.x + b.x) / 2.0,
                a.x.min(b.x),
                a.x.max(b.x),
                box_w / 2.0,
                (a.y + b.y) / 2.0,
            )
        } else {
            (
                (a.y + b.y) / 2.0,
                a.y.min(b.y),
                a.y.max(b.y),
                box_h / 2.0,
                (a.x + b.x) / 2.0,
            )
        };
        let (mut usable_lo, mut usable_hi) = (
            lo + half + EDGE_LABEL_CLEAR_RUN,
            hi - half - EDGE_LABEL_CLEAR_RUN,
        );
        if usable_lo > usable_hi {
            usable_lo = lo + half;
            usable_hi = hi - half;
        }
        if usable_lo > usable_hi {
            usable_lo = mid;
            usable_hi = mid;
        }
        let mut positions = vec![clamp(mid, usable_lo, usable_hi), usable_lo, usable_hi];
        let (relaxed_lo, relaxed_hi) = (
            lo + half + EDGE_LABEL_OBSTACLE_CLEARANCE,
            hi - half - EDGE_LABEL_OBSTACLE_CLEARANCE,
        );
        let relaxed = relaxed_lo <= relaxed_hi;
        if relaxed {
            positions.extend([clamp(mid, relaxed_lo, relaxed_hi), relaxed_lo, relaxed_hi]);
        }
        for o in obstacles {
            let r = o.bounds;
            let (before, after) = if horizontal {
                (
                    r.x - EDGE_LABEL_OBSTACLE_CLEARANCE - half,
                    r.right() + EDGE_LABEL_OBSTACLE_CLEARANCE + half,
                )
            } else {
                (
                    r.y - EDGE_LABEL_OBSTACLE_CLEARANCE - half,
                    r.bottom() + EDGE_LABEL_OBSTACLE_CLEARANCE + half,
                )
            };
            positions.push(clamp(before, usable_lo, usable_hi));
            positions.push(clamp(after, usable_lo, usable_hi));
            if relaxed {
                positions.push(clamp(before, relaxed_lo, relaxed_hi));
                positions.push(clamp(after, relaxed_lo, relaxed_hi));
            }
        }
        for pos in positions {
            let (x, y) = if horizontal {
                (pos, cross_pos)
            } else {
                (cross_pos, pos)
            };
            let bx = label_box_rect(x, y, box_w, box_h);
            let mut blocked = Vec::new();
            let mut overlap_area = 0.0;
            for (k, o) in obstacles.iter().enumerate() {
                if label_rect_too_close(bx, o.bounds, EDGE_LABEL_OBSTACLE_CLEARANCE) {
                    blocked.push(k);
                    overlap_area +=
                        expanded_overlap_area(bx, o.bounds, EDGE_LABEL_OBSTACLE_CLEARANCE);
                }
            }
            let mut score = (pos - mid).abs() - length * 0.05;
            if !horizontal {
                score += 1.0;
            }
            score += blocked.len() as f64 * 1e6 + overlap_area * 1e3;
            if score < best_score - 1e-6 {
                best_score = score;
                best = Some((x, y, blocked));
            }
        }
    }
    match best {
        Some((x, y, blocked)) => (
            x,
            y,
            blocked.into_iter().map(|k| obstacles[k].clone()).collect(),
        ),
        None => {
            let (x, y) = label_placement(pts);
            (x, y, Vec::new())
        }
    }
}

/// Midpoint of the longest segment.
fn label_placement(pts: &[Point]) -> (f64, f64) {
    let mut best_len = -1.0;
    let mut mid = (0.0, 0.0);
    for w in pts.windows(2) {
        let l = (w[1].x - w[0].x).hypot(w[1].y - w[0].y);
        if l > best_len {
            best_len = l;
            mid = ((w[0].x + w[1].x) / 2.0, (w[0].y + w[1].y) / 2.0);
        }
    }
    mid
}

fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    lo.max(v.min(hi))
}

fn label_rect_too_close(label: Rect, obstacle: Rect, clearance: f64) -> bool {
    let e = pad_rect(obstacle, clearance);
    label.x < e.right() && label.right() > e.x && label.y < e.bottom() && label.bottom() > e.y
}

fn expanded_overlap_area(label: Rect, obstacle: Rect, clearance: f64) -> f64 {
    let e = pad_rect(obstacle, clearance);
    let w = (label.right().min(e.right()) - label.x.max(e.x)).max(0.0);
    let h = (label.bottom().min(e.bottom()) - label.y.max(e.y)).max(0.0);
    w * h
}

#[cfg(test)]
mod dense_tests;

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: &str, kind: &str, x: f64, y: f64, w: f64, h: f64) -> Node {
        Node {
            id: id.into(),
            kind: kind.into(),
            label: id.into(),
            rect: Rect { x, y, w, h },
            row: -1,
            ..Default::default()
        }
    }

    fn edge(from: &str, to: &str) -> Edge {
        Edge {
            from: from.into(),
            to: to.into(),
            line: 1,
            ..Default::default()
        }
    }

    fn diagram(nodes: Vec<Node>, edges: Vec<Edge>) -> Diagram {
        Diagram {
            gap: 32.0,
            padding: 24.0,
            nodes,
            edges,
            ..Default::default()
        }
    }

    fn on_border(p: Point, r: Rect) -> bool {
        let eps = 1e-6;
        let inside_x = p.x >= r.x - eps && p.x <= r.right() + eps;
        let inside_y = p.y >= r.y - eps && p.y <= r.bottom() + eps;
        inside_x
            && inside_y
            && ((p.x - r.x).abs() < eps
                || (p.x - r.right()).abs() < eps
                || (p.y - r.y).abs() < eps
                || (p.y - r.bottom()).abs() < eps)
    }

    fn assert_orthogonal(pts: &[Point]) {
        for w in pts.windows(2) {
            assert!(
                (w[0].x - w[1].x).abs() < 1e-6 || (w[0].y - w[1].y).abs() < 1e-6,
                "diagonal segment {:?} -> {:?}",
                w[0],
                w[1]
            );
        }
    }

    #[test]
    fn straight_pipeline_routes_border_to_border() {
        let mut d = diagram(
            vec![
                node("a", "box", 0.0, 0.0, 120.0, 60.0),
                node("b", "box", 220.0, 0.0, 120.0, 60.0),
            ],
            vec![edge("a", "b")],
        );
        let issues = route(&mut d);
        assert!(issues.is_empty(), "{issues:?}");
        let pts = &d.edges[0].points;
        assert_eq!(pts.len(), 2);
        assert_eq!(pts[0], pt(120.0, 30.0));
        assert_eq!(pts[1], pt(220.0, 30.0));
        assert!(d.edges[0].label_rect.is_none());
    }

    #[test]
    fn stacked_nodes_use_vertical_sides() {
        let mut d = diagram(
            vec![
                node("a", "box", 0.0, 0.0, 120.0, 60.0),
                node("b", "box", 0.0, 160.0, 120.0, 60.0),
            ],
            vec![edge("a", "b")],
        );
        route(&mut d);
        let pts = &d.edges[0].points;
        assert_eq!(pts[0], pt(60.0, 60.0));
        assert_eq!(*pts.last().unwrap(), pt(60.0, 160.0));
    }

    #[test]
    fn detours_around_blocking_node() {
        let mut d = diagram(
            vec![
                node("a", "box", 0.0, 0.0, 100.0, 60.0),
                node("mid", "box", 200.0, 0.0, 100.0, 60.0),
                node("b", "box", 400.0, 0.0, 100.0, 60.0),
            ],
            vec![edge("a", "b")],
        );
        let issues = route(&mut d);
        assert!(
            issues.iter().all(|i| i.code != CODE_EDGE_COLLISION),
            "{issues:?}"
        );
        let pts = &d.edges[0].points;
        assert_orthogonal(pts);
        assert!(!path_hits_rect(
            pts,
            d.nodes[1].rect,
            ROUTE_BORDER_CLEARANCE
        ));
        assert!(on_border(pts[0], d.nodes[0].rect));
        assert!(on_border(*pts.last().unwrap(), d.nodes[2].rect));
    }

    #[test]
    fn explicit_sides_are_honoured() {
        let mut e = edge("a", "b");
        e.props.insert("fromSide".into(), "bottom".into());
        e.props.insert("toSide".into(), "bottom".into());
        let mut d = diagram(
            vec![
                node("a", "box", 0.0, 0.0, 100.0, 60.0),
                node("b", "box", 300.0, 0.0, 100.0, 60.0),
            ],
            vec![e],
        );
        route(&mut d);
        let pts = &d.edges[0].points;
        assert!((pts[0].y - 60.0).abs() < 1e-9);
        assert!((pts.last().unwrap().y - 60.0).abs() < 1e-9);
        assert_orthogonal(pts);
    }

    #[test]
    fn search_finds_way_out_of_enclosure() {
        // Target enclosed by a ring of nodes with a gap at the bottom.
        let mut nodes = vec![
            node("a", "box", -400.0, 140.0, 80.0, 40.0),
            node("b", "box", 100.0, 140.0, 80.0, 40.0),
        ];
        nodes.push(node("w1", "box", 0.0, 0.0, 280.0, 60.0));
        nodes.push(node("w2", "box", 0.0, 60.0, 60.0, 200.0));
        nodes.push(node("w3", "box", 220.0, 60.0, 60.0, 200.0));
        let mut e = edge("a", "b");
        e.props.insert("toSide".into(), "bottom".into());
        let mut d = diagram(nodes, vec![e]);
        let issues = route(&mut d);
        assert!(
            issues.iter().all(|i| i.code != CODE_EDGE_COLLISION),
            "{issues:?} {:?}",
            d.edges[0].points
        );
        let pts = &d.edges[0].points;
        assert_orthogonal(pts);
        assert!(on_border(*pts.last().unwrap(), d.nodes[1].rect));
    }

    #[test]
    fn unavoidable_crossing_is_reported() {
        // The target is fully covered by a foreign node.
        let mut d = diagram(
            vec![
                node("a", "box", 0.0, 0.0, 100.0, 60.0),
                node("b", "box", 300.0, 0.0, 100.0, 60.0),
                node("cover", "box", 280.0, -20.0, 140.0, 100.0),
            ],
            vec![edge("a", "b")],
        );
        let issues = route(&mut d);
        let hit = issues
            .iter()
            .find(|i| i.code == CODE_EDGE_COLLISION && !i.warning)
            .expect("node crossing reported");
        assert!(hit.nodes.contains(&"cover".to_string()));
        assert_eq!(hit.line, 1);
        assert!(d.edges[0].points.len() >= 2);
    }

    #[test]
    fn shared_ports_fan_out_without_crossing() {
        let mut d = diagram(
            vec![
                node("src", "box", 0.0, 100.0, 120.0, 120.0),
                node("t1", "box", 300.0, 0.0, 100.0, 50.0),
                node("t2", "box", 300.0, 130.0, 100.0, 50.0),
                node("t3", "box", 300.0, 260.0, 100.0, 50.0),
            ],
            vec![edge("src", "t1"), edge("src", "t2"), edge("src", "t3")],
        );
        let issues = route(&mut d);
        assert!(issues.is_empty(), "{issues:?}");
        let starts: Vec<Point> = d.edges.iter().map(|e| e.points[0]).collect();
        assert!(
            starts[0].y < starts[1].y && starts[1].y < starts[2].y,
            "{starts:?}"
        );
        for s in &starts {
            assert!((s.x - 120.0).abs() < 1e-9);
        }
    }

    #[test]
    fn labels_sit_on_route_and_clear_nodes() {
        let mut e = edge("a", "b");
        e.label = "calls".into();
        let mut d = diagram(
            vec![
                node("a", "box", 0.0, 0.0, 100.0, 60.0),
                node("b", "box", 300.0, 0.0, 100.0, 60.0),
            ],
            vec![e],
        );
        let issues = route(&mut d);
        assert!(issues.is_empty(), "{issues:?}");
        let r = d.edges[0].label_rect.expect("label rect");
        assert!((r.cy() - 30.0).abs() < 1e-9);
        assert!(r.x >= 100.0 + EDGE_LABEL_OBSTACLE_CLEARANCE - 1e-9);
        assert!(r.right() <= 300.0 - EDGE_LABEL_OBSTACLE_CLEARANCE + 1e-9);
    }

    #[test]
    fn label_on_too_short_route_is_reported() {
        let mut e = edge("a", "b");
        e.label = "a very long label that cannot fit in the gap".into();
        let mut d = diagram(
            vec![
                node("a", "box", 0.0, 0.0, 100.0, 60.0),
                node("b", "box", 140.0, 0.0, 100.0, 60.0),
            ],
            vec![e],
        );
        let issues = route(&mut d);
        assert!(
            issues
                .iter()
                .any(|i| i.code == CODE_EDGE_COLLISION && i.warning),
            "{issues:?}"
        );
        assert!(d.edges[0].label_rect.is_some());
    }

    #[test]
    fn missing_endpoint_leaves_edge_empty() {
        let mut d = diagram(
            vec![node("a", "box", 0.0, 0.0, 100.0, 60.0)],
            vec![edge("a", "ghost")],
        );
        let issues = route(&mut d);
        assert!(issues.is_empty());
        assert!(d.edges[0].points.is_empty());
    }

    #[test]
    fn routing_is_deterministic() {
        let build = || {
            let mut nodes = Vec::new();
            let mut edges = Vec::new();
            for r in 0..4 {
                for c in 0..4 {
                    nodes.push(node(
                        &format!("n{r}{c}"),
                        if (r + c) % 3 == 0 { "ellipse" } else { "box" },
                        c as f64 * 200.0,
                        r as f64 * 140.0,
                        110.0,
                        60.0,
                    ));
                }
            }
            for i in 0..16 {
                let j = (i * 7 + 3) % 16;
                if i != j {
                    let mut e = edge(&nodes[i].id.clone(), &nodes[j].id.clone());
                    e.label = format!("e{i}");
                    edges.push(e);
                }
            }
            diagram(nodes, edges)
        };
        let mut a = build();
        let mut b = build();
        let ia = route(&mut a);
        let ib = route(&mut b);
        assert_eq!(a, b);
        assert_eq!(ia, ib);
        for e in &a.edges {
            assert!(e.points.len() >= 2);
            let from = a.nodes.iter().find(|n| n.id == e.from).unwrap();
            let to = a.nodes.iter().find(|n| n.id == e.to).unwrap();
            assert!(on_border(e.points[0], from.rect));
            assert!(on_border(*e.points.last().unwrap(), to.rect));
        }
    }

    #[test]
    fn large_canvas_stays_bounded() {
        let mut nodes = Vec::new();
        let mut edges = Vec::new();
        let n = 15;
        for r in 0..n {
            for c in 0..n {
                nodes.push(node(
                    &format!("n{r}_{c}"),
                    "box",
                    c as f64 * 180.0,
                    r as f64 * 120.0,
                    100.0,
                    50.0,
                ));
            }
        }
        for i in 0..nodes.len() {
            let j = (i * 37 + 11) % nodes.len();
            if i != j {
                edges.push(edge(&nodes[i].id.clone(), &nodes[j].id.clone()));
            }
        }
        let mut d = diagram(nodes, edges);
        let start = std::time::Instant::now();
        route(&mut d);
        assert!(d.edges.iter().all(|e| e.points.len() >= 2));
        // Generous bound; guards against unbounded search, not speed.
        assert!(start.elapsed().as_secs() < 60, "{:?}", start.elapsed());
    }

    #[test]
    fn collapse_jogs_removes_small_staircase() {
        let pts = vec![
            pt(0.0, 0.0),
            pt(50.0, 0.0),
            pt(50.0, 4.0),
            pt(100.0, 4.0),
            pt(100.0, 80.0),
        ];
        let out = collapse_jogs(&pts, JOG_TOLERANCE);
        assert_eq!(out.first(), Some(&pt(0.0, 0.0)));
        assert_eq!(out.last(), Some(&pt(100.0, 80.0)));
        assert!(out.len() < pts.len(), "{out:?}");
        assert_orthogonal(&out);
    }

    #[test]
    fn side_parse_accepts_auto() {
        assert_eq!(Side::parse("auto"), None);
        assert_eq!(Side::parse("Left"), Some(Side::Left));
        assert_eq!(Side::Bottom.as_str(), "bottom");
    }

    #[test]
    fn sketch_style_keeps_endpoints_on_borders() {
        let mut d = diagram(
            vec![
                node("a", "box", 0.0, 0.0, 100.0, 60.0),
                node("b", "box", 300.0, 200.0, 100.0, 60.0),
            ],
            vec![edge("a", "b")],
        );
        d.props.insert("style".into(), "sketch".into());
        route(&mut d);
        let pts = &d.edges[0].points;
        assert!(on_border(pts[0], d.nodes[0].rect));
        assert!(on_border(*pts.last().unwrap(), d.nodes[1].rect));
    }
}
