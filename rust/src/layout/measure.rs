//! Measured node sizing and the silhouette-safe content grid (port of Go
//! `internal/measure` and the writable-region parts of `internal/geom`).
use super::fonts::{Weight, text_width_weight};
use super::{IconPos, LNode};
use crate::model::{Node, Rect, actor_figure, cylinder_rim_ry};

pub const PAD_X: f64 = 28.0;
pub const PAD_Y: f64 = 20.0;
pub const ICON_SIZE: f64 = 20.0;
pub const ICON_PAD: f64 = 12.0;
pub const SNAP_UNIT: f64 = 4.0;
pub const INLINE_ICON_GAP: f64 = 12.0;
pub const SHAPE_BORDER_CLEARANCE: f64 = 6.0;
/// Illustrated cards: a large icon centered above the label.
pub const ILLUSTRATED_ICON_SIZE: f64 = 88.0;
/// Visual gap between the icon's bottom and the label's cap height.
pub const ILLUSTRATED_ICON_GAP: f64 = 10.0;
/// Minimum outer card width for illustrated nodes.
pub const ILLUSTRATED_MIN_W: f64 = 144.0;
/// Equal top/bottom padding inside the writable region.
const ILLUSTRATED_PAD_Y: f64 = 12.0;
/// Gap between the title's descender and the subtitle's cap height.
const ILLUSTRATED_SUB_GAP: f64 = 6.0;
/// Cap-height and descender fractions of the font size (Inter metrics).
const CAP_RATIO: f64 = 0.75;
const DESCENT_RATIO: f64 = 0.25;
const SHAPE_SCANLINES: usize = 48;
const MIN_AUTO_FONT_SIZE: f64 = 10.0;

pub fn snap(v: f64) -> f64 {
    (v / SNAP_UNIT).round() * SNAP_UNIT
}

pub fn snap_up(v: f64) -> f64 {
    (v / SNAP_UNIT).ceil() * SNAP_UNIT
}

fn tw(text: &str, size: f64, weight: Weight) -> f64 {
    text_width_weight(text, size, weight)
}

pub use crate::parser::{is_container, normalize_kind as normalize_shape};

pub fn shape_stroke_width(kind: &str) -> f64 {
    match kind {
        "textbox" | "note" | "infobox" | "lane" => 1.0,
        _ => 1.5,
    }
}

pub use crate::model::ContentLayout;

#[derive(Debug, Clone, Copy)]
struct Pt {
    x: f64,
    y: f64,
}

fn rect_of(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect { x, y, w, h }
}

// ---------------------------------------------------------------------------
// Silhouette (geom/silhouette.go)

impl Node {
    /// The same silhouette used for fitting text, sampled in canvas coordinates.
    pub fn outline(&self) -> Vec<[f64; 2]> {
        shape_outline(&normalize_shape(&self.kind), self.has_icon(), self.rect)
            .into_iter()
            .map(|p| [p.x, p.y])
            .collect()
    }

    fn has_icon(&self) -> bool {
        self.props.get("icon").is_some_and(|s| !s.is_empty())
    }

    /// Disjoint strokes and seams inside the shape, as [x1, y1, x2, y2].
    pub fn internal_lines(&self) -> Vec<[f64; 4]> {
        let r = self.rect;
        let mut lines = Vec::new();
        let ring = match normalize_shape(&self.kind).as_str() {
            "actor" if !self.has_icon() => {
                let g = actor_figure(r, !self.label.is_empty() || !self.subtitle.is_empty());
                lines.extend([
                    [g.center_x, g.shoulder_y, g.center_x, g.hip_y],
                    [g.arm_left, g.arm_y, g.arm_right, g.arm_y],
                    [g.center_x, g.hip_y, g.leg_left, g.foot_y],
                    [g.center_x, g.hip_y, g.leg_right, g.foot_y],
                ]);
                ellipse_outline(g.center_x, g.head_y, g.head_radius, g.head_radius, 24)
            }
            "cylinder" => {
                let ry = cylinder_rim_ry(r.w, r.h);
                ellipse_outline(r.cx(), r.y + ry, r.w / 2., ry, 32)
            }
            "document" => {
                let fold = (r.w * 0.22).min(22.);
                let (x, y) = (r.right() - fold, r.y + fold);
                return vec![[x, r.y, x, y], [x, y, r.right(), y]];
            }
            "note" => {
                let fold = (r.w.min(r.h) * 0.28).min(18.);
                return vec![[r.right() - fold, r.bottom(), r.right(), r.bottom() - fold]];
            }
            "infobox" => return vec![[r.x + 4., r.y, r.x + 4., r.bottom()]],
            _ => return lines,
        };
        lines.extend(
            ring.iter()
                .zip(ring.iter().cycle().skip(1))
                .map(|(a, b)| [a.x, a.y, b.x, b.y]),
        );
        lines
    }
}

