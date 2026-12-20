//! Go `inspect.Report`: a textual description of the laid-out slides for
//! agents that cannot view images.
use super::scene::{Diagnostic, Evaluation, dx_dy, node_layer};
use super::validate::Diag;
use super::{
    Facts, container, edge_key, f0, fixed, group_column, list, num, prop, put, q, region, strings,
};
use sceno_rs::layout::normalize_shape;
use sceno_rs::model::{Diagram, Node, Point, Rect};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

const HINT: &str =
    "Uses pipeline.BuildAndEvaluate — same geometry and scene engine as validate and render.";
const READ_FIRST: [&str; 7] = [
    "narrative — plain-language overview",
    "scene — 2D paint order, groups, occlusion, edge visibility",
    "engine — stack planes, visual rules, findings (same source as validate/advise)",
    "engine.spacing — measured node clearance, content padding, parent insets, and canvas margins in pixels",
    "ascii_map — coarse spatial map (* = node, lines = edges)",
    "visual_problems — what looks wrong and where",
    "nodes / edges — exact positions and routes",
];

struct Problem {
    severity: &'static str,
    code: String,
    message: String,
    fix: String,
    location: String,
    involves: Vec<String>,
    geometry: Option<Value>,
    repairs: Vec<Value>,
}

impl Problem {
    fn json(&self) -> Value {
        let mut m = Map::new();
        m.insert("severity".into(), json!(self.severity));
        m.insert("code".into(), json!(self.code));
        m.insert("message".into(), json!(self.message));
        put(&mut m, "fix", json!(self.fix));
        m.insert("where".into(), json!(self.location));
        put(&mut m, "involves", strings(&self.involves));
        if let Some(g) = &self.geometry {
            m.insert("geometry".into(), g.clone());
        }
        put(&mut m, "repairs", Value::Array(self.repairs.clone()));
        Value::Object(m)
    }
}

struct EdgeView {
    from: String,
    to: String,
    route: String,
    crosses: String,
    json: Value,
}

struct SlideView {
    index: usize,
    title: String,
    narrative: String,
    ascii: String,
    nodes: Vec<(String, String, String, String)>,
    edges: Vec<EdgeView>,
    relationships: Vec<String>,
    problems: Vec<Problem>,
    json: Value,
}

fn short_label(n: &Node) -> String {
    let s = n.label.replace('\n', " ");
    if s.is_empty() {
        return n.id.clone();
    }
    if s.len() > 40 {
        let mut end = 37;
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        return format!("{}...", &s[..end]);
    }
    s
}

fn sorted_nodes(d: &Diagram) -> Vec<&Node> {
    let mut out: Vec<&Node> = d.nodes.iter().collect();
    out.sort_by(|a, b| {
        a.rect
            .x
            .total_cmp(&b.rect.x)
            .then_with(|| a.rect.y.total_cmp(&b.rect.y))
    });
    out
}

fn center(r: Rect) -> String {
    format!("({}, {})", f0(r.cx()), f0(r.cy()))
}

fn node_json(d: &Diagram, n: &Node, canvas: Rect) -> (Value, String, String) {
    let label = if n.label.is_empty() {
        n.id.clone()
    } else {
        n.label.replace('\n', " / ")
    };
    let reg = region(n.rect.cx(), n.rect.cy(), canvas);
    let c = center(n.rect);
    let l = node_layer(d, n);
    let position = if fixed(n) {
        format!("fixed x/y; {reg}; center {c}")
    } else if l > 0 && n.column != l {
        format!("layer {l} {reg}; center {c}")
    } else {
        format!("column {} row {}; {reg}; center {c}", n.column, n.row)
    };
    let (dx, dy) = dx_dy(n);
    let mut m = Map::new();
    m.insert("id".into(), json!(n.id));
    m.insert("label".into(), json!(label));
    m.insert("kind".into(), json!(normalize_shape(&n.kind)));
    put(&mut m, "icon", json!(prop(n, "icon").unwrap_or_default()));
    put(&mut m, "subtitle", json!(n.subtitle));
    put(&mut m, "column", json!(n.column));
    put(&mut m, "row", json!(n.row));
    m.insert("region".into(), json!(reg));
    m.insert("position".into(), json!(position));
    m.insert(
        "bounds".into(),
        json!({"x": num(n.rect.x), "y": num(n.rect.y), "w": num(n.rect.w), "h": num(n.rect.h), "center": c}),
    );
    m.insert(
        "size".into(),
        json!(format!("{}×{} px", f0(n.rect.w), f0(n.rect.h))),
    );
    put(&mut m, "fill", json!(prop(n, "fill").unwrap_or_default()));
    put(&mut m, "fixed", json!(fixed(n)));
    put(&mut m, "dx", num(dx));
    put(&mut m, "dy", num(dy));
    put(&mut m, "allow_overlap", json!(n.allows_overlap()));
    let kind = normalize_shape(&n.kind);
    (Value::Object(m), kind, position)
}

