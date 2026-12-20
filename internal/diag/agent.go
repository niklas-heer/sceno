package diag

import (
	"strings"

	"github.com/niklas-heer/sceno/internal/version"
)

// AgentMeta is included in JSON validation output for repair loops.
type AgentMeta struct {
	Tool        string   `json:"tool"`
	Version     string   `json:"version,omitempty"`
	RenderReady bool     `json:"render_ready"`
	Summary     string   `json:"summary,omitempty"`
	NextSteps   []string `json:"next_steps,omitempty"`
	Hint        string   `json:"hint,omitempty"`
}

// CodeDoc describes one error code for agents.
type CodeDoc struct {
	Meaning string `json:"meaning"`
	Fix     string `json:"fix"`
	Example string `json:"example,omitempty"`
}

// ErrorCatalog maps machine codes to repair guidance.
var ErrorCatalog = map[Code]CodeDoc{
	CodeParse: {
		Meaning: "KDL syntax or structure is invalid.",
		Fix:     "Use only .kdl files. Check braces, quotes, and shape/edge statements.",
		Example: `diagram title="My Diagram" layout=auto gap=32 padding=24 {
  shape box start "Start" icon=server at=0,0
  shape box end "End" icon=server at=1,0
  edge start -> end fromSide=right toSide=left
}`,
	},
	CodeMissingNode: {
		Meaning: "An edge, parent or relative placement names a shape that is missing from this diagram or slide.",
		Fix:     "Check the case-sensitive shape ID or add the missing shape on the same slide.",
		Example: `shape box api "API" layer=1
shape box db "Database" layer=2
edge api -> db`,
	},
	CodeMissingPos: {
		Meaning: "Fixed placement requires x and y together; layout=free requires both on every shape.",
		Fix:     "Add x= and y=, use layout=hybrid for mixed placement, or use auto layer/row/at with dx/dy.",
		Example: `shape box n "Node" x=100 y=80`,
	},
	CodeCollision: {
		Meaning: "Two nodes overlap or violate minimum clearance after auto layout and explicit nudges.",
		Fix:     "Read geometry and repairs in JSON; try one dx/dy, x/y, or at edit. Use overlap=allow only when intentional.",
		Example: `diagram gap=40 padding=28 layout=auto {
  shape box a "A" at=0,0
  shape box b "B" at=0,1
}`,
	},
	CodeEdgeCollision: {
		Meaning: "A connector crosses a node (routing obstacle).",
		Fix:     "Set fromSide/toSide on the edge, reorder layers, or increase gap.",
		Example: `shape box api "API" at=0,0
shape box db "Database" at=1,0
edge api -> db fromSide=right toSide=left`,
	},
	CodeTextOverflow: {
		Meaning: "Label, subtitle, or icon does not fit the silhouette-safe writable region even after automatic font fitting.",
		Fix:     "Inspect shape, writable, and content bounds; apply the proposed w/h repair, shorten text, or use \\n for line breaks.",
		Example: `shape box api "API Gateway" icon=api`,
	},
	CodeUnknownIcon: {
		Meaning: "icon= name is not in the catalog.",
		Fix:     "Run sceno docs icons or sceno docs guide --json for the allowed list.",
		Example: `shape box api "API" icon=api`,
	},
	CodeLayout: {
		Meaning: "Sceno could not place a shape. Check for cycles, fixed anchors or a full grid.",
		Fix:     "Start each relative chain with a grid shape on the same slide. Leave room within rows and columns 0 to 10000. In free layout, give each shape x and y.",
	},
	CodeSuggestCompact: {
		Meaning: "Layout is valid but sparse — optional improvement.",
		Fix:     "Lower gap, reuse layer numbers, or stack with row=.",
	},
	CodeOccluded: {
		Meaning: "A node drawn on top overlaps another (2D paint order / z-index).",
		Fix:     "Fix collisions, separate at=col,row, or increase gap so groups do not stack.",
		Example: `shape box a "A" at=0,0
shape box b "B" at=0,1`,
	},
	CodeEdgeHidden: {
		Meaning: "A connector runs behind nodes and is hard to see.",
		Fix:     "Set fromSide/toSide, increase gap, or use layout=auto with clearer layer columns.",
		Example: `shape box a "A" at=0,0
shape box b "B" at=1,0
edge a -> b fromSide=right toSide=left`,
	},
	CodeArrowDetached: {
		Meaning: "Connector misses the target border, or lacks the required straight approach — the head looks disconnected, floating, or hooked.",
		Fix:     "Route must reach the target border with a straight 27px approach: 18px visible shaft plus the 9px arrowhead.",
		Example: `diagram gap=80 layout=auto {
  shape box a "Request" at=0,0
  shape box b "Response" at=1,0
  edge a -> b fromSide=right toSide=left label="ok?"
}`,
	},
	CodeArrowHidden: {
		Meaning: "Arrow tip sits inside a shape fill instead of on the border — may be invisible under the node.",
		Fix:     "Ensure routing terminates on the border anchor; arrowheads render after nodes.",
	},
	CodeArrowCluster: {
		Meaning: "Multiple arrowheads land too close together on the same node side.",
		Fix:     "Fan out ports along the target side, increase the target size, or route one edge to an adjacent side.",
	},
	CodeEdgeLabelChrome: {
		Meaning: "Edge label overlaps the title/subtitle band or is wider than the node gap.",
		Fix:     "Increase the gap between shapes or shorten the label so it fits on the connector.",
		Example: `shape box write "Editor" at=0,0
shape box spec "Spec" at=1,0
edge write -> spec fromSide=right toSide=left label="write"`,
	},
	CodeEdgeLabelOverlap: {
		Meaning: "Two edge labels occupy the same visible area.",
		Fix:     "Route one edge on different fromSide/toSide anchors, increase gap, or shorten/remove one label.",
		Example: `shape box rejected "Rejected" at=0,0
shape box input "Input" at=1,0
edge rejected -> input fromSide=bottom toSide=bottom label="retry"`,
	},
	CodeEdgeLabelOffAxis: {
		Meaning: "Edge label is not centered on the connector line.",
		Fix:     "Labels render on the connector with an opaque box — avoid placing them above the header.",
	},
	CodeEdgeSideMismatch: {
		Meaning: "The connector uses a side that conflicts with its direction or the positions of its endpoints.",
		Fix:     "Remove fromSide and toSide to let Sceno route the connector, or choose sides that face each other.",
		Example: `shape box a "Start" at=0,0
shape box b "Finish" at=0,1
edge a -> b fromSide=bottom toSide=top`,
	},
	CodeEdgeDetour: {
		Meaning: "A connector is much longer or more bent than the direct span between its anchors.",
		Fix:     "Use directionally sensible fromSide/toSide anchors, move blockers, or reorder grid slots to follow the reading direction.",
		Example: `shape box source "Source" at=0,0
shape box target "Target" at=1,0
edge source -> target fromSide=right toSide=left`,
	},
	CodeMisaligned: {
		Meaning: "Nodes or labels are not visually aligned within a column or icon row.",
		Fix:     "Use consistent layer/column, at=col,row, or shorten labels.",
		Example: `shape box api "API" icon=api at=1,0
shape box db "DB" icon=database at=1,1`,
	},
	CodeDenseLayout: {
		Meaning: "Diagram density is high — hard to scan (stack engine / whitespace rule).",
		Fix:     "Increase gap and padding, split into slides, or group with lanes.",
	},
	CodeSparseLayout: {
		Meaning: "Diagram uses very little of the canvas — optional polish hint.",
		Fix:     "Reduce gap or tighten column spacing.",
	},
	CodeSlideCrowded: {
		Meaning: "Slide has too many shapes for one-idea-per-slide clarity.",
		Fix:     "Split content across slides; keep ≤9 primary shapes per slide.",
	},
	CodeWeakHierarchy: {
		Meaning: "Many nodes but no title — missing visual anchor.",
		Fix:     "Add diagram title=\"…\" and optional subtitle.",
	},
	CodeTooManyElements: {
		Meaning: "More than ~15 primary nodes in one view (architecture readability).",
		Fix:     "Split into slides or lanes; one focused view per diagram.",
	},
	CodeSuggestAnnotation: {
		Meaning: "Complex diagram could use an infobox/note for context.",
		Fix:     "Add shape infobox, info, tip, or note with icon and subtitle.",
		Example: `shape info legend "Context" icon=info subtitle="Read left to right" at=0,2`,
	},
	CodeAnnotationBlocks: {
		Meaning: "A callout/note sits on the main connector flow.",
		Fix:     "Move annotation to top/bottom row or side margin column.",
	},
}

