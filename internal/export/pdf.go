package export

import (
	"bytes"
	"fmt"

	"github.com/niklas-heer/sceno/internal/model"
	"github.com/niklas-heer/sceno/internal/render"

	gofpdf "github.com/go-pdf/fpdf"
)

// WritePDF renders a polished PDF with embedded Inter fonts. Slides (a set
// SlideAspect) use the same 16:9 or 4:3 page as their SVG and PNG exports;
// other diagrams use a page the size of their content viewport.
func WritePDF(d model.Diagram, path string, opt Options) error {
	return WritePDFDeck(model.Deck{Slides: []model.Diagram{d}}, path, opt)
}

// WritePDFDeck renders every slide as a page. Each page keeps its slide frame,
// or the content viewport for diagrams without a slide aspect.
func WritePDFDeck(deck model.Deck, path string, opt Options) error {
	if len(deck.Slides) == 0 {
		return fmt.Errorf("empty deck")
	}
	w, h := pdfPageSize(deck.Slides[0])
	pdf := gofpdf.NewCustom(&gofpdf.InitType{
		UnitStr: "pt",
		Size:    gofpdf.SizeType{Wd: w, Ht: h},
	})
	pdf.SetMargins(0, 0, 0)
	for _, d := range deck.Slides {
		w, h := pdfPageSize(d)
		pdf.AddPageFormat("", gofpdf.SizeType{Wd: w, Ht: h})
		if d.SlideAspect != "" {
			render.DrawPolishedPDFSlide(pdf, d, render.SlideFrameOf(d))
			continue
		}
		vp := render.ViewportFrom(d)
		render.DrawPolishedPDF(pdf, d, vp.MinX, vp.MinY)
	}
	return writePDFOutput(pdf, path, opt)
}

func pdfPageSize(d model.Diagram) (float64, float64) {
	if d.SlideAspect != "" {
		frame := render.SlideFrameOf(d)
		return frame.Width, frame.Height
	}
	vp := render.ViewportFrom(d)
	return vp.Width, vp.Height
}

// writePDFOutput renders the whole document in memory before touching path.
func writePDFOutput(pdf *gofpdf.Fpdf, path string, opt Options) error {
	var buf bytes.Buffer
	if err := pdf.Output(&buf); err != nil {
		return fmt.Errorf("render PDF: %w", err)
	}
	return writeOutput(path, opt.Source, buf.Bytes())
}