fn shape_outline(kind: &str, has_icon: bool, r: Rect) -> Vec<Pt> {
    let p = |x: f64, y: f64| Pt { x, y };
    match kind {
        "ellipse" | "circle" => ellipse_outline(r.cx(), r.cy(), r.w / 2.0, r.h / 2.0, 64),
        "diamond" => vec![
            p(r.cx(), r.y),
            p(r.right(), r.cy()),
            p(r.cx(), r.bottom()),
            p(r.x, r.cy()),
        ],
        "hexagon" => regular_polygon(r, 6, std::f64::consts::PI / 6.0),
        "octagon" => regular_polygon(r, 8, std::f64::consts::PI / 8.0),
        "triangle" => vec![p(r.cx(), r.y), p(r.right(), r.bottom()), p(r.x, r.bottom())],
        "parallelogram" => {
            let skew = r.w * 0.15;
            vec![
                p(r.x + skew, r.y),
                p(r.right(), r.y),
                p(r.right() - skew, r.bottom()),
                p(r.x, r.bottom()),
            ]
        }
        "cylinder" => cylinder_outline(r),
        "cloud" => cloud_outline(r),
        "document" => {
            let fold = (r.w * 0.22).min(22.0);
            vec![
                p(r.x, r.y),
                p(r.right() - fold, r.y),
                p(r.right(), r.y + fold),
                p(r.right(), r.bottom()),
                p(r.x, r.bottom()),
            ]
        }
        "pill" => rounded_rect_outline(r, r.h / 2.0),
        "textbox" => rounded_rect_outline(r, 6.0),
        "note" => rounded_rect_outline(r, 4.0),
        "infobox" => rounded_rect_outline(r, 10.0),
        "lane" => rounded_rect_outline(r, 12.0),
        "frame" => rounded_rect_outline(r, 14.0),
        "actor" => {
            if has_icon {
                rounded_rect_outline(r, 14.0)
            } else {
                Vec::new()
            }
        }
        _ => rounded_rect_outline(r, 12.0),
    }
}

/// Largest rectangle of the requested aspect inside the stroked silhouette.
pub fn writable_rect(n: &LNode, rect: Rect, aspect: f64) -> Rect {
    let r = rect;
    if r.w <= 0.0 || r.h <= 0.0 {
        return Rect::default();
    }
    let aspect = if aspect <= 0.0 || !aspect.is_finite() {
        r.w / r.h
    } else {
        aspect
    };
    let kind = n.kind.as_str();
    let clearance = SHAPE_BORDER_CLEARANCE + shape_stroke_width(kind) / 2.0;
    if n.illustrated {
        // Cards have rectangular interiors. Reserve the same inset on all
        // four sides, independent of how wide or tall the text makes them.
        return rect_of(
            r.x + clearance,
            r.y + clearance,
            (r.w - 2.0 * clearance).max(0.0),
            (r.h - 2.0 * clearance).max(0.0),
        );
    }
    if kind == "actor" && n.icon.is_empty() {
        let figure = actor_figure(r, !n.label.is_empty() || !n.subtitle.is_empty());
        let available = rect_of(
            r.x + clearance,
            figure.foot_y + clearance,
            (r.w - 2.0 * clearance).max(0.0),
            (r.bottom() - clearance - (figure.foot_y + clearance)).max(0.0),
        );
        return fit_rect_aspect(available, aspect);
    }
    let outline = shape_outline(kind, !n.icon.is_empty(), r);
    let (min_y, max_y) = (r.y + clearance, r.bottom() - clearance);
    if min_y >= max_y || outline.len() < 3 {
        return Rect::default();
    }
    let mut spans = [(0.0, 0.0); SHAPE_SCANLINES + 1];
    let mut valid = [false; SHAPE_SCANLINES + 1];
    for i in 0..=SHAPE_SCANLINES {
        let y = min_y + (max_y - min_y) * i as f64 / SHAPE_SCANLINES as f64;
        if let Some((left, right)) = inset_horizontal_span(&outline, y, clearance) {
            spans[i] = (left, right);
            valid[i] = right > left;
        }
    }
    let blocked = shape_interior_obstacles(kind, r, clearance);
    let mut best = Rect::default();
    let mut best_area = 0.0;
    for top in 0..SHAPE_SCANLINES {
        if !valid[top] {
            continue;
        }
        let (mut left, mut right) = spans[top];
        for bottom in top + 1..=SHAPE_SCANLINES {
            if !valid[bottom] {
                break;
            }
            left = left.max(spans[bottom].0);
            right = right.min(spans[bottom].1);
            if right <= left {
                break;
            }
            let top_y = min_y + (max_y - min_y) * top as f64 / SHAPE_SCANLINES as f64;
            let bottom_y = min_y + (max_y - min_y) * bottom as f64 / SHAPE_SCANLINES as f64;
            let (available_w, available_h) = (right - left, bottom_y - top_y);
            let (mut w, mut h) = (available_w, available_w / aspect);
            if h > available_h {
                h = available_h;
                w = available_h * aspect;
            }
            let candidate = rect_of((left + right - w) / 2.0, (top_y + bottom_y - h) / 2.0, w, h);
            if blocked.iter().any(|o| {
                candidate.x < o.right()
                    && candidate.right() > o.x
                    && candidate.y < o.bottom()
                    && candidate.bottom() > o.y
            }) {
                continue;
            }
            let area = w * h;
            if area > best_area {
                best = candidate;
                best_area = area;
            }
        }
    }
    best
}

