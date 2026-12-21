//! Hand-drawn ("sketch") SVG renderer: a port of the Go `render.SVG` used by
//! `sceno render -style sketch`.
//!
//! Geometry, colors and text placement follow the Go output: shapes are
//! wobbled outlines seeded by their position (ellipses stay true ellipses),
//! connectors draw the routed points without a second smoothing pass, and
//! arrowheads and edge label pills use the shared connector geometry. Output
//! is deterministic and, like the polished renderer, embeds no fonts,
//! scripts or external references.
//!
//! Where Go output is incomplete, this port fills the gap:
//! - Edge label pills use the light palette. Go renders them with an unset
//!   palette, which leaves their fill and text color empty.
//! - `theme=dark`, a custom `background` and `background=transparent` are
//!   respected. Go always paints white. A dark theme or dark background
//!   switches to light ink on dark surfaces, and node text follows the
//!   contrast of an authored fill. The default light output is unchanged.
//! - Icons are drawn in sketch ink. Go reserves their space in the content
//!   layout but leaves it blank.
//! - A diagram with a slide aspect is framed on the 1920×1080 (16x9) or
//!   1600×1200 (4x3) canvas. Go falls back to polished output for slides.
//!
//! Paint order (back → front): canvas, title chrome, lanes, frames,
//! connectors with arrowheads, annotations, nodes, edge label pills.

use super::{
    PageTheme, Palette, Plane, canonical_kind, edge_color, edge_dashed, edge_label, esc, f0, f1,
    f2, fmt_prec, geom, icons, plane_for, prop_color, slide_frame, slide_size, text_el, viewport,
};
use crate::layout::{Weight, content_layout, text_width, text_width_weight};
use crate::model::{Diagram, Edge, Node, Point, Rect};
use std::fmt::Write as _;

/// Sketch ink for outlines, connectors and node text.
const INK: &str = "#1e1e1e";
const CANVAS: &str = "#ffffff";
const TITLE_COLOR: &str = "#7048e8";
const TITLE_SIZE: f64 = 28.0;
const SUBTITLE_COLOR: &str = "#495057";
const SUBTITLE_SIZE: f64 = 16.0;
const LANE_LABEL_COLOR: &str = "#495057";
const LANE_LABEL_SIZE: f64 = 13.0;
const LANE_OPACITY: &str = "0.55";
const STROKE_WIDTH: &str = "2";
const DASH: &str = "8 6";
const ARROW_SIZE: f64 = 9.0;
const DEFAULT_FONT_SIZE: f64 = 14.0;
// Defaults the Go spec normalizer and sketch renderer apply when a node sets
// no color of its own.
const DEFAULT_FILL: &str = "#e9ecef";
const DEFAULT_STROKE: &str = "#e2e8f0";
const NOTE_FILL: &str = "#fef9c3";
const TEXTBOX_FILL: &str = "#f8fafc";
// Rough.js-lite wobble: amplitude, phase step per corner, vertical damping.
const WOBBLE_AMPLITUDE: f64 = 2.5;
const WOBBLE_PHASE: f64 = 1.7;
const WOBBLE_Y: f64 = 0.7;
// Dark scheme: light ink on dark surfaces, each pair at least 4.5:1.
const DARK_INK: &str = "#e9ecef";
const DARK_TITLE_COLOR: &str = "#b197fc";
const DARK_SUBTITLE_COLOR: &str = "#ced4da";
const DARK_FILL: &str = "#343a40";
const DARK_STROKE: &str = "#868e96";
const DARK_NOTE_FILL: &str = "#4d4318";
const DARK_TEXTBOX_FILL: &str = "#25262b";
/// Relative luminance where black and white text have equal contrast.
const CONTRAST_PIVOT: f64 = 0.179;

/// Resolved sketch colors for one diagram.
struct Scheme {
    dark: bool,
    /// Canvas fill; `none` when transparent.
    canvas: String,
    ink: &'static str,
    title: &'static str,
    subtitle: &'static str,
    fill: &'static str,
    stroke: &'static str,
    note: &'static str,
    textbox: &'static str,
    /// Edge label pills, code nodes and page chrome.
    palette: Palette,
}

