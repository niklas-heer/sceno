//! Grid placement, relative slots, column packing, smart-guide alignment and
//! container fitting (port of Go `internal/layout` grid/relative/pack/align/fit).
use super::fonts::{Weight, text_width_weight};
use super::measure::is_container;
use super::{LNode, LayoutError, MAX_GRID_COORDINATE};
use crate::model::Edge;
use std::collections::{BTreeMap, BTreeSet, HashMap};

const EDGE_LABEL_PAD_X: f64 = 6.0;
const EDGE_LABEL_PAD_Y: f64 = 2.0;
const EDGE_LABEL_LINE_MULT: f64 = 1.2;
const EDGE_LABEL_FONT: f64 = 11.0;
/// Minimum visible connector on each side of an edge label.
pub const EDGE_LABEL_CLEAR_RUN: f64 = 18.0;
/// Depth of an arrowhead.
pub const ARROW_HEAD_DEPTH: f64 = 9.0;

/// Pill size of an edge label (Go `geom.LayoutEdgeLabel` box only).
pub fn edge_label_box(label: &str) -> (f64, f64) {
    let trimmed = label.trim();
    if trimmed.is_empty() {
        return (0.0, 0.0);
    }
    let lines: Vec<&str> = trimmed.split('\n').collect();
    let mut max_w: f64 = 0.0;
    for line in &lines {
        max_w = max_w.max(text_width_weight(line, EDGE_LABEL_FONT, Weight::Medium));
    }
    if max_w < 24.0 {
        max_w = 24.0;
    }
    let n = lines.len() as f64;
    let line_h = EDGE_LABEL_FONT * EDGE_LABEL_LINE_MULT;
    let mut box_h = EDGE_LABEL_FONT * n + EDGE_LABEL_PAD_Y * 2.0;
    if lines.len() > 1 {
        box_h += (line_h - EDGE_LABEL_FONT) * (n - 1.0);
    }
    (max_w + EDGE_LABEL_PAD_X * 2.0, box_h)
}

fn index_of(nodes: &[LNode]) -> HashMap<&str, usize> {
    let mut m = HashMap::with_capacity(nodes.len());
    for (i, n) in nodes.iter().enumerate() {
        m.insert(n.id.as_str(), i);
    }
    m
}

pub fn title_offset(title: &str, subtitle: &str) -> f64 {
    let mut off = 0.0;
    if !title.is_empty() {
        off += 48.0;
    }
    if !subtitle.is_empty() {
        off += 28.0;
    }
    if off > 0.0 {
        off += 16.0;
    }
    off
}

pub fn diagram_single_row(nodes: &[LNode]) -> bool {
    if nodes.is_empty() {
        return false;
    }
    let mut row = -1;
    for n in nodes {
        if n.fixed {
            continue;
        }
        if row < 0 {
            row = n.row;
            continue;
        }
        if n.row != row {
            return false;
        }
    }
    row >= 0
}

fn compute_ranks(nodes: &[LNode], edges: &[Edge]) -> HashMap<String, i32> {
    let by_id = index_of(nodes);
    let mut in_deg: HashMap<&str, i32> = HashMap::new();
    let mut out: HashMap<&str, Vec<&str>> = HashMap::new();
    for e in edges {
        if !by_id.contains_key(e.from.as_str()) || !by_id.contains_key(e.to.as_str()) {
            continue;
        }
        out.entry(e.from.as_str()).or_default().push(e.to.as_str());
        *in_deg.entry(e.to.as_str()).or_default() += 1;
    }
    let mut ids: Vec<&str> = by_id.keys().copied().collect();
    ids.sort_unstable();
    let mut rank: HashMap<String, i32> = HashMap::new();
    let mut queue: BTreeSet<&str> = ids
        .iter()
        .copied()
        .filter(|id| in_deg.get(id).copied().unwrap_or(0) == 0)
        .collect();
    let mut visited = 0;
    while let Some(id) = queue.pop_first() {
        visited += 1;
        let mut tos = out.get(id).cloned().unwrap_or_default();
        tos.sort_unstable();
        for to in tos {
            let next = rank.get(id).copied().unwrap_or(0) + 1;
            if next > rank.get(to).copied().unwrap_or(0) {
                rank.insert(to.to_string(), next);
            }
            let d = in_deg.entry(to).or_default();
            *d -= 1;
            if *d == 0 {
                queue.insert(to);
            }
        }
    }
    if visited < by_id.len() {
        for id in &ids {
            if !rank.contains_key(*id) {
                rank.insert(id.to_string(), nodes[by_id[id]].layer);
            }
        }
    }
    rank
}

