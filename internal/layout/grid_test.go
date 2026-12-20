package layout

import (
	"testing"

	"github.com/niklas-heer/sceno/internal/model"
)

func TestGridRespectsAtZeroColumn(t *testing.T) {
	d := model.Diagram{
		Gap: 32,
		Nodes: []model.Node{
			{ID: "a", Rect: model.Rect{W: 80, H: 40}, AtSet: true, Layer: 0, Row: 0},
			{ID: "b", Rect: model.Rect{W: 80, H: 40}, AtSet: true, Layer: 0, Row: 1},
		},
		Edges: []model.Edge{{From: "a", To: "b"}},
	}
	Grid(&d, 32)
	if d.Nodes[0].Column != 0 || d.Nodes[1].Column != 0 {
		t.Fatalf("expected both in column 0, got %d and %d", d.Nodes[0].Column, d.Nodes[1].Column)
	}
	if d.Nodes[1].Rect.Y <= d.Nodes[0].Rect.Bottom() {
		t.Fatalf("row 1 should sit below row 0")
	}
}

func TestGridReservesBreathingRoomAroundEdgeLabels(t *testing.T) {
	d := model.Diagram{Gap: 24, Nodes: []model.Node{
		{ID: "a", Rect: model.Rect{W: 80, H: 44}, AtSet: true, Layer: 0, Row: 0},
		{ID: "b", Rect: model.Rect{W: 80, H: 44}, AtSet: true, Layer: 1, Row: 0},
		{ID: "c", Rect: model.Rect{W: 80, H: 44}, AtSet: true, Layer: 0, Row: 1},
	}, Edges: []model.Edge{
		{From: "a", To: "b", Label: "long operation"},
		{From: "a", To: "c", Label: "events"},
	}}
	Grid(&d, d.Gap)
	byID := map[string]model.Node{}
	for _, n := range d.Nodes {
		byID[n.ID] = n
	}
	if horizontal := byID["b"].Rect.X - byID["a"].Rect.Right(); horizontal < 105 {
		t.Fatalf("horizontal labeled gap = %.0f, want at least 105", horizontal)
	}
	if vertical := byID["c"].Rect.Y - byID["a"].Rect.Bottom(); vertical < 65 {
		t.Fatalf("vertical labeled gap = %.0f, want at least 65", vertical)
	}
}

func TestGridLabeledEdgesIgnoreFittedContainers(t *testing.T) {
	for _, reverse := range []bool{false, true} {
		for _, row := range []int{0, 7} {
			d := model.Diagram{Nodes: []model.Node{
				{ID: "group", Kind: model.ShapeFrame, Row: row, Rect: model.Rect{W: 180, H: 120}},
				{ID: "child", Parent: "group", AtSet: true, Rect: model.Rect{W: 80, H: 40}},
			}}
			from, to := "group", "child"
			if reverse {
				from, to = to, from
			}
			d.Edges = []model.Edge{{From: from, To: to, Label: "a labeled container relationship"}}
			Grid(&d, 24)
			if d.Nodes[0].Column != -1 || d.Nodes[1].Column != 0 {
				t.Fatalf("fitted container must stay outside the grid: %+v", d.Nodes)
			}
			if got := d.Nodes[1].Rect; got.X != 24 || got.Y != 24 {
				t.Fatalf("container label must not change child grid spacing: %+v", got)
			}
		}
	}
}

func TestGridLabeledEdgeBetweenFittedContainers(t *testing.T) {
	d := model.Diagram{Nodes: []model.Node{
		{ID: "group1", Kind: model.ShapeFrame, Row: 7},
		{ID: "group2", Kind: model.ShapeFrame, Row: 8},
		{ID: "child1", Parent: "group1", AtSet: true, Rect: model.Rect{W: 80, H: 40}},
		{ID: "child2", Parent: "group2", AtSet: true, Layer: 1, Rect: model.Rect{W: 80, H: 40}},
	}, Edges: []model.Edge{{From: "group1", To: "group2", Label: "group flow"}}}
	Grid(&d, 24)
	if gap := d.Nodes[3].Rect.X - d.Nodes[2].Rect.Right(); gap != 48 {
		t.Fatalf("fitted-container relationship changed grid gap: %v", gap)
	}
}

func TestRelativeGridReservesOccupiedSlots(t *testing.T) {
	d := model.Diagram{Nodes: []model.Node{
		{ID: "start", AtSet: true},
		{ID: "reserved", AtSet: true, Layer: 1},
		{ID: "note", Relative: &model.RelativePlacement{Direction: "near", Target: "start"}},
		{ID: "first", Relative: &model.RelativePlacement{Direction: "rightOf", Target: "start"}},
		{ID: "second", Relative: &model.RelativePlacement{Direction: "rightOf", Target: "start"}},
		{ID: "under", Relative: &model.RelativePlacement{Direction: "below", Target: "reserved"}},
	}}
	if err := Grid(&d, 32); err != nil {
		t.Fatal(err)
	}
	want := []gridSlot{{0, 0}, {1, 0}, {0, 1}, {2, 0}, {3, 0}, {1, 1}}
	for i, n := range d.Nodes {
		if got := (gridSlot{n.Column, n.Row}); got != want[i] {
			t.Errorf("%s landed at %v, want %v", n.ID, got, want[i])
		}
	}
}

func TestRelativeGridRespectsCoordinateLimit(t *testing.T) {
	d := model.Diagram{Nodes: []model.Node{
		{ID: "start", AtSet: true, Layer: model.MaxGridCoordinate},
		{ID: "note", Relative: &model.RelativePlacement{Direction: "rightOf", Target: "start"}},
	}}
	if err := Grid(&d, 32); err == nil {
		t.Fatal("accepted column past limit")
	}
	d.Nodes[1].Relative.Direction = "near"
	if err := Grid(&d, 32); err != nil || d.Nodes[1].Row != 1 {
		t.Fatalf("near should choose the free row below, got %+v, %v", d.Nodes[1], err)
	}
}

func TestNearUsesAllFourSlotsBeforeExpanding(t *testing.T) {
	d := model.Diagram{Nodes: []model.Node{{ID: "hub"}}}
	for _, id := range []string{"a", "b", "c", "d", "e"} {
		d.Nodes = append(d.Nodes, model.Node{ID: id, Relative: &model.RelativePlacement{Direction: "near", Target: "hub"}})
	}
	if err := Grid(&d, 32); err != nil {
		t.Fatal(err)
	}
	want := []gridSlot{{1, 1}, {2, 1}, {1, 2}, {0, 1}, {1, 0}, {3, 1}}
	for i, n := range d.Nodes {
		if got := (gridSlot{n.Column, n.Row}); got != want[i] {
			t.Errorf("%s at %v, want %v", n.ID, got, want[i])
		}
	}
}
