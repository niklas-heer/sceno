package validate

import (
	"math"
	"strings"
	"testing"

	"github.com/niklas-heer/sceno/internal/model"
)

func evaluateRelative(t *testing.T, src string) []model.Diagram {
	t.Helper()
	result, report, err := EvaluateSource([]byte(src), "relative.kdl", Options{FixCollisions: true})
	if err != nil || !report.OK {
		t.Fatalf("evaluate: %v, errors: %+v", err, report.Errors)
	}
	for _, w := range report.Warnings {
		switch string(w.Code) {
		case "collision", "edge_label_overlap", "edge_label_chrome_overlap", "edge_hidden",
			"arrow_detached", "arrow_hidden", "occluded", "text_overflow":
			t.Errorf("structural warning %s: %s", w.Code, w.Message)
		}
	}
	return result.Deck.Slides
}

// Compare final geometry, including the effects of fitting, packing and alignment.
// The numbered grid is the reference for each relative placement.
func TestRelativePlacementMatchesNumberedGrid(t *testing.T) {
	for _, tc := range []struct {
		name, source string
		replacements []string
	}{
		{"chain", `diagram gap=40 {
  shape box a "A" at=0,0
  shape box b "B" rightOf=a
  shape box c "C" rightOf=b
  shape box d "D" below=c
  shape box e "E" leftOf=d
  edge a -> b
  edge b -> c
  edge c -> d
  edge d -> e
}`, []string{"rightOf=a", "at=1,0", "rightOf=b", "at=2,0", "below=c", "at=2,1", "leftOf=d", "at=1,1"}},
		{"anchors sharing a column", `diagram gap=40 {
  shape box a "A" layer=1
  shape box b "B" layer=1
  shape box c "C" rightOf=b
  shape box d "D" at=1,1
  edge b -> c
}`, []string{`"A" layer=1`, `"A" at=1,0`, `"B" layer=1`, `"B" at=1,2`, "rightOf=b", "at=2,2"}},
		{"forward references", `diagram gap=40 {
  shape box c "C" below=b
  shape box b "B" rightOf=a
  shape box a "A"
  edge a -> b
  edge b -> c
}`, []string{"below=b", "at=1,1", "rightOf=a", "at=1,0"}},
		{"implicit origin", `diagram gap=40 {
  shape box a "Anchor"
  shape box b "West" leftOf=a
  shape box c "North" above=a
  edge b -> a
  edge c -> a
}`, []string{`"Anchor"`, `"Anchor" at=1,1`, "leftOf=a", "at=0,1", "above=a", "at=1,0"}},
		{"mixed sizes", `diagram gap=40 {
  shape box big "Large anchor" at=0,0 w=320 h=200
  shape box east "E" rightOf=big w=90 h=50
  shape box south "S" below=big w=90 h=50
  shape box west "Wide west neighbour" leftOf=big w=260 h=60
  edge big -> east
  edge big -> south
  edge west -> big
}`, []string{"at=0,0", "at=1,0", "rightOf=big", "at=2,0", "below=big", "at=1,1", "leftOf=big", "at=0,0"}},
		{"hybrid", `diagram layout=hybrid gap=40 {
  shape box a "A" at=0,0
  shape box b "B" rightOf=a
  shape box c "C" below=a
  shape box d "D" leftOf=c
  shape note free "Breakout" x=900 y=40 w=140 h=70
  edge a -> b
  edge a -> c
  edge d -> c
}`, []string{"at=0,0", "at=1,0", "rightOf=a", "at=2,0", "below=a", "at=1,1", "leftOf=c", "at=0,1"}},
		{"near with a later directional chain", `diagram gap=40 {
  shape box a "Hub"
  shape info n "Near" near=a
  shape box r "Right" rightOf=a
  shape box d "Below" below=a
  shape box l "Left" leftOf=a
  edge a -> n
}`, []string{`"Hub"`, `"Hub" at=1,1`, "rightOf=a", "at=2,1", "below=a", "at=1,2", "leftOf=a", "at=0,1", "near=a", "at=1,0"}},
		{"callout alignment", `diagram gap=40 {
  shape box a "A" at=1,0
  shape tip n "Tip" below=a
  shape box c "C" rightOf=n h=140
}`, []string{"below=a", "at=1,1", "rightOf=n", "at=2,1"}},
		{"slide-local ids", `diagram gap=40 {
  slide "Horizontal" {
    shape box a "A" at=0,0
    shape box b "B" rightOf=a
    edge a -> b
  }
  slide "Vertical" {
    shape box b "B" below=a
    shape box a "A" at=3,0
    edge a -> b
  }
}`, []string{"rightOf=a", "at=1,0", "below=a", "at=3,1"}},
	} {
		t.Run(tc.name, func(t *testing.T) {
			got := evaluateRelative(t, tc.source)
			want := evaluateRelative(t, strings.NewReplacer(tc.replacements...).Replace(tc.source))
			if len(got) == 0 || len(got) != len(want) {
				t.Fatalf("slide count %d vs %d", len(got), len(want))
			}
			for i, slide := range got {
				if len(slide.Nodes) != len(want[i].Nodes) {
					t.Fatalf("node count differs on slide %d", i+1)
				}
				for j, n := range slide.Nodes {
					w := want[i].Nodes[j]
					if n.ID != w.ID || n.Row != w.Row || n.Column != w.Column || n.Rect != w.Rect || n.Rect.X < 0 || n.Rect.Y < 0 {
						t.Errorf("slide %d, %s at (%d,%d) %+v, want %s at (%d,%d) %+v", i+1, n.ID, n.Column, n.Row, n.Rect, w.ID, w.Column, w.Row, w.Rect)
					}
				}
			}
		})
	}
}

