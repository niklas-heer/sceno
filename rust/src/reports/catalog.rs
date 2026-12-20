//! Fixed tables from Go `diag.ErrorCatalog`, `scene.VisualRulesCatalog` and
//! the rule, plane and recommendation mappings of the stack engine.
use serde_json::{Value, json};

/// Go `diag.ErrorCatalog`: (fix, example) for codes with repair guidance.
pub fn catalog(code: &str) -> Option<(&'static str, &'static str)> {
    Some(match code {
        "parse_error" => (
            "Use only .kdl files. Check braces, quotes, and shape/edge statements.",
            "diagram title=\"My Diagram\" layout=auto gap=32 padding=24 {\n  shape box start \"Start\" icon=server at=0,0\n  shape box end \"End\" icon=server at=1,0\n  edge start -> end fromSide=right toSide=left\n}",
        ),
        "missing_node" => (
            "Check the case-sensitive shape ID or add the missing shape on the same slide.",
            "shape box api \"API\" layer=1\nshape box db \"Database\" layer=2\nedge api -> db",
        ),
        "missing_position" => (
            "Add x= and y=, use layout=hybrid for mixed placement, or use auto layer/row/at with dx/dy.",
            "shape box n \"Node\" x=100 y=80",
        ),
        "collision" => (
            "Read geometry and repairs in JSON; try one dx/dy, x/y, or at edit. Use overlap=allow only when intentional.",
            "diagram gap=40 padding=28 layout=auto {\n  shape box a \"A\" at=0,0\n  shape box b \"B\" at=0,1\n}",
        ),
        "routing_budget_exhausted" => (
            "Inspect the reported crossings. Move obstacles, reduce the number of connectors, or split the diagram into slides.",
            "",
        ),
        "edge_collision" => (
            "Set fromSide/toSide on the edge, reorder layers, or increase gap.",
            "shape box api \"API\" at=0,0\nshape box db \"Database\" at=1,0\nedge api -> db fromSide=right toSide=left",
        ),
        "text_overflow" => (
            "Inspect shape, writable, and content bounds; apply the proposed w/h repair, shorten text, or use \\n for line breaks.",
            "shape box api \"API Gateway\" icon=api",
        ),
        "unknown_icon" => (
            "Run sceno docs icons or sceno docs guide --json for the allowed list.",
            "shape box api \"API\" icon=api",
        ),
        "layout_error" => (
            "Start each relative chain with a grid shape on the same slide. Leave room within rows and columns 0 to 10000. In free layout, give each shape x and y.",
            "",
        ),
        "suggest_compact" => ("Lower gap, reuse layer numbers, or stack with row=.", ""),
        "occluded" => (
            "Fix collisions, separate at=col,row, or increase gap so groups do not stack.",
            "shape box a \"A\" at=0,0\nshape box b \"B\" at=0,1",
        ),
        "edge_hidden" => (
            "Set fromSide/toSide, increase gap, or use layout=auto with clearer layer columns.",
            "shape box a \"A\" at=0,0\nshape box b \"B\" at=1,0\nedge a -> b fromSide=right toSide=left",
        ),
        "arrow_detached" => (
            "Route must reach the target border with a straight 27px approach: 18px visible shaft plus the 9px arrowhead.",
            "diagram gap=80 layout=auto {\n  shape box a \"Request\" at=0,0\n  shape box b \"Response\" at=1,0\n  edge a -> b fromSide=right toSide=left label=\"ok?\"\n}",
        ),
        "arrow_hidden" => (
            "Ensure routing terminates on the border anchor; arrowheads render after nodes.",
            "",
        ),
        "arrowhead_cluster" => (
            "Fan out ports along the target side, increase the target size, or route one edge to an adjacent side.",
            "",
        ),
        "edge_label_chrome_overlap" => (
            "Increase the gap between shapes or shorten the label so it fits on the connector.",
            "shape box write \"Editor\" at=0,0\nshape box spec \"Spec\" at=1,0\nedge write -> spec fromSide=right toSide=left label=\"write\"",
        ),
        "edge_label_overlap" => (
            "Route one edge on different fromSide/toSide anchors, increase gap, or shorten/remove one label.",
            "shape box rejected \"Rejected\" at=0,0\nshape box input \"Input\" at=1,0\nedge rejected -> input fromSide=bottom toSide=bottom label=\"retry\"",
        ),
        "edge_label_off_axis" => (
            "Labels render on the connector with an opaque box — avoid placing them above the header.",
            "",
        ),
        "edge_side_mismatch" => (
            "Remove fromSide and toSide to let Sceno route the connector, or choose sides that face each other.",
            "shape box a \"Start\" at=0,0\nshape box b \"Finish\" at=0,1\nedge a -> b fromSide=bottom toSide=top",
        ),
        "edge_detour" => (
            "Use directionally sensible fromSide/toSide anchors, move blockers, or reorder grid slots to follow the reading direction.",
            "shape box source \"Source\" at=0,0\nshape box target \"Target\" at=1,0\nedge source -> target fromSide=right toSide=left",
        ),
        "misaligned" => (
            "Use consistent layer/column, at=col,row, or shorten labels.",
            "shape box api \"API\" icon=api at=1,0\nshape box db \"DB\" icon=database at=1,1",
        ),
        "dense_layout" => (
            "Increase gap and padding, split into slides, or group with lanes.",
            "",
        ),
        "sparse_layout" => ("Reduce gap or tighten column spacing.", ""),
        "slide_crowded" => (
            "Split content across slides; keep ≤9 primary shapes per slide.",
            "",
        ),
        "weak_hierarchy" => ("Add diagram title=\"…\" and optional subtitle.", ""),
        "too_many_elements" => (
            "Split into slides or lanes; one focused view per diagram.",
            "",
        ),
        "suggest_annotation" => (
            "Add shape infobox, info, tip, or note with icon and subtitle.",
            "shape info legend \"Context\" icon=info subtitle=\"Read left to right\" at=0,2",
        ),
        "annotation_blocks" => (
            "Move annotation to top/bottom row or side margin column.",
            "",
        ),
        _ => return None,
    })
}