// Enrich fills summary, next_steps, render_ready, and per-issue examples.
func (r *Report) Enrich() {
	r.Agent = AgentMeta{
		Tool:        "sceno",
		Version:     version.Version,
		RenderReady: r.OK,
		Hint:        "Run `sceno docs guide --json` for full spec, shapes, icons, and workflow.",
	}

	if r.OK {
		r.Agent.Summary = "Spec is valid; safe to render."
		r.Agent.NextSteps = []string{
			"sceno advise -i " + quote(r.Input) + " --json",
			"sceno describe -i " + quote(r.Input) + " --json",
			"sceno render -i " + quote(r.Input) + " -o output/sceno",
		}
		if r.Stats.Slides > 1 {
			r.Agent.NextSteps = append(r.Agent.NextSteps,
				"sceno render -i "+quote(r.Input)+" -o output/deck.slides.html -format slides")
		}
		return
	}

	var parts []string
	if len(r.Errors) > 0 {
		parts = append(parts, itoa(len(r.Errors))+" error(s)")
	}
	if len(r.Warnings) > 0 {
		parts = append(parts, itoa(len(r.Warnings))+" warning(s)")
	}
	r.Agent.Summary = strings.Join(parts, ", ") + " — fix errors before render."

	for i := range r.Errors {
		r.enrichIssue(&r.Errors[i], i+1)
	}
	for i := range r.Warnings {
		r.enrichIssue(&r.Warnings[i], i+1)
	}

	r.Agent.NextSteps = buildNextSteps(*r)
}

