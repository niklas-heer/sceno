package docs

import (
	"encoding/json"
	"fmt"
	"io"
	"sort"
	"strings"

	"github.com/niklas-heer/sceno/internal/diag"
	"github.com/niklas-heer/sceno/internal/guide"
	"github.com/niklas-heer/sceno/internal/icons"
	"github.com/niklas-heer/sceno/internal/model"
	"github.com/niklas-heer/sceno/internal/scene"
	"github.com/niklas-heer/sceno/internal/version"
)

// Topic is a documentation section.
type Topic string

const (
	TopicGuide        Topic = "guide"
	TopicSpec         Topic = "spec"
	TopicGoals        Topic = "goals"
	TopicPractices    Topic = "practices"
	TopicVisual       Topic = "visual"
	TopicStack        Topic = "stack"
	TopicValidation   Topic = "validation"
	TopicShapes       Topic = "shapes"
	TopicIcons        Topic = "icons"
	TopicErrors       Topic = "errors"
	TopicArchitecture Topic = "architecture"
)

// AllTopics lists available doc topics in display order.
var AllTopics = []Topic{
	TopicGuide, TopicArchitecture, TopicSpec, TopicGoals, TopicPractices, TopicVisual, TopicStack, TopicValidation,
	TopicShapes, TopicIcons, TopicErrors,
}

// Catalog is the machine-readable index (sceno docs --json with no topic).
type Catalog struct {
	Tool        string            `json:"tool"`
	Version     string            `json:"version"`
	Description string            `json:"description"`
	StartHere   string            `json:"start_here"`
	Topics      map[string]string `json:"topics"`
	Commands    map[string]string `json:"commands"`
}

// PracticesDoc is best-practices for agents.
type PracticesDoc struct {
	Tool           string             `json:"tool"`
	Version        string             `json:"version"`
	Workflow       []string           `json:"workflow"`
	IterateLoop    []string           `json:"iterate_loop"`
	BestPractices  []string           `json:"best_practices"`
	CommonMistakes []string           `json:"common_mistakes"`
	RenderFormats  []string           `json:"render_formats"`
	StackModel     string             `json:"stack_model"`
	VisualRules    []scene.VisualRule `json:"visual_rules"`
}

// StackDoc is the stack validation model for agents.
type StackDoc struct {
	Tool        string             `json:"tool"`
	Version     string             `json:"version"`
	StackModel  string             `json:"stack_model"`
	VisualRules []scene.VisualRule `json:"visual_rules"`
	Markdown    string             `json:"markdown"`
	Commands    map[string]string  `json:"commands"`
}

// ValidationDoc summarizes validation and advise for agents.
type ValidationDoc struct {
	Tool            string                  `json:"tool"`
	Version         string                  `json:"version"`
	ValidateCommand string                  `json:"validate_command"`
	AdviseCommand   string                  `json:"advise_command"`
	ErrorCodes      map[string]diag.CodeDoc `json:"error_codes"`
	VisualRules     []scene.VisualRule      `json:"visual_rules"`
	StackModel      string                  `json:"stack_model"`
}

// VisualDoc is the measurable visual quality contract used by layout and review.
type VisualDoc struct {
	Tool       string             `json:"tool"`
	Version    string             `json:"version"`
	Principles []string           `json:"principles"`
	Metrics    map[string]string  `json:"metrics"`
	Rules      []scene.VisualRule `json:"rules"`
	ReviewLoop []string           `json:"review_loop"`
}

// ShapesDoc lists shape kinds.
type ShapesDoc struct {
	Tool    string            `json:"tool"`
	Version string            `json:"version"`
	Shapes  []string          `json:"shapes"`
	Usage   string            `json:"usage"`
	Props   map[string]string `json:"shape_properties,omitempty"`
	Notes   []string          `json:"notes,omitempty"`
}

// IconsDoc is the full icon catalog for authoring and CLI discovery.
type IconsDoc struct {
	Tool       string                   `json:"tool"`
	Version    string                   `json:"version"`
	Usage      string                   `json:"usage"`
	IconPos    []string                 `json:"icon_pos"`
	Tips       []string                 `json:"tips"`
	Categories []string                 `json:"categories"`
	Icons      []icons.Entry            `json:"icons"`
	ByCategory map[string][]icons.Entry `json:"by_category"`
	Names      []string                 `json:"names"`
}