/// (rule id, plane, projected onto a reduced plane) for an engine code.
pub fn rule(code: &str) -> Option<(&'static str, u8, bool)> {
    const BACKGROUND: u8 = 0;
    const EDGES: u8 = 3;
    const ANNOTATIONS: u8 = 4;
    const NODES: u8 = 5;
    const LABELS: u8 = 6;
    const CHROME: u8 = 7;
    Some(match code {
        "occluded" => ("collision_2d", NODES, true),
        "edge_collision" => ("routing_plane", EDGES, true),
        "text_overflow" => ("text_fit", LABELS, false),
        "dense_layout" | "sparse_layout" => ("whitespace", BACKGROUND, false),
        "suggest_compact" => ("compact", BACKGROUND, false),
        "weak_hierarchy" => ("hierarchy", CHROME, false),
        "too_many_elements" => ("element_budget", NODES, false),
        "slide_crowded" => ("slide_focus", CHROME, false),
        "suggest_annotation" => ("annotations", ANNOTATIONS, false),
        "annotation_blocks" => ("annotations", ANNOTATIONS, true),
        "misaligned" => ("alignment", NODES, false),
        "edge_hidden" | "edge_side_mismatch" | "edge_detour" | "arrow_detached"
        | "arrow_hidden" => ("edge_clarity", EDGES, false),
        "arrowhead_cluster" => ("edge_clarity", EDGES, true),
        "edge_label_overlap" => ("edge_clarity", LABELS, true),
        "edge_label_off_axis" => ("edge_clarity", LABELS, false),
        "edge_label_chrome_overlap" => ("edge_clarity", CHROME, false),
        "unknown_icon" => ("icons", LABELS, false),
        _ => return None,
    })
}

/// Go engine severity. The Rust engine keeps errors apart from warnings but
/// folds hints into warnings; Go's hint rules are recovered by code.
pub fn severity(code: &str, warning: bool) -> &'static str {
    if !warning {
        "error"
    } else if matches!(
        code,
        "sparse_layout" | "weak_hierarchy" | "suggest_annotation" | "suggest_compact"
    ) {
        "hint"
    } else {
        "warning"
    }
}

/// Go `engineRules` order.
pub const RULES_RUN: [&str; 14] = [
    "collision_2d",
    "routing_plane",
    "text_fit",
    "whitespace",
    "compact",
    "hierarchy",
    "element_budget",
    "slide_focus",
    "annotations",
    "alignment",
    "content_grid",
    "anchor_sides",
    "edge_clarity",
    "icons",
];

