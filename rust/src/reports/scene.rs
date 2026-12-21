//! Per-slide scene facts: Go `diag.Issue` diagnostics, stack engine findings,
//! the stacked-plane scene model, spacing measurements and the 2D scene
//! analysis (`internal/scene` `stack.go`, `spacing.go`, `analyze.go`).
use super::catalog::{self, PLANES};
use super::{
    canvas, chrome, container, edge_key, f0, fixed, gap, group_column, intersection, layer, list,
    num, prop, prop_num, put, q, rect, strings, union,
};
use sceno_rs::layout::{Weight, content_layout, normalize_shape, text_width_weight};
use sceno_rs::model::{Diagram, Issue, Node, Point, Rect};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// Go `diag.Geometry`.
#[derive(Debug, Clone, Default)]
pub struct Geometry {
    pub bounds: BTreeMap<String, Rect>,
    pub overlap: Rect,
}

impl Geometry {
    fn json(&self) -> Value {
        let mut bounds = Map::new();
        for (k, r) in &self.bounds {
            bounds.insert(k.clone(), rect(*r));
        }
        let mut m = Map::new();
        put(&mut m, "bounds", Value::Object(bounds));
        m.insert("overlap".into(), rect(self.overlap));
        Value::Object(m)
    }
}

/// Go `diag.Issue`.
#[derive(Debug, Clone, Default)]
pub struct Diagnostic {
    pub slide_index: usize,
    pub code: String,
    pub message: String,
    pub fix: String,
    pub example: String,
    pub nodes: Vec<String>,
    pub edge: Vec<String>,
    pub line: usize,
    pub geometry: Option<Geometry>,
    pub repairs: Vec<Value>,
    /// Blocking in validate (Go errors) rather than a warning.
    pub error: bool,
}

impl Diagnostic {
    pub fn json(&self) -> Value {
        let mut m = Map::new();
        put(&mut m, "slide_index", json!(self.slide_index));
        m.insert("code".into(), json!(self.code));
        m.insert("message".into(), json!(self.message));
        put(&mut m, "fix", json!(self.fix));
        put(&mut m, "example", json!(self.example));
        put(&mut m, "nodes", strings(&self.nodes));
        put(&mut m, "edge", strings(&self.edge));
        put(&mut m, "line", json!(self.line));
        if let Some(g) = &self.geometry {
            m.insert("geometry".into(), g.json());
        }
        put(&mut m, "repairs", Value::Array(self.repairs.clone()));
        Value::Object(m)
    }

    /// Copies the issue and adds the geometry and repairs Go attaches.
    pub fn from_issue(d: Option<&Diagram>, issue: &Issue, repairs: Vec<Value>) -> Self {
        let mut out = Diagnostic {
            slide_index: issue.slide_index,
            code: issue.code.clone(),
            message: issue.message.clone(),
            fix: issue.fix.clone(),
            nodes: issue.nodes.clone(),
            line: issue.line,
            repairs: repairs.into_iter().map(go_repair).collect(),
            error: !issue.warning,
            ..Default::default()
        };
        let node = |id: &str| d.and_then(|d| d.nodes.iter().find(|n| n.id == id));
        match issue.code.as_str() {
            "collision" if issue.nodes.len() == 2 => {
                let (a, b) = (&issue.nodes[0], &issue.nodes[1]);
                out.message = format!(
                    "nodes {} and {} overlap or violate minimum clearance",
                    q(a),
                    q(b)
                );
                out.fix = "Apply one candidate repair below, then re-run validate. Use overlap=allow only when the overlap is intentional.".into();
                out.example = format!(
                    "diagram gap=40 layout=auto {{\n  shape box {a} \"{a}\" at=0,0\n  shape box {b} \"{b}\" at=0,1\n}}"
                );
                out.geometry = pair_geometry(node(a), node(b));
            }
            "occluded" if issue.nodes.len() == 2 => {
                out.geometry = pair_geometry(node(&issue.nodes[0]), node(&issue.nodes[1]));
            }
            "text_overflow" => {
                if let Some(n) = issue.nodes.first().and_then(|id| node(id)) {
                    text_overflow(&mut out, n);
                }
            }
            "edge_collision" | "edge_label_chrome_overlap"
                if issue.message.starts_with("edge label ") =>
            {
                if let Some(d) = d
                    && issue.message.contains("cannot keep")
                {
                    clearance_geometry(&mut out, d);
                }
            }
            "edge_label_overlap" | "edge_label_chrome_overlap" | "edge_label_off_axis" => {
                if let Some(d) = d {
                    label_geometry(&mut out, d);
                }
            }
            "missing_node" if issue.message.starts_with("edge references unknown node") => {
                // Go reports the edge endpoints, not shapes.
                out.edge = std::mem::take(&mut out.nodes);
                if let [from, to] = out.edge.as_slice() {
                    let missing = if node(from).is_none() && issue.message.contains(&q(from)) {
                        from
                    } else {
                        to
                    };
                    out.example = format!("shape box {missing} \"{missing}\"\nedge {from} -> {to}");
                }
            }
            "edge_collision" => {
                // Go's routing plane rule words every crossing the same way.
                out.fix = "Set fromSide/toSide, increase gap, or reorder layers so the connector routes around obstacles.".into();
                out.example = "edge api -> db fromSide=right toSide=left".into();
                out.nodes.clear();
            }
            _ => {}
        }
        out
    }
}

/// Go words the hand-declared overlap repair differently.
fn go_repair(mut repair: Value) -> Value {
    let allow = repair
        .pointer("/properties/overlap")
        .and_then(Value::as_str)
        == Some("allow");
    if allow && let Some(reason) = repair.get_mut("reason") {
        *reason = json!(
            "declare that this overlap is intentional; source order controls which item is in front within its semantic plane"
        );
    }
    repair
}