// ErrorsDoc is the full error catalog for repair loops.
type ErrorsDoc struct {
	Tool       string                  `json:"tool"`
	Version    string                  `json:"version"`
	ErrorCodes map[string]diag.CodeDoc `json:"error_codes"`
}

// WriteCatalogJSON writes the docs index.
func WriteCatalogJSON(w io.Writer) error {
	enc := json.NewEncoder(w)
	enc.SetIndent("", "  ")
	return enc.Encode(BuildCatalog())
}

// BuildCatalog returns the docs index (from guide catalog — single source of truth).
func BuildCatalog() Catalog {
	return Catalog{
		Tool:        "sceno",
		Version:     version.Version,
		Description: "Self-documenting CLI — documentation generated from code at runtime.",
		StartHere:   "sceno docs guide --json",
		Topics:      guide.TopicDescriptions(),
		Commands:    guide.DocsCatalogCommands(),
	}
}

// WriteHumanUsage prints available topics.
func WriteHumanUsage(w io.Writer) {
	c := BuildCatalog()
	fmt.Fprintf(w, "sceno docs — self-documentation for humans and AI agents\n\n")
	fmt.Fprintln(w, "Start here: sceno docs guide --json")
	fmt.Fprintln(w, "")
	fmt.Fprintln(w, "Topics:")
	for _, t := range AllTopics {
		fmt.Fprintf(w, "  %-14s %s\n", t, c.Topics[string(t)])
	}
	fmt.Fprintln(w, "")
	fmt.Fprintln(w, "Usage: sceno docs TOPIC [--json]")
	fmt.Fprintln(w, "       sceno docs --json          (topic catalog)")
}

// Run writes documentation for a topic.
func Run(topic string, jsonOut bool, w io.Writer) error {
	t := Topic(strings.ToLower(strings.TrimSpace(topic)))
	if topic == "" {
		if jsonOut {
			return WriteCatalogJSON(w)
		}
		WriteHumanUsage(w)
		return nil
	}
	switch t {
	case TopicGuide:
		if jsonOut {
			return guide.JSON(w)
		}
		return guide.Markdown(w)
	case TopicArchitecture:
		if jsonOut {
			return writeArchitectureJSON(w)
		}
		return writeArchitectureMarkdown(w)
	case TopicSpec:
		if jsonOut {
			return writeSpecJSON(w)
		}
		_, err := io.WriteString(w, guide.RenderSpecMarkdown())
		return err
	case TopicGoals:
		if jsonOut {
			return writeGoalsJSON(w)
		}
		_, err := io.WriteString(w, guide.RenderGoalsMarkdown())
		return err
	case TopicPractices:
		if jsonOut {
			return writePracticesJSON(w)
		}
		return writePracticesMarkdown(w)
	case TopicVisual:
		if jsonOut {
			return writeVisualJSON(w)
		}
		return writeVisualMarkdown(w)
	case TopicStack:
		if jsonOut {
			return writeStackJSON(w)
		}
		_, err := io.WriteString(w, guide.RenderStackMarkdown())
		return err
	case TopicValidation:
		if jsonOut {
			return writeValidationJSON(w)
		}
		return writeValidationMarkdown(w)
	case TopicShapes:
		if jsonOut {
			return writeShapesJSON(w)
		}
		return writeShapesHuman(w)
	case TopicIcons:
		if jsonOut {
			return writeIconsJSON(w)
		}
		return writeIconsHuman(w)
	case TopicErrors:
		if jsonOut {
			return writeErrorsJSON(w)
		}
		_, err := io.WriteString(w, guide.RenderErrorsMarkdown())
		return err
	default:
		return fmt.Errorf("unknown docs topic %q — run sceno docs for topics", topic)
	}
}

