//! Verified geometry repairs for the CLI preview and Studio.
//!
//! Mirrors Go `diag.CollisionRepairs` and `repair.Preview`: a collision offers
//! the minimum single-axis move of its second node (`x`/`y` for fixed shapes,
//! `dx`/`dy` otherwise). Automatic repairs never allow overlap, change labels
//! or remove shapes. [`apply`] accepts only a repair the engine currently
//! offers, edits the one source statement that declares the target, and
//! re-evaluates to prove the targeted collision is gone without adding or
//! worsening structural findings. Other findings may remain.
use crate::engine::{self, Report};
use crate::model::{Diagram, Issue, Node, Rect};
use crate::parser::MAX_GEOMETRY_MAGNITUDE;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Layout gap used when a diagram does not set a positive finite `gap`
/// (mirrors `layout::DEFAULT_GAP`).
const DEFAULT_GAP: f64 = 28.0;
const SET_PROPERTY: &str = "set_property";
const COLLISION: &str = "collision";
const OCCLUDED: &str = "occluded";
const TEXT_OVERFLOW: &str = "text_overflow";
/// Go's readability and style categories plus Rust-only notices. Every other
/// code is structural and must not regress.
const NON_STRUCTURAL: [&str; 8] = [
    "dense_layout",
    "slide_crowded",
    "too_many_elements",
    "weak_hierarchy",
    "sparse_layout",
    "suggest_compact",
    "suggest_annotation",
    "misaligned",
];

/// A candidate declarative edit, serialized like Go's `diag.RepairOption`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Repair {
    pub action: String,
    pub target: String,
    pub properties: BTreeMap<String, String>,
    pub reason: String,
}

/// Current safe repairs for `issue` on the evaluated slide `d`: move the
/// second collision node by the minimum clearance on either axis. Returns
/// nothing for other codes or when the evidence no longer matches `d`.
pub fn candidates(d: &Diagram, issue: &Issue) -> Vec<Repair> {
    if issue.code != COLLISION {
        return Vec::new();
    }
    moves(d, issue, gap(d) / 2.)
}

/// The command-line report also describes how to declare a deliberate overlap.
/// Only the full-clearance geometry candidates above are eligible for apply().
pub(crate) fn suggestions(d: &Diagram, issue: &Issue) -> Vec<Repair> {
    let margin = match issue.code.as_str() {
        COLLISION => gap(d) / 2.,
        OCCLUDED => 0.,
        _ => return Vec::new(),
    };
    let mut changes = moves(d, issue, margin);
    if let Some(first) = changes.first() {
        changes.push(Repair{
            action:SET_PROPERTY.into(),
            target:first.target.clone(),
            properties:BTreeMap::from([("overlap".into(),"allow".into())]),
            reason:"Declare an intentional overlap by hand. Source order controls which item appears in front within its plane.".into(),
        });
    }
    changes
}

fn moves(d: &Diagram, issue: &Issue, margin: f64) -> Vec<Repair> {
    if issue.nodes.len() != 2 || issue.nodes[0] == issue.nodes[1] {
        return Vec::new();
    }
    let (Some(a), Some(b)) = (node(d, &issue.nodes[0]), node(d, &issue.nodes[1])) else {
        return Vec::new();
    };
    if !overlaps(a.rect, b.rect, margin) {
        return Vec::new();
    }
    let (move_x, move_y) = escape(a.rect, b.rect, margin);
    let (dx, dy) = (num(b, "dx").unwrap_or(0.0), num(b, "dy").unwrap_or(0.0));
    let fixed = num(b, "x").is_some() && num(b, "y").is_some();
    let (px, py, vx, vy) = if fixed {
        ("x", "y", b.rect.x - dx + move_x, b.rect.y - dy + move_y)
    } else {
        ("dx", "dy", dx + move_x, dy + move_y)
    };
    [
        (px, vx, move_x, "horizontally"),
        (py, vy, move_y, "vertically"),
    ]
    .into_iter()
    .filter(|(_, value, _, _)| value.is_finite() && value.abs() <= MAX_GEOMETRY_MAGNITUDE)
    .map(|(key, value, delta, axis)| Repair {
        action: SET_PROPERTY.to_string(),
        target: b.id.clone(),
        properties: BTreeMap::from([(key.to_string(), format_number(value))]),
        reason: format!(
            "move {:?} {axis} by {}px, the minimum clearance on that axis",
            b.id,
            format_number(delta)
        ),
    })
    .collect()
}

