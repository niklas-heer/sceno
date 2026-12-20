package layout

import (
	"github.com/niklas-heer/sceno/internal/geom"
	"github.com/niklas-heer/sceno/internal/model"
	"testing"
)

func TestCrossingOnFinalSegment(t *testing.T) {
	for _, path := range [][][]float64{{{140, 130}, {400, 130}}, {{140, 40}, {140, 130}, {400, 130}}} {
		d := &model.Diagram{
			Nodes:  []model.Node{{ID: "b", Kind: model.ShapeBox, Rect: model.Rect{X: 220, Y: 100, W: 100, H: 60}}},
			Routed: []model.RoutedEdge{{Key: "ac", Edge: model.Edge{From: "a", To: "c"}, Points: path}},
		}
		hits := FindEdgeCollisions(d)
		if len(hits) != 1 || hits[0].Kind != "node_crossing" || hits[0].With != "b" || !pathHitsNodes(geom.SlicesToPath(path), d.Nodes, "a", "c", 0) {
			t.Fatalf("route %v missed obstacle: %+v", path, hits)
		}
	}
}
