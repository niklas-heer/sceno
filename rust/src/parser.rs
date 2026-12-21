//! KDL parser and semantic validation, ported from `internal/spec`.
//!
//! [`parse`] turns one source document into one [`Diagram`] per slide (or a
//! single diagram without slides). Errors come back as [`Issue`]s with the
//! same codes, messages and fixes as the Go engine, plus 1-based source lines.
//!
//! Property conventions on the returned model:
//! - `Node::props` and `Edge::props` keep every author property verbatim under
//!   its written key (`at="1,0"`, `rightOf="api"`, `fontSize="16"`); the last
//!   repeated key wins. Canonical keys are added for aliases and defaults:
//!   `iconPos` (normalized position), `allowOverlap`, `lang`, `source` (code
//!   body, including a folded multiline label), `stroke`, `fontSize`, `accent`
//!   and `fill` defaults, and `dashed` (`true`/`false`) on edges. Numeric
//!   and grid keys (`w`, `x`, `at`, `layer`, `row`, ...) are rewritten to the
//!   resolved value when the written text would read differently (`1_00`,
//!   `at=2,1 layer=0`), so consumers parsing props agree with the parser.
//! - `Node::kind` is the canonical kind (`card` -> `box`, `database` ->
//!   `cylinder`, `tip` -> `infobox`, ...). `Node::column`/`Node::row` hold the
//!   explicitly assigned grid slot (`at`, `layer`/`col`/`column`, `row`), else 0.
//! - `Diagram::props` keeps diagram properties verbatim, `style` (default
//!   `polished`), `transparent` (the source-order result of
//!   `bg=transparent` and `transparent=BOOL`) when set, and every theme
//!   variable under one canonical, lowercase `var.<slot>` key whose value is
//!   the last one written: `var.background` (`bg`, `background`, `var.bg`,
//!   `var.canvas`), `var.foreground` (`fg`, `var.fg`, `var.text`), `card`,
//!   `border`, `muted`, `accent`, and custom `var.*`. Alias `var.*` keys and
//!   `bg=transparent` are not kept verbatim. Slides of a deck with a nonblank
//!   diagram `title` also carry it as `deckTitle`.
//! - `Diagram::theme` is `light` or `dark`, `aspect` is empty, `16x9` or
//!   `4x3` (decks with several slides default to `16x9`), and `layout` is
//!   `auto`, `hybrid` or `free`.
use crate::model::{Diagram, Edge, Issue, Node, Props};
use std::collections::BTreeMap;

pub(crate) mod colors;
mod lexer;
#[cfg(test)]
mod tests;
mod validate;

use lexer::{Kind, Tok, quote, tokenize};

/// Largest accepted source document. Generous for hand-written diagrams while
/// keeping untrusted input (for example the WebAssembly preview) bounded.
pub const MAX_SOURCE_BYTES: usize = 2 * 1024 * 1024;
/// Grid indices are integers from 0 through this value.
pub const MAX_GRID_COORDINATE: i32 = 10_000;
/// Source geometry must be finite with at most this absolute magnitude.
pub const MAX_GEOMETRY_MAGNITUDE: f64 = 1_000_000.0;
/// Most shapes plus edges in one document.
pub const MAX_STATEMENTS: usize = 20_000;
/// Most slides in one document.
pub const MAX_SLIDES: usize = 1_000;
/// Deepest block nesting (`diagram { slide { } }` is depth 2).
pub const MAX_BLOCK_DEPTH: usize = 16;
/// Most issues reported for one document.
pub const MAX_ISSUES: usize = 256;

pub const CODE_PARSE: &str = "parse_error";
pub const CODE_MISSING_NODE: &str = "missing_node";
pub const CODE_MISSING_POS: &str = "missing_position";
pub const CODE_LAYOUT: &str = "layout_error";
pub const CODE_UNKNOWN_ICON: &str = "unknown_icon";

const SYNTAX_FIX: &str =
    "Fix KDL syntax: braces, quotes, shape/edge lines. Run `sceno docs guide --json` for examples.";

/// Shape names documented for KDL, in help-text order (Go `model.AllShapes`).
pub const ALL_SHAPES: &[&str] = &[
    "box",
    "card",
    "ellipse",
    "circle",
    "actor",
    "textbox",
    "note",
    "infobox",
    "callout",
    "info",
    "warning",
    "tip",
    "diamond",
    "decision",
    "hexagon",
    "octagon",
    "cylinder",
    "database",
    "cloud",
    "document",
    "parallelogram",
    "triangle",
    "pill",
    "terminal",
    "start",
    "end",
    "lane",
    "container",
    "frame",
    "group",
    "code",
];

/// Icon catalog ids (Go `icons.SortedIDs`).
pub const ICON_NAMES: &[&str] = &[
    "api", "bell", "box", "chart", "check", "cloud", "code", "cpu", "database", "docker", "folder",
    "git", "globe", "info", "k8s", "key", "layers", "link", "lock", "mail", "network", "policy",
    "queue", "server", "settings", "shield", "storage", "terminal", "user", "users", "workflow",
    "zap",
];

const ICON_POSITIONS: &[&str] = &[
    "top-left",
    "top",
    "top-right",
    "center",
    "bottom-left",
    "bottom",
    "bottom-right",
];

/// Parses and validates a sceno KDL document.
pub fn parse(source: &str) -> Result<Vec<Diagram>, Vec<Issue>> {
    parse_detailed(source, None).map_err(|failure| failure.issues)
}

pub(crate) struct ParseFailure {
    pub issues: Vec<Issue>,
    pub syntax: bool,
}

/// Resolve the requested card style before measurement and routing.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RenderStyle {
    Polished,
    Illustrated,
    Sketch,
}

pub(crate) fn parse_detailed(
    source: &str,
    style: Option<RenderStyle>,
) -> Result<Vec<Diagram>, ParseFailure> {
    let syntax = |e: ParseError| ParseFailure {
        issues: vec![e.into_issue()],
        syntax: true,
    };
    let mut spec = parse_source(source).map_err(syntax)?;
    // Keep invalid source styles visible to validation, even with a CLI override.
    match (style, spec.style.as_str()) {
        (Some(RenderStyle::Illustrated), "" | "polished" | "sketch") => {
            spec.style = "illustrated".into()
        }
        (Some(RenderStyle::Polished | RenderStyle::Sketch), "illustrated") => {
            spec.style = "polished".into()
        }
        _ => {}
    }
    apply_defaults(&mut spec);
    check_colors(&spec).map_err(syntax)?;
    let mut issues = validate::validate(&spec);
    if !issues.is_empty() {
        issues.truncate(MAX_ISSUES);
        return Err(ParseFailure {
            issues,
            syntax: false,
        });
    }
    Ok(build(spec))
}

