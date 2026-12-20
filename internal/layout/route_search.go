package layout

import (
	"container/heap"
	"math"
	"sort"

	"github.com/niklas-heer/sceno/internal/geom"
	"github.com/niklas-heer/sceno/internal/model"
)

// maxSearchGridPoints bounds the fallback search on very large diagrams.
const maxSearchGridPoints = 250_000

// searchRoute finds an orthogonal path between two endpoint stubs that keeps
// routeBorderClearance from every obstacle. The heuristic candidates in
// routeWithLane bend at most a few times; when all of them cross a node, a
// blocker usually has to be walked around with more bends.
//
// Lanes run along obstacle borders offset by margin, plus midpoints between
// neighboring lanes (a sparse Hanan grid), so the cost depends on the number
// of obstacles rather than on the canvas size. Bends cost bendCost, and a
// route never doubles back on itself.
func searchRoute(start, end, innerStart, innerEnd geom.Point, fromSide, toSide model.Side, obstacles []model.Node, margin, bendCost float64) ([]geom.Point, bool) {
	blocked := make([]model.Rect, len(obstacles))
	for i, n := range obstacles {
		blocked[i] = geom.PadRect(n.Rect, routeBorderClearance)
	}
	if !axisSegmentClear(start, innerStart, blocked) || !axisSegmentClear(innerEnd, end, blocked) {
		return nil, false
	}

	xs := []float64{innerStart.X, innerEnd.X}
	ys := []float64{innerStart.Y, innerEnd.Y}
	for _, n := range obstacles {
		xs = append(xs, n.Rect.X-margin, n.Rect.Right()+margin)
		ys = append(ys, n.Rect.Y-margin, n.Rect.Bottom()+margin)
	}
	xs, ys = withMidpoints(xs), withMidpoints(ys)
	if len(xs)*len(ys) > maxSearchGridPoints {
		return nil, false
	}

	w := len(xs)
	free := make([]bool, len(xs)*len(ys))
	for j, y := range ys {
		for i, x := range xs {
			free[j*w+i] = !pointBlocked(geom.Point{X: x, Y: y}, blocked)
		}
	}
	si, sj := sort.SearchFloat64s(xs, innerStart.X), sort.SearchFloat64s(ys, innerStart.Y)
	ei, ej := sort.SearchFloat64s(xs, innerEnd.X), sort.SearchFloat64s(ys, innerEnd.Y)
	startCell, endCell := sj*w+si, ej*w+ei
	if !free[startCell] || !free[endCell] {
		return nil, false
	}

	// State: grid cell × heading. Headings: 0 +x, 1 -x, 2 +y, 3 -y.
	steps := [4][2]int{{1, 0}, {-1, 0}, {0, 1}, {0, -1}}
	outward := sideHeading(fromSide)
	inward := opposite(sideHeading(toSide))
	dist := make([]float64, len(free)*4)
	prev := make([]int32, len(free)*4)
	for i := range dist {
		dist[i] = math.Inf(1)
		prev[i] = -1
	}
	pq := &routeQueue{}
	startState := startCell*4 + outward
	dist[startState] = 0
	heap.Push(pq, routeItem{state: startState, cost: 0})
	best, bestCost := -1, math.Inf(1)
	for pq.Len() > 0 {
		item := heap.Pop(pq).(routeItem)
		if item.cost > dist[item.state] || item.cost >= bestCost {
			continue
		}
		cell, heading := item.state/4, item.state%4
		if cell == endCell && heading != opposite(inward) {
			total := item.cost
			if heading != inward {
				total += bendCost
			}
			if total < bestCost {
				best, bestCost = item.state, total
			}
			continue
		}
		ci, cj := cell%w, cell/w
		for h, step := range steps {
			if h == opposite(heading) {
				continue
			}
			ni, nj := ci+step[0], cj+step[1]
			if ni < 0 || nj < 0 || ni >= w || nj >= len(ys) {
				continue
			}
			next := nj*w + ni
			if !free[next] {
				continue
			}
			a, b := geom.Point{X: xs[ci], Y: ys[cj]}, geom.Point{X: xs[ni], Y: ys[nj]}
			if !axisSegmentClear(a, b, blocked) {
				continue
			}
			cost := item.cost + math.Abs(b.X-a.X) + math.Abs(b.Y-a.Y)
			if h != heading {
				cost += bendCost
			}
			state := next*4 + h
			if cost < dist[state] {
				dist[state] = cost
				prev[state] = int32(item.state)
				heap.Push(pq, routeItem{state: state, cost: cost})
			}
		}
	}
	if best < 0 {
		return nil, false
	}

	var cells []geom.Point
	for state := best; state >= 0; state = int(prev[state]) {
		cell := state / 4
		cells = append(cells, geom.Point{X: xs[cell%w], Y: ys[cell/w]})
	}
	path := []geom.Point{end}
	path = append(path, cells...)
	path = append(path, start)
	for i, j := 0, len(path)-1; i < j; i, j = i+1, j-1 {
		path[i], path[j] = path[j], path[i]
	}
	return dropCollinear(path), true
}

