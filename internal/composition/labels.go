package composition

import (
	"github.com/niklas-heer/sceno/internal/geom"
	"github.com/niklas-heer/sceno/internal/measure"
	"github.com/niklas-heer/sceno/internal/model"
)

// LabelContext returns endpoint rects for edge label placement.
func LabelContext(d model.Diagram, e model.Edge) *geom.EdgeLabelContext {
	ctx := &geom.EdgeLabelContext{}
	var from, to bool
	for _, n := range d.Nodes {
		if n.ID == e.From {
			ctx.From = n.Rect
			from = true
		}
		if n.ID == e.To {
			ctx.To = n.Rect
			to = true
		}
		if model.IsContainer(n.Kind) {
			if bounds := measure.ContainerLabelBounds(n); bounds.W > 0 {
				ctx.Avoid = append(ctx.Avoid, geom.EdgeLabelObstacle{ID: n.ID + ":title", Kind: "chrome", Bounds: bounds})
			}
			continue
		}
		if n.ID != e.From && n.ID != e.To {
			ctx.Avoid = append(ctx.Avoid, geom.EdgeLabelObstacle{ID: n.ID, Kind: "node", Bounds: n.Rect})
		}
	}
	if !from || !to {
		return nil
	}
	if bounds, ok := ChromeBounds(d); ok {
		ctx.Avoid = append(ctx.Avoid, geom.EdgeLabelObstacle{ID: "diagram:title", Kind: "chrome", Bounds: bounds})
	}
	return ctx
}