fn pair_geometry(a: Option<&Node>, b: Option<&Node>) -> Option<Geometry> {
    let (a, b) = (a?, b?);
    Some(Geometry {
        bounds: BTreeMap::from([(a.id.clone(), a.rect), (b.id.clone(), b.rect)]),
        overlap: intersection(a.rect, b.rect),
    })
}

fn text_overflow(out: &mut Diagnostic, n: &Node) {
    let cl = content_layout(n);
    let writable = writable(n).unwrap_or(n.rect);
    let content = content_items(n)
        .iter()
        .fold(None, |acc, (_, _, r)| Some(union(acc, *r)))
        .unwrap_or(writable);
    out.geometry = Some(Geometry {
        bounds: BTreeMap::from([
            (format!("{}:shape", n.id), n.rect),
            (format!("{}:writable", n.id), writable),
            (format!("{}:content", n.id), content),
        ]),
        overlap: Rect::default(),
    });
    if out.repairs.is_empty() {
        let w = f0(n.rect.w.max(cl.min_w).ceil());
        let h = f0(n.rect.h.max(cl.min_h).ceil());
        out.repairs.push(json!({
            "action": "set_property",
            "target": n.id,
            "properties": {"h": h, "w": w},
            "reason": "grow the shape until preferred-size text clears the stroked silhouette and internal seams",
        }));
    }
}

fn clearance_geometry(out: &mut Diagnostic, d: &Diagram) {
    let [from, to, id] = out.nodes.as_slice() else {
        return;
    };
    let Some(label) = d
        .edges
        .iter()
        .find(|e| e.from == *from && e.to == *to && e.line == out.line)
        .and_then(|e| e.label_rect)
    else {
        return;
    };
    let node_id = match id.as_str() {
        "from" => from,
        "to" => to,
        _ => id,
    };
    let obstacle = if id == "diagram:title" {
        chrome(d, canvas(d))
    } else {
        d.nodes.iter().find(|n| n.id == *node_id).map(|n| n.rect)
    };
    if let Some(r) = obstacle {
        let pad = Rect {
            x: r.x - 6.,
            y: r.y - 6.,
            w: r.w + 12.,
            h: r.h + 12.,
        };
        out.geometry = Some(Geometry {
            bounds: BTreeMap::from([(format!("{from}→{to}:label"), label), (id.clone(), r)]),
            overlap: intersection(label, pad),
        });
    }
    out.repairs.push(json!({"action":"set_property","target":"diagram","properties":{"gap":f0(gap(d)+12.)},"reason":"add connector room for the label and its 6px clearance"}));
}

fn label_geometry(out: &mut Diagnostic, d: &Diagram) {
    let mut bounds = BTreeMap::new();
    if let [from, to, ..] = out.nodes.as_slice() {
        for (i, e) in d.edges.iter().enumerate() {
            if &e.from == from
                && &e.to == to
                && let Some(r) = e.label_rect
            {
                bounds.insert(format!("{}:label", edge_key(d, i)), r);
                break;
            }
        }
    }
    if !bounds.is_empty() {
        out.geometry = Some(Geometry {
            bounds,
            overlap: Rect::default(),
        });
    }
}

/// Go `scene.Finding`.
#[derive(Debug, Clone)]
pub struct Finding {
    pub rule_id: &'static str,
    pub severity: &'static str,
    pub plane: u8,
    pub projected: bool,
    pub issue: Diagnostic,
}

impl Finding {
    pub fn json(&self, merged: bool) -> Value {
        let i = &self.issue;
        let mut m = Map::new();
        if merged {
            put(&mut m, "slide_index", json!(i.slide_index));
        }
        m.insert("rule_id".into(), json!(self.rule_id));
        m.insert("severity".into(), json!(self.severity));
        put(&mut m, "plane", json!(self.plane));
        put(&mut m, "projected_2d", json!(self.projected));
        m.insert("code".into(), json!(i.code));
        m.insert("message".into(), json!(i.message));
        put(&mut m, "fix", json!(i.fix));
        put(&mut m, "example", json!(i.example));
        put(&mut m, "items", strings(&i.nodes));
        if let Some(g) = &i.geometry {
            m.insert("geometry".into(), g.json());
        }
        put(&mut m, "repairs", Value::Array(i.repairs.clone()));
        Value::Object(m)
    }

    /// Go `Finding.ToIssue` (drops the slide index for per-slide reports).
    pub fn issue_json(&self, merged: bool) -> Value {
        let mut issue = self.issue.clone();
        issue.edge.clear();
        issue.line = 0;
        issue.example = self.issue.example.clone();
        if !merged {
            issue.slide_index = 0;
        }
        issue.json()
    }
}

fn severity_rank(s: &str) -> u8 {
    match s {
        "error" => 0,
        "warning" => 1,
        _ => 2,
    }
}

/// Go `dedupeFindings`: first of each code and message, then severity and
/// message order.
pub fn dedupe(findings: &mut Vec<Finding>) {
    let mut seen = std::collections::BTreeSet::new();
    findings.retain(|f| seen.insert((f.issue.code.clone(), f.issue.message.clone())));
    findings.sort_by(|a, b| {
        severity_rank(a.severity)
            .cmp(&severity_rank(b.severity))
            .then_with(|| a.issue.message.cmp(&b.issue.message))
    });
}

/// Visibility of one routed connector (Go `scene.EdgeVis`).
#[derive(Debug, Clone)]
pub struct EdgeVis {
    pub index: usize,
    pub key: String,
    pub visible: f64,
    pub organic: bool,
    pub hidden_px: f64,
}