impl Scheme {
    /// Light ink on white unless the theme is dark or the authored canvas
    /// is dark. A transparent canvas keeps the theme's ink.
    fn resolve(d: &Diagram) -> Self {
        let theme_dark = d.theme.trim().eq_ignore_ascii_case("dark");
        let resolved = Palette::resolve(d);
        let base = if theme_dark {
            Palette::dark()
        } else {
            Palette::light()
        };
        let custom = (!resolved.bg_canvas.eq_ignore_ascii_case("none")
            && resolved.bg_canvas != base.bg_canvas)
            .then_some(resolved.bg_canvas.as_str());
        let dark = custom
            .and_then(luminance)
            .map_or(theme_dark, |l| l < CONTRAST_PIVOT);
        let palette = Palette::resolve_as(d, dark);
        let canvas = if resolved.bg_canvas.eq_ignore_ascii_case("none") {
            "none".to_string()
        } else if let Some(c) = custom {
            c.to_string()
        } else if dark {
            Palette::dark().bg_canvas
        } else {
            CANVAS.to_string()
        };
        let mut s = Self::ink(dark, palette);
        s.canvas = canvas;
        s
    }

    fn ink(dark: bool, palette: Palette) -> Self {
        if dark {
            Self {
                dark,
                canvas: String::new(),
                ink: DARK_INK,
                title: DARK_TITLE_COLOR,
                subtitle: DARK_SUBTITLE_COLOR,
                fill: DARK_FILL,
                stroke: DARK_STROKE,
                note: DARK_NOTE_FILL,
                textbox: DARK_TEXTBOX_FILL,
                palette,
            }
        } else {
            Self {
                dark,
                canvas: String::new(),
                ink: INK,
                title: TITLE_COLOR,
                subtitle: SUBTITLE_COLOR,
                fill: DEFAULT_FILL,
                stroke: DEFAULT_STROKE,
                note: NOTE_FILL,
                textbox: TEXTBOX_FILL,
                palette,
            }
        }
    }

    /// Ink and subtitle color legible on `fill`, falling back to the scheme
    /// when the fill is not a parseable opaque color.
    fn text_on(&self, fill: &str) -> (&'static str, &'static str) {
        match luminance(fill).map(|l| l < CONTRAST_PIVOT) {
            Some(true) => (DARK_INK, DARK_SUBTITLE_COLOR),
            Some(false) => (INK, SUBTITLE_COLOR),
            None => (self.ink, self.subtitle),
        }
    }
}

/// Page colors for HTML around sketch output: the sketch canvas and ink,
/// with the theme's card, border, muted and accent for the same scheme.
pub fn sketch_page_theme(d: &Diagram) -> PageTheme {
    let s = Scheme::resolve(d);
    let mut t = PageTheme::from_palette(&s.palette);
    t.background = if s.canvas == "none" {
        "transparent".into()
    } else {
        s.canvas.clone()
    };
    t.foreground = s.ink.into();
    t
}

/// WCAG relative luminance of an opaque `#rgb`, `#rrggbb`, `rgb()` or a few
/// common names. Anything else, including translucent colors, is `None`.
fn luminance(color: &str) -> Option<f64> {
    let c = color.trim().to_ascii_lowercase();
    let rgb: [f64; 3] = if let Some(hex) = c.strip_prefix('#') {
        let digit = |i: usize, w: usize| {
            u8::from_str_radix(hex.get(i..i + w)?, 16)
                .ok()
                .map(|v| if w == 1 { v * 17 } else { v } as f64)
        };
        match hex.len() {
            3 => [digit(0, 1)?, digit(1, 1)?, digit(2, 1)?],
            6 => [digit(0, 2)?, digit(2, 2)?, digit(4, 2)?],
            _ => return None,
        }
    } else if let Some(args) = c.strip_prefix("rgb(").and_then(|r| r.strip_suffix(')')) {
        let parts: Vec<f64> = args
            .split(|ch: char| ch == ',' || ch.is_whitespace())
            .filter(|p| !p.is_empty())
            .map(|p| p.parse::<f64>().ok().filter(|v| (0.0..=255.0).contains(v)))
            .collect::<Option<_>>()?;
        <[f64; 3]>::try_from(parts).ok()?
    } else {
        match c.as_str() {
            "black" => [0.0; 3],
            "white" => [255.0; 3],
            _ => return None,
        }
    };
    let lin = |v: f64| {
        let v = v / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    Some(0.2126 * lin(rgb[0]) + 0.7152 * lin(rgb[1]) + 0.0722 * lin(rgb[2]))
}

/// Renders the diagram as hand-drawn SVG. A `16x9` or `4x3` aspect frames
/// the drawing on a slide canvas; anything else uses the tight canvas.
pub fn sketch_svg(d: &Diagram) -> String {
    let mut vp = viewport(d);
    // Sketch subtitles use larger type than the polished viewport assumes.
    let width = text_width_weight(&d.subtitle, SUBTITLE_SIZE, Weight::Regular)
        + 2. * super::CANVAS_TEXT_INSET;
    if width > vp.w {
        vp.x -= (width - vp.w) / 2.;
        vp.w = width;
    }
    let scheme = Scheme::resolve(d);
    let canvas = esc(&scheme.canvas);
    let mut b = String::with_capacity(2048 + d.nodes.len() * 400 + d.edges.len() * 300);
    match slide_size(&d.aspect) {
        Some((sw, sh)) => {
            let frame = slide_frame(d, vp, sw, sh);
            let _ = write!(
                b,
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}" data-aspect="{}" data-style="sketch">"#,
                esc(d.aspect.trim()),
                w = f0(sw),
                h = f0(sh),
            );
            let _ = write!(
                b,
                r#"<rect width="{}" height="{}" fill="{canvas}"/>"#,
                f0(sw),
                f0(sh)
            );
            let _ = write!(
                b,
                r#"<g transform="translate({} {}) scale({})" class="slide-content">"#,
                f2(frame.offset_x),
                f2(frame.offset_y),
                fmt_prec(frame.scale, 4)
            );
            content(&mut b, d, vp, &scheme);
            b.push_str("</g></svg>");
        }
        None => {
            let _ = write!(
                b,
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{} {} {} {}" width="{}" height="{}" data-style="sketch">"#,
                f1(vp.x),
                f1(vp.y),
                f1(vp.w),
                f1(vp.h),
                f0(vp.w),
                f0(vp.h)
            );
            content(&mut b, d, vp, &scheme);
            b.push_str("</svg>");
        }
    }
    b
}

