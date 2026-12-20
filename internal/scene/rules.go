package scene

import (
	"fmt"
	"math"
	"strings"

	"github.com/niklas-heer/sceno/internal/collision"
	"github.com/niklas-heer/sceno/internal/diag"
	"github.com/niklas-heer/sceno/internal/geom"
	"github.com/niklas-heer/sceno/internal/layout"
	"github.com/niklas-heer/sceno/internal/measure"
	"github.com/niklas-heer/sceno/internal/model"
)

// VisualRule documents a design principle the engine enforces.
type VisualRule struct {
	ID          string `json:"id"`
	Name        string `json:"name"`
	Source      string `json:"source,omitempty"`
	Description string `json:"description"`
}

// VisualRulesCatalog is the baked-in design knowledge (diagrams + slides).
var VisualRulesCatalog = []VisualRule{
	{ID: "hierarchy", Name: "Visual hierarchy", Source: "NN/g, IxDF", Description: "Titles and focal nodes should dominate; supporting detail recedes via size and spacing."},
	{ID: "whitespace", Name: "Whitespace", Source: "Gestalt proximity", Description: "Reserve at least 36px between subtitle baseline and content; keep side/bottom insets balanced and avoid stranded canvas."},
	{ID: "alignment", Name: "Alignment", Source: "PowerPoint grids", Description: "Same column/row nodes share center lines; icons and labels balance on a 4px interior grid."},
	{ID: "content_grid", Name: "Silhouette-aware content grid", Source: "Sceno geom + measure", Description: "Shape outlines, centered border strokes, and internal seams define writable_bounds; icon and text placement plus effective_font_size consume that same geometry."},
	{ID: "anchor_sides", Name: "Anchor sides", Source: "Sceno geom", Description: "Stacked nodes connect top/bottom; horizontal pipelines use left/right."},
	{ID: "edge_clarity", Name: "Edge clarity", Source: "d2/Mermaid", Description: "Use direct obstacle-free orthogonal routes; reserve 18px of visible shaft around labels and a 27px straight target approach including the arrowhead."},
	{ID: "element_budget", Name: "Element budget", Source: "C4 / architecture", Description: "Prefer ≤15 primary nodes per view; split slides or add lanes for more."},
	{ID: "slide_focus", Name: "One idea per slide", Source: "10/20/30, Visme", Description: "Each slide should communicate one core idea with a clear focal point."},
	{ID: "annotations", Name: "Callouts & notes", Source: "PowerPoint", Description: "Use infobox/note/tip for context without blocking the main flow."},
	{ID: "collision_2d", Name: "2D collision plane", Source: "Sceno stack", Description: "Node plane overlaps are checked on a reduced 2D projection."},
	{ID: "routing_plane", Name: "Routing plane", Source: "Sceno stack", Description: "Edges are validated on the edge plane against node obstacles."},
	{ID: "icons", Name: "Icon clarity", Source: "Sceno render", Description: "Use catalog icons only; iconPos must clear labels; pair icon with shape kind (database→cylinder)."},
}

// Finding is one rule outcome from the stack engine.
type Finding struct {
	SlideIndex int                 `json:"slide_index,omitempty"` // 1-based in merged deck reports
	RuleID     string              `json:"rule_id"`
	Severity   string              `json:"severity"` // error, warning, hint
	Plane      PlaneKind           `json:"plane,omitempty"`
	Projected  bool                `json:"projected_2d,omitempty"`
	Code       string              `json:"code"`
	Message    string              `json:"message"`
	Fix        string              `json:"fix,omitempty"`
	Example    string              `json:"example,omitempty"`
	Items      []string            `json:"items,omitempty"`
	Geometry   *diag.Geometry      `json:"geometry,omitempty"`
	Repairs    []diag.RepairOption `json:"repairs,omitempty"`
}

func (f Finding) ToIssue() diag.Issue {
	return diag.Issue{
		SlideIndex: f.SlideIndex,
		Code:       diag.Code(f.Code),
		Message:    f.Message,
		Fix:        f.Fix,
		Example:    f.Example,
		Nodes:      f.Items,
		Geometry:   f.Geometry,
		Repairs:    f.Repairs,
	}
}