/// Everything Go `scene.Evaluate` and the pipeline report for one slide.
pub struct Evaluation<'a> {
    pub d: &'a Diagram,
    pub index: usize,
    pub score: u8,
    pub canvas: Rect,
    /// Pipeline collisions (Go `result.Collisions`).
    pub collisions: Vec<Diagnostic>,
    /// Stack engine findings, deduplicated and sorted.
    pub findings: Vec<Finding>,
    /// Other slide issues, such as layout or routing budget errors.
    pub other: Vec<Diagnostic>,
    pub visibility: Vec<EdgeVis>,
}

impl<'a> Evaluation<'a> {
    pub fn new(d: &'a Diagram, index: usize, score: u8, issues: Vec<(&Issue, Vec<Value>)>) -> Self {
        let (mut collisions, mut findings, mut other) = (Vec::new(), Vec::new(), Vec::new());
        for (issue, repairs) in issues {
            let diag = Diagnostic::from_issue(Some(d), issue, repairs);
            if issue.code == "collision" {
                collisions.push(diag);
            } else if let Some((mut rule_id, mut plane, mut projected)) = catalog::rule(&issue.code)
            {
                // Go's content grid rule reports unused interiors as sparse layout.
                if issue.code == "sparse_layout" && issue.message.contains("unused interior") {
                    (rule_id, plane) = ("content_grid", 6);
                }
                if issue.message.starts_with("edge label ")
                    && matches!(
                        issue.code.as_str(),
                        "edge_collision" | "edge_label_chrome_overlap"
                    )
                {
                    rule_id = "edge_clarity";
                    projected = issue.message.contains("cannot keep");
                    plane = if projected || issue.code == "edge_label_chrome_overlap" {
                        6
                    } else {
                        3
                    };
                }
                findings.push(Finding {
                    rule_id,
                    severity: catalog::severity(&issue.code, issue.warning),
                    plane,
                    projected,
                    issue: diag,
                });
            } else {
                other.push(diag);
            }
        }
        dedupe(&mut findings);
        Evaluation {
            d,
            index,
            score,
            canvas: canvas(d),
            collisions,
            findings,
            other,
            visibility: visibility(d),
        }
    }

    fn style(&self) -> &str {
        self.d
            .props
            .get("style")
            .map(String::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or("polished")
    }

    // -- stack ---------------------------------------------------------------

    /// Go `scene.BuildStack` items per plane, in paint order.
    pub fn stack_items(&self) -> Vec<(u8, StackItem)> {
        let d = self.d;
        let mut out = Vec::new();
        out.push((
            0,
            StackItem {
                id: "canvas".into(),
                kind: "background".into(),
                bounds: self.canvas,
                ..Default::default()
            },
        ));
        for (order, n) in d.nodes.iter().enumerate() {
            let plane = plane_for(n);
            let content = content_items(n);
            let (writable, font) = match writable(n) {
                Some(w) => (Some(w), content_layout(n).font_size),
                None => (None, 0.),
            };
            out.push((
                plane,
                StackItem {
                    id: n.id.clone(),
                    kind: n.kind.clone(),
                    reference: n.id.clone(),
                    parent: prop(n, "parent").unwrap_or_default().into(),
                    order,
                    allow_overlap: n.allows_overlap(),
                    bounds: n.rect,
                    writable,
                    font_size: font,
                    content,
                },
            ));
        }
        let pad = (gap(d) * 0.35).max(6.);
        for (i, e) in d.edges.iter().enumerate() {
            let key = edge_key(d, i);
            out.push((
                3,
                StackItem {
                    id: key.clone(),
                    kind: "edge".into(),
                    reference: key.clone(),
                    bounds: path_bounds(&e.points, pad),
                    ..Default::default()
                },
            ));
            if !e.label.is_empty()
                && let Some(r) = e.label_rect
            {
                out.push((
                    6,
                    StackItem {
                        id: format!("{key}:label"),
                        kind: "edge_label".into(),
                        reference: key,
                        bounds: r,
                        ..Default::default()
                    },
                ));
            }
        }
        if let Some(r) = chrome(d, self.canvas) {
            out.push((
                7,
                StackItem {
                    id: "title".into(),
                    kind: "title".into(),
                    bounds: r,
                    ..Default::default()
                },
            ));
        }
        out
    }

    fn plane_counts(&self, items: &[(u8, StackItem)]) -> BTreeMap<&'static str, usize> {
        let mut counts = BTreeMap::new();
        for (plane, _) in items {
            *counts.entry(PLANES[*plane as usize]).or_default() += 1;
        }
        counts
    }

    /// Go `scene.StackSummary`.
    pub fn stack_summary(&self) -> Value {
        let items = self.stack_items();
        self.summary_json(&items)
    }

    fn summary_json(&self, items: &[(u8, StackItem)]) -> Value {
        let mut counts = Map::new();
        for (k, v) in self.plane_counts(items) {
            counts.insert(k.into(), json!(v));
        }
        let mut m = Map::new();
        m.insert("plane_order".into(), json!(PLANES));
        m.insert("counts".into(), Value::Object(counts));
        if self.canvas.w > 0. && self.canvas.h > 0. {
            m.insert(
                "canvas".into(),
                json!(format!("{}×{}", f0(self.canvas.w), f0(self.canvas.h))),
            );
        }
        Value::Object(m)
    }

