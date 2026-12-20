package composition

import (
	"testing"

	"github.com/niklas-heer/sceno/internal/geom"
	"github.com/niklas-heer/sceno/internal/model"
)

func TestPlaceLabelsSharesClearPositionsAndRecomputesAfterRouting(t *testing.T) {
	d := model.Diagram{Nodes: []model.Node{
		{ID: "a", Rect: model.Rect{W: 80, H: 40}},
		{ID: "b", Rect: model.Rect{X: 400, W: 80, H: 40}},
	}, Routed: []model.RoutedEdge{
		{Key: "first", Edge: model.Edge{From: "a", To: "b", Label: "request"}, Points: [][]float64{{80, 20}, {400, 20}}},
		{Key: "second", Edge: model.Edge{From: "b", To: "a", Label: "retry"}, Points: [][]float64{{400, 20}, {80, 20}}},
	}}
	PlaceLabels(&d)
	boxes := []model.Rect{}
	for _, re := range d.Routed {
		ctx := LabelContext(d, re.Edge)
		if ctx.Placed == nil || len(ctx.Placed.BlockedBy) != 0 {
			t.Fatal("missing shared label geometry")
		}
		l := geom.LayoutEdgeLabel(geom.SlicesToPath(re.Points), re.Edge.Label, ctx)
		boxes = append(boxes, geom.LabelBoxRect(l.CenterX, l.CenterY, l.BoxW, l.BoxH))
	}
	if boxes[0].CX() != 240 || boxes[1].CY() != 20 || geom.LabelRectTooClose(boxes[0], boxes[1], geom.EdgeLabelObstacleClearance) {
		t.Fatalf("labels should slide apart on the shaft: %+v", boxes)
	}
	d.Routed = d.Routed[1:]
	PlaceLabels(&d)
	if x := d.Routed[0].Edge.LabelLayout.CenterX; x != 240 {
		t.Fatalf("label retained stale position %v", x)
	}
}
