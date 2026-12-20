package export

import (
	"bytes"
	"fmt"
	"image/png"
	"os"
	"path/filepath"
	"regexp"
	"strings"
	"testing"

	"github.com/niklas-heer/sceno/internal/model"
	"github.com/niklas-heer/sceno/internal/render"

	gofpdf "github.com/go-pdf/fpdf"
)

var mediaBox = regexp.MustCompile(`/MediaBox \[0 0 ([0-9.]+) ([0-9.]+)\]`)

// pdfPageSizes returns every media box (fpdf writes one for the page tree and
// one per page whose size differs from it) and the page count.
func pdfPageSizes(t *testing.T, path string) ([][2]string, int) {
	t.Helper()
	data, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	var sizes [][2]string
	for _, m := range mediaBox.FindAllSubmatch(data, -1) {
		sizes = append(sizes, [2]string{string(m[1]), string(m[2])})
	}
	return sizes, bytes.Count(data, []byte("/Type /Page\n"))
}

// Every format of a slide deck uses the same slide canvas; diagrams without a
// slide aspect keep their content viewport.
func TestSlideFormatsShareSlideCanvas(t *testing.T) {
	slide := model.Diagram{Title: "Slide", Nodes: []model.Node{{ID: "a", Kind: model.ShapeBox, Label: "A", Rect: model.Rect{X: -100, Y: 100, W: 160, H: 80}}}}
	deck := model.Deck{SlideAspect: render.Aspect4x3, Slides: []model.Diagram{slide, slide}}
	dir := t.TempDir()
	opt := Options{Style: StylePolished, Scale: 0.25}
	if _, err := WriteFormatsDeck(deck, filepath.Join(dir, "deck"), []Format{FormatSVG, FormatPNG, FormatPDF, FormatHTML}, opt); err != nil {
		t.Fatal(err)
	}
	sizes, pages := pdfPageSizes(t, filepath.Join(dir, "deck.pdf"))
	if pages != 2 || len(sizes) == 0 {
		t.Fatalf("PDF has %d pages and media boxes %v, want 2 pages", pages, sizes)
	}
	for _, size := range sizes {
		if size != [2]string{"1600.00", "1200.00"} {
			t.Fatalf("slide PDF page %v, want the 1600x1200 slide used by SVG and PNG", size)
		}
	}
	for i := 1; i <= 2; i++ {
		svg, err := os.ReadFile(filepath.Join(dir, fmt.Sprintf("deck-%d.svg", i)))
		if err != nil || !bytes.Contains(svg, []byte(`viewBox="0 0 1600 1200"`)) {
			t.Fatalf("slide %d SVG is not the 4:3 slide canvas: %v", i, err)
		}
		data, err := os.ReadFile(filepath.Join(dir, fmt.Sprintf("deck-%d.png", i)))
		if err != nil {
			t.Fatal(err)
		}
		config, err := png.DecodeConfig(bytes.NewReader(data))
		if err != nil || config.Width != 400 || config.Height != 300 {
			t.Fatalf("slide %d PNG %+v, %v; want 400x300", i, config, err)
		}
	}

	// A single slide renders HTML around the same framed SVG.
	single := model.Deck{SlideAspect: render.Aspect4x3, Slides: []model.Diagram{slide}}
	if _, err := WriteFormatsDeck(single, filepath.Join(dir, "one"), []Format{FormatSVG, FormatHTML, FormatPDF}, opt); err != nil {
		t.Fatal(err)
	}
	svg, _ := os.ReadFile(filepath.Join(dir, "one.svg"))
	html, _ := os.ReadFile(filepath.Join(dir, "one.html"))
	if len(svg) == 0 || !bytes.Contains(html, svg) {
		t.Fatal("single-slide HTML does not embed the slide SVG export")
	}
	if sizes, pages := pdfPageSizes(t, filepath.Join(dir, "one.pdf")); pages != 1 || len(sizes) != 1 || sizes[0] != [2]string{"1600.00", "1200.00"} {
		t.Fatalf("single-slide PDF has %d pages sized %v, want one 1600x1200 page", pages, sizes)
	}

	diagram := slide
	vp := render.ViewportFrom(diagram)
	path := filepath.Join(dir, "diagram.pdf")
	if err := Write(diagram, path, FormatPDF, opt); err != nil {
		t.Fatal(err)
	}
	want := [2]string{fmt.Sprintf("%.2f", vp.Width), fmt.Sprintf("%.2f", vp.Height)}
	if sizes, pages := pdfPageSizes(t, path); pages != 1 || len(sizes) != 1 || sizes[0] != want {
		t.Fatalf("diagram PDF has %d pages sized %v, want one page the size of viewport %v", pages, sizes, want)
	}
}

// PDF connectors use the SVG stroke: width, round caps and joins, dash rhythm
// and rounded corners.
func TestPDFConnectorsMatchSVGStroke(t *testing.T) {
	d := model.Diagram{
		Nodes: []model.Node{
			{ID: "a", Kind: model.ShapeBox, Label: "A", Rect: model.Rect{X: 0, Y: 0, W: 80, H: 40}},
			{ID: "b", Kind: model.ShapeBox, Label: "B", Rect: model.Rect{X: 200, Y: 160, W: 80, H: 40}},
		},
		Routed: []model.RoutedEdge{{Edge: model.Edge{From: "a", To: "b", Dashed: true}, Points: [][]float64{{80, 20}, {140, 20}, {140, 180}, {200, 180}}}},
	}
	vp := render.ViewportFrom(d)
	pdf := gofpdf.NewCustom(&gofpdf.InitType{UnitStr: "pt", Size: gofpdf.SizeType{Wd: vp.Width, Ht: vp.Height}})
	pdf.SetCompression(false)
	pdf.AddPage()
	render.DrawPolishedPDF(pdf, d, vp.MinX, vp.MinY)
	var buf bytes.Buffer
	if err := pdf.Output(&buf); err != nil {
		t.Fatal(err)
	}
	out := buf.String()
	for _, want := range []string{"1.75 w", "1 J", "1 j", "[5.00 4.00] 0.00 d", " c\n"} {
		if !strings.Contains(out, want) {
			t.Fatalf("PDF connector is missing %q", want)
		}
	}
}