/// Maps a kind alias to its canonical kind (Go `model.NormalizeShape`).
pub fn normalize_kind(kind: &str) -> String {
    let lower = kind.to_lowercase();
    let canonical = match lower.as_str() {
        "card" | "rect" | "rectangle" | "process" | "subprocess" | "" => "box",
        "actor" | "person" => "actor",
        "users" => "ellipse",
        "container" => "lane",
        "callout" | "info" | "warning" | "warn" | "tip" | "hint" => "infobox",
        "decision" => "diamond",
        "database" | "db" | "storage-cylinder" => "cylinder",
        "terminal" | "start" | "end" | "capsule" | "terminator" => "pill",
        "group" => "frame",
        "codeblock" | "_codeblock" => "code",
        "sticky" | "postit" => "note",
        "input" | "output" | "io" => "parallelogram",
        "document" | "doc" => "document",
        _ => return lower,
    };
    canonical.to_string()
}

/// Reports whether a kind (or alias) names a supported shape.
pub fn is_known_kind(kind: &str) -> bool {
    let n = normalize_kind(kind);
    ALL_SHAPES.iter().any(|s| normalize_kind(s) == n)
}

/// Shapes that can parent other shapes.
pub fn is_container(kind: &str) -> bool {
    ["lane", "frame", "container", "group"]
        .iter()
        .any(|name| kind.eq_ignore_ascii_case(name))
}

/// Normalizes an `iconPos` value; unknown values fall back to `top-left`.
pub fn icon_position(value: &str) -> &'static str {
    match value {
        "top" | "t" | "north" => "top",
        "top-right" | "topright" | "tr" | "right-top" => "top-right",
        "center" | "centre" | "middle" | "c" => "center",
        "bottom-left" | "bottomleft" | "bl" | "left-bottom" => "bottom-left",
        "bottom" | "b" | "south" => "bottom",
        "bottom-right" | "bottomright" | "br" | "right-bottom" => "bottom-right",
        _ => "top-left",
    }
}

fn known_icon_position(value: &str) -> bool {
    icon_position(value) != "top-left"
        || matches!(value, "" | "top-left" | "topleft" | "tl" | "left-top")
}

// ---------------------------------------------------------------------------
// Errors

#[derive(Debug, Clone)]
pub(crate) struct ParseError {
    code: &'static str,
    message: String,
    fix: String,
    nodes: Vec<String>,
    line: usize,
    slide_index: usize,
}

impl ParseError {
    fn new(message: impl Into<String>) -> Self {
        ParseError {
            code: CODE_PARSE,
            message: message.into(),
            fix: String::new(),
            nodes: Vec::new(),
            line: 0,
            slide_index: 0,
        }
    }

    fn placement(id: &str, message: impl Into<String>, fix: impl Into<String>) -> Self {
        let mut e = ParseError::new(message);
        e.fix = fix.into();
        e.nodes = vec![id.to_string()];
        e
    }

    fn prefixed(mut self, prefix: &str) -> Self {
        self.message = format!("{prefix}{}", self.message);
        self
    }

    fn at_line(mut self, line: usize) -> Self {
        if self.line == 0 {
            self.line = line;
        }
        self
    }

    fn into_issue(self) -> Issue {
        Issue {
            code: self.code.to_string(),
            message: self.message,
            fix: if self.fix.is_empty() {
                SYNTAX_FIX.to_string()
            } else {
                self.fix
            },
            line: self.line,
            slide_index: self.slide_index,
            nodes: self.nodes,
            warning: false,
        }
    }
}

type PResult<T> = Result<T, ParseError>;

