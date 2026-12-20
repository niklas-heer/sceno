//! Geometry shared by the polished SVG renderer: connector simplification,
//! arrowheads and rounded paths. Ported
//! from the Go `internal/geom` package.

use crate::model::{Point, Rect};
use std::f64::consts::PI;

use crate::layout::{ARROW_HEAD_DEPTH, EDGE_LABEL_CLEAR_RUN};

fn pt(x: f64, y: f64) -> Point {
    Point { x, y }
}

/// Shared rim radius for cylinder geometry and rendering.
pub fn cylinder_rim_ry(w: f64, h: f64) -> f64 {
    (w * 0.10).min(h * 0.15).min(12.0)
}

/// One cubic segment: control 1, control 2, end.
pub type Cubic = [Point; 3];

/// Exact closed cubic path used for cloud rendering.
pub fn cloud_path(r: Rect) -> (Point, Vec<Cubic>) {
    let p = |x: f64, y: f64| pt(r.x + x * r.w, r.y + y * r.h);
    const C: [[f64; 6]; 12] = [
        [0.0, 0.38, 0.04, 0.30, 0.14, 0.28],
        [0.14, 0.14, 0.26, 0.08, 0.38, 0.15],
        [0.40, 0.06, 0.44, 0.0, 0.50, 0.0],
        [0.57, 0.0, 0.62, 0.06, 0.64, 0.14],
        [0.77, 0.07, 0.91, 0.17, 0.90, 0.32],
        [0.97, 0.35, 1.0, 0.42, 1.0, 0.50],
        [1.0, 0.62, 0.92, 0.72, 0.80, 0.72],
        [0.76, 0.86, 0.64, 0.88, 0.56, 0.82],
        [0.55, 0.92, 0.53, 1.0, 0.50, 1.0],
        [0.45, 1.0, 0.41, 0.91, 0.38, 0.84],
        [0.25, 0.90, 0.10, 0.82, 0.12, 0.68],
        [0.05, 0.64, 0.0, 0.58, 0.0, 0.50],
    ];
    let curves = C
        .iter()
        .map(|c| [p(c[0], c[1]), p(c[2], c[3]), p(c[4], c[5])])
        .collect();
    (p(0.0, 0.5), curves)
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

fn collinear(a: Point, b: Point, c: Point) -> bool {
    const EPS: f64 = 0.5;
    if (a.y - b.y).abs() < EPS && (b.y - c.y).abs() < EPS {
        return (b.x - a.x) * (c.x - b.x) >= 0.0;
    }
    if (a.x - b.x).abs() < EPS && (b.x - c.x).abs() < EPS {
        return (b.y - a.y) * (c.y - b.y) >= 0.0;
    }
    false
}

/// Removes collinear intermediate points and non-finite samples.
pub fn simplify_path(pts: &[Point]) -> Vec<Point> {
    let pts: Vec<Point> = pts
        .iter()
        .copied()
        .filter(|p| p.x.is_finite() && p.y.is_finite())
        .collect();
    if pts.len() <= 2 {
        return pts;
    }
    let mut out = vec![pts[0]];
    for i in 1..pts.len() - 1 {
        if !collinear(out[out.len() - 1], pts[i], pts[i + 1]) {
            out.push(pts[i]);
        }
    }
    out.push(pts[pts.len() - 1]);
    out
}

/// Point `distance` back along the path from its end, and the index of the
/// segment end it lies on.
pub fn point_before_path_end(pts: &[Point], distance: f64) -> (Point, usize) {
    let mut remaining = distance;
    for i in (1..pts.len()).rev() {
        let (a, b) = (pts[i - 1], pts[i]);
        let segment = (b.x - a.x).hypot(b.y - a.y);
        if segment < 1e-9 {
            continue;
        }
        if remaining <= segment {
            let ratio = remaining / segment;
            return (pt(b.x + (a.x - b.x) * ratio, b.y + (a.y - b.y) * ratio), i);
        }
        remaining -= segment;
    }
    (pts[0], 1)
}

/// Shortens the path to the stroke end; the tip stays at the original anchor.
pub fn trim_arrow_end(pts: &[Point]) -> Vec<Point> {
    if pts.len() < 2 {
        return pts.to_vec();
    }
    let (stroke_end, idx) = point_before_path_end(pts, ARROW_HEAD_DEPTH);
    let mut out = pts[..idx.min(pts.len())].to_vec();
    if out.last() != Some(&stroke_end) {
        out.push(stroke_end);
    }
    out
}

/// Arrowhead tip and its direction reference for a simplified path.
pub fn arrow_geometry(pts: &[Point]) -> Option<(Point, Point)> {
    if pts.len() < 2 {
        return None;
    }
    let tip = pts[pts.len() - 1];
    let (prev, _) = point_before_path_end(pts, ARROW_HEAD_DEPTH + EDGE_LABEL_CLEAR_RUN);
    if (tip.x - prev.x).hypot(tip.y - prev.y) < 1e-9 {
        return None;
    }
    Some((tip, prev))
}

/// Three corners of a filled arrowhead with its tip at `tip`.
pub fn arrow_head_points(prev: Point, tip: Point, size: f64) -> [Point; 3] {
    let angle = (tip.y - prev.y).atan2(tip.x - prev.x);
    let half = 0.42;
    [
        tip,
        pt(
            tip.x - (angle - half).cos() * size,
            tip.y - (angle - half).sin() * size,
        ),
        pt(
            tip.x - (angle + half).cos() * size,
            tip.y - (angle + half).sin() * size,
        ),
    ]
}

/// Rounded orthogonal connector: straight runs with quadratic fillets.
///
/// The Go renderer only emits the leading `L` before the first fillet, so
/// later fillets curve from the previous fillet end. This port draws the
/// straight run before every fillet, which keeps long middle runs straight.
pub fn rounded_path_d(pts: &[Point], radius: f64, fmt: impl Fn(f64) -> String) -> String {
    let n = pts.len();
    if n < 2 {
        return String::new();
    }
    let mut d = format!("M {} {}", fmt(pts[0].x), fmt(pts[0].y));
    let mut pen = pts[0];
    for i in 1..n - 1 {
        let (p0, p1, p2) = (pts[i - 1], pts[i], pts[i + 1]);
        let (v1x, v1y) = (p1.x - p0.x, p1.y - p0.y);
        let (v2x, v2y) = (p2.x - p1.x, p2.y - p1.y);
        let len1 = v1x.hypot(v1y);
        let len2 = v2x.hypot(v2y);
        if len1 < 1e-6 || len2 < 1e-6 {
            continue;
        }
        let rc = radius.min(len1 / 2.0).min(len2 / 2.0);
        let xa = p1.x - v1x / len1 * rc;
        let ya = p1.y - v1y / len1 * rc;
        let xb = p1.x + v2x / len2 * rc;
        let yb = p1.y + v2y / len2 * rc;
        if (xa - pen.x).hypot(ya - pen.y) > 0.01 {
            d.push_str(&format!(" L {} {}", fmt(xa), fmt(ya)));
        }
        pen = pt(xb, yb);
        d.push_str(&format!(
            " Q {} {} {} {}",
            fmt(p1.x),
            fmt(p1.y),
            fmt(xb),
            fmt(yb)
        ));
    }
    let last = pts[n - 1];
    d.push_str(&format!(" L {} {}", fmt(last.x), fmt(last.y)));
    d
}

/// Vertices of a regular polygon stretched to the rect.
pub fn regular_polygon(r: Rect, sides: usize, offset: f64) -> Vec<Point> {
    (0..sides)
        .map(|i| {
            let a = offset + i as f64 * 2.0 * PI / sides as f64;
            pt(r.cx() + r.w / 2.0 * a.cos(), r.cy() + r.h / 2.0 * a.sin())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simplify_drops_collinear_points() {
        let pts = [pt(0.0, 0.0), pt(10.0, 0.0), pt(20.0, 0.0), pt(20.0, 10.0)];
        assert_eq!(simplify_path(&pts).len(), 3);
    }

    #[test]
    fn trim_keeps_tip_room() {
        let pts = [pt(0.0, 0.0), pt(100.0, 0.0)];
        let trimmed = trim_arrow_end(&pts);
        assert_eq!(trimmed.last().unwrap().x, 100.0 - ARROW_HEAD_DEPTH);
    }

    #[test]
    fn arrow_head_points_at_tip() {
        let [a, b, c] = arrow_head_points(pt(0.0, 0.0), pt(50.0, 0.0), 9.0);
        assert_eq!(a.x, 50.0);
        assert!(b.x < 50.0 && c.x < 50.0);
        assert!((b.y + c.y).abs() < 1e-9);
    }

    #[test]
    fn rounded_path_keeps_straight_runs() {
        let d = rounded_path_d(
            &[
                pt(0.0, 0.0),
                pt(100.0, 0.0),
                pt(100.0, 100.0),
                pt(200.0, 100.0),
            ],
            10.0,
            |v| format!("{v:.2}"),
        );
        assert_eq!(d.matches(" Q ").count(), 2);
        assert!(d.contains("L 100.00 90.00 Q 100.00 100.00 110.00 100.00"));
    }
}