fn fit_rect_aspect(r: Rect, aspect: f64) -> Rect {
    if r.w <= 0.0 || r.h <= 0.0 {
        return Rect::default();
    }
    let (mut w, mut h) = (r.w, r.w / aspect);
    if h > r.h {
        h = r.h;
        w = r.h * aspect;
    }
    rect_of(r.cx() - w / 2.0, r.cy() - h / 2.0, w, h)
}

fn inset_horizontal_span(outline: &[Pt], y: f64, clearance: f64) -> Option<(f64, f64)> {
    let mut hits: Vec<(f64, f64)> = Vec::with_capacity(4);
    for (i, a) in outline.iter().enumerate() {
        let b = outline[(i + 1) % outline.len()];
        if !((a.y <= y && b.y > y) || (b.y <= y && a.y > y)) {
            continue;
        }
        let t = (y - a.y) / (b.y - a.y);
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let inset = clearance * dx.hypot(dy) / dy.abs();
        hits.push((a.x + t * dx, inset));
    }
    if hits.len() < 2 {
        return None;
    }
    hits.sort_by(|p, q| p.0.total_cmp(&q.0));
    let first = hits[0];
    let last = hits[hits.len() - 1];
    Some((first.0 + first.1, last.0 - last.1))
}

fn shape_interior_obstacles(kind: &str, r: Rect, clearance: f64) -> Vec<Rect> {
    match kind {
        "cylinder" => {
            let ry = cylinder_rim_ry(r.w, r.h);
            vec![rect_of(r.x, r.y, r.w, 2.0 * ry + clearance)]
        }
        "document" => {
            let fold = (r.w * 0.22).min(22.0);
            vec![rect_of(
                r.right() - fold - clearance,
                r.y,
                fold + clearance,
                fold + clearance,
            )]
        }
        "note" => {
            let fold = 18.0f64.min(r.w.min(r.h) * 0.28);
            vec![rect_of(
                r.right() - fold - clearance,
                r.bottom() - fold - clearance,
                fold + clearance,
                fold + clearance,
            )]
        }
        "infobox" => vec![rect_of(r.x, r.y, 4.0 + clearance, r.h)],
        _ => Vec::new(),
    }
}

fn regular_polygon(r: Rect, sides: usize, offset: f64) -> Vec<Pt> {
    (0..sides)
        .map(|i| {
            let a = offset + i as f64 * 2.0 * std::f64::consts::PI / sides as f64;
            Pt {
                x: r.cx() + r.w / 2.0 * a.cos(),
                y: r.cy() + r.h / 2.0 * a.sin(),
            }
        })
        .collect()
}

fn ellipse_outline(cx: f64, cy: f64, rx: f64, ry: f64, steps: usize) -> Vec<Pt> {
    (0..steps)
        .map(|i| {
            let a =
                -std::f64::consts::PI / 2.0 + i as f64 * 2.0 * std::f64::consts::PI / steps as f64;
            Pt {
                x: cx + rx * a.cos(),
                y: cy + ry * a.sin(),
            }
        })
        .collect()
}

fn rounded_rect_outline(r: Rect, radius: f64) -> Vec<Pt> {
    let radius = radius.max(0.0).min(r.w.min(r.h) / 2.0);
    if radius == 0.0 {
        return vec![
            Pt { x: r.x, y: r.y },
            Pt {
                x: r.right(),
                y: r.y,
            },
            Pt {
                x: r.right(),
                y: r.bottom(),
            },
            Pt {
                x: r.x,
                y: r.bottom(),
            },
        ];
    }
    const ARC_STEPS: usize = 6;
    let pi = std::f64::consts::PI;
    let centers = [
        (r.right() - radius, r.y + radius),
        (r.right() - radius, r.bottom() - radius),
        (r.x + radius, r.bottom() - radius),
        (r.x + radius, r.y + radius),
    ];
    let starts = [-pi / 2.0, 0.0, pi / 2.0, pi];
    let mut points = Vec::with_capacity(4 * (ARC_STEPS + 1));
    for (corner, center) in centers.iter().enumerate() {
        for i in 0..=ARC_STEPS {
            let a = starts[corner] + i as f64 * pi / 2.0 / ARC_STEPS as f64;
            points.push(Pt {
                x: center.0 + radius * a.cos(),
                y: center.1 + radius * a.sin(),
            });
        }
    }
    points
}