    fn scene_stack_json(&self, items: &[(u8, StackItem)]) -> Value {
        let mut planes: BTreeMap<&str, Vec<Value>> = BTreeMap::new();
        for (plane, item) in items {
            let mut value = item.json(*plane);
            // Only full scene reports need the sampled paths. Spacing and
            // validation can operate directly on the measured rectangles.
            if matches!(plane, 1 | 2 | 4 | 5) {
                let node = &self.d.nodes[item.order];
                let fields = value.as_object_mut().expect("stack item object");
                put(fields, "outline", json!(node.outline()));
                put(fields, "internal_lines", json!(node.internal_lines()));
            }
            planes
                .entry(PLANES[*plane as usize])
                .or_default()
                .push(value);
        }
        let mut p = Map::new();
        for name in PLANES {
            if let Some(v) = planes.remove(name) {
                p.insert(name.into(), Value::Array(v));
            }
        }
        json!({"canvas": rect(self.canvas), "planes": Value::Object(p)})
    }

    /// Go `scene.AnalyzeSpacing`.
    pub(super) fn spacing_json(&self, items: &[(u8, StackItem)]) -> Value {
        const LIMIT: usize = 200;
        let required = gap(self.d) / 2.;
        let mut projected: Vec<&StackItem> = [1u8, 2, 4, 5]
            .iter()
            .flat_map(|p| items.iter().filter(move |(plane, _)| plane == p))
            .map(|(_, item)| item)
            .collect();
        projected.sort_by(|a, b| a.id.cmp(&b.id));
        let by_id: BTreeMap<&str, &StackItem> =
            projected.iter().map(|i| (i.id.as_str(), *i)).collect();
        let mut nodes = Vec::new();
        let mut node_bounds: Option<Rect> = None;
        let mut peers = Vec::new();
        for item in &projected {
            let mut m = Map::new();
            m.insert("id".into(), json!(item.id));
            m.insert("bounds".into(), rect(item.bounds));
            if let Some(w) = item.writable {
                m.insert("writable_bounds".into(), rect(w));
            }
            let content = item
                .content
                .iter()
                .fold(None, |acc, (_, _, r)| Some(union(acc, *r)));
            if let Some(c) = content {
                m.insert("content_bounds".into(), rect(c));
                m.insert("content_padding".into(), insets(item.bounds, c));
                if let Some(w) = item.writable {
                    m.insert("writable_padding".into(), insets(w, c));
                }
            }
            put(&mut m, "parent", json!(item.parent));
            if let Some(parent) = by_id.get(item.parent.as_str())
                && !item.parent.is_empty()
            {
                m.insert("parent_padding".into(), insets(parent.bounds, item.bounds));
            }
            nodes.push(Value::Object(m));
            node_bounds = Some(union(node_bounds, item.bounds));
            if !super::container_kind(&item.kind) {
                peers.push(*item);
            }
        }
        let (mut total, mut candidate_count) = (0usize, 0usize);
        let mut nearest: BTreeMap<&str, Spacing> = BTreeMap::new();
        let mut candidates: Vec<Spacing> = Vec::new();
        let keep = |candidates: &mut Vec<Spacing>| {
            if candidates.len() > LIMIT * 2 {
                candidates.sort_by(priority);
                candidates.truncate(LIMIT);
            }
        };
        for (i, a) in peers.iter().enumerate() {
            for b in &peers[i + 1..] {
                if a.parent == b.id || b.parent == a.id {
                    continue;
                }
                total += 1;
                let pair = Spacing::measure(a, b, required);
                for id in [a.id.as_str(), b.id.as_str()] {
                    if nearest.get(id).is_none_or(|p| nearer(&pair, p).is_lt()) {
                        nearest.insert(id, pair.clone());
                    }
                }
                if !pair.meets {
                    candidate_count += 1;
                    candidates.push(pair);
                    keep(&mut candidates);
                }
            }
        }
        let mut seen = std::collections::BTreeSet::new();
        for pair in nearest.values() {
            if pair.meets && seen.insert((pair.a.clone(), pair.b.clone())) {
                candidate_count += 1;
                candidates.push(pair.clone());
                keep(&mut candidates);
            }
        }
        candidates.sort_by(priority);
        candidates.truncate(LIMIT);
        let mut canvas = Map::new();
        canvas.insert("bounds".into(), rect(self.canvas));
        if let Some(b) = node_bounds {
            canvas.insert("node_bounds".into(), rect(b));
            canvas.insert("node_margins".into(), insets(self.canvas, b));
        }
        json!({
            "units": "px",
            "bounds_basis": "axis_aligned_node_bounds",
            "required_clearance": num(required),
            "pair_selection": "nearest peer per node plus all pairs below required clearance; violations first, then distance and ids",
            "pair_limit": LIMIT,
            "total_pairs": total,
            "candidate_pairs": candidate_count,
            "truncated": candidate_count > candidates.len(),
            "pairs": candidates.iter().map(Spacing::json).collect::<Vec<_>>(),
            "nodes": nodes,
            "canvas": Value::Object(canvas),
        })
    }

    // -- scene analysis -------------------------------------------------------

    fn paint_order(&self) -> Vec<Value> {
        let d = self.d;
        let mut out = Vec::new();
        let on = |plane: u8| d.nodes.iter().filter(move |n| plane_for(n) == plane);
        for n in on(1) {
            out.push(json!({"z": 1, "kind": "lane", "id": n.id}));
        }
        for n in on(2) {
            let kind = if normalize_shape(&n.kind) == "frame" {
                "frame"
            } else {
                "lane"
            };
            out.push(json!({"z": 2, "kind": kind, "id": n.id}));
        }
        let keys: Vec<String> = (0..d.edges.len()).map(|i| edge_key(d, i)).collect();
        for k in &keys {
            out.push(json!({"z": 3, "kind": "edge", "key": k}));
        }
        for n in on(4) {
            out.push(json!({"z": 4, "kind": "annotation", "id": n.id}));
        }
        for n in on(5) {
            out.push(json!({"z": 5, "kind": "node", "id": n.id}));
        }
        for (e, k) in d.edges.iter().zip(&keys) {
            if !e.label.is_empty() {
                out.push(json!({"z": 6, "kind": "edge_label", "key": k}));
            }
        }
        for k in &keys {
            out.push(json!({"z": 7, "kind": "arrow", "key": k}));
        }
        out
    }