func sideHeading(side model.Side) int {
	switch side {
	case model.SideLeft:
		return 1
	case model.SideBottom:
		return 2
	case model.SideTop:
		return 3
	}
	return 0
}

func opposite(heading int) int { return heading ^ 1 }

func withMidpoints(values []float64) []float64 {
	sort.Float64s(values)
	unique := values[:0]
	for _, v := range values {
		// Even subpixel coordinates can be endpoints. SearchFloat64s must
		// find their exact entries, including the last coordinate.
		if len(unique) == 0 || v != unique[len(unique)-1] {
			unique = append(unique, v)
		}
	}
	out := make([]float64, 0, len(unique)*2)
	for i, v := range unique {
		if i > 0 {
			out = append(out, (unique[i-1]+v)/2)
		}
		out = append(out, v)
	}
	return out
}

func pointBlocked(p geom.Point, blocked []model.Rect) bool {
	for _, r := range blocked {
		if p.X >= r.X && p.X <= r.Right() && p.Y >= r.Y && p.Y <= r.Bottom() {
			return true
		}
	}
	return false
}

// axisSegmentClear reports whether an axis-aligned segment avoids every
// blocked rectangle (borders included, matching geom.SegmentHitsRect).
func axisSegmentClear(a, b geom.Point, blocked []model.Rect) bool {
	x1, x2 := math.Min(a.X, b.X), math.Max(a.X, b.X)
	y1, y2 := math.Min(a.Y, b.Y), math.Max(a.Y, b.Y)
	for _, r := range blocked {
		if x2 >= r.X && x1 <= r.Right() && y2 >= r.Y && y1 <= r.Bottom() {
			return false
		}
	}
	return true
}

func dropCollinear(pts []geom.Point) []geom.Point {
	out := make([]geom.Point, 0, len(pts))
	for _, p := range pts {
		if n := len(out); n > 0 && math.Abs(out[n-1].X-p.X) < 1e-9 && math.Abs(out[n-1].Y-p.Y) < 1e-9 {
			continue
		}
		if n := len(out); n >= 2 {
			a, b := out[n-2], out[n-1]
			if (math.Abs(a.X-b.X) < 1e-9 && math.Abs(b.X-p.X) < 1e-9) || (math.Abs(a.Y-b.Y) < 1e-9 && math.Abs(b.Y-p.Y) < 1e-9) {
				out[n-1] = p
				continue
			}
		}
		out = append(out, p)
	}
	return out
}

type routeItem struct {
	state int
	cost  float64
}

type routeQueue []routeItem

func (q routeQueue) Len() int { return len(q) }
func (q routeQueue) Less(i, j int) bool {
	return q[i].cost < q[j].cost || (q[i].cost == q[j].cost && q[i].state < q[j].state)
}
func (q routeQueue) Swap(i, j int) { q[i], q[j] = q[j], q[i] }
func (q *routeQueue) Push(x any)   { *q = append(*q, x.(routeItem)) }
func (q *routeQueue) Pop() any {
	old := *q
	item := old[len(old)-1]
	*q = old[:len(old)-1]
	return item
}
