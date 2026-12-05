package export

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/niklas-heer/sceno/internal/model"
)

func TestExportsNeverReplaceTheSource(t *testing.T) {
	const original = "diagram {\n  shape box a \"A\" at=0,0\n}\n"
	d := testDiagram(t)
	deck := model.Deck{Slides: []model.Diagram{d}}

	for _, tc := range []struct {
		name   string
		source string
		link   func(source, out string) error
		out    string
	}{
		{name: "same path", source: "foo.kdl", out: "foo.kdl"},
		{name: "other kdl path", source: "foo.kdl", out: "other.KDL"},
		{name: "symlink to source", source: "foo.kdl", out: "alias.png", link: os.Symlink},
		{name: "hard link to source", source: "foo.kdl", out: "hard.png", link: os.Link},
		// The identity check must not depend on the source's extension.
		{name: "hard link without kdl name", source: "spec.src", out: "copy.svg", link: os.Link},
	} {
		for _, format := range []Format{FormatPNG, FormatSVG, FormatPDF, FormatHTML, FormatSlides} {
			t.Run(tc.name+"/"+string(format), func(t *testing.T) {
				dir := t.TempDir()
				source := filepath.Join(dir, tc.source)
				if err := os.WriteFile(source, []byte(original), 0o644); err != nil {
					t.Fatal(err)
				}
				out := filepath.Join(dir, tc.out)
				if tc.link != nil {
					if err := tc.link(source, out); err != nil {
						t.Skipf("links unavailable: %v", err)
					}
				}
				_, err := WriteFormatsDeck(deck, out, []Format{format}, Options{Style: StylePolished, Source: source})
				if err == nil || !strings.Contains(err.Error(), "refusing to export") {
					t.Fatalf("expected refusal, got %v", err)
				}
				got, err := os.ReadFile(source)
				if err != nil || string(got) != original {
					t.Fatalf("source changed: %q (%v)", got, err)
				}
			})
		}
	}
}

func TestWriteOutputReplacesAtomically(t *testing.T) {
	dir := t.TempDir()
	path := filepath.Join(dir, "out.svg")
	if err := os.WriteFile(path, []byte("old"), 0o600); err != nil {
		t.Fatal(err)
	}
	link := filepath.Join(dir, "link.svg")
	if err := os.Symlink(path, link); err != nil {
		t.Skipf("links unavailable: %v", err)
	}
	if err := writeOutput(link, "", []byte("new")); err != nil {
		t.Fatal(err)
	}
	if got, _ := os.ReadFile(path); string(got) != "new" {
		t.Fatalf("target = %q", got)
	}
	if info, err := os.Lstat(link); err != nil || info.Mode()&os.ModeSymlink == 0 {
		t.Fatalf("output link was replaced: %v %v", info, err)
	}
	if info, err := os.Stat(path); err != nil || info.Mode().Perm() != 0o600 {
		t.Fatalf("permissions changed: %v %v", info.Mode(), err)
	}
	if err := os.Chmod(path, 0o400); err != nil {
		t.Fatal(err)
	}
	if err := writeOutput(path, "", []byte("blocked")); err == nil {
		t.Fatal("replaced a write-protected file")
	}
	entries, err := os.ReadDir(dir)
	if err != nil || len(entries) != 2 {
		t.Fatalf("staging files left behind: %v %v", entries, err)
	}
}