    /// Go `findGroups`: grid columns, then row proximity clusters.
    pub fn groups(&self) -> Vec<Value> {
        let d = self.d;
        let mut by_col: BTreeMap<i32, Vec<&Node>> = BTreeMap::new();
        for n in &d.nodes {
            if fixed(n) || container(n) {
                continue;
            }
            by_col.entry(group_column(d, n)).or_default().push(n);
        }
        let mut out = Vec::new();
        for (c, mut ns) in by_col {
            ns.sort_by_key(|n| n.row);
            let b = ns
                .iter()
                .fold(None, |acc, n| Some(union(acc, n.rect)))
                .unwrap_or_default();
            out.push(json!({
                "kind": "column",
                "label": format!("column {c}"),
                "node_ids": ns.iter().map(|n| n.id.clone()).collect::<Vec<_>>(),
                "bounds": format!("({},{})–({},{})", f0(b.x), f0(b.y), f0(b.right()), f0(b.bottom())),
            }));
        }
        let g = gap(d).max(16.);
        for (i, a) in d.nodes.iter().enumerate() {
            if container(a) {
                continue;
            }
            let mut cluster: Vec<String> = Vec::new();
            for b in &d.nodes[i + 1..] {
                if container(b) || (a.rect.cy() - b.rect.cy()).abs() > g * 1.2 {
                    continue;
                }
                if (a.rect.cx() - b.rect.cx()).abs() < g * 3. {
                    if cluster.is_empty() {
                        cluster.push(a.id.clone());
                    }
                    cluster.push(b.id.clone());
                }
            }
            if cluster.len() >= 2 {
                out.push(json!({"kind": "proximity", "label": "row cluster", "node_ids": cluster}));
            }
        }
        out
    }

    /// Go `findOcclusions` on the annotation and node planes.
    pub fn occlusions(&self) -> Vec<Value> {
        let nodes: Vec<&Node> = [4u8, 5]
            .iter()
            .flat_map(|p| self.d.nodes.iter().filter(move |n| plane_for(n) == *p))
            .collect();
        let mut out = Vec::new();
        for i in 0..nodes.len() {
            for j in 0..i {
                if nodes[i].allows_overlap() || nodes[j].allows_overlap() {
                    continue;
                }
                let o = intersection(nodes[i].rect, nodes[j].rect);
                let area = o.w * o.h;
                if area < 4. {
                    continue;
                }
                out.push(json!({
                    "covers": nodes[i].id,
                    "covered": nodes[j].id,
                    "overlap_px": num(area),
                    "note": "node drawn on top overlaps another (collision or stacking)",
                }));
            }
        }
        out
    }

