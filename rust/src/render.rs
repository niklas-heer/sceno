//! Polished SVG renderer: a port of the Go `render.PolishedSVG` and
//! `PolishedSVGSlide` exports. Output is standalone, escaped SVG with no
//! scripts, external references or embedded fonts (text uses Inter).
//!
//! Paint order (back → front): canvas, title chrome, lanes, frames, edge
//! strokes, annotations, nodes, edge label pills, arrowheads. Every node is
//! wrapped in `<g data-node="ID">` for interactive inspection.

mod color;
pub use color::valid_color;
mod geom;
mod highlight;
mod icons;
mod illustrated;
mod sketch;

pub use sketch::{sketch_page_theme, sketch_svg};

use crate::layout::{ContentLayout, content_layout};
use crate::layout::{Weight, text_advance, text_width, text_width_weight};
use crate::model::expand_tabs;
use crate::model::{Diagram, Edge, Node, Point, Props, Rect};
use std::fmt::Write as _;

const FONT_STACK: &str = "Inter,ui-sans-serif,system-ui,sans-serif";
const TITLE_SIZE: f64 = 28.0;
const SUBTITLE_SIZE: f64 = 14.0;
const LANE_LABEL_SIZE: f64 = 10.0;
const EDGE_LABEL_SIZE: f64 = 11.0;
const EDGE_LABEL_LINE_MULT: f64 = 1.2;
const EDGE_LABEL_PAD_X: f64 = 6.0;
const EDGE_LABEL_PAD_Y: f64 = 2.0;
const CANVAS_TEXT_INSET: f64 = 32.0;
const CANVAS_PADDING_EXTRA: f64 = 20.0;
const HEADER_TITLE_BASELINE: f64 = 36.0;
const HEADER_SUBTITLE_BASELINE: f64 = 64.0;
const HEADER_TITLE_ONLY_HEIGHT: f64 = 84.0;
const HEADER_FULL_HEIGHT: f64 = 108.0;
const RADIUS_CARD: f64 = 8.0;
const RADIUS_SLIDE: f64 = 12.0;
const EDGE_WIDTH: f64 = 1.75;
const EDGE_CORNER: f64 = 10.0;
const ARROW_SIZE: f64 = 9.0;
const CODE_FONT_SIZE: f64 = 11.0;
const CODE_LINE_H: f64 = 15.0;
const CODE_PAD_X: f64 = 12.0;
const CODE_PAD_Y: f64 = 10.0;
// Node defaults the Go spec normalizer writes before rendering. They apply in
// every theme, so a parser that leaves these props empty renders the same.
const NODE_STROKE: &str = "#e2e8f0";
const NOTE_FILL: &str = "#fef9c3";
const TEXTBOX_FILL: &str = "#f8fafc";
const INFOBOX_ACCENT: &str = "#7c3aed";

/// Renders the diagram as export-ready polished SVG. `aspect` `16x9` or
/// `4x3` frames the diagram on a slide; anything else uses the tight canvas.
pub fn svg(d: &Diagram) -> String {
    let paint = Palette::resolve(d);
    let vp = viewport(d);
    let mut b = String::with_capacity(4096 + d.nodes.len() * 600 + d.edges.len() * 400);
    match slide_size(&d.aspect) {
        Some((sw, sh)) => {
            let frame = slide_frame(d, vp, sw, sh);
            let _ = write!(
                b,
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}" data-aspect="{}">"#,
                esc(d.aspect.trim()),
                w = f0(sw),
                h = f0(sh),
            );
            defs(&mut b, &paint);
            let _ = write!(
                b,
                r#"<rect width="{}" height="{}" fill="{}" rx="{}"/>"#,
                f0(sw),
                f0(sh),
                esc(&paint.bg_canvas),
                f0(RADIUS_SLIDE)
            );
            let _ = write!(
                b,
                r#"<g transform="translate({} {}) scale({})" class="slide-content">"#,
                f2(frame.offset_x),
                f2(frame.offset_y),
                fmt_prec(frame.scale, 4)
            );
            content(&mut b, d, vp, &paint);
            b.push_str("</g></svg>");
        }
        None => {
            let _ = write!(
                b,
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{} {} {} {}" width="{}" height="{}">"#,
                f1(vp.x),
                f1(vp.y),
                f1(vp.w),
                f1(vp.h),
                f0(vp.w),
                f0(vp.h)
            );
            defs(&mut b, &paint);
            let _ = write!(
                b,
                r#"<rect width="{}" height="{}" x="{}" y="{}" fill="{}" rx="{}"/>"#,
                f1(vp.w),
                f1(vp.h),
                f1(vp.x),
                f1(vp.y),
                esc(&paint.bg_canvas),
                f0(RADIUS_SLIDE)
            );
            content(&mut b, d, vp, &paint);
            b.push_str("</svg>");
        }
    }
    b
}

// ---------------------------------------------------------------------------
// Palette

#[derive(Debug, Clone)]
struct Palette {
    bg_canvas: String,
    bg_card: String,
    bg_lane: String,
    bg_textbox: String,
    bg_code: String,
    /// Muted surface (`muted`); only page chrome uses it.
    bg_muted: String,
    border: String,
    fg_primary: String,
    fg_secondary: String,
    fg_muted: String,
    /// Brand accent (`accent`); only page chrome uses it.
    accent: String,
    edge_default: String,
    edge_opacity: &'static str,
    shadow: String,
    code_fg: String,
    code_keyword: String,
    code_string: String,
    code_comment: String,
    code_number: String,
}

/// Only validated colors from the SVG palette enter the HTML wrapper.
pub fn page_colors(d: &Diagram) -> (String, String) {
    let t = page_theme(d);
    (t.background, t.foreground)
}

/// Resolved page colors for HTML wrappers around a diagram. Every value is a
/// closed-grammar color literal (`none` becomes `transparent`), so it is safe
/// to write into CSS.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageTheme {
    pub background: String,
    pub foreground: String,
    pub card: String,
    pub border: String,
    pub muted: String,
    pub accent: String,
}

impl PageTheme {
    fn from_palette(p: &Palette) -> Self {
        let css = |c: &str| {
            if c.eq_ignore_ascii_case("none") {
                "transparent".to_string()
            } else {
                c.to_string()
            }
        };
        Self {
            background: css(&p.bg_canvas),
            foreground: css(&p.fg_primary),
            card: css(&p.bg_card),
            border: css(&p.border),
            muted: css(&p.bg_muted),
            accent: css(&p.accent),
        }
    }
}

/// Page colors for polished output, from the theme and its variables.
pub fn page_theme(d: &Diagram) -> PageTheme {
    PageTheme::from_palette(&Palette::resolve(d))
}

