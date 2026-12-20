package main

import (
	"bytes"
	"os"
	"path/filepath"
	"testing"

	"github.com/niklas-heer/sceno/internal/export"
)

func TestDefaultRenderFormat(t *testing.T) {
	for name, want := range map[string]export.Format{
		"diagram": export.FormatPNG, "unknown.ext": export.FormatPNG, "flow.svg": export.FormatSVG,
		"DECK.PDF": export.FormatPDF, "deck.html": export.FormatHTML, "deck.Slides.HTML": export.FormatSlides,
	} {
		if got := defaultRenderFormat(name); got != want {
			t.Errorf("%s selected %s, want %s", name, got, want)
		}
	}
}

func TestRenderWritesRequestedBytes(t *testing.T) {
	dir := t.TempDir()
	input := filepath.Join(dir, "input.kdl")
	if err := os.WriteFile(input, []byte("diagram {\n shape box a \"Start\"\n}"), 0600); err != nil {
		t.Fatal(err)
	}
	out := filepath.Join(dir, "nested", "diagram.PDF")
	args := []string{"-i", input, "-o", out}
	for _, tc := range []struct {
		extra  []string
		prefix string
	}{{nil, "%PDF-"}, {[]string{"-format", "png"}, "\x89PNG"}} {
		cmdRender(append(args, tc.extra...))
		content, err := os.ReadFile(out)
		if err != nil {
			t.Fatal(err)
		}
		if !bytes.HasPrefix(content, []byte(tc.prefix)) {
			t.Errorf("with flags %v expected %q", tc.extra, tc.prefix)
		}
	}
}