    fn alignment(&self) -> Vec<Value> {
        let d = self.d;
        let tol = (gap(d) / 4.).max(6.);
        let mut by_col: BTreeMap<i32, Vec<&Node>> = BTreeMap::new();
        for n in &d.nodes {
            if !fixed(n) && !container(n) {
                by_col.entry(group_column(d, n)).or_default().push(n);
            }
        }
        let mut out = Vec::new();
        for (col, ns) in by_col {
            if ns.len() < 2 {
                continue;
            }
            let xs: Vec<f64> = ns.iter().map(|n| n.rect.cx()).collect();
            let span = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max)
                - xs.iter().copied().fold(f64::INFINITY, f64::min);
            if span > tol * 2. {
                out.push(json!({
                    "code": "column_misaligned",
                    "message": format!("column {col} nodes are not vertically aligned ({}px spread)", f0(span)),
                    "nodes": ns.iter().map(|n| n.id.clone()).collect::<Vec<_>>(),
                }));
            }
        }
        out
    }

    /// Go `scoreAesthetics`.
    pub fn aesthetics(&self) -> (i32, Value) {
        let d = self.d;
        let ext = d
            .nodes
            .iter()
            .fold(None, |acc, n| Some(union(acc, n.rect)))
            .unwrap_or(Rect {
                x: 0.,
                y: 0.,
                w: 400.,
                h: 300.,
            });
        let content: f64 = d
            .nodes
            .iter()
            .filter(|n| !container(n))
            .map(|n| n.rect.w * n.rect.h)
            .sum();
        let density = content / (ext.w.max(1.) * ext.h.max(1.));
        let edge_avg = if self.visibility.is_empty() {
            1.
        } else {
            self.visibility.iter().map(|v| v.visible).sum::<f64>() / self.visibility.len() as f64
        };
        let mut score = 100i32;
        if density < 0.08 {
            score -= 15;
        }
        if density > 0.85 {
            score -= 10;
        }
        if edge_avg < 0.75 {
            score -= ((0.75 - edge_avg) * 40.) as i32;
        }
        score -= 20 * self.occlusions().len() as i32;
        let score = score.clamp(0, 100);
        let mut notes = Vec::new();
        if self.style() == "sketch" {
            notes.push("sketch style uses organic curved connectors");
        }
        if density < 0.1 {
            notes.push("layout is sparse — consider lower gap or tighter layers");
        }
        if edge_avg < 0.9 && !self.visibility.is_empty() {
            notes.push("some arrows run behind nodes — increase gap or set fromSide/toSide");
        }
        let mut m = Map::new();
        m.insert("overall".into(), json!(score));
        m.insert("density".into(), num((density * 1000.).round() / 1000.));
        m.insert(
            "edge_clarity_avg".into(),
            num((edge_avg * 100.).round() / 100.),
        );
        m.insert("group_spacing_ok".into(), num(self.column_spacing()));
        put(&mut m, "notes", json!(notes));
        (score, Value::Object(m))
    }

    fn column_spacing(&self) -> f64 {
        let d = self.d;
        let mut columns: BTreeMap<i32, (f64, f64)> = BTreeMap::new();
        for n in &d.nodes {
            if fixed(n) || container(n) || n.allows_overlap() {
                continue;
            }
            let c = columns
                .entry(group_column(d, n))
                .or_insert((n.rect.x, n.rect.right()));
            c.0 = c.0.min(n.rect.x);
            c.1 = c.1.max(n.rect.right());
        }
        if columns.len() < 2 {
            return 1.;
        }
        let cols: Vec<(f64, f64)> = columns.into_values().collect();
        let clear = cols
            .windows(2)
            .filter(|w| w[1].0 - w[0].1 >= gap(d) / 2.)
            .count();
        clear as f64 / (cols.len() - 1) as f64
    }

    fn edge_visibility_json(&self) -> Vec<Value> {
        self.visibility
            .iter()
            .map(|v| {
                let e = &self.d.edges[v.index];
                let mut m = Map::new();
                m.insert("key".into(), json!(v.key));
                m.insert("from".into(), json!(e.from));
                m.insert("to".into(), json!(e.to));
                m.insert("visible_fraction".into(), num(v.visible));
                m.insert("organic_route".into(), json!(v.organic));
                put(&mut m, "hidden_estimate_px", num(v.hidden_px));
                Value::Object(m)
            })
            .collect()
    }

    /// Non-hint findings as issues (Go `findingsToIssues`).
    fn issues(&self) -> Vec<Value> {
        self.findings
            .iter()
            .filter(|f| f.severity != "hint")
            .map(|f| f.issue_json(false))
            .collect()
    }

    /// Go `scene.Report`.
    pub fn scene_json(&self) -> Value {
        let (_, aesthetics) = self.aesthetics();
        json!({
            "style": self.style(),
            "paint_order": list(self.paint_order()),
            "groups": list(self.groups()),
            "occlusions": list(self.occlusions()),
            "edge_visibility": list(self.edge_visibility_json()),
            "alignment": list(self.alignment()),
            "aesthetics": aesthetics,
            "stack": self.stack_summary(),
            "issues": list(self.issues()),
        })
    }

    /// Go `scene.NarrativeSummary`.
    pub fn narrative(&self) -> String {
        let mut parts = vec![format!(
            "2D scene ({}): paint order lanes→structure→edges→annotations→nodes",
            self.style()
        )];
        let groups = self.groups().len();
        if groups > 0 {
            parts.push(format!("{groups} logical group(s)"));
        }
        let occlusions = self.occlusions().len();
        if occlusions > 0 {
            parts.push(format!("{occlusions} occlusion(s)"));
        }
        let hidden = self.visibility.iter().filter(|v| v.visible < 0.82).count();
        if hidden > 0 {
            parts.push(format!("{hidden} edge(s) partly hidden"));
        }
        parts.push(format!("aesthetic score {}/100", self.aesthetics().0));
        parts.join("; ")
    }

    /// Go `EngineReport` summary line.
    pub fn summary(&self) -> String {
        let planes = self.plane_counts(&self.stack_items()).len();
        let mut s = format!(
            "stack engine: {planes} plane(s), {} finding(s), score {}/100",
            self.findings.len(),
            self.score
        );
        if let Some(f) = self.findings.first() {
            s.push_str(" — ");
            s.push_str(&f.issue.message);
        }
        s
    }

    /// Go `scene.EngineReport` for this slide.
    pub fn engine_json(&self) -> Value {
        let items = self.stack_items();
        let mut m = Map::new();
        m.insert("stack".into(), self.summary_json(&items));
        m.insert("scene_stack".into(), self.scene_stack_json(&items));
        m.insert("spacing".into(), self.spacing_json(&items));
        m.insert("rules_run".into(), json!(catalog::RULES_RUN));
        m.insert(
            "findings".into(),
            list(self.findings.iter().map(|f| f.json(false)).collect()),
        );
        put(&mut m, "issues", Value::Array(self.issues()));
        m.insert("summary".into(), json!(self.summary()));
        m.insert("score".into(), json!(self.score));
        m.insert("visual_rules".into(), catalog::visual_rules());
        Value::Object(m)
    }
}

