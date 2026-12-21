//! Geometry: measured node sizing, grid and relative placement, hybrid/free
//! positioning, alignment, container fitting, nudges and node collision
//! resolution/detection. A port of the Go pipeline in
//! `internal/pipeline/build.go` up to (not including) edge routing.
//!
//! [`place`] writes each node's final `rect`, its resolved grid `column`
//! (`-1` when it has no grid slot: fixed shapes and fitted containers) and
//! `row`. Rendering reads interior text/icon geometry with
//! [`content_layout`], which reproduces the Go engine's stored interior.
use crate::model::{Diagram, Issue, Node, Rect};

mod collision;
mod fonts;
mod grid;
mod measure;
pub(crate) use measure::ILLUSTRATED_ICON_SIZE;

pub use fonts::{Weight, font_bytes, text_advance, text_width_weight};
pub use grid::{ARROW_HEAD_DEPTH, EDGE_LABEL_CLEAR_RUN, edge_label_box, title_offset};
pub use measure::{ContentLayout, is_container, normalize_shape, snap, snap_up};

/// Bound for user-supplied and computed grid indices.
pub use crate::parser::MAX_GRID_COORDINATE;
const MAX_COLLISION_ITERS: usize = 120;
const DEFAULT_GAP: f64 = 28.0;
const DEFAULT_PADDING: f64 = 20.0;
const DEFAULT_FONT_SIZE: f64 = 14.0;

/// Pixel width of one line of Inter text, rounded up like the Go engine.
/// `bold` selects Inter Bold (diagram titles); otherwise Inter Medium, the
/// weight of shape titles and edge labels. Use [`text_width_weight`] for
/// Regular (subtitles, code) or SemiBold (lane labels).
pub fn text_width(text: &str, size: f64, bold: bool) -> f64 {
    let weight = if bold { Weight::Bold } else { Weight::Medium };
    text_width_weight(text, size, weight)
}

/// Where an icon sits inside a shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IconPos {
    #[default]
    TopLeft,
    Top,
    TopRight,
    Center,
    BottomLeft,
    Bottom,
    BottomRight,
}

impl IconPos {
    /// Go `model.ParseIconPosition`; unknown values fall back to top-left.
    pub fn parse(s: &str) -> Self {
        match s {
            "top" | "t" | "north" => Self::Top,
            "top-right" | "topright" | "tr" | "right-top" => Self::TopRight,
            "center" | "centre" | "middle" | "c" => Self::Center,
            "bottom-left" | "bottomleft" | "bl" | "left-bottom" => Self::BottomLeft,
            "bottom" | "b" | "south" => Self::Bottom,
            "bottom-right" | "bottomright" | "br" | "right-bottom" => Self::BottomRight,
            _ => Self::TopLeft,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Relative {
    direction: String,
    target: String,
}

/// Working copy of a node with its parsed author properties.
#[derive(Debug, Clone)]
pub(crate) struct LNode {
    id: String,
    kind: String,
    label: String,
    subtitle: String,
    icon: String,
    icon_pos: IconPos,
    /// Illustrated card: large top icon (internal `illustrated=true` prop).
    illustrated: bool,
    font_size: f64,
    code: String,
    layer: i32,
    row: i32,
    at_set: bool,
    relative: Option<Relative>,
    fixed: bool,
    dx: f64,
    dy: f64,
    allow_overlap: bool,
    parent: String,
    min_w: f64,
    min_h: f64,
    column: i32,
    rect: Rect,
    interior: Option<ContentLayout>,
    line: usize,
}

#[derive(Debug, Clone)]
pub(crate) struct LayoutError {
    message: String,
    fix: String,
    nodes: Vec<String>,
    line: usize,
}

impl LayoutError {
    fn new(message: String, fix: String, nodes: Vec<String>, line: usize) -> Self {
        Self {
            message,
            fix,
            nodes,
            line,
        }
    }

    fn into_issue(self, code: &str) -> Issue {
        Issue {
            code: code.to_string(),
            message: self.message,
            fix: self.fix,
            line: self.line,
            slide_index: 0,
            nodes: self.nodes,
            warning: false,
        }
    }
}

fn prop<'a>(node: &'a Node, keys: &[&str]) -> Option<&'a str> {
    keys.iter()
        .find_map(|k| node.props.get(*k))
        .map(|s| s.trim())
}

fn prop_num(node: &Node, keys: &[&str]) -> Option<f64> {
    prop(node, keys)
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|v| v.is_finite())
}

