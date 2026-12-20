// Package guide provides self-documentation for humans and AI agents.
package guide

import (
	"encoding/json"
	"fmt"
	"io"
	"sort"
	"strings"

	"github.com/niklas-heer/sceno/internal/diag"
	"github.com/niklas-heer/sceno/internal/icons"
	"github.com/niklas-heer/sceno/internal/model"
	"github.com/niklas-heer/sceno/internal/scene"
	"github.com/niklas-heer/sceno/internal/starter"
	"github.com/niklas-heer/sceno/internal/version"
)

// Document is the full machine-readable guide (sceno docs guide --json).
type Document struct {
	Tool           string                  `json:"tool"`
	Version        string                  `json:"version"`
	Description    string                  `json:"description"`
	Workflow       []string                `json:"workflow"`
	IterateLoop    []string                `json:"iterate_loop"`
	Commands       map[string]string       `json:"commands"`
	ErrorCodes     map[string]diag.CodeDoc `json:"error_codes"`
	Shapes         []string                `json:"shapes"`
	Icons          []string                `json:"icons"`
	IconCatalog    []icons.Entry           `json:"icon_catalog"`
	IconCategories []string                `json:"icon_categories"`
	IconTips       []string                `json:"icon_tips"`
	DiagramProps   map[string]string       `json:"diagram_properties"`
	ShapeProps     map[string]string       `json:"shape_properties"`
	EdgeProps      map[string]string       `json:"edge_properties"`
	SpecMinimal    string                  `json:"spec_minimal"`
	SpecSlides     string                  `json:"spec_slides"`
	CommonMistakes []string                `json:"common_mistakes"`
	BestPractices  []string                `json:"best_practices"`
	RenderFormats  []string                `json:"render_formats"`
	GoalsSummary   string                  `json:"goals_summary"`
	VisualRules    []scene.VisualRule      `json:"visual_rules"`
	StackModel     string                  `json:"stack_model"`
	DescribeOutput map[string]string       `json:"describe_output"`
	Templates      []starter.Template      `json:"templates"`
	Preview        map[string]string       `json:"preview"`
}

// JSON writes the agent guide.
func JSON(w io.Writer) error {
	enc := json.NewEncoder(w)
	enc.SetIndent("", "  ")
	return enc.Encode(Build())
}

