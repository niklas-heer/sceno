package layout

import (
	"fmt"
	"sort"

	"github.com/niklas-heer/sceno/internal/diag"
	"github.com/niklas-heer/sceno/internal/model"
)

type gridSlot struct{ col, row int }

// Each occupied slot points to the next candidate row in its column.
// Compress runs of occupied rows when multiple roots compete for space.
type gridOccupancy map[gridSlot]int

func (occupied gridOccupancy) freeRow(cell gridSlot) gridSlot {
	for {
		row, taken := occupied[cell]
		if !taken {
			return cell
		}
		if skip, ok := occupied[gridSlot{cell.col, row}]; ok {
			occupied[cell] = skip
			row = skip
		}
		cell.row = row
	}
}

// resolveRelativeGrid fills logical slots before sizing rows and columns.
// Keep the original node order for painting. Use separate queues so a near
// hint never takes a slot from an already resolvable directional chain.
func resolveRelativeGrid(nodes []model.Node) error {
	occupied := make(gridOccupancy, len(nodes))
	positions := make(map[string]gridSlot, len(nodes))
	children := make(map[string][]*model.Node)
	// Only a requested column should preserve empty leading columns.
	low := gridSlot{col: model.MaxGridCoordinate}
	var high gridSlot
	var directions, nearby []*model.Node
	reserve := func(n *model.Node, cell gridSlot) {
		positions[n.ID] = cell
		occupied[cell] = cell.row + 1
		low.col, low.row = min(low.col, cell.col), min(low.row, cell.row)
		high.col, high.row = max(high.col, cell.col), max(high.row, cell.row)
		for _, child := range children[n.ID] {
			if child.Relative.Direction == "near" {
				nearby = append(nearby, child)
			} else {
				directions = append(directions, child)
			}
		}
	}
	anchored := make(map[string]bool)
	for i := range nodes {
		n := &nodes[i]
		if n.Relative != nil {
			if n.Column < 0 {
				return fmt.Errorf("shape %q needs a grid slot for relative placement", n.ID)
			}
			children[n.Relative.Target] = append(children[n.Relative.Target], n)
			if n.Relative.Direction != "near" {
				anchored[n.Relative.Target] = true
			}
		} else if n.Column >= 0 && (n.AtSet || n.Layer > 0) {
			low.col = 0
		}
	}

	// Reserve distinct numbered cells first. The ordinary grid packs
	// same-slot siblings down a column after sizing. Do that logically
	// here too, so each relative chain follows the row of its own anchor.
	var crowded, automatic []*model.Node
	for i := range nodes {
		n := &nodes[i]
		if n.Column < 0 || n.Relative != nil {
			continue
		}
		cell := gridSlot{n.Column, n.Row}
		_, taken := occupied[cell]
		switch {
		case !n.AtSet && n.Layer == 0 && n.Row == 0:
			automatic = append(automatic, n)
		case taken:
			crowded = append(crowded, n)
		default:
			reserve(n, cell)
		}
	}
	// An automatic rank is a preference. Start each directional chain
	// before allowing another automatic root to reserve its next cell.
	sort.SliceStable(automatic, func(i, j int) bool {
		a, b := automatic[i], automatic[j]
		if anchored[a.ID] != anchored[b.ID] {
			return anchored[a.ID]
		}
		return a.Column < b.Column
	})

	// Occupied cells never become free. Remember the next candidate for
	// repeated searches instead of rescanning a growing row or column.
	nextDistance := make(map[model.RelativePlacement]int)
	for len(crowded)+len(directions)+len(automatic)+len(nearby) > 0 {
		var n *model.Node
		switch {
		case len(crowded) > 0:
			n, crowded = crowded[0], crowded[1:]
		case len(directions) > 0:
			n, directions = directions[0], directions[1:]
		case len(automatic) > 0:
			n, automatic = automatic[0], automatic[1:]
		default:
			n, nearby = nearby[0], nearby[1:]
		}

		if r := n.Relative; r != nil {
			cell, distance, ok := neighboringSlot(positions[r.Target], r.Direction, occupied, low, high, nextDistance[*r])
			if !ok {
				return &diag.IssueError{Issue: diag.Issue{
					Code: diag.CodeLayout, Nodes: []string{n.ID, r.Target},
					Message: fmt.Sprintf("shape %q has no free slot for %s=%s within the grid limit of %d", n.ID, r.Direction, r.Target, model.MaxGridCoordinate),
					Fix:     fmt.Sprintf("Move the anchor %q away from the grid boundary or choose another direction for %q.", r.Target, n.ID),
				}}
			}
			// Several sides may be available at the same distance for near.
			nextDistance[*r] = distance
			reserve(n, cell)
			continue
		}

		start := gridSlot{n.Column, n.Row}
		cell := occupied.freeRow(start)
		if cell.row-low.row > model.MaxGridCoordinate {
			return &diag.IssueError{Issue: diag.Issue{
				Code: diag.CodeLayout, Nodes: []string{n.ID},
				Message: fmt.Sprintf("shape %q has no free row at or below row %d in column %d within the grid limit of %d", n.ID, start.row, start.col, model.MaxGridCoordinate),
				Fix:     fmt.Sprintf("Choose a free row above %d for %q or move it to another column.", start.row, n.ID),
			}}
		}
		reserve(n, cell)
	}

	// An above/leftOf chain can extend past the origin. Translate the entire
	// grid together, keeping distances intact and array indices nonnegative.
	for i := range nodes {
		n := &nodes[i]
		if n.Column < 0 {
			continue
		}
		cell, ok := positions[n.ID]
		if !ok {
			return fmt.Errorf("shape %q has an unresolved or cyclic placement reference", n.ID)
		}
		n.Column, n.Row = cell.col-low.col, cell.row-low.row
		// Alignment and spacing advice also read Layer. Keep it equivalent
		// to an explicit at= declaration for resolved grid positions.
		n.Layer = n.Column
		n.AtSet = n.AtSet || n.Relative != nil || len(children[n.ID]) > 0
		if n.Column > model.MaxGridCoordinate || n.Row > model.MaxGridCoordinate {
			return fmt.Errorf("shape %q exceeds the grid limit of %d", n.ID, model.MaxGridCoordinate)
		}
	}
	return nil
}

// Search outward along the requested axis. For near, try all four neighbors
// before looking one slot farther away, with ties resolved right, down, left, up.
func neighboringSlot(anchor gridSlot, direction string, occupied gridOccupancy, low, high gridSlot, from int) (gridSlot, int, bool) {
	steps := []gridSlot{{1, 0}, {0, 1}, {-1, 0}, {0, -1}}
	switch direction {
	case "rightOf":
		steps = steps[:1]
	case "below":
		steps = steps[1:2]
	case "leftOf":
		steps = steps[2:3]
	case "above":
		steps = steps[3:]
	case "near":
	default:
		return gridSlot{}, 0, false
	}
	for distance := max(1, from); distance <= min(len(occupied)+1, model.MaxGridCoordinate); distance++ {
		for _, step := range steps {
			cell := gridSlot{anchor.col + step.col*distance, anchor.row + step.row*distance}
			if cell.col-low.col > model.MaxGridCoordinate || high.col-cell.col > model.MaxGridCoordinate ||
				cell.row-low.row > model.MaxGridCoordinate || high.row-cell.row > model.MaxGridCoordinate {
				continue
			}
			if _, taken := occupied[cell]; !taken {
				return cell, distance, true
			}
		}
	}
	return gridSlot{}, 0, false
}
