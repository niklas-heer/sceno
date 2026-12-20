//! Visual score and engine advice for one placed and routed slide. A port of
//! the Go stack engine (`internal/scene/evaluate.go`, `rules.go`,
//! `analyze.go`, `edge_render.go`, `icons.go`) and of
//! `internal/layout/suggest.go`.
//!
//! [`analyze`] returns the slide's `visual_score` and the engine findings that
//! the layout and routing passes have not already reported. Hints and warnings
//! both come back as `warning: true` issues, as in Go `validate`. Findings
//! that Go reports through the router (edge crossings, edge label overlaps
//! and title chrome collisions) are read from `findings` instead of being
//! recomputed, but they still count towards the score.
use crate::layout::{self, Weight, is_container, normalize_shape, text_width_weight};
use crate::model::{Diagram, Edge, Issue, Node, Point, Rect};
use std::collections::{BTreeMap, BTreeSet};

const DEFAULT_GAP: f64 = 28.0;
const DEFAULT_PADDING: f64 = 20.0;
const CANVAS_PADDING_EXTRA: f64 = 20.0;
const CANVAS_TEXT_INSET: f64 = 32.0;
const TITLE_SIZE: f64 = 28.0;
const SUBTITLE_SIZE: f64 = 14.0;
const ARROW_HEAD_DEPTH: f64 = 9.0;
const EDGE_LABEL_CLEAR_RUN: f64 = 18.0;
const EDGE_LABEL_OBSTACLE_CLEARANCE: f64 = 6.0;
const MAX_LABEL_AXIS_DRIFT: f64 = 6.0;
const MIN_ARROW_TIP_SEPARATION: f64 = 14.0;
const ICON_COLUMN: f64 = 36.0;
const PAD_X: f64 = 28.0;
const ICON_SIZE: f64 = 20.0;
const MIN_EDGE_VISIBILITY: f64 = 0.82;

/// Codes whose Go counterparts are stack engine findings. Existing issues with
/// these codes count towards the score; layout errors and collisions do not.
const ENGINE_CODES: &[&str] = &[
    "edge_collision",
    "edge_label_overlap",
    "edge_label_chrome_overlap",
    "edge_label_off_axis",
    "edge_side_mismatch",
    "edge_detour",
    "edge_hidden",
    "arrow_detached",
    "arrow_hidden",
    "arrowhead_cluster",
    "text_overflow",
    "occluded",
    "misaligned",
    "dense_layout",
    "sparse_layout",
    "suggest_compact",
    "slide_crowded",
    "weak_hierarchy",
    "too_many_elements",
    "suggest_annotation",
    "annotation_blocks",
    "unknown_icon",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Severity {
    Error,
    Warning,
    Hint,
}

impl Severity {
    fn penalty(self) -> i32 {
        match self {
            Severity::Error => 15,
            Severity::Warning => 8,
            Severity::Hint => 2,
        }
    }
}

#[derive(Debug, Clone)]
struct Finding {
    severity: Severity,
    code: &'static str,
    message: String,
    fix: String,
    nodes: Vec<String>,
    line: usize,
}

impl Finding {
    fn new(severity: Severity, code: &'static str, message: String, fix: &str) -> Self {
        Finding {
            severity,
            code,
            message,
            fix: fix.to_string(),
            nodes: Vec::new(),
            line: 0,
        }
    }

    fn nodes(mut self, nodes: &[&str]) -> Self {
        self.nodes = nodes.iter().map(|s| s.to_string()).collect();
        self
    }

    fn line(mut self, line: usize) -> Self {
        self.line = line;
        self
    }

    fn into_issue(self) -> Issue {
        Issue {
            code: self.code.to_string(),
            message: self.message,
            fix: self.fix,
            line: self.line,
            slide_index: 0,
            nodes: self.nodes,
            warning: self.severity != Severity::Error,
        }
    }
}

/// Scores one placed and routed slide like Go `scene.Evaluate` and returns the
/// engine findings missing from `findings` (same code and message), sorted by
/// severity and message. Scores are per slide; a deck reports the minimum.
/// Messages carry no `slide N:` prefix.
pub fn analyze(d: &Diagram, findings: &[Issue]) -> (u8, Vec<Issue>) {
    let ctx = Ctx::new(d);
    let mut out = Vec::new();
    rule_collision_plane(&ctx, &mut out);
    rule_text_overflow(&ctx, &mut out);
    let density = ctx.density();
    rule_whitespace(&ctx, density, &mut out);
    rule_compact(&ctx, findings, &mut out);
    rule_hierarchy(&ctx, &mut out);
    rule_element_budget(&ctx, &mut out);
    rule_slide_focus(&ctx, &mut out);
    rule_annotations(&ctx, &mut out);
    rule_alignment(&ctx, &mut out);
    rule_content_grid(&ctx, &mut out);
    rule_anchor_sides(&ctx, &mut out);
    let visibility = ctx.edge_visibility();
    rule_edge_clarity(&ctx, &visibility, findings, &mut out);
    rule_icons(&ctx, &mut out);

    // Go dedupeFindings: first occurrence of code|message, then severity and
    // message order.
    let mut seen = BTreeSet::new();
    out.retain(|f| seen.insert((f.code, f.message.clone())));
    out.sort_by(|a, b| {
        a.severity
            .cmp(&b.severity)
            .then_with(|| a.message.cmp(&b.message))
    });

    let mut score = aesthetic_score(&ctx, density, &visibility);
    for f in &out {
        score -= f.severity.penalty();
    }
    let mut counted: BTreeSet<(&str, &str)> =
        out.iter().map(|f| (f.code, f.message.as_str())).collect();
    for issue in findings {
        if ENGINE_CODES.contains(&issue.code.as_str())
            && counted.insert((issue.code.as_str(), issue.message.as_str()))
        {
            score -= if issue.warning {
                Severity::Warning.penalty()
            } else {
                Severity::Error.penalty()
            };
        }
    }
    let score = score.clamp(0, 100) as u8;

    let existing: BTreeSet<(&str, &str)> = findings
        .iter()
        .map(|i| (i.code.as_str(), i.message.as_str()))
        .collect();
    let issues = out
        .into_iter()
        .filter(|f| !existing.contains(&(f.code, f.message.as_str())))
        .map(Finding::into_issue)
        .collect();
    (score, issues)
}

// ---------------------------------------------------------------------------
// Shared context

struct Ctx<'a> {
    d: &'a Diagram,
    gap: f64,
    padding: f64,
    has_relative: bool,
}