/// Go `scene.PlaneKind` names in paint order.
pub const PLANES: [&str; 8] = [
    "background",
    "lanes",
    "structure",
    "edges",
    "annotations",
    "nodes",
    "labels",
    "chrome",
];

pub fn visual_rules() -> Value {
    const RULES: [(&str, &str, &str, &str); 12] = [
        (
            "hierarchy",
            "Visual hierarchy",
            "NN/g, IxDF",
            "Titles and focal nodes should dominate; supporting detail recedes via size and spacing.",
        ),
        (
            "whitespace",
            "Whitespace",
            "Gestalt proximity",
            "Reserve at least 36px between subtitle baseline and content; keep side/bottom insets balanced and avoid stranded canvas.",
        ),
        (
            "alignment",
            "Alignment",
            "PowerPoint grids",
            "Same column/row nodes share center lines; icons and labels balance on a 4px interior grid.",
        ),
        (
            "content_grid",
            "Silhouette-aware content grid",
            "Sceno geom + measure",
            "Shape outlines, centered border strokes, and internal seams define writable_bounds; icon and text placement plus effective_font_size consume that same geometry.",
        ),
        (
            "anchor_sides",
            "Anchor sides",
            "Sceno geom",
            "Stacked nodes connect top/bottom; horizontal pipelines use left/right.",
        ),
        (
            "edge_clarity",
            "Edge clarity",
            "d2/Mermaid",
            "Use direct obstacle-free orthogonal routes; reserve 18px of visible shaft around labels and a 27px straight target approach including the arrowhead.",
        ),
        (
            "element_budget",
            "Element budget",
            "C4 / architecture",
            "Prefer ≤15 primary nodes per view; split slides or add lanes for more.",
        ),
        (
            "slide_focus",
            "One idea per slide",
            "10/20/30, Visme",
            "Each slide should communicate one core idea with a clear focal point.",
        ),
        (
            "annotations",
            "Callouts & notes",
            "PowerPoint",
            "Use infobox/note/tip for context without blocking the main flow.",
        ),
        (
            "collision_2d",
            "2D collision plane",
            "Sceno stack",
            "Node plane overlaps are checked on a reduced 2D projection.",
        ),
        (
            "routing_plane",
            "Routing plane",
            "Sceno stack",
            "Edges are validated on the edge plane against node obstacles.",
        ),
        (
            "icons",
            "Icon clarity",
            "Sceno render",
            "Use catalog icons only; iconPos must clear labels; pair icon with shape kind (database→cylinder).",
        ),
    ];
    Value::Array(
        RULES
            .iter()
            .map(|(id, name, source, description)| {
                json!({"id": id, "name": name, "source": source, "description": description})
            })
            .collect(),
    )
}

/// Go `diag.categoryForCode`.
pub fn category_for_code(code: &str) -> &'static str {
    match code {
        "edge_collision"
        | "edge_hidden"
        | "arrow_detached"
        | "arrow_hidden"
        | "arrowhead_cluster"
        | "edge_label_chrome_overlap"
        | "edge_label_overlap"
        | "edge_label_off_axis"
        | "edge_side_mismatch"
        | "edge_detour" => "edges",
        "misaligned" | "suggest_compact" | "collision" | "occluded" | "dense_layout"
        | "slide_crowded" | "too_many_elements" | "annotation_blocks" => "layout",
        "suggest_annotation" | "weak_hierarchy" | "sparse_layout" => "visual",
        "text_overflow" => "labels",
        _ => "spec",
    }
}

/// Go `diag.priorityForCode`.
pub fn priority_for_code(code: &str) -> u8 {
    match code {
        "edge_collision" | "arrow_detached" => 1,
        "suggest_compact" | "suggest_annotation" | "weak_hierarchy" | "sparse_layout"
        | "too_many_elements" => 3,
        _ => 2,
    }
}

/// Go `scene.categoryForRule`.
pub fn category_for_rule(rule: &str) -> &'static str {
    match rule {
        "routing_plane" | "edge_clarity" => "edges",
        "slide_focus" | "hierarchy" => "slides",
        "annotations" => "annotations",
        _ => "layout",
    }
}