fn content(b: &mut String, d: &Diagram, vp: Rect, s: &Scheme) {
    let _ = write!(
        b,
        r#"<rect x="{}" y="{}" width="{}" height="{}" fill="{}"/>"#,
        f1(vp.x),
        f1(vp.y),
        f1(vp.w),
        f1(vp.h),
        esc(&s.canvas)
    );
    let center = vp.x + vp.w / 2.0;
    if !d.title.is_empty() {
        text_el(
            b,
            &d.title,
            center - text_width(&d.title, TITLE_SIZE, true) / 2.,
            vp.y + 28.0,
            TITLE_SIZE,
            s.title,
            "bold",
        );
    }
    if !d.subtitle.is_empty() {
        text_el(
            b,
            &d.subtitle,
            center - text_width_weight(&d.subtitle, SUBTITLE_SIZE, Weight::Regular) / 2.,
            vp.y + 58.0,
            SUBTITLE_SIZE,
            s.subtitle,
            "",
        );
    }
    let kinds: Vec<&'static str> = d.nodes.iter().map(|n| canonical_kind(&n.kind)).collect();
    let nodes_on = |b: &mut String, plane: Plane| {
        for (n, kind) in d.nodes.iter().zip(&kinds) {
            if plane_for(kind) == plane {
                node_sketch(b, n, kind, s);
            }
        }
    };
    nodes_on(b, Plane::Lane);
    nodes_on(b, Plane::Structure);
    for (i, e) in d.edges.iter().enumerate() {
        connector(b, i, e, s.ink);
    }
    nodes_on(b, Plane::Annotation);
    nodes_on(b, Plane::Node);
    for (i, e) in d.edges.iter().enumerate() {
        edge_label(b, i, e, &geom::simplify_path(&e.points), &s.palette);
    }
}

// ---------------------------------------------------------------------------
// Nodes

