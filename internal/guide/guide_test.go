package guide_test

import (
	"encoding/json"
	"strings"
	"testing"

	"github.com/niklas-heer/sceno/internal/guide"
	"github.com/niklas-heer/sceno/internal/validate"
)

func TestGuideJSON(t *testing.T) {
	d := guide.Build()
	if d.Tool != "sceno" || d.Version == "" || len(d.Workflow) < 3 {
		t.Fatalf("workflow: %+v version=%q", d.Workflow, d.Version)
	}
	if len(d.Shapes) < 10 || len(d.Icons) < 5 {
		t.Fatalf("catalog empty")
	}
	if d.SpecMinimal == "" || d.ErrorCodes["missing_node"].Fix == "" {
		t.Fatal("missing content")
	}
	if d.DescribeOutput["slides[n].engine.scene_stack.planes.*[].writable_bounds"] == "" {
		t.Fatal("missing agent-readable writable geometry")
	}
	data, err := json.Marshal(d)
	if err != nil || !json.Valid(data) {
		t.Fatal("invalid json")
	}
}

func TestGuideMarkdownIsStable(t *testing.T) {
	var first strings.Builder
	if err := guide.Markdown(&first); err != nil {
		t.Fatal(err)
	}
	for range 10 {
		var next strings.Builder
		if err := guide.Markdown(&next); err != nil {
			t.Fatal(err)
		}
		if next.String() != first.String() {
			t.Fatal("guide changes between calls")
		}
	}
}

func TestGuideExamplesValidate(t *testing.T) {
	d := guide.Build()
	examples := map[string]string{"minimal": d.SpecMinimal, "slides": d.SpecSlides}
	for code, doc := range d.ErrorCodes {
		if doc.Example != "" {
			examples[code] = doc.Example
		}
	}
	for name, source := range examples {
		t.Run(name, func(t *testing.T) {
			_, report, err := validate.EvaluateSource([]byte(source), "example.kdl", validate.Options{FixCollisions: true})
			if err != nil || !report.OK {
				t.Fatalf("example fails validation: %v, %v", err, report.Errors)
			}
		})
	}
}
