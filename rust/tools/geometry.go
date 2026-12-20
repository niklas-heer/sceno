//go:build ignore

// Go reference for geometry that describe formats as prose. Run through compare.mjs.
package main

import (
	"encoding/json"
	"log"
	"os"

	"github.com/niklas-heer/sceno/internal/pipeline"
	"github.com/niklas-heer/sceno/internal/spec"
)

type route struct {
	Points [][]float64 `json:"points"`
	Label  []float64   `json:"label"`
}
type slide struct {
	Routes    []route              `json:"routes"`
	Interiors map[string][]float64 `json:"interiors"`
}

func main() {
	out := make(map[string][]slide)
	for _, file := range os.Args[1:] {
		source, err := spec.LoadFile(file)
		if err != nil {
			log.Fatal(err)
		}
		deck, _, err := pipeline.BuildDeck(source, pipeline.DefaultOptions())
		if err != nil {
			log.Fatal(err)
		}
		for _, d := range deck.Slides {
			frame := slide{Routes: []route{}, Interiors: map[string][]float64{}}
			for _, r := range d.Routed {
				item := route{Points: r.Points}
				if l := r.Edge.LabelLayout; l != nil {
					item.Label = []float64{l.CenterX - l.BoxW/2, l.CenterY - l.BoxH/2, l.BoxW, l.BoxH}
				}
				frame.Routes = append(frame.Routes, item)
			}
			for _, n := range d.Nodes {
				i := n.Interior
				if i.Ready {
					frame.Interiors[n.ID] = []float64{i.WritableX, i.WritableY, i.WritableW, i.WritableH, i.FontSize, i.TitleX, i.TitleStartY, i.SubtitleY, i.IconX, i.IconY}
				}
			}
			out[file] = append(out[file], frame)
		}
	}
	if err := json.NewEncoder(os.Stdout).Encode(out); err != nil {
		log.Fatal(err)
	}
}