/// Applies `repair` to the collision between `nodes` on the 1-based
/// `slide_index` and returns the updated source, or the reason it was refused.
pub fn apply(
    source: &str,
    slide_index: usize,
    nodes: &[String],
    repair: &Repair,
) -> Result<String, String> {
    let proposal = review(
        source,
        &engine::evaluate(source),
        slide_index,
        nodes,
        repair,
    )?;
    if proposal.reasons.is_empty() {
        Ok(proposal.source)
    } else {
        Err(proposal.reasons.join(" "))
    }
}

/// A proposed edit and the findings it produced, including rejected moves.
/// A nonempty reasons list rules out applying the change.
pub struct Review {
    pub source: String,
    pub report: Report,
    pub reasons: Vec<String>,
}

/// Review against the already evaluated source for this exact revision.
/// The editor checks the revision again before writing the proposed source.
pub fn review(
    source: &str,
    before: &Report,
    slide_index: usize,
    nodes: &[String],
    repair: &Repair,
) -> Result<Review, String> {
    if before.slides.is_empty() {
        return Err("The source does not parse; fix syntax errors before repairing.".into());
    }
    let slide = slide_index
        .checked_sub(1)
        .and_then(|i| before.slides.get(i))
        .ok_or_else(|| format!("Slide {slide_index} does not exist."))?;
    let issue = all_issues(before)
        .find(|i| i.code == COLLISION && i.slide_index == slide_index && i.nodes == nodes)
        .ok_or("The targeted collision is stale or does not belong to the requested slide.")?;
    let offered = candidates(slide, issue).iter().any(|c| {
        c.action == repair.action && c.target == repair.target && c.properties == repair.properties
    });
    if !offered {
        return Err(
            "The requested repair is not a current offered repair for this collision.".into(),
        );
    }
    geometry_properties(&repair.properties)?;
    let target = node(slide, &repair.target).ok_or("The repair target is not on this slide.")?;
    let sharing = before
        .slides
        .iter()
        .flat_map(|s| {
            s.nodes
                .iter()
                .map(|n| n.line)
                .chain(s.edges.iter().map(|e| e.line))
        })
        .filter(|line| *line == target.line)
        .count();
    if target.line == 0 || sharing != 1 {
        return Err(format!(
            "Shape {:?} shares source line {} with another statement; edit it by hand.",
            repair.target, target.line
        ));
    }
    let updated = set_node_properties(source, target.line, &repair.target, &repair.properties)?;
    let after = engine::evaluate(&updated);
    same_scene(
        before,
        &after,
        slide_index,
        &repair.target,
        &repair.properties,
    )?;
    let key = issue_key(issue);
    let mut reasons = structural_regressions(before, &after);
    if all_issues(&after).any(|i| issue_key(i) == key) {
        reasons.insert(0, "The targeted collision remains after the edit.".into());
    }
    Ok(Review {
        source: updated,
        report: after,
        reasons,
    })
}

fn node<'a>(d: &'a Diagram, id: &str) -> Option<&'a Node> {
    d.nodes.iter().find(|n| n.id == id)
}

fn num(n: &Node, key: &str) -> Option<f64> {
    n.props
        .get(key)
        .and_then(|s| s.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite())
}

fn gap(d: &Diagram) -> f64 {
    if d.gap > 0.0 && d.gap.is_finite() {
        d.gap
    } else {
        DEFAULT_GAP
    }
}

fn overlaps(a: Rect, b: Rect, gap: f64) -> bool {
    a.right() + gap > b.x
        && b.right() + gap > a.x
        && a.bottom() + gap > b.y
        && b.bottom() + gap > a.y
}

/// Minimum single-axis escape for `b` (mirrors `layout::collision::describe`).
fn escape(a: Rect, b: Rect, margin: f64) -> (f64, f64) {
    let x = if b.cx() < a.cx() {
        a.x - margin - b.right()
    } else {
        a.right() + margin - b.x
    };
    let y = if b.cy() < a.cy() {
        a.y - margin - b.bottom()
    } else {
        a.bottom() + margin - b.y
    };
    (x, y)
}

fn intersection_area(a: Rect, b: Rect) -> f64 {
    let w = a.right().min(b.right()) - a.x.max(b.x);
    let h = a.bottom().min(b.bottom()) - a.y.max(b.y);
    w.max(0.0) * h.max(0.0)
}

