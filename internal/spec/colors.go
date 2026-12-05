package spec

import (
	"fmt"
	"maps"
	"slices"
	"strings"

	"github.com/niklas-heer/sceno/internal/model"
	"github.com/niklas-heer/sceno/internal/theme"
)

// ColorError reports a color or theme property that is not a color literal.
type ColorError struct{ Subject, Value string }

func (e *ColorError) Error() string {
	return fmt.Sprintf("invalid color %q for %s: use %s", e.Value, e.Subject, theme.ColorSyntax)
}

// checkColors rejects non-color values at parse time. Exports copy colors into
// SVG, HTML, and CSS, so arbitrary strings must never get that far.
func checkColors(s model.Spec) error {
	check := func(subject, value string) error {
		if value == "" || theme.ValidColor(value) {
			return nil
		}
		return &ColorError{Subject: subject, Value: value}
	}
	for _, key := range slices.Sorted(maps.Keys(s.Theme.Vars)) {
		value := s.Theme.Vars[key]
		if strings.EqualFold(strings.TrimSpace(key), "transparent") {
			switch value {
			case "true", "false", "1", "0":
				continue
			}
		}
		if err := check(fmt.Sprintf("theme property %q", key), value); err != nil {
			return err
		}
	}
	body := func(nodes []model.NodeSpec, edges []model.EdgeSpec) error {
		for _, n := range nodes {
			for _, p := range []struct{ name, value string }{{"fill", n.Fill}, {"stroke", n.Stroke}, {"accent", n.Accent}} {
				if err := check(fmt.Sprintf("%s on shape %q", p.name, n.ID), p.value); err != nil {
					return err
				}
			}
		}
		for _, e := range edges {
			if err := check(fmt.Sprintf("color on edge %q -> %q", e.From, e.To), e.Color); err != nil {
				return err
			}
		}
		return nil
	}
	if err := body(s.Nodes, s.Edges); err != nil {
		return err
	}
	for _, slide := range s.Slides {
		if err := body(slide.Nodes, slide.Edges); err != nil {
			return err
		}
	}
	return nil
}
