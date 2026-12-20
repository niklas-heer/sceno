package scene

import (
	"testing"

	"github.com/niklas-heer/sceno/internal/model"
)

func TestAnalyzePaintOrder(t *testing.T) {
	d := &model.Diagram{
		Style: model.StyleSketch,
		Nodes: []model.Node{
			{ID: "lane", Kind: model.ShapeLane, Rect: model.Rect{X: 0, Y: 0, W: 400, H: 300}},
			{ID: "a", Rect: model.Rect{X: 20, Y: 40, W: 80, H: 50}},
			{ID: "b", Rect: model.Rect{X: 200, Y: 40, W: 80, H: 50}},
		},
		Routed: []model.RoutedEdge{
			{Key: "a-b-0", Edge: model.Edge{From: "a", To: "b"}, Points: [][]float64{{20, 65}, {100, 65}, {200, 65}}},
		},
		Gap: 32,
	}
	r := Analyze(d)
	if len(r.PaintOrder) < 3 {
		t.Fatalf("paint order: %+v", r.PaintOrder)
	}
	if r.PaintOrder[0].Kind != "lane" {
		t.Fatalf("lane should paint first: %+v", r.PaintOrder[0])
	}
	foundEdge, foundNode := false, false
	for _, p := range r.PaintOrder {
		if p.Kind == "edge" {
			foundEdge = true
		}
		if p.Kind == "node" {
			foundNode = true
		}
	}
	if !foundEdge || !foundNode {
		t.Fatalf("expected edge and node layers: %+v", r.PaintOrder)
	}
	if r.Style != "sketch" {
		t.Fatalf("style = %q", r.Style)
	}
}

func TestNarrativeSummary(t *testing.T) {
	r := Report{Style: "polished", Aesthetics: AestheticScore{Overall: 88}}
	s := NarrativeSummary(r)
	if s == "" {
		t.Fatal("empty summary")
	}
}

func TestContainerContainmentIsNotOcclusion(t *testing.T) {
	d := &model.Diagram{Nodes: []model.Node{
		{ID: "frame", Kind: model.ShapeFrame, Rect: model.Rect{W: 300, H: 200}},
		{ID: "child", Kind: model.ShapeBox, Parent: "frame", Rect: model.Rect{X: 40, Y: 50, W: 80, H: 40}},
	}}
	if got := Analyze(d).Occlusions; len(got) != 0 {
		t.Fatalf("legitimate containment reported as occlusion: %+v", got)
	}
}

func TestColumnSpacingUsesGridColumnsAndSkipsIntentionalOverlap(t *testing.T) {
	d := &model.Diagram{Gap: 40, Nodes: []model.Node{
		{ID: "a", Column: 0, Layer: 5, Rect: model.Rect{W: 80, H: 60}},
		{ID: "b", Column: 1, Rect: model.Rect{X: 100, W: 80, H: 60}},
		{ID: "c", Column: 2, Rect: model.Rect{X: 190, W: 80, H: 60}},
	}}
	r := Analyze(d)
	if r.Aesthetics.GroupSpacing != 0.5 || r.Groups[0].Label != "column 0" {
		t.Fatalf("expected one of two gaps to meet clearance, got %+v, %+v", r.Aesthetics, r.Groups)
	}
	d.Nodes[2].AllowOverlap = true
	if got := Analyze(d).Aesthetics.GroupSpacing; got != 1 {
		t.Errorf("exempt node reduced spacing to %v", got)
	}
}
