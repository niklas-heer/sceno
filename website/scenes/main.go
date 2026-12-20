// Command scenes writes every outcome the website's demo can show.
//
// The demo lets a visitor move one note in checkout.kdl and change its text. This
// program runs each of those edits, and each repair they lead to, through
// Sceno's own validation, repair check and SVG export. The browser only looks
// the results up.
package main

import (
	"encoding/base64"
	"encoding/json"
	"fmt"
	"math"
	"os"
	"regexp"
	"runtime"
	"strconv"
	"strings"
	"sync"

	"github.com/niklas-heer/sceno/internal/diag"
	"github.com/niklas-heer/sceno/internal/fonts"
	"github.com/niklas-heer/sceno/internal/model"
	"github.com/niklas-heer/sceno/internal/render"
	"github.com/niklas-heer/sceno/internal/repair"
	"github.com/niklas-heer/sceno/internal/starter"
	"github.com/niklas-heer/sceno/internal/validate"
)

const (
	target = "plan"
	step   = 24
	startX = 264
	startY = 96
	minX   = 24
	maxX   = 288
	minY   = 96
	maxY   = 432
)

// The second text is longer, so the same position can start to overlap.
var texts = []string{`Fraud check\nin May`, `Fraud check for large\norders from May`}

type edit struct {
	text, x, y int
}

func (e edit) key() string { return fmt.Sprintf("%d,%d,%d", e.text, e.x, e.y) }

type fix struct {
	Issue      int               `json:"issue"` // index into errors
	Properties map[string]string `json:"properties"`
	To         string            `json:"to,omitempty"`
	Move       [2]float64        `json:"move"` // measured by Sceno, in pixels
	OK         bool              `json:"ok"`
}

type warning struct {
	Code    diag.Code `json:"code"`
	Message string    `json:"message"`
}

type outcome struct {
	OK       bool         `json:"ok"`
	Score    float64      `json:"score"`
	Rect     model.Rect   `json:"rect"`
	Errors   []diag.Issue `json:"errors"`
	Warnings []warning    `json:"warnings"`
	Repairs  []fix        `json:"repairs"`
	Box      [4]float64   `json:"box"`
	SVG      []int        `json:"svg"` // indexes into pieces
}

type output struct {
	Clearance float64            `json:"clearance"`
	Step      int                `json:"step"`
	Start     string             `json:"start"`
	X         [2]int             `json:"x"`
	Y         [2]int             `json:"y"`
	Texts     []string           `json:"texts"`
	Source    string             `json:"source"`
	Box       [4]float64         `json:"box"` // fits every position a visitor can choose
	Pieces    []string           `json:"pieces"`
	Scenes    map[string]outcome `json:"scenes"`
	FontCSS   []string           `json:"fontCSS"`           // text around the embedded fonts
	Starter   string             `json:"starter,omitempty"` // build.mjs puts it in the page
}

var (
	viewBox = regexp.MustCompile(`viewBox="(\S+) (\S+) (\S+) (\S+)"`)
	line    = regexp.MustCompile(`(shape note plan )"[^"]*" x=\d+ y=\d+`)
)

func fail(err error) {
	if err != nil {
		fmt.Fprintln(os.Stderr, "scenes:", err)
		os.Exit(1)
	}
}

func main() {
	if len(os.Args) != 2 {
		fail(fmt.Errorf("usage: scenes CHECKOUT.kdl"))
	}
	source, err := os.ReadFile(os.Args[1])
	fail(err)
	if !line.Match(source) {
		fail(fmt.Errorf("%s has no line for %q with a text, x and y", os.Args[1], target))
	}
	if first := (edit{0, startX, startY}); string(apply(source, first)) != string(source) {
		fail(fmt.Errorf("%s does not start at %s", os.Args[1], first.key()))
	}
	style := fonts.SVGStyle()
	out := output{
		Step: step, Start: edit{0, startX, startY}.key(), X: [2]int{minX, maxX}, Y: [2]int{minY, maxY},
		Texts: texts, Source: string(source),
		Scenes: map[string]outcome{}, FontCSS: fontCSS(style),
	}
	left, top, right, bottom := math.Inf(1), math.Inf(1), math.Inf(-1), math.Inf(-1)
	pieces := map[string]int{}

	var todo []edit
	for text := range texts {
		for y := minY; y <= maxY; y += step {
			for x := minX; x <= maxX; x += step {
				todo = append(todo, edit{text, x, y})
			}
		}
	}
	// Every pass adds the positions that the previous pass's repairs lead to.
	for pass := 0; len(todo) > 0; pass++ {
		type answer struct {
			outcome outcome
			diagram model.Diagram
			next    []edit
		}
		answers := make([]answer, len(todo))
		var group sync.WaitGroup
		slots := make(chan struct{}, runtime.NumCPU())
		for i, e := range todo {
			group.Go(func() {
				slots <- struct{}{}
				defer func() { <-slots }()
				a := &answers[i]
				a.outcome, a.diagram, a.next = run(source, e)
			})
		}
		group.Wait()
		var next []edit
		for i, e := range todo {
			o := answers[i].outcome
			if pass == 0 && i == 0 {
				out.Clearance = answers[i].diagram.Gap / 2
			}
			// Render sequentially because the renderer shares a palette. Keep
			// the fonts out of the hundreds of intermediate drawings.
			svg := pageSVG(answers[i].diagram)
			o.Box = numbers(svg)
			if pass == 0 {
				left, top = min(left, o.Box[0]), min(top, o.Box[1])
				right, bottom = max(right, o.Box[0]+o.Box[2]), max(bottom, o.Box[1]+o.Box[3])
			}
			svg = strings.Replace(svg, "<defs>", "<defs>{{fonts}}", 1)
			for _, piece := range strings.SplitAfter(svg, ">") {
				if _, known := pieces[piece]; !known {
					pieces[piece] = len(out.Pieces)
					out.Pieces = append(out.Pieces, piece)
				}
				o.SVG = append(o.SVG, pieces[piece])
			}
			out.Scenes[e.key()] = o
			next = append(next, answers[i].next...)
		}
		todo = nil
		queued := map[edit]bool{}
		for _, e := range next {
			if _, done := out.Scenes[e.key()]; !done && !queued[e] {
				queued[e] = true
				todo = append(todo, e)
			}
		}
	}
	out.Box = [4]float64{left, top, right - left, bottom - top}

	example, err := starter.Source("service-architecture")
	fail(err)
	result, _, err := validate.EvaluateSource([]byte(example), "starter.kdl", validate.Options{FixCollisions: true})
	fail(err)
	out.Starter = pageSVG(result.Slides[0].Diagram)

	encoder := json.NewEncoder(os.Stdout)
	encoder.SetEscapeHTML(false)
	fail(encoder.Encode(out))
}

