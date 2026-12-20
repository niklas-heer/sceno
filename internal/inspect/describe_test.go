package inspect

import (
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/niklas-heer/sceno/internal/diag"
)

func TestDescribeSelfService(t *testing.T) {
	path := filepath.Join("..", "..", "examples", "self-service.kdl")
	r, err := Run(path, Options{FixCollisions: true})
	if err != nil {
		t.Fatal(err)
	}
	if len(r.Slides) != 1 {
		t.Fatalf("slides: %d", len(r.Slides))
	}
	if r.Tool != "sceno" || r.Version == "" {
		t.Fatalf("missing tool metadata: tool=%q version=%q", r.Tool, r.Version)
	}
	s := r.Slides[0]
	if s.Narrative == "" || s.ASCIIMap == "" || len(s.Nodes) < 5 {
		t.Fatalf("incomplete: narrative=%q nodes=%d", s.Narrative, len(s.Nodes))
	}
	if len(s.Edges) == 0 {
		t.Fatal("expected edges")
	}
	data, err := json.Marshal(r)
	if err != nil || !json.Valid(data) {
		t.Fatal("invalid json")
	}
}

func TestDescribeDoesNotLeakCollisionsAcrossReusedSlideIDs(t *testing.T) {
	path := filepath.Join(t.TempDir(), "reused-ids.kdl")
	data := `diagram layout=free {
  slide "Clear" {
    shape box a "A" x=-300 y=150 w=120 h=80
    shape box b "B" x=100 y=150 w=120 h=80
  }
  slide "Collision" {
    shape box a "A" x=70 y=150 w=120 h=80
    shape box b "B" x=80 y=150 w=120 h=80 dx=20
  }
}`
	if err := os.WriteFile(path, []byte(data), 0o644); err != nil {
		t.Fatal(err)
	}
	r, err := Run(path, Options{FixCollisions: false})
	if err != nil {
		t.Fatal(err)
	}
	if len(r.Slides) != 2 || r.Slides[0].Stats.Overlaps != 0 || r.Slides[1].Stats.Overlaps != 1 {
		t.Fatalf("collision counts leaked between slides: %+v", r.Slides)
	}
	for _, p := range r.Slides[0].VisualProblems {
		if p.Code == string(diag.CodeCollision) {
			t.Fatalf("clear slide inherited another slide's collision: %+v", p)
		}
	}
}

func TestGroupIssuesPrefersStructuredSlideIndex(t *testing.T) {
	report := diag.Report{Errors: []diag.Issue{{SlideIndex: 2, Code: diag.CodeCollision, Message: "slide 1: stale display text"}}}
	grouped := groupIssues(report, 2)
	if len(grouped[0]) != 0 || len(grouped[1]) != 1 {
		t.Fatalf("structured slide provenance ignored: %+v", grouped)
	}
}

func TestDedupeVisualProblems(t *testing.T) {
	in := []VisualProblem{
		{Severity: "warning", Code: "misaligned", Message: "a"},
		{Severity: "warning", Code: "misaligned", Message: "a"},
		{Severity: "warning", Code: "edge_collision", Message: "b"},
	}
	out := dedupeVisualProblems(in)
	if len(out) != 2 {
		t.Fatalf("expected 2 unique problems, got %d", len(out))
	}
}

func TestDescribeSlidesDarkScene(t *testing.T) {
	path := filepath.Join("..", "..", "examples", "slides-dark.kdl")
	r, err := Run(path, Options{})
	if err != nil {
		t.Fatal(err)
	}
	if len(r.Slides) != 2 {
		t.Fatalf("slides: %d", len(r.Slides))
	}
	if r.Slides[0].Scene.PaintOrder == nil {
		t.Fatal("missing scene.paint_order")
	}
	for _, s := range r.Slides {
		for _, p := range s.VisualProblems {
			if p.Code == string(diag.CodeSuggestCompact) {
				t.Fatalf("suggest_compact should not appear in visual_problems: %+v", p)
			}
		}
	}
}

func TestDescribeSlidesDemo(t *testing.T) {
	path := filepath.Join("..", "..", "examples", "slides-demo.kdl")
	r, err := Run(path, Options{FixCollisions: true})
	if err != nil {
		t.Fatal(err)
	}
	if len(r.Slides) != 3 {
		t.Fatalf("slides: %d", len(r.Slides))
	}
	for _, s := range r.Slides {
		if s.Narrative == "" {
			t.Fatalf("slide %d missing narrative", s.Index)
		}
	}
}

func TestDescribePositionsUseSubjectAsReference(t *testing.T) {
	path := filepath.Join(t.TempDir(), "relative.kdl")
	if err := os.WriteFile(path, []byte(`diagram layout=free {
 shape box a "Left" x=40 y=100
 shape box b "Right" x=300 y=100
 shape box c "Lower" x=40 y=260
}`), 0600); err != nil {
		t.Fatal(err)
	}
	report, err := Run(path, Options{})
	if err != nil {
		t.Fatal(err)
	}
	got := strings.Join(report.Slides[0].Relationships, "\n")
	for _, want := range []string{`"a" (Left) is to the left of "b" (Right)`, `"a" (Left) is above "c" (Lower)`} {
		if !strings.Contains(got, want) {
			t.Fatalf("missing %s in %s", want, got)
		}
	}
}

// Analysis cost must follow the number of shapes and route segments, not the
// canvas size: the largest permitted gap and row index once took minutes.
func TestDescribeHugeSparseCanvasStaysFast(t *testing.T) {
	path := filepath.Join(t.TempDir(), "huge.kdl")
	data := `diagram title="Huge" gap=1000000 {
  shape box a "A" at=0,0
  shape box b "B" at=0,10000
  shape box c "C" at=10000,10000
  edge a -> c
}`
	if err := os.WriteFile(path, []byte(data), 0o644); err != nil {
		t.Fatal(err)
	}
	start := time.Now()
	r, err := Run(path, Options{FixCollisions: true})
	if err != nil {
		t.Fatal(err)
	}
	if elapsed := time.Since(start); elapsed > 5*time.Second {
		t.Fatalf("describe took %v on a three-shape diagram", elapsed)
	}
	s := r.Slides[0]
	if len(s.Edges) != 1 || s.Canvas.Height < 1e9 {
		t.Fatalf("unexpected geometry: edges=%d canvas=%+v", len(s.Edges), s.Canvas)
	}
	for _, id := range []string{"A", "C"} {
		if !strings.Contains(strings.ToUpper(s.ASCIIMap), id) {
			t.Fatalf("ascii map lost node %s:\n%s", id, s.ASCIIMap)
		}
	}
	if !strings.Contains(s.ASCIIMap, "│") {
		t.Fatalf("ascii map lost the vertical connector:\n%s", s.ASCIIMap)
	}
}
