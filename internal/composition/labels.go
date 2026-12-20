package composition

import (
	"github.com/niklas-heer/sceno/internal/geom"
	"github.com/niklas-heer/sceno/internal/measure"
	"github.com/niklas-heer/sceno/internal/model"
)

// LabelContext returns endpoint rects for edge label placement.
func LabelContext(d model.Diagram, e model.Edge) *geom.EdgeLabelContext {
	if e.Label == "" {
		return nil
	}
	ctx := &geom.EdgeLabelContext{Placed: e.LabelLayout}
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
		if ctx.Placed != nil {
			if from && to {
				return ctx
			}
			continue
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

// PlaceLabels runs once after routing. Reserve earlier labels in source order.
// If no clear alternative exists, keep the original position so the engine
// can report the real collision instead of moving a label onto a shape.
func PlaceLabels(d *model.Diagram) {
	var reserved []geom.EdgeLabelObstacle
	for i := range d.Routed {
		re := &d.Routed[i]
		re.Edge.LabelLayout = nil
		if re.Edge.Label == "" {
			continue
		}
		ctx := LabelContext(*d, re.Edge)
		if ctx == nil {
			continue
		}
		pts := geom.SimplifyPath(geom.SlicesToPath(re.Points))
		original := geom.LayoutEdgeLabel(pts, re.Edge.Label, ctx)
		if original.BoxW == 0 {
			continue
		}
		bounds := geom.LabelBoxRect(original.CenterX, original.CenterY, original.BoxW, original.BoxH)
		for _, other := range reserved {
			if !geom.LabelRectTooClose(bounds, other.Bounds, geom.EdgeLabelObstacleClearance) {
				continue
			}
			ctx.Avoid = append(ctx.Avoid, reserved...)
			if alt := geom.LayoutEdgeLabel(pts, re.Edge.Label, ctx); len(alt.BlockedBy) == 0 {
				original = alt
				bounds = geom.LabelBoxRect(alt.CenterX, alt.CenterY, alt.BoxW, alt.BoxH)
			}
			break
		}
		re.Edge.LabelLayout = &original
		reserved = append(reserved, geom.EdgeLabelObstacle{ID: re.Key, Kind: "label", Bounds: bounds})
	}
}
