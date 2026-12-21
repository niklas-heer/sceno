//! Shared representation for the native and WebAssembly engines. Coordinates
//! are in diagram pixels. Source lines and diagnostic slide numbers start at 1.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub type Props = BTreeMap<String, String>;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Diagram {
    pub title: String,
    pub subtitle: String,
    pub layout: String,
    pub theme: String,
    pub aspect: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deck_scale: Option<f64>,
    pub gap: f64,
    pub padding: f64,
    pub props: Props,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub id: String,
    pub kind: String,
    pub label: String,
    pub subtitle: String,
    pub props: Props,
    pub line: usize,
    pub column: i32,
    pub row: i32,
    pub rect: Rect,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interior: Option<ContentLayout>,
}

/// Canonical overlap property. The parser resolves `overlap`, `allowOverlap`
/// and `allow-overlap` in source order (the last one wins) and stores the
/// result here, while the raw alias spellings stay in `props` too.
pub const ALLOW_OVERLAP: &str = "allowOverlap";
const OVERLAP_ALIASES: [&str; 2] = ["overlap", "allow-overlap"];

impl Node {
    /// Whether the author declared this node's overlap intentional. The
    /// canonical `allowOverlap` value decides whenever it is present, so
    /// `overlap=allow allowOverlap=false` does not allow overlap. Nodes built
    /// without the parser fall back to the alias spellings.
    pub fn allows_overlap(&self) -> bool {
        let truthy = |s: &String| {
            let s = s.trim();
            s.eq_ignore_ascii_case("allow") || s.eq_ignore_ascii_case("true")
        };
        match self.props.get(ALLOW_OVERLAP) {
            Some(value) => truthy(value),
            None => OVERLAP_ALIASES
                .iter()
                .any(|k| self.props.get(*k).is_some_and(truthy)),
        }
    }
}

/// Interior grid for icon, title and subtitle, relative to the node origin.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct ContentLayout {
    pub icon_x: f64,
    pub icon_y: f64,
    pub icon_size: f64,
    pub font_size: f64,
    pub subtitle_size: f64,
    pub title_x: f64,
    pub title_start_y: f64,
    pub title_line_h: f64,
    pub title_lines: usize,
    pub subtitle_x: f64,
    pub subtitle_y: f64,
    pub has_subtitle: bool,
    pub top_align: bool,
    pub inline_icon: bool,
    pub min_w: f64,
    pub min_h: f64,
    pub writable_x: f64,
    pub writable_y: f64,
    pub writable_w: f64,
    pub writable_h: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Edge {
    pub from: String,
    pub to: String,
    pub label: String,
    pub props: Props,
    pub line: usize,
    pub points: Vec<Point>,
    pub label_rect: Option<Rect>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sides: Option<[Side; 2]>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn right(self) -> f64 {
        self.x + self.w
    }
    pub fn bottom(self) -> f64 {
        self.y + self.h
    }
    pub fn cx(self) -> f64 {
        self.x + self.w / 2.0
    }
    pub fn cy(self) -> f64 {
        self.y + self.h / 2.0
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Issue {
    pub code: String,
    pub message: String,
    pub fix: String,
    pub line: usize,
    pub slide_index: usize,
    pub nodes: Vec<String>,
    pub warning: bool,
}

/// Border of a node that a connector attaches to.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Top,
    Right,
    Bottom,
    Left,
}

/// Shared rim radius for cylinder geometry and rendering.
pub fn cylinder_rim_ry(w: f64, h: f64) -> f64 {
    (w * 0.10).min(h * 0.15).min(12.0)
}

/// Line geometry of the UML actor stick figure.
#[derive(Debug, Clone, Copy)]
pub struct ActorGeometry {
    pub center_x: f64,
    pub head_y: f64,
    pub head_radius: f64,
    pub shoulder_y: f64,
    pub arm_y: f64,
    pub hip_y: f64,
    pub foot_y: f64,
    pub arm_left: f64,
    pub arm_right: f64,
    pub leg_left: f64,
    pub leg_right: f64,
}

/// Computes the stick figure, optionally reserving a lower label band.
pub fn actor_figure(r: Rect, reserve_label: bool) -> ActorGeometry {
    let figure_bottom = if reserve_label {
        r.y + r.h * 0.58
    } else {
        r.bottom() - 6.0
    };
    let figure_h = (figure_bottom - r.y).max(20.0);
    let head_r = (r.w * 0.16).min(figure_h * 0.14).max(4.0);
    let cx = r.cx();
    let head_y = r.y + head_r + 4.0;
    let shoulder_y = (figure_bottom - 8.0).min(head_y + head_r + 3.0);
    let arm = (r.w * 0.32).min(figure_h * 0.31);
    let leg = (r.w * 0.22).min(figure_h * 0.2);
    ActorGeometry {
        center_x: cx,
        head_y,
        head_radius: head_r,
        shoulder_y,
        arm_y: shoulder_y + 3.0,
        hip_y: (shoulder_y + figure_bottom) / 2.0,
        foot_y: figure_bottom,
        arm_left: cx - arm,
        arm_right: cx + arm,
        leg_left: cx - leg,
        leg_right: cx + leg,
    }
}

/// Expands tabs to 4-column stops before highlighting so tokens keep their
/// column positions.
pub(crate) fn expand_tabs(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut column = 0usize;
    for c in line.chars() {
        if c == '\t' {
            let n = 4 - column % 4;
            out.extend(std::iter::repeat_n(' ', n));
            column += n;
        } else {
            out.push(c);
            column += 1;
        }
    }
    out
}
