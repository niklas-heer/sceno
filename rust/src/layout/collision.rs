//! Node collision resolution and detection (port of Go `internal/collision`).
use super::LNode;
use super::measure::is_container;
use crate::model::Rect;

/// Exact overlap geometry and minimum single-axis escape for `b`.
#[derive(Debug, Clone, PartialEq)]
pub struct Collision {
    pub a: usize,
    pub b: usize,
    pub overlap: Rect,
    pub move_b_x: f64,
    pub move_b_y: f64,
}

fn related(a: &LNode, b: &LNode) -> bool {
    if a.parent == b.id || b.parent == a.id {
        return true;
    }
    // Containers are visual grouping: ignore collisions outside their subtree.
    (is_container(&a.kind) && b.parent != a.id) || (is_container(&b.kind) && a.parent != b.id)
}

fn overlaps(a: Rect, b: Rect, gap: f64) -> bool {
    a.right() + gap > b.x
        && b.right() + gap > a.x
        && a.bottom() + gap > b.y
        && b.bottom() + gap > a.y
}

fn describe(a: Rect, b: Rect, margin: f64) -> (Rect, f64, f64) {
    let (ix1, iy1) = (a.x.max(b.x), a.y.max(b.y));
    let (ix2, iy2) = (a.right().min(b.right()), a.bottom().min(b.bottom()));
    let overlap = Rect {
        x: ix1,
        y: iy1,
        w: (ix2 - ix1).max(0.0),
        h: (iy2 - iy1).max(0.0),
    };
    let move_x = if b.cx() < a.cx() {
        a.x - margin - b.right()
    } else {
        a.right() + margin - b.x
    };
    let move_y = if b.cy() < a.cy() {
        a.y - margin - b.bottom()
    } else {
        a.bottom() + margin - b.y
    };
    (overlap, move_x, move_y)
}

fn separation(a: &LNode, b: &LNode, gap: f64, preserve_single_row: bool) -> (f64, f64) {
    if !overlaps(a.rect, b.rect, gap) {
        return (0.0, 0.0);
    }
    let (_, mx, my) = describe(a.rect, b.rect, gap);
    let (sx, sy) = (-mx, -my);
    if !a.fixed && !b.fixed && a.column >= 0 && a.column == b.column {
        return (0.0, sy);
    }
    if a.row != b.row {
        return (0.0, sy);
    }
    if preserve_single_row && a.column != b.column {
        return (sx, 0.0);
    }
    if sx.abs() < sy.abs() {
        (sx, 0.0)
    } else {
        (0.0, sy)
    }
}

/// Push overlapping nodes apart; same-column nodes only move vertically.
pub fn resolve(nodes: &mut [LNode], margin: f64, max_iter: usize, preserve_single_row: bool) {
    for _ in 0..max_iter {
        let mut moved = false;
        for i in 0..nodes.len() {
            for j in i + 1..nodes.len() {
                let (left, right) = nodes.split_at_mut(j);
                let (a, b) = (&mut left[i], &mut right[0]);
                if a.fixed && b.fixed {
                    continue;
                }
                if related(a, b) || a.allow_overlap || b.allow_overlap {
                    continue;
                }
                let (dx, dy) = separation(a, b, margin, preserve_single_row);
                if dx == 0.0 && dy == 0.0 {
                    continue;
                }
                if a.fixed {
                    b.rect.x -= dx;
                    b.rect.y -= dy;
                } else if b.fixed {
                    a.rect.x += dx;
                    a.rect.y += dy;
                } else {
                    a.rect.x += dx / 2.0;
                    a.rect.y += dy / 2.0;
                    b.rect.x -= dx / 2.0;
                    b.rect.y -= dy / 2.0;
                }
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
}

/// All overlapping node pairs that are not parent/child, container-exempt or
/// explicitly allowed to overlap.
pub fn find(nodes: &[LNode], margin: f64) -> Vec<Collision> {
    let mut out = Vec::new();
    for i in 0..nodes.len() {
        for j in i + 1..nodes.len() {
            let (a, b) = (&nodes[i], &nodes[j]);
            if related(a, b) || a.allow_overlap || b.allow_overlap {
                continue;
            }
            if overlaps(a.rect, b.rect, margin) {
                let (overlap, move_b_x, move_b_y) = describe(a.rect, b.rect, margin);
                out.push(Collision {
                    a: i,
                    b: j,
                    overlap,
                    move_b_x,
                    move_b_y,
                });
            }
        }
    }
    out
}
