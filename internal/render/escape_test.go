package render

import (
	"encoding/xml"
	"io"
	"strings"
	"testing"

	"github.com/niklas-heer/sceno/internal/model"
)

// Parsing rejects these values; renderers must still stay inert when a model
// is built directly.
func TestRenderersEscapeHostileValues(t *testing.T) {
	const evil = `"'/></style><script>alert(1)</script><x a="`
	var nodes []model.Node
	for i, kind := range []model.ShapeKind{
		model.ShapeBox, model.ShapeEllipse, model.ShapeDiamond, model.ShapeHexagon, model.ShapeCylinder,
		model.ShapeCloud, model.ShapeDocument, model.ShapePill, model.ShapeTextbox, model.ShapeNote,
		model.ShapeInfobox, model.ShapeLane, model.ShapeFrame, model.ShapeActor, model.ShapeCode,
	} {
		n := model.Node{ID: string(kind), Kind: kind, Label: evil, Subtitle: evil, Fill: evil, Stroke: evil,
			Accent: evil, Rect: model.Rect{X: float64(i) * 200, Y: 100, W: 160, H: 120}}
		nodes = append(nodes, n)
	}
	actor := nodes[13]
	actor.Icon, actor.Rect.Y = "server", 400
	nodes = append(nodes, actor)
	edge := model.Edge{From: "box", To: "ellipse", Label: evil, Color: evil}
	d := model.Diagram{
		Title: evil, Subtitle: evil, Nodes: nodes,
		Theme:  model.ThemeConfig{Vars: map[string]string{"background": evil, "card": evil, "accent": evil}},
		Routed: []model.RoutedEdge{{Edge: edge, Points: [][]float64{{160, 160}, {200, 160}}}},
		Edges:  []model.Edge{edge},
	}
	for name, out := range map[string]string{
		"polished": PolishedSVG(d),
		"slide":    PolishedSVGSlide(d),
		"sketch":   SVG(d),
		"html":     HTML(d),
		"slides":   SlidesHTML(model.Deck{Title: evil, Theme: d.Theme, Slides: []model.Diagram{d}}),
	} {
		if strings.Contains(out, "<script>alert") || strings.Contains(out, `"'/>`) {
			t.Errorf("%s: unescaped value in output", name)
		}
		if strings.HasPrefix(out, "<svg") {
			decoder := xml.NewDecoder(strings.NewReader(out))
			for {
				if _, err := decoder.Token(); err == io.EOF {
					break
				} else if err != nil {
					t.Errorf("%s: malformed XML: %v", name, err)
					break
				}
			}
		}
	}
}
