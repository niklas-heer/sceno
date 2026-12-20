package render

import (
	"strings"
	"testing"

	"github.com/niklas-heer/sceno/internal/model"
)

func TestHTMLUsesSlideCanvasForSlides(t *testing.T) {
	d := model.Diagram{Title: "Slide", SlideAspect: Aspect16x9, Nodes: []model.Node{{ID: "a", Kind: model.ShapeBox, Label: "A", Rect: model.Rect{X: 40, Y: 100, W: 200, H: 90}}}}
	if html := HTML(d); !strings.Contains(html, PolishedSVGSlide(d)) {
		t.Fatal("slide HTML does not embed the framed slide SVG used by SVG, PNG and PDF")
	}
	d.SlideAspect = ""
	if html := HTML(d); !strings.Contains(html, PolishedSVG(d)) {
		t.Fatal("diagram HTML does not embed the diagram SVG")
	}
}