fn grid_index(s: &str) -> Option<i32> {
    let v = s.trim().parse::<f64>().ok()?;
    if !v.is_finite() || v < 0.0 {
        return None;
    }
    Some(v.min(f64::from(MAX_GRID_COORDINATE + 1)) as i32)
}

const DIRECTIONS: [&str; 5] = ["rightOf", "leftOf", "above", "below", "near"];

impl LNode {
    fn from_node(n: &Node) -> Self {
        Self::read(n, false)
    }
    fn placed(n: &Node) -> Self {
        Self::read(n, true)
    }
    fn read(n: &Node, placed: bool) -> Self {
        let kind = normalize_shape(&n.kind);
        let at = prop(n, &["at"]);
        let mut layer = n.column.max(0);
        let mut row = n.row.max(0);
        // Accept author keys when the parser left the explicit slot at zero.
        if layer == 0 && row == 0 {
            if let Some(at) = at {
                let mut parts = at.split(',');
                layer = parts.next().and_then(grid_index).unwrap_or(0);
                row = parts.next().and_then(grid_index).unwrap_or(0);
            } else {
                layer = prop(n, &["layer", "col", "column"])
                    .and_then(grid_index)
                    .unwrap_or(0);
                row = prop(n, &["row"]).and_then(grid_index).unwrap_or(0);
            }
        }
        let relative = DIRECTIONS.iter().find_map(|d| {
            n.props
                .get(*d)
                .filter(|t| !t.trim().is_empty())
                .map(|t| Relative {
                    direction: (*d).to_string(),
                    target: t.trim().to_string(),
                })
        });
        let x = prop_num(n, &["x"]);
        let y = prop_num(n, &["y"]);
        let fixed = x.is_some() && y.is_some();
        let font_size = prop_num(n, &["fontSize", "font-size", "fontsize"])
            .filter(|v| *v > 0.0)
            .unwrap_or(DEFAULT_FONT_SIZE);
        let mut code = prop(n, &["source", "body"]).unwrap_or("").to_string();
        if kind == "code" && code.is_empty() && n.label.contains('\n') {
            code = n.label.clone();
        }
        let icon = prop(n, &["icon"]).unwrap_or("").to_string();
        let icon_pos = IconPos::parse(prop(n, &["iconPos", "icon-pos", "iconpos"]).unwrap_or(""));
        let illustrated = prop(n, &["illustrated"]) == Some("true")
            && !icon.is_empty()
            && icon_pos == IconPos::Top
            && matches!(kind.as_str(), "box" | "actor");
        let mut node = LNode {
            id: n.id.clone(),
            kind,
            label: n.label.clone(),
            subtitle: n.subtitle.clone(),
            icon,
            icon_pos,
            illustrated,
            font_size,
            code,
            layer,
            row,
            at_set: at.is_some(),
            relative,
            fixed,
            dx: prop_num(n, &["dx"]).unwrap_or(0.0),
            dy: prop_num(n, &["dy"]).unwrap_or(0.0),
            allow_overlap: n.allows_overlap(),
            parent: prop(n, &["parent"]).unwrap_or("").to_string(),
            min_w: prop_num(n, &["w"]).unwrap_or(0.0),
            min_h: prop_num(n, &["h"]).unwrap_or(0.0),
            column: -1,
            rect: Rect::default(),
            interior: None,
            line: n.line,
        };
        if placed {
            node.rect = n.rect;
            node.interior = n.interior;
            return node;
        }
        let (w, h) = measure::fit_size(&node);
        node.rect = Rect {
            x: x.unwrap_or(0.0),
            y: y.unwrap_or(0.0),
            w,
            h,
        };
        if !fixed {
            node.rect.x = 0.0;
            node.rect.y = 0.0;
        }
        node
    }
}

/// Interior text and icon geometry (relative to the node origin) for a placed
/// node, identical to the Go engine's stored `Interior`. Containers and code
/// blocks have no interior grid; this still returns a measured layout for them.
pub fn content_layout(node: &Node) -> ContentLayout {
    if let Some(interior) = node.interior {
        return interior;
    }
    let n = LNode::placed(node);
    measure::build_content_layout(&n, n.rect, true)
}

/// Pixels by which a placed node's label overflows its silhouette-safe region.
pub fn text_overflow(node: &Node) -> (f64, f64) {
    let n = LNode::placed(node);
    measure::overflow(&n)
}

fn ensure_fits(nodes: &mut [LNode]) {
    for n in nodes.iter_mut() {
        let (ow, oh) = measure::overflow(n);
        if ow > 0.0 {
            n.rect.w += ow;
        }
        if oh > 0.0 {
            n.rect.h += oh;
        }
    }
}