type ruleContext struct {
	d     *model.Diagram
	stack Stack
	scene Report
}

type ruleFunc func(ruleContext) []Finding

var engineRules = []struct {
	id string
	fn ruleFunc
}{
	{"collision_2d", ruleCollisionPlane},
	{"routing_plane", ruleRoutingPlane},
	{"text_fit", ruleTextOverflow},
	{"whitespace", ruleWhitespace},
	{"compact", ruleCompact},
	{"hierarchy", ruleHierarchy},
	{"element_budget", ruleElementBudget},
	{"slide_focus", ruleSlideFocus},
	{"annotations", ruleAnnotations},
	{"alignment", ruleAlignment},
	{"content_grid", ruleContentGrid},
	{"anchor_sides", ruleAnchorSides},
	{"edge_clarity", ruleEdgeClarity},
	{"icons", ruleIcons},
}

func ruleCollisionPlane(ctx ruleContext) []Finding {
	items := ctx.stack.Project(PlaneNode, PlaneAnnotation)
	byID := map[string]model.Node{}
	for _, n := range ctx.d.Nodes {
		byID[n.ID] = n
	}
	var findings []Finding
	for i := 0; i < len(items); i++ {
		for j := i + 1; j < len(items); j++ {
			a, b := items[i], items[j]
			if a.AllowOverlap || b.AllowOverlap {
				continue
			}
			if rectsOverlap(a.Bounds, b.Bounds, 0) {
				ca, cb := byID[a.Ref], byID[b.Ref]
				c := collision.Describe(ca, cb, 0)
				findings = append(findings, Finding{
					RuleID: "collision_2d", Severity: "warning", Plane: PlaneNode, Projected: true,
					Code:     string(diag.CodeOccluded),
					Message:  fmt.Sprintf("plane overlap: %q covers %q on node/annotation plane", a.Ref, b.Ref),
					Fix:      "Apply one candidate repair and re-run advise; use overlap=allow only for intentional composition.",
					Items:    []string{a.Ref, b.Ref},
					Geometry: diag.CollisionGeometry(c),
					Repairs:  diag.CollisionRepairs(c, cb),
				})
			}
		}
	}
	return findings
}

func ruleRoutingPlane(ctx ruleContext) []Finding {
	var out []Finding
	for _, ec := range layout.FindEdgeCollisions(ctx.d) {
		sev := "warning"
		code := diag.CodeEdgeCollision
		if ec.Kind == "node_crossing" {
			sev = "error"
		}
		out = append(out, Finding{
			RuleID: "routing_plane", Severity: sev, Plane: PlaneEdge, Projected: true,
			Code:    string(code),
			Message: layout.FormatEdgeCollision(ec),
			Fix:     "Set fromSide/toSide, increase gap, or reorder layers so the connector routes around obstacles.",
			Example: `edge api -> db fromSide=right toSide=left`,
		})
	}
	return out
}

func ruleTextOverflow(ctx ruleContext) []Finding {
	var out []Finding
	for _, iss := range measure.FindTextOverflow(ctx.d.Nodes) {
		out = append(out, Finding{
			RuleID: "text_fit", Severity: "error", Plane: PlaneLabel,
			Code: string(iss.Code), Message: iss.Message, Fix: iss.Fix, Items: iss.Nodes,
			Geometry: iss.Geometry, Repairs: iss.Repairs,
		})
	}
	return out
}

func ruleCompact(ctx ruleContext) []Finding {
	var out []Finding
	for _, iss := range layout.CompactSuggestion(ctx.d) {
		sev := "hint"
		if iss.Code == diag.CodeEdgeCollision {
			sev = "warning"
		}
		out = append(out, Finding{
			RuleID: "compact", Severity: sev, Plane: PlaneBackground,
			Code: string(iss.Code), Message: iss.Message, Fix: iss.Fix, Example: iss.Example,
		})
	}
	return out
}