/// Go `scene.StackItem`.
#[derive(Debug, Clone, Default)]
pub struct StackItem {
    pub id: String,
    pub kind: String,
    pub reference: String,
    pub parent: String,
    pub order: usize,
    pub allow_overlap: bool,
    pub bounds: Rect,
    pub writable: Option<Rect>,
    pub font_size: f64,
    pub content: Vec<(&'static str, String, Rect)>,
}

impl StackItem {
    fn json(&self, plane: u8) -> Value {
        let mut m = Map::new();
        m.insert("id".into(), json!(self.id));
        m.insert("kind".into(), json!(self.kind));
        put(&mut m, "ref", json!(self.reference));
        put(&mut m, "parent", json!(self.parent));
        m.insert("plane".into(), json!(plane));
        m.insert("z".into(), json!(plane));
        m.insert("order".into(), json!(self.order));
        put(&mut m, "allow_overlap", json!(self.allow_overlap));
        m.insert("bounds".into(), rect(self.bounds));
        if let Some(w) = self.writable {
            m.insert("writable_bounds".into(), rect(w));
        }
        put(&mut m, "effective_font_size", num(self.font_size));
        let content: Vec<Value> = self
            .content
            .iter()
            .map(|(kind, value, r)| {
                let mut c = Map::new();
                c.insert("kind".into(), json!(kind));
                put(&mut c, "value", json!(value));
                c.insert("bounds".into(), rect(*r));
                Value::Object(c)
            })
            .collect();
        put(&mut m, "content", Value::Array(content));
        Value::Object(m)
    }
}

#[derive(Debug, Clone)]
struct Spacing {
    a: String,
    b: String,
    a_bounds: Rect,
    b_bounds: Rect,
    gap_x: f64,
    gap_y: f64,
    distance: f64,
    overlap: Option<Rect>,
    meets: bool,
    allowed: bool,
    violates: bool,
}

impl Spacing {
    fn measure(a: &StackItem, b: &StackItem, required: f64) -> Self {
        let (ra, rb) = (a.bounds, b.bounds);
        let x = ra.x.max(rb.x) - ra.right().min(rb.right());
        let y = ra.y.max(rb.y) - ra.bottom().min(rb.bottom());
        let too_close = ra.right() + required > rb.x
            && rb.right() + required > ra.x
            && ra.bottom() + required > rb.y
            && rb.bottom() + required > ra.y;
        let allowed = a.allow_overlap || b.allow_overlap;
        Spacing {
            a: a.id.clone(),
            b: b.id.clone(),
            a_bounds: ra,
            b_bounds: rb,
            gap_x: x,
            gap_y: y,
            distance: x.max(0.).hypot(y.max(0.)),
            overlap: (x < 0. && y < 0.).then(|| Rect {
                x: ra.x.max(rb.x),
                y: ra.y.max(rb.y),
                w: -x,
                h: -y,
            }),
            meets: !too_close,
            allowed,
            violates: too_close && !allowed,
        }
    }