fn segment_words(a: Point, b: Point) -> String {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    if dx.abs() < 2. && dy.abs() < 2. {
        return "short hop".into();
    }
    let mut segs = Vec::new();
    if dy.abs() >= 2. {
        segs.push(format!(
            "{} {}px",
            if dy < 0. { "up" } else { "down" },
            f0(dy.abs())
        ));
    }
    if dx.abs() >= 2. {
        segs.push(format!(
            "{} {}px",
            if dx < 0. { "left" } else { "right" },
            f0(dx.abs())
        ));
    }
    segs.join(" then ")
}

fn route(pts: &[Point]) -> String {
    if pts.len() < 2 {
        return "no path".into();
    }
    let mut parts = vec![format!("from ({}, {})", f0(pts[0].x), f0(pts[0].y))];
    for w in pts.windows(2) {
        parts.push(segment_words(w[0], w[1]));
    }
    let last = pts[pts.len() - 1];
    parts.push(format!("to ({}, {})", f0(last.x), f0(last.y)));
    parts.join(", ")
}

/// Edge collisions reported by routing: `KEY crosses WITH (KIND)`.
fn crossings(s: &Evaluation) -> Vec<(String, String, String)> {
    s.findings
        .iter()
        .filter(|f| f.issue.code == "edge_collision")
        .filter_map(|f| {
            let m = &f.issue.message;
            let (key, rest) = m.split_once(" crosses ")?;
            let (with, kind) = rest.rsplit_once(" (")?;
            Some((key.into(), with.into(), kind.trim_end_matches(')').into()))
        })
        .collect()
}

fn edges(s: &Evaluation, hits: &BTreeMap<String, String>) -> Vec<EdgeView> {
    let d = s.d;
    d.edges
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let key = edge_key(d, i);
            // Go reports the sides routing resolved, falling back to the source.
            let (from_side, to_side) = match e.sides {
                Some([from, to]) => (from.as_str(), to.as_str()),
                None => (
                    e.props.get("fromSide").map(String::as_str).unwrap_or(""),
                    e.props.get("toSide").map(String::as_str).unwrap_or(""),
                ),
            };
            let attachment = if from_side.is_empty() && to_side.is_empty() {
                "auto sides (from relative positions)".to_string()
            } else {
                let or_auto = |s: &str| {
                    if s.is_empty() {
                        "auto".to_string()
                    } else {
                        s.to_string()
                    }
                };
                format!("{} → {}", or_auto(from_side), or_auto(to_side))
            };
            let mut style = Vec::new();
            if e.props.get("dashed").is_some_and(|v| v == "true")
                || e.props.get("style").is_some_and(|v| v == "dashed")
            {
                style.push("dashed".to_string());
            }
            if let Some(c) = e.props.get("color").filter(|c| !c.is_empty()) {
                style.push(format!("color {c}"));
            }
            let segments = e.points.len().saturating_sub(1);
            let crosses = hits.get(&key).cloned().unwrap_or_default();
            let r = route(&e.points);
            let vis = s.visibility.iter().find(|v| v.index == i);
            let mut m = Map::new();
            m.insert("from".into(), json!(e.from));
            m.insert("to".into(), json!(e.to));
            put(&mut m, "label", json!(e.label));
            m.insert("route".into(), json!(r));
            m.insert("attachment".into(), json!(attachment));
            put(&mut m, "style", json!(style.join(", ")));
            m.insert("segments".into(), json!(segments));
            if let Some(v) = vis {
                put(&mut m, "organic_route", json!(v.organic));
                put(&mut m, "visible_pct", num(v.visible));
            }
            put(&mut m, "crosses_node", json!(crosses));
            EdgeView {
                from: e.from.clone(),
                to: e.to.clone(),
                route: r,
                crosses,
                json: Value::Object(m),
            }
        })
        .collect()
}