impl<'a> Ctx<'a> {
    fn new(d: &'a Diagram) -> Self {
        let gap = if d.gap > 0.0 && d.gap.is_finite() {
            d.gap
        } else {
            DEFAULT_GAP
        };
        let padding = if d.padding > 0.0 && d.padding.is_finite() {
            d.padding
        } else {
            DEFAULT_PADDING
        };
        let has_relative = d.nodes.iter().any(|n| {
            ["rightOf", "leftOf", "above", "below", "near"]
                .iter()
                .any(|k| n.props.get(*k).is_some_and(|v| !v.trim().is_empty()))
        });
        Ctx {
            d,
            gap,
            padding,
            has_relative,
        }
    }

    fn node(&self, id: &str) -> Option<&'a Node> {
        self.d.nodes.iter().find(|n| n.id == id)
    }

    /// Go `analyze.go` density: non-container area over the node extents.
    fn density(&self) -> f64 {
        let (min_x, min_y, max_x, max_y) =
            node_extents(&self.d.nodes).unwrap_or((0.0, 0.0, 400.0, 300.0));
        let cw = (max_x - min_x).max(1.0);
        let ch = (max_y - min_y).max(1.0);
        let content: f64 = self
            .d
            .nodes
            .iter()
            .filter(|n| !is_container(&n.kind))
            .map(|n| n.rect.w * n.rect.h)
            .sum();
        content / (cw * ch)
    }

    /// Go `composition.Bounds` horizontal extent (the stack canvas).
    fn canvas(&self) -> Rect {
        let (mut min_x, mut min_y, mut max_x, mut max_y) = (1e9f64, 1e9f64, -1e9f64, -1e9f64);
        let mut expand = |x: f64, y: f64| {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        };
        for n in &self.d.nodes {
            expand(n.rect.x, n.rect.y);
            expand(n.rect.right(), n.rect.bottom());
        }
        for e in &self.d.edges {
            for p in &e.points {
                expand(p.x, p.y);
            }
        }
        if min_x > 1e8 {
            return Rect {
                x: 0.0,
                y: 0.0,
                w: 800.0,
                h: 600.0,
            };
        }
        let pad = self.padding.max(16.0) + CANVAS_PADDING_EXTRA;
        min_x -= pad;
        max_x += pad;
        max_y += pad;
        let header = if !self.d.subtitle.is_empty() {
            108.0
        } else if !self.d.title.is_empty() {
            84.0
        } else {
            pad
        };
        min_y -= header;
        let mut text_w: f64 = 0.0;
        if !self.d.title.is_empty() {
            text_w = text_width_weight(&self.d.title, TITLE_SIZE, Weight::Bold);
        }
        if !self.d.subtitle.is_empty() {
            text_w = text_w.max(text_width_weight(
                &self.d.subtitle,
                SUBTITLE_SIZE,
                Weight::Regular,
            ));
        }
        let required = text_w + CANVAS_TEXT_INSET * 2.0;
        if required > max_x - min_x {
            let center = (min_x + max_x) / 2.0;
            min_x = center - required / 2.0;
            max_x = center + required / 2.0;
        }
        Rect {
            x: min_x,
            y: min_y,
            w: max_x - min_x,
            h: max_y - min_y,
        }
    }

    /// Go `edgeVisibility`: visible fraction per routed edge, rounded to 0.01.
    fn edge_visibility(&self) -> Vec<(usize, f64)> {
        let pad = (self.gap * 0.5).max(10.0);
        self.d
            .edges
            .iter()
            .enumerate()
            .filter(|(_, e)| !e.points.is_empty())
            .map(|(i, e)| {
                let frac = path_visible_fraction(&e.points, &e.from, &e.to, &self.d.nodes, pad);
                (i, (frac * 100.0).round() / 100.0)
            })
            .collect()
    }

    /// Go `model.Node.Layer`: the authored layer, or the resolved column when
    /// relative placement resolved the grid.
    fn layer(&self, n: &Node) -> i32 {
        if self.has_relative && n.column >= 0 {
            return n.column;
        }
        let authored = n
            .props
            .get("at")
            .and_then(|at| at.split(',').next())
            .or_else(|| {
                ["layer", "col", "column"]
                    .iter()
                    .find_map(|k| n.props.get(*k).map(String::as_str))
            });
        authored
            .and_then(|s| s.trim().parse::<f64>().ok())
            .filter(|v| v.is_finite() && *v >= 0.0)
            .map(|v| v.min(f64::from(layout::MAX_GRID_COORDINATE + 1)) as i32)
            .unwrap_or(0)
    }

    /// Go grouping column: `Column`, or `Layer` when no grid slot was assigned.
    fn group_column(&self, n: &Node) -> i32 {
        if n.column < 0 {
            self.layer(n)
        } else {
            n.column
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Plane {
    Annotation,
    Node,
    Other,
}

fn plane(n: &Node) -> Plane {
    match normalize_shape(&n.kind).as_str() {
        "infobox" | "note" | "textbox" => Plane::Annotation,
        _ if is_container(&n.kind) => Plane::Other,
        _ => Plane::Node,
    }
}

fn is_annotation(n: &Node) -> bool {
    plane(n) == Plane::Annotation
}

fn fixed(n: &Node) -> bool {
    let num = |k: &str| {
        n.props
            .get(k)
            .and_then(|s| s.trim().parse::<f64>().ok())
            .is_some_and(f64::is_finite)
    };
    num("x") && num("y")
}

fn allow_overlap(n: &Node) -> bool {
    ["overlap", "allowOverlap", "allow-overlap"]
        .iter()
        .any(|k| {
            n.props.get(*k).is_some_and(|s| {
                let s = s.trim();
                s.eq_ignore_ascii_case("allow") || s.eq_ignore_ascii_case("true")
            })
        })
}

fn count_primary(d: &Diagram) -> usize {
    d.nodes
        .iter()
        .filter(|n| !is_container(&n.kind) && !is_annotation(n))
        .count()
}

fn node_extents(nodes: &[Node]) -> Option<(f64, f64, f64, f64)> {
    if nodes.is_empty() {
        return None;
    }
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (1e9f64, 1e9f64, -1e9f64, -1e9f64);
    for n in nodes {
        min_x = min_x.min(n.rect.x);
        min_y = min_y.min(n.rect.y);
        max_x = max_x.max(n.rect.right());
        max_y = max_y.max(n.rect.bottom());
    }
    Some((min_x, min_y, max_x, max_y))
}

fn rects_overlap(a: Rect, b: Rect, gap: f64) -> bool {
    a.right() + gap > b.x
        && b.right() + gap > a.x
        && a.bottom() + gap > b.y
        && b.bottom() + gap > a.y
}

fn overlap_area(a: Rect, b: Rect) -> f64 {
    let w = a.right().min(b.right()) - a.x.max(b.x);
    let h = a.bottom().min(b.bottom()) - a.y.max(b.y);
    if w <= 0.0 || h <= 0.0 { 0.0 } else { w * h }
}

fn pad_rect(r: Rect, pad: f64) -> Rect {
    Rect {
        x: r.x - pad,
        y: r.y - pad,
        w: r.w + pad * 2.0,
        h: r.h + pad * 2.0,
    }
}

fn edge_key(e: &Edge) -> String {
    format!("{}→{}", e.from, e.to)
}

// ---------------------------------------------------------------------------
// Score

/// Go `scoreAesthetics` overall value.
fn aesthetic_score(ctx: &Ctx, density: f64, visibility: &[(usize, f64)]) -> i32 {
    let edge_avg = if visibility.is_empty() {
        1.0
    } else {
        visibility.iter().map(|(_, v)| v).sum::<f64>() / visibility.len() as f64
    };
    let mut score = 100i32;
    if density < 0.08 {
        score -= 15;
    }
    if density > 0.85 {
        score -= 10;
    }
    if edge_avg < 0.75 {
        score -= ((0.75 - edge_avg) * 40.0) as i32;
    }
    score -= 20 * occlusion_count(ctx.d) as i32;
    score.clamp(0, 100)
}

/// Go `findOcclusions`: overlaps of at least 4px² on the annotation and node planes.
fn occlusion_count(d: &Diagram) -> usize {
    let nodes = projected(d);
    let mut count = 0;
    for i in 0..nodes.len() {
        for j in 0..i {
            if allow_overlap(nodes[i]) || allow_overlap(nodes[j]) {
                continue;
            }
            if overlap_area(nodes[i].rect, nodes[j].rect) >= 4.0 {
                count += 1;
            }
        }
    }
    count
}

/// Annotation then node plane, each in source order (Go `Stack.Project`).
fn projected(d: &Diagram) -> Vec<&Node> {
    let mut out: Vec<&Node> = d
        .nodes
        .iter()
        .filter(|n| plane(n) == Plane::Annotation)
        .collect();
    out.extend(d.nodes.iter().filter(|n| plane(n) == Plane::Node));
    out
}

// ---------------------------------------------------------------------------
// Rules (Go `engineRules` order)

fn rule_collision_plane(ctx: &Ctx, out: &mut Vec<Finding>) {
    let items = projected(ctx.d);
    for i in 0..items.len() {
        for j in i + 1..items.len() {
            let (a, b) = (items[i], items[j]);
            if allow_overlap(a) || allow_overlap(b) || !rects_overlap(a.rect, b.rect, 0.0) {
                continue;
            }
            out.push(
                Finding::new(
                    Severity::Warning,
                    "occluded",
                    format!("plane overlap: {:?} covers {:?} on node/annotation plane", a.id, b.id),
                    "Apply one candidate repair and re-run advise; use overlap=allow only for intentional composition.",
                )
                .nodes(&[&a.id, &b.id])
                .line(b.line),
            );
        }
    }
}

fn rule_text_overflow(ctx: &Ctx, out: &mut Vec<Finding>) {
    for n in &ctx.d.nodes {
        if is_container(&n.kind) {
            continue;
        }
        let (ow, oh) = layout::text_overflow(n);
        if ow < 1.0 && oh < 1.0 {
            continue;
        }
        let cl = layout::content_layout(n);
        out.push(
            Finding::new(
                Severity::Error,
                "text_overflow",
                format!(
                    "node {:?}: content still overflows its silhouette-safe writable region by {:.0}×{:.0} px at {:.1}px text",
                    n.id, ow, oh, cl.font_size
                ),
                "Remove fixed w/h, add a line break, shorten the label, or apply the proposed silhouette-aware size.",
            )
            .nodes(&[&n.id])
            .line(n.line),
        );
    }
}

fn rule_whitespace(ctx: &Ctx, density: f64, out: &mut Vec<Finding>) {
    if density > 0.82 {
        out.push(Finding::new(
            Severity::Warning,
            "dense_layout",
            format!("layout is crowded (density {density:.2}) — hard to scan"),
            "Increase gap/padding, split into slides, or group nodes in lanes.",
        ));
    }
    if density > 0.0 && density < 0.06 && ctx.d.nodes.len() > 3 {
        out.push(Finding::new(
            Severity::Hint,
            "sparse_layout",
            format!("layout is very sparse (density {density:.2})"),
            "Reduce gap, tighten columns, or use a smaller canvas/slide frame.",
        ));
    }
}

/// Go `layout.CompactSuggestion`. Edge crossings come from the router's
/// existing `edge_collision` findings.
fn rule_compact(ctx: &Ctx, findings: &[Issue], out: &mut Vec<Finding>) {
    let d = ctx.d;
    let Some((min_x, min_y, max_x, max_y)) = node_extents(&d.nodes) else {
        return;
    };
    let canvas_area = (max_x - min_x) * (max_y - min_y);
    let node_area: f64 = d
        .nodes
        .iter()
        .filter(|n| normalize_shape(&n.kind) != "lane")
        .map(|n| n.rect.w * n.rect.h)
        .sum();
    if canvas_area > 0.0 {
        let ratio = node_area / canvas_area;
        if ratio < 0.12 {
            out.push(Finding::new(
                Severity::Hint,
                "suggest_compact",
                format!(
                    "diagram uses {:.0}% of canvas — layout is sparse",
                    ratio * 100.0
                ),
                "Reduce gap (e.g. gap: 20), merge layers, or set row values to pack nodes tighter.",
            ));
        }
    }

    let mut col_count: BTreeMap<i32, usize> = BTreeMap::new();
    for n in &d.nodes {
        if !fixed(n) && !is_container(&n.kind) && n.column >= 0 {
            *col_count.entry(n.column).or_default() += 1;
        }
    }
    if col_count.values().any(|&c| c > 1) {
        for (col, _) in col_count.iter().filter(|(_, c)| **c == 1) {
            out.push(Finding::new(
                Severity::Hint,
                "suggest_compact",
                format!("column {col} has only one node"),
                "Assign the same layer to related nodes or use row to stack within a column.",
            ));
        }
    }

    let grid: Vec<&Node> = d
        .nodes
        .iter()
        .filter(|n| !fixed(n) && !is_container(&n.kind))
        .collect();
    let max_layer = grid.iter().map(|n| ctx.layer(n)).max().unwrap_or(0).max(0);
    if !grid.is_empty() && (max_layer as usize) + 1 > grid.len() {
        out.push(Finding::new(
            Severity::Hint,
            "suggest_compact",
            "many distinct layer values widen the diagram horizontally".into(),
            "Reuse layer numbers for parallel branches (same column, different row).",
        ));
    }

    let crossings = findings
        .iter()
        .filter(|i| i.code == "edge_collision" && i.message.contains("(edge_crossing)"))
        .count();
    if crossings >= 2 {
        out.push(Finding::new(
            Severity::Warning,
            "edge_collision",
            format!("{crossings} connector paths cross each other"),
            "Set fromSide/toSide on busy edges, add edge labels for clarity, or reorder layer columns.",
        ));
    }
}

fn rule_hierarchy(ctx: &Ctx, out: &mut Vec<Finding>) {
    let n = count_primary(ctx.d);
    if n >= 6 && ctx.d.title.is_empty() {
        out.push(Finding::new(
            Severity::Hint,
            "weak_hierarchy",
            format!("{n} nodes without a diagram title — viewers lack a focal anchor"),
            "Add title=\"…\" and optional subtitle=\"…\" on the diagram block.",
        ));
    }
}

fn rule_element_budget(ctx: &Ctx, out: &mut Vec<Finding>) {
    let n = count_primary(ctx.d);
    if n > 15 {
        out.push(Finding::new(
            Severity::Warning,
            "too_many_elements",
            format!("{n} primary nodes — architecture views read best with ≤15 elements"),
            "Split into multiple slides, add lanes to group detail, or extract a focused view.",
        ));
    }
}

fn rule_slide_focus(ctx: &Ctx, out: &mut Vec<Finding>) {
    if ctx.d.aspect.is_empty() {
        return;
    }
    let n = count_primary(ctx.d);
    if n > 9 {
        out.push(Finding::new(
            Severity::Warning,
            "slide_crowded",
            format!("slide has {n} nodes — one idea per slide works best with ≤9 shapes"),
            "Move supporting detail to another slide or use infobox for a single callout.",
        ));
    }
}

fn rule_annotations(ctx: &Ctx, out: &mut Vec<Finding>) {
    let ann = ctx.d.nodes.iter().filter(|n| is_annotation(n)).count();
    let flow = ctx
        .d
        .nodes
        .iter()
        .filter(|n| {
            !is_annotation(n) && !matches!(normalize_shape(&n.kind).as_str(), "lane" | "frame")
        })
        .count();
    if flow >= 8 && ann == 0 {
        out.push(Finding::new(
            Severity::Hint,
            "suggest_annotation",
            "complex diagram has no infobox/note — consider a callout for context".into(),
            "Add shape infobox key \"Note\" icon=info subtitle=\"…\" at=col,row or shape tip …",
        ));
    }
    let canvas = ctx.canvas();
    for a in ctx.d.nodes.iter().filter(|n| is_annotation(n)) {
        if blocks_main_flow(ctx, canvas, a) {
            out.push(
                Finding::new(
                    Severity::Warning,
                    "annotation_blocks",
                    format!("annotation {:?} sits on the main left→right flow", a.id),
                    "Move infobox/note to top or bottom row (at=col,lastRow) or a margin column.",
                )
                .nodes(&[&a.id])
                .line(a.line),
            );
        }
    }
}

fn blocks_main_flow(ctx: &Ctx, canvas: Rect, ann: &Node) -> bool {
    if canvas.w < 1.0 {
        return false;
    }
    let cx = ann.rect.cx();
    if cx < canvas.x + canvas.w * 0.25 || cx > canvas.x + canvas.w * 0.75 {
        return false;
    }
    for e in &ctx.d.edges {
        let pts = &e.points;
        for i in 1..pts.len() {
            // Only the segment attached to this annotation may touch it.
            if (i == 1 && e.from == ann.id) || (i == pts.len() - 1 && e.to == ann.id) {
                continue;
            }
            let (a, b) = (pts[i - 1], pts[i]);
            if (a.y - b.y).abs() < 2.0
                && (a.y - ann.rect.cy()).abs() < ctx.gap
                && segment_hits_rect(a, b, ann.rect, ctx.gap * 0.2)
            {
                return true;
            }
        }
    }
    false
}

fn rule_alignment(ctx: &Ctx, out: &mut Vec<Finding>) {
    let tol = (ctx.gap / 4.0).max(6.0);
    let mut by_col: BTreeMap<i32, Vec<&Node>> = BTreeMap::new();
    for n in &ctx.d.nodes {
        if fixed(n) || is_container(&n.kind) {
            continue;
        }
        by_col.entry(ctx.group_column(n)).or_default().push(n);
    }
    for (col, ns) in by_col {
        if ns.len() < 2 {
            continue;
        }
        let (lo, hi) = ns
            .iter()
            .map(|n| n.rect.cx())
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
                (lo.min(x), hi.max(x))
            });
        let span = hi - lo;
        if span > tol * 2.0 {
            let ids: Vec<&str> = ns.iter().map(|n| n.id.as_str()).collect();
            out.push(
                Finding::new(
                    Severity::Warning,
                    "misaligned",
                    format!("column {col} nodes are not vertically aligned ({span:.0}px spread)"),
                    "Use consistent at=col,row within columns; single-row pipelines center automatically.",
                )
                .nodes(&ids),
            );
        }
    }
}