func (r *Report) enrichIssue(iss *Issue, n int) {
	if iss.Fix == "" {
		if doc, ok := ErrorCatalog[iss.Code]; ok {
			iss.Fix = doc.Fix
		}
	}
	if iss.Example == "" {
		if doc, ok := ErrorCatalog[iss.Code]; ok && doc.Example != "" {
			iss.Example = doc.Example
		}
	}
}

func buildNextSteps(r Report) []string {
	var steps []string
	for i, e := range r.Errors {
		step := "Fix error " + itoa(i+1) + " (" + string(e.Code) + ")"
		if e.Message != "" {
			step += ": " + e.Message
		}
		if e.Fix != "" {
			step += " — " + e.Fix
		}
		steps = append(steps, step)
	}
	steps = append(steps, "Run: sceno validate -i "+quote(r.Input)+" --json")
	steps = append(steps, "When ok is true: sceno render -i "+quote(r.Input)+" -o output/sceno")
	return steps
}

func quote(s string) string {
	if s == "" {
		return "sceno.kdl"
	}
	if strings.ContainsAny(s, " \t") {
		return `"` + s + `"`
	}
	return s
}

func itoa(n int) string {
	if n == 0 {
		return "0"
	}
	var b [12]byte
	i := len(b)
	for n > 0 {
		i--
		b[i] = byte('0' + n%10)
		n /= 10
	}
	return string(b[i:])
}