fn relationships(d: &Diagram) -> Vec<String> {
    let nodes = sorted_nodes(d);
    let mut out = Vec::new();
    if nodes.len() < 2 {
        return out;
    }
    for i in 0..nodes.len() {
        for j in i + 1..nodes.len() {
            if out.len() == 12 {
                return out;
            }
            let (a, b) = (nodes[i], nodes[j]);
            let (dx, dy) = (a.rect.cx() - b.rect.cx(), a.rect.cy() - b.rect.cy());
            const T: f64 = 24.;
            let phrase = if dx.abs() < T && dy.abs() < T {
                "overlapping or very close to"
            } else if dx.abs() >= dy.abs() && dx >= T {
                "to the right of"
            } else if dx.abs() >= dy.abs() && dx <= -T {
                "to the left of"
            } else if dy >= T {
                "below"
            } else if dy <= -T {
                "above"
            } else {
                ""
            };
            if !phrase.is_empty() {
                out.push(format!(
                    "{} ({}) is {phrase} {} ({})",
                    q(&a.id),
                    short_label(a),
                    q(&b.id),
                    short_label(b)
                ));
            }
        }
    }
    out
}

fn issue_where(d: Option<&Diagram>, i: &Diagnostic, canvas: Rect) -> String {
    if i.nodes.len() == 1 {
        if let Some(n) = d.and_then(|d| d.nodes.iter().find(|n| n.id == i.nodes[0])) {
            return format!(
                "node {} ({}), {}, center {}",
                q(&n.id),
                short_label(n),
                region(n.rect.cx(), n.rect.cy(), canvas),
                center(n.rect)
            );
        }
        return format!("node {}", i.nodes[0]);
    }
    if i.nodes.len() == 2 {
        return format!("between {} and {}", q(&i.nodes[0]), q(&i.nodes[1]));
    }
    if i.edge.len() == 2 {
        return format!("edge {} → {}", i.edge[0], i.edge[1]);
    }
    "sceno".into()
}

/// Go `visualProblems` plus `findingsToVisualProblems`, deduplicated.
fn problems(
    s: &Evaluation,
    validation: &[&Diagnostic],
    crossings: &[(String, String, String)],
) -> Vec<Problem> {
    let d = s.d;
    let c = s.canvas;
    let node = |id: &str| d.nodes.iter().find(|n| n.id == id);
    let mut out = Vec::new();
    for coll in &s.collisions {
        let [a, b] = coll.nodes.as_slice() else {
            continue;
        };
        let location = match (node(a), node(b)) {
            (Some(na), Some(nb)) => {
                let o = super::intersection(na.rect, nb.rect);
                let near = if o.w > 0. && o.h > 0. {
                    format!(
                        "overlap box center ({}, {})",
                        f0(o.x + o.w / 2.),
                        f0(o.y + o.h / 2.)
                    )
                } else {
                    "shared area".into()
                };
                format!(
                    "{a} ({}) overlaps {b} ({}) near {near}",
                    region(na.rect.cx(), na.rect.cy(), c),
                    region(nb.rect.cx(), nb.rect.cy(), c)
                )
            }
            _ => format!("nodes {} and {}", q(a), q(b)),
        };
        out.push(Problem {
            severity: "error",
            code: "collision".into(),
            message: format!("nodes {} and {} overlap on canvas", q(a), q(b)),
            fix: "Apply one candidate repair and re-run describe; use overlap=allow only for intentional composition.".into(),
            location,
            involves: vec![a.clone(), b.clone()],
            geometry: coll.json().get("geometry").cloned(),
            repairs: coll.repairs.clone(),
        });
    }
    let mut node_hits: Vec<&(String, String, String)> = crossings
        .iter()
        .filter(|c| c.2 == "node_crossing")
        .collect();
    node_hits.sort_by(|a, b| a.0.cmp(&b.0));
    node_hits.dedup_by(|a, b| a.0 == b.0);
    for (key, id, _) in node_hits {
        let location = match node(id) {
            Some(n) => format!(
                "connector crosses {} ({}) in {}",
                q(id),
                short_label(n),
                region(n.rect.cx(), n.rect.cy(), c)
            ),
            None => format!("connector crosses node {}", q(id)),
        };
        out.push(Problem {
            severity: "error",
            code: "edge_collision".into(),
            message: format!("edge {key} passes through node {}", q(id)),
            fix: "Set fromSide/toSide or move nodes to different layers.".into(),
            location,
            involves: vec![key.clone(), id.clone()],
            geometry: None,
            repairs: Vec::new(),
        });
    }
    for (key, with, _) in crossings.iter().filter(|c| c.2 == "edge_crossing") {
        out.push(Problem {
            severity: "warning",
            code: "edge_collision".into(),
            message: format!("edge routes {key} and {with} cross each other"),
            fix: "Usually acceptable; adjust layers or fromSide/toSide if confusing.".into(),
            location: "connector paths intersect between nodes (see ascii_map)".into(),
            involves: vec![key.clone(), with.clone()],
            geometry: None,
            repairs: Vec::new(),
        });
    }
    for i in validation {
        if matches!(
            i.code.as_str(),
            "collision" | "text_overflow" | "edge_collision" | "suggest_compact"
        ) {
            continue;
        }
        let mut involves = i.nodes.clone();
        involves.extend(i.edge.iter().cloned());
        out.push(Problem {
            severity: if i.code == "missing_node" {
                "error"
            } else {
                "warning"
            },
            code: i.code.clone(),
            message: i.message.clone(),
            fix: i.fix.clone(),
            location: issue_where(Some(d), i, c),
            involves,
            geometry: i.json().get("geometry").cloned(),
            repairs: i.repairs.clone(),
        });
    }
    for f in &s.findings {
        if f.severity == "hint" {
            continue;
        }
        let i = &f.issue;
        out.push(Problem {
            severity: f.severity,
            code: i.code.clone(),
            message: i.message.clone(),
            fix: i.fix.clone(),
            location: issue_where(None, i, c),
            involves: i.nodes.clone(),
            geometry: i.json().get("geometry").cloned(),
            repairs: i.repairs.clone(),
        });
    }
    let mut seen = std::collections::BTreeSet::new();
    out.retain(|p| seen.insert((p.severity, p.code.clone(), p.message.clone())));
    out
}