func pageSVG(d model.Diagram) string {
	return render.PolishedSVGWithOptions(d, render.SVGOptions{DropShadow: true, OmitFonts: true})
}

// run evaluates one edit and checks every repair Sceno suggests for it.
func run(source []byte, e edit) (o outcome, diagram model.Diagram, next []edit) {
	spec := apply(source, e)
	result, report, err := validate.EvaluateSource(spec, "checkout.kdl", validate.Options{FixCollisions: true})
	fail(err)
	o = outcome{OK: report.OK, Score: float64(result.MergedEval().Score), Errors: report.Errors, Warnings: []warning{}, Repairs: []fix{}}
	if o.Errors == nil {
		o.Errors = []diag.Issue{}
	}
	for _, w := range report.Warnings {
		o.Warnings = append(o.Warnings, warning{w.Code, w.Message})
	}
	diagram = result.Slides[0].Diagram
	for _, n := range diagram.Nodes {
		if n.ID == target {
			o.Rect = n.Rect
		}
	}
	for i, issue := range report.Errors {
		for _, r := range issue.Repairs {
			// Declaring an overlap intentional is the author's decision, so
			// Sceno's own preview does not apply it as a repair either.
			if r.Target != target || r.Properties["overlap"] != "" {
				continue
			}
			preview, err := repair.Preview(spec, repair.Request{
				SlideIndex: issue.SlideIndex, Target: r.Target, Properties: r.Properties, IssueID: repair.IssueID(issue),
			})
			fail(err)
			f := fix{Issue: i, Properties: r.Properties, OK: preview.Applicable}
			if f.OK {
				to := moved(e, r.Properties)
				if string(apply(source, to)) != preview.AfterSource {
					fail(fmt.Errorf("%s: the repair writes different source", e.key()))
				}
				for _, m := range preview.Moves {
					if m.Target != target {
						fail(fmt.Errorf("%s: the repair moves %s too", e.key(), m.Target))
					}
					f.Move = [2]float64{m.DX, m.DY}
				}
				f.To = to.key()
				next = append(next, to)
			}
			o.Repairs = append(o.Repairs, f)
		}
	}
	return o, diagram, next
}

// apply writes an edit the way a person would: only the shape's own line changes.
func apply(source []byte, e edit) []byte {
	return line.ReplaceAll(source, fmt.Appendf(nil, `${1}"%s" x=%d y=%d`, texts[e.text], e.x, e.y))
}

func moved(e edit, properties map[string]string) edit {
	for key, value := range properties {
		n, err := strconv.Atoi(value)
		fail(err)
		switch key {
		case "x":
			e.x = n
		case "y":
			e.y = n
		default:
			fail(fmt.Errorf("the demo cannot show a repair of %q", key))
		}
	}
	return e
}

func numbers(svg string) (box [4]float64) {
	for i, text := range viewBox.FindStringSubmatch(svg)[1:] {
		n, err := strconv.ParseFloat(text, 64)
		fail(err)
		box[i] = n
	}
	return box
}

// fontCSS returns the style element's text around its four embedded fonts, so
// the browser can rebuild an exported file from the separate font files.
func fontCSS(style string) []string {
	var parts []string
	for _, data := range [][]byte{fonts.RegularBytes(), fonts.MediumBytes(), fonts.SemiBoldBytes(), fonts.BoldBytes()} {
		before, after, found := strings.Cut(style, base64.StdEncoding.EncodeToString(data))
		if !found {
			fail(fmt.Errorf("the SVG style does not embed the expected fonts"))
		}
		parts = append(parts, before)
		style = after
	}
	return append(parts, style)
}