fn apply_interiors(nodes: &mut [LNode]) {
    for n in nodes.iter_mut() {
        if is_container(&n.kind) || n.kind == "code" {
            continue;
        }
        n.interior = Some(measure::build_content_layout(n, n.rect, true));
    }
}

fn tighten_to_interior(nodes: &mut [LNode]) {
    const SLACK: f64 = 20.0;
    for n in nodes.iter_mut() {
        if is_container(&n.kind) || n.fixed {
            continue;
        }
        let cl = measure::layout_for(n);
        if cl.min_w <= 0.0 || cl.min_h <= 0.0 {
            continue;
        }
        let target_w = cl.min_w.max(n.min_w);
        let target_h = cl.min_h.max(n.min_h);
        // Keep grid column widths; shrinking without reflowing causes overlaps.
        if n.column < 0 && n.rect.w > target_w + SLACK {
            n.rect.x += (n.rect.w - target_w) / 2.0;
            n.rect.w = target_w;
        }
        if n.rect.h > target_h + SLACK {
            n.rect.h = target_h;
        }
    }
}

/// An explicit nudge moves a node (and a container's whole subtree) after
/// collision-safe layout; any collision it causes is reported, not undone.
fn apply_nudges(nodes: &mut [LNode]) {
    fn shift(nodes: &mut [LNode], parent: &str, dx: f64, dy: f64, depth: usize) {
        if depth > nodes.len() {
            return;
        }
        let kids: Vec<usize> = (0..nodes.len())
            .filter(|&i| nodes[i].parent == parent)
            .collect();
        for i in kids {
            nodes[i].rect.x += dx;
            nodes[i].rect.y += dy;
            let id = nodes[i].id.clone();
            shift(nodes, &id, dx, dy, depth + 1);
        }
    }
    for i in 0..nodes.len() {
        let (dx, dy) = (nodes[i].dx, nodes[i].dy);
        if dx == 0.0 && dy == 0.0 {
            continue;
        }
        nodes[i].rect.x += dx;
        nodes[i].rect.y += dy;
        let id = nodes[i].id.clone();
        shift(nodes, &id, dx, dy, 0);
    }
}

/// Spec-level placement checks the Go parser performs before layout:
/// relative targets must exist, be grid shapes and form no cycle; free layout
/// needs x and y on every shape.
fn validate_placements(nodes: &[LNode], free: bool) -> Vec<Issue> {
    let mut issues = Vec::new();
    let issue = |code: &str, message: String, fix: &str, nodes: Vec<String>, line: usize| Issue {
        code: code.to_string(),
        message,
        fix: fix.to_string(),
        line,
        slide_index: 0,
        nodes,
        warning: false,
    };
    let by_id: std::collections::HashMap<&str, &LNode> =
        nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let parents: std::collections::HashSet<&str> = nodes
        .iter()
        .filter(|n| {
            !n.parent.is_empty()
                && by_id
                    .get(n.parent.as_str())
                    .is_some_and(|p| is_container(&p.kind))
        })
        .map(|n| n.parent.as_str())
        .collect();
    for n in nodes {
        let Some(r) = &n.relative else {
            if free && !n.fixed {
                issues.push(issue(
                    "missing_position",
                    format!("node {:?} missing x/y (layout: free)", n.id),
                    "Add x= and y= to the shape, or use layout=auto with layer/row/at.",
                    vec![n.id.clone()],
                    n.line,
                ));
            }
            continue;
        };
        let target = by_id.get(r.target.as_str());
        if free {
            issues.push(issue(
                "layout_error",
                format!("shape {:?} uses {} in free layout", n.id, r.direction),
                "Use layout=auto or layout=hybrid for relative placement, or replace the relation with x and y.",
                vec![n.id.clone()],
                n.line,
            ));
        } else if target.is_none() {
            issues.push(issue(
                "missing_node",
                format!(
                    "shape {:?} uses {}={} but that shape does not exist on this slide",
                    n.id, r.direction, r.target
                ),
                "Use the case-sensitive id of a grid shape on this slide.",
                vec![n.id.clone(), r.target.clone()],
                n.line,
            ));
        } else if parents.contains(n.id.as_str())
            || parents.contains(r.target.as_str())
            || target.is_some_and(|t| t.fixed)
        {
            issues.push(issue(
                "layout_error",
                format!(
                    "shape {:?} cannot use {}={} because both shapes need grid positions",
                    n.id, r.direction, r.target
                ),
                "Choose grid shapes without x/y. For a fitted group, position its children.",
                vec![n.id.clone(), r.target.clone()],
                n.line,
            ));
        }
    }
    let mut visited = std::collections::HashSet::new();
    for n in nodes {
        if n.relative.is_none() || visited.contains(n.id.as_str()) {
            continue;
        }
        let mut path: Vec<&str> = Vec::new();
        let mut id = n.id.as_str();
        while let Some(rel) = by_id.get(id).and_then(|x| x.relative.as_ref()) {
            if let Some(start) = path.iter().position(|p| *p == id) {
                let cycle: Vec<String> = path[start..].iter().map(|s| s.to_string()).collect();
                issues.push(issue(
                    "layout_error",
                    format!("relative placement cycle: {} -> {}", cycle.join(" -> "), id),
                    "Remove one relative property in this cycle or replace it with at=0,0.",
                    cycle,
                    n.line,
                ));
                break;
            }
            if !visited.insert(id) {
                break;
            }
            path.push(id);
            id = rel.target.as_str();
        }
    }
    issues
}