func ruleWhitespace(ctx ruleContext) []Finding {
	density := ctx.scene.Aesthetics.Density
	var out []Finding
	if density > 0.82 {
		out = append(out, Finding{
			RuleID: "whitespace", Severity: "warning", Plane: PlaneBackground,
			Code:    string(diag.CodeDenseLayout),
			Message: fmt.Sprintf("layout is crowded (density %.2f) — hard to scan", density),
			Fix:     "Increase gap/padding, split into slides, or group nodes in lanes.",
		})
	}
	if density > 0 && density < 0.06 && len(ctx.d.Nodes) > 3 {
		out = append(out, Finding{
			RuleID: "whitespace", Severity: "hint", Plane: PlaneBackground,
			Code:    string(diag.CodeSparseLayout),
			Message: fmt.Sprintf("layout is very sparse (density %.2f)", density),
			Fix:     "Reduce gap, tighten columns, or use a smaller canvas/slide frame.",
		})
	}
	return out
}

func ruleHierarchy(ctx ruleContext) []Finding {
	n := countPrimaryNodes(ctx.d)
	if n >= 6 && ctx.d.Title == "" {
		return []Finding{{
			RuleID: "hierarchy", Severity: "hint", Plane: PlaneChrome,
			Code:    string(diag.CodeWeakHierarchy),
			Message: fmt.Sprintf("%d nodes without a diagram title — viewers lack a focal anchor", n),
			Fix:     "Add title=\"…\" and optional subtitle=\"…\" on the diagram block.",
			Example: `diagram title="Platform Overview" subtitle="Production path" gap=32 {`,
		}}
	}
	return nil
}

func ruleElementBudget(ctx ruleContext) []Finding {
	n := countPrimaryNodes(ctx.d)
	if n > 15 {
		return []Finding{{
			RuleID: "element_budget", Severity: "warning", Plane: PlaneNode,
			Code:    string(diag.CodeTooManyElements),
			Message: fmt.Sprintf("%d primary nodes — architecture views read best with ≤15 elements", n),
			Fix:     "Split into multiple slides, add lanes to group detail, or extract a focused view.",
			Example: `slide "Overview" { /* ≤8 nodes */ }
slide "Detail" { /* next slice */ }`,
		}}
	}
	return nil
}

func ruleSlideFocus(ctx ruleContext) []Finding {
	if ctx.d.SlideAspect == "" {
		return nil
	}
	n := countPrimaryNodes(ctx.d)
	if n > 9 {
		return []Finding{{
			RuleID: "slide_focus", Severity: "warning", Plane: PlaneChrome,
			Code:    string(diag.CodeSlideCrowded),
			Message: fmt.Sprintf("slide has %d nodes — one idea per slide works best with ≤9 shapes", n),
			Fix:     "Move supporting detail to another slide or use infobox for a single callout.",
		}}
	}
	return nil
}

func ruleAnnotations(ctx ruleContext) []Finding {
	var ann, flow int
	for _, n := range ctx.d.Nodes {
		switch model.NormalizeShape(n.Kind) {
		case model.ShapeInfobox, model.ShapeNote, model.ShapeTextbox:
			ann++
		case model.ShapeLane, model.ShapeFrame:
		default:
			flow++
		}
	}
	var out []Finding
	if flow >= 8 && ann == 0 {
		out = append(out, Finding{
			RuleID: "annotations", Severity: "hint", Plane: PlaneAnnotation,
			Code:    string(diag.CodeSuggestAnnotation),
			Message: "complex diagram has no infobox/note — consider a callout for context",
			Fix:     "Add shape infobox key \"Note\" icon=info subtitle=\"…\" at=col,row or shape tip …",
			Example: `shape infobox legend "Legend" icon=info accent="#3b82f6" at=0,2`,
		})
	}
	for _, it := range ctx.stack.Planes[PlaneAnnotation.String()] {
		if blocksMainFlow(ctx, it) {
			out = append(out, Finding{
				RuleID: "annotations", Severity: "warning", Plane: PlaneAnnotation, Projected: true,
				Code:    string(diag.CodeAnnotationBlocks),
				Message: fmt.Sprintf("annotation %q sits on the main left→right flow", it.Ref),
				Fix:     "Move infobox/note to top or bottom row (at=col,lastRow) or a margin column.",
				Items:   []string{it.Ref},
			})
		}
	}
	return out
}