    fn json(&self) -> Value {
        let mut m = Map::new();
        m.insert("a".into(), json!(self.a));
        m.insert("b".into(), json!(self.b));
        m.insert("a_bounds".into(), rect(self.a_bounds));
        m.insert("b_bounds".into(), rect(self.b_bounds));
        m.insert("gap_x".into(), num(self.gap_x));
        m.insert("gap_y".into(), num(self.gap_y));
        m.insert("distance".into(), num(self.distance));
        if let Some(o) = self.overlap {
            m.insert("overlap".into(), rect(o));
        }
        m.insert("meets_clearance".into(), json!(self.meets));
        m.insert("overlap_allowed".into(), json!(self.allowed));
        m.insert("violates_clearance".into(), json!(self.violates));
        Value::Object(m)
    }
}

fn nearer(a: &Spacing, b: &Spacing) -> std::cmp::Ordering {
    a.distance
        .total_cmp(&b.distance)
        .then_with(|| a.a.cmp(&b.a))
        .then_with(|| a.b.cmp(&b.b))
}

fn priority(a: &Spacing, b: &Spacing) -> std::cmp::Ordering {
    b.violates.cmp(&a.violates).then_with(|| nearer(a, b))
}

fn insets(outer: Rect, inner: Rect) -> Value {
    json!({
        "top": num(inner.y - outer.y),
        "right": num(outer.right() - inner.right()),
        "bottom": num(outer.bottom() - inner.bottom()),
        "left": num(inner.x - outer.x),
    })
}

/// Go `scene.PlaneForNode` as a plane index.
pub fn plane_for(n: &Node) -> u8 {
    match normalize_shape(&n.kind).as_str() {
        "lane" => 1,
        "frame" => 2,
        "infobox" | "note" | "textbox" => 4,
        _ if container(n) => 2,
        _ => 5,
    }
}

/// Silhouette-safe writable bounds of shapes that hold an icon and text.
fn writable(n: &Node) -> Option<Rect> {
    if container(n) || normalize_shape(&n.kind) == "code" {
        return None;
    }
    let cl = content_layout(n);
    Some(Rect {
        x: n.rect.x + cl.writable_x,
        y: n.rect.y + cl.writable_y,
        w: cl.writable_w,
        h: cl.writable_h,
    })
}

/// Go `nodeContent`: measured icon, title and subtitle boxes.
pub fn content_items(n: &Node) -> Vec<(&'static str, String, Rect)> {
    if container(n) {
        if n.label.is_empty() {
            return Vec::new();
        }
        let w = text_width_weight(&n.label, 10., Weight::SemiBold);
        return vec![(
            "container_label",
            n.label.clone(),
            Rect {
                x: n.rect.x + 14.,
                y: n.rect.y + 2.,
                w,
                h: 16.,
            },
        )];
    }
    if normalize_shape(&n.kind) == "code" {
        let body = ["source", "body"]
            .iter()
            .find_map(|k| n.props.get(*k).filter(|s| !s.is_empty()))
            .unwrap_or(&n.label);
        return vec![(
            "code",
            body.clone(),
            Rect {
                x: n.rect.x + 12.,
                y: n.rect.y + 12.,
                w: n.rect.w - 24.,
                h: n.rect.h - 24.,
            },
        )];
    }
    let cl = content_layout(n);
    let mut out = Vec::new();
    if let Some(icon) = prop(n, "icon") {
        out.push((
            "icon",
            icon.to_string(),
            Rect {
                x: n.rect.x + cl.icon_x,
                y: n.rect.y + cl.icon_y,
                w: cl.icon_size,
                h: cl.icon_size,
            },
        ));
    }
    let fs = if cl.font_size > 0. { cl.font_size } else { 13. };
    for (i, line) in n.label.split('\n').enumerate() {
        if line.is_empty() {
            continue;
        }
        let w = text_width_weight(line, fs, Weight::Medium);
        let x = if cl.inline_icon {
            n.rect.x + cl.title_x
        } else {
            n.rect.x + cl.writable_x + (cl.writable_w - w) / 2.
        };
        let baseline = n.rect.y + cl.title_start_y + i as f64 * cl.title_line_h;
        out.push((
            "title",
            line.to_string(),
            Rect {
                x,
                y: baseline - fs,
                w,
                h: cl.title_line_h,
            },
        ));
    }
    if cl.has_subtitle {
        let size = if cl.subtitle_size > 0. {
            cl.subtitle_size
        } else {
            11.
        };
        let w = text_width_weight(&n.subtitle, size, Weight::Regular);
        let x = if cl.inline_icon {
            n.rect.x + cl.title_x
        } else {
            n.rect.x + cl.writable_x + (cl.writable_w - w) / 2.
        };
        out.push((
            "subtitle",
            n.subtitle.clone(),
            Rect {
                x,
                y: n.rect.y + cl.subtitle_y - size,
                w,
                h: size * 1.25,
            },
        ));
    }
    out
}

fn path_bounds(pts: &[Point], pad: f64) -> Rect {
    let Some(first) = pts.first() else {
        return Rect::default();
    };
    let (mut x0, mut y0, mut x1, mut y1) = (first.x, first.y, first.x, first.y);
    for p in pts {
        x0 = x0.min(p.x);
        y0 = y0.min(p.y);
        x1 = x1.max(p.x);
        y1 = y1.max(p.y);
    }
    Rect {
        x: x0 - pad,
        y: y0 - pad,
        w: x1 - x0 + pad * 2.,
        h: y1 - y0 + pad * 2.,
    }
}

/// Go `edgeVisibility`.
fn visibility(d: &Diagram) -> Vec<EdgeVis> {
    let pad = (gap(d) * 0.5).max(10.);
    let sketch = d.props.get("style").is_some_and(|s| s == "sketch");
    d.edges
        .iter()
        .enumerate()
        .filter(|(_, e)| !e.points.is_empty())
        .map(|(i, e)| {
            let frac = visible_fraction(&e.points, &e.from, &e.to, &d.nodes, pad);
            let length: f64 = e
                .points
                .windows(2)
                .map(|w| (w[1].x - w[0].x).hypot(w[1].y - w[0].y))
                .sum();
            EdgeVis {
                index: i,
                key: edge_key(d, i),
                visible: (frac * 100.).round() / 100.,
                organic: sketch || e.points.len() > 4,
                hidden_px: if frac < 1. { length * (1. - frac) } else { 0. },
            }
        })
        .collect()
}

/// Go `geom.PathVisibleFraction`: share of the polyline outside padded
/// foreign non-container nodes.
fn visible_fraction(pts: &[Point], from: &str, to: &str, nodes: &[Node], pad: f64) -> f64 {
    if pts.len() < 2 {
        return 1.;
    }
    let grow = pad * 0.35;
    let obstacles: Vec<Rect> = nodes
        .iter()
        .filter(|n| n.id != from && n.id != to && !container(n))
        .map(|n| Rect {
            x: n.rect.x - grow,
            y: n.rect.y - grow,
            w: n.rect.w + grow * 2.,
            h: n.rect.h + grow * 2.,
        })
        .collect();
    let (mut hidden, mut total) = (0., 0.);
    for w in pts.windows(2) {
        let len = (w[1].x - w[0].x).hypot(w[1].y - w[0].y);
        if len < 1e-6 {
            continue;
        }
        total += len;
        let mut spans: Vec<(f64, f64)> = obstacles
            .iter()
            .filter_map(|r| clip(w[0], w[1], *r))
            .collect();
        hidden += union_length(&mut spans) * len;
    }
    if total < 1e-6 {
        return 1.;
    }
    ((total - hidden) / total).clamp(0., 1.)
}

/// Liang–Barsky parameter range of segment a→b inside the closed rect.
fn clip(a: Point, b: Point, r: Rect) -> Option<(f64, f64)> {
    let (mut t0, mut t1) = (0f64, 1f64);
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let mut edge = |p: f64, q: f64| -> bool {
        if p == 0. {
            return q >= 0.;
        }
        let t = q / p;
        if p < 0. {
            if t > t1 {
                return false;
            }
            t0 = t0.max(t);
        } else {
            if t < t0 {
                return false;
            }
            t1 = t1.min(t);
        }
        true
    };
    if !edge(-dx, a.x - r.x)
        || !edge(dx, r.right() - a.x)
        || !edge(-dy, a.y - r.y)
        || !edge(dy, r.bottom() - a.y)
    {
        return None;
    }
    (t1 > t0).then_some((t0, t1))
}

fn union_length(spans: &mut [(f64, f64)]) -> f64 {
    if spans.is_empty() {
        return 0.;
    }
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut start, mut end) = spans[0];
    let mut length = 0.;
    for &(s, e) in &spans[1..] {
        if s > end {
            length += end - start;
            start = s;
            end = e;
        } else if e > end {
            end = e;
        }
    }
    length + end - start
}

/// Layer used in node positions.
pub fn node_layer(d: &Diagram, n: &Node) -> i32 {
    layer(d, n)
}

/// Unused-number guard for `prop_num` users outside this module.
pub fn dx_dy(n: &Node) -> (f64, f64) {
    (
        prop_num(n, "dx").unwrap_or(0.),
        prop_num(n, "dy").unwrap_or(0.),
    )
}