/// Shortest exact decimal, like Go's `FormatFloat(v, 'f', -1, 64)`. KDL
/// accepts fractions; rounding could leave the collision in place.
fn format_number(v: f64) -> String {
    if v == 0.0 {
        "0".to_string()
    } else {
        format!("{v}")
    }
}

fn geometry_properties(properties: &BTreeMap<String, String>) -> Result<(), String> {
    if properties.is_empty() {
        return Err("The repair has no properties.".into());
    }
    for (key, value) in properties {
        if !matches!(key.as_str(), "x" | "y" | "dx" | "dy") {
            return Err(format!(
                "Property {key:?} is not an automatic geometry repair."
            ));
        }
        let valid = !value.is_empty()
            && value
                .bytes()
                .all(|c| c.is_ascii_digit() || b".-+eE".contains(&c))
            && value
                .parse::<f64>()
                .is_ok_and(|n| n.is_finite() && n.abs() <= MAX_GEOMETRY_MAGNITUDE);
        if !valid {
            return Err(format!("Invalid geometry value {value:?} for {key:?}."));
        }
    }
    Ok(())
}

fn all_issues(report: &Report) -> impl Iterator<Item = &Issue> {
    report.errors.iter().chain(&report.warnings)
}

/// Semantic identity: slide, code and participants, ignoring prose and geometry.
fn issue_key(issue: &Issue) -> String {
    let mut nodes = issue.nodes.clone();
    nodes.sort();
    serde_json::to_string(&(issue.slide_index, &issue.code, nodes)).expect("serializable key")
}

/// Requires the edit to change nothing but the repaired properties of the
/// target on its own slide. Computed geometry is compared separately.
fn same_scene(
    before: &Report,
    after: &Report,
    slide_index: usize,
    target: &str,
    properties: &BTreeMap<String, String>,
) -> Result<(), String> {
    if after.slides.is_empty() {
        return Err("The proposed source does not parse or evaluate.".into());
    }
    if after.slides.len() != before.slides.len() {
        return Err("The edit changes the number of slides.".into());
    }
    for (index, (old, new)) in before.slides.iter().zip(&after.slides).enumerate() {
        let mut expected = declared(old);
        if index + 1 == slide_index {
            let Some(n) = expected.nodes.iter_mut().find(|n| n.id == target) else {
                return Err("The repair target is not on this slide.".into());
            };
            for (key, value) in properties {
                n.props.insert(key.clone(), value.clone());
            }
        }
        if expected != declared(new) {
            return Err(format!(
                "The edit changes more than {target:?} {:?} on slide {slide_index}.",
                properties.keys().collect::<Vec<_>>()
            ));
        }
    }
    Ok(())
}

/// The author-declared scene with all computed placement and routing cleared.
fn declared(d: &Diagram) -> Diagram {
    let mut d = d.clone();
    d.deck_scale = None;
    for n in &mut d.nodes {
        n.rect = Rect::default();
        n.column = 0;
        n.row = 0;
        n.interior = None;
    }
    for e in &mut d.edges {
        e.points.clear();
        e.label_rect = None;
        e.sides = None;
    }
    d
}

struct Observed {
    severity: u8,
    evidence: String,
    area: Option<f64>,
    issue: Issue,
}

/// Port of Go `structuralRegressions`: each remaining structural finding needs
/// a prior one with identical evidence and equal or higher severity.
fn structural_regressions(before: &Report, after: &Report) -> Vec<String> {
    let prior = structural_evidence(before);
    let next = structural_evidence(after);
    let mut reasons = Vec::new();
    for (key, current) in &next {
        let old: &[Observed] = prior.get(key).map_or(&[], Vec::as_slice);
        let first = &current[0].issue;
        if current.len() > old.len() {
            reasons.push(format!(
                "The edit introduces or increases a structural finding on slide {}: {}.",
                first.slide_index, first.code
            ));
            continue;
        }
        let mut used = vec![false; old.len()];
        for candidate in current {
            let matched = old.iter().enumerate().position(|(i, p)| {
                !used[i] && p.evidence == candidate.evidence && p.severity >= candidate.severity
            });
            if let Some(i) = matched {
                used[i] = true;
                continue;
            }
            let mut reason = "changes structural evidence whose non-worsening cannot be verified";
            for (i, previous) in old.iter().enumerate() {
                if used[i] {
                    continue;
                }
                if previous.evidence == candidate.evidence && previous.severity < candidate.severity
                {
                    reason = "escalates a structural warning to an error";
                    break;
                }
                if let (Some(a), Some(b)) = (previous.area, candidate.area)
                    && b > a
                {
                    reason = "increases an existing structural overlap area";
                }
            }
            reasons.push(format!(
                "The edit {reason} on slide {}: {}.",
                candidate.issue.slide_index, candidate.issue.code
            ));
            break;
        }
    }
    reasons
}

