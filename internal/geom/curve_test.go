package geom

import (
	"math"
	"testing"
	"time"

	"github.com/niklas-heer/sceno/internal/model"
)

func TestSmoothPathPreservesEndpoints(t *testing.T) {
	pts := []Point{{0, 0}, {50, 0}, {50, 80}, {120, 80}}
	out := SmoothPath(pts, 6)
	if len(out) < 4 {
		t.Fatalf("expected smooth path, got %d points", len(out))
	}
	if out[0] != pts[0] || out[len(out)-1] != pts[len(pts)-1] {
		t.Fatalf("endpoints changed: %v -> %v", pts[0], out[0])
	}
	for _, p := range out[:7] {
		if math.Abs(p.Y) > 0.01 {
			t.Fatalf("source approach bent at %+v", p)
		}
	}
	for _, p := range out[len(out)-7:] {
		if math.Abs(p.Y-80) > 0.01 {
			t.Fatalf("target approach bent at %+v", p)
		}
	}
}

func TestPathVisibleFraction(t *testing.T) {
	pts := []Point{{0, 50}, {200, 50}}
	nodes := []model.Node{
		{ID: "a", Rect: model.Rect{X: 0, Y: 0, W: 40, H: 100}},
		{ID: "b", Rect: model.Rect{X: 180, Y: 0, W: 40, H: 100}},
		{ID: "block", Rect: model.Rect{X: 80, Y: 20, W: 40, H: 60}},
	}
	frac := PathVisibleFraction(pts, "a", "b", nodes, 4)
	if frac >= 1 {
		t.Fatalf("expected partial visibility, got %v", frac)
	}
	if frac <= 0 {
		t.Fatalf("expected some visibility, got %v", frac)
	}
}

func TestPathVisibleFractionMeasuresHiddenLengthExactly(t *testing.T) {
	pts := []Point{{0, 50}, {200, 50}, {200, 250}}
	nodes := []model.Node{
		{ID: "a", Rect: model.Rect{X: -40, Y: 0, W: 40, H: 100}},
		{ID: "b", Rect: model.Rect{X: 180, Y: 250, W: 40, H: 100}},
		// Pad 0 keeps the obstacle exact: 40px of the first leg is covered.
		{ID: "block", Rect: model.Rect{X: 80, Y: 20, W: 40, H: 60}},
		// Overlapping obstacles must not double count: 60px of the second leg.
		{ID: "c1", Rect: model.Rect{X: 190, Y: 100, W: 20, H: 40}},
		{ID: "c2", Rect: model.Rect{X: 190, Y: 120, W: 20, H: 40}},
		// Containers never hide connectors.
		{ID: "lane", Kind: model.ShapeLane, Rect: model.Rect{X: -100, Y: -100, W: 500, H: 500}},
	}
	got := PathVisibleFraction(pts, "a", "b", nodes, 0)
	want := 1 - 100.0/400.0
	if math.Abs(got-want) > 1e-9 {
		t.Fatalf("visible fraction = %v, want %v", got, want)
	}
}

func TestPathVisibleFractionCostIsIndependentOfSegmentLength(t *testing.T) {
	const huge = 1e10
	pts := []Point{{0, 0}, {0, huge}}
	nodes := []model.Node{{ID: "mid", Rect: model.Rect{X: -10, Y: huge / 2, W: 20, H: 1000}}}
	// Sampling every 10px would need a billion probes here (tens of seconds).
	start := time.Now()
	frac := PathVisibleFraction(pts, "a", "b", nodes, 0)
	if elapsed := time.Since(start); elapsed > 100*time.Millisecond {
		t.Fatalf("PathVisibleFraction took %v for one long segment; want length-independent cost", elapsed)
	}
	if math.Abs(frac-(1-1000/huge)) > 1e-12 {
		t.Fatalf("visible fraction = %v", frac)
	}
}

func TestPathDSmoothNonEmpty(t *testing.T) {
	d := PathDSmooth([]Point{{0, 0}, {40, 10}, {80, 0}, {120, 30}})
	if d == "" || !contains(d, "Q") {
		t.Fatalf("expected quadratic path, got %q", d)
	}
}

func contains(s, sub string) bool {
	return len(s) >= len(sub) && (s == sub || len(sub) == 0 || indexOf(s, sub) >= 0)
}

func indexOf(s, sub string) int {
	for i := 0; i+len(sub) <= len(s); i++ {
		if s[i:i+len(sub)] == sub {
			return i
		}
	}
	return -1
}

func TestRectOverlapArea(t *testing.T) {
	a := model.Rect{X: 0, Y: 0, W: 100, H: 100}
	b := model.Rect{X: 50, Y: 50, W: 100, H: 100}
	area := RectOverlapArea(a, b)
	if math.Abs(area-2500) > 1 {
		t.Fatalf("overlap area = %v, want 2500", area)
	}
}