fn cylinder_outline(r: Rect) -> Vec<Pt> {
    let ry = cylinder_rim_ry(r.w, r.h);
    const STEPS: usize = 16;
    let pi = std::f64::consts::PI;
    let mut points = Vec::with_capacity(STEPS * 2 + 2);
    for i in 0..=STEPS {
        let a = pi + i as f64 * pi / STEPS as f64;
        points.push(Pt {
            x: r.cx() + r.w / 2.0 * a.cos(),
            y: r.y + ry + ry * a.sin(),
        });
    }
    for i in 0..=STEPS {
        let a = i as f64 * pi / STEPS as f64;
        points.push(Pt {
            x: r.cx() + r.w / 2.0 * a.cos(),
            y: r.bottom() - ry + ry * a.sin(),
        });
    }
    points
}

fn cloud_outline(r: Rect) -> Vec<Pt> {
    let point = |x: f64, y: f64| Pt {
        x: r.x + x * r.w,
        y: r.y + y * r.h,
    };
    const CURVES: [[f64; 6]; 12] = [
        [0.0, 0.38, 0.04, 0.30, 0.14, 0.28],
        [0.14, 0.14, 0.26, 0.08, 0.38, 0.15],
        [0.40, 0.06, 0.44, 0.0, 0.50, 0.0],
        [0.57, 0.0, 0.62, 0.06, 0.64, 0.14],
        [0.77, 0.07, 0.91, 0.17, 0.90, 0.32],
        [0.97, 0.35, 1.0, 0.42, 1.0, 0.50],
        [1.0, 0.62, 0.92, 0.72, 0.80, 0.72],
        [0.76, 0.86, 0.64, 0.88, 0.56, 0.82],
        [0.55, 0.92, 0.53, 1.0, 0.50, 1.0],
        [0.45, 1.0, 0.41, 0.91, 0.38, 0.84],
        [0.25, 0.90, 0.10, 0.82, 0.12, 0.68],
        [0.05, 0.64, 0.0, 0.58, 0.0, 0.50],
    ];
    let start = point(0.0, 0.5);
    let mut points = vec![start];
    let mut current = start;
    for c in CURVES {
        let (c1, c2, end) = (point(c[0], c[1]), point(c[2], c[3]), point(c[4], c[5]));
        for step in 1..=8 {
            let t = step as f64 / 8.0;
            let u = 1.0 - t;
            points.push(Pt {
                x: u * u * u * current.x
                    + 3.0 * u * u * t * c1.x
                    + 3.0 * u * t * t * c2.x
                    + t * t * t * end.x,
                y: u * u * u * current.y
                    + 3.0 * u * u * t * c1.y
                    + 3.0 * u * t * t * c2.y
                    + t * t * t * end.y,
            });
        }
        current = end;
    }
    points
}

// ---------------------------------------------------------------------------
// Content grid (measure/content_layout.go)

struct Requirements {
    font_size: f64,
    subtitle_size: f64,
    line_h: f64,
    lines: usize,
    pad_x: f64,
    pad_y: f64,
    top_band: f64,
    bottom_band: f64,
    title_block_h: f64,
    sub_block_h: f64,
    group_w: f64,
    required_w: f64,
    required_h: f64,
    inline: bool,
    top_icon: bool,
    /// Illustrated only: height of icon + gap + visual text block.
    group_h: f64,
}

fn label_lines(label: &str) -> Vec<&str> {
    if label.is_empty() {
        Vec::new()
    } else {
        label.split('\n').collect()
    }
}