fn structural_evidence(report: &Report) -> BTreeMap<String, Vec<Observed>> {
    let mut groups: BTreeMap<String, Vec<Observed>> = BTreeMap::new();
    // Errors first so a warning cannot consume the only prior error that
    // justifies a remaining error with the same evidence.
    for (severity, issues) in [(2u8, &report.errors), (1u8, &report.warnings)] {
        for issue in issues {
            if severity == 1 && NON_STRUCTURAL.contains(&issue.code.as_str()) {
                continue;
            }
            let slide = issue
                .slide_index
                .checked_sub(1)
                .and_then(|i| report.slides.get(i));
            let (evidence, area) = evidence(issue, slide);
            groups.entry(issue_key(issue)).or_default().push(Observed {
                severity,
                evidence,
                area,
                issue: issue.clone(),
            });
        }
    }
    groups
}

/// Evidence that decides whether a remaining structural finding is unchanged.
///
/// Pairwise overlap findings (`collision`, `occluded`) depend only on their
/// two participants' bounds, so they carry the message plus both rects and
/// the intersection area: moving an unrelated shape leaves them intact, while
/// any change to either participant still counts as changed evidence.
/// `text_overflow` depends only on its node's own content and size, never on
/// its position. Every other finding conservatively keeps the whole scene.
fn evidence(issue: &Issue, slide: Option<&Diagram>) -> (String, Option<f64>) {
    let participants: Option<Vec<&Node>> = slide.and_then(|d| {
        issue
            .nodes
            .iter()
            .map(|id| node(d, id))
            .collect::<Option<Vec<_>>>()
    });
    match (issue.code.as_str(), participants.as_deref()) {
        (COLLISION | OCCLUDED, Some([a, b])) if a.id != b.id => {
            let data = serde_json::to_string(&(&issue.message, [a.rect, b.rect]))
                .expect("serializable evidence");
            return (data, Some(intersection_area(a.rect, b.rect)));
        }
        (TEXT_OVERFLOW, Some([n])) => {
            let mut content = (*n).clone();
            for key in ["x", "y", "dx", "dy"] {
                content.props.remove(key);
            }
            content.line = 0;
            content.rect.x = 0.0;
            content.rect.y = 0.0;
            let data =
                serde_json::to_string(&(&issue.message, content)).expect("serializable evidence");
            return (data, None);
        }
        _ => {}
    }
    let scene = slide.map(|d| {
        let nodes: Vec<_> = d.nodes.iter().map(|n| (&n.id, n.rect)).collect();
        let edges: Vec<_> = d.edges.iter().map(|e| (&e.points, e.label_rect)).collect();
        (nodes, edges)
    });
    let data = serde_json::to_string(&(&issue.message, scene)).expect("serializable evidence");
    (data, None)
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum TokKind {
    Word,
    Str,
    Prop,
    Arrow,
}

/// A raw token ending at byte `end` of its line; `value` starts a property value.
#[derive(Debug, Clone)]
struct RawTok {
    kind: TokKind,
    end: usize,
    value: usize,
    key: String,
    text: String,
}

/// Byte offset of a `//` comment outside quotes (mirrors the parser's
/// `strip_comment`), or the line length.
fn comment_start(line: &str) -> usize {
    let bytes = line.as_bytes();
    let mut quoted = false;
    let mut i = 0;
    while i < bytes.len() {
        if quoted && bytes[i] == b'\\' {
            i += 2;
            continue;
        }
        if bytes[i] == b'"' {
            quoted = !quoted;
        } else if !quoted && bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'/') {
            return i;
        }
        i += 1;
    }
    bytes.len()
}

fn quoted_end(bytes: &[u8], start: usize) -> Result<usize, String> {
    let mut i = start + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => return Ok(i + 1),
            b'\\' => i += 2,
            _ => i += 1,
        }
    }
    Err("The target statement has an unterminated string.".into())
}