func buildVisualDoc() VisualDoc {
	return VisualDoc{
		Tool: "sceno", Version: version.Version,
		Principles: []string{
			"Hierarchy first: title, primary flow, supporting detail, then chrome.",
			"Whitespace must be intentional: reserve a header band, keep outer insets balanced, and avoid stranded empty canvas.",
			"Derive writable space from the visible silhouette, centered border stroke, and internal seams; fit icon and text inside that region.",
			"Choose the largest readable font that fits the writable region; never shrink automatic text below 10px.",
			"Treat icon and text as one content group; default inline when they fit and stack only for deliberate tall cards.",
			"Connectors should be direct, orthogonal, obstacle-free, and long enough to read before the arrowhead.",
			"Labels belong on clear connector spans and must not consume the complete shaft or overlap other labels.",
			"Prefer consistent alignment, restrained color, and one dominant reading direction per view.",
		},
		Metrics: map[string]string{
			"content_grid":                 "4px",
			"shape_border_clearance":       "6px inside the visible border after accounting for its centered stroke width",
			"minimum_automatic_font_size":  "10px readability floor",
			"header_to_content_min":        "36px after subtitle baseline",
			"canvas_side_bottom_extra":     "20px plus diagram padding",
			"inline_icon_text_gap":         "12px",
			"edge_label_visible_run":       "18px on each side",
			"arrowhead_depth":              "9px",
			"minimum_target_approach":      "27px straight run including arrowhead",
			"measured_spacing":             "slides[n].engine.spacing: px, axis-aligned node bounds; signed padding, explicit truncation, and overlap exemptions",
			"minimum_node_clearance":       "half the diagram gap, measured on each axis; at least one axis must meet it",
			"recommended_primary_elements": "15 or fewer per view",
		},
		Rules: scene.VisualRulesCatalog,
		ReviewLoop: []string{
			"validate until ok=true; geometry errors block rendering",
			"advise and resolve every collision, edge crossing, hidden edge, detached arrow, and label overlap",
			"describe and inspect slides[n].engine.scene_stack: outline, internal_lines, writable_bounds, effective_font_size, content boxes, routes, and ascii_map",
			"inspect slides[n].engine.spacing for actual gaps and padding; negative insets mean overflow; inspect truncated before treating pair feedback as complete",
			"render every target format and visually sample dense, vertical, dark, icon-heavy, and hybrid cases",
			"regenerate the complete corpus and reject new visual findings or score regressions",
		},
	}
}

func writeVisualJSON(w io.Writer) error {
	enc := json.NewEncoder(w)
	enc.SetIndent("", "  ")
	return enc.Encode(buildVisualDoc())
}

func writeVisualMarkdown(w io.Writer) error {
	doc := buildVisualDoc()
	var b strings.Builder
	b.WriteString("# Sceno — visual quality contract\n\n## Principles\n\n")
	for _, principle := range doc.Principles {
		b.WriteString("- " + principle + "\n")
	}
	b.WriteString("\n## Metrics\n\n")
	keys := make([]string, 0, len(doc.Metrics))
	for key := range doc.Metrics {
		keys = append(keys, key)
	}
	sort.Strings(keys)
	for _, key := range keys {
		fmt.Fprintf(&b, "- `%s`: %s\n", key, doc.Metrics[key])
	}
	b.WriteString("\n## Review loop\n\n")
	for i, step := range doc.ReviewLoop {
		fmt.Fprintf(&b, "%d. %s\n", i+1, step)
	}
	_, err := io.WriteString(w, b.String())
	return err
}

// GoalsDoc is the product mission and quality bar (sceno docs goals --json).
type GoalsDoc struct {
	Tool          string                 `json:"tool"`
	Version       string                 `json:"version"`
	Mission       string                 `json:"mission"`
	ProductGoals  []string               `json:"product_goals"`
	Ecosystem     []guide.EcosystemEntry `json:"ecosystem"`
	LayoutRules   []string               `json:"layout_rules"`
	AgentWorkflow []string               `json:"agent_workflow"`
	Conventions   []string               `json:"conventions"`
	NonGoals      []string               `json:"non_goals"`
	QualityBar    []guide.QualityEntry   `json:"quality_bar"`
	Principles    []string               `json:"principles"`
}

func writeGoalsJSON(w io.Writer) error {
	g := guide.BuildGoals()
	doc := GoalsDoc{
		Tool:          "sceno",
		Version:       version.Version,
		Mission:       g.Mission,
		ProductGoals:  g.ProductGoals,
		Ecosystem:     g.Ecosystem,
		LayoutRules:   g.LayoutRules,
		AgentWorkflow: g.AgentWorkflow,
		Conventions:   g.Conventions,
		NonGoals:      g.NonGoals,
		QualityBar:    g.QualityBar,
		Principles:    g.Principles,
	}
	enc := json.NewEncoder(w)
	enc.SetIndent("", "  ")
	return enc.Encode(doc)
}

