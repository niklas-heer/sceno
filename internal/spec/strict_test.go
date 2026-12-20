package spec

import (
	"reflect"
	"strings"
	"testing"
)

// loadAndValidate mirrors the validate command: parse, then spec checks.
func loadAndValidate(src string) (string, bool) {
	s, err := LoadKDL([]byte(src))
	if err != nil {
		return err.Error(), false
	}
	var messages []string
	for _, issue := range Validate(s) {
		messages = append(messages, issue.Message)
	}
	return strings.Join(messages, "; "), len(messages) == 0
}

// Malformed source used to be silently dropped or replaced with a default,
// so the diagram rendered something other than what was written.
func TestMalformedSourceIsReportedInsteadOfSilentlyIgnored(t *testing.T) {
	cases := []struct {
		name, body, want string
	}{
		{"misspelled diagram option", "layuot=free", `unknown diagram property "layuot"`},
		{"misspelled style", `shape box a "A" stoke=red`, `unknown shape property "stoke"`},
		{"misspelled edge label", `edge a -> b lable="Data"`, `unknown edge property "lable"`},
		{"invalid transparency", "transparent=maybe", "transparent must be true or false"},
		{"fractional at", `shape box a "A" at=1.5,0`, `at must be LAYER,ROW with integers`},
		{"non-numeric at", `shape box a "A" at=one,two`, `at must be LAYER,ROW`},
		{"three-part at", `shape box a "A" at=1,2,3`, `at must be LAYER,ROW`},
		{"fractional layer", `shape box a "A" layer=1.7`, `layer must be an integer from 0 through 10000`},
		{"word row", `shape box a "A" row=top`, `row must be an integer`},
		{"word x", `shape note a "A" x=abc y=10`, `x must be a number, got "abc"`},
		{"word width", `shape box a "A" at=0,0 w=wide`, `w must be a number`},
		{"bool fontSize", `shape box a "A" at=0,0 fontSize=true`, `fontSize must be a number, got true`},
		{"overflowing literal", `shape box a "A" at=0,0 dx=1e400`, `dx must be a finite number`},
		{"word gap", `gap=wide`, `gap must be a number`},
		{"overflowing padding", `padding=1e400`, `padding must be a finite number`},
		{"unknown kind", `shape blob b "B" at=0,0`, `unknown shape kind "blob" before id "b"`},
		{"extra label", `shape box a "A" "second" at=0,0`, `unexpected string "second"`},
		{"unknown iconPos", `shape box a "A" at=0,0 icon=api iconPos=middle-ish`, `iconPos must be one of top-left`},
		{"bad overlap", `shape box a "A" at=0,0 overlap=sometimes`, `overlap must be allow, true, or false`},
		{"chained edge", "shape box a \"A\" at=0,0\nshape box b \"B\" at=1,0\nshape box c \"C\" at=2,0\nedge a -> b -> c", `unexpected "c"; write one edge statement per connection`},
		{"second edge label", "shape box a \"A\" at=0,0\nshape box b \"B\" at=1,0\nedge a -> b \"x\" \"y\"", `unexpected second label`},
		{"bad dashed", "shape box a \"A\" at=0,0\nshape box b \"B\" at=1,0\nedge a -> b dashed=maybe", `dashed must be true or false`},
		{"unknown side", "shape box a \"A\" at=0,0\nshape box b \"B\" at=1,0\nedge a -> b fromSide=up", `fromSide "up" is not a side`},
		{"typo statement", "shape box a \"A\" at=0,0\nshpe box b \"B\" at=1,0", `unknown statement "shpe"`},
		{"stray value", "shape box a \"A\" at=0,0\n\"orphan\"", `unexpected string "orphan" at start of statement`},
		{"nested shape block", "shape lane l \"L\" at=0,0 {\nshape box a \"A\" parent=l\n}", `unsupported block`},
		{"unknown style", `style=fancy` + "\nshape box a \"A\"", `unknown style "fancy"`},
		{"unknown slide aspect", `slide=21x9` + "\nshape box a \"A\"", `unknown slide aspect "21x9"`},
		{"unknown theme", `theme=purple` + "\nshape box a \"A\"", `unknown theme "purple"`},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			src := "diagram title=\"T\" {\n" + tc.body + "\n}\n"
			got, ok := loadAndValidate(src)
			if ok || !strings.Contains(got, tc.want) {
				t.Fatalf("source:\n%s\ngot ok=%v %q, want error containing %q", src, ok, got, tc.want)
			}
		})
	}
}

