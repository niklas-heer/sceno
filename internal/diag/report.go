package diag

import (
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"strconv"
	"strings"

	"github.com/niklas-heer/sceno/internal/model"
)

// Code identifies machine-readable error kinds for AI repair loops.
type Code string

const (
	CodeParse             Code = "parse_error"
	CodeMissingNode       Code = "missing_node"
	CodeMissingPos        Code = "missing_position"
	CodeCollision         Code = "collision"
	CodeEdgeCollision     Code = "edge_collision"
	CodeLayout            Code = "layout_error"
	CodeSuggestCompact    Code = "suggest_compact"
	CodeUnknownIcon       Code = "unknown_icon"
	CodeTextOverflow      Code = "text_overflow"
	CodeOccluded          Code = "occluded"
	CodeEdgeHidden        Code = "edge_hidden"
	CodeMisaligned        Code = "misaligned"
	CodeDenseLayout       Code = "dense_layout"
	CodeSparseLayout      Code = "sparse_layout"
	CodeSlideCrowded      Code = "slide_crowded"
	CodeWeakHierarchy     Code = "weak_hierarchy"
	CodeTooManyElements   Code = "too_many_elements"
	CodeSuggestAnnotation Code = "suggest_annotation"
	CodeAnnotationBlocks  Code = "annotation_blocks"
	CodeArrowDetached     Code = "arrow_detached"
	CodeArrowHidden       Code = "arrow_hidden"
	CodeArrowCluster      Code = "arrowhead_cluster"
	CodeEdgeLabelChrome   Code = "edge_label_chrome_overlap"
	CodeEdgeLabelOverlap  Code = "edge_label_overlap"
	CodeEdgeLabelOffAxis  Code = "edge_label_off_axis"
	CodeEdgeSideMismatch  Code = "edge_side_mismatch"
	CodeEdgeDetour        Code = "edge_detour"
)

// Issue is one actionable problem.
type Issue struct {
	SlideIndex int            `json:"slide_index,omitempty"` // 1-based slide containing this issue
	Code       Code           `json:"code"`
	Message    string         `json:"message"`
	Fix        string         `json:"fix,omitempty"`
	Example    string         `json:"example,omitempty"`
	Path       string         `json:"path,omitempty"`
	Nodes      []string       `json:"nodes,omitempty"`
	Edge       []string       `json:"edge,omitempty"`
	Line       int            `json:"line,omitempty"`
	Geometry   *Geometry      `json:"geometry,omitempty"`
	Repairs    []RepairOption `json:"repairs,omitempty"`
}

// IssueError carries a specific repair through the parser or layout pipeline.
type IssueError struct{ Issue }

func (e *IssueError) Error() string { return e.Message }

// FromError preserves any context added by callers, such as a shape ID.
func FromError(err error, fallback Code) Issue {
	issue := Issue{Code: fallback}
	var detail *IssueError
	if errors.As(err, &detail) {
		issue = detail.Issue
	}
	issue.Message = err.Error()
	return issue
}

// OnSlide adds the 1-based position of the slide that failed to build.
func OnSlide(err error, code Code, index int) error {
	issue := FromError(err, code)
	issue.SlideIndex = index
	issue.Message = fmt.Sprintf("slide %d: %s", index, issue.Message)
	return &IssueError{issue}
}

// Geometry makes a visual problem inspectable without opening an image.
type Geometry struct {
	Bounds  map[string]model.Rect `json:"bounds,omitempty"`
	Overlap model.Rect            `json:"overlap,omitempty"`
}

// RepairOption is a candidate declarative edit. Agents should apply one and
// re-run validation because a local repair can interact with other elements.
type RepairOption struct {
	Action     string            `json:"action"`
	Target     string            `json:"target"`
	Properties map[string]string `json:"properties"`
	Reason     string            `json:"reason"`
}

func CollisionGeometry(c model.Collision) *Geometry {
	return &Geometry{
		Bounds:  map[string]model.Rect{c.A: c.ABounds, c.B: c.BBounds},
		Overlap: c.Overlap,
	}
}