/// Lay out one diagram or slide in place and report blocking placement
/// problems: layout errors (geometry then stays partial) and node collisions
/// left after resolution (`code = "collision"`). `slide_index` is left at 0.
pub fn place(d: &mut Diagram) -> Vec<Issue> {
    place_with_fix(d, true)
}

/// Disabling automatic resolution preserves all fitting and collision checks.
pub fn place_with_fix(d: &mut Diagram, fix_collisions: bool) -> Vec<Issue> {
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
    let mut nodes: Vec<LNode> = d.nodes.iter().map(LNode::from_node).collect();
    let free = d.layout.eq_ignore_ascii_case("free");
    let mut issues = validate_placements(&nodes, free);
    if !issues.is_empty() {
        write_back(d, &nodes);
        return issues;
    }

    if !free {
        if let Err(e) = grid::grid(&mut nodes, &d.edges, &d.title, &d.subtitle, gap) {
            write_back(d, &nodes);
            return vec![e.into_issue("layout_error")];
        }
        grid::pack_columns(&mut nodes, gap);
    }
    grid::fit_parents(&mut nodes, padding);
    grid::align_rows(&mut nodes);

    let margin = gap / 2.0;
    if fix_collisions {
        let preserve_row = grid::diagram_single_row(&nodes);
        for _ in 0..4 {
            collision::resolve(&mut nodes, margin, MAX_COLLISION_ITERS, preserve_row);
            grid::pack_columns(&mut nodes, gap);
            grid::fit_parents(&mut nodes, padding);
            grid::align_rows(&mut nodes);
        }
    }
    ensure_fits(&mut nodes);
    grid::align_rows(&mut nodes);
    grid::fit_parents(&mut nodes, padding);

    apply_interiors(&mut nodes);
    tighten_to_interior(&mut nodes);
    apply_interiors(&mut nodes);
    grid::align_rows(&mut nodes);
    grid::pack_columns(&mut nodes, gap);
    apply_nudges(&mut nodes);
    grid::fit_parents(&mut nodes, padding);

    for c in collision::find(&nodes, margin) {
        let (a, b) = (&nodes[c.a], &nodes[c.b]);
        let fmt = |v: f64| {
            let s = format!("{v}");
            s.strip_suffix(".0").map(str::to_string).unwrap_or(s)
        };
        let (px, py, vx, vy) = if b.fixed {
            (
                "x",
                "y",
                b.rect.x - b.dx + c.move_b_x,
                b.rect.y - b.dy + c.move_b_y,
            )
        } else {
            ("dx", "dy", b.dx + c.move_b_x, b.dy + c.move_b_y)
        };
        issues.push(Issue {
            code: "collision".to_string(),
            message: format!(
                "nodes {:?} and {:?} overlap or violate minimum clearance (overlap {}x{} px at {},{})",
                a.id,
                b.id,
                fmt(c.overlap.w),
                fmt(c.overlap.h),
                fmt(c.overlap.x),
                fmt(c.overlap.y)
            ),
            fix: format!(
                "Set {px}={} or {py}={} on {:?} (the minimum clearance on that axis), or overlap=allow if the overlap is intentional.",
                fmt(vx),
                fmt(vy),
                b.id
            ),
            line: b.line,
            slide_index: 0,
            nodes: vec![a.id.clone(), b.id.clone()],
            warning: false,
        });
    }
    write_back(d, &nodes);
    issues
}

fn write_back(d: &mut Diagram, nodes: &[LNode]) {
    for (node, placed) in d.nodes.iter_mut().zip(nodes) {
        node.rect = placed.rect;
        node.interior = placed.interior;
        node.column = placed.column;
        node.row = placed.row;
    }
}

#[cfg(test)]
mod tests;
