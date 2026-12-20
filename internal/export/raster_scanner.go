package export

import (
	"image"
	"image/color"
	"image/draw"
	"math"

	"github.com/srwiley/rasterx"
	"golang.org/x/image/math/fixed"
	"golang.org/x/image/vector"
)

// boundedScanner is a rasterx.Scanner that rasterizes and composites only the
// pixel box covered by the current path. rasterx.ScannerGV clears, accumulates
// and blends the complete canvas for every path, so a polished diagram with a
// few hundred paths spent almost all of its PNG export time on empty pixels.
// Coverage math, nonzero winding and Over compositing match ScannerGV.
type boundedScanner struct {
	r     vector.Rasterizer
	dest  draw.Image
	color color.Color
	fn    rasterx.ColorFunc
	clip  image.Rectangle
	// Path commands are buffered until Draw, when the extent is known.
	ops                    []scanOp
	minX, minY, maxX, maxY fixed.Int26_6
}

// floatRasterWidth exceeds x/image/vector's floating-point threshold (512).
const floatRasterWidth = 513

type scanOp struct {
	p     fixed.Point26_6
	start bool
}

var _ rasterx.Scanner = (*boundedScanner)(nil)

func newBoundedScanner(dest draw.Image) *boundedScanner {
	s := &boundedScanner{dest: dest, color: color.RGBA{255, 0, 0, 255}}
	s.Clear()
	return s
}

func (s *boundedScanner) track(p fixed.Point26_6) {
	s.minX, s.maxX = min(s.minX, p.X), max(s.maxX, p.X)
	s.minY, s.maxY = min(s.minY, p.Y), max(s.maxY, p.Y)
}

func (s *boundedScanner) Start(a fixed.Point26_6) {
	s.track(a)
	s.ops = append(s.ops, scanOp{p: a, start: true})
}

func (s *boundedScanner) Line(b fixed.Point26_6) {
	s.track(b)
	s.ops = append(s.ops, scanOp{p: b})
}

func (s *boundedScanner) GetPathExtent() fixed.Rectangle26_6 {
	return fixed.Rectangle26_6{Min: fixed.Point26_6{X: s.minX, Y: s.minY}, Max: fixed.Point26_6{X: s.maxX, Y: s.maxY}}
}

// SetBounds is a no-op: the destination image bounds every draw.
func (s *boundedScanner) SetBounds(int, int) {}

// SetWinding is a no-op, as in ScannerGV: x/image/vector fills nonzero only.
func (s *boundedScanner) SetWinding(bool) {}

func (s *boundedScanner) SetColor(c interface{}) {
	switch c := c.(type) {
	case color.Color:
		s.color, s.fn = c, nil
	case rasterx.ColorFunc:
		s.color, s.fn = nil, c
	}
}

func (s *boundedScanner) SetClip(rect image.Rectangle) { s.clip = rect }

func (s *boundedScanner) Clear() {
	s.ops = s.ops[:0]
	const huge = fixed.Int26_6(math.MaxInt32)
	s.minX, s.minY, s.maxX, s.maxY = huge, huge, -huge, -huge
}

func (s *boundedScanner) Draw() {
	if len(s.ops) == 0 {
		return
	}
	// One pixel of slack on each side covers antialiased partial coverage.
	box := image.Rect(s.minX.Floor()-1, s.minY.Floor()-1, s.maxX.Ceil()+1, s.maxY.Ceil()+1)
	box = box.Intersect(s.dest.Bounds())
	if s.clip != image.ZR {
		box = box.Intersect(s.clip)
	}
	if box.Empty() {
		return
	}
	// x/image/vector switches to fixed-point math below 513px. Keep the
	// floating-point path ScannerGV used for full canvases so antialiasing
	// stays identical; the extra mask columns are never composited.
	s.r.Reset(max(box.Dx(), floatRasterWidth), box.Dy())
	ox, oy := float32(box.Min.X), float32(box.Min.Y)
	for _, op := range s.ops {
		x, y := float32(op.p.X)/64-ox, float32(op.p.Y)/64-oy
		if op.start {
			s.r.MoveTo(x, y)
		} else {
			s.r.LineTo(x, y)
		}
	}
	var src image.Image
	switch {
	case s.fn != nil:
		src = colorFuncImage(s.fn)
	case s.color != nil:
		src = image.NewUniform(s.color)
	default:
		return
	}
	// Source images sample absolute canvas coordinates, so gradients and
	// pattern functions stay anchored to the canvas, not to the path box.
	s.r.Draw(s.dest, box, src, box.Min)
}

// colorFuncImage adapts a rasterx gradient function to an image source.
type colorFuncImage rasterx.ColorFunc

func (f colorFuncImage) ColorModel() color.Model { return color.RGBAModel }
func (f colorFuncImage) Bounds() image.Rectangle {
	return image.Rect(-1e9, -1e9, 1e9, 1e9)
}
func (f colorFuncImage) At(x, y int) color.Color { return f(x, y) }