/// Go `layout.Grid`: rank columns, row slots, content-aware gutters.
pub fn grid(
    nodes: &mut [LNode],
    edges: &[Edge],
    title: &str,
    subtitle: &str,
    gap: f64,
) -> Result<(), LayoutError> {
    let ranks = compute_ranks(nodes, edges);
    let mut child_count: HashMap<String, usize> = HashMap::new();
    for n in nodes.iter() {
        if !n.parent.is_empty() {
            *child_count.entry(n.parent.clone()).or_default() += 1;
        }
    }
    let mut has_relative = false;
    for n in nodes.iter_mut() {
        has_relative = has_relative || n.relative.is_some();
        if n.fixed {
            n.column = -1;
            continue;
        }
        if is_container(&n.kind) && child_count.get(&n.id).copied().unwrap_or(0) > 0 {
            n.column = -1;
            continue;
        }
        let mut col = ranks.get(&n.id).copied().unwrap_or(0);
        if n.at_set || n.layer > 0 {
            col = n.layer;
        }
        n.column = col;
    }
    if has_relative {
        resolve_relative_grid(nodes)?;
    }
    let mut groups: BTreeMap<i32, Vec<usize>> = BTreeMap::new();
    for (i, n) in nodes.iter().enumerate() {
        if n.column >= 0 {
            groups.entry(n.column).or_default().push(i);
        }
    }
    let max_col = groups.keys().copied().max().unwrap_or(0).max(0);
    let single_row = diagram_single_row(nodes);
    let row_heights = row_heights_by_row(nodes, &groups);
    let (column_gaps, row_gaps) = content_aware_gaps(nodes, edges, max_col, row_heights.len(), gap);

    let mut x = gap;
    for col in 0..=max_col {
        let Some(members) = groups.get_mut(&col) else {
            continue;
        };
        if members.is_empty() {
            continue;
        }
        members.sort_by(|&a, &b| {
            nodes[a]
                .row
                .cmp(&nodes[b].row)
                .then_with(|| nodes[a].id.cmp(&nodes[b].id))
        });
        let col_w = members
            .iter()
            .map(|&i| nodes[i].rect.w)
            .fold(0.0f64, f64::max);
        for &i in members.iter() {
            let n = &mut nodes[i];
            let mut y = gap + title_offset(title, subtitle);
            for r in 0..n.row.max(0) as usize {
                y += row_heights[r] + row_gaps[r];
            }
            let row = n.row.max(0) as usize;
            n.rect.y = if single_row {
                y + (row_heights[row] - n.rect.h) / 2.0
            } else {
                y
            };
            n.rect.x = x + (col_w - n.rect.w) / 2.0;
        }
        x += col_w + column_gaps[col as usize];
    }
    Ok(())
}

fn row_heights_by_row(nodes: &[LNode], groups: &BTreeMap<i32, Vec<usize>>) -> Vec<f64> {
    let mut max_row = 0;
    for members in groups.values() {
        for &i in members {
            max_row = max_row.max(nodes[i].row.max(0) as usize);
        }
    }
    let mut row_h = vec![0.0; max_row + 1];
    for members in groups.values() {
        for &i in members {
            let r = nodes[i].row.max(0) as usize;
            if nodes[i].rect.h > row_h[r] {
                row_h[r] = nodes[i].rect.h;
            }
        }
    }
    row_h
}

