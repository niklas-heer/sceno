package render

import (
	"bytes"
	"regexp"
	"strings"
	"testing"

	"github.com/niklas-heer/sceno/internal/model"

	gofpdf "github.com/go-pdf/fpdf"
)

// fpdf draws strikeout as a filled rectangle appended to the text operator.
var pdfStrikeout = regexp.MustCompile(`ET -?[0-9.]+ -?[0-9.]+ -?[0-9.]+ -?[0-9.]+ re f`)

func TestPDFSemiBoldTextIsNotStruckThrough(t *testing.T) {
	d := model.Diagram{Title: "Title", Subtitle: "Subtitle", Nodes: []model.Node{
		{ID: "l", Kind: model.ShapeLane, Label: "Lane title", Rect: model.Rect{X: 0, Y: 100, W: 300, H: 200}},
		{ID: "f", Kind: model.ShapeFrame, Label: "Frame title", Rect: model.Rect{X: 320, Y: 100, W: 300, H: 200}},
		{ID: "c", Kind: model.ShapeCode, Label: "Code label", Code: "x := 1", CodeLang: "go", Rect: model.Rect{X: 640, Y: 100, W: 300, H: 120}},
		{ID: "b", Kind: model.ShapeBox, Label: "Box", Subtitle: "sub", Rect: model.Rect{X: 40, Y: 160, W: 160, H: 80}},
	}}
	render := func(draw func(*gofpdf.Fpdf)) string {
		pdf := gofpdf.NewCustom(&gofpdf.InitType{UnitStr: "pt", Size: gofpdf.SizeType{Wd: 1000, Ht: 400}})
		pdf.SetCompression(false)
		pdf.AddPage()
		draw(pdf)
		var out bytes.Buffer
		if err := pdf.Output(&out); err != nil {
			t.Fatal(err)
		}
		return out.String()
	}
	out := render(func(pdf *gofpdf.Fpdf) { DrawPolishedPDF(pdf, d, 0, 0) })
	if got := pdfStrikeout.FindAllString(out, -1); len(got) != 0 {
		t.Fatalf("PDF text is struck through: %q", got)
	}
	if !strings.Contains(out, "/BaseFont /utf8inter"+pdfSemiBold+"\n") {
		t.Fatal("semibold face is not embedded")
	}
	if strings.ContainsAny(pdfSemiBold, "SUBIsubi") {
		t.Fatalf("fpdf reads %q as text decoration or another face", pdfSemiBold)
	}
	// Prove the pattern recognises fpdf's strikeout operator.
	control := render(func(pdf *gofpdf.Fpdf) {
		registerPDFFonts(pdf)
		pdf.SetFont("Inter", "S", 12)
		pdf.Text(10, 20, "struck")
	})
	if !pdfStrikeout.MatchString(control) {
		t.Fatal("strikeout detector does not match fpdf output")
	}
}
