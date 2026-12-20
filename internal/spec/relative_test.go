package spec

import (
	"strings"
	"testing"

	"github.com/niklas-heer/sceno/internal/diag"
)

func TestPlacementRejectsConflictingCoordinates(t *testing.T) {
	for _, prop := range []string{"at=2,1", "row=0", "layer=0", "col=1", "column=1", "x=0 y=0", "below=b"} {
		for _, pair := range []string{prop + " rightOf=a", "rightOf=a " + prop} {
			_, err := LoadKDL([]byte("shape box value " + pair))
			if err == nil || !strings.Contains(err.Error(), "choose") {
				t.Errorf("expected a choice for %q, got %v", pair, err)
			}
		}
	}
	if _, err := LoadKDL([]byte(`shape box value near=""`)); err == nil {
		t.Error("accepted an empty placement reference")
	}
}

func TestPlacementDiagnostics(t *testing.T) {
	for _, tc := range []struct {
		body, message string
	}{
		{"shape box a near=missing", "does not exist"},
		{"shape box a above=a", "a -> a"},
		{"shape box x near=a\nshape box a below=b\nshape box b rightOf=a", "a -> b -> a"},
		{"shape box a x=10 y=20\nshape box b below=a", "need grid positions"},
		{"shape frame a\nshape box b parent=a\nshape box c above=a", "need grid positions"},
		{"shape frame a rightOf=b\nshape box b parent=a", "need grid positions"},
		{"diagram layout=free {\nshape box a x=0 y=0\nshape box b near=a\n}", "free layout"},
	} {
		message, valid := loadAndValidate(tc.body)
		if valid || !strings.Contains(message, tc.message) {
			t.Errorf("%s: expected %q, got %q", tc.body, tc.message, message)
		}
	}
}

func TestPlacementCannotReferenceAnotherSlide(t *testing.T) {
	s, err := LoadKDL([]byte(`diagram {
  slide "One" {
    shape box api
  }
  slide "Two" {
    shape box queue rightOf=api
  }
}`))
	if err != nil {
		t.Fatal(err)
	}
	issues := Validate(s)
	if len(issues) != 1 || issues[0].Code != diag.CodeMissingNode || issues[0].SlideIndex != 2 || issues[0].Fix == "" {
		t.Fatalf("want actionable missing node on slide 2, got %+v", issues)
	}
}
