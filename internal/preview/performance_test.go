package preview

import (
	"encoding/json"
	"os"
	"testing"
)

func BenchmarkPreviewDeck(b *testing.B) {
	const path = "../../examples/slides-demo.kdl"
	source, err := os.ReadFile(path)
	if err != nil {
		b.Fatal(err)
	}
	b.ReportAllocs()
	for b.Loop() {
		state, _ := buildState(source, path)
		if !state.Valid || len(state.Slides) != 3 {
			b.Fatal(state.Summary)
		}
		data, err := json.Marshal(state)
		if err != nil {
			b.Fatal(err)
		}
		b.ReportMetric(float64(len(data)), "bytes/response")
	}
}
