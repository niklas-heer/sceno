package layout

import (
	"fmt"

	"github.com/niklas-heer/sceno/internal/model"
)

type gridSlot struct{ col, row int }

// resolveRelativeGrid fills logical slots before sizing rows and columns.
// Keep the original node order for painting. Use separate queues so a near
// hint never takes a slot from an already resolvable directional chain.
func resolveRelativeGrid(nodes []model.Node) error {
	occupied := make(map[gridSlot]bool, len(nodes))
	positions := make(map[string]gridSlot, len(nodes))
	children := make(map[string][]*model.Node)
	var low, high gridSlot
	var directions, nearby []*model.Node
	reserve := func(n *model.Node, cell gridSlot) {
		positions[n.ID] = cell
		occupied[cell] = true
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
	for i := range nodes {
		n := &nodes[i]
		if n.Relative != nil {
			if n.Column < 0 {
				return fmt.Errorf("shape %q needs a grid slot for relative placement", n.ID)
			}
			children[n.Relative.Target] = append(children[n.Relative.Target], n)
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
		switch {
		case !n.AtSet && n.Layer == 0 && n.Row == 0:
			automatic = append(automatic, n)
		case occupied[cell]:
			crowded = append(crowded, n)
		default:
			reserve(n, cell)
		}
	}
	nextRow := make(map[gridSlot]int)
	for _, n := range append(crowded, automatic...) {
		start := gridSlot{n.Column, n.Row}
		cell := start
		cell.row = max(cell.row, nextRow[start])
		for occupied[cell] {
			cell.row++
		}
		nextRow[start] = cell.row + 1
		reserve(n, cell)
	}

	for len(directions)+len(nearby) > 0 {
		var n *model.Node
		if len(directions) > 0 {
			n, directions = directions[0], directions[1:]
		} else {
			n, nearby = nearby[0], nearby[1:]
		}
		r := n.Relative
		cell, ok := neighboringSlot(positions[r.Target], r.Direction, occupied, low, high)
		if !ok {
			return fmt.Errorf("shape %q: no available grid slot for %s=%s within %d cells", n.ID, r.Direction, r.Target, model.MaxGridCoordinate)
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
		if n.Relative != nil || n.AtSet || n.Layer > 0 {
			n.Layer = n.Column
		}
		if n.Column > model.MaxGridCoordinate || n.Row > model.MaxGridCoordinate {
			return fmt.Errorf("relative placement of %q exceeds grid limit %d, move the anchor closer or shorten the chain", n.ID, model.MaxGridCoordinate)
		}
	}
	return nil
}

// Search outward along the requested axis. For near, try all four neighbors
// before looking one slot farther away, with ties resolved right, down, left, up.
func neighboringSlot(anchor gridSlot, direction string, occupied map[gridSlot]bool, low, high gridSlot) (gridSlot, bool) {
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
		return gridSlot{}, false
	}
	for distance := 1; distance <= min(len(occupied)+1, model.MaxGridCoordinate); distance++ {
		for _, step := range steps {
			cell := gridSlot{anchor.col + step.col*distance, anchor.row + step.row*distance}
			if cell.col-low.col > model.MaxGridCoordinate || high.col-cell.col > model.MaxGridCoordinate ||
				cell.row-low.row > model.MaxGridCoordinate || high.row-cell.row > model.MaxGridCoordinate {
				continue
			}
			if !occupied[cell] {
				return cell, true
			}
		}
	}
	return gridSlot{}, false
}