fn requirements(n: &LNode, fs: f64) -> Requirements {
    let lines = label_lines(&n.label);
    let mut line_h = snap(fs * 1.25);
    if line_h < fs {
        line_h = fs;
    }
    let pos = n.icon_pos;
    let has_icon = !n.icon.is_empty();
    let stroke = shape_stroke_width(&n.kind);
    let inline = has_icon && pos == IconPos::TopLeft;
    let top_icon = has_icon && matches!(pos, IconPos::Top | IconPos::TopRight);
    let bottom_icon = has_icon
        && matches!(
            pos,
            IconPos::BottomLeft | IconPos::Bottom | IconPos::BottomRight
        );
    let mut pad_x = snap((16.0 - SHAPE_BORDER_CLEARANCE - stroke / 2.0).max(4.0));
    let mut pad_y = snap((12.0 - SHAPE_BORDER_CLEARANCE - stroke / 2.0).max(4.0));
    if inline {
        let clearance = SHAPE_BORDER_CLEARANCE + stroke / 2.0;
        pad_x = snap((PAD_X * 0.85 - clearance).max(4.0));
        pad_y = snap((PAD_Y * 0.8 - clearance).max(4.0));
    }
    let band = snap(ICON_PAD + ICON_SIZE + 8.0);
    let top_band = if top_icon { band } else { 0.0 };
    let bottom_band = if bottom_icon { band } else { 0.0 };
    let subtitle_size = fs * 0.85;
    let title_block_h = lines.len() as f64 * line_h;
    let sub_block_h = if n.subtitle.is_empty() {
        0.0
    } else {
        snap(subtitle_size + 4.0)
    };
    let mut text_block_w: f64 = 0.0;
    for line in &lines {
        text_block_w = text_block_w.max(tw(line, fs, Weight::Medium));
    }
    if !n.subtitle.is_empty() {
        text_block_w = text_block_w.max(tw(&n.subtitle, subtitle_size, Weight::Regular));
    }
    let mut group_w = text_block_w;
    if inline {
        group_w += ICON_SIZE + INLINE_ICON_GAP;
    }
    if n.illustrated {
        return illustrated_requirements(n, fs, line_h, lines.len(), pad_x, text_block_w);
    }
    let required_w = group_w + pad_x * 2.0;
    let mut required_h = pad_y * 2.0 + top_band + title_block_h + sub_block_h + bottom_band;
    if !n.subtitle.is_empty() && !lines.is_empty() {
        let height = fs + snap(title_block_h + 6.0) + subtitle_size * 0.25;
        required_h = required_h.max(top_band + height + bottom_band);
    }
    if inline {
        required_h = required_h.max(ICON_SIZE + pad_y * 2.0);
    }
    Requirements {
        font_size: fs,
        subtitle_size,
        line_h,
        lines: lines.len(),
        pad_x,
        pad_y,
        top_band,
        bottom_band,
        title_block_h,
        sub_block_h,
        group_w,
        required_w: required_w.max(1.0),
        required_h: required_h.max(1.0),
        inline,
        top_icon,
        group_h: 0.0,
    }
}

/// Visual height of the illustrated text block: from the first title cap
/// top to the last descender (title, then subtitle).
fn illustrated_text_h(
    fs: f64,
    subtitle_size: f64,
    line_h: f64,
    lines: usize,
    subtitle: bool,
) -> f64 {
    let mut h = 0.0;
    if lines > 0 {
        h += (lines - 1) as f64 * line_h + fs * (CAP_RATIO + DESCENT_RATIO);
    }
    if subtitle {
        if lines > 0 {
            h += ILLUSTRATED_SUB_GAP;
        }
        h += subtitle_size * (CAP_RATIO + DESCENT_RATIO);
    }
    h
}

fn illustrated_requirements(
    n: &LNode,
    fs: f64,
    line_h: f64,
    lines: usize,
    pad_x: f64,
    text_block_w: f64,
) -> Requirements {
    let subtitle_size = fs * 0.85;
    let has_sub = !n.subtitle.is_empty();
    let text_h = illustrated_text_h(fs, subtitle_size, line_h, lines, has_sub);
    let group_h = ILLUSTRATED_ICON_SIZE
        + if text_h > 0.0 {
            ILLUSTRATED_ICON_GAP + text_h
        } else {
            0.0
        };
    let group_w = text_block_w.max(ILLUSTRATED_ICON_SIZE);
    Requirements {
        font_size: fs,
        subtitle_size,
        line_h,
        lines,
        pad_x,
        pad_y: ILLUSTRATED_PAD_Y,
        top_band: 0.0,
        bottom_band: 0.0,
        title_block_h: lines as f64 * line_h,
        sub_block_h: 0.0,
        group_w,
        required_w: group_w + pad_x * 2.0,
        required_h: group_h + ILLUSTRATED_PAD_Y * 2.0,
        inline: false,
        top_icon: true,
        group_h,
    }
}

fn preferred_font(n: &LNode) -> f64 {
    if n.font_size > 0.0 { n.font_size } else { 14.0 }
}

