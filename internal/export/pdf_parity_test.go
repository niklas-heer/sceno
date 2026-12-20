package export

import (
	"bytes"
	"fmt"
	"math"
	"os"
	"path/filepath"
	"regexp"
	"strconv"
	"strings"
	"testing"

	"github.com/niklas-heer/sceno/internal/geom"
	"github.com/niklas-heer/sceno/internal/model"
	"github.com/niklas-heer/sceno/internal/pipeline"
	"github.com/niklas-heer/sceno/internal/render"
	"github.com/niklas-heer/sceno/internal/spec"

	gofpdf "github.com/go-pdf/fpdf"
)

const pdfParityKDL = `diagram {
  shape frame f "Frame" at=0,0
  shape box a "A" fill="rebeccapurple" at=0,0 parent=f
  shape box b "B" fill="rgba(255,0,0,0.5)" at=1,1 parent=f
  edge a -> b "calls"
}`

func buildPDFParityDiagram(t *testing.T, src string) model.Diagram {
	t.Helper()
	s, err := spec.LoadKDL([]byte(src))
	if err != nil {
		t.Fatal(err)
	}
	result, err := pipeline.BuildAndEvaluate(s, pipeline.DefaultOptions())
	if err != nil {
		t.Fatal(err)
	}
	return result.Deck.Slides[0]
}

// renderPDF returns the uncompressed document and its first content stream.
func renderPDF(t *testing.T, w, h float64, draw func(*gofpdf.Fpdf)) (doc, content string) {
	t.Helper()
	pdf := gofpdf.NewCustom(&gofpdf.InitType{UnitStr: "pt", Size: gofpdf.SizeType{Wd: w, Ht: h}})
	pdf.SetCompression(false)
	pdf.SetMargins(0, 0, 0)
	pdf.AddPage()
	draw(pdf)
	var buf bytes.Buffer
	if err := pdf.Output(&buf); err != nil {
		t.Fatal(err)
	}
	doc = buf.String()
	start := strings.Index(doc, "stream\n")
	end := strings.Index(doc, "endstream")
	if start < 0 || end < start {
		t.Fatal("no content stream")
	}
	return doc, doc[start:end]
}

func TestPDFPaintMatchesSVG(t *testing.T) {
	d := buildPDFParityDiagram(t, pdfParityKDL)
	vp := render.ViewportFrom(d)
	doc, content := renderPDF(t, vp.Width, vp.Height, func(pdf *gofpdf.Fpdf) {
		render.DrawPolishedPDF(pdf, d, vp.MinX, vp.MinY)
	})

	t.Run("connector width and rounded corner", func(t *testing.T) {
		i := strings.Index(content, "1.75 w\n")
		if i < 0 {
			t.Fatal("connector is not stroked at the SVG edge width 1.75")
		}
		path := content[i : i+strings.Index(content[i:], "\nS\n")]
		if !regexp.MustCompile(`(?m) c$`).MatchString(path) {
			t.Fatalf("bent connector has no rounded corner curve:\n%s", path)
		}
	})

	t.Run("edge label pill and font size", func(t *testing.T) {
		re := d.Routed[0]
		layout := geom.LayoutEdgeLabel(geom.SimplifyPath(geom.SlicesToPath(re.Points)), re.Edge.Label, render.LabelContext(d, re.Edge))
		bx, by, _, _ := layout.LabelRect()
		// fpdf starts a rounded rectangle at the top edge, one radius in.
		pill := fmt.Sprintf("%.5f %.5f m", bx-vp.MinX+4, vp.Height-(by-vp.MinY))
		pillAt := strings.Index(content, pill)
		// fpdf writes UTF-8 fonts' text as UTF-16BE.
		text := "(\x00c\x00a\x00l\x00l\x00s) Tj"
		textAt := strings.Index(content, text)
		if pillAt < 0 || textAt < 0 || pillAt > textAt {
			t.Fatalf("label pill %q is not drawn before the label text (%d, %d)", pill, pillAt, textAt)
		}
		font := regexp.MustCompile(`([0-9.]+) Tf ET\n[^\n]*` + regexp.QuoteMeta(text)).FindStringSubmatch(content)
		if font == nil || font[1] != fmt.Sprintf("%.2f", layout.FontSize) {
			t.Fatalf("label font %v, want layout size %.2f", font, layout.FontSize)
		}
	})

	t.Run("frame uses lane fill and opacity", func(t *testing.T) {
		if !strings.Contains(content, "0.980 g\n0.886 0.910 0.941 RG\n/GS") {
			t.Fatal("frame is not filled with the lane color under an opacity state")
		}
		if !strings.Contains(doc, "/ca 0.920 /CA 0.920") {
			t.Fatal("frame opacity 0.92 is missing")
		}
	})

	t.Run("CSS colors", func(t *testing.T) {
		if !strings.Contains(content, "0.400 0.200 0.600 rg") {
			t.Fatal("rebeccapurple fill did not resolve")
		}
		if !strings.Contains(content, "1.000 0.000 0.000 rg") || !strings.Contains(doc, "/ca 0.500 /CA 0.500") {
			t.Fatal("rgba fill did not resolve with its alpha")
		}
	})

	t.Run("unframed page is not transformed", func(t *testing.T) {
		if strings.Contains(content, " cm\n") {
			t.Fatal("unframed diagram should draw in page coordinates")
		}
	})
}