fn content_aware_gaps(
    nodes: &[LNode],
    edges: &[Edge],
    max_col: i32,
    row_count: usize,
    gap: f64,
) -> (Vec<f64>, Vec<f64>) {
    let mut column_gaps = vec![gap * 2.0; max_col as usize + 1];
    let mut row_gaps = vec![gap; row_count];
    let by_id = index_of(nodes);
    let connector_room = (EDGE_LABEL_CLEAR_RUN + ARROW_HEAD_DEPTH) * 2.0;
    for edge in edges {
        if edge.label.is_empty() {
            continue;
        }
        let (Some(&ai), Some(&bi)) = (by_id.get(edge.from.as_str()), by_id.get(edge.to.as_str()))
        else {
            continue;
        };
        let (a, b) = (&nodes[ai], &nodes[bi]);
        if a.fixed || b.fixed || a.column < 0 || b.column < 0 {
            continue;
        }
        let (box_w, box_h) = edge_label_box(&edge.label);
        if a.row == b.row && (a.column - b.column).abs() == 1 {
            let idx = a.column.min(b.column) as usize;
            column_gaps[idx] = column_gaps[idx].max(box_w + connector_room);
        }
        if (a.row - b.row).abs() == 1 {
            let idx = a.row.min(b.row) as usize;
            if idx < row_gaps.len() {
                row_gaps[idx] = row_gaps[idx].max(box_h + connector_room);
            }
        }
    }
    (column_gaps, row_gaps)
}

// ---------------------------------------------------------------------------
// Relative placement (layout/relative.go)

type Slot = (i32, i32); // (col, row)

fn free_row(occupied: &mut HashMap<Slot, i32>, mut cell: Slot) -> Slot {
    loop {
        let Some(&row0) = occupied.get(&cell) else {
            return cell;
        };
        let mut row = row0;
        if let Some(&skip) = occupied.get(&(cell.0, row)) {
            occupied.insert(cell, skip);
            row = skip;
        }
        cell.1 = row;
    }
}

