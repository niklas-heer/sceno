package spec

import (
	"fmt"
	"strings"

	"github.com/niklas-heer/sceno/internal/diag"
	"github.com/niklas-heer/sceno/internal/model"
)

// Relative references are local to one slide and require a real grid slot.
// Fixed shapes and fitted containers get their geometry outside the grid.
func validatePlacements(nodes []model.NodeSpec, byID map[string]model.NodeSpec, mode model.LayoutMode) []diag.Issue {
	hasRelative := false
	for i := range nodes {
		hasRelative = hasRelative || nodes[i].Relative != nil
	}
	if !hasRelative {
		return nil
	}
	parents := make(map[string]bool)
	for _, n := range nodes {
		if n.Parent != "" && model.IsContainer(byID[n.Parent].Kind) {
			parents[n.Parent] = true
		}
	}
	var issues []diag.Issue
	for _, n := range nodes {
		r := n.Relative
		if r == nil {
			continue
		}
		target, ok := byID[r.Target]
		switch {
		case mode == model.LayoutFree:
			issues = append(issues, diag.Issue{Code: diag.CodeLayout, Nodes: []string{n.ID},
				Message: fmt.Sprintf("shape %q uses %s in free layout", n.ID, r.Direction),
				Fix:     "Use layout=auto or layout=hybrid for relative placement, or replace the relation with x and y."})
		case !ok:
			issues = append(issues, diag.Issue{Code: diag.CodeMissingNode, Nodes: []string{n.ID, r.Target},
				Message: fmt.Sprintf("shape %q uses %s=%s but that shape does not exist on this slide", n.ID, r.Direction, r.Target),
				Fix:     "Use the case-sensitive id of a grid shape on this slide."})
		case parents[n.ID] || parents[r.Target] || target.X != nil || target.Y != nil:
			issues = append(issues, diag.Issue{Code: diag.CodeLayout, Nodes: []string{n.ID, r.Target},
				Message: fmt.Sprintf("shape %q cannot use %s=%s because both shapes need grid positions", n.ID, r.Direction, r.Target),
				Fix:     "Choose grid shapes without x/y. For a fitted group, position its children."})
		}
	}

	// Follow each chain once. A repeated id on the current path identifies
	// the cycle even when a separate shape points into it.
	visited := map[string]bool{}
	for _, n := range nodes {
		if n.Relative == nil || visited[n.ID] {
			continue
		}
		path := []string{}
		index := map[string]int{}
		for id := n.ID; byID[id].Relative != nil; id = byID[id].Relative.Target {
			if start, ok := index[id]; ok {
				cycle := path[start:]
				issues = append(issues, diag.Issue{Code: diag.CodeLayout, Nodes: cycle,
					Message: "relative placement cycle: " + strings.Join(cycle, " -> ") + " -> " + id,
					Fix:     "Remove one relative property in this cycle or replace it with at=0,0."})
				break
			}
			if visited[id] {
				break
			}
			index[id] = len(path)
			path = append(path, id)
			visited[id] = true
		}
	}
	return issues
}