func ruleContentGrid(ctx ruleContext) []Finding {
	var out []Finding
	for _, n := range ctx.d.Nodes {
		if model.IsContainer(n.Kind) || n.Label == "" {
			continue
		}
		cl := measure.LayoutFor(n)
		slackW := n.Rect.W - cl.MinW
		slackH := n.Rect.H - cl.MinH
		if slackW >= 0 && slackH >= 0 && (slackW > 48 || slackH > 40) {
			out = append(out, Finding{
				RuleID: "content_grid", Severity: "hint", Plane: PlaneLabel,
				Code:    string(diag.CodeSparseLayout),
				Message: fmt.Sprintf("node %q has %.0f×%.0fpx unused interior — tight grid fits %.0f×%.0fpx", n.ID, slackW, slackH, cl.MinW, cl.MinH),
				Fix:     "Remove fixed w/h or shorten labels so auto sizing packs content on the 4px grid.",
				Items:   []string{n.ID},
			})
		}
	}
	return out
}

func ruleAnchorSides(ctx ruleContext) []Finding {
	var out []Finding
	for _, re := range ctx.d.Routed {
		out = append(out, checkEdgeAnchorSides(ctx.d, re)...)
	}
	return out
}

func ruleAlignment(ctx ruleContext) []Finding {
	var out []Finding
	for _, a := range ctx.scene.Alignment {
		out = append(out, Finding{
			RuleID: "alignment", Severity: "warning", Plane: PlaneNode,
			Code:    string(diag.CodeMisaligned),
			Message: a.Message,
			Fix:     "Use consistent at=col,row within columns; single-row pipelines center automatically.",
			Items:   a.Nodes,
		})
	}
	return out
}

func ruleEdgeClarity(ctx ruleContext) []Finding {
	var out []Finding
	for _, ev := range ctx.scene.EdgeVis {
		if ev.Visible >= 0.82 {
			continue
		}
		out = append(out, Finding{
			RuleID: "edge_clarity", Severity: "warning", Plane: PlaneEdge,
			Code:    string(diag.CodeEdgeHidden),
			Message: fmt.Sprintf("edge %s→%s is ~%.0f%% visible", ev.From, ev.To, ev.Visible*100),
			Fix:     "Set fromSide/toSide, increase gap, or reroute around obstacles.",
			Items:   []string{ev.From, ev.To},
		})
	}
	for _, re := range ctx.d.Routed {
		label := strings.TrimSpace(re.Edge.Label)
		if label == "" {
			continue
		}
		if hit, nodeID := edgeLabelHitsNode(ctx.d, re, label); hit {
			out = append(out, Finding{
				RuleID: "edge_clarity", Severity: "warning", Plane: PlaneEdge,
				Code:    string(diag.CodeEdgeCollision),
				Message: fmt.Sprintf("edge label %q on %s→%s overlaps node %q", label, re.Edge.From, re.Edge.To, nodeID),
				Fix:     "Increase gap, shorten the label, or move nodes so the label sits on a clear connector segment.",
				Items:   []string{re.Edge.From, re.Edge.To, nodeID},
			})
		}
	}
	labels := collectEdgeLabelBounds(ctx.d)
	for i := 0; i < len(labels); i++ {
		for j := i + 1; j < len(labels); j++ {
			a, b := labels[i], labels[j]
			overlap, ok := rectIntersection(a.bounds, b.bounds)
			if !ok {
				continue
			}
			out = append(out, Finding{
				RuleID: "edge_clarity", Severity: "warning", Plane: PlaneLabel, Projected: true,
				Code:    string(diag.CodeEdgeLabelOverlap),
				Message: fmt.Sprintf("edge labels %q on %s and %q on %s overlap by %.0f×%.0fpx", a.label, a.key, b.label, b.key, overlap.W, overlap.H),
				Fix:     "Route one edge with different fromSide/toSide anchors, increase gap, or shorten/remove one label, then re-run advise.",
				Items:   []string{a.key, b.key},
				Geometry: &diag.Geometry{
					Bounds:  map[string]model.Rect{a.key + ":label": a.bounds, b.key + ":label": b.bounds},
					Overlap: overlap,
				},
			})
		}
	}
	out = append(out, edgeRenderFindings(ctx.d)...)
	return out
}

