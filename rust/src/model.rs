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