// Markdown writes a readable guide for humans.
func Markdown(w io.Writer) error {
	d := Build()
	var b strings.Builder
	b.WriteString("# Sceno — agent guide\n\n")
	b.WriteString(d.Description + "\n\n")
	b.WriteString("## Workflow\n\n")
	for _, step := range d.Workflow {
		b.WriteString("1. " + step + "\n")
	}
	b.WriteString("\n## Iterate until valid\n\n")
	for _, step := range d.IterateLoop {
		b.WriteString("- " + step + "\n")
	}
	b.WriteString("\n## Commands\n\n")
	for _, k := range sortedKeys(d.Commands) {
		v := d.Commands[k]
		b.WriteString("- `" + k + "` — " + v + "\n")
	}
	b.WriteString("\n## Starter templates\n\nRun `sceno init --list --json` for metadata, or `sceno init --template NAME -o file.kdl` to create a file. Existing files require explicit `--force`.\n\n")
	for _, template := range d.Templates {
		fmt.Fprintf(&b, "- `%s` — %s\n", template.Name, template.Description)
	}
	b.WriteString("\n## Local preview\n\n")
	for _, key := range sortedKeys(d.Preview) {
		fmt.Fprintf(&b, "- **%s:** %s\n", key, d.Preview[key])
	}
	b.WriteString("\n## Describe geometry\n\n")
	for _, key := range sortedKeys(d.DescribeOutput) {
		b.WriteString("- `" + key + "` — " + d.DescribeOutput[key] + "\n")
	}
	b.WriteString("\n## Minimal spec\n\n```kdl\n")
	b.WriteString(d.SpecMinimal)
	b.WriteString("\n```\n\n## Slides spec\n\n```kdl\n")
	b.WriteString(d.SpecSlides)
	b.WriteString("\n```\n\n## Error codes\n\n")
	codes := make([]string, 0, len(d.ErrorCodes))
	for c := range d.ErrorCodes {
		codes = append(codes, c)
	}
	sort.Strings(codes)
	for _, c := range codes {
		doc := d.ErrorCodes[c]
		b.WriteString("### `" + c + "`\n")
		b.WriteString(doc.Meaning + "\n\n")
		b.WriteString("**Fix:** " + doc.Fix + "\n\n")
		if doc.Example != "" {
			b.WriteString("```kdl\n" + doc.Example + "\n```\n\n")
		}
	}
	b.WriteString("## Shapes\n\n")
	b.WriteString(strings.Join(d.Shapes, ", ") + "\n\n")
	b.WriteString("## Icons\n\n")
	b.WriteString("Run `sceno docs icons` for the full catalog (categories, suggested shapes, iconPos).\n\n")
	for _, tip := range d.IconTips {
		b.WriteString("- " + tip + "\n")
	}
	b.WriteString("\n")
	for _, cat := range d.IconCategories {
		fmt.Fprintf(&b, "### %s\n\n", cat)
		for _, e := range icons.ByCategory()[cat] {
			fmt.Fprintf(&b, "- `%s` — %s", e.ID, e.Use)
			if len(e.SuggestedShapes) > 0 {
				fmt.Fprintf(&b, " (shapes: %s)", strings.Join(e.SuggestedShapes, ", "))
			}
			b.WriteString("\n")
		}
		b.WriteString("\n")
	}
	b.WriteString("## Stack model\n\n")
	b.WriteString(d.StackModel + "\n\n")
	b.WriteString("## Visual rules\n\n")
	for _, r := range d.VisualRules {
		fmt.Fprintf(&b, "- **%s** (`%s`): %s\n", r.Name, r.ID, r.Description)
	}
	b.WriteString("\n## Best practices\n\n")
	for _, p := range d.BestPractices {
		b.WriteString("- " + p + "\n")
	}
	b.WriteString("\n## Common mistakes\n\n")
	for _, m := range d.CommonMistakes {
		b.WriteString("- " + m + "\n")
	}
	_, err := io.WriteString(w, b.String())
	return err
}

