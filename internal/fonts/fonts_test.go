package fonts

import (
	"strings"
	"testing"

	"golang.org/x/image/font"
)

func TestLayoutMatchesDrawingFace(t *testing.T) {
	for weight := WeightRegular; weight <= WeightBold; weight++ {
		for _, size := range []float64{0, 10, 11.9, 13.6, 14, 17.375, 32} {
			face, err := Face(weight, size)
			if err != nil {
				t.Fatal(err)
			}
			for _, line := range []string{"", "AVATAR To", "déjà vu · Größe", "a\u0301 → 東京 🚀", "  if x < 42 {", "ﬀ \ufffd\x00"} {
				want := font.MeasureString(face, line)
				if got := TextAdvance(line, size, weight); got != float64(want)/64 || TextWidth(line, size, weight) != float64(want.Ceil()) {
					t.Fatalf("weight %d size %g text %q: advance %g, want %g", weight, size, line, got, float64(want)/64)
				}
			}
			face.Close()
		}
	}
}

func TestLongLineAdvanceDoesNotWrap(t *testing.T) {
	line := strings.Repeat("W", 50000)
	if got := TextAdvance(line, 1000, WeightRegular); got < 40_000_000 {
		t.Fatalf("advance overflowed the fixed-point accumulator: %g", got)
	}
}
