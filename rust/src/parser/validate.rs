//! Referential and layout checks (Go `spec.Validate` and `validatePlacements`).
use super::{
    ALL_SHAPES, CODE_LAYOUT, CODE_MISSING_NODE, CODE_MISSING_POS, CODE_PARSE, CODE_UNKNOWN_ICON,
    EdgeSpec, ICON_NAMES, MAX_GEOMETRY_MAGNITUDE, MAX_GRID_COORDINATE, NodeSpec, Spec, bounded,
    is_container, is_known_kind, quote,
};
use crate::model::Issue;
use std::collections::{HashMap, HashSet};

fn issue(code: &str, message: String, fix: impl Into<String>) -> Issue {
    Issue {
        code: code.to_string(),
        message,
        fix: fix.into(),
        ..Issue::default()
    }
}

fn on(mut i: Issue, line: usize, nodes: &[&str]) -> Issue {
    i.line = line;
    i.nodes = nodes.iter().map(|s| s.to_string()).collect();
    i
}

pub(super) fn validate(spec: &Spec) -> Vec<Issue> {
    for (name, value) in [("gap", spec.gap), ("padding", spec.padding)] {
        if !bounded(value) {
            return vec![issue(
                CODE_PARSE,
                format!(
                    "diagram {name} must be a finite number between -{MAX_GEOMETRY_MAGNITUDE} and {MAX_GEOMETRY_MAGNITUDE}"
                ),
                "Use bounded numeric gap and padding values, such as gap=32 padding=24.",
            )];
        }
    }
    if !matches!(spec.layout.as_str(), "" | "auto" | "hybrid" | "free") {
        return vec![issue(
            CODE_PARSE,
            format!("unknown layout {}", quote(&spec.layout)),
            "Use layout=auto, layout=hybrid, or layout=free.",
        )];
    }
    if !matches!(
        spec.style.as_str(),
        "" | "polished" | "sketch" | "illustrated"
    ) {
        return vec![issue(
            CODE_PARSE,
            format!("unknown style {}", quote(&spec.style)),
            "Use style=polished, style=illustrated or style=sketch.",
        )];
    }
    if !matches!(spec.aspect.as_str(), "" | "16x9" | "4x3") {
        return vec![issue(
            CODE_PARSE,
            format!("unknown slide aspect {}", quote(&spec.aspect)),
            "Use slide=16x9 or slide=4x3, or remove slide= for a plain canvas.",
        )];
    }
    if !matches!(
        spec.theme.trim().to_lowercase().as_str(),
        "" | "light" | "dark"
    ) {
        return vec![issue(
            CODE_PARSE,
            format!("unknown theme {}", quote(&spec.theme)),
            "Use theme=light or theme=dark; override individual colors with foreground=, card=, or var.NAME=.",
        )];
    }
    if spec.slides.is_empty() && spec.nodes.is_empty() {
        if !spec.edges.is_empty() {
            return validate_body(&[], &spec.edges, &spec.layout);
        }
        return vec![issue(
            CODE_PARSE,
            "diagram has no shapes — add shape statements or slide { } blocks".to_string(),
            "Run `sceno init -o sceno.kdl` or add: shape box start \"Start\" at=0,0",
        )];
    }
    if spec.slides.is_empty() {
        return validate_body(&spec.nodes, &spec.edges, &spec.layout);
    }
    let mut issues = Vec::new();
    for (i, slide) in spec.slides.iter().enumerate() {
        if slide.title.is_empty() {
            let mut missing = issue(
                CODE_PARSE,
                format!("slide[{i}]: slide missing title"),
                "Use: slide \"Slide title\" { ... }",
            );
            missing.line = slide.line;
            missing.slide_index = i + 1;
            issues.push(missing);
        }
        let layout = slide.layout.as_deref().unwrap_or(&spec.layout);
        if !matches!(layout, "auto" | "hybrid" | "free") {
            let mut invalid = issue(
                CODE_PARSE,
                format!("unknown slide layout {}", quote(layout)),
                "Use layout=auto, layout=hybrid, or layout=free.",
            );
            invalid.line = slide.line;
            invalid.slide_index = i + 1;
            issues.push(invalid);
            continue;
        }
        for mut found in validate_body(&slide.nodes, &slide.edges, layout) {
            found.slide_index = i + 1;
            issues.push(found);
        }
    }
    issues
}

