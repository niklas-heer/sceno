package validate

import (
	"fmt"
	"math/rand"
	"strings"
	"testing"

	"github.com/niklas-heer/sceno/internal/diag"
)

// Skip connections (a -> c past b) are the simplest case where the only
// clean route bends around a blocker. They used to run straight through b.
func TestAutoLayoutRoutesSkipEdgesAroundBlockers(t *testing.T) {
	for name, body := range map[string]string{
		"row":           "shape box a \"A\" at=0,0\nshape box b \"B\" at=1,0\nshape box c \"C\" at=2,0\nedge a -> c",
		"column":        "shape box a \"A\" at=0,0\nshape box b \"B\" at=0,1\nshape box c \"C\" at=0,2\nedge a -> c",
		"column upward": "shape box a \"A\" at=0,0\nshape box b \"B\" at=0,1\nshape box c \"C\" at=0,2\nedge c -> a",
	} {
		t.Run(name, func(t *testing.T) {
			src := "diagram title=\"Skip\" layout=auto {\n" + body + "\n}\n"
			_, report, _ := EvaluateSource([]byte(src), "skip.kdl", Options{FixCollisions: true})
			if !report.OK {
				t.Fatalf("errors: %+v", report.Errors)
			}
			for _, w := range report.Warnings {
				if w.Code == diag.CodeEdgeHidden || w.Code == diag.CodeEdgeSideMismatch {
					t.Fatalf("unexpected %s: %s", w.Code, w.Message)
				}
			}
		})
	}
}

// Auto layout promises that ordinary shapes neither overlap nor get crossed
// by connectors. Random grids with shared slots, fixed sizes, multiline
// labels, and labeled edges exercise collision resolution and routing.
func TestAutoLayoutNeverCrossesNodes(t *testing.T) {
	kinds := []string{"box", "ellipse", "textbox", "note", "info", "diamond", "hexagon", "octagon", "cylinder", "cloud", "document", "parallelogram", "pill", "warning"}
	words := []string{"API", "Gateway", "Postgres", "Queue", "Worker", "Billing service", "Kubernetes cluster", "Very long component name here", "x"}
	rng := rand.New(rand.NewSource(7))
	cases := 150
	if testing.Short() {
		cases = 30
	}
	for iter := 0; iter < cases; iter++ {
		var b strings.Builder
		fmt.Fprintf(&b, "diagram title=\"Case %d\" layout=auto {\n", iter)
		n := 2 + rng.Intn(10)
		for i := 0; i < n; i++ {
			label := words[rng.Intn(len(words))]
			if rng.Intn(4) == 0 {
				label += `\n` + words[rng.Intn(len(words))]
			}
			fmt.Fprintf(&b, "  shape %s n%d %q at=%d,%d", kinds[rng.Intn(len(kinds))], i, label, rng.Intn(4), rng.Intn(4))
			if rng.Intn(5) == 0 {
				fmt.Fprintf(&b, " w=%d h=%d", 60+rng.Intn(200), 40+rng.Intn(120))
			}
			b.WriteString("\n")
		}
		for e := 0; e < rng.Intn(n+2); e++ {
			from, to := rng.Intn(n), rng.Intn(n)
			if from == to {
				continue
			}
			fmt.Fprintf(&b, "  edge n%d -> n%d", from, to)
			if rng.Intn(3) == 0 {
				fmt.Fprintf(&b, " label=%q", words[rng.Intn(len(words))])
			}
			b.WriteString("\n")
		}
		b.WriteString("}\n")
		src := strings.ReplaceAll(b.String(), `\\n`, `\n`)
		_, report, err := EvaluateSource([]byte(src), "random.kdl", Options{FixCollisions: true})
		if err != nil && len(report.Errors) == 0 {
			t.Fatalf("case %d: %v\n%s", iter, err, src)
		}
		for _, issue := range report.Errors {
			if issue.Code == diag.CodeCollision || issue.Code == diag.CodeEdgeCollision || issue.Code == diag.CodeParse {
				t.Fatalf("case %d: %s: %s\n%s", iter, issue.Code, issue.Message, src)
			}
		}
	}
}
