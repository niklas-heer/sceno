package geom

import (
	"math"

	"github.com/niklas-heer/sceno/internal/model"
)

// SlidingPortInset keeps distributed rectangular ports away from rounded
// corners and container chrome.
const SlidingPortInset = 12.0

// Point on the canvas.
type Point struct {
	X, Y float64
}

// Anchor returns the attachment point on a node's border.
func Anchor(n model.Node, side model.Side) Point {
	if side == "" || side == model.SideAuto {
		side = model.SideRight
	}
	r := n.Rect
	switch model.NormalizeShape(n.Kind) {
	case model.ShapeEllipse, model.ShapeCircle, model.ShapeCloud:
		return ellipseAnchor(r, side)
	case model.ShapeActor:
		return rectAnchor(r, side)
	case model.ShapeDiamond, model.ShapeDecision, model.ShapeHexagon, model.ShapeOctagon:
		return diamondAnchor(r, side)
	case model.ShapeTriangle:
		return triangleAnchor(r, side)
	case model.ShapeCylinder, model.ShapeDatabase:
		// The rim ellipse peaks at r.Y and the bottom bulge reaches r.Bottom()
		// at center-x, so the silhouette touches the bbox at every side midpoint.
		return rectAnchor(r, side)
	default:
		return rectAnchor(r, side)
	}
}

// StackedVertically is true when nodes share a column band and are meaningfully separated on Y.
func StackedVertically(from, to model.Node) bool {
	band := math.Min(from.Rect.W, to.Rect.W)*0.45 + 12
	if math.Abs(from.Rect.CX()-to.Rect.CX()) > band {
		return false
	}
	minH := math.Min(from.Rect.H, to.Rect.H)
	if minH < 1 {
		minH = 1
	}
	return math.Abs(from.Rect.CY()-to.Rect.CY()) > minH*0.25
}

// BestSides picks exit/entry sides from relative node positions.
// Vertically stacked nodes attach top/bottom; horizontal pipelines use left/right.
func BestSides(from, to model.Node) (model.Side, model.Side) {
	if StackedVertically(from, to) {
		dy := to.Rect.CY() - from.Rect.CY()
		if dy >= 0 {
			return model.SideBottom, model.SideTop
		}
		return model.SideTop, model.SideBottom
	}
	dx := to.Rect.CX() - from.Rect.CX()
	dy := to.Rect.CY() - from.Rect.CY()
	if math.Abs(dy) > math.Abs(dx)*0.85 {
		if dy >= 0 {
			return model.SideBottom, model.SideTop
		}
		return model.SideTop, model.SideBottom
	}
	if dx >= 0 {
		return model.SideRight, model.SideLeft
	}
	return model.SideLeft, model.SideRight
}

// IsHorizontalSide reports left/right attachment sides.
func IsHorizontalSide(s model.Side) bool {
	return s == model.SideLeft || s == model.SideRight
}

// EdgeAnchors returns border attachment points for a connector.
// Same-row horizontal pipelines share a row centerline so top-aligned mixed heights stay straight.
func EdgeAnchors(from, to model.Node, fromSide, toSide model.Side) (Point, Point) {
	fs, ts := fromSide, toSide
	if fs == "" || fs == model.SideAuto {
		fs, _ = BestSides(from, to)
	}
	if ts == "" || ts == model.SideAuto {
		_, ts = BestSides(from, to)
	}
	if IsHorizontalSide(fs) && IsHorizontalSide(ts) && from.Row == to.Row && from.Row >= 0 {
		sharedTop := math.Max(from.Rect.Y, to.Rect.Y)
		sharedBottom := math.Min(from.Rect.Bottom(), to.Rect.Bottom())
		if sharedTop <= sharedBottom {
			rowCY := (sharedTop + sharedBottom) / 2
			// Collision resolution can leave grid-row peers overlapping by a
			// sliver; a shared line there would start at a straight side's
			// corner, outside the span SlidingAnchor (and validation) allows.
			if rowAnchorFits(from, rowCY) && rowAnchorFits(to, rowCY) {
				return pipelineAnchor(from, fs, rowCY), pipelineAnchor(to, ts, rowCY)
			}
		}
	}
	return projectedAnchor(from, fs, Point{X: to.Rect.CX(), Y: to.Rect.CY()}),
		projectedAnchor(to, ts, Point{X: from.Rect.CX(), Y: from.Rect.CY()})
}