fn neighboring_slot(
    anchor: Slot,
    direction: &str,
    occupied: &HashMap<Slot, i32>,
    low: Slot,
    high: Slot,
    from: i32,
) -> Option<(Slot, i32)> {
    let all: [Slot; 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
    let steps: &[Slot] = match direction {
        "rightOf" => &all[0..1],
        "below" => &all[1..2],
        "leftOf" => &all[2..3],
        "above" => &all[3..],
        "near" => &all[..],
        _ => return None,
    };
    let limit = (occupied.len() as i32 + 1).min(MAX_GRID_COORDINATE);
    let mut distance = from.max(1);
    while distance <= limit {
        for step in steps {
            let cell = (anchor.0 + step.0 * distance, anchor.1 + step.1 * distance);
            if cell.0 - low.0 > MAX_GRID_COORDINATE
                || high.0 - cell.0 > MAX_GRID_COORDINATE
                || cell.1 - low.1 > MAX_GRID_COORDINATE
                || high.1 - cell.1 > MAX_GRID_COORDINATE
            {
                continue;
            }
            if !occupied.contains_key(&cell) {
                return Some((cell, distance));
            }
        }
        distance += 1;
    }
    None
}

/// Go `resolveRelativeGrid`: fill logical slots before sizing rows and columns.
fn resolve_relative_grid(nodes: &mut [LNode]) -> Result<(), LayoutError> {
    let mut occupied: HashMap<Slot, i32> = HashMap::with_capacity(nodes.len());
    let mut positions: HashMap<String, Slot> = HashMap::with_capacity(nodes.len());
    let mut children: HashMap<String, Vec<usize>> = HashMap::new();
    let mut low: Slot = (MAX_GRID_COORDINATE, 0);
    let mut high: Slot = (0, 0);
    let mut anchored: HashMap<String, bool> = HashMap::new();
    for (i, n) in nodes.iter().enumerate() {
        if let Some(rel) = &n.relative {
            if n.column < 0 {
                return Err(LayoutError::new(
                    format!("shape {:?} needs a grid slot for relative placement", n.id),
                    "Remove x/y from this shape or position the children of its fitted group."
                        .to_string(),
                    vec![n.id.clone()],
                    n.line,
                ));
            }
            children.entry(rel.target.clone()).or_default().push(i);
            if rel.direction != "near" {
                anchored.insert(rel.target.clone(), true);
            }
        } else if n.column >= 0 && (n.at_set || n.layer > 0) {
            low.0 = 0;
        }
    }

    let mut directions: Vec<usize> = Vec::new();
    let mut nearby: Vec<usize> = Vec::new();
    let reserve = |i: usize,
                   cell: Slot,
                   nodes: &[LNode],
                   occupied: &mut HashMap<Slot, i32>,
                   positions: &mut HashMap<String, Slot>,
                   low: &mut Slot,
                   high: &mut Slot,
                   directions: &mut Vec<usize>,
                   nearby: &mut Vec<usize>| {
        positions.insert(nodes[i].id.clone(), cell);
        occupied.insert(cell, cell.1 + 1);
        low.0 = low.0.min(cell.0);
        low.1 = low.1.min(cell.1);
        high.0 = high.0.max(cell.0);
        high.1 = high.1.max(cell.1);
        if let Some(kids) = children.get(&nodes[i].id) {
            for &k in kids {
                if nodes[k]
                    .relative
                    .as_ref()
                    .is_some_and(|r| r.direction == "near")
                {
                    nearby.push(k);
                } else {
                    directions.push(k);
                }
            }
        }
    };

    let mut crowded: Vec<usize> = Vec::new();
    let mut automatic: Vec<usize> = Vec::new();
    for i in 0..nodes.len() {
        let n = &nodes[i];
        if n.column < 0 || n.relative.is_some() {
            continue;
        }
        let cell = (n.column, n.row);
        let taken = occupied.contains_key(&cell);
        if !n.at_set && n.layer == 0 && n.row == 0 {
            automatic.push(i);
        } else if taken {
            crowded.push(i);
        } else {
            reserve(
                i,
                cell,
                nodes,
                &mut occupied,
                &mut positions,
                &mut low,
                &mut high,
                &mut directions,
                &mut nearby,
            );
        }
    }
    automatic.sort_by(|&a, &b| {
        let aa = anchored.get(&nodes[a].id).copied().unwrap_or(false);
        let bb = anchored.get(&nodes[b].id).copied().unwrap_or(false);
        bb.cmp(&aa).then(nodes[a].column.cmp(&nodes[b].column))
    });

    let mut next_distance: HashMap<(String, String), i32> = HashMap::new();
    let (mut ci, mut di, mut ai, mut ni) = (0, 0, 0, 0);
    loop {
        let i = if ci < crowded.len() {
            ci += 1;
            crowded[ci - 1]
        } else if di < directions.len() {
            di += 1;
            directions[di - 1]
        } else if ai < automatic.len() {
            ai += 1;
            automatic[ai - 1]
        } else if ni < nearby.len() {
            ni += 1;
            nearby[ni - 1]
        } else {
            break;
        };
        if let Some(rel) = nodes[i].relative.clone() {
            let key = (rel.direction.clone(), rel.target.clone());
            let anchor = positions.get(&rel.target).copied().unwrap_or((0, 0));
            let from = next_distance.get(&key).copied().unwrap_or(0);
            let Some((cell, distance)) =
                neighboring_slot(anchor, &rel.direction, &occupied, low, high, from)
            else {
                let n = &nodes[i];
                return Err(LayoutError::new(
                    format!(
                        "shape {:?} has no free slot for {}={} within the grid limit of {}",
                        n.id, rel.direction, rel.target, MAX_GRID_COORDINATE
                    ),
                    format!(
                        "Move the anchor {:?} away from the grid boundary or choose another direction for {:?}.",
                        rel.target, n.id
                    ),
                    vec![n.id.clone(), rel.target.clone()],
                    n.line,
                ));
            };
            next_distance.insert(key, distance);
            reserve(
                i,
                cell,
                nodes,
                &mut occupied,
                &mut positions,
                &mut low,
                &mut high,
                &mut directions,
                &mut nearby,
            );
            continue;
        }
        let start = (nodes[i].column, nodes[i].row);
        let cell = free_row(&mut occupied, start);
        if cell.1 - low.1 > MAX_GRID_COORDINATE {
            let n = &nodes[i];
            return Err(LayoutError::new(
                format!(
                    "shape {:?} has no free row at or below row {} in column {} within the grid limit of {}",
                    n.id, start.1, start.0, MAX_GRID_COORDINATE
                ),
                format!(
                    "Choose a free row above {} for {:?} or move it to another column.",
                    start.1, n.id
                ),
                vec![n.id.clone()],
                n.line,
            ));
        }
        reserve(
            i,
            cell,
            nodes,
            &mut occupied,
            &mut positions,
            &mut low,
            &mut high,
            &mut directions,
            &mut nearby,
        );
    }

    let has_children: HashMap<&str, bool> = children.keys().map(|k| (k.as_str(), true)).collect();
    let mut updates: Vec<(usize, Slot, bool)> = Vec::new();
    for (i, n) in nodes.iter().enumerate() {
        if n.column < 0 {
            continue;
        }
        let Some(&cell) = positions.get(&n.id) else {
            return Err(LayoutError::new(
                format!("shape {:?} has an unresolved or cyclic placement reference", n.id),
                "Point each relative placement at an existing grid shape on this slide and remove cycles."
                    .to_string(),
                vec![n.id.clone()],
                n.line,
            ));
        };
        let slot = (cell.0 - low.0, cell.1 - low.1);
        if slot.0 > MAX_GRID_COORDINATE || slot.1 > MAX_GRID_COORDINATE {
            return Err(LayoutError::new(
                format!(
                    "shape {:?} exceeds the grid limit of {}",
                    n.id, MAX_GRID_COORDINATE
                ),
                "Shorten the relative chain or choose a smaller explicit grid slot.".to_string(),
                vec![n.id.clone()],
                n.line,
            ));
        }
        let at = n.at_set || n.relative.is_some() || has_children.contains_key(n.id.as_str());
        updates.push((i, slot, at));
    }
    for (i, slot, at) in updates {
        let n = &mut nodes[i];
        n.column = slot.0;
        n.row = slot.1;
        n.layer = slot.0;
        n.at_set = at;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Packing, alignment and container fitting

/// Go `PackColumns`: enforce vertical spacing between nodes sharing a column.
pub fn pack_columns(nodes: &mut [LNode], gap: f64) {
    let mut groups: BTreeMap<i32, Vec<usize>> = BTreeMap::new();
    for (i, n) in nodes.iter().enumerate() {
        if n.fixed || n.column < 0 {
            continue;
        }
        groups.entry(n.column).or_default().push(i);
    }
    for (_, mut members) in groups {
        members.sort_by(|&a, &b| {
            nodes[a]
                .rect
                .y
                .total_cmp(&nodes[b].rect.y)
                .then(nodes[a].row.cmp(&nodes[b].row))
        });
        for k in 1..members.len() {
            let min_y = nodes[members[k - 1]].rect.bottom() + gap;
            let cur = &mut nodes[members[k]];
            if cur.rect.y < min_y {
                cur.rect.y = min_y;
            }
        }
    }
}

/// Go `FitParents`: expand lanes and frames around their children.
pub fn fit_parents(nodes: &mut [LNode], pad: f64) {
    let by_id = index_of(nodes);
    let mut children: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, n) in nodes.iter().enumerate() {
        if !n.parent.is_empty() {
            children.entry(n.parent.clone()).or_default().push(i);
        }
    }
    let parents: Vec<(Option<usize>, Vec<usize>)> = children
        .into_iter()
        .map(|(pid, kids)| (by_id.get(pid.as_str()).copied(), kids))
        .collect();
    for _ in 0..parents.len() {
        for (pi, kids) in &parents {
            let Some(pi) = *pi else { continue };
            if !is_container(&nodes[pi].kind) {
                continue;
            }
            let first = nodes[kids[0]].rect;
            let (mut min_x, mut min_y) = (first.x, first.y);
            let (mut max_r, mut max_b) = (first.right(), first.bottom());
            for &c in &kids[1..] {
                let r = nodes[c].rect;
                min_x = min_x.min(r.x);
                min_y = min_y.min(r.y);
                max_r = max_r.max(r.right());
                max_b = max_b.max(r.bottom());
            }
            let p = &mut nodes[pi];
            p.rect.x = min_x - pad;
            p.rect.y = min_y - pad - 22.0;
            p.rect.w = max_r - min_x + pad * 2.0;
            p.rect.h = max_b - min_y + pad * 2.0 + 22.0;
        }
    }
}

fn aligns_to_grid(n: &LNode) -> bool {
    !n.fixed && !is_container(&n.kind) && n.column >= 0
}

fn grid_placed(n: &LNode) -> bool {
    if !aligns_to_grid(n) {
        return false;
    }
    match n.kind.as_str() {
        "callout" | "note" | "textbox" | "infobox" => n.at_set || n.layer > 0,
        _ => true,
    }
}

fn axis_snap_eligible(nodes: &[LNode], members: &[usize], cross: impl Fn(&LNode) -> i32) -> bool {
    if members.len() < 2 {
        return false;
    }
    let mut seen: HashMap<i32, i32> = HashMap::new();
    for &i in members {
        let c = seen.entry(cross(&nodes[i])).or_default();
        *c += 1;
        if *c > 1 {
            return false;
        }
    }
    true
}

fn row_top_align(nodes: &[LNode], members: &[usize]) -> bool {
    if members.len() < 2 {
        return false;
    }
    let mut min_h = nodes[members[0]].rect.h;
    let mut max_h = min_h;
    for &i in &members[1..] {
        min_h = min_h.min(nodes[i].rect.h);
        max_h = max_h.max(nodes[i].rect.h);
    }
    max_h - min_h >= 20.0 && max_h > min_h * 1.25
}

/// Go `AlignRows`: smart guides within each parent and at the root.
pub fn align_rows(nodes: &mut [LNode]) {
    let mut by_parent: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, n) in nodes.iter().enumerate() {
        if grid_placed(n) {
            by_parent.entry(n.parent.clone()).or_default().push(i);
        }
    }
    let single_row = diagram_single_row(nodes);
    for siblings in by_parent.values() {
        let mut by_row: BTreeMap<i32, Vec<usize>> = BTreeMap::new();
        for &i in siblings {
            by_row.entry(nodes[i].row).or_default().push(i);
        }
        for members in by_row.values() {
            if !axis_snap_eligible(nodes, members, |n| n.column) {
                continue;
            }
            let mut top = nodes[members[0]].rect.y;
            let mut bottom = nodes[members[0]].rect.bottom();
            for &i in &members[1..] {
                top = top.min(nodes[i].rect.y);
                bottom = bottom.max(nodes[i].rect.bottom());
            }
            let align_tops = single_row && row_top_align(nodes, members);
            let cy = (top + bottom) / 2.0;
            for &i in members {
                let n = &mut nodes[i];
                n.rect.y = if align_tops { top } else { cy - n.rect.h / 2.0 };
            }
        }
        let mut by_col: BTreeMap<i32, Vec<usize>> = BTreeMap::new();
        for &i in siblings {
            by_col.entry(nodes[i].column).or_default().push(i);
        }
        for members in by_col.values() {
            if !axis_snap_eligible(nodes, members, |n| n.row) {
                continue;
            }
            let mut left = nodes[members[0]].rect.x;
            let mut right = nodes[members[0]].rect.right();
            for &i in &members[1..] {
                left = left.min(nodes[i].rect.x);
                right = right.max(nodes[i].rect.right());
            }
            let cx = (left + right) / 2.0;
            for &i in members {
                let n = &mut nodes[i];
                n.rect.x = cx - n.rect.w / 2.0;
            }
        }
    }
}