func TestRelativePlacementLeavesRoomForConnectorLabels(t *testing.T) {
	const source = `diagram gap=40 {
  shape box a "A"
  shape box b "B" rightOf=a
  shape box c "C" below=a
  edge a -> b label="LABEL"
  edge a -> c label="LABEL"
}`
	var prevGap float64
	for _, label := range []string{"ok", "a much longer connector label that needs room"} {
		slide := evaluateRelative(t, strings.ReplaceAll(source, "LABEL", label))[0]
		gap := slide.Nodes[1].Rect.X - slide.Nodes[0].Rect.Right()
		if gap <= prevGap || len(slide.Routed) != 2 {
			t.Fatalf("expected more space for %q and both routes, got gap %v and %d routes", label, gap, len(slide.Routed))
		}
		prevGap = gap
		for _, edge := range slide.Routed {
			if edge.Edge.LabelLayout == nil {
				t.Fatalf("edge %s has no label", edge.Key)
			}
			x, y, w, h := edge.Edge.LabelLayout.LabelRect()
			for _, n := range slide.Nodes {
				r := n.Rect
				if math.Min(x+w, r.Right()) > math.Max(x, r.X) && math.Min(y+h, r.Bottom()) > math.Max(y, r.Y) {
					t.Errorf("label on %s overlaps %s", edge.Key, n.ID)
				}
			}
		}
	}
}

func TestRelativeChainBeforeAutomaticBranches(t *testing.T) {
	for _, order := range []string{
		"shape box a1\nshape box a2 rightOf=a1\nshape box a3 rightOf=a2\nshape box b1\nshape box b2 rightOf=b1",
		"shape box b1\nshape box b2 rightOf=b1\nshape box a3 rightOf=a2\nshape box a2 rightOf=a1\nshape box a1",
	} {
		src := "diagram gap=40 {\n" + order + "\nedge a1 -> a2\nedge a2 -> a3\nedge a2 -> b1\nedge b1 -> b2\n}"
		slide := evaluateRelative(t, src)[0]
		want := map[string][2]int{"a1": {0, 0}, "a2": {1, 0}, "a3": {2, 0}, "b1": {2, 1}, "b2": {3, 1}}
		for _, n := range slide.Nodes {
			if got := [2]int{n.Column, n.Row}; got != want[n.ID] {
				t.Errorf("%s at %v, want %v", n.ID, got, want[n.ID])
			}
		}
	}
}