fn validate_body(nodes: &[NodeSpec], edges: &[EdgeSpec], layout: &str) -> Vec<Issue> {
    let mut issues = Vec::new();
    let mut ids: HashSet<&str> = HashSet::new();
    let mut by_id: HashMap<&str, &NodeSpec> = HashMap::new();

    for n in nodes {
        let id = n.id.as_str();
        if id.is_empty() {
            issues.push(on(
                issue(
                    CODE_PARSE,
                    "shape missing id".to_string(),
                    "Use: shape box myid \"Label\" — every shape needs a unique id.",
                ),
                n.line,
                &[],
            ));
            continue;
        }
        if !ids.insert(id) {
            issues.push(on(
                issue(
                    CODE_PARSE,
                    format!("duplicate node id {}", quote(id)),
                    "Rename one of the shapes to a unique id.",
                ),
                n.line,
                &[id],
            ));
        }
        by_id.insert(id, n);
        let grid = 0..=MAX_GRID_COORDINATE;
        if !grid.contains(&n.row) || !grid.contains(&n.layer) {
            issues.push(on(
                issue(
                    CODE_PARSE,
                    format!(
                        "node {} grid coordinates must be between 0 and {MAX_GRID_COORDINATE}",
                        quote(id)
                    ),
                    "Use bounded nonnegative row/layer or at coordinates; start with at=0,0.",
                ),
                n.line,
                &[id],
            ));
        }
        let mut values = vec![
            ("w", n.w),
            ("h", n.h),
            ("fontSize", n.font_size),
            ("dx", n.dx),
            ("dy", n.dy),
        ];
        if let Some(x) = n.x {
            values.push(("x", x));
        }
        if let Some(y) = n.y {
            values.push(("y", y));
        }
        for (name, value) in values {
            if !bounded(value) {
                issues.push(on(
                    issue(
                        CODE_PARSE,
                        format!(
                            "node {} {name} must be a finite number between -{MAX_GEOMETRY_MAGNITUDE} and {MAX_GEOMETRY_MAGNITUDE}",
                            quote(id)
                        ),
                        "Replace nonfinite or excessively large values with bounded numeric geometry.",
                    ),
                    n.line,
                    &[id],
                ));
            }
        }
        if !is_known_kind(&n.kind) {
            issues.push(on(
                issue(
                    CODE_PARSE,
                    format!("unknown shape {} on node {}", quote(&n.kind), quote(id)),
                    format!(
                        "Use: sceno docs shapes — allowed: {}",
                        ALL_SHAPES.join(", ")
                    ),
                ),
                n.line,
                &[id],
            ));
        }
        if !n.icon.is_empty() && !ICON_NAMES.contains(&n.icon.as_str()) {
            issues.push(on(
                issue(
                    CODE_UNKNOWN_ICON,
                    format!("unknown icon {} on node {}", quote(&n.icon), quote(id)),
                    format!("Use: sceno docs icons — allowed: {}", ICON_NAMES.join(", ")),
                ),
                n.line,
                &[id],
            ));
        }
        if n.x.is_none() != n.y.is_none() {
            issues.push(on(
                issue(
                    CODE_MISSING_POS,
                    format!("node {} must set x and y together", quote(id)),
                    "Add the missing coordinate, or remove both and use at/layer/row with optional dx/dy.",
                ),
                n.line,
                &[id],
            ));
        }
        if n.kind == "code" && n.code.is_empty() && !n.label.contains('\n') {
            issues.push(on(
                issue(
                    CODE_PARSE,
                    format!("code block {} needs source= or multiline body", quote(id)),
                    "Use: code myid lang=go source=\"package main\\n\" or a quoted multiline label.",
                ),
                n.line,
                &[id],
            ));
        }
        if !n.parent.is_empty() && n.parent == n.id {
            issues.push(on(
                issue(
                    CODE_PARSE,
                    format!("node {} cannot be its own parent", quote(id)),
                    "Set parent= to another lane/container id.",
                ),
                n.line,
                &[id],
            ));
        }
    }

    for e in edges {
        let pair = [e.from.as_str(), e.to.as_str()];
        if e.from.is_empty() || e.to.is_empty() {
            issues.push(on(
                issue(
                    CODE_PARSE,
                    "edge needs from and to node ids".to_string(),
                    "Use: edge fromId -> toId",
                ),
                e.line,
                &[],
            ));
            continue;
        }
        let missing = |id: &str| {
            on(
                issue(
                    CODE_MISSING_NODE,
                    format!("edge references unknown node {}", quote(id)),
                    format!("Add: shape box {id} \"Label\" before the edge."),
                ),
                e.line,
                &pair,
            )
        };
        if !ids.contains(e.from.as_str()) {
            issues.push(missing(&e.from));
        }
        for (name, value) in [("fromSide", &e.from_side), ("toSide", &e.to_side)] {
            if !matches!(
                value.as_str(),
                "" | "top" | "right" | "bottom" | "left" | "auto"
            ) {
                issues.push(on(
                    issue(
                        CODE_PARSE,
                        format!(
                            "edge {} -> {} {name} {} is not a side",
                            e.from,
                            e.to,
                            quote(value)
                        ),
                        "Use top, right, bottom, left, or auto, or remove the property to let routing choose.",
                    ),
                    e.line,
                    &pair,
                ));
            }
        }
        if !ids.contains(e.to.as_str()) {
            issues.push(missing(&e.to));
        }
    }

    for n in nodes {
        if n.parent.is_empty() {
            continue;
        }
        let pair = [n.id.as_str(), n.parent.as_str()];
        match by_id.get(n.parent.as_str()) {
            None => issues.push(on(
                issue(
                    CODE_MISSING_NODE,
                    format!(
                        "node {} parent {} not found",
                        quote(&n.id),
                        quote(&n.parent)
                    ),
                    "Define the parent lane/container shape first in the same slide or diagram.",
                ),
                n.line,
                &pair,
            )),
            Some(parent) if !is_container(&parent.kind) => issues.push(on(
                issue(
                    CODE_PARSE,
                    format!(
                        "node {} parent {} is not a lane, frame, or container",
                        quote(&n.id),
                        quote(&n.parent)
                    ),
                    "Use a lane/frame/group as parent, or remove parent= from the child.",
                ),
                n.line,
                &pair,
            )),
            Some(_) => {}
        }
    }

    issues.extend(validate_placements(nodes, &by_id, layout));
    issues.extend(parent_cycles(nodes, &by_id));

    if layout == "free" {
        for n in nodes {
            if n.relative.is_none() && (n.x.is_none() || n.y.is_none()) {
                issues.push(on(
                    issue(
                        CODE_MISSING_POS,
                        format!("node {} missing x/y (layout: free)", quote(&n.id)),
                        "Add x= and y= to the shape, or use layout=auto with layer/row/at.",
                    ),
                    n.line,
                    &[&n.id],
                ));
            }
        }
    }
    issues
}