impl Palette {
    fn light() -> Self {
        Self {
            bg_canvas: "#fafafa".into(),
            bg_card: "#ffffff".into(),
            bg_lane: "#fafafa".into(),
            bg_textbox: "#f4f4f5".into(),
            bg_code: "#f4f4f5".into(),
            bg_muted: "#f4f4f5".into(),
            border: "#e4e4e7".into(),
            fg_primary: "#09090b".into(),
            fg_secondary: "#52525b".into(),
            fg_muted: "#71717a".into(),
            accent: "#7c3aed".into(),
            edge_default: "#a1a1aa".into(),
            edge_opacity: "0.92",
            shadow: "#09090b".into(),
            code_fg: "#18181b".into(),
            code_keyword: "#7c3aed".into(),
            code_string: "#059669".into(),
            code_comment: "#71717a".into(),
            code_number: "#d97706".into(),
        }
    }

    fn dark() -> Self {
        Self {
            bg_canvas: "#09090b".into(),
            bg_card: "#18181b".into(),
            bg_lane: "#0f0f12".into(),
            bg_textbox: "#27272a".into(),
            bg_code: "#0c0c0e".into(),
            bg_muted: "#27272a".into(),
            border: "#3f3f46".into(),
            fg_primary: "#fafafa".into(),
            fg_secondary: "#d4d4d8".into(),
            fg_muted: "#a1a1aa".into(),
            accent: "#a78bfa".into(),
            edge_default: "#71717a".into(),
            edge_opacity: "0.95",
            shadow: "#000000".into(),
            code_fg: "#e4e4e7".into(),
            code_keyword: "#c4b5fd".into(),
            code_string: "#6ee7b7".into(),
            code_comment: "#71717a".into(),
            code_number: "#fcd34d".into(),
        }
    }

    /// Theme mode from `d.theme`, then diagram props in key order: the
    /// shorthand keys (`background`, `fg`, `card`, …) and `var.NAME`.
    fn resolve(d: &Diagram) -> Self {
        Self::resolve_as(d, d.theme.trim().eq_ignore_ascii_case("dark"))
    }

    /// Like [`Palette::resolve`], starting from the light or dark base.
    fn resolve_as(d: &Diagram, dark: bool) -> Self {
        let mut p = if dark { Self::dark() } else { Self::light() };
        if prop(&d.props, &["style"]) == Some("illustrated") {
            p.bg_canvas = if dark { "#0c1529" } else { "#faf9f4" }.into();
            p.bg_lane = if dark { "#121f38" } else { "#eff3fb" }.into();
            p.bg_card = if dark { "#172541" } else { "#ffffff" }.into();
            p.fg_primary = if dark { "#f5f7ff" } else { "#101932" }.into();
            p.fg_secondary = if dark { "#e1ebff" } else { "#202e4a" }.into();
            p.fg_muted = if dark { "#b4c6e7" } else { "#50617d" }.into();
            p.edge_default = if dark { "#aecaff" } else { "#14264e" }.into();
            p.edge_opacity = "1";
            p.border = if dark { "#455981" } else { "#b4bfd2" }.into();
        }
        let mut transparent = false;
        for (key, value) in &d.props {
            let key = key.trim();
            let value = value.trim();
            match key {
                "transparent" => {
                    transparent |= matches!(value.to_ascii_lowercase().as_str(), "true" | "1")
                }
                "background" | "bg" if value.eq_ignore_ascii_case("transparent") => {
                    transparent = true
                }
                "background" | "bg" | "foreground" | "fg" | "card" | "border" | "muted"
                | "accent" => p.apply_var(key, value),
                _ => {
                    if let Some(name) = key.strip_prefix("var.") {
                        if name.eq_ignore_ascii_case("transparent") {
                            transparent |= matches!(
                                value.to_ascii_lowercase().as_str(),
                                "true" | "1" | "none"
                            );
                        } else {
                            p.apply_var(name, value);
                        }
                    }
                }
            }
        }
        if transparent {
            p.bg_canvas = "none".into();
        }
        p
    }

