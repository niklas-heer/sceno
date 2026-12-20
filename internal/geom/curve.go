package geom

import (
	"fmt"
	"math"
	"sort"
	"strings"

	"github.com/niklas-heer/sceno/internal/model"
)

// SmoothPath samples a Catmull-Rom spline through waypoints (organic / sketch-friendly).
func SmoothPath(pts []Point, samplesPerSeg int) []Point {
	if len(pts) < 2 {
		return pts
	}
	if len(pts) == 2 {
		return pts
	}
	if samplesPerSeg < 4 {
		samplesPerSeg = 4
	}
	var out []Point
	for i := 0; i < len(pts)-1; i++ {
		var seg []Point
		if i == 0 || i == len(pts)-2 {
			// Shape anchors are a promise: keep endpoint stubs straight so the
			// arrowhead has a stable direction and a full visible shaft. Only
			// the route between those stubs becomes organic.
			seg = sampleLine(pts[i], pts[i+1], samplesPerSeg)
		} else {
			p0, p1, p2, p3 := pts[i-1], pts[i], pts[i+1], pts[i+1]
			if i+2 < len(pts) {
				p3 = pts[i+2]
			}
			seg = sampleSegment(p0, p1, p2, p3, samplesPerSeg)
		}
		if len(out) > 0 {
			seg = seg[1:]
		}
		out = append(out, seg...)
	}
	if len(out) > 0 {
		out[0] = pts[0]
		out[len(out)-1] = pts[len(pts)-1]
	}
	return out
}

func sampleLine(a, b Point, n int) []Point {
	out := make([]Point, 0, n+1)
	for i := 0; i <= n; i++ {
		t := float64(i) / float64(n)
		out = append(out, Point{X: a.X + (b.X-a.X)*t, Y: a.Y + (b.Y-a.Y)*t})
	}
	return out
}

func sampleSegment(p0, p1, p2, p3 Point, n int) []Point {
	out := make([]Point, 0, n+1)
	for i := 0; i <= n; i++ {
		t := float64(i) / float64(n)
		out = append(out, catmullRom(p0, p1, p2, p3, t))
	}
	return out
}

func catmullRom(p0, p1, p2, p3 Point, t float64) Point {
	t2 := t * t
	t3 := t2 * t
	return Point{
		X: 0.5 * ((2 * p1.X) + (-p0.X+p2.X)*t + (2*p0.X-5*p1.X+4*p2.X-p3.X)*t2 + (-p0.X+3*p1.X-3*p2.X+p3.X)*t3),
		Y: 0.5 * ((2 * p1.Y) + (-p0.Y+p2.Y)*t + (2*p0.Y-5*p1.Y+4*p2.Y-p3.Y)*t2 + (-p0.Y+3*p1.Y-3*p2.Y+p3.Y)*t3),
	}
}

// PathDSmooth builds an SVG path with quadratic smoothing.
func PathDSmooth(pts []Point) string {
	if len(pts) < 2 {
		return ""
	}
	if len(pts) == 2 {
		return fmt.Sprintf("M %.1f %.1f L %.1f %.1f", pts[0].X, pts[0].Y, pts[1].X, pts[1].Y)
	}
	var b strings.Builder
	fmt.Fprintf(&b, "M %.1f %.1f", pts[0].X, pts[0].Y)
	for i := 1; i < len(pts)-1; i++ {
		mx := (pts[i].X + pts[i+1].X) / 2
		my := (pts[i].Y + pts[i+1].Y) / 2
		fmt.Fprintf(&b, " Q %.1f %.1f %.1f %.1f", pts[i].X, pts[i].Y, mx, my)
	}
	last := pts[len(pts)-1]
	fmt.Fprintf(&b, " T %.1f %.1f", last.X, last.Y)
	return b.String()
}

// PathDForStyle picks rounded orthogonal (polished) or smooth organic (sketch).
func PathDForStyle(pts []Point, sketch bool) string {
	if sketch && len(pts) >= 3 {
		return PathDSmooth(SmoothPath(pts, 6))
	}
	return RoundedPathD(pts, EdgeCornerRadius)
}

// PathVisibleFraction returns the fraction of a polyline's length that lies
// outside node obstacles. Each segment is clipped exactly against every padded
// obstacle rectangle, so the cost depends on the number of segments and nodes,
// not on how long the segments are.
func PathVisibleFraction(pts []Point, fromID, toID string, nodes []model.Node, pad float64) float64 {
	if len(pts) < 2 {
		return 1
	}
	obstacles := make([]model.Rect, 0, len(nodes))
	for _, n := range nodes {
		if n.ID == fromID || n.ID == toID || model.IsContainer(n.Kind) {
			continue
		}
		obstacles = append(obstacles, PadRect(n.Rect, pad*0.35))
	}
	var hidden, total float64
	var spans [][2]float64
	for i := 1; i < len(pts); i++ {
		a, b := pts[i-1], pts[i]
		segLen := math.Hypot(b.X-a.X, b.Y-a.Y)
		if segLen < 1e-6 {
			continue
		}
		total += segLen
		spans = spans[:0]
		for _, r := range obstacles {
			if t0, t1, ok := clipSegmentToRect(a, b, r); ok {
				spans = append(spans, [2]float64{t0, t1})
			}
		}
		hidden += unionLength(spans) * segLen
	}
	if total < 1e-6 {
		return 1
	}
	visible := total - hidden
	if visible <= 0 {
		return 0
	}
	if visible > total {
		return 1
	}
	return visible / total
}

// clipSegmentToRect returns the parameter range [t0, t1] of segment a→b that
// lies inside the closed rectangle r (Liang–Barsky clipping).
func clipSegmentToRect(a, b Point, r model.Rect) (float64, float64, bool) {
	t0, t1 := 0.0, 1.0
	dx, dy := b.X-a.X, b.Y-a.Y
	clip := func(p, q float64) bool {
		if p == 0 {
			return q >= 0
		}
		t := q / p
		if p < 0 {
			if t > t1 {
				return false
			}
			if t > t0 {
				t0 = t
			}
		} else {
			if t < t0 {
				return false
			}
			if t < t1 {
				t1 = t
			}
		}
		return true
	}
	if !clip(-dx, a.X-r.X) || !clip(dx, r.Right()-a.X) || !clip(-dy, a.Y-r.Y) || !clip(dy, r.Bottom()-a.Y) {
		return 0, 0, false
	}
	return t0, t1, t1 > t0
}

// unionLength returns the total length of the union of [start, end] spans.
func unionLength(spans [][2]float64) float64 {
	if len(spans) == 0 {
		return 0
	}
	sort.Slice(spans, func(i, j int) bool { return spans[i][0] < spans[j][0] })
	var length float64
	start, end := spans[0][0], spans[0][1]
	for _, s := range spans[1:] {
		if s[0] > end {
			length += end - start
			start, end = s[0], s[1]
			continue
		}
		if s[1] > end {
			end = s[1]
		}
	}
	return length + end - start
}

// RectOverlapArea returns intersection area of two rects (0 if none).
func RectOverlapArea(a, b model.Rect) float64 {
	x1 := math.Max(a.X, b.X)
	y1 := math.Max(a.Y, b.Y)
	x2 := math.Min(a.Right(), b.Right())
	y2 := math.Min(a.Bottom(), b.Bottom())
	if x2 <= x1 || y2 <= y1 {
		return 0
	}
	return (x2 - x1) * (y2 - y1)
}