// Build returns the guide document.
func Build() Document {
	shapeList := model.AllShapes()
	sort.Strings(shapeList)
	iconList := icons.Names()
	sort.Strings(iconList)

	codes := make(map[string]diag.CodeDoc)
	for c, doc := range diag.ErrorCatalog {
		codes[string(c)] = doc
	}

	return Document{
		Tool:        "sceno",
		Version:     version.Version,
		Description: "Local-first declarative diagrams in KDL. One spec file → SVG, PNG, PDF, HTML, and slide decks. Optimized for AI edit/validate/render loops.",
		Workflow: []string{
			"sceno init -o sceno.kdl",
			"Edit sceno.kdl (KDL only — see spec_minimal)",
			"sceno validate -i sceno.kdl --json",
			"If ok is false: apply each errors[].fix and errors[].example, then validate again",
			"sceno advise -i sceno.kdl --json  (visual score + stack rules + recommendations)",
			"sceno describe -i sceno.kdl --json  (optional: spatial layout without viewing PNG)",
			"sceno render -i sceno.kdl -o output/sceno",
		},
		IterateLoop: []string{
			"Always run validate --json after editing the KDL file",
			"Read agent.next_steps and agent.summary in the JSON response",
			"For interactive work, sceno preview -i file.kdl watches saved changes; select findings to inspect source and preview supported repairs before Apply",
			"Run advise --json for visual design rules (whitespace, hierarchy, slide focus)",
			"Never invent shape kinds or icon names — use lists in this guide",
			"Grid coordinates must be 0–10000; numeric geometry must be finite with absolute magnitude at most 1000000",
			"Use rightOf, leftOf, above, below or near with a grid shape ID on this slide. Choose one relation or numbered coordinates. Use dx/dy for small nudges.",
			"For collisions, inspect geometry.bounds/overlap and try one repairs[] property edit before validating again",
			"Quote labels with spaces: title=\"My Platform\" not title=My Platform",
			"Use \\n inside quotes for line breaks: \"API\\nGateway\"",
			"Use info/tip/warning/infobox for callouts; iconPos=top-left for icons",
			"Edges only connect node ids defined in the same diagram or slide { } block",
			"Use sceno describe --json and inspect slides[n].engine.scene_stack for exact shape and content geometry; sceno docs stack explains the plane model",
			"Read slides[n].engine.spacing for measured clearance and padding; negative insets indicate overflow, and bounds-based gaps are not silhouette distances",
		},
		Commands: map[string]string{
			"sceno init [-o file.kdl]":     "Create a validated starter; --template selects a pattern, --list lists templates, --force replaces an existing file",
			"sceno preview -i file.kdl":    "Local live preview, source editing, geometry inspection, verified repair preview/apply/undo, and exports (--no-open, --port)",
			"sceno validate -i f --json":   "Check spec + layout; returns ok, errors, next_steps",
			"sceno advise -i f --json":     "Stack engine + visual design rules + recommendations (--ai for external CLI)",
			"sceno describe -i f --json":   "2D scene, exact silhouette/content geometry, routed edges, engine findings, and ascii_map",
			"sceno render -i f -o out":     "Export PNG by default; -format svg,pdf for more; --all for every format",
			"sceno render -format slides":  "HTML presentation (16:9 by default; slide=4x3 supported)",
			"sceno docs [--json]":          "Self-doc hub — guide, spec, goals, shapes, icons, errors, …",
			"sceno docs guide --json":      "Agent handbook — start here",
			"sceno docs spec":              "Full KDL specification",
			"sceno docs goals --json":      "Product mission and quality bar",
			"sceno docs shapes":            "Shape kinds and aliases",
			"sceno docs icons":             "Icon catalog",
			"sceno docs stack --json":      "Stack validation model + visual rules",
			"sceno docs validation --json": "validate + advise reference",
			"sceno docs errors --json":     "Error code repair catalog",
			"sceno version [--json]":       "Tool version and build metadata",
		},
		Templates: starter.List(),
		Preview: map[string]string{
			"start":             "sceno preview file.kdl opens an authenticated loopback browser session; --no-open prints its URL and --port chooses a port; Ctrl-C stops the session",
			"inspection":        "Select a node or finding for exact bounds, dimensions, measured spacing, and source lines; keyboard users can Tab to shapes and press Enter or Space; zoom buttons and 0 fit the canvas",
			"source":            "Edit in Source or your preferred editor. Ctrl/Cmd+S and Ctrl/Cmd+Enter save. Escape leaves the editor. If the file changes on disk, Sceno preserves the draft and flags the conflict.",
			"repairs":           "Review a repair shows exact before/after source, measured node movement, and re-evaluation before explicit Apply repair; only current engine-offered position, grid, nudge, or size edits qualify; the targeted issue must disappear without structural regressions, but unrelated findings may remain",
			"intentional_edits": "Labels, deletions, styling, and overlap=allow are edited explicitly in source rather than applied as automatic repairs",
			"undo":              "Undo change restores session source saves or repairs; external file changes invalidate pending repair proposals and Undo history",
			"invalid_source":    "Invalid source is saved for repair but never newly rendered; the last valid view is marked stale and geometry overlays are disabled",
			"exports":           "Export checks the visible revision and waits for structural issues to be resolved. SVG, PNG and HTML download the selected slide. PDF and slides include the entire deck. PNG supports up to 32000000 pixels and 32768 pixels per side. The preview disables PNG above either limit. Use SVG, PDF or smaller slides for larger diagrams.",
			"style":             "Preview is polished, including sources with sketch routing. CLI --style sketch uses a separate unframed SVG/PNG renderer with limited shape/icon/text parity; PDF, HTML, and framed slides remain polished",
		},
		DescribeOutput: map[string]string{
			"slides[n].engine.spacing":                                    "pixel measurements from computed geometry: bounds-based peer clearance, content padding, parent insets, canvas margins; also available per slide in advise",
			"slides[n].engine.spacing.pairs":                              "nearest-neighbor and below-clearance node pairs with signed gap_x/gap_y, rectangle distance (zero for overlap), and intentional-overlap status; shared spacing.required_clearance is half the diagram gap and applies on either axis; Euclidean distance is descriptive; inspect truncated before assuming completeness",
			"slides[n].engine.spacing.nodes":                              "signed top/right/bottom/left insets of content in writable and outer bounds, plus child bounds in their parent; negative means overflow",
			"slides[n].engine.scene_stack.planes.*[]":                     "semantic paint-plane items with exact computed geometry",
			"slides[n].engine.scene_stack.planes.*[].outline":             "sampled visible silhouette used by shape-aware measurement",
			"slides[n].engine.scene_stack.planes.*[].internal_lines":      "visible seams, folds, rims, or disjoint figure strokes",
			"slides[n].engine.scene_stack.planes.*[].writable_bounds":     "border- and seam-safe rectangle available to icon and text",
			"slides[n].engine.scene_stack.planes.*[].effective_font_size": "largest readable font selected for the writable region",
			"slides[n].engine.scene_stack.planes.*[].content":             "exact icon, title, and subtitle bounds",
			"slides[n].edges[].route":                                     "step-by-step connector route derived from rendered points",
			"slides[n].visual_problems":                                   "findings with exact geometry and candidate repairs",
		},
		ErrorCodes:     codes,
		Shapes:         append(shapeList, "code (lang=, source=) — syntax-highlighted block for slides"),
		Icons:          iconList,
		IconCatalog:    icons.Catalog(),
		IconCategories: icons.Categories(),
		IconTips:       icons.DocTips(),
		DiagramProps: map[string]string{
			"title":      "Diagram title (quoted if spaces)",
			"subtitle":   "Subtitle under title",
			"layout":     "auto (default), hybrid (grid plus fixed x,y), free (x,y on every shape)",
			"style":      "polished (default), sketch",
			"gap":        "Spacing between nodes (default 28)",
			"padding":    "Canvas padding (default 20)",
			"slide":      "16x9 or 4x3 — frame exports as presentation slides",
			"theme":      "light or dark — colors for slides/SVG/HTML",
			"background": "transparent — no canvas fill (PNG/SVG overlays)",
			"foreground": "Override text color with a CSS color literal",
			"card":       "Override card/surface color",
			"border":     "Override border color",
			"muted":      "Override muted surface color",
			"accent":     "Override accent color",
			"var.NAME":   "custom theme variable (e.g. var.card=#18181b)",
		},
		ShapeProps: map[string]string{
			"icon":     "Catalog icon name",
			"fontSize": "Preferred label size in pixels. Sceno can shrink the text to fit the shape.",
			"iconPos":  "Icon placement: top-left (default inline), top, top-right, center, bottom-left, bottom, bottom-right",
			"fill":     "Background color (CSS)",
			"stroke":   "Border color (CSS)",
			"accent":   "Callout stripe color (CSS)",
			"subtitle": "Second line of text",
			"layer":    "Column index (auto layout)",
			"row":      "Row within column",
			"at":       "Shorthand layer,row e.g. at=1,2",
			"rightOf":  "First free grid slot to the right of a shape on this slide, e.g. rightOf=api",
			"leftOf":   "First free grid slot to the left of a shape in the same row",
			"above":    "First free grid slot above a shape in the same column",
			"below":    "First free grid slot below a shape in the same column",
			"near":     "Try right, below, left and above the named shape, then repeat one step farther out",
			"w, h":     "Minimum width/height (auto-expands for text)",
			"x, y":     "Absolute position; set both (hybrid/free placement)",
			"dx, dy":   "Post-layout nudge in pixels; keeps the auto-layout slot",
			"overlap":  "allow for intentional overlap; source order controls front/back within a semantic plane",
			"parent":   "Parent lane/container id",
			"lang":     "Code language (go, json, yaml, bash, kdl)",
			"source":   "Code body for shape code (use \\n)",
		},
		EdgeProps: map[string]string{
			"label":             "Text on the connector (quoted string or label=\"...\")",
			"fromSide / toSide": "auto, top, right, bottom, left",
			"dashed":            "true for dashed line",
			"color":             "Connector color (CSS)",
		},
		SpecMinimal: `diagram title="My Platform" layout=auto style=polished gap=32 padding=24 {

  shape actor ops "Operators"
  shape box api "API Gateway" icon=api rightOf=ops
  shape cylinder db "Database" icon=database below=api

  edge ops -> api fromSide=right toSide=left label="requests"
  edge api -> db "SQL"
}`,
		SpecSlides: `diagram title="Talk" slide=16x9 layout=auto gap=36 {

  slide "Overview" {
    shape callout note "Summary" icon=info at=0,0
  }

  slide "Architecture" {
    shape box api "API" icon=api layer=1
    shape box db "DB" icon=database layer=2
    edge api -> db
  }
}`,
		GoalsSummary: "Run sceno docs goals for mission, quality bar, and ecosystem best practices (d2, Mermaid, Excalidraw, slides, theming, scene analysis).",
		BestPractices: []string{
			"Spec is source of truth — never hand-tweak exports; change KDL and re-render",
			"Validate → describe → render (agents: use --json on validate and describe)",
			"For shape text, trust writable_bounds and effective_font_size rather than the outer bbox; text_overflow reports exact shape/content geometry",
			"For decks, advise slides[] retains each slide's full engine; engine_slide_index identifies the lowest-score slide behind top-level geometry, and merged findings carry slide_index",
			"Set fromSide/toSide when edges cross nodes; increase gap for dense diagrams",
			"Use theme=dark for slide decks; background=transparent for embed overlays",
			"Group related nodes in columns (layer/at); avoid single-node orphan columns when possible",
			"Use polished output for cross-format architecture fidelity; sketch routing is available, but CLI --style sketch has a separate unframed SVG/PNG renderer with limited shape/icon/text parity",
			"Slides: one slide block per screen; mix sceno shapes and code blocks as needed",
			"Use infobox, info, tip, warning, or note for callouts — accent stripe + subtitle",
			"Pair icons with shape kind: database→cylinder, cloud→cloud; sceno docs icons for pairings",
			"Run sceno advise --json for stack-plane validation and visual design recommendations",
			"Prefer dx/dy for small feedback-driven adjustments; switch only breakout elements to x/y with layout=hybrid",
			"Use overlap=allow sparingly and only when the overlap is part of the composition",
		},
		CommonMistakes: []string{
			"Using YAML/JSON — only .kdl is accepted",
			"title=My Platform without quotes — use title=\"My Platform\"",
			"edge to missing node — define shape before edge in the same block",
			"layout=free without x= and y= on every shape",
			"setting only x or only y — fixed placement always requires both coordinates",
			"icon=unknown — run sceno docs icons --json (catalog has categories + suggested shapes)",
			"icon on every node in a dense slide — pick one icon per focal component",
			"Shapes only in slide { } but edges reference ids from another slide",
			"Duplicate node ids in the same diagram or slide",
		},
		RenderFormats: []string{"png (default without a recognized output extension)", "svg", "pdf", "html", "slides", "all", "comma-separated: png,svg,pdf"},
		VisualRules:   scene.VisualRulesCatalog,
		StackModel:    scene.StackModelDescription(),
	}
}
