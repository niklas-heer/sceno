package geom

import (
	"math"
	"testing"

	"github.com/niklas-heer/sceno/internal/model"
)

func TestSimplifyPathPreservesDirectionReversal(t *testing.T) {
	pts := []Point{{X: 0, Y: 0}, {X: 20, Y: 0}, {X: 10, Y: 0}}
	got := SimplifyPath(pts)
	if len(got) != 3 {
		t.Fatalf("direction reversal removed: %+v", got)
	}
}

func TestCollapseJogsRemovesTinyStaircase(t *testing.T) {
	// Real route from examples/self-service.kdl (policy -> runner):
	// up 27, left 112, down 2, right 24, up 27 — the down-2/right-24 jog is
	// endpoint-snapping residue and must collapse into a clean staircase.
	pts := []Point{
		{X: 1320, Y: 238}, {X: 1320, Y: 211}, {X: 1208, Y: 211},
		{X: 1208, Y: 213}, {X: 1232, Y: 213}, {X: 1232, Y: 186},
	}
	got := CollapseJogs(pts, 8)
	if got[0] != pts[0] || got[len(got)-1] != pts[len(pts)-1] {
		t.Fatalf("endpoints moved: %+v", got)
	}
	// The bus shifts to the jog's far side (213) so the final approach into the
	// target keeps its full 27px before the arrowhead.
	want := []Point{{X: 1320, Y: 238}, {X: 1320, Y: 213}, {X: 1232, Y: 213}, {X: 1232, Y: 186}}
	if len(got) != len(want) {
		t.Fatalf("jog not collapsed: %+v", got)
	}
	for i := range want {
		if math.Abs(got[i].X-want[i].X) > 0.01 || math.Abs(got[i].Y-want[i].Y) > 0.01 {
			t.Fatalf("point %d = %+v, want %+v (full: %+v)", i, got[i], want[i], got)
		}
	}
}

func TestCollapseJogsKeepsCleanPaths(t *testing.T) {
	pts := []Point{{X: 0, Y: 0}, {X: 0, Y: 40}, {X: 100, Y: 40}, {X: 100, Y: 80}}
	got := CollapseJogs(pts, 8)
	if len(got) != 4 {
		t.Fatalf("clean staircase altered: %+v", got)
	}
}

func TestCollapseJogsNeverMovesAnchoredEnds(t *testing.T) {
	// Short jog adjacent to the final anchor: the anchor must stay put; the
	// interior run shifts instead.
	pts := []Point{
		{X: 0, Y: 0}, {X: 0, Y: 30}, {X: 60, Y: 30}, {X: 60, Y: 33}, {X: 90, Y: 33},
	}
	got := CollapseJogs(pts, 8)
	if got[len(got)-1] != (Point{X: 90, Y: 33}) {
		t.Fatalf("end anchor moved: %+v", got)
	}
	for i := 1; i < len(got)-1; i++ {
		dx := math.Abs(got[i].X - got[i-1].X)
		dy := math.Abs(got[i].Y - got[i-1].Y)
		if dx+dy < 8 && dx+dy > 0.01 && i > 1 {
			t.Fatalf("tiny interior segment survives: %+v", got)
		}
	}
}

func TestEdgeLabelBoxHorizontal(t *testing.T) {
	pts := []Point{{X: 0, Y: 0}, {X: 100, Y: 0}}
	layout := LayoutEdgeLabel(pts, "write", nil)
	if !layout.Horizontal {
		t.Fatal("expected horizontal")
	}
	if math.Abs(layout.CenterY) > 1 {
		t.Fatalf("horizontal label should sit on connector, ry=%v", layout.CenterY)
	}
	if layout.BoxW <= 0 || layout.BoxH <= 0 {
		t.Fatalf("invalid box size %v x %v", layout.BoxW, layout.BoxH)
	}
	if layout.CenterX != 50 {
		t.Fatalf("expected center x=50, got %v", layout.CenterX)
	}
	if layout.BoxH > 16 {
		t.Fatalf("label box should be compact, got height %.1f", layout.BoxH)
	}
}

func TestEdgeLabelBoxClearsNodes(t *testing.T) {
	pts := []Point{{X: 158, Y: 156}, {X: 230, Y: 156}}
	ctx := &EdgeLabelContext{
		From: model.Rect{X: 40, Y: 116, W: 118, H: 80},
		To:   model.Rect{X: 230, Y: 116, W: 92, H: 80},
	}
	rx, ry, boxW, boxH, horiz := EdgeLabelBox(pts, 6, 4, 14, 12, []string{"write"}, 40, ctx)
	if !horiz {
		t.Fatal("expected horizontal")
	}
	if math.Abs(ry-156) > 2 {
		t.Fatalf("label should sit on connector y, ry=%.1f", ry)
	}
	box := LabelBoxRect(rx, ry, boxW, boxH)
	if box.Y < ctx.From.Y || box.Bottom() > ctx.From.Bottom() {
		t.Fatalf("label should stay within connector band, box=%+v nodes=%+v", box, ctx.From)
	}
	gapCenter := (ctx.From.Right() + 6 + ctx.To.X - 6) / 2
	if rx < gapCenter-2 || rx > gapCenter+2 {
		t.Fatalf("label x should center in node gap, got %.1f want ~%.1f", rx, gapCenter)
	}
}