// ---------------------------------------------------------------------------
// Intermediate spec (Go `model.Spec`)

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Relative {
    pub direction: String,
    pub target: String,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct NodeSpec {
    pub id: String,
    pub label: String,
    pub subtitle: String,
    pub kind: String,
    pub icon: String,
    pub fill: String,
    pub stroke: String,
    pub accent: String,
    pub font_size: f64,
    pub w: f64,
    pub h: f64,
    pub dx: f64,
    pub dy: f64,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub layer: i32,
    pub row: i32,
    pub parent: String,
    pub relative: Option<Relative>,
    pub code: String,
    pub props: Props,
    pub line: usize,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct EdgeSpec {
    pub from: String,
    pub to: String,
    pub label: String,
    pub from_side: String,
    pub to_side: String,
    pub color: String,
    pub props: Props,
    pub line: usize,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct SlideSpec {
    pub title: String,
    pub layout: Option<String>,
    /// `caption="..."` on the slide header, kept only when authored.
    pub caption: Option<String>,
    /// `meter="Label" start=N end=M [durationMs=N]` on the slide header, kept only when authored.
    pub meter: Option<SlideMeter>,
    pub nodes: Vec<NodeSpec>,
    pub edges: Vec<EdgeSpec>,
    pub line: usize,
}

/// A declarative counter that a walkthrough animates from `start` to `end`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SlideMeter {
    pub label: String,
    pub start: u64,
    pub end: u64,
    /// How long the count animates, in milliseconds, when authored.
    pub duration_ms: Option<u64>,
}

/// Largest value a slide meter may count to.
const MAX_METER: u64 = 1_000_000_000;

/// Allowed range for a slide meter's `durationMs=`.
const METER_DURATION_MS: std::ops::RangeInclusive<u64> = 100..=6000;

/// Properties a slide header accepts.
const SLIDE_PROPS: [&str; 7] = [
    "title",
    "layout",
    "caption",
    "meter",
    "start",
    "end",
    "durationMs",
];

#[derive(Debug, Clone, Default)]
pub(crate) struct Spec {
    pub title: String,
    pub subtitle: String,
    pub layout: String,
    pub style: String,
    pub gap: f64,
    pub padding: f64,
    pub aspect: String,
    pub theme: String,
    pub vars: BTreeMap<String, String>,
    /// Last of `bg=transparent`/`background=transparent` (true) and
    /// `transparent=BOOL` in source order, as Go's `Theme.Transparent`.
    pub transparent: Option<bool>,
    pub props: Props,
    pub slides: Vec<SlideSpec>,
    pub nodes: Vec<NodeSpec>,
    pub edges: Vec<EdgeSpec>,
}

// ---------------------------------------------------------------------------
// Block structure

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Block {
    Diagram,
    Slide,
    Plain,
}

fn parse_source(source: &str) -> PResult<Spec> {
    if source.len() > MAX_SOURCE_BYTES {
        return Err(ParseError::new(format!(
            "source is {} bytes; the limit is {MAX_SOURCE_BYTES}",
            source.len()
        )));
    }
    let mut spec = Spec::default();
    let mut stack: Vec<Block> = Vec::new();
    let mut slide: Option<SlideSpec> = None;
    let mut statements = 0usize;

    for (index, raw) in source.split('\n').enumerate() {
        let line_no = index + 1;
        let line = lexer::strip_comment(raw).trim();
        if line.is_empty() {
            continue;
        }
        let push = |stack: &mut Vec<Block>, block: Block| -> PResult<()> {
            if stack.len() >= MAX_BLOCK_DEPTH {
                return Err(ParseError::new(format!(
                    "blocks nest deeper than {MAX_BLOCK_DEPTH} levels"
                ))
                .at_line(line_no));
            }
            stack.push(block);
            Ok(())
        };
        if line == "{" {
            // Brace on its own line (diagram header above it).
            push(&mut stack, Block::Plain)?;
            continue;
        }
        if line == "}" {
            match stack.pop() {
                None => {
                    return Err(
                        ParseError::new("unmatched \"}\" with no open block").at_line(line_no)
                    );
                }
                Some(Block::Slide) => {
                    if let Some(done) = slide.take() {
                        spec.slides.push(done);
                    }
                }
                Some(_) => {}
            }
            continue;
        }
        if let Some(header) = line.strip_suffix('{') {
            let header = header.trim();
            let toks = tokenize(header).map_err(|m| ParseError::new(m).at_line(line_no))?;
            match toks.first() {
                Some(t) if t.is_word("slide") => {
                    if slide.is_some() {
                        return Err(ParseError::new(
                            "slide blocks cannot be nested; close the current slide with \"}\" first",
                        )
                        .at_line(line_no));
                    }
                    if spec.slides.len() >= MAX_SLIDES {
                        return Err(ParseError::new(format!(
                            "too many slides; the limit is {MAX_SLIDES}"
                        ))
                        .at_line(line_no));
                    }
                    if let Some(unknown) = toks[1..]
                        .iter()
                        .find(|t| t.kind == Kind::Prop && !SLIDE_PROPS.contains(&t.key.as_str()))
                    {
                        let mut e = ParseError::new(format!(
                            "unknown slide property {}; slide headers accept {}",
                            quote(&unknown.key),
                            SLIDE_PROPS.join(", ")
                        ))
                        .at_line(line_no);
                        e.fix = format!(
                            "Remove {}= or use one of: {}.",
                            unknown.key,
                            SLIDE_PROPS.join(", ")
                        );
                        return Err(e);
                    }
                    slide = Some(SlideSpec {
                        title: slide_title(&toks),
                        layout: slide_property(&toks, "layout"),
                        caption: slide_property(&toks,"caption"),
                        meter: slide_meter(&toks).map_err(|m| {
                            let mut e = ParseError::new(m).at_line(line_no);
                            e.fix = "Write slide \"Title\" meter=\"Label\" start=0 end=1200 { ... } with whole numbers from 0 to 1000000000, and optionally durationMs=1500 from 100 to 6000.".to_string();
                            e
                        })?,
                        line: line_no,
                        ..SlideSpec::default()
                    });
                    push(&mut stack, Block::Slide)?;
                }
                Some(t) if t.is_word("diagram") => {
                    if !stack.is_empty() {
                        return Err(ParseError::new(
                            "diagram blocks cannot be nested; use slide \"Title\" { ... } inside one diagram",
                        )
                        .at_line(line_no));
                    }
                    apply_statement(&mut spec, &toks, line_no, &mut statements)?;
                    push(&mut stack, Block::Diagram)?;
                }
                _ => {
                    // A shape or edge header would otherwise vanish with its block.
                    return Err(ParseError::new(format!(
                        "unsupported block {}: only diagram and slide take {{ }}; declare children with parent=ID",
                        quote(&format!("{header} {{"))
                    ))
                    .at_line(line_no));
                }
            }
            continue;
        }
        let toks = tokenize(line).map_err(|m| ParseError::new(m).at_line(line_no))?;
        match slide.as_mut() {
            Some(current) => {
                // Slides hold shapes and edges only; diagram settings written
                // inside a slide are checked but, as in Go, not applied.
                let mut fragment = Spec::default();
                let slide_index = spec.slides.len() + 1;
                apply_statement(&mut fragment, &toks, line_no, &mut statements).map_err(|e| {
                    let mut e = e.prefixed(&format!("slide {slide_index}: "));
                    e.slide_index = slide_index;
                    e
                })?;
                current.nodes.append(&mut fragment.nodes);
                current.edges.append(&mut fragment.edges);
            }
            None => apply_statement(&mut spec, &toks, line_no, &mut statements)?,
        }
    }
    if !stack.is_empty() {
        return Err(ParseError::new("unclosed block: add the missing \"}\""));
    }
    if !spec.slides.is_empty() {
        if let Some(n) = spec.nodes.first() {
            let mut e = ParseError::new(format!(
                "shape {} is outside every slide block; a diagram with slides draws only slide contents",
                quote(&n.id)
            ));
            e.fix = "Move the shape into a slide \"Title\" { ... } block.".to_string();
            e.nodes = vec![n.id.clone()];
            return Err(e.at_line(n.line));
        }
        if let Some(edge) = spec.edges.first() {
            let mut e = ParseError::new(format!(
                "edge {} -> {} is outside every slide block; a diagram with slides draws only slide contents",
                edge.from, edge.to
            ));
            e.fix = "Move the edge into the slide that defines both shapes.".to_string();
            e.nodes = vec![edge.from.clone(), edge.to.clone()];
            return Err(e.at_line(edge.line));
        }
    }
    Ok(spec)
}

fn slide_title(toks: &[Tok]) -> String {
    for tok in &toks[1..] {
        if tok.kind == Kind::Str || (tok.kind == Kind::Prop && tok.key == "title") {
            return tok.text.clone();
        }
    }
    "Slide".to_string()
}

/// Slide properties use the last value in source order.
fn slide_property(toks: &[Tok], key: &str) -> Option<String> {
    toks[1..]
        .iter()
        .rev()
        .find(|t| t.kind == Kind::Prop && t.key == key)
        .map(|t| t.text.clone())
}

/// The optional `meter=`, `start=`, `end=` and `durationMs=` properties on a slide header.
fn slide_meter(toks: &[Tok]) -> Result<Option<SlideMeter>, String> {
    let prop = |key: &str| {
        toks[1..]
            .iter()
            .rev()
            .find(|t| t.kind == Kind::Prop && t.key == key)
            .map(|t| t.text.as_str())
    };
    let Some(label) = prop("meter") else {
        if let Some(key) = ["start", "end", "durationMs"]
            .into_iter()
            .find(|k| prop(k).is_some())
        {
            return Err(format!(
                "slide {key}= needs meter=\"Label\" on the same slide header"
            ));
        }
        return Ok(None);
    };
    if label.trim().is_empty() {
        return Err("slide meter= needs a nonblank label".to_string());
    }
    let count = |key: &str| -> Result<u64, String> {
        let raw = prop(key).ok_or_else(|| format!("slide meter needs {key}=N"))?;
        raw.parse::<u64>()
            .ok()
            .filter(|n| *n <= MAX_METER && raw.bytes().all(|b| b.is_ascii_digit()))
            .ok_or_else(|| {
                format!(
                    "slide meter {key}={} must be a whole number from 0 to {MAX_METER}",
                    quote(raw)
                )
            })
    };
    let duration_ms = prop("durationMs")
        .map(|raw| {
            raw.parse::<u64>()
                .ok()
                .filter(|n| {
                    METER_DURATION_MS.contains(n) && raw.bytes().all(|b| b.is_ascii_digit())
                })
                .ok_or_else(|| {
                    format!(
                        "slide meter durationMs={} must be a whole number from {} to {}",
                        quote(raw),
                        METER_DURATION_MS.start(),
                        METER_DURATION_MS.end()
                    )
                })
        })
        .transpose()?;
    Ok(Some(SlideMeter {
        label: label.to_string(),
        start: count("start")?,
        end: count("end")?,
        duration_ms,
    }))
}

fn is_statement_word(w: &str) -> bool {
    matches!(
        w,
        "diagram"
            | "title"
            | "subtitle"
            | "layout"
            | "style"
            | "gap"
            | "padding"
            | "slide"
            | "shape"
            | "node"
            | "edge"
            | "code"
            | "theme"
    )
}

fn is_shape_name(s: &str) -> bool {
    let lower = s.to_lowercase();
    ALL_SHAPES.contains(&lower.as_str())
}

fn apply_statement(
    spec: &mut Spec,
    toks: &[Tok],
    line: usize,
    statements: &mut usize,
) -> PResult<()> {
    let fail = |e: ParseError| e.at_line(line);
    if toks.is_empty() {
        return Ok(());
    }
    // diagram title="..." layout=auto { ... } — header line of the block
    if toks[0].is_word("diagram") {
        for tok in &toks[1..] {
            if tok.kind != Kind::Prop {
                return Err(fail(ParseError::new(format!(
                    "diagram: unexpected {}; use key=value properties such as title=\"My Diagram\"",
                    tok.describe()
                ))));
            }
            apply_diagram_prop(spec, tok).map_err(fail)?;
        }
        return Ok(());
    }
    let mut i = 0;
    while i < toks.len() {
        let tok = &toks[i];
        if tok.kind == Kind::Prop {
            apply_diagram_prop(spec, tok).map_err(fail)?;
            i += 1;
            continue;
        }
        if tok.kind != Kind::Word {
            return Err(fail(ParseError::new(format!(
                "unexpected {} at start of statement; use shape, edge, title, layout, gap, or padding",
                tok.describe()
            ))));
        }
        let keyword = tok.text.as_str();
        i += 1;
        match keyword {
            "title" | "subtitle" => {
                if let Some(value) = toks.get(i) {
                    let text = match value.kind {
                        Kind::Str | Kind::Word => value.text.clone(),
                        _ => String::new(),
                    };
                    spec.props.insert(keyword.to_string(), text.clone());
                    if keyword == "title" {
                        spec.title = text;
                    } else {
                        spec.subtitle = text;
                    }
                    i += 1;
                }
            }
            "layout" | "style" | "gap" | "padding" | "theme" => {
                let value = match toks.get(i) {
                    Some(v) if v.kind != Kind::Prop && v.kind != Kind::Arrow => v,
                    _ => {
                        return Err(fail(ParseError::new(format!(
                            "{keyword} needs a value, e.g. {}",
                            keyword_example(keyword)
                        ))));
                    }
                };
                let mut prop = value.clone();
                prop.key = keyword.to_string();
                prop.vkind = prop.kind;
                prop.kind = Kind::Prop;
                apply_diagram_prop(spec, &prop).map_err(fail)?;
                i += 1;
            }
            "shape" | "node" | "code" => {
                count_statement(statements, line)?;
                let (mut node, next) = parse_shape(toks, i).map_err(fail)?;
                if keyword == "code" && node.kind == "box" {
                    node.kind = "code".to_string();
                }
                node.line = line;
                spec.nodes.push(node);
                i = next;
            }
            "edge" => {
                count_statement(statements, line)?;
                let (mut edge, next) = parse_edge(toks, i).map_err(fail)?;
                edge.line = line;
                spec.edges.push(edge);
                i = next;
            }
            "slide" => {
                return Err(fail(ParseError::new(
                    "slide needs its block on the same line: slide \"Title\" { ... }",
                )));
            }
            other => {
                return Err(fail(ParseError::new(format!(
                    "unknown statement {}; use shape, edge, title, layout, gap, or padding",
                    quote(other)
                ))));
            }
        }
    }
    Ok(())
}

fn count_statement(statements: &mut usize, line: usize) -> PResult<()> {
    *statements += 1;
    if *statements > MAX_STATEMENTS {
        return Err(ParseError::new(format!(
            "too many shapes and edges; the limit is {MAX_STATEMENTS}"
        ))
        .at_line(line));
    }
    Ok(())
}

fn keyword_example(keyword: &str) -> &'static str {
    match keyword {
        "layout" => "layout auto",
        "style" => "style polished",
        "theme" => "theme dark",
        "padding" => "padding 24",
        _ => "gap 32",
    }
}

fn apply_diagram_prop(spec: &mut Spec, p: &Tok) -> PResult<()> {
    let value = p.text.clone();
    match p.key.as_str() {
        "title" => spec.title = value.clone(),
        "subtitle" => spec.subtitle = value.clone(),
        "layout" => spec.layout = value.clone(),
        "style" => spec.style = value.clone(),
        "gap" | "padding" => {
            let n = prop_number(p).map_err(|e| e.prefixed("diagram "))?;
            if p.key == "gap" {
                spec.gap = n;
            } else {
                spec.padding = n;
            }
        }
        "slide" => spec.aspect = value.clone(),
        "theme" => spec.theme = value.clone(),
        "background" | "bg" => {
            if value.eq_ignore_ascii_case("transparent") {
                spec.transparent = Some(true);
            } else if !value.is_empty() || !spec.vars.contains_key("background") {
                // Go stores even an empty background, unlike other variables,
                // but an empty value never replaces a color.
                spec.vars.insert("background".to_string(), value.clone());
            }
        }
        "transparent" => {
            let flag = prop_bool(p)?;
            spec.transparent = Some(flag);
            return Ok(());
        }
        "foreground" | "fg" => set_theme_var(spec, "foreground", &value),
        "card" | "border" | "muted" | "accent" => set_theme_var(spec, &p.key.clone(), &value),
        key => match key.strip_prefix("var.") {
            Some(name) if !name.is_empty() => set_theme_var(spec, name, &value),
            _ => {
                return Err(ParseError::new(format!(
                    "unknown diagram property {}. See sceno docs spec for supported properties",
                    quote(key)
                )));
            }
        },
    }
    spec.props.insert(p.key.clone(), value);
    Ok(())
}

fn set_theme_var(spec: &mut Spec, key: &str, value: &str) {
    if !value.is_empty() {
        spec.vars.insert(theme_slot(key), value.to_string());
    }
}

/// Maps a theme variable to the palette slot it sets, so aliases that share
/// a slot (`var.bg`, `var.canvas`, `background`) resolve in source order.
/// Go keeps aliases as separate map keys and applies them in random order.
fn theme_slot(key: &str) -> String {
    let key = key.trim().to_ascii_lowercase();
    match key.as_str() {
        "background" | "bg" | "canvas" => "background",
        "foreground" | "fg" | "text" => "foreground",
        "code" | "codebg" | "code-background" => "code",
        "muted-foreground" | "mutedfg" | "muted-text" => "muted-foreground",
        "code-fg" | "codefg" => "code-fg",
        _ => return key,
    }
    .to_string()
}

// ---------------------------------------------------------------------------
// Shapes

/// `shape box api "Label" icon=server layer=1`, or `shape api "Label"`.
fn parse_shape(toks: &[Tok], start: usize) -> PResult<(NodeSpec, usize)> {
    let mut node = NodeSpec {
        kind: "box".to_string(),
        ..NodeSpec::default()
    };
    let mut props: Vec<&Tok> = Vec::new();
    let mut i = start;
    let mut raw_kind = String::new();
    if let Some(t) = toks.get(i)
        && t.kind == Kind::Word
        && !is_statement_word(&t.text)
        && is_shape_name(&t.text)
    {
        raw_kind = t.text.clone();
        node.kind = normalize_kind(&t.text);
        i += 1;
    }
    if let Some(t) = toks.get(i)
        && t.kind == Kind::Word
        && !is_statement_word(&t.text)
    {
        node.id = t.text.clone();
        i += 1;
    }
    if let Some(t) = toks.get(i)
        && t.kind == Kind::Str
    {
        node.label = t.text.clone();
        i += 1;
    }
    while i < toks.len() {
        let t = &toks[i];
        match t.kind {
            Kind::Arrow => {}
            Kind::Prop => props.push(t),
            Kind::Word if is_statement_word(&t.text) => break,
            _ => return Err(unexpected_shape_token(&node, &raw_kind, t)),
        }
        i += 1;
    }
    if let Err(e) = apply_node_props(&mut node, &props) {
        return Err(if node.id.is_empty() {
            e
        } else {
            e.prefixed(&format!("shape {}: ", quote(&node.id)))
        });
    }
    apply_variant_defaults(&mut node, &raw_kind);
    if node.id.is_empty() {
        return Err(ParseError::new("shape missing id"));
    }
    if node.label.is_empty() {
        node.label = node.id.clone();
    }
    Ok((node, i))
}

/// Explains a positional value that does not fit `shape KIND ID "Label"`.
fn unexpected_shape_token(node: &NodeSpec, raw_kind: &str, tok: &Tok) -> ParseError {
    if raw_kind.is_empty() && !node.id.is_empty() && node.label.is_empty() && tok.kind == Kind::Word
    {
        let mut e = ParseError::new(format!(
            "unknown shape kind {} before id {}; use one of: {}",
            quote(&node.id),
            quote(&tok.text),
            ALL_SHAPES.join(", ")
        ));
        e.nodes = vec![tok.text.clone()];
        return e;
    }
    if node.id.is_empty() {
        return ParseError::new(format!(
            "shape: unexpected {}; use shape KIND ID \"Label\" key=value",
            tok.describe()
        ));
    }
    ParseError::new(format!(
        "shape {}: unexpected {}; use shape KIND ID \"Label\" key=value (subtitle=\"...\" for a second line)",
        quote(&node.id),
        tok.describe()
    ))
}

/// Applies properties in source order so repeated or aliased keys resolve
/// like KDL: the last one wins.
fn apply_node_props(node: &mut NodeSpec, props: &[&Tok]) -> PResult<()> {
    let mut icon_pos: Option<&'static str> = None;
    let mut overlap: Option<bool> = None;
    let mut lang: Option<String> = None;
    let mut source: Option<String> = None;
    for &p in props {
        let key = p.key.as_str();
        match key {
            "id" => node.id = p.text.clone(),
            "label" => node.label = p.text.clone(),
            "subtitle" => node.subtitle = p.text.clone(),
            "kind" | "shape" => node.kind = normalize_kind(&p.text),
            "icon" => node.icon = p.text.clone(),
            "iconPos" | "icon-pos" | "iconpos" => {
                if !known_icon_position(&p.text) {
                    return Err(ParseError::new(format!(
                        "{key} must be one of {}, got {}",
                        ICON_POSITIONS.join(", "),
                        p.describe()
                    )));
                }
                icon_pos = Some(icon_position(&p.text));
            }
            "fill" => node.fill = p.text.clone(),
            "stroke" => node.stroke = p.text.clone(),
            "accent" => node.accent = p.text.clone(),
            "parent" => node.parent = p.text.clone(),
            "rightOf" | "leftOf" | "above" | "below" | "near" => {
                if p.text.trim().is_empty() {
                    return Err(ParseError::placement(
                        &node.id,
                        format!("{key} needs a shape ID on the same slide"),
                        format!("Name a grid shape on this slide or remove {key}."),
                    ));
                }
                if let Some(existing) = &node.relative
                    && existing.direction != key
                {
                    return Err(ParseError::placement(
                        &node.id,
                        format!(
                            "choose one placement direction, got {} and {key}",
                            existing.direction
                        ),
                        "Keep only one relative placement property on this shape.",
                    ));
                }
                node.relative = Some(Relative {
                    direction: key.to_string(),
                    target: p.text.clone(),
                });
            }
            "layer" | "col" | "column" => node.layer = prop_grid(p)?,
            "row" => node.row = prop_grid(p)?,
            "at" => {
                let (layer, row) = parse_grid_slot(p)?;
                node.layer = layer;
                if let Some(row) = row {
                    node.row = row;
                }
            }
            "w" | "h" | "fontSize" | "x" | "y" | "dx" | "dy" => {
                let n = prop_number(p)?;
                match key {
                    "w" => node.w = n,
                    "h" => node.h = n,
                    "fontSize" => node.font_size = n,
                    "x" => node.x = Some(n),
                    "y" => node.y = Some(n),
                    "dx" => node.dx = n,
                    _ => node.dy = n,
                }
            }
            "allowOverlap" | "allow-overlap" | "overlap" => overlap = Some(prop_overlap(p)?),
            "lang" | "language" => lang = Some(p.text.clone()),
            "source" | "body" => source = Some(p.text.clone()),
            _ => {
                return Err(ParseError::new(format!(
                    "unknown shape property {}. See sceno docs spec for supported properties",
                    quote(key)
                )));
            }
        }
        node.props.insert(p.key.clone(), p.text.clone());
    }
    if let Some(position) = icon_pos {
        node.props
            .insert("iconPos".to_string(), position.to_string());
    }
    if let Some(allow) = overlap {
        node.props
            .insert(crate::model::ALLOW_OVERLAP.to_string(), allow.to_string());
    }
    if let Some(lang) = lang {
        node.props.insert("lang".to_string(), lang);
    }
    if let Some(source) = source {
        node.code = source.clone();
        node.props.insert("source".to_string(), source);
    }
    canonicalize_numbers(node);
    if let Some(relative) = &node.relative {
        let keys: Vec<&str> = props
            .iter()
            .map(|p| p.key.as_str())
            .filter(|k| matches!(*k, "x" | "y" | "at" | "layer" | "col" | "column" | "row"))
            .collect();
        if !keys.is_empty() {
            let relation = format!("{}={}", relative.direction, relative.target);
            let keys = keys.join(", ");
            return Err(ParseError::placement(
                &node.id,
                format!("choose either {relation} or coordinates ({keys})"),
                format!(
                    "Remove the coordinate properties ({keys}) to keep {relation}, or remove the relation."
                ),
            ));
        }
    }
    Ok(())
}

/// Rewrites numeric and grid properties whose written text would not read
/// back as the resolved value. Downstream code (layout, advice, reports)
/// reads these props with Rust's float parser, so Go-only spellings such as
/// `1_00` or `0x1p4`, and grid keys overridden later in source order
/// (`at=2,1 layer=0 row=0`, `layer=2 col=0`), must hold the resolved value.
/// The `at` key itself stays present: it marks an explicit slot, so column
/// zero beats the edge rank.
fn canonicalize_numbers(node: &mut NodeSpec) {
    fn reads_as(text: &str, want: f64) -> bool {
        text.trim().parse::<f64>().ok() == Some(want)
    }
    fn fmt_num(n: f64) -> String {
        format!("{n}")
    }
    let mut set = |key: &str, want: f64| {
        if let Some(text) = node.props.get(key)
            && want.is_finite()
            && !reads_as(text, want)
        {
            node.props.insert(key.to_string(), fmt_num(want));
        }
    };
    set("w", node.w);
    set("h", node.h);
    set("fontSize", node.font_size);
    set("dx", node.dx);
    set("dy", node.dy);
    if let Some(x) = node.x {
        set("x", x);
    }
    if let Some(y) = node.y {
        set("y", y);
    }
    let (layer, row) = (f64::from(node.layer), f64::from(node.row));
    for key in ["layer", "col", "column"] {
        set(key, layer);
    }
    set("row", row);
    if let Some(at) = node.props.get("at") {
        let parts: Vec<&str> = at.split(',').collect();
        let consistent = reads_as(parts[0], layer) && parts.get(1).is_none_or(|r| reads_as(r, row));
        if !consistent {
            let text = if parts.len() > 1 {
                format!("{},{}", node.layer, node.row)
            } else {
                node.layer.to_string()
            };
            node.props.insert("at".to_string(), text);
        }
    }
}

fn apply_variant_defaults(node: &mut NodeSpec, raw_kind: &str) {
    if !node.accent.is_empty() || raw_kind.is_empty() {
        return;
    }
    let accent = match raw_kind.to_lowercase().as_str() {
        "info" => "#3b82f6",
        "warning" | "warn" => "#f59e0b",
        "tip" | "hint" => "#10b981",
        _ => return,
    };
    node.accent = accent.to_string();
    node.props.insert("accent".to_string(), accent.to_string());
}

// ---------------------------------------------------------------------------
// Edges

/// `edge api -> queue "Label"` or `edge from=api to=queue`.
fn parse_edge(toks: &[Tok], start: usize) -> PResult<(EdgeSpec, usize)> {
    let mut edge = EdgeSpec::default();
    let mut props: BTreeMap<String, &Tok> = BTreeMap::new();
    let mut label_set = false;
    let mut i = start;
    while i < toks.len() {
        let t = &toks[i];
        match t.kind {
            Kind::Prop => match t.key.as_str() {
                "from" | "to" | "label" | "fromSide" | "toSide" | "color" | "dashed" => {
                    props.insert(t.key.clone(), t);
                    edge.props.insert(t.key.clone(), t.text.clone());
                }
                key => {
                    return Err(ParseError::new(format!(
                        "unknown edge property {}. See sceno docs spec for supported properties",
                        quote(key)
                    )));
                }
            },
            Kind::Str => {
                if label_set {
                    return Err(ParseError::new(format!(
                        "edge {} -> {}: unexpected second label {}",
                        edge.from,
                        edge.to,
                        t.describe()
                    )));
                }
                edge.label = t.text.clone();
                label_set = true;
            }
            Kind::Arrow => {}
            Kind::Word => {
                if is_statement_word(&t.text) {
                    break;
                }
                if edge.from.is_empty() {
                    edge.from = t.text.clone();
                } else if edge.to.is_empty() {
                    edge.to = t.text.clone();
                } else {
                    return Err(ParseError::new(format!(
                        "edge {} -> {}: unexpected {}; write one edge statement per connection",
                        edge.from,
                        edge.to,
                        quote(&t.text)
                    )));
                }
            }
            _ => {
                return Err(ParseError::new(format!(
                    "edge: unexpected {}; use edge FROM -> TO \"Label\" key=value",
                    t.describe()
                )));
            }
        }
        i += 1;
    }
    if let Some(v) = props.get("from") {
        edge.from = v.text.clone();
    }
    if let Some(v) = props.get("to") {
        edge.to = v.text.clone();
    }
    if let Some(v) = props.get("label") {
        edge.label = v.text.clone();
    }
    if let Some(v) = props.get("fromSide") {
        edge.from_side = v.text.clone();
    }
    if let Some(v) = props.get("toSide") {
        edge.to_side = v.text.clone();
    }
    if let Some(v) = props.get("color") {
        edge.color = v.text.clone();
    }
    if let Some(v) = props.get("dashed") {
        let dashed = prop_bool(v)
            .map_err(|e| e.prefixed(&format!("edge {} -> {}: ", edge.from, edge.to)))?;
        edge.props.insert("dashed".to_string(), dashed.to_string());
    }
    if edge.from.is_empty() || edge.to.is_empty() {
        return Err(ParseError::new(
            "edge needs from and to (use: edge api -> queue)",
        ));
    }
    Ok((edge, i))
}

// ---------------------------------------------------------------------------
// Property values

/// Reads a number; quoted numerals are accepted, anything else is an error.
fn prop_number(p: &Tok) -> PResult<f64> {
    match p.vkind {
        Kind::Num => return Ok(p.num),
        Kind::Str => {
            if let Some(n) = lexer::parse_number(p.text.trim()) {
                return Ok(n);
            }
        }
        _ => {}
    }
    Err(ParseError::new(format!(
        "{} must be a number, got {}",
        p.key,
        p.describe()
    )))
}

/// Converts an integral value; out-of-range values clamp just past the valid
/// range so validation reports them without integer overflow.
fn grid_index(n: f64) -> Option<i32> {
    if n.is_nan() || n != n.trunc() {
        return None;
    }
    Some(if n < 0.0 {
        -1
    } else if n > f64::from(MAX_GRID_COORDINATE) {
        MAX_GRID_COORDINATE + 1
    } else {
        n as i32
    })
}

fn prop_grid(p: &Tok) -> PResult<i32> {
    if let Ok(n) = prop_number(p)
        && let Some(index) = grid_index(n)
    {
        return Ok(index);
    }
    Err(ParseError::new(format!(
        "{} must be an integer from 0 through {MAX_GRID_COORDINATE}, got {}",
        p.key,
        p.describe()
    )))
}

/// Reads `at=LAYER` or `at=LAYER,ROW`.
fn parse_grid_slot(p: &Tok) -> PResult<(i32, Option<i32>)> {
    let bad = || {
        ParseError::new(format!(
            "at must be LAYER,ROW with integers from 0 through {MAX_GRID_COORDINATE}, got {}",
            p.describe()
        ))
    };
    let text = if p.vkind == Kind::Bool { "" } else { &p.text };
    let parts: Vec<&str> = text.split(',').collect();
    if parts.len() > 2 {
        return Err(bad());
    }
    let mut values = Vec::with_capacity(2);
    for part in parts {
        let n = lexer::parse_number(part.trim()).ok_or_else(bad)?;
        values.push(grid_index(n).ok_or_else(bad)?);
    }
    Ok((values[0], values.get(1).copied()))
}

/// Reads true/false, quoted or not.
fn prop_bool(p: &Tok) -> PResult<bool> {
    if p.vkind == Kind::Bool {
        return Ok(p.flag);
    }
    match p.text.trim().to_lowercase().as_str() {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(ParseError::new(format!(
            "{} must be true or false, got {}",
            p.key,
            p.describe()
        ))),
    }
}

/// Reads `overlap=allow` or a boolean.
fn prop_overlap(p: &Tok) -> PResult<bool> {
    if p.vkind != Kind::Bool && p.text.trim().eq_ignore_ascii_case("allow") {
        return Ok(true);
    }
    prop_bool(p).map_err(|_| {
        ParseError::new(format!(
            "{} must be allow, true, or false, got {}",
            p.key,
            p.describe()
        ))
    })
}

// ---------------------------------------------------------------------------
// Defaults, colors and model conversion

fn bounded(value: f64) -> bool {
    value.is_finite() && value.abs() <= MAX_GEOMETRY_MAGNITUDE
}

fn apply_defaults(spec: &mut Spec) {
    if spec.layout.is_empty() {
        spec.layout = "auto".to_string();
    }
    if spec.style.is_empty() {
        spec.style = "polished".to_string();
    }
    let illustrated = spec.style == "illustrated";
    if bounded(spec.gap) && spec.gap <= 0.0 {
        spec.gap = if illustrated { 56.0 } else { 28.0 };
    }
    if bounded(spec.padding) && spec.padding <= 0.0 {
        spec.padding = if illustrated { 16.0 } else { 20.0 };
    }
    let all = spec
        .nodes
        .iter_mut()
        .chain(spec.slides.iter_mut().flat_map(|s| s.nodes.iter_mut()));
    for n in all {
        n.kind = normalize_kind(&n.kind);
        let set = |n: &mut NodeSpec, key: &str, value: &str| {
            n.props.insert(key.to_string(), value.to_string());
        };
        let card = illustrated
            && matches!(n.kind.as_str(), "box" | "actor")
            && !n.icon.is_empty()
            && n.props.get("iconPos").is_none_or(|pos| pos == "top");
        if card {
            set(n, "iconPos", "top");
            set(n, "illustrated", "true");
        }
        if n.stroke.is_empty() {
            let stroke = if !illustrated {
                "#e2e8f0"
            } else if spec.theme.trim().eq_ignore_ascii_case("dark") {
                "#455981"
            } else {
                "#b4bfd2"
            };
            n.stroke = stroke.into();
            set(n, "stroke", stroke);
        }
        if bounded(n.font_size) && n.font_size <= 0.0 {
            n.font_size = if card { 16.0 } else { 14.0 };
            set(n, "fontSize", if card { "16" } else { "14" });
        }
        match n.kind.as_str() {
            "infobox" if n.accent.is_empty() => {
                n.accent = "#7c3aed".to_string();
                set(n, "accent", "#7c3aed");
            }
            "note" if n.fill.is_empty() => {
                n.fill = "#fef9c3".to_string();
                set(n, "fill", "#fef9c3");
            }
            "textbox" if n.fill.is_empty() => {
                n.fill = "#f8fafc".to_string();
                set(n, "fill", "#f8fafc");
            }
            "code" if n.code.is_empty() && n.label.contains('\n') => {
                n.code = n.label.clone();
                let code = n.code.clone();
                set(n, "source", &code);
            }
            _ => {}
        }
    }
}

fn check_colors(spec: &Spec) -> PResult<()> {
    let check = |subject: String, value: &str, line: usize, nodes: Vec<String>| -> PResult<()> {
        if value.is_empty() || colors::valid_color(value) {
            return Ok(());
        }
        let mut e = ParseError::new(format!(
            "invalid color {} for {subject}: use {}",
            quote(value),
            colors::COLOR_SYNTAX
        ));
        e.fix = format!(
            "Replace the value with a color literal such as \"#7c3aed\"; accepted: {}.",
            colors::COLOR_SYNTAX
        );
        e.nodes = nodes;
        e.line = line;
        Err(e)
    };
    for (key, value) in &spec.vars {
        if key.trim().eq_ignore_ascii_case("transparent")
            && matches!(value.as_str(), "true" | "false" | "1" | "0")
        {
            continue;
        }
        check(
            format!("theme property {}", quote(key)),
            value,
            0,
            Vec::new(),
        )?;
    }
    let mut bodies: Vec<(usize, &[NodeSpec], &[EdgeSpec])> = vec![(0, &spec.nodes, &spec.edges)];
    for (i, s) in spec.slides.iter().enumerate() {
        bodies.push((i + 1, &s.nodes, &s.edges));
    }
    for (slide_index, nodes, edges) in bodies {
        let with_slide = |r: PResult<()>| {
            r.map_err(|mut e| {
                e.slide_index = slide_index;
                e
            })
        };
        for n in nodes {
            for (name, value) in [
                ("fill", &n.fill),
                ("stroke", &n.stroke),
                ("accent", &n.accent),
            ] {
                with_slide(check(
                    format!("{name} on shape {}", quote(&n.id)),
                    value,
                    n.line,
                    vec![n.id.clone()],
                ))?;
            }
        }
        for e in edges {
            with_slide(check(
                format!("color on edge {} -> {}", quote(&e.from), quote(&e.to)),
                &e.color,
                e.line,
                vec![e.from.clone(), e.to.clone()],
            ))?;
        }
    }
    Ok(())
}

fn to_node(n: NodeSpec) -> Node {
    Node {
        id: n.id,
        kind: n.kind,
        label: n.label,
        subtitle: n.subtitle,
        props: n.props,
        line: n.line,
        column: n.layer,
        row: n.row,
        rect: Default::default(),
        interior: None,
    }
}

fn to_edge(e: EdgeSpec) -> Edge {
    Edge {
        from: e.from,
        to: e.to,
        label: e.label,
        props: e.props,
        line: e.line,
        points: Vec::new(),
        label_rect: None,
        sides: None,
    }
}

fn build(spec: Spec) -> Vec<Diagram> {
    let mut props = spec.props.clone();
    props.insert("style".to_string(), spec.style.clone());
    // Theme props must resolve to the source-order winner whatever order a
    // renderer reads them in: drop alias spellings of `var.*` and
    // `bg=transparent`, then write one canonical key per palette slot.
    props.retain(|key, value| {
        !key.starts_with("var.")
            && !(matches!(key.as_str(), "background" | "bg")
                && value.eq_ignore_ascii_case("transparent"))
    });
    for (key, value) in &spec.vars {
        props.insert(format!("var.{key}"), value.clone());
    }
    if let Some(flag) = spec.transparent {
        props.insert("transparent".to_string(), flag.to_string());
    }
    let theme = match spec.theme.trim().to_lowercase().as_str() {
        "dark" => "dark",
        _ => "light",
    }
    .to_string();
    let mut aspect = spec.aspect.clone();
    if spec.slides.len() > 1 && aspect.is_empty() {
        aspect = "16x9".to_string();
    }
    let mut base = Diagram {
        title: spec.title.clone(),
        subtitle: spec.subtitle.clone(),
        layout: spec.layout.clone(),
        theme,
        aspect,
        deck_scale: None,
        gap: spec.gap,
        padding: spec.padding,
        props,
        nodes: Vec::new(),
        edges: Vec::new(),
    };
    if spec.slides.is_empty() {
        return vec![Diagram {
            nodes: spec.nodes.into_iter().map(to_node).collect(),
            edges: spec.edges.into_iter().map(to_edge).collect(),
            ..base
        }];
    }
    // Slides replace the diagram title with their own; keep the deck's name
    // for pages that present the whole deck.
    if !spec.title.trim().is_empty() {
        base.props
            .insert("deckTitle".to_string(), spec.title.clone());
    }
    spec.slides
        .into_iter()
        .map(|slide| {
            let mut props = base.props.clone();
            let layout = match slide.layout {
                Some(layout) => {
                    props.insert("layout".into(), layout.clone());
                    layout
                }
                None => base.layout.clone(),
            };
            if let Some(caption) = slide.caption {
                props.insert("caption".to_string(), caption);
            }
            if let Some(meter) = slide.meter {
                props.insert("meter".to_string(), meter.label);
                props.insert("start".to_string(), meter.start.to_string());
                props.insert("end".to_string(), meter.end.to_string());
                if let Some(ms) = meter.duration_ms {
                    props.insert("durationMs".to_string(), ms.to_string());
                }
            }
            Diagram {
                layout,
                title: if slide.title.is_empty() {
                    base.title.clone()
                } else {
                    slide.title
                },
                props,
                nodes: slide.nodes.into_iter().map(to_node).collect(),
                edges: slide.edges.into_iter().map(to_edge).collect(),
                ..base.clone()
            }
        })
        .collect()
}