fn fitted_font_size(n: &LNode, rect: Rect, preferred: f64) -> f64 {
    let fits = |fs: f64| {
        let req = requirements(n, fs);
        let writable = writable_rect(n, rect, req.required_w / req.required_h.max(1.0));
        req.required_w <= writable.w + 0.5 && req.required_h <= writable.h + 0.5
    };
    if preferred >= MIN_AUTO_FONT_SIZE && fits(preferred) {
        return preferred;
    }
    let (mut lo, mut hi) = (
        1i64,
        ((preferred - MIN_AUTO_FONT_SIZE) * 2.0).floor() as i64,
    );
    while hi - lo > 32 {
        let mid = lo + (hi - lo) / 2;
        if fits(preferred - mid as f64 * 0.5) {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    for step in lo..=hi {
        let fs = preferred - step as f64 * 0.5;
        if fits(fs) {
            return fs;
        }
    }
    preferred.min(MIN_AUTO_FONT_SIZE)
}

fn shape_min_h(kind: &str) -> f64 {
    match kind {
        "actor" => 72.0,
        "diamond" | "decision" => 56.0,
        _ => 44.0,
    }
}

fn shape_min_w(kind: &str) -> f64 {
    match kind {
        "actor" => 72.0,
        "infobox" | "callout" => 120.0,
        _ => 80.0,
    }
}

fn fit_shape_for_content(n: &LNode, need_w: f64, need_h: f64) -> (f64, f64) {
    let kind = n.kind.as_str();
    if n.illustrated {
        let inset = SHAPE_BORDER_CLEARANCE * 2.0 + shape_stroke_width(kind);
        return (
            snap_up((need_w + inset).max(ILLUSTRATED_MIN_W)),
            snap_up((need_h + inset).max(shape_min_h(kind))),
        );
    }
    let (mut w, mut h) = (need_w.max(shape_min_w(kind)), need_h.max(shape_min_h(kind)));
    let aspect = need_w / need_h.max(1.0);
    for _ in 0..24 {
        let writable = writable_rect(n, rect_of(0.0, 0.0, w, h), aspect);
        if writable.w > 0.0 && writable.h > 0.0 {
            let scale = (need_w / writable.w).max(need_h / writable.h);
            if scale <= 1.001 {
                return (snap_up(w), snap_up(h));
            }
            w = w * scale + 2.0;
            h = h * scale + 2.0;
            continue;
        }
        w += SNAP_UNIT * 2.0;
        h += SNAP_UNIT * 2.0;
    }
    (snap_up(w), snap_up(h))
}

fn icon_offset_in_rect(pos: IconPos, r: Rect) -> (f64, f64) {
    let (x, y) = match pos {
        IconPos::Top => (r.x + (r.w - ICON_SIZE) / 2.0, r.y + ICON_PAD),
        IconPos::TopRight => (r.right() - ICON_PAD - ICON_SIZE, r.y + ICON_PAD),
        IconPos::Center => (r.x + (r.w - ICON_SIZE) / 2.0, r.y + (r.h - ICON_SIZE) / 2.0),
        IconPos::BottomLeft => (r.x + ICON_PAD, r.bottom() - ICON_PAD - ICON_SIZE),
        IconPos::Bottom => (
            r.x + (r.w - ICON_SIZE) / 2.0,
            r.bottom() - ICON_PAD - ICON_SIZE,
        ),
        IconPos::BottomRight => (
            r.right() - ICON_PAD - ICON_SIZE,
            r.bottom() - ICON_PAD - ICON_SIZE,
        ),
        IconPos::TopLeft => (r.x + ICON_PAD, r.y + (r.h - ICON_SIZE) / 2.0),
    };
    let (x, y) = (snap(x), snap(y));
    (
        r.x.max(x.min(r.right() - ICON_SIZE)),
        r.y.max(y.min(r.bottom() - ICON_SIZE)),
    )
}

/// Go `buildContentLayout`. With `fit_placed`, the font shrinks to fit `rect`.
pub fn build_content_layout(n: &LNode, rect: Rect, fit_placed: bool) -> ContentLayout {
    let preferred = preferred_font(n);
    let placed = fit_placed && rect.w > 0.0 && rect.h > 0.0;
    let font_size = if placed {
        fitted_font_size(n, rect, preferred)
    } else {
        preferred
    };
    let req = requirements(n, font_size);
    let preferred_req = requirements(n, preferred);
    let kind = n.kind.as_str();
    let (min_w, min_h) =
        fit_shape_for_content(n, preferred_req.required_w, preferred_req.required_h);
    let (layout_w, layout_h) = if placed {
        (rect.w, rect.h)
    } else {
        (rect.w.max(min_w), rect.h.max(min_h))
    };
    let mut writable = writable_rect(
        n,
        rect_of(0.0, 0.0, layout_w, layout_h),
        req.required_w / req.required_h.max(1.0),
    );
    if writable.w <= 0.0 || writable.h <= 0.0 {
        writable = rect_of(0.0, 0.0, layout_w, layout_h);
    }
    if n.illustrated {
        return illustrated_layout(n, &req, writable, font_size, min_w, min_h);
    }
    let mut cl = ContentLayout {
        icon_size: ICON_SIZE,
        font_size,
        subtitle_size: req.subtitle_size,
        title_line_h: req.line_h,
        title_lines: req.lines,
        has_subtitle: !n.subtitle.is_empty(),
        inline_icon: req.inline,
        min_w,
        min_h,
        writable_x: writable.x,
        writable_y: writable.y,
        writable_w: writable.w,
        writable_h: writable.h,
        ..ContentLayout::default()
    };
    cl.top_align = !req.inline && (matches!(kind, "infobox" | "note" | "actor") || req.top_icon);
    let text_group_h = req.title_block_h + req.sub_block_h;
    if req.inline {
        let group_h = ICON_SIZE.max(text_group_h);
        let group_left = writable.x + (writable.w - req.group_w) / 2.0;
        let group_top = writable.y + (writable.h - group_h) / 2.0;
        cl.icon_x = writable
            .x
            .max(snap(group_left).min(writable.right() - req.group_w));
        cl.icon_y = snap(group_top + (group_h - ICON_SIZE) / 2.0);
        cl.title_x = cl.icon_x + ICON_SIZE + INLINE_ICON_GAP;
        cl.title_start_y = group_top + (group_h - text_group_h) / 2.0 + req.line_h * 0.75;
    } else {
        cl.title_x = writable.x + req.pad_x;
        if cl.top_align {
            cl.title_start_y = writable.y + req.pad_y + req.top_band + req.line_h * 0.75;
        } else {
            let available_h = writable.h - req.top_band - req.bottom_band;
            cl.title_start_y =
                writable.y + req.top_band + (available_h - text_group_h) / 2.0 + req.line_h * 0.75;
        }
    }
    cl.title_start_y = snap(cl.title_start_y);
    cl.subtitle_x = cl.title_x;
    if cl.has_subtitle {
        cl.subtitle_y = snap(cl.title_start_y + req.lines as f64 * req.line_h + 6.0);
    }
    clamp_text_vertically(&mut cl, &req, writable);
    if !n.icon.is_empty() && !req.inline {
        let (x, y) = icon_offset_in_rect(n.icon_pos, writable);
        cl.icon_x = x;
        cl.icon_y = y;
    }
    cl
}

/// Illustrated card interior: the icon, label and subtitle form one group
/// centered in the writable region, so top and bottom padding match. Values
/// are exact (unsnapped) node-relative coordinates.
fn illustrated_layout(
    n: &LNode,
    req: &Requirements,
    writable: Rect,
    font_size: f64,
    min_w: f64,
    min_h: f64,
) -> ContentLayout {
    let has_subtitle = !n.subtitle.is_empty();
    let group_top = writable.y + ((writable.h - req.group_h) / 2.0).max(0.0);
    let text_top = group_top + ILLUSTRATED_ICON_SIZE + ILLUSTRATED_ICON_GAP;
    let title_start_y = text_top + font_size * CAP_RATIO;
    let subtitle_y = if !has_subtitle {
        0.0
    } else if req.lines > 0 {
        let last_baseline = title_start_y + (req.lines - 1) as f64 * req.line_h;
        last_baseline
            + font_size * DESCENT_RATIO
            + ILLUSTRATED_SUB_GAP
            + req.subtitle_size * CAP_RATIO
    } else {
        text_top + req.subtitle_size * CAP_RATIO
    };
    let title_x = writable.x + req.pad_x;
    ContentLayout {
        icon_x: writable.x + (writable.w - ILLUSTRATED_ICON_SIZE) / 2.0,
        icon_y: group_top,
        icon_size: ILLUSTRATED_ICON_SIZE,
        font_size,
        subtitle_size: req.subtitle_size,
        title_x,
        title_start_y: if req.lines > 0 { title_start_y } else { 0.0 },
        title_line_h: req.line_h,
        title_lines: req.lines,
        subtitle_x: title_x,
        subtitle_y,
        has_subtitle,
        top_align: true,
        inline_icon: false,
        min_w,
        min_h,
        writable_x: writable.x,
        writable_y: writable.y,
        writable_w: writable.w,
        writable_h: writable.h,
    }
}

fn clamp_text_vertically(cl: &mut ContentLayout, req: &Requirements, writable: Rect) {
    if req.lines == 0 && !cl.has_subtitle {
        return;
    }
    let (mut top, mut bottom) = (f64::INFINITY, f64::NEG_INFINITY);
    if req.lines > 0 {
        top = cl.title_start_y - req.font_size;
        let last_baseline = cl.title_start_y + (req.lines - 1) as f64 * req.line_h;
        bottom = last_baseline - req.font_size + req.line_h;
    }
    if cl.has_subtitle {
        let sub_top = cl.subtitle_y - req.subtitle_size;
        let sub_bottom = sub_top + req.subtitle_size * 1.25;
        top = top.min(sub_top);
        bottom = bottom.max(sub_bottom);
    }
    let mut shift = 0.0;
    if top < writable.y {
        shift = writable.y - top;
    }
    if bottom + shift > writable.bottom() {
        shift -= bottom + shift - writable.bottom();
    }
    cl.title_start_y += shift;
    if cl.has_subtitle {
        cl.subtitle_y += shift;
    }
}

/// Interior layout for a node: the stored one when ready, else fitted to its rect.
pub fn layout_for(n: &LNode) -> ContentLayout {
    match n.interior {
        Some(cl) => cl,
        None => build_content_layout(n, n.rect, true),
    }
}

// ---------------------------------------------------------------------------
// Sizing (measure/metrics.go)

const CODE_FONT_SIZE: f64 = 11.0;
const CODE_LINE_H: f64 = 15.0;
const CODE_PAD_X: f64 = 24.0;
const CODE_PAD_Y: f64 = 20.0;

fn code_content_size(n: &LNode) -> (f64, f64) {
    let body = if n.code.is_empty() { &n.label } else { &n.code };
    let lines: Vec<&str> = body.split('\n').collect();
    let mut max_w: f64 = 0.0;
    for line in &lines {
        max_w = max_w.max(tw(
            &crate::model::expand_tabs(line.trim_end_matches('\r')),
            CODE_FONT_SIZE,
            Weight::Regular,
        ));
    }
    let mut h = lines.len() as f64 * CODE_LINE_H + CODE_PAD_Y;
    let mut w = max_w + CODE_PAD_X;
    if !n.label.is_empty() && n.label != *body {
        h += 18.0;
    }
    if w < 200.0 {
        w = 200.0;
    }
    if h < 48.0 {
        h = 48.0;
    }
    (w, h)
}

/// Go `measure.FitSize`: grow to fit text; explicit w/h are minimums.
pub fn fit_size(n: &LNode) -> (f64, f64) {
    if n.kind == "code" {
        let (mut w, mut h) = code_content_size(n);
        if n.min_w > 0.0 && n.min_w > w {
            w = n.min_w;
        }
        if n.min_h > 0.0 && n.min_h > h {
            h = n.min_h;
        }
        return (w, h);
    }
    if n.min_w > 0.0 && n.min_h > 0.0 && (!n.illustrated || n.min_w >= ILLUSTRATED_MIN_W) {
        let rect = rect_of(0.0, 0.0, snap_up(n.min_w), snap_up(n.min_h));
        let font = fitted_font_size(n, rect, preferred_font(n));
        let req = requirements(n, font);
        let writable = writable_rect(n, rect, req.required_w / req.required_h.max(1.0));
        if req.required_w <= writable.w + 0.5 && req.required_h <= writable.h + 0.5 {
            return (rect.w, rect.h);
        }
    }
    let cl = build_content_layout(n, rect_of(0.0, 0.0, 200.0, 120.0), false);
    let (mut w, mut h) = (cl.min_w, cl.min_h);
    if n.min_w > 0.0 && n.min_w > w {
        w = n.min_w;
    }
    if n.min_h > 0.0 && n.min_h > h {
        h = n.min_h;
    }
    (snap_up(w), snap_up(h))
}

fn text_bounds(n: &LNode, cl: &ContentLayout) -> Rect {
    let fs = if cl.font_size > 0.0 {
        cl.font_size
    } else {
        14.0
    };
    let r = n.rect;
    let mut bounds = Rect::default();
    let mut add = |b: Rect| {
        if b.w <= 0.0 || b.h <= 0.0 {
            return;
        }
        if bounds.w == 0.0 || bounds.h == 0.0 {
            bounds = b;
            return;
        }
        let (left, top) = (bounds.x.min(b.x), bounds.y.min(b.y));
        let (right, bottom) = (
            bounds.right().max(b.right()),
            bounds.bottom().max(b.bottom()),
        );
        bounds = rect_of(left, top, right - left, bottom - top);
    };
    for (i, line) in n.label.split('\n').enumerate() {
        if line.is_empty() {
            continue;
        }
        let w = tw(line, fs, Weight::Medium);
        let mut x = r.x + cl.writable_x + (cl.writable_w - w) / 2.0;
        if cl.inline_icon {
            x = r.x + cl.title_x;
        }
        let baseline = r.y + cl.title_start_y + i as f64 * cl.title_line_h;
        add(rect_of(x, baseline - fs, w, cl.title_line_h));
    }
    if cl.has_subtitle && !n.subtitle.is_empty() {
        let sub = if cl.subtitle_size > 0.0 {
            cl.subtitle_size
        } else {
            fs * 0.85
        };
        let w = tw(&n.subtitle, sub, Weight::Regular);
        let mut x = r.x + cl.writable_x + (cl.writable_w - w) / 2.0;
        if cl.inline_icon {
            x = r.x + cl.title_x;
        }
        let baseline = r.y + cl.subtitle_y;
        add(rect_of(x, baseline - sub, w, sub * 1.25));
    }
    bounds
}

/// Pixels by which label content exceeds the writable region (0 = fits).
pub fn overflow(n: &LNode) -> (f64, f64) {
    let cl = layout_for(n);
    let req = requirements(n, cl.font_size);
    let mut over_w = (req.required_w - cl.writable_w).max(0.0);
    let mut over_h = (req.required_h - cl.writable_h).max(0.0);
    let content = text_bounds(n, &cl);
    let safe = rect_of(
        n.rect.x + cl.writable_x,
        n.rect.y + cl.writable_y,
        cl.writable_w,
        cl.writable_h,
    );
    if content.w > 0.0 {
        over_w = over_w.max((safe.x - content.x).max(content.right() - safe.right()));
        over_h = over_h.max((safe.y - content.y).max(content.bottom() - safe.bottom()));
    }
    (over_w, over_h)
}