/// Splits comment-free code like the parser's lexer, keeping byte spans.
fn raw_tokens(code: &str) -> Result<Vec<RawTok>, String> {
    let bytes = code.as_bytes();
    let next = |i| code[i..].chars().next().expect("within statement");
    let arrow = |i: usize| bytes.get(i) == Some(&b'-') && bytes.get(i + 1) == Some(&b'>');
    let tok = |kind, start: usize, end, value, key: &str| RawTok {
        kind,
        end,
        value,
        key: key.to_string(),
        text: code[start..end].to_string(),
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if next(i).is_whitespace() {
            i += next(i).len_utf8();
        } else if arrow(i) {
            out.push(tok(TokKind::Arrow, i, i + 2, i + 2, ""));
            i += 2;
        } else if bytes[i] == b'"' {
            let end = quoted_end(bytes, i)?;
            out.push(tok(TokKind::Str, i, end, end, ""));
            i = end;
        } else {
            let start = i;
            while i < bytes.len()
                && !next(i).is_whitespace()
                && bytes[i] != b'='
                && bytes[i] != b'"'
                && !arrow(i)
            {
                i += next(i).len_utf8();
            }
            if bytes.get(i) != Some(&b'=') {
                out.push(tok(TokKind::Word, start, i, i, ""));
                continue;
            }
            let key = &code[start..i];
            i += next(i).len_utf8();
            let value = i;
            if bytes.get(i) == Some(&b'"') {
                i = quoted_end(bytes, i)?;
            } else {
                while i < bytes.len() && !next(i).is_whitespace() && !arrow(i) {
                    i += next(i).len_utf8();
                }
            }
            out.push(tok(TokKind::Prop, start, i, value, key));
        }
    }
    Ok(out)
}

/// Rewrites or appends `properties` on the single shape statement for
/// `target` at 1-based `line`, leaving labels, strings and comments intact.
fn set_node_properties(
    source: &str,
    line: usize,
    target: &str,
    properties: &BTreeMap<String, String>,
) -> Result<String, String> {
    let mut lines: Vec<&str> = source.split_inclusive('\n').collect();
    let index = line
        .checked_sub(1)
        .filter(|i| *i < lines.len())
        .ok_or("The target line is missing.")?;
    let full = lines[index];
    let body = full.trim_end_matches(['\n', '\r']);
    let ending = &full[body.len()..];
    let code = &body[..comment_start(body)];
    let tokens = raw_tokens(code)?;
    let statement = matches!(tokens.first(), Some(t) if t.kind == TokKind::Word && matches!(t.text.as_str(), "shape" | "node" | "code"));
    // The parser has already resolved the target and apply() checked this
    // line contains exactly one shape. Follow the same optional kind/id order.
    let mut at = 1;
    if tokens.get(at).is_some_and(|t| {
        t.kind == TokKind::Word
            && crate::parser::ALL_SHAPES.contains(&t.text.to_ascii_lowercase().as_str())
    }) {
        at += 1;
    }
    let positional = tokens
        .get(at)
        .is_some_and(|t| t.kind == TokKind::Word && t.text == target);
    at += usize::from(positional);
    if tokens.get(at).is_some_and(|t| t.kind == TokKind::Str) {
        at += 1;
    }
    let props = tokens.get(at..).unwrap_or_default();
    let keyed = props.iter().any(|t| t.key == "id");
    if !statement || (!positional && !keyed) {
        return Err(format!(
            "Line {line} is not a single shape statement for {target:?}."
        ));
    }
    if props.iter().any(|t| t.kind != TokKind::Prop) {
        return Err(format!(
            "Line {line} holds more than one plain shape statement for {target:?}."
        ));
    }
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let mut additions = Vec::new();
    for (key, value) in properties {
        let matches: Vec<&RawTok> = tokens
            .iter()
            .filter(|t| t.kind == TokKind::Prop && t.key == *key)
            .collect();
        match matches.as_slice() {
            [] => additions.push(format!("{key}={value}")),
            [t] => edits.push((t.value, t.end, value.clone())),
            _ => {
                return Err(format!(
                    "Shape {target:?} repeats property {key:?}; edit it by hand."
                ));
            }
        }
    }
    if !additions.is_empty() {
        let end = tokens.last().map_or(0, |t| t.end);
        edits.push((end, end, format!(" {}", additions.join(" "))));
    }
    edits.sort_by_key(|e| std::cmp::Reverse(e.0));
    let mut edited = body.to_string();
    for (start, end, value) in edits {
        edited.replace_range(start..end, &value);
    }
    edited.push_str(ending);
    lines[index] = &edited;
    Ok(lines.concat())
}

#[cfg(test)]
mod tests;