func writeSpecJSON(w io.Writer) error {
	out := map[string]string{
		"tool":    "sceno",
		"version": version.Version,
		"format":  "kdl",
		"spec":    guide.RenderSpecMarkdown(),
	}
	enc := json.NewEncoder(w)
	enc.SetIndent("", "  ")
	return enc.Encode(out)
}

func writePracticesJSON(w io.Writer) error {
	g := guide.Build()
	doc := PracticesDoc{
		Tool:           "sceno",
		Version:        version.Version,
		Workflow:       g.Workflow,
		IterateLoop:    g.IterateLoop,
		BestPractices:  g.BestPractices,
		CommonMistakes: g.CommonMistakes,
		RenderFormats:  g.RenderFormats,
		StackModel:     g.StackModel,
		VisualRules:    g.VisualRules,
	}
	enc := json.NewEncoder(w)
	enc.SetIndent("", "  ")
	return enc.Encode(doc)
}

func writeStackJSON(w io.Writer) error {
	g := guide.Build()
	doc := StackDoc{
		Tool:        "sceno",
		Version:     version.Version,
		StackModel:  g.StackModel,
		VisualRules: scene.VisualRulesCatalog,
		Markdown:    guide.RenderStackMarkdown(),
		Commands: map[string]string{
			"sceno advise -i f --json":   "Visual score + stack planes + rule findings",
			"sceno describe -i f --json": "Includes scene.stack and slides[n].engine",
			"sceno validate -i f --json": "Blocking errors + stack rule warnings",
			"sceno advise -i f --ai":     "Optional: SCENO_AI_CMD external CLI review",
		},
	}
	enc := json.NewEncoder(w)
	enc.SetIndent("", "  ")
	return enc.Encode(doc)
}

func writeValidationJSON(w io.Writer) error {
	g := guide.Build()
	codes := make(map[string]diag.CodeDoc, len(diag.ErrorCatalog))
	for c, doc := range diag.ErrorCatalog {
		codes[string(c)] = doc
	}
	doc := ValidationDoc{
		Tool:            "sceno",
		Version:         version.Version,
		ValidateCommand: "sceno validate -i FILE --json",
		AdviseCommand:   "sceno advise -i FILE --json [--ai] [--ai-cmd CMD]",
		ErrorCodes:      codes,
		VisualRules:     scene.VisualRulesCatalog,
		StackModel:      g.StackModel,
	}
	enc := json.NewEncoder(w)
	enc.SetIndent("", "  ")
	return enc.Encode(doc)
}

func writeValidationMarkdown(w io.Writer) error {
	g := guide.Build()
	var b strings.Builder
	b.WriteString("# Sceno — validation & advise\n\n")
	b.WriteString("## Stack model\n\n")
	b.WriteString(g.StackModel + "\n\n")
	b.WriteString("## Commands\n\n")
	b.WriteString("- `sceno validate -i FILE --json` — blocking errors + warnings + recommendations\n")
	b.WriteString("- Edge render checks (same math as export): `arrow_detached`, `arrowhead_cluster`, `edge_label_chrome_overlap`, `edge_label_overlap`, `edge_label_off_axis`\n")
	b.WriteString("- Icon rule (`icons`): catalog names only, label clearance, iconPos hints — `sceno docs icons --json`\n")
	b.WriteString("- `sceno advise -i FILE --json` — visual score, stack planes, rule findings\n")
	b.WriteString("- `sceno advise -i FILE --ai` — optional external AI CLI (`SCENO_AI_CMD`)\n\n")
	b.WriteString("## Visual rules\n\n")
	for _, r := range scene.VisualRulesCatalog {
		fmt.Fprintf(&b, "- **%s** (%s): %s\n", r.Name, r.ID, r.Description)
	}
	b.WriteString("\nSee `sceno docs errors --json` for all error codes.\n")
	_, err := io.WriteString(w, b.String())
	return err
}