// A slide page applies the same placement PolishedSVGSlide uses: page point =
// world point * frame.Scale + frame offset.
func TestSlidePDFPlacesContentLikeSVG(t *testing.T) {
	d := buildPDFParityDiagram(t, pdfParityKDL)
	d.SlideAspect = render.Aspect4x3
	frame := render.SlideFrameOf(d)
	if frame.Width != 1600 || frame.Height != 1200 {
		t.Fatalf("4x3 frame is %vx%v", frame.Width, frame.Height)
	}
	_, content := renderPDF(t, frame.Width, frame.Height, func(pdf *gofpdf.Fpdf) {
		render.DrawPolishedPDFSlide(pdf, d, frame)
	})
	// Compose the cm operators (CTM = M_last × … × M_first).
	ctm := [6]float64{1, 0, 0, 1, 0, 0}
	for _, m := range regexp.MustCompile(`(?m)^((?:-?[0-9.]+ ){6})cm$`).FindAllStringSubmatch(content, -1) {
		var op [6]float64
		for i, f := range strings.Fields(m[1]) {
			op[i], _ = strconv.ParseFloat(f, 64)
		}
		ctm = [6]float64{
			op[0]*ctm[0] + op[1]*ctm[2], op[0]*ctm[1] + op[1]*ctm[3],
			op[2]*ctm[0] + op[3]*ctm[2], op[2]*ctm[1] + op[3]*ctm[3],
			op[4]*ctm[0] + op[5]*ctm[2] + ctm[4], op[4]*ctm[1] + op[5]*ctm[3] + ctm[5],
		}
	}
	vp := frame.Content
	for _, n := range d.Nodes {
		// Content draws relative to the viewport origin in fpdf's y-down space.
		cx, cy := n.Rect.X-vp.MinX, frame.Height-(n.Rect.Y-vp.MinY)
		gotX := ctm[0]*cx + ctm[2]*cy + ctm[4]
		gotY := ctm[1]*cx + ctm[3]*cy + ctm[5]
		wantX := n.Rect.X*frame.Scale + frame.OffsetX
		wantY := frame.Height - (n.Rect.Y*frame.Scale + frame.OffsetY)
		if math.Abs(gotX-wantX) > 0.01 || math.Abs(gotY-wantY) > 0.01 {
			t.Fatalf("node %s at (%.2f, %.2f), SVG slide places it at (%.2f, %.2f)", n.ID, gotX, gotY, wantX, wantY)
		}
	}
}

func TestPDFDeckEmbedsEachFontOnce(t *testing.T) {
	d := buildPDFParityDiagram(t, pdfParityKDL)
	dir := t.TempDir()
	count := func(name string, deck model.Deck) int {
		path := filepath.Join(dir, name)
		if err := WritePDFDeck(deck, path, Options{}); err != nil {
			t.Fatal(err)
		}
		data, err := os.ReadFile(path)
		if err != nil {
			t.Fatal(err)
		}
		return bytes.Count(data, []byte("/FontFile2"))
	}
	one := count("one.pdf", model.Deck{Slides: []model.Diagram{d}})
	three := count("three.pdf", model.Deck{Slides: []model.Diagram{d, d, d}})
	if one == 0 || three != one {
		t.Fatalf("one page embeds %d fonts, three pages embed %d", one, three)
	}
}

func TestPDFDetailsHaveIndependentPaint(t *testing.T) {
	d := buildPDFParityDiagram(t, `diagram {
  shape info note "Read me" fill=none stroke=none accent="rgba(255,0,0,0.25)" at=0,0
  shape document file "File" fill=transparent stroke=none at=1,0
}`)
	vp := render.ViewportFrom(d)
	doc, content := renderPDF(t, vp.Width, vp.Height, func(pdf *gofpdf.Fpdf) {
		render.DrawPolishedPDF(pdf, d, vp.MinX, vp.MinY)
	})
	if !strings.Contains(content, "1.000 0.000 0.000 rg") || !strings.Contains(doc, "/ca 0.250 /CA 0.250") {
		t.Fatal("transparent callout lost its independently translucent stripe")
	}
	if !strings.Contains(content, "0.957 0.957 0.961 rg") {
		t.Fatal("transparent document lost its folded corner")
	}
}