func TestEdgeLabelBoxVertical(t *testing.T) {
	pts := []Point{{X: 0, Y: 0}, {X: 0, Y: 80}}
	rx, _, boxW, boxH, horiz := EdgeLabelBox(pts, 6, 4, 14, 12, []string{"ok?"}, 30, nil)
	if horiz {
		t.Fatal("expected vertical segment")
	}
	if rx != 0 {
		t.Fatalf("vertical label should center on connector axis, rx=%v", rx)
	}
	if boxW <= 0 || boxH <= 0 {
		t.Fatalf("invalid box size")
	}
}

func TestLayoutEdgeLabelSlidesAwayFromChrome(t *testing.T) {
	pts := []Point{{X: 100, Y: 100}, {X: 100, Y: 260}}
	chrome := model.Rect{X: 70, Y: 165, W: 80, H: 16}
	layout := LayoutEdgeLabel(pts, "merge", &EdgeLabelContext{Avoid: []EdgeLabelObstacle{{ID: "lane:title", Kind: "chrome", Bounds: chrome}}})
	x, y, w, h := layout.LabelRect()
	label := model.Rect{X: x, Y: y, W: w, H: h}
	if LabelRectTooClose(label, chrome, EdgeLabelObstacleClearance) {
		t.Fatalf("label did not slide away from chrome: label=%+v chrome=%+v", label, chrome)
	}
	if len(layout.BlockedBy) != 0 {
		t.Fatalf("clear placement incorrectly marked blocked: %+v", layout.BlockedBy)
	}
}

func TestLayoutEdgeLabelReportsUnavoidableChrome(t *testing.T) {
	pts := []Point{{X: 100, Y: 100}, {X: 100, Y: 150}}
	chrome := model.Rect{X: 60, Y: 90, W: 80, H: 70}
	layout := LayoutEdgeLabel(pts, "merge", &EdgeLabelContext{Avoid: []EdgeLabelObstacle{{ID: "lane:title", Kind: "chrome", Bounds: chrome}}})
	if len(layout.BlockedBy) != 1 || layout.BlockedBy[0].ID != "lane:title" {
		t.Fatalf("expected unavoidable chrome blocker, got %+v", layout.BlockedBy)
	}
}

func TestLayoutEdgeLabelKeepsSixPixelsFromNodeBorder(t *testing.T) {
	from := model.Rect{X: 0, Y: 80, W: 100, H: 40}
	to := model.Rect{X: 210, Y: 80, W: 100, H: 40}
	pts := []Point{{X: 100, Y: 100}, {X: 210, Y: 100}}
	layout := LayoutEdgeLabel(pts, "REST", &EdgeLabelContext{From: from, To: to})
	x, y, w, h := layout.LabelRect()
	label := model.Rect{X: x, Y: y, W: w, H: h}
	if LabelRectTooClose(label, from, EdgeLabelObstacleClearance) || LabelRectTooClose(label, to, EdgeLabelObstacleClearance) {
		t.Fatalf("label violates endpoint clearance: %+v", label)
	}
}

func TestSplitPathForLabel(t *testing.T) {
	pts := []Point{{X: 0, Y: 50}, {X: 200, Y: 50}}
	box := model.Rect{X: 85, Y: 20, W: 30, H: 16}
	parts := SplitPathForLabel(pts, box)
	if len(parts) != 2 {
		t.Fatalf("expected 2 segments, got %d", len(parts))
	}
	if len(parts[0]) != 2 || parts[0][1].X >= box.X {
		t.Fatalf("left segment should end before label: %+v", parts[0])
	}
	if len(parts[1]) != 2 || parts[1][0].X <= box.Right() {
		t.Fatalf("right segment should start after label: %+v", parts[1])
	}
}

func TestLabelDistanceUsesTheNearestSegment(t *testing.T) {
	pts := []Point{{0, 0}, {300, 0}, {300, 100}, {150, 100}}
	for _, tc := range []struct{ x, y, want float64 }{{210, 100, 0}, {300, 50, 0}, {210, 88, 12}, {303, 104, 5}} {
		if got := LabelDistance(pts, EdgeLabelLayout{CenterX: tc.x, CenterY: tc.y}); got != tc.want {
			t.Fatalf("distance from (%g,%g) = %g, want %g", tc.x, tc.y, got, tc.want)
		}
	}
}