    fn apply_var(&mut self, key: &str, value: &str) {
        let value = if value == "transparent" {
            "none"
        } else {
            value
        };
        let Some(value) = color::valid_color(value) else {
            return;
        };
        let value = value.to_string();
        match key.trim().to_ascii_lowercase().as_str() {
            "background" | "bg" | "canvas" => self.bg_canvas = value,
            "card" => self.bg_card = value,
            "muted" => self.bg_muted = value,
            "accent" => self.accent = value,
            "lane" => self.bg_lane = value,
            "textbox" => self.bg_textbox = value,
            "code" | "codebg" | "code-background" => self.bg_code = value,
            "border" => self.border = value,
            "foreground" | "fg" | "text" => self.fg_primary = value,
            "muted-foreground" | "mutedfg" | "muted-text" => self.fg_muted = value,
            "edge" => self.edge_default = value,
            "code-fg" | "codefg" => self.code_fg = value,
            "code-keyword" => self.code_keyword = value,
            "code-string" => self.code_string = value,
            "code-comment" => self.code_comment = value,
            "code-number" => self.code_number = value,
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------
// Viewport and slide framing

/// Export viewport: content bounds with balanced padding and title chrome.
fn viewport(d: &Diagram) -> Rect {
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    let mut expand = |x: f64, y: f64| {
        if x.is_finite() && y.is_finite() {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
    };
    for n in &d.nodes {
        expand(n.rect.x, n.rect.y);
        expand(n.rect.right(), n.rect.bottom());
    }
    for e in &d.edges {
        for p in &e.points {
            expand(p.x, p.y);
        }
    }
    if min_x > max_x {
        return Rect {
            x: 0.0,
            y: 0.0,
            w: 800.0,
            h: 600.0,
        };
    }
    let padding = if d.padding.is_finite() {
        d.padding
    } else {
        0.0
    };
    let pad = padding.max(16.0) + CANVAS_PADDING_EXTRA;
    min_x -= pad;
    max_x += pad;
    max_y += pad;
    min_y -= if !d.subtitle.is_empty() {
        HEADER_FULL_HEIGHT
    } else if !d.title.is_empty() {
        HEADER_TITLE_ONLY_HEIGHT
    } else {
        pad
    };
    let mut text_w: f64 = 0.0;
    if !d.title.is_empty() {
        text_w = text_width(&d.title, TITLE_SIZE, true);
    }
    if !d.subtitle.is_empty() {
        text_w = text_w.max(text_width_weight(
            &d.subtitle,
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

fn slide_size(aspect: &str) -> Option<(f64, f64)> {
    match aspect.trim().to_ascii_lowercase().as_str() {
        "16x9" | "16:9" => Some((1920.0, 1080.0)),
        "4x3" | "4:3" => Some((1600.0, 1200.0)),
        _ => None,
    }
}

struct SlideFrame {
    offset_x: f64,
    offset_y: f64,
    scale: f64,
}

/// Keep illustrated card and title sizes stable as the deck gains nodes.
/// Compute once after routing, before any single slide is exported.
pub(crate) fn fit_deck(slides: &mut [Diagram]) {
    if slides.len() < 2 || prop(&slides[0].props, &["style"]) != Some("illustrated") {
        return;
    }
    let scale = slides
        .iter()
        .filter_map(|d| {
            let (w, h) = slide_size(&d.aspect)?;
            Some(slide_frame(d, viewport(d), w, h).scale)
        })
        .reduce(f64::min);
    for slide in slides {
        slide.deck_scale = scale;
    }
}

fn slide_frame(d: &Diagram, content: Rect, sw: f64, sh: f64) -> SlideFrame {
    let pad = if d.title.is_empty() { 72.0 } else { 96.0 };
    let sx = (sw - pad * 2.0) / content.w;
    let sy = (sh - pad * 2.0) / content.h;
    let limit = if prop(&d.props, &["style"]) == Some("illustrated") {
        d.deck_scale.unwrap_or(3.25)
    } else {
        1.2
    };
    let mut scale = sx.min(sy).min(limit);
    if scale.is_nan() || scale <= 0.0 || !scale.is_finite() {
        scale = 1.0;
    }
    let (dw, dh) = (content.w * scale, content.h * scale);
    SlideFrame {
        offset_x: (sw - dw) / 2.0 - content.x * scale,
        offset_y: (sh - dh) / 2.0 - content.y * scale,
        scale,
    }
}

fn defs(b: &mut String, paint: &Palette) {
    let _ = write!(
        b,
        r#"<defs><filter id="shadow" x="-15%" y="-15%" width="130%" height="130%"><feDropShadow dx="0" dy="1" stdDeviation="2" flood-color="{}" flood-opacity="0.06"/></filter></defs>"#,
        esc(&paint.shadow)
    );
}

// ---------------------------------------------------------------------------
// Layers

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Plane {
    Lane,
    Structure,
    Annotation,
    Node,
}

fn plane_for(kind: &str) -> Plane {
    match kind {
        "lane" => Plane::Lane,
        "frame" => Plane::Structure,
        "infobox" | "note" | "textbox" => Plane::Annotation,
        _ => Plane::Node,
    }
}

fn content(b: &mut String, d: &Diagram, vp: Rect, paint: &Palette) {
    if !d.title.is_empty() {
        text_el(
            b,
            &d.title,
            vp.x + CANVAS_TEXT_INSET,
            vp.y + HEADER_TITLE_BASELINE,
            TITLE_SIZE,
            &paint.fg_primary,
            "700",
        );
    }
    if !d.subtitle.is_empty() {
        text_el(
            b,
            &d.subtitle,
            vp.x + CANVAS_TEXT_INSET,
            vp.y + HEADER_SUBTITLE_BASELINE,
            SUBTITLE_SIZE,
            &paint.fg_muted,
            "",
        );
    }
    let views: Vec<NodeView> = d.nodes.iter().map(NodeView::new).collect();
    let paths: Vec<Vec<Point>> = d
        .edges
        .iter()
        .map(|e| geom::simplify_path(&e.points))
        .collect();
    let nodes_on = |b: &mut String, plane: Plane| {
        for v in views.iter().filter(|v| plane_for(v.kind) == plane) {
            node_svg(b, v, paint);
        }
    };
    nodes_on(b, Plane::Lane);
    nodes_on(b, Plane::Structure);
    for (i, (e, pts)) in d.edges.iter().zip(&paths).enumerate() {
        edge_stroke(b, i, e, pts, paint);
    }
    nodes_on(b, Plane::Annotation);
    nodes_on(b, Plane::Node);
    for (i, (e, pts)) in d.edges.iter().zip(&paths).enumerate() {
        edge_label(b, i, e, pts, paint);
    }
    // Arrowheads after nodes so tips meet borders visibly.
    for (i, (e, pts)) in d.edges.iter().zip(&paths).enumerate() {
        let arrow = if prop(&d.props, &["style"]) == Some("illustrated") {
            &paint.edge_default
        } else {
            &paint.fg_muted
        };
        arrow_head(b, i, e, pts, arrow);
    }
}

// ---------------------------------------------------------------------------
// Nodes

struct NodeView<'a> {
    node: &'a Node,
    kind: &'static str,
    icon: &'a str,
    fill: Option<&'a str>,
    stroke: Option<&'a str>,
    accent: Option<&'a str>,
}

impl<'a> NodeView<'a> {
    fn new(node: &'a Node) -> Self {
        let props = &node.props;
        let accent = prop_color(props, &["accent"]).or_else(|| variant_accent(&node.kind));
        Self {
            node,
            kind: canonical_kind(&node.kind),
            icon: prop(props, &["icon"]).unwrap_or(""),
            fill: prop_color(props, &["fill"]),
            stroke: prop_color(props, &["stroke"]),
            accent,
        }
    }
}

fn prop<'a>(props: &'a Props, keys: &[&str]) -> Option<&'a str> {
    keys.iter()
        .find_map(|k| props.get(*k))
        .map(|s| s.as_str())
        .filter(|s| !s.trim().is_empty())
}

fn prop_color<'a>(props: &'a Props, keys: &[&str]) -> Option<&'a str> {
    prop(props, keys).and_then(color::valid_color)
}

fn variant_accent(kind: &str) -> Option<&'static str> {
    match kind.trim().to_ascii_lowercase().as_str() {
        "info" => Some("#3b82f6"),
        "warning" | "warn" => Some("#f59e0b"),
        "tip" | "hint" => Some("#10b981"),
        _ => None,
    }
}

/// Maps KDL aliases to canonical kinds (no-op for already canonical input).
fn canonical_kind(kind: &str) -> &'static str {
    match kind.trim().to_ascii_lowercase().as_str() {
        "" | "box" | "card" | "rect" | "rectangle" | "process" | "subprocess" => "box",
        "actor" | "person" => "actor",
        "ellipse" | "users" => "ellipse",
        "circle" => "circle",
        "lane" | "container" => "lane",
        "textbox" => "textbox",
        "note" | "sticky" | "postit" => "note",
        "infobox" | "callout" | "info" | "warning" | "warn" | "tip" | "hint" => "infobox",
        "diamond" | "decision" => "diamond",
        "hexagon" => "hexagon",
        "octagon" => "octagon",
        "cylinder" | "database" | "db" | "storage-cylinder" => "cylinder",
        "cloud" => "cloud",
        "document" | "doc" => "document",
        "parallelogram" | "input" | "output" | "io" => "parallelogram",
        "triangle" => "triangle",
        "pill" | "terminal" | "start" | "end" | "capsule" | "terminator" => "pill",
        "frame" | "group" => "frame",
        "code" | "codeblock" | "_codeblock" => "code",
        _ => "box",
    }
}

fn node_svg(b: &mut String, v: &NodeView, paint: &Palette) {
    let n = v.node;
    let _ = write!(b, r#"<g data-node="{}">"#, esc(&n.id));
    if v.kind == "code" {
        code_block(b, v, paint);
        b.push_str("</g>");
        return;
    }
    shape_svg(b, v, paint);
    if matches!(v.kind, "lane" | "frame") {
        if !n.label.is_empty() {
            text_el(
                b,
                &n.label,
                n.rect.x + 14.0,
                n.rect.y + 14.0,
                LANE_LABEL_SIZE,
                &paint.fg_muted,
                "600",
            );
        }
        b.push_str("</g>");
        return;
    }
    let needs_layout = !v.icon.is_empty() || !n.label.is_empty() || !n.subtitle.is_empty();
    if needs_layout {
        let cl = content_layout(n);
        let bg = if v.kind == "actor" && v.icon.is_empty() {
            // An unboxed actor has a filled head but its label sits on the canvas.
            color::luminance(&paint.bg_canvas)
        } else {
            color::luminance(v.fill.unwrap_or(&paint.bg_card))
        };
        if !v.icon.is_empty() {
            let x = n.rect.x + cl.icon_x;
            let y = n.rect.y + cl.icon_y;
            let art = if cl.icon_size == crate::layout::ILLUSTRATED_ICON_SIZE {
                illustrated::group(v.icon, x, y, cl.icon_size)
            } else {
                icons::group(
                    v.icon,
                    x,
                    y,
                    cl.icon_size,
                    &esc(color::readable(bg, &paint.fg_secondary)),
                )
            };
            b.push_str(&art);
        }
        node_label(
            b,
            n,
            &cl,
            color::readable(bg, &paint.fg_primary),
            color::readable(bg, &paint.fg_muted),
        );
    }
    b.push_str("</g>");
}

fn node_label(b: &mut String, n: &Node, cl: &ContentLayout, primary: &str, muted: &str) {
    let fs = cl.font_size;
    if !n.label.is_empty() {
        for (i, line) in n.label.split('\n').enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            let tx = if cl.inline_icon {
                n.rect.x + cl.title_x
            } else {
                n.rect.x + cl.writable_x + (cl.writable_w - text_width(line, fs, false)) / 2.0
            };
            let y = n.rect.y + cl.title_start_y + i as f64 * cl.title_line_h;
            text_el(b, line, tx, y, fs, primary, "500");
        }
    }
    node_subtitle(b, n, cl, muted);
}

fn node_subtitle(b: &mut String, n: &Node, cl: &ContentLayout, color: &str) {
    if cl.has_subtitle {
        let size = cl.subtitle_size;
        let sx = if cl.inline_icon {
            n.rect.x + cl.title_x
        } else {
            n.rect.x
                + cl.writable_x
                + (cl.writable_w - text_width_weight(&n.subtitle, size, Weight::Regular)) / 2.0
        };
        text_el(
            b,
            &n.subtitle,
            sx,
            n.rect.y + cl.subtitle_y,
            size,
            color,
            "",
        );
    }
}

fn shape_svg(b: &mut String, v: &NodeView, paint: &Palette) {
    let r = v.node.rect;
    let default_fill = match v.kind {
        "note" => NOTE_FILL,
        "textbox" => TEXTBOX_FILL,
        _ => &paint.bg_card,
    };
    let fill = esc(v.fill.unwrap_or(default_fill));
    let stroke = esc(v.stroke.unwrap_or(NODE_STROKE));
    let lane = esc(&paint.bg_lane);
    let (x, y, w, h) = (f1(r.x), f1(r.y), f1(r.w), f1(r.h));
    match v.kind {
        "actor" if !v.icon.is_empty() => {
            let _ = write!(
                b,
                r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="{fill}" stroke="{stroke}" stroke-width="1.5" rx="14" filter="url(#shadow)"/>"#
            );
        }
        "actor" => actor_svg(b, v.node, &fill, &stroke),
        "ellipse" | "circle" => {
            let _ = write!(
                b,
                r#"<ellipse cx="{}" cy="{}" rx="{}" ry="{}" fill="{fill}" stroke="{stroke}" stroke-width="1.5"/>"#,
                f1(r.cx()),
                f1(r.cy()),
                f1(r.w / 2.0),
                f1(r.h / 2.0)
            );
        }
        "diamond" => polygon(
            b,
            &[
                Point { x: r.cx(), y: r.y },
                Point {
                    x: r.right(),
                    y: r.cy(),
                },
                Point {
                    x: r.cx(),
                    y: r.bottom(),
                },
                Point { x: r.x, y: r.cy() },
            ],
            &fill,
            &stroke,
        ),
        "hexagon" => polygon(
            b,
            &geom::regular_polygon(r, 6, std::f64::consts::PI / 6.0),
            &fill,
            &stroke,
        ),
        "octagon" => polygon(
            b,
            &geom::regular_polygon(r, 8, std::f64::consts::PI / 8.0),
            &fill,
            &stroke,
        ),
        "triangle" => polygon(
            b,
            &[
                Point { x: r.cx(), y: r.y },
                Point {
                    x: r.x,
                    y: r.bottom(),
                },
                Point {
                    x: r.right(),
                    y: r.bottom(),
                },
            ],
            &fill,
            &stroke,
        ),
        "parallelogram" => {
            let s = r.w * 0.15;
            polygon(
                b,
                &[
                    Point { x: r.x + s, y: r.y },
                    Point {
                        x: r.right(),
                        y: r.y,
                    },
                    Point {
                        x: r.right() - s,
                        y: r.bottom(),
                    },
                    Point {
                        x: r.x,
                        y: r.bottom(),
                    },
                ],
                &fill,
                &stroke,
            )
        }
        "cylinder" => cylinder_svg(b, r, &fill, &stroke),
        "cloud" => {
            let (start, curves) = geom::cloud_path(r);
            let mut d = format!("M {} {}", f1(start.x), f1(start.y));
            for [c1, c2, end] in curves {
                let _ = write!(
                    d,
                    " C {} {} {} {} {} {}",
                    f1(c1.x),
                    f1(c1.y),
                    f1(c2.x),
                    f1(c2.y),
                    f1(end.x),
                    f1(end.y)
                );
            }
            let _ = write!(
                b,
                r#"<path d="{d} Z" fill="{fill}" stroke="{stroke}" stroke-width="1.5"/>"#
            );
        }
        "document" => {
            let fold = (r.w * 0.22).min(22.0);
            let _ = write!(
                b,
                r#"<path d="M {x} {y} L {} {y} L {} {} L {} {} L {x} {} Z" fill="{fill}" stroke="{stroke}" stroke-width="1.5"/>"#,
                f1(r.right() - fold),
                f1(r.right()),
                f1(r.y + fold),
                f1(r.right()),
                f1(r.bottom()),
                f1(r.bottom()),
            );
            let _ = write!(
                b,
                r#"<path d="M {} {y} L {} {} L {} {} Z" fill="{}" stroke="{stroke}" stroke-width="1.5"/>"#,
                f1(r.right() - fold),
                f1(r.right()),
                f1(r.y + fold),
                f1(r.right() - fold),
                f1(r.y + fold),
                esc(&paint.bg_textbox),
            );
        }
        "pill" => {
            let _ = write!(
                b,
                r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="{fill}" stroke="{stroke}" stroke-width="1.5" rx="{}"/>"#,
                f1(r.h / 2.0)
            );
        }
        "textbox" => {
            let _ = write!(
                b,
                r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="{fill}" stroke="{stroke}" stroke-width="1" rx="6"/>"#
            );
        }
        "note" => {
            let _ = write!(
                b,
                r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="{fill}" stroke="{stroke}" stroke-width="1" rx="4"/><polygon points="{},{} {},{} {},{}" fill="{fill}"/>"#,
                f1(r.right() - 18.0),
                f1(r.bottom()),
                f1(r.right()),
                f1(r.bottom() - 18.0),
                f1(r.right()),
                f1(r.bottom()),
            );
        }
        "infobox" => {
            let accent = esc(v.accent.unwrap_or(INFOBOX_ACCENT));
            let _ = write!(
                b,
                r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="{fill}" stroke="{stroke}" stroke-width="1" rx="10"/><rect x="{x}" y="{y}" width="4" height="{h}" fill="{accent}" rx="2"/>"#
            );
        }
        "lane" => {
            let _ = write!(
                b,
                r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="{}" stroke="{stroke}" stroke-width="1" stroke-dasharray="6 4" rx="12" opacity="0.95"/>"#,
                lane
            );
        }
        "frame" => {
            let _ = write!(
                b,
                r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="{}" stroke="{stroke}" stroke-width="1.5" rx="14" opacity="0.92"/>"#,
                lane
            );
        }
        _ => {
            let _ = write!(
                b,
                r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="{fill}" stroke="{stroke}" stroke-width="1.5" rx="{}" filter="url(#shadow)"/>"#,
                f0(RADIUS_CARD)
            );
        }
    }
}

fn polygon(b: &mut String, pts: &[Point], fill: &str, stroke: &str) {
    let points: Vec<String> = pts
        .iter()
        .map(|p| format!("{},{}", f1(p.x), f1(p.y)))
        .collect();
    let _ = write!(
        b,
        r#"<polygon points="{}" fill="{fill}" stroke="{stroke}" stroke-width="1.5"/>"#,
        points.join(" ")
    );
}

fn cylinder_svg(b: &mut String, r: Rect, fill: &str, stroke: &str) {
    let ry = geom::cylinder_rim_ry(r.w, r.h);
    let top = r.y + ry;
    let bot = r.bottom() - ry;
    let rx = r.w / 2.0;
    // Lower half-ellipse as two cubics: an arc between exactly opposite
    // endpoints is numerically unstable in some rasterizers.
    const KAPPA: f64 = 0.552_284_749_830_793_6;
    let bottom = format!(
        "C {} {} {} {} {} {} C {} {} {} {} {} {}",
        f3(r.x),
        f3(bot + KAPPA * ry),
        f3(r.cx() - KAPPA * rx),
        f3(r.bottom()),
        f3(r.cx()),
        f3(r.bottom()),
        f3(r.cx() + KAPPA * rx),
        f3(r.bottom()),
        f3(r.right()),
        f3(bot + KAPPA * ry),
        f3(r.right()),
        f3(bot)
    );
    let side = format!(
        "M {} {} L {} {} {bottom} L {} {}",
        f1(r.x),
        f1(top),
        f1(r.x),
        f1(bot),
        f1(r.right()),
        f1(top)
    );
    let _ = write!(
        b,
        r#"<path d="{side} Z" fill="{fill}" stroke="none"/><path d="{side}" fill="none" stroke="{stroke}" stroke-width="1.5"/><ellipse cx="{}" cy="{}" rx="{}" ry="{}" fill="{fill}" stroke="{stroke}" stroke-width="1.5"/>"#,
        f1(r.cx()),
        f1(top),
        f1(rx),
        f1(ry)
    );
}

fn actor_svg(b: &mut String, n: &Node, fill: &str, stroke: &str) {
    let g = geom::actor_figure(n.rect, !n.label.is_empty() || !n.subtitle.is_empty());
    let _ = write!(
        b,
        r#"<circle cx="{}" cy="{}" r="{}" fill="{fill}" stroke="{stroke}" stroke-width="1.5"/>"#,
        f1(g.center_x),
        f1(g.head_y),
        f1(g.head_radius)
    );
    let lines = [
        (g.center_x, g.shoulder_y, g.center_x, g.hip_y),
        (g.arm_left, g.arm_y, g.arm_right, g.arm_y),
        (g.center_x, g.hip_y, g.leg_left, g.foot_y),
        (g.center_x, g.hip_y, g.leg_right, g.foot_y),
    ];
    for (x1, y1, x2, y2) in lines {
        let _ = write!(
            b,
            r#"<line x1="{}" y1="{}" x2="{}" y2="{}" stroke="{stroke}" stroke-width="1.5" stroke-linecap="round"/>"#,
            f1(x1),
            f1(y1),
            f1(x2),
            f1(y2)
        );
    }
}

fn code_block(b: &mut String, v: &NodeView, paint: &Palette) {
    let n = v.node;
    let props = &n.props;
    let body = props
        .get("source")
        .or_else(|| props.get("body"))
        .map(|s| s.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(&n.label);
    let lang = prop(props, &["lang", "language"]).unwrap_or("text");
    let r = n.rect;
    let _ = write!(
        b,
        r#"<rect x="{}" y="{}" width="{}" height="{}" fill="{}" stroke="{}" stroke-width="1" rx="8"/>"#,
        f1(r.x),
        f1(r.y),
        f1(r.w),
        f1(r.h),
        esc(v.fill.unwrap_or(&paint.bg_code)),
        esc(v.stroke.unwrap_or(NODE_STROKE))
    );
    b.push_str(r#"<g xml:space="preserve">"#);
    let header = !n.label.is_empty() && n.label != body;
    if header {
        text_el(
            b,
            &n.label,
            r.x + CODE_PAD_X,
            r.y + 14.0,
            11.0,
            &paint.fg_muted,
            "600",
        );
    }
    let x = r.x + CODE_PAD_X;
    let mut line_y = r.y + CODE_PAD_Y + CODE_FONT_SIZE + if header { 18.0 } else { 0.0 };
    for line in body.split('\n') {
        let line = expand_tabs(line.trim_end_matches('\r'));
        if !line.is_empty() {
            let mut lx = x;
            for (text, kind) in highlight::tokenize(lang, &line) {
                let color = match kind {
                    highlight::Kind::Keyword => &paint.code_keyword,
                    highlight::Kind::Str => &paint.code_string,
                    highlight::Kind::Comment => &paint.code_comment,
                    highlight::Kind::Number => &paint.code_number,
                    highlight::Kind::Plain => &paint.code_fg,
                };
                if !text.trim().is_empty() {
                    text_el(b, &text, lx, line_y, CODE_FONT_SIZE, color, "");
                }
                lx += text_advance(&text, CODE_FONT_SIZE, Weight::Regular);
            }
        }
        line_y += CODE_LINE_H;
    }
    b.push_str("</g>");
}

// ---------------------------------------------------------------------------
// Edges

fn edge_color(e: &Edge) -> Option<&str> {
    prop_color(&e.props, &["color"])
}

fn edge_dashed(e: &Edge) -> bool {
    prop(&e.props, &["dashed"])
        .is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "true" | "1" | "yes"))
}

fn edge_stroke(b: &mut String, i: usize, e: &Edge, pts: &[Point], paint: &Palette) {
    if pts.len() < 2 {
        return;
    }
    let trimmed = geom::simplify_path(&geom::trim_arrow_end(pts));
    if trimmed.len() < 2 {
        return;
    }
    let d = geom::rounded_path_d(&trimmed, EDGE_CORNER, f2);
    let dash = if edge_dashed(e) {
        r#" stroke-dasharray="5 4""#
    } else {
        ""
    };
    let _ = write!(
        b,
        r#"<path data-edge="{i}" d="{}" fill="none" stroke="{}" stroke-width="{}" stroke-opacity="{}" stroke-linejoin="round" stroke-linecap="round"{dash}/>"#,
        esc(&d),
        esc(edge_color(e).unwrap_or(&paint.edge_default)),
        f2(EDGE_WIDTH),
        paint.edge_opacity
    );
}

fn arrow_head(b: &mut String, i: usize, e: &Edge, pts: &[Point], color: &str) {
    let Some((tip, prev)) = geom::arrow_geometry(pts) else {
        return;
    };
    let [t1, t2, t3] = geom::arrow_head_points(prev, tip, ARROW_SIZE);
    let _ = write!(
        b,
        r#"<polygon data-edge-arrow="{i}" points="{},{} {},{} {},{}" fill="{}"/>"#,
        f2(t1.x),
        f2(t1.y),
        f2(t2.x),
        f2(t2.y),
        f2(t3.x),
        f2(t3.y),
        esc(edge_color(e).unwrap_or(color))
    );
}

fn edge_label(b: &mut String, i: usize, e: &Edge, pts: &[Point], paint: &Palette) {
    let label = e.label.trim();
    if label.is_empty() {
        return;
    }
    let lines: Vec<&str> = label.split('\n').collect();
    let line_h = EDGE_LABEL_SIZE * EDGE_LABEL_LINE_MULT;
    let rect = match e.label_rect {
        Some(r) if r.w > 0.0 && r.h > 0.0 && r.x.is_finite() && r.y.is_finite() => r,
        _ => {
            let Some(r) = fallback_label_rect(pts, &lines, line_h) else {
                return;
            };
            r
        }
    };
    let _ = write!(
        b,
        r#"<g data-edge-label="{i}"><rect x="{}" y="{}" width="{}" height="{}" rx="4" fill="{}" stroke="{}" stroke-width="1"/>"#,
        f1(rect.x),
        f1(rect.y),
        f1(rect.w),
        f1(rect.h),
        esc(&paint.bg_card),
        esc(&paint.border)
    );
    let n = lines.len() as f64;
    let block_h = EDGE_LABEL_SIZE * n + (line_h - EDGE_LABEL_SIZE) * (n - 1.0);
    let top = rect.cy() - block_h / 2.0;
    for (li, line) in lines.iter().enumerate() {
        let w = text_width(line, EDGE_LABEL_SIZE, false);
        let baseline = top + EDGE_LABEL_SIZE * 0.82 + li as f64 * line_h;
        text_el(
            b,
            line,
            rect.cx() - w / 2.0,
            baseline,
            EDGE_LABEL_SIZE,
            &paint.fg_muted,
            "500",
        );
    }
    b.push_str("</g>");
}

/// Label pill centered on the longest segment when layout supplied none.
fn fallback_label_rect(pts: &[Point], lines: &[&str], line_h: f64) -> Option<Rect> {
    if pts.len() < 2 {
        return None;
    }
    let mut best = (-1.0, Point::default());
    for w in pts.windows(2) {
        let len = (w[1].x - w[0].x).hypot(w[1].y - w[0].y);
        if len > best.0 {
            best = (
                len,
                Point {
                    x: (w[0].x + w[1].x) / 2.0,
                    y: (w[0].y + w[1].y) / 2.0,
                },
            );
        }
    }
    let text_w = lines
        .iter()
        .map(|l| text_width(l, EDGE_LABEL_SIZE, false))
        .fold(24.0, f64::max);
    let n = lines.len() as f64;
    let w = text_w + EDGE_LABEL_PAD_X * 2.0;
    let h = EDGE_LABEL_SIZE * n + EDGE_LABEL_PAD_Y * 2.0 + (line_h - EDGE_LABEL_SIZE) * (n - 1.0);
    let c = best.1;
    Some(Rect {
        x: c.x - w / 2.0,
        y: c.y - h / 2.0,
        w,
        h,
    })
}

// ---------------------------------------------------------------------------
// Text and formatting

fn text_el(b: &mut String, text: &str, x: f64, y: f64, size: f64, color: &str, weight: &str) {
    let weight = if weight.is_empty() {
        String::new()
    } else {
        format!(r#" font-weight="{}""#, esc(weight))
    };
    let _ = write!(
        b,
        r#"<text x="{}" y="{}" font-family="{FONT_STACK}" font-size="{}" fill="{}"{weight}>{}</text>"#,
        f1(x),
        f1(y),
        trim_num(size),
        esc(color),
        esc(text)
    );
}

/// Escapes text for both text nodes and quoted attributes, dropping
/// characters that XML 1.0 forbids.
fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&#34;"),
            '\'' => out.push_str("&#39;"),
            '\t' | '\n' | '\r' => out.push(c),
            c if (c as u32) < 0x20 || c == '\u{fffe}' || c == '\u{ffff}' => {}
            c => out.push(c),
        }
    }
    out
}