func TestFeedbackEdgeDoesNotOffsetRelativeGrid(t *testing.T) {
	const src = `diagram gap=40 {
  shape box api
  shape box queue rightOf=api
  shape box worker rightOf=queue
  edge worker -> api
}`
	slide := evaluateRelative(t, src)[0]
	for i, n := range slide.Nodes {
		if n.Column != i || n.Layer != i {
			t.Errorf("%s column %d, layer %d, want %d", n.ID, n.Column, n.Layer, i)
		}
	}
}

func TestRelativeCalloutsShareRowCenters(t *testing.T) {
	for _, body := range []string{
		"shape tip tip1\nshape box west leftOf=tip1 h=140\nshape box south below=west",
		"shape tip tip1\nshape box tall rightOf=tip1 h=140\nshape box south below=tall",
		"shape tip tip1 below=top\nshape box tall rightOf=tip1 h=140\nshape box top",
		"shape tip tip1 at=0,1\nshape box tall at=1,1 h=140\nshape box top at=0,0",
	} {
		nodes := evaluateRelative(t, "diagram gap=40 {\n"+body+"\n}")[0].Nodes
		if nodes[0].Rect.CY() != nodes[1].Rect.CY() {
			t.Errorf("callout and sibling centers differ: %v vs %v\n%s", nodes[0].Rect.CY(), nodes[1].Rect.CY(), body)
		}
	}
}

func TestGridLimitErrorsIdentifySlideAndPlacement(t *testing.T) {
	for _, tc := range []struct{ body, message, fix string }{
		{"shape box a at=10000,0\nshape box b rightOf=a", "rightOf=a", "anchor"},
		{"shape box a at=0,10000\nshape box b at=0,10000\nshape box c rightOf=a", "row", "free row"},
	} {
		src := "diagram {\nslide \"One\" {\nshape box ok\n}\nslide \"Two\" {\n" + tc.body + "\n}\n}"
		_, report, err := EvaluateSource([]byte(src), "limit.kdl", Options{})
		if err == nil || len(report.Errors) != 1 {
			t.Fatalf("want one error, got %+v", report.Errors)
		}
		issue := report.Errors[0]
		if issue.SlideIndex != 2 || issue.Code != "layout_error" || !strings.HasPrefix(issue.Message, "slide 2:") ||
			!strings.Contains(issue.Message, tc.message) || !strings.Contains(issue.Fix, tc.fix) ||
			len(issue.Nodes) == 0 || issue.Nodes[0] != "b" {
			t.Errorf("unhelpful issue: %+v", issue)
		}
	}
}

func TestPlacementParseErrorShowsBothCoordinates(t *testing.T) {
	const src = `diagram {
  slide "One" {
    shape box ok
  }
  slide "Two" {
    shape box a
    shape box b rightOf=a x=100 y=100
  }
}`
	_, report, err := EvaluateSource([]byte(src), "conflict.kdl", Options{})
	if err == nil || len(report.Errors) != 1 {
		t.Fatalf("want one parse error, got %+v", report.Errors)
	}
	issue := report.Errors[0]
	if issue.SlideIndex != 2 || issue.Code != "parse_error" || !strings.Contains(issue.Message, "x, y") ||
		!strings.Contains(issue.Fix, "rightOf=a") || !strings.Contains(issue.Fix, "x, y") {
		t.Errorf("missing position context: %+v", issue)
	}
}

func TestNonContainerAnchorDoesNotAddAPlacementError(t *testing.T) {
	const src = "shape box plain\nshape box child parent=plain\nshape box peer leftOf=plain"
	_, report, err := EvaluateSource([]byte(src), "parent.kdl", Options{})
	if err == nil || len(report.Errors) != 1 || !strings.Contains(report.Errors[0].Message, "not a lane") {
		t.Fatalf("want only the invalid parent error, got %+v", report.Errors)
	}
}