func TestUnbalancedBracesAreReported(t *testing.T) {
	for src, want := range map[string]string{
		"diagram title=\"T\" {\n  shape box a \"A\"\n":       "unclosed block",
		"diagram title=\"T\" {\n  shape box a \"A\"\n}\n}\n": "unmatched",
		"shape box a \"A\"\n}\n":                             "unmatched",
	} {
		if got, ok := loadAndValidate(src); ok || !strings.Contains(got, want) {
			t.Fatalf("source:\n%s\ngot ok=%v %q, want %q", src, ok, got, want)
		}
	}
}

func TestLenientValueFormsStayValid(t *testing.T) {
	sources := []string{
		// Fragments without a diagram block and a brace on its own line.
		"shape box a \"A\" at=0,0\nshape box b \"B\" at=1,0\nedge a -> b",
		"diagram title=\"T\"\n{\n  shape box a \"A\" at=0,0\n}\n",
		// Quoted numerals, integral floats, single-index at, and booleans as strings.
		"diagram gap=\"32\" {\n  shape box a \"A\" at=2 w=\"120\" layer=1.0 overlap=allow\n  shape box b \"B\" at=0,1\n  edge a -> b dashed=\"true\" fromSide=auto\n}",
		"diagram {\n  theme dark\n  gap 40\n  padding 24\n  layout auto\n  shape box a \"A\" icon=api iconPos=middle\n}",
	}
	for _, src := range sources {
		if got, ok := loadAndValidate(src); !ok {
			t.Fatalf("source:\n%s\nunexpected error %q", src, got)
		}
	}
	s, err := LoadKDL([]byte(sources[2]))
	if err != nil {
		t.Fatal(err)
	}
	a := s.Nodes[0]
	if s.Gap != 32 || a.W != 120 || a.Layer != 1 || a.Row != 0 || !a.AllowOverlap || !s.Edges[0].Dashed {
		t.Fatalf("lenient values decoded wrongly: gap=%v node=%+v edge=%+v", s.Gap, a, s.Edges[0])
	}
	s, err = LoadKDL([]byte(sources[3]))
	if err != nil {
		t.Fatal(err)
	}
	if s.Theme.Mode != "dark" || s.Gap != 40 || s.Padding != 24 {
		t.Fatalf("keyword statements ignored: theme=%q gap=%v padding=%v", s.Theme.Mode, s.Gap, s.Padding)
	}
}

// Properties apply in source order (KDL: the last one wins), so a file
// always lays out the same way. Map iteration made this random.
func TestRepeatedPropertiesResolveInSourceOrder(t *testing.T) {
	src := []byte(`diagram {
  shape box a "A" layer=3 at=0,1 row=2
  shape box c "C" kind=cylinder shape=cloud at=2,0
}`)
	first, err := LoadKDL(src)
	if err != nil {
		t.Fatal(err)
	}
	a, c := first.Nodes[0], first.Nodes[1]
	if a.Layer != 0 || a.Row != 2 || c.Kind != "cloud" {
		t.Fatalf("got layer=%d row=%d kind=%q; want the last property to win", a.Layer, a.Row, c.Kind)
	}
	for i := 0; i < 50; i++ {
		again, err := LoadKDL(src)
		if err != nil {
			t.Fatal(err)
		}
		if !reflect.DeepEqual(first, again) {
			t.Fatalf("parse %d differs:\n%+v\n%+v", i, first, again)
		}
	}
}