fn fmt_prec(v: f64, prec: usize) -> String {
    let v = if v.is_finite() { v } else { 0.0 };
    let s = format!("{v:.prec$}");
    // Avoid "-0.0" artifacts from tiny negative values.
    if s.starts_with('-') && s[1..].chars().all(|c| c == '0' || c == '.') {
        s[1..].to_string()
    } else {
        s
    }
}

fn f0(v: f64) -> String {
    fmt_prec(v, 0)
}

fn f1(v: f64) -> String {
    fmt_prec(v, 1)
}

fn f2(v: f64) -> String {
    fmt_prec(v, 2)
}

fn f3(v: f64) -> String {
    fmt_prec(v, 3)
}

/// Font sizes keep their fractional fitted value (e.g. 13.5) without noise.
fn trim_num(v: f64) -> String {
    let s = fmt_prec(v, 2);
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Edge, Node};

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect { x, y, w, h }
    }

    fn node(id: &str, kind: &str, label: &str, r: Rect) -> Node {
        Node {
            id: id.into(),
            kind: kind.into(),
            label: label.into(),
            rect: r,
            ..Node::default()
        }
    }

    fn edge(from: &str, to: &str, pts: &[(f64, f64)]) -> Edge {
        Edge {
            from: from.into(),
            to: to.into(),
            points: pts.iter().map(|&(x, y)| Point { x, y }).collect(),
            ..Edge::default()
        }
    }

    fn sample() -> Diagram {
        let mut api = node("api", "box", "API", rect(0.0, 0.0, 160.0, 64.0));
        api.props.insert("icon".into(), "api".into());
        let db = node("db", "cylinder", "Orders DB", rect(260.0, 0.0, 160.0, 80.0));
        let lane = node("lane", "lane", "Backend", rect(-20.0, -30.0, 460.0, 130.0));
        let note = node("n", "note", "Remember", rect(0.0, 120.0, 140.0, 60.0));
        let mut e = edge("api", "db", &[(160.0, 32.0), (260.0, 32.0)]);
        e.label = "writes".into();
        e.label_rect = Some(rect(190.0, 24.0, 40.0, 16.0));
        Diagram {
            title: "Orders".into(),
            subtitle: "Write path".into(),
            layout: "auto".into(),
            nodes: vec![api, db, lane, note],
            edges: vec![e],
            ..Diagram::default()
        }
    }

    /// Minimal well-formedness check: balanced tags and quoted attributes.
    fn assert_well_formed(svg: &str) {
        let mut stack: Vec<String> = Vec::new();
        let mut rest = svg;
        while let Some(start) = rest.find('<') {
            let end = rest[start..].find('>').expect("unterminated tag") + start;
            let tag = &rest[start + 1..end];
            assert!(!tag.contains('<'), "nested '<' in tag: {tag}");
            assert_eq!(tag.matches('"').count() % 2, 0, "unbalanced quotes: {tag}");
            if let Some(name) = tag.strip_prefix('/') {
                assert_eq!(stack.pop().as_deref(), Some(name), "mismatched close");
            } else if !tag.ends_with('/') {
                let name = tag.split_whitespace().next().unwrap().to_string();
                stack.push(name);
            }
            rest = &rest[end + 1..];
        }
        assert!(stack.is_empty(), "unclosed: {stack:?}");
    }

    #[test]
    fn renders_standalone_well_formed_svg() {
        let out = svg(&sample());
        assert!(out.starts_with(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox=""#));
        assert_well_formed(&out);
        for forbidden in [
            "<script",
            "href",
            "@font-face",
            "<style",
            "<image",
            "<foreignObject",
            "http://",
            "https://",
        ] {
            let without_ns = out.replacen("http://www.w3.org/2000/svg", "", 1);
            assert!(!without_ns.contains(forbidden), "{forbidden}");
        }
        assert!(out.contains("font-family=\"Inter,"));
        assert!(out.contains(r#"<g data-node="api">"#));
        assert!(out.contains(r#"<g data-node="db">"#));
        assert!(out.contains(r#"<g data-node="lane">"#));
    }

    #[test]
    fn viewport_includes_padding_and_header() {
        let d = sample();
        let vp = viewport(&d);
        assert_eq!(vp.x, -20.0 - 36.0);
        assert_eq!(vp.y, -30.0 - HEADER_FULL_HEIGHT);
        assert_eq!(vp.right(), 440.0 + 36.0);
        assert_eq!(vp.bottom(), 180.0 + 36.0);
        let out = svg(&d);
        assert!(out.contains(&format!(
            r#"viewBox="{} {} {} {}" width="{}" height="{}""#,
            f1(vp.x),
            f1(vp.y),
            f1(vp.w),
            f1(vp.h),
            f0(vp.w),
            f0(vp.h)
        )));
    }

    #[test]
    fn empty_diagram_uses_default_canvas() {
        let out = svg(&Diagram::default());
        assert!(out.contains(r#"viewBox="0.0 0.0 800.0 600.0""#));
        assert_well_formed(&out);
    }

    #[test]
    fn slide_aspects_frame_and_scale_content() {
        let mut d = sample();
        d.aspect = "16x9".into();
        let out = svg(&d);
        assert!(out.contains(r#"viewBox="0 0 1920 1080" width="1920" height="1080""#));
        assert!(out.contains(r#"class="slide-content""#));
        let vp = viewport(&d);
        let frame = slide_frame(&d, vp, 1920.0, 1080.0);
        assert!(
            (frame.scale - 1.2).abs() < 1e-9,
            "small diagrams cap at 1.2x"
        );
        let cx = frame.offset_x + (vp.x + vp.w / 2.0) * frame.scale;
        assert!((cx - 960.0).abs() < 1e-6, "content is centered");
        d.aspect = "4x3".into();
        assert!(svg(&d).contains(r#"viewBox="0 0 1600 1200""#));
        assert_well_formed(&svg(&d));
    }

    #[test]
    fn large_slide_content_scales_down() {
        let mut d = sample();
        d.nodes[0].rect = rect(0.0, 0.0, 6000.0, 64.0);
        let vp = viewport(&d);
        let frame = slide_frame(&d, vp, 1920.0, 1080.0);
        assert!(frame.scale < 1.0);
        assert!(vp.w * frame.scale <= 1920.0 - 2.0 * 96.0 + 1e-6);
    }

    #[test]
    fn paint_order_follows_planes() {
        let out = svg(&sample());
        let pos = |needle: &str| {
            out.find(needle)
                .unwrap_or_else(|| panic!("missing {needle}"))
        };
        let title = pos(">Orders<");
        let lane = pos(r#"data-node="lane""#);
        let stroke = pos(r#"<path data-edge="0""#);
        let note = pos(r#"data-node="n""#);
        let api = pos(r#"data-node="api""#);
        let label = pos(r#"data-edge-label="0""#);
        let arrow = pos(r#"data-edge-arrow="0""#);
        assert!(title < lane && lane < stroke && stroke < note && note < api);
        assert!(api < label && label < arrow);
    }

    #[test]
    fn edge_uses_label_rect_and_border_tip() {
        let out = svg(&sample());
        assert!(out.contains(r#"<rect x="190.0" y="24.0" width="40.0" height="16.0" rx="4""#));
        assert!(
            out.contains(r#"points="260.00,32.00 "#),
            "tip on target border"
        );
        assert!(
            out.contains("M 160.00 32.00 L 251.00 32.00"),
            "stroke stops before head"
        );
    }

    #[test]
    fn edge_label_falls_back_to_longest_segment() {
        let mut d = sample();
        d.edges[0].label_rect = None;
        let out = svg(&d);
        assert!(out.contains(r#"data-edge-label="0""#));
        assert_well_formed(&out);
    }

    #[test]
    fn dashed_colored_edges_and_invalid_colors() {
        let mut d = sample();
        d.edges[0].props.insert("dashed".into(), "true".into());
        d.edges[0].props.insert("color".into(), "#ef4444".into());
        let out = svg(&d);
        assert!(out.contains(r##"stroke="#ef4444""##) && out.contains(r#"stroke-dasharray="5 4""#));
        assert!(
            out.contains(r##"fill="#ef4444"/>"##),
            "arrowhead uses edge color"
        );
        d.edges[0]
            .props
            .insert("color".into(), "red\"/><script>alert(1)</script>".into());
        d.nodes[0]
            .props
            .insert("fill".into(), "url(https://evil)".into());
        let out = svg(&d);
        assert!(!out.contains("script") && !out.contains("evil"));
        assert!(out.contains(r##"stroke="#a1a1aa""##));
    }

    #[test]
    fn escapes_user_text_and_ids() {
        let mut d = sample();
        d.title = "<b>\"T&C\"</b>\u{1}".into();
        d.nodes[0].id = "a\"><script>".into();
        d.nodes[0].label = "x < y & 'z'".into();
        d.edges[0].label = "<i>".into();
        let out = svg(&d);
        assert_well_formed(&out);
        assert!(out.contains("&lt;b&gt;&#34;T&amp;C&#34;&lt;/b&gt;<"));
        assert!(out.contains(r#"data-node="a&#34;&gt;&lt;script&gt;""#));
        assert!(out.contains("x &lt; y &amp; &#39;z&#39;"));
        assert!(!out.contains('\u{1}'));
    }

    #[test]
    fn dark_and_transparent_themes() {
        let mut d = sample();
        d.theme = "dark".into();
        let out = svg(&d);
        assert!(out.contains(r##"fill="#09090b" rx="12""##));
        assert!(out.contains(r##"fill="#18181b""##));
        d.props.insert("background".into(), "transparent".into());
        assert!(svg(&d).contains(r#"fill="none" rx="12""#));
        let mut d = sample();
        d.props.insert("card".into(), "#101010".into());
        d.props.insert("var.edge".into(), "#00ff00".into());
        d.props.insert("accent".into(), "bogus;".into());
        let out = svg(&d);
        assert!(out.contains(r##"fill="#101010""##) && out.contains(r##"stroke="#00ff00""##));
        assert!(!out.contains("bogus"));
    }

    #[test]
    fn page_theme_resolves_aliases_and_rejects_unsafe_values() {
        let t = page_theme(&sample());
        assert_eq!(
            t,
            PageTheme {
                background: "#fafafa".into(),
                foreground: "#09090b".into(),
                card: "#ffffff".into(),
                border: "#e4e4e7".into(),
                muted: "#f4f4f5".into(),
                accent: "#7c3aed".into(),
            }
        );
        let mut d = sample();
        d.theme = "dark".into();
        d.props.insert("var.foreground".into(), "#eeeeee".into());
        d.props.insert("muted".into(), "#222222".into());
        d.props
            .insert("var.accent".into(), "hsl(270, 80%, 70%)".into());
        d.props.insert("var.card".into(), "transparent".into());
        d.props.insert("border".into(), "#000;}body{".into());
        d.props.insert("transparent".into(), "true".into());
        let t = page_theme(&d);
        assert_eq!(t.background, "transparent");
        assert_eq!(t.foreground, "#eeeeee");
        assert_eq!(t.card, "transparent");
        assert_eq!(t.border, "#3f3f46");
        assert_eq!(t.muted, "#222222");
        assert_eq!(t.accent, "hsl(270, 80%, 70%)");
        // Page-only slots never reach the polished SVG.
        let mut plain = sample();
        plain.props.insert("muted".into(), "#123456".into());
        plain.props.insert("accent".into(), "#654321".into());
        assert_eq!(svg(&plain), svg(&sample()));
    }

    #[test]
    fn every_shape_kind_renders() {
        let kinds = [
            "box",
            "ellipse",
            "circle",
            "actor",
            "textbox",
            "note",
            "infobox",
            "diamond",
            "hexagon",
            "octagon",
            "cylinder",
            "cloud",
            "document",
            "parallelogram",
            "triangle",
            "pill",
            "lane",
            "frame",
            "code",
            "mystery",
        ];
        let nodes: Vec<Node> = kinds
            .iter()
            .enumerate()
            .map(|(i, k)| {
                let mut n = node(k, k, "Label", rect(i as f64 * 200.0, 0.0, 160.0, 96.0));
                n.subtitle = "detail".into();
                n
            })
            .collect();
        let d = Diagram {
            nodes,
            ..Diagram::default()
        };
        let out = svg(&d);
        assert_well_formed(&out);
        for k in kinds {
            assert!(out.contains(&format!(r#"data-node="{k}""#)), "{k}");
        }
        assert!(out.contains("<ellipse") && out.contains("<polygon") && out.contains(" C "));
        assert!(out.contains(r#"stroke-dasharray="6 4""#), "lane is dashed");
        assert!(out.contains("<line"), "actor stick figure");
    }

    #[test]
    fn info_variants_and_actor_icons() {
        let mut info = node("i", "info", "Heads up", rect(0.0, 0.0, 180.0, 70.0));
        info.props.insert("icon".into(), "info".into());
        let mut actor = node("u", "actor", "User", rect(200.0, 0.0, 96.0, 96.0));
        actor.props.insert("icon".into(), "user".into());
        actor.props.insert("iconPos".into(), "top".into());
        let d = Diagram {
            nodes: vec![info, actor],
            ..Diagram::default()
        };
        let out = svg(&d);
        assert!(out.contains(r##"fill="#3b82f6" rx="2""##));
        assert!(out.contains(r#"rx="14" filter="url(#shadow)""#));
        assert_eq!(out.matches("<g transform=\"translate(").count(), 2);
        assert!(
            !out.contains("<line"),
            "actor with icon draws a card, not a figure"
        );
    }

    #[test]
    fn code_block_highlights_with_tabs() {
        let mut code = node("c", "code", "main.go", rect(0.0, 0.0, 400.0, 120.0));
        code.props.insert("lang".into(), "go".into());
        code.props
            .insert("source".into(), "func main() {\n\treturn \"x\"\n}".into());
        let d = Diagram {
            nodes: vec![code],
            ..Diagram::default()
        };
        let out = svg(&d);
        assert_well_formed(&out);
        assert!(out.contains(r#"<g xml:space="preserve">"#));
        assert!(out.contains(r##"fill="#7c3aed">func</text>"##));
        assert!(out.contains(r##"fill="#059669">&#34;x&#34;</text>"##));
        assert!(out.contains(">main.go</text>"), "header label");
        assert_eq!(expand_tabs("a\tb"), "a   b");
    }

    #[test]
    fn non_finite_geometry_never_leaks() {
        let mut d = sample();
        d.nodes[0].rect.x = f64::NAN;
        d.edges[0].points.push(Point {
            x: f64::INFINITY,
            y: 0.0,
        });
        d.padding = f64::NAN;
        let out = svg(&d);
        assert!(!out.contains("NaN") && !out.contains("inf"));
        assert_well_formed(&out);
    }

    #[test]
    fn canonical_kind_aliases() {
        assert_eq!(canonical_kind("Database"), "cylinder");
        assert_eq!(canonical_kind("container"), "lane");
        assert_eq!(canonical_kind("warning"), "infobox");
        assert_eq!(canonical_kind(""), "box");
        assert_eq!(plane_for("frame"), Plane::Structure);
        assert_eq!(plane_for("textbox"), Plane::Annotation);
    }

    #[test]
    fn number_formatting() {
        assert_eq!(f1(-0.04), "0.0");
        assert_eq!(f1(f64::NAN), "0.0");
        assert_eq!(trim_num(13.5), "13.5");
        assert_eq!(trim_num(14.0), "14");
    }
}
