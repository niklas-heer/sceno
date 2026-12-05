package export

import (
	"bytes"
	"errors"
	"os"
	"path/filepath"
	"testing"

	"github.com/niklas-heer/sceno/internal/pipeline"
	"github.com/niklas-heer/sceno/internal/spec"

	gofpdf "github.com/go-pdf/fpdf"
)

func TestPDFExportSurvivesEmoji(t *testing.T) {
	const e = "\U0001F680 ❤️ \U0001F468‍\U0001F469"
	s, err := spec.LoadKDL([]byte(`diagram title="T ` + e + `" subtitle="S ` + e + `" {
  shape lane l "Lane ` + e + `" at=0,0
  shape box a "A ` + e + `" subtitle="sub ` + e + `" at=0,0 parent=l
  code c "Code ` + e + `" lang=go source="// ` + e + `\nx := 1" at=1,0
  edge a -> c "edge ` + e + `"
}`))
	if err != nil {
		t.Fatal(err)
	}
	result, err := pipeline.BuildAndEvaluate(s, pipeline.DefaultOptions())
	if err != nil {
		t.Fatal(err)
	}
	dir := t.TempDir()
	for name, write := range map[string]func(string) error{
		"single.pdf": func(p string) error { return WritePDF(result.Deck.Slides[0], p, Options{}) },
		"deck.pdf":   func(p string) error { return WritePDFDeck(result.Deck, p, Options{}) },
	} {
		path := filepath.Join(dir, name)
		if err := write(path); err != nil {
			t.Fatalf("%s: %v", name, err)
		}
		data, err := os.ReadFile(path)
		if err != nil || !bytes.HasPrefix(data, []byte("%PDF-")) || !bytes.Contains(data, []byte("%%EOF")) {
			t.Fatalf("%s: incomplete PDF (%d bytes, %v)", name, len(data), err)
		}
	}
}

func TestFailedPDFLeavesNoFile(t *testing.T) {
	path := filepath.Join(t.TempDir(), "broken.pdf")
	pdf := gofpdf.New("P", "pt", "A4", "")
	pdf.SetError(errors.New("boom"))
	if err := writePDFOutput(pdf, path, Options{}); err == nil {
		t.Fatal("expected render error")
	}
	if _, err := os.Stat(path); !errors.Is(err, os.ErrNotExist) {
		t.Fatalf("failed export left a file: %v", err)
	}
}