fn rule_content_grid(ctx: &Ctx, out: &mut Vec<Finding>) {
    for n in &ctx.d.nodes {
        if is_container(&n.kind) || n.label.is_empty() {
            continue;
        }
        let cl = layout::content_layout(n);
        let slack_w = n.rect.w - cl.min_w;
        let slack_h = n.rect.h - cl.min_h;
        if slack_w >= 0.0 && slack_h >= 0.0 && (slack_w > 48.0 || slack_h > 40.0) {
            out.push(
                Finding::new(
                    Severity::Hint,
                    "sparse_layout",
                    format!(
                        "node {:?} has {:.0}×{:.0}px unused interior — tight grid fits {:.0}×{:.0}px",
                        n.id, slack_w, slack_h, cl.min_w, cl.min_h
                    ),
                    "Remove fixed w/h or shorten labels so auto sizing packs content on the 4px grid.",
                )
                .nodes(&[&n.id])
                .line(n.line),
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Edge rules

fn explicit_side(e: &Edge, key: &str) -> Option<&'static str> {
    match e.props.get(key)?.trim().to_ascii_lowercase().as_str() {
        "left" => Some("left"),
        "right" => Some("right"),
        "top" => Some("top"),
        "bottom" => Some("bottom"),
        _ => None,
    }
}

/// The border of `r` that `p` lies on: the routed side when the author left
/// the anchor automatic (Go stores the router's choice in the edge).
fn side_at(p: Point, r: Rect) -> &'static str {
    let candidates = [
        ((p.y - r.y).abs(), "top"),
        ((p.x - r.right()).abs(), "right"),
        ((p.y - r.bottom()).abs(), "bottom"),
        ((p.x - r.x).abs(), "left"),
    ];
    candidates
        .iter()
        .fold((f64::INFINITY, "right"), |best, c| {
            if c.0 < best.0 { *c } else { best }
        })
        .1
}

fn horizontal(side: &str) -> bool {
    side == "left" || side == "right"
}

/// Routed sides of an edge: explicit anchors, else the borders its path
/// leaves and enters.
fn routed_sides(e: &Edge, from: &Node, to: &Node) -> (&'static str, &'static str) {
    if let Some([a, b]) = e.sides {
        return (a.as_str(), b.as_str());
    }
    let pts = &e.points;
    let fs = explicit_side(e, "fromSide").unwrap_or_else(|| side_at(pts[0], from.rect));
    let ts = explicit_side(e, "toSide").unwrap_or_else(|| side_at(pts[pts.len() - 1], to.rect));
    (fs, ts)
}

fn stacked_vertically(from: &Node, to: &Node) -> bool {
    let band = from.rect.w.min(to.rect.w) * 0.45 + 12.0;
    if (from.rect.cx() - to.rect.cx()).abs() > band {
        return false;
    }
    let min_h = from.rect.h.min(to.rect.h).max(1.0);
    (from.rect.cy() - to.rect.cy()).abs() > min_h * 0.25
}

fn best_sides(from: &Node, to: &Node) -> (&'static str, &'static str) {
    let dx = to.rect.cx() - from.rect.cx();
    let dy = to.rect.cy() - from.rect.cy();
    if stacked_vertically(from, to) || dy.abs() > dx.abs() * 0.85 {
        return if dy >= 0.0 {
            ("bottom", "top")
        } else {
            ("top", "bottom")
        };
    }
    if dx >= 0.0 {
        ("right", "left")
    } else {
        ("left", "right")
    }
}

fn rule_anchor_sides(ctx: &Ctx, out: &mut Vec<Finding>) {
    for e in ctx.d.edges.iter().filter(|e| e.points.len() >= 2) {
        let explicit_h = |k| explicit_side(e, k).is_some_and(horizontal);
        if !explicit_h("fromSide") && !explicit_h("toSide") {
            continue;
        }
        let (Some(from), Some(to)) = (ctx.node(&e.from), ctx.node(&e.to)) else {
            continue;
        };
        if !stacked_vertically(from, to) {
            continue;
        }
        let (fs, ts) = routed_sides(e, from, to);
        let (ideal_from, ideal_to) = best_sides(from, to);
        let mut f = Finding::new(
            Severity::Warning,
            "edge_side_mismatch",
            format!(
                "edge {} is vertical but uses side anchors ({fs}→{ts}); prefer top/bottom",
                edge_key(e)
            ),
            "Remove fromSide and toSide to let the router choose, or use the facing sides.",
        )
        .nodes(&[&e.from, &e.to])
        .line(e.line);
        f.fix = format!(
            "{} Example: edge {} -> {} fromSide={ideal_from} toSide={ideal_to}",
            f.fix, e.from, e.to
        );
        out.push(f);
    }
}

fn rule_edge_clarity(
    ctx: &Ctx,
    visibility: &[(usize, f64)],
    findings: &[Issue],
    out: &mut Vec<Finding>,
) {
    for &(i, visible) in visibility {
        if visible >= MIN_EDGE_VISIBILITY {
            continue;
        }
        let e = &ctx.d.edges[i];
        out.push(
            Finding::new(
                Severity::Warning,
                "edge_hidden",
                format!("edge {} is ~{:.0}% visible", edge_key(e), visible * 100.0),
                "Set fromSide/toSide, increase gap, or reroute around obstacles.",
            )
            .nodes(&[&e.from, &e.to])
            .line(e.line),
        );
    }
    for e in &ctx.d.edges {
        label_hits_node(ctx, e, findings, out);
    }
    for e in &ctx.d.edges {
        check_edge_arrow(ctx, e, out);
        check_edge_label(ctx, e, out);
    }
    check_arrowhead_clusters(ctx, out);
}

/// Go `edgeLabelHitsNode`, skipped when the router already reported the
/// same label against that node.
fn label_hits_node(ctx: &Ctx, e: &Edge, findings: &[Issue], out: &mut Vec<Finding>) {
    let label = e.label.trim();
    let Some(lb) = e.label_rect else { return };
    if label.is_empty() || simplify(&e.points).len() < 2 {
        return;
    }
    let Some(n) = ctx.d.nodes.iter().find(|n| {
        !is_container(&n.kind) && rects_overlap(lb, n.rect, EDGE_LABEL_OBSTACLE_CLEARANCE)
    }) else {
        return;
    };
    let reported = findings.iter().any(|i| {
        matches!(i.code.as_str(), "edge_label_overlap" | "edge_collision")
            && i.nodes.contains(&e.from)
            && i.nodes.contains(&e.to)
            && (i.nodes.contains(&n.id) || i.message.contains(&format!("({})", n.id)))
    });
    if reported {
        return;
    }
    out.push(
        Finding::new(
            Severity::Warning,
            "edge_collision",
            format!(
                "edge label {:?} on {}→{} overlaps node {:?}",
                label, e.from, e.to, n.id
            ),
            "Increase gap, shorten the label, or move nodes so the label sits on a clear connector segment.",
        )
        .nodes(&[&e.from, &e.to, &n.id])
        .line(e.line),
    );
}

/// Go `checkEdgeArrow`, using the actual sides chosen by the router.
fn check_edge_arrow(ctx: &Ctx, e: &Edge, out: &mut Vec<Finding>) {
    let pts = simplify(&e.points);
    if pts.len() < 2 {
        return;
    }
    let (Some(from), Some(to)) = (ctx.node(&e.from), ctx.node(&e.to)) else {
        return;
    };
    let key = edge_key(e);
    let (start, end) = (pts[0], pts[pts.len() - 1]);
    let direct = dist(start, end);
    let route_len: f64 = pts.windows(2).map(|w| dist(w[0], w[1])).sum();
    if pts.len() >= 4 && direct > 0.0 && route_len > direct * 1.8 + ctx.gap * 2.0 {
        out.push(
            Finding::new(
                Severity::Warning,
                "edge_detour",
                format!(
                    "edge {key} takes a {route_len:.0}px route across a {direct:.0}px direct span with {} bends",
                    pts.len() - 2
                ),
                "Use directionally sensible fromSide/toSide anchors, move blockers, or reorder at= slots to follow the reading direction.",
            )
            .nodes(&[&e.from, &e.to])
            .line(e.line),
        );
    }

    let run = ARROW_HEAD_DEPTH + EDGE_LABEL_CLEAR_RUN;
    let start_approach = point_after_start(&pts, run);
    let prev = point_before_end(&pts, run);
    let (fs, ts) = routed_sides(e, from, to);
    if !exits_side(start, start_approach, fs) || !exits_side(end, prev, ts) {
        out.push(
            Finding::new(
                Severity::Warning,
                "edge_side_mismatch",
                format!("edge {key} route direction does not match its {fs}→{ts} side anchors"),
                "Use side anchors matching the relative positions, or omit fromSide/toSide so the router chooses them.",
            )
            .nodes(&[&e.from, &e.to])
            .line(e.line),
        );
    }

    if let Some(sides) = e.sides {
        let (a, b) = crate::routing::contacts(from, to, sides, start, end);
        let source_gap = dist(start, a);
        let target_gap = dist(end, b);
        let mut detached = |message| {
            out.push(
                Finding::new(
                    Severity::Error,
                    "arrow_detached",
                    message,
                    "Route the connector to the shape border. Check fromSide, toSide and gap.",
                )
                .nodes(&[&e.from, &e.to])
                .line(e.line),
            )
        };
        if source_gap > 1.5 {
            detached(format!(
                "edge {key} starts {source_gap:.0}px from {:?} border",
                e.from
            ))
        }
        if target_gap > 1.5 {
            detached(format!(
                "edge {key} ends {target_gap:.0}px from {:?} border",
                e.to
            ))
        }
        if target_gap > 2.0 {
            detached(format!(
                "edge {key} arrow tip is {target_gap:.0}px from {:?} border",
                e.to
            ))
        }
    }
    let last = dist(end, pts[pts.len() - 2]);
    let visible = (last - ARROW_HEAD_DEPTH).max(0.0);
    if visible < EDGE_LABEL_CLEAR_RUN {
        out.push(
            Finding::new(
                Severity::Warning,
                "arrow_detached",
                format!(
                    "edge {key} has only {visible:.0}px of straight stroke before arrowhead — head may look hooked or floating"
                ),
                "Keep the final 27px approach straight, increase gap, or route into a different target side.",
            )
            .nodes(&[&e.from, &e.to])
            .line(e.line),
        );
    }

    let r = to.rect;
    if end.x > r.x + 2.0 && end.x < r.right() - 2.0 && end.y > r.y + 2.0 && end.y < r.bottom() - 2.0
    {
        let off = (end.x - r.x)
            .min(r.right() - end.x)
            .min(end.y - r.y)
            .min(r.bottom() - end.y);
        out.push(
            Finding::new(
                Severity::Warning,
                "arrow_hidden",
                format!(
                    "edge {key} arrow tip on {:?} sits inside the shape ({off:.0}px off border)",
                    e.to
                ),
                "Routing must end on the target border anchor; check fromSide/toSide and re-run validate.",
            )
            .nodes(&[&e.from, &e.to])
            .line(e.line),
        );
    }
}

/// Go `exitsSide`; entering a side is exiting it from the same anchor.
fn exits_side(a: Point, b: Point, side: &str) -> bool {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    match side {
        "left" => dx < 0.0 && dx.abs() >= dy.abs(),
        "right" => dx > 0.0 && dx.abs() >= dy.abs(),
        "top" => dy < 0.0 && dy.abs() >= dx.abs(),
        "bottom" => dy > 0.0 && dy.abs() >= dx.abs(),
        _ => true,
    }
}

/// Go `checkEdgeLabel` axis drift and pipeline-gap checks. Clearance and
/// title chrome collisions are reported by the router.
fn check_edge_label(ctx: &Ctx, e: &Edge, out: &mut Vec<Finding>) {
    let label = e.label.trim();
    let Some(lb) = e.label_rect else { return };
    let pts = simplify(&e.points);
    if label.is_empty() || pts.len() < 2 || lb.w <= 0.0 {
        return;
    }
    let key = edge_key(e);
    let center = Point {
        x: lb.cx(),
        y: lb.cy(),
    };
    let drift = pts
        .windows(2)
        .map(|w| point_segment_distance(center, w[0], w[1]))
        .fold(f64::INFINITY, f64::min);
    if drift > MAX_LABEL_AXIS_DRIFT {
        out.push(
            Finding::new(
                Severity::Warning,
                "edge_label_off_axis",
                format!("edge label {label:?} on {key} sits {drift:.0}px off the connector"),
                "Labels should center on the connector in the node gap (opaque box over the stroke).",
            )
            .nodes(&[&e.from, &e.to])
            .line(e.line),
        );
    }
    let (Some(from), Some(to)) = (ctx.node(&e.from), ctx.node(&e.to)) else {
        return;
    };
    if pts.len() == 2 && (pts[0].y - pts[1].y).abs() < 1.0 {
        let gap = if from.rect.right() <= to.rect.x {
            to.rect.x - from.rect.right()
        } else if to.rect.right() <= from.rect.x {
            from.rect.x - to.rect.right()
        } else {
            0.0
        };
        if lb.w > gap - 8.0 {
            out.push(
                Finding::new(
                    Severity::Warning,
                    "edge_label_chrome_overlap",
                    format!(
                        "edge label {label:?} on {key} is wider ({:.0}px) than the node gap ({gap:.0}px)",
                        lb.w
                    ),
                    "Shorten the label, increase diagram gap, or remove the label from tight pipelines.",
                )
                .nodes(&[&e.from, &e.to])
                .line(e.line),
            );
        }
    }
}

fn check_arrowhead_clusters(ctx: &Ctx, out: &mut Vec<Finding>) {
    let mut groups: BTreeMap<String, Vec<(String, &Edge, &'static str, Point)>> = BTreeMap::new();
    for e in &ctx.d.edges {
        let pts = simplify(&e.points);
        if pts.len() < 2 {
            continue;
        }
        let tip = pts[pts.len() - 1];
        let side = explicit_side(e, "toSide")
            .or_else(|| ctx.node(&e.to).map(|n| side_at(tip, n.rect)))
            .unwrap_or("");
        groups
            .entry(format!("{}\0{}", e.to, side))
            .or_default()
            .push((edge_key(e), e, side, tip));
    }
    for tips in groups.values_mut() {
        tips.sort_by(|a, b| {
            a.3.x
                .total_cmp(&b.3.x)
                .then(a.3.y.total_cmp(&b.3.y))
                .then_with(|| a.0.cmp(&b.0))
        });
        for pair in tips.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            let distance = dist(a.3, b.3);
            if distance >= MIN_ARROW_TIP_SEPARATION {
                continue;
            }
            out.push(
                Finding::new(
                    Severity::Warning,
                    "arrowhead_cluster",
                    format!(
                        "arrowheads on {:?} {} side are only {distance:.0}px apart ({} and {})",
                        b.1.to, b.2, a.0, b.0
                    ),
                    "Increase the target size or route one edge to an adjacent target side; shared rectangular ports fan out automatically.",
                )
                .nodes(&[&a.0, &b.0, &b.1.to])
                .line(b.1.line),
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Icons

fn icon_pos(n: &Node) -> String {
    ["iconPos", "icon-pos", "iconpos"]
        .iter()
        .find_map(|k| n.props.get(*k))
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "top-left".into())
}

/// Go `ruleIcons` without the catalog lookup (`unknown_icon`).
fn rule_icons(ctx: &Ctx, out: &mut Vec<Finding>) {
    for n in &ctx.d.nodes {
        let icon = n.props.get("icon").map(|s| s.trim()).unwrap_or("");
        if icon.is_empty() || is_container(&n.kind) {
            continue;
        }
        let top_left = icon_pos(n) == "top-left";
        if top_left && n.rect.w < ICON_COLUMN + PAD_X + 24.0 {
            out.push(
                Finding::new(
                    Severity::Warning,
                    "text_overflow",
                    format!(
                        "node {:?} is narrow ({:.0}px) for icon + label — icon may crowd text",
                        n.id, n.rect.w
                    ),
                    "Widen with w=, shorten label, or use iconPos=top on tall cards.",
                )
                .nodes(&[&n.id])
                .line(n.line),
            );
        }
        if top_left && n.label.split('\n').count() > 2 && n.rect.h < 72.0 {
            out.push(
                Finding::new(
                    Severity::Hint,
                    "suggest_annotation",
                    format!(
                        "node {:?} has multi-line label with iconPos=top-left — try iconPos=top",
                        n.id
                    ),
                    "iconPos=top stacks icon above centered label on narrow cards.",
                )
                .nodes(&[&n.id])
                .line(n.line),
            );
        }
        if icon_overlaps_label(n) {
            out.push(
                Finding::new(
                    Severity::Warning,
                    "misaligned",
                    format!("node {:?} icon overlaps label region", n.id),
                    "Increase node size, shorten label, or set iconPos=top.",
                )
                .nodes(&[&n.id])
                .line(n.line),
            );
        }
    }
}

fn icon_overlaps_label(n: &Node) -> bool {
    let cl = layout::content_layout(n);
    let icon = Rect {
        x: n.rect.x + cl.icon_x,
        y: n.rect.y + cl.icon_y,
        w: ICON_SIZE,
        h: ICON_SIZE,
    };
    let fs = if cl.font_size > 0.0 {
        cl.font_size
    } else {
        14.0
    };
    let text_x = |w: f64| {
        if cl.inline_icon {
            n.rect.x + cl.title_x
        } else {
            n.rect.x + cl.writable_x + (cl.writable_w - w) / 2.0
        }
    };
    for (i, line) in n.label.split('\n').enumerate() {
        let w = text_width_weight(line, fs, Weight::Medium);
        let baseline = n.rect.y + cl.title_start_y + i as f64 * cl.title_line_h;
        let text = Rect {
            x: text_x(w),
            y: baseline - fs * 0.8,
            w,
            h: fs,
        };
        if rects_overlap(icon, text, 2.0) {
            return true;
        }
    }
    if cl.has_subtitle {
        let size = if cl.subtitle_size > 0.0 {
            cl.subtitle_size
        } else {
            fs * 0.85
        };
        let w = text_width_weight(&n.subtitle, size, Weight::Regular);
        let baseline = n.rect.y + cl.subtitle_y;
        let text = Rect {
            x: text_x(w),
            y: baseline - size * 0.8,
            w,
            h: size,
        };
        return rects_overlap(icon, text, 2.0);
    }
    false
}

// ---------------------------------------------------------------------------
// Path geometry (Go `internal/geom`)

fn dist(a: Point, b: Point) -> f64 {
    (b.x - a.x).hypot(b.y - a.y)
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

/// Go `SimplifyPath`: drop collinear interior points.
fn simplify(pts: &[Point]) -> Vec<Point> {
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

fn point_after_start(pts: &[Point], distance: f64) -> Point {
    let mut remaining = distance;
    for w in pts.windows(2) {
        let seg = dist(w[0], w[1]);
        if seg < 1e-9 {
            continue;
        }
        if remaining <= seg {
            let t = remaining / seg;
            return Point {
                x: w[0].x + (w[1].x - w[0].x) * t,
                y: w[0].y + (w[1].y - w[0].y) * t,
            };
        }
        remaining -= seg;
    }
    pts[pts.len() - 1]
}

fn point_before_end(pts: &[Point], distance: f64) -> Point {
    let mut remaining = distance;
    for i in (1..pts.len()).rev() {
        let (a, b) = (pts[i - 1], pts[i]);
        let seg = dist(a, b);
        if seg < 1e-9 {
            continue;
        }
        if remaining <= seg {
            let t = remaining / seg;
            return Point {
                x: b.x + (a.x - b.x) * t,
                y: b.y + (a.y - b.y) * t,
            };
        }
        remaining -= seg;
    }
    pts[0]
}

fn point_segment_distance(p: Point, a: Point, b: Point) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let (x, y) = (p.x - a.x, p.y - a.y);
    let len_sq = dx * dx + dy * dy;
    let t = if len_sq > 0.0 {
        ((x * dx + y * dy) / len_sq).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (x - t * dx).hypot(y - t * dy)
}

fn segments_intersect(p1: Point, p2: Point, p3: Point, p4: Point) -> bool {
    let cross =
        |o: Point, a: Point, b: Point| (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x);
    let d1 = cross(p3, p4, p1);
    let d2 = cross(p3, p4, p2);
    let d3 = cross(p1, p2, p3);
    let d4 = cross(p1, p2, p4);
    ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0))
        && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0))
}

/// Go `SegmentHitsRect`.
fn segment_hits_rect(a: Point, b: Point, r: Rect, pad: f64) -> bool {
    let r = pad_rect(r, pad);
    if (a.x < r.x && b.x < r.x)
        || (a.x > r.right() && b.x > r.right())
        || (a.y < r.y && b.y < r.y)
        || (a.y > r.bottom() && b.y > r.bottom())
    {
        return false;
    }
    let inside = |p: Point| p.x >= r.x && p.x <= r.right() && p.y >= r.y && p.y <= r.bottom();
    if inside(a) || inside(b) {
        return true;
    }
    let c = [
        Point { x: r.x, y: r.y },
        Point {
            x: r.right(),
            y: r.y,
        },
        Point {
            x: r.right(),
            y: r.bottom(),
        },
        Point {
            x: r.x,
            y: r.bottom(),
        },
    ];
    (0..4).any(|i| segments_intersect(a, b, c[i], c[(i + 1) % 4]))
}

/// Go `PathVisibleFraction`: share of the polyline outside padded foreign
/// non-container nodes.
fn path_visible_fraction(pts: &[Point], from: &str, to: &str, nodes: &[Node], pad: f64) -> f64 {
    if pts.len() < 2 {
        return 1.0;
    }
    let obstacles: Vec<Rect> = nodes
        .iter()
        .filter(|n| n.id != from && n.id != to && !is_container(&n.kind))
        .map(|n| pad_rect(n.rect, pad * 0.35))
        .collect();
    let (mut hidden, mut total) = (0.0, 0.0);
    for w in pts.windows(2) {
        let len = dist(w[0], w[1]);
        if len < 1e-6 {
            continue;
        }
        total += len;
        let mut spans: Vec<(f64, f64)> = obstacles
            .iter()
            .filter_map(|r| clip_segment(w[0], w[1], *r))
            .collect();
        hidden += union_length(&mut spans) * len;
    }
    if total < 1e-6 {
        return 1.0;
    }
    ((total - hidden) / total).clamp(0.0, 1.0)
}

/// Liang–Barsky parameter range of segment a→b inside the closed rect.
fn clip_segment(a: Point, b: Point, r: Rect) -> Option<(f64, f64)> {
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let mut clip = |p: f64, q: f64| -> bool {
        if p == 0.0 {
            return q >= 0.0;
        }
        let t = q / p;
        if p < 0.0 {
            if t > t1 {
                return false;
            }
            t0 = t0.max(t);
        } else {
            if t < t0 {
                return false;
            }
            t1 = t1.min(t);
        }
        true
    };
    if !clip(-dx, a.x - r.x)
        || !clip(dx, r.right() - a.x)
        || !clip(-dy, a.y - r.y)
        || !clip(dy, r.bottom() - a.y)
    {
        return None;
    }
    (t1 > t0).then_some((t0, t1))
}

fn union_length(spans: &mut [(f64, f64)]) -> f64 {
    if spans.is_empty() {
        return 0.0;
    }
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut start, mut end) = spans[0];
    let mut length = 0.0;
    for &(s, e) in &spans[1..] {
        if s > end {
            length += end - start;
            start = s;
            end = e;
        } else if e > end {
            end = e;
        }
    }
    length + end - start
}

#[cfg(test)]
mod tests;