/// Go `inspect.asciiMap`.
pub fn ascii_map(d: &Diagram, c: Rect, width: usize) -> String {
    let w = width.max(24);
    let (min_x, min_y, max_x, max_y) = (c.x, c.y, c.right(), c.bottom());
    let h = ((max_y - min_y) / (max_x - min_x + 1.) * (w / 2) as f64)
        .round()
        .clamp(8., 24.) as usize;
    let mut grid = vec![vec![' '; w]; h];
    let cell = |x: f64, y: f64| -> (usize, usize) {
        let cx = ((x - min_x) / (max_x - min_x + 1.) * (w - 1) as f64) as i64;
        let cy = ((y - min_y) / (max_y - min_y + 1.) * (h - 1) as f64) as i64;
        (
            cx.clamp(0, w as i64 - 1) as usize,
            cy.clamp(0, h as i64 - 1) as usize,
        )
    };
    let cell_w = (max_x - min_x + 1.) / (w - 1) as f64;
    let cell_h = (max_y - min_y + 1.) / (h - 1) as f64;
    for e in &d.edges {
        for s in e.points.windows(2) {
            let (a, b) = (s[0], s[1]);
            let mut steps = ((b.x - a.x).abs().max((b.y - a.y).abs()) / 20.) as i64;
            let cells = ((b.x - a.x).abs() / cell_w).max((b.y - a.y).abs() / cell_h);
            let max_steps = (2. * cells) as i64 + 2;
            steps = steps.min(max_steps).max(2);
            let glyph = if (b.x - a.x).abs() > (b.y - a.y).abs() {
                '·'
            } else {
                '│'
            };
            for i in 0..=steps {
                let t = i as f64 / steps as f64;
                let (cx, cy) = cell(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
                if grid[cy][cx] == ' ' {
                    grid[cy][cx] = glyph;
                }
            }
        }
    }
    for n in &d.nodes {
        if container(n) {
            continue;
        }
        let (cx, cy) = cell(n.rect.cx(), n.rect.cy());
        grid[cy][cx] =
            n.id.chars()
                .next()
                .map(|ch| ch.to_uppercase().next().unwrap_or(ch))
                .unwrap_or('?');
    }
    let mut out = format!("ASCII map ({w}×{h} cells, top-left = canvas top-left):\n");
    for row in grid {
        out.push_str("  ");
        out.extend(row);
        out.push('\n');
    }
    out.push_str("Legend: letter = node id initial, ·/│ = edge path, space = empty\n");
    out
}

fn columns(d: &Diagram) -> Vec<(i32, Vec<&Node>)> {
    let mut groups: BTreeMap<i32, Vec<&Node>> = BTreeMap::new();
    for n in &d.nodes {
        if !container(n) {
            groups.entry(group_column(d, n)).or_default().push(n);
        }
    }
    groups
        .into_iter()
        .map(|(c, mut ns)| {
            ns.sort_by_key(|n| n.row);
            (c, ns)
        })
        .collect()
}

fn slide(s: &Evaluation, validation: Vec<&Diagnostic>) -> SlideView {
    let d = s.d;
    let c = s.canvas;
    let header = if d.title.is_empty() {
        String::new()
    } else if d.subtitle.is_empty() {
        format!("Title {} at top of canvas", q(&d.title))
    } else {
        format!(
            "Title {} at top of canvas; subtitle {} below it",
            q(&d.title),
            q(&d.subtitle)
        )
    };
    let cols = columns(d);
    let mut nodes_json = Vec::new();
    let mut nodes = Vec::new();
    for n in sorted_nodes(d) {
        let (v, kind, position) = node_json(d, n, c);
        let label = v["label"].as_str().unwrap_or_default().to_string();
        nodes.push((n.id.clone(), kind, label, position));
        nodes_json.push(v);
    }
    let cross = crossings(s);
    let hits: BTreeMap<String, String> = cross
        .iter()
        .filter(|c| c.2 == "node_crossing")
        .map(|(k, w, _)| (k.clone(), w.clone()))
        .collect();
    let edges = edges(s, &hits);
    let crossing_count = edges.iter().filter(|e| !e.crosses.is_empty()).count();
    let relationships = relationships(d);
    let problems = problems(s, &validation, &cross);
    let ascii = ascii_map(d, c, 56);
    let (errors, warnings) = problems.iter().fold((0, 0), |(e, w), p| {
        if p.severity == "error" {
            (e + 1, w)
        } else {
            (e, w + 1)
        }
    });
    let mut narrative = format!(
        "Canvas {}×{} px with {} nodes and {} edges. ",
        f0(c.w),
        f0(c.h),
        d.nodes.len(),
        d.edges.len()
    );
    if !header.is_empty() {
        narrative.push_str(&format!("{header}. "));
    }
    if !cols.is_empty() {
        narrative.push_str("Columns (left to right): ");
        let parts: Vec<String> = cols
            .iter()
            .map(|(col, ns)| {
                let ids: Vec<&str> = ns.iter().map(|n| n.id.as_str()).collect();
                format!("col {col} has {}", ids.join(", "))
            })
            .collect();
        narrative.push_str(&parts.join("; "));
        narrative.push_str(". ");
    }
    if s.aesthetics().0 > 0 {
        narrative.push_str(&format!("{}. ", s.narrative()));
    }
    if errors > 0 {
        narrative.push_str(&format!(
            "{errors} visual error(s), {warnings} warning(s) — see visual_problems and ascii_map."
        ));
    } else if warnings > 0 {
        narrative.push_str(&format!(
            "{warnings} visual warning(s) — see visual_problems and ascii_map."
        ));
    } else {
        narrative.push_str("No visual problems detected — layout looks clean from geometry.");
    }
    let narrative = narrative.trim().to_string();
    let mut m = Map::new();
    m.insert("index".into(), json!(s.index));
    put(&mut m, "title", json!(d.title));
    put(&mut m, "subtitle", json!(d.subtitle));
    m.insert("narrative".into(), json!(narrative));
    m.insert(
        "canvas".into(),
        json!({"min_x": num(c.x), "min_y": num(c.y), "width": num(c.w), "height": num(c.h)}),
    );
    put(&mut m, "header", json!(header));
    let columns_json: Vec<Value> = cols
        .iter()
        .map(|(col, ns)| {
            let mut cm = Map::new();
            cm.insert("column".into(), json!(col));
            cm.insert(
                "node_ids".into(),
                json!(ns.iter().map(|n| n.id.clone()).collect::<Vec<_>>()),
            );
            put(
                &mut cm,
                "rows",
                json!(ns.iter().map(|n| n.row).collect::<Vec<_>>()),
            );
            Value::Object(cm)
        })
        .collect();
    put(&mut m, "columns", Value::Array(columns_json));
    m.insert("nodes".into(), list(nodes_json));
    m.insert(
        "edges".into(),
        list(edges.iter().map(|e| e.json.clone()).collect()),
    );
    m.insert(
        "relationships".into(),
        list(relationships.iter().map(|r| json!(r)).collect()),
    );
    m.insert("scene".into(), s.scene_json());
    m.insert("engine".into(), s.engine_json());
    m.insert(
        "visual_problems".into(),
        list(problems.iter().map(Problem::json).collect()),
    );
    m.insert("ascii_map".into(), json!(ascii));
    m.insert(
        "stats".into(),
        json!({
            "nodes": d.nodes.len(),
            "edges": d.edges.len(),
            "columns": cols.len(),
            "overlaps": problems.iter().filter(|p| p.code == "collision").count(),
            "edge_node_crossings": crossing_count,
        }),
    );
    SlideView {
        index: s.index,
        title: d.title.clone(),
        narrative,
        ascii,
        nodes,
        edges,
        relationships,
        problems,
        json: Value::Object(m),
    }
}

fn slides(facts: &Facts, diag: &Diag) -> Vec<SlideView> {
    let n = facts.slides.len();
    facts
        .slides
        .iter()
        .map(|s| {
            // Go `groupIssues`: one slide takes every issue.
            let validation = diag
                .errors
                .iter()
                .chain(&diag.warnings)
                .filter(|i| {
                    n <= 1 || i.slide_index == s.index || (i.slide_index == 0 && s.index == 1)
                })
                .collect();
            slide(s, validation)
        })
        .collect()
}

fn summary(views: &[SlideView]) -> String {
    match views {
        [] => "No slides to describe.".into(),
        [one] => format!("1 diagram: {}", one.narrative),
        _ => format!(
            "{} slides described; read slides[].narrative and ascii_map per slide.",
            views.len()
        ),
    }
}

pub fn json(facts: &Facts, input: &str, version: &str) -> Value {
    let diag = Diag::new(facts, input, version);
    let views = slides(facts, &diag);
    let mut m = Map::new();
    m.insert("input".into(), json!(input));
    m.insert("tool".into(), json!("sceno"));
    m.insert("version".into(), json!(version));
    m.insert("validation_ok".into(), json!(diag.ok));
    m.insert("render_ready".into(), json!(diag.ok));
    m.insert(
        "purpose".into(),
        json!("Textual description of how the diagram looks after layout — for agents that cannot view SVG/PNG."),
    );
    m.insert(
        "agent".into(),
        json!({"summary": summary(&views), "read_first": READ_FIRST, "hint": HINT}),
    );
    m.insert(
        "slides".into(),
        list(views.into_iter().map(|v| v.json).collect()),
    );
    Value::Object(m)
}

/// Go `inspect.Report.WriteHuman`.
pub fn human(facts: &Facts, input: &str, version: &str) -> String {
    let diag = Diag::new(facts, input, version);
    let views = slides(facts, &diag);
    let mut w = String::new();
    let multi = views.len() > 1;
    for s in &views {
        if multi {
            w.push_str(&format!("=== slide {}: {} ===\n\n", s.index, s.title));
        }
        w.push_str(&format!("{}\n\n", s.narrative));
        if !s.problems.is_empty() {
            w.push_str("visual problems:\n");
            for p in &s.problems {
                w.push_str(&format!(
                    "  [{}] {}\n    where: {}\n",
                    p.severity, p.message, p.location
                ));
                if !p.fix.is_empty() {
                    w.push_str(&format!("    fix: {}\n", p.fix));
                }
            }
            w.push('\n');
        }
        w.push_str(&s.ascii);
        w.push_str("\nnodes:\n");
        for (id, kind, label, position) in &s.nodes {
            w.push_str(&format!("  {id} [{kind}] {label} — {position}\n"));
        }
        w.push_str("\nedges:\n");
        for e in &s.edges {
            w.push_str(&format!("  {} → {}: {}", e.from, e.to, e.route));
            if !e.crosses.is_empty() {
                w.push_str(&format!(" (crosses {})", e.crosses));
            }
            w.push('\n');
        }
        if !s.relationships.is_empty() {
            w.push_str("\nrelationships:\n");
            for r in &s.relationships {
                w.push_str(&format!("  {r}\n"));
            }
        }
        w.push('\n');
    }
    w.push_str(HINT);
    w.push('\n');
    w
}