type edgeLabelBound struct {
	key    string
	label  string
	bounds model.Rect
}

func collectEdgeLabelBounds(d *model.Diagram) []edgeLabelBound {
	var out []edgeLabelBound
	for _, re := range d.Routed {
		label := strings.TrimSpace(re.Edge.Label)
		gpts := geom.SimplifyPath(geom.SlicesToPath(re.Points))
		if label == "" || len(gpts) < 2 {
			continue
		}
		layout := geom.LayoutEdgeLabel(gpts, label, edgeLabelContext(d, re.Edge))
		if layout.BoxW <= 0 || layout.BoxH <= 0 {
			continue
		}
		x, y, w, h := layout.LabelRect()
		out = append(out, edgeLabelBound{
			key: re.Edge.From + "→" + re.Edge.To, label: label,
			bounds: model.Rect{X: x, Y: y, W: w, H: h},
		})
	}
	return out
}

func rectIntersection(a, b model.Rect) (model.Rect, bool) {
	x1, y1 := math.Max(a.X, b.X), math.Max(a.Y, b.Y)
	x2, y2 := math.Min(a.Right(), b.Right()), math.Min(a.Bottom(), b.Bottom())
	if x2 <= x1 || y2 <= y1 {
		return model.Rect{}, false
	}
	return model.Rect{X: x1, Y: y1, W: x2 - x1, H: y2 - y1}, true
}

func edgeLabelHitsNode(d *model.Diagram, re model.RoutedEdge, label string) (bool, string) {
	gpts := geom.SimplifyPath(geom.SlicesToPath(re.Points))
	if len(gpts) < 2 {
		return false, ""
	}
	lctx := edgeLabelContext(d, re.Edge)
	layout := geom.LayoutEdgeLabel(gpts, label, lctx)
	lx, ly, lw, lh := layout.LabelRect()
	lb := model.Rect{X: lx, Y: ly, W: lw, H: lh}
	margin := geom.EdgeLabelObstacleClearance
	for _, n := range d.Nodes {
		if model.IsContainer(n.Kind) {
			continue
		}
		if rectsOverlap(lb, n.Rect, margin) {
			return true, n.ID
		}
	}
	return false, ""
}

func countPrimaryNodes(d *model.Diagram) int {
	n := 0
	for _, node := range d.Nodes {
		k := model.NormalizeShape(node.Kind)
		if model.IsContainer(k) || k == model.ShapeInfobox || k == model.ShapeNote || k == model.ShapeTextbox {
			continue
		}
		n++
	}
	return n
}

func blocksMainFlow(ctx ruleContext, ann StackItem) bool {
	if ctx.stack.Canvas.W < 1 {
		return false
	}
	cx := ann.Bounds.CX()
	midL := ctx.stack.Canvas.X + ctx.stack.Canvas.W*0.25
	midR := ctx.stack.Canvas.X + ctx.stack.Canvas.W*0.75
	if cx < midL || cx > midR {
		return false
	}
	for _, re := range ctx.d.Routed {
		pts := pathToGeom(re.Points)
		for i := 1; i < len(pts); i++ {
			// Only the segment attached to this annotation is expected to
			// touch it. A later crossing still obstructs the flow.
			if (i == 1 && re.Edge.From == ann.Ref) || (i == len(pts)-1 && re.Edge.To == ann.Ref) {
				continue
			}
			if math.Abs(pts[i-1].Y-pts[i].Y) < 2 && math.Abs(pts[i-1].Y-ann.Bounds.CY()) < ctx.d.Gap {
				if geom.SegmentHitsRect(pts[i-1], pts[i], ann.Bounds, ctx.d.Gap*0.2) {
					return true
				}
			}
		}
	}
	return false
}

func rectsOverlap(a, b model.Rect, gap float64) bool {
	return a.Right()+gap > b.X && b.Right()+gap > a.X &&
		a.Bottom()+gap > b.Y && b.Bottom()+gap > a.Y
}