/// Reports each parent cycle once. Nodes are colored so long acyclic chains
/// stay linear instead of being re-walked from every member.
fn parent_cycles(nodes: &[NodeSpec], by_id: &HashMap<&str, &NodeSpec>) -> Vec<Issue> {
    let mut issues = Vec::new();
    let mut done: HashSet<&str> = HashSet::new();
    for n in nodes {
        let mut path: Vec<&str> = Vec::new();
        let mut on_path: HashSet<&str> = HashSet::new();
        let mut id = n.id.as_str();
        while !id.is_empty() && !done.contains(id) {
            if !on_path.insert(id) {
                issues.push(on(
                    issue(
                        CODE_PARSE,
                        format!("parent cycle includes node {}", quote(id)),
                        "Remove one parent= link so container nesting forms a tree.",
                    ),
                    by_id.get(id).map_or(0, |n| n.line),
                    &[id],
                ));
                break;
            }
            path.push(id);
            match by_id.get(id) {
                Some(node) => id = node.parent.as_str(),
                None => break,
            }
        }
        done.extend(path);
    }
    issues
}

/// Relative references are local to one slide and need real grid slots;
/// fixed shapes and fitted containers get their geometry outside the grid.
fn validate_placements(
    nodes: &[NodeSpec],
    by_id: &HashMap<&str, &NodeSpec>,
    layout: &str,
) -> Vec<Issue> {
    if nodes.iter().all(|n| n.relative.is_none()) {
        return Vec::new();
    }
    let parents: HashSet<&str> = nodes
        .iter()
        .filter(|n| {
            !n.parent.is_empty()
                && by_id
                    .get(n.parent.as_str())
                    .is_some_and(|p| is_container(&p.kind))
        })
        .map(|n| n.parent.as_str())
        .collect();
    let mut issues = Vec::new();
    for n in nodes {
        let Some(r) = &n.relative else { continue };
        let target = by_id.get(r.target.as_str());
        if layout == "free" {
            issues.push(on(
                issue(
                    CODE_LAYOUT,
                    format!("shape {} uses {} in free layout", quote(&n.id), r.direction),
                    "Use layout=auto or layout=hybrid for relative placement, or replace the relation with x and y.",
                ),
                n.line,
                &[&n.id],
            ));
        } else if target.is_none() {
            issues.push(on(
                issue(
                    CODE_MISSING_NODE,
                    format!(
                        "shape {} uses {}={} but that shape does not exist on this slide",
                        quote(&n.id),
                        r.direction,
                        r.target
                    ),
                    "Use the case-sensitive id of a grid shape on this slide.",
                ),
                n.line,
                &[&n.id, &r.target],
            ));
        } else if parents.contains(n.id.as_str())
            || parents.contains(r.target.as_str())
            || target.is_some_and(|t| t.x.is_some() || t.y.is_some())
        {
            issues.push(on(
                issue(
                    CODE_LAYOUT,
                    format!(
                        "shape {} cannot use {}={} because both shapes need grid positions",
                        quote(&n.id),
                        r.direction,
                        r.target
                    ),
                    "Choose grid shapes without x/y. For a fitted group, position its children.",
                ),
                n.line,
                &[&n.id, &r.target],
            ));
        }
    }

    // Follow each chain once. A repeated id on the current path identifies
    // the cycle even when a separate shape points into it.
    let mut visited: HashSet<&str> = HashSet::new();
    for n in nodes {
        if n.relative.is_none() || visited.contains(n.id.as_str()) {
            continue;
        }
        let mut path: Vec<&str> = Vec::new();
        let mut index: HashMap<&str, usize> = HashMap::new();
        let mut id = n.id.as_str();
        while let Some(rel) = by_id.get(id).and_then(|node| node.relative.as_ref()) {
            if let Some(&start) = index.get(id) {
                let cycle = &path[start..];
                let mut found = issue(
                    CODE_LAYOUT,
                    format!("relative placement cycle: {} -> {id}", cycle.join(" -> ")),
                    "Remove one relative property in this cycle or replace it with at=0,0.",
                );
                found.nodes = cycle.iter().map(|s| s.to_string()).collect();
                found.line = by_id.get(cycle[0]).map_or(0, |n| n.line);
                issues.push(found);
                break;
            }
            if !visited.insert(id) {
                break;
            }
            index.insert(id, path.len());
            path.push(id);
            id = rel.target.as_str();
        }
    }
    issues
}