func CollisionRepairs(c model.Collision, b model.Node) []RepairOption {
	propertyX, propertyY := "dx", "dy"
	valueX, valueY := b.DX+c.MoveBX, b.DY+c.MoveBY
	if b.Fixed {
		propertyX, propertyY = "x", "y"
		valueX, valueY = b.Rect.X-b.DX+c.MoveBX, b.Rect.Y-b.DY+c.MoveBY
	}
	// KDL accepts fractional coordinates. Rounding to whole pixels can reduce
	// the suggested escape distance and leave the reported collision in place.
	format := func(v float64) string { return strconv.FormatFloat(v, 'f', -1, 64) }
	return []RepairOption{
		{
			Action: "set_property", Target: c.B,
			Properties: map[string]string{propertyX: format(valueX)},
			Reason:     fmt.Sprintf("move %q horizontally by %spx, the minimum clearance on that axis", c.B, format(c.MoveBX)),
		},
		{
			Action: "set_property", Target: c.B,
			Properties: map[string]string{propertyY: format(valueY)},
			Reason:     fmt.Sprintf("move %q vertically by %spx, the minimum clearance on that axis", c.B, format(c.MoveBY)),
		},
		{
			Action: "set_property", Target: c.B,
			Properties: map[string]string{"overlap": "allow"},
			Reason:     "declare that this overlap is intentional; source order controls which item is in front within its semantic plane",
		},
	}
}

// Report is the full validation result (stdout with --json).
type Report struct {
	OK              bool             `json:"ok"`
	Input           string           `json:"input"`
	Errors          []Issue          `json:"errors"`
	Warnings        []Issue          `json:"warnings"`
	Recommendations []Recommendation `json:"recommendations,omitempty"`
	Stats           Stats            `json:"stats,omitempty"`
	Agent           AgentMeta        `json:"agent,omitempty"`
}

type Stats struct {
	Nodes      int `json:"nodes"`
	Edges      int `json:"edges"`
	Slides     int `json:"slides,omitempty"`
	Collisions int `json:"collisions"`
}

func (r Report) ExitCode() int {
	if r.OK {
		return 0
	}
	return 1
}

func (r Report) WriteJSON(w io.Writer) error {
	enc := json.NewEncoder(w)
	enc.SetIndent("", "  ")
	return enc.Encode(r)
}

func (r Report) WriteHuman(w io.Writer) error {
	if r.OK {
		_, err := io.WriteString(w, "ok — ready to render\n")
		if r.Stats.Nodes > 0 || r.Stats.Slides > 0 {
			_, _ = io.WriteString(w, "  nodes: "+itoa(r.Stats.Nodes)+"  edges: "+itoa(r.Stats.Edges))
			if r.Stats.Slides > 0 {
				_, _ = io.WriteString(w, "  slides: "+itoa(r.Stats.Slides))
			}
			_, _ = io.WriteString(w, "\n")
		}
		if len(r.Agent.NextSteps) > 0 {
			_, _ = io.WriteString(w, "  next: "+r.Agent.NextSteps[0]+"\n")
		}
		return err
	}
	_, _ = io.WriteString(w, r.Agent.Summary+"\n\n")
	for _, e := range r.Errors {
		writeIssueHuman(w, "error", e)
	}
	for _, e := range r.Warnings {
		writeIssueHuman(w, "warn", e)
	}
	if len(r.Agent.NextSteps) > 0 {
		_, _ = io.WriteString(w, "\nnext steps:\n")
		for _, s := range r.Agent.NextSteps {
			_, _ = io.WriteString(w, "  • "+s+"\n")
		}
	}
	_, _ = io.WriteString(w, "\nhint: sceno docs guide --json\n")
	return nil
}

func writeIssueHuman(w io.Writer, kind string, e Issue) {
	_, _ = io.WriteString(w, kind+": "+string(e.Code)+": "+e.Message+"\n")
	if e.Fix != "" {
		_, _ = io.WriteString(w, "  fix: "+e.Fix+"\n")
	}
	if e.Example != "" {
		_, _ = io.WriteString(w, "  example:\n")
		for _, line := range strings.Split(e.Example, "\n") {
			_, _ = io.WriteString(w, "    "+line+"\n")
		}
	}
}

// Category groups findings for export readiness and automatic repair checks.
func (code Code) Category() string {
	switch code {
	case CodeDenseLayout, CodeSlideCrowded, CodeTooManyElements, CodeWeakHierarchy:
		return "readability"
	case CodeSparseLayout, CodeSuggestCompact, CodeSuggestAnnotation, CodeMisaligned:
		return "style"
	default:
		return "structural"
	}
}