fn node_sketch(b: &mut String, n: &Node, kind: &str, s: &Scheme) {
    if kind == "code" {
        super::node_svg(b, &super::NodeView::new(n), &s.palette);
        return;
    }
    let default_fill = match kind {
        "note" => s.note,
        "textbox" => s.textbox,
        _ => s.fill,
    };
    let raw_fill = prop_color(&n.props, &["fill"]).unwrap_or(default_fill);
    let fill = esc(raw_fill);
    let stroke = esc(prop_color(&n.props, &["stroke"]).unwrap_or(s.stroke));
    let _ = write!(b, r#"<g data-node="{}">"#, esc(&n.id));
    let r = n.rect;
    if kind == "ellipse" {
        let _ = write!(
            b,
            r#"<ellipse cx="{}" cy="{}" rx="{}" ry="{}" fill="{fill}" stroke="{stroke}" stroke-width="{STROKE_WIDTH}"/>"#,
            f1(r.cx()),
            f1(r.cy()),
            f1(r.w / 2.0),
            f1(r.h / 2.0)
        );
    } else {
        let opacity = if kind == "lane" {
            format!(r#" opacity="{LANE_OPACITY}""#)
        } else {
            String::new()
        };
        let _ = write!(
            b,
            r#"<path d="{}" fill="{fill}" stroke="{stroke}" stroke-width="{STROKE_WIDTH}" fill-opacity="1"{opacity}/>"#,
            path_data(&wobble_rect(r))
        );
    }
    if kind == "lane" {
        if !n.label.is_empty() {
            text_el(
                b,
                &n.label,
                r.x + 12.0,
                r.y + 10.0,
                LANE_LABEL_SIZE,
                if s.dark {
                    DARK_SUBTITLE_COLOR
                } else {
                    LANE_LABEL_COLOR
                },
                "",
            );
        }
    } else {
        let (ink, subtitle) = s.text_on(raw_fill);
        node_content(b, n, ink, subtitle);
    }
    b.push_str("</g>");
}

fn node_content(b: &mut String, n: &Node, ink: &str, subtitle: &str) {
    let icon = n
        .props
        .get("icon")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty());
    if icon.is_none() && n.label.is_empty() && n.subtitle.is_empty() {
        return;
    }
    let cl = content_layout(n);
    let r = n.rect;
    if let Some(icon) = icon {
        b.push_str(&icons::group(
            icon,
            r.x + cl.icon_x,
            r.y + cl.icon_y,
            cl.icon_size,
            ink,
        ));
    }
    let fs = if cl.font_size > 0.0 {
        cl.font_size
    } else {
        DEFAULT_FONT_SIZE
    };
    for (i, line) in n.label.split('\n').enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let x = if cl.inline_icon {
            r.x + cl.title_x
        } else {
            r.x + cl.writable_x + (cl.writable_w - text_width(line, fs, false)) / 2.0
        };
        let y = r.y + cl.title_start_y + i as f64 * cl.title_line_h;
        // Go writes sketch font sizes as whole pixels.
        text_el(b, line, x, y, fs.round_ties_even(), ink, "");
    }
    super::node_subtitle(b, n, &cl, subtitle);
}

/// Closed outline with seeded jitter at each corner, like Go `wobbleRect`.
fn wobble_rect(r: Rect) -> [Point; 5] {
    let corners = [
        (r.x, r.y),
        (r.right(), r.y),
        (r.right(), r.bottom()),
        (r.x, r.bottom()),
        (r.x, r.y),
    ];
    let seed = r.x + r.y;
    let mut out = [Point::default(); 5];
    for (i, (x, y)) in corners.into_iter().enumerate() {
        let jitter = WOBBLE_AMPLITUDE * (seed + i as f64 * WOBBLE_PHASE).sin();
        out[i] = Point {
            x: x + jitter,
            y: y + jitter * WOBBLE_Y,
        };
    }
    out
}

fn path_data(pts: &[Point]) -> String {
    let mut d = String::with_capacity(pts.len() * 16);
    for (i, p) in pts.iter().enumerate() {
        let cmd = if i == 0 { "M" } else { " L" };
        let _ = write!(d, "{cmd} {} {}", f1(p.x), f1(p.y));
    }
    d
}

// ---------------------------------------------------------------------------
// Connectors

/// Stroke of the routed points, stopped short of the head, then the head
/// with its tip on the target border. Go draws both before node shapes.
fn connector(b: &mut String, i: usize, e: &Edge, ink: &str) {
    let pts: Vec<Point> = e
        .points
        .iter()
        .copied()
        .filter(|p| p.x.is_finite() && p.y.is_finite())
        .collect();
    if pts.len() < 2 {
        return;
    }
    let color = esc(edge_color(e).unwrap_or(ink));
    let dash = if edge_dashed(e) {
        format!(r#" stroke-dasharray="{DASH}""#)
    } else {
        String::new()
    };
    let _ = write!(
        b,
        r#"<path data-edge="{i}" d="{}" fill="none" stroke="{color}" stroke-width="{STROKE_WIDTH}"{dash}/>"#,
        path_data(&geom::trim_arrow_end(&pts))
    );
    if let Some((tip, prev)) = geom::arrow_geometry(&geom::simplify_path(&pts)) {
        let [t1, t2, t3] = geom::arrow_head_points(prev, tip, ARROW_SIZE);
        let _ = write!(
            b,
            r#"<polygon data-edge-arrow="{i}" points="{},{} {},{} {},{}" fill="{color}"/>"#,
            f2(t1.x),
            f2(t1.y),
            f2(t2.x),
            f2(t2.y),
            f2(t3.x),
            f2(t3.y),
        );
    }
}

#[cfg(test)]
mod tests;