func writePracticesMarkdown(w io.Writer) error {
	g := guide.Build()
	var b strings.Builder
	b.WriteString("# Sceno — best practices\n\n")
	b.WriteString("## Workflow\n\n")
	for i, step := range g.Workflow {
		fmt.Fprintf(&b, "%d. %s\n", i+1, step)
	}
	b.WriteString("\n## Iterate until valid\n\n")
	for _, step := range g.IterateLoop {
		b.WriteString("- " + step + "\n")
	}
	b.WriteString("\n## Stack model\n\n")
	b.WriteString(g.StackModel + "\n\n")
	b.WriteString("## Best practices\n\n")
	for _, p := range g.BestPractices {
		b.WriteString("- " + p + "\n")
	}
	b.WriteString("\n## Common mistakes\n\n")
	for _, m := range g.CommonMistakes {
		b.WriteString("- " + m + "\n")
	}
	b.WriteString("\n## Export formats\n\n")
	b.WriteString(strings.Join(g.RenderFormats, ", ") + "\n")
	_, err := io.WriteString(w, b.String())
	return err
}

func writeShapesJSON(w io.Writer) error {
	shapes := model.AllShapes()
	sort.Strings(shapes)
	g := guide.Build()
	doc := ShapesDoc{
		Tool:    "sceno",
		Version: version.Version,
		Shapes:  shapes,
		Usage:   `shape KIND id "Label" props...`,
		Props:   g.ShapeProps,
		Notes:   guide.ShapeNotes(),
	}
	enc := json.NewEncoder(w)
	enc.SetIndent("", "  ")
	return enc.Encode(doc)
}

func writeShapesHuman(w io.Writer) error {
	fmt.Fprintln(w, `Shapes (use as: shape KIND id "Label" ...):`)
	for _, e := range guide.ShapeCatalog() {
		alias := ""
		if len(e.Aliases) > 0 {
			alias = " (" + strings.Join(e.Aliases, ", ") + ")"
		}
		fmt.Fprintf(w, "  %-14s %s%s\n", e.Kind, e.Use, alias)
	}
	fmt.Fprintln(w, "")
	for _, n := range guide.ShapeNotes() {
		fmt.Fprintln(w, " ", n)
	}
	return nil
}

func writeIconsJSON(w io.Writer) error {
	doc := IconsDoc{
		Tool:       "sceno",
		Version:    version.Version,
		Usage:      "Add icon=name on shape lines; pair with shape kind (database→cylinder, cloud→cloud).",
		IconPos:    []string{"top-left", "top", "top-right", "center", "bottom-left", "bottom", "bottom-right"},
		Tips:       icons.DocTips(),
		Categories: icons.Categories(),
		Icons:      icons.Catalog(),
		ByCategory: icons.ByCategory(),
		Names:      icons.Names(),
	}
	enc := json.NewEncoder(w)
	enc.SetIndent("", "  ")
	return enc.Encode(doc)
}

func writeIconsHuman(w io.Writer) error {
	fmt.Fprintln(w, "Sceno icon catalog — use icon=<id> on shape lines")
	fmt.Fprintln(w)
	fmt.Fprintln(w, "Placement (iconPos=):")
	for _, p := range []string{"top-left (default inline)", "top", "top-right", "center", "bottom-left", "bottom", "bottom-right"} {
		fmt.Fprintln(w, " ", p)
	}
	fmt.Fprintln(w)
	fmt.Fprintln(w, "Tips:")
	for _, tip := range icons.DocTips() {
		fmt.Fprintln(w, " -", tip)
	}
	fmt.Fprintln(w)
	for _, cat := range icons.Categories() {
		fmt.Fprintf(w, "## %s\n\n", cat)
		for _, e := range icons.ByCategory()[cat] {
			shapes := ""
			if len(e.SuggestedShapes) > 0 {
				shapes = " — shapes: " + strings.Join(e.SuggestedShapes, ", ")
			}
			pos := ""
			if e.DefaultIconPos != "" {
				pos = " — iconPos=" + e.DefaultIconPos
			}
			fmt.Fprintf(w, "  %-12s %s%s%s\n", e.ID, e.Use, shapes, pos)
		}
		fmt.Fprintln(w)
	}
	return nil
}

func writeErrorsJSON(w io.Writer) error {
	codes := make(map[string]diag.CodeDoc, len(diag.ErrorCatalog))
	for c, doc := range diag.ErrorCatalog {
		codes[string(c)] = doc
	}
	doc := ErrorsDoc{Tool: "sceno", Version: version.Version, ErrorCodes: codes}
	enc := json.NewEncoder(w)
	enc.SetIndent("", "  ")
	return enc.Encode(doc)
}