func projectedAnchor(n model.Node, side model.Side, toward Point) Point {
	along := toward.X
	if side == model.SideLeft || side == model.SideRight {
		along = toward.Y
	}
	p, _ := SlidingAnchor(n, side, along)
	return p
}

// SlidingAnchor places a port along a straight shape side and clamps it to the
// usable span. Curved and tapered silhouettes return their midpoint anchor,
// because only that point is guaranteed to touch their bbox side.
func SlidingAnchor(n model.Node, side model.Side, along float64) (Point, bool) {
	p := Anchor(n, side)
	if !supportsSlidingPorts(n.Kind) {
		return p, false
	}
	switch side {
	case model.SideLeft, model.SideRight:
		p.Y = math.Max(n.Rect.Y+SlidingPortInset, math.Min(along, n.Rect.Bottom()-SlidingPortInset))
	case model.SideTop, model.SideBottom:
		p.X = math.Max(n.Rect.X+SlidingPortInset, math.Min(along, n.Rect.Right()-SlidingPortInset))
	}
	return p, true
}

func supportsSlidingPorts(kind model.ShapeKind) bool {
	switch model.NormalizeShape(kind) {
	case model.ShapeEllipse, model.ShapeCircle, model.ShapeCloud,
		model.ShapeDiamond, model.ShapeDecision, model.ShapeHexagon, model.ShapeOctagon,
		model.ShapeTriangle, model.ShapeCylinder, model.ShapeDatabase:
		return false
	default:
		return true
	}
}

// rowAnchorFits reports whether a shared row line at y can attach to a
// straight-sided node: its usable span excludes the corners.
func rowAnchorFits(n model.Node, y float64) bool {
	if !supportsSlidingPorts(n.Kind) {
		return true
	}
	return y >= n.Rect.Y+SlidingPortInset && y <= n.Rect.Bottom()-SlidingPortInset
}

func pipelineAnchor(n model.Node, side model.Side, rowCY float64) Point {
	p := Anchor(n, side)
	if IsHorizontalSide(side) {
		p.Y = rowCY
	}
	return p
}

func rectAnchor(r model.Rect, side model.Side) Point {
	switch side {
	case model.SideTop:
		return Point{r.CX(), r.Y}
	case model.SideBottom:
		return Point{r.CX(), r.Bottom()}
	case model.SideLeft:
		return Point{r.X, r.CY()}
	default:
		return Point{r.Right(), r.CY()}
	}
}

func ellipseAnchor(r model.Rect, side model.Side) Point {
	cx, cy := r.CX(), r.CY()
	switch side {
	case model.SideTop:
		return Point{cx, r.Y}
	case model.SideBottom:
		return Point{cx, r.Bottom()}
	case model.SideLeft:
		return Point{r.X, cy}
	default:
		return Point{r.Right(), cy}
	}
}

func diamondAnchor(r model.Rect, side model.Side) Point {
	cx, cy := r.CX(), r.CY()
	switch side {
	case model.SideTop:
		return Point{cx, r.Y}
	case model.SideBottom:
		return Point{cx, r.Bottom()}
	case model.SideLeft:
		return Point{r.X, cy}
	default:
		return Point{r.Right(), cy}
	}
}

func triangleAnchor(r model.Rect, side model.Side) Point {
	cx := r.CX()
	switch side {
	case model.SideTop:
		return Point{cx, r.Y}
	case model.SideBottom:
		return Point{cx, r.Bottom()}
	case model.SideLeft:
		return Point{r.X, r.CY()}
	default:
		return Point{r.Right(), r.CY()}
	}
}

// PadRect expands a rect for obstacle tests.
func PadRect(r model.Rect, pad float64) model.Rect {
	return model.Rect{X: r.X - pad, Y: r.Y - pad, W: r.W + pad*2, H: r.H + pad*2}
}
