package export

import (
	"bytes"
	"fmt"
	"image"
	"image/png"
	"math"
	"reflect"
	"strings"

	"github.com/srwiley/oksvg"
	"github.com/srwiley/rasterx"
)

// RasterizeSVG renders SVG markup to PNG bytes at the given scale.
func RasterizeSVG(svg string, scale float64) ([]byte, error) {
	rgba, err := rasterizeSVGImage(svg, scale, func(dst *image.RGBA) rasterx.Scanner { return newBoundedScanner(dst) })
	if err != nil {
		return nil, err
	}
	var buf bytes.Buffer
	if err := png.Encode(&buf, rgba); err != nil {
		return nil, err
	}
	return buf.Bytes(), nil
}

func rasterizeSVGImage(svg string, scale float64, newScanner func(*image.RGBA) rasterx.Scanner) (*image.RGBA, error) {
	if math.IsNaN(scale) || math.IsInf(scale, 0) {
		return nil, fmt.Errorf("PNG scale must be finite")
	}
	if scale <= 0 {
		scale = 2
	}
	svg, err := prepareSVGForRaster(svg)
	if err != nil {
		return nil, fmt.Errorf("prepare SVG: %w", err)
	}
	icon, err := oksvg.ReadIconStream(strings.NewReader(svg), oksvg.WarnErrorMode)
	if err != nil {
		return nil, fmt.Errorf("parse svg: %w", err)
	}
	width, height := icon.ViewBox.W*scale, icon.ViewBox.H*scale
	// Bound memory before converting floats or allocating image/scanner buffers.
	// Vector exports remain available for canvases beyond this raster budget.
	const maxDimension, maxPixels = 32768, 32_000_000
	if math.IsNaN(width) || math.IsNaN(height) || math.IsInf(width, 0) || math.IsInf(height, 0) || width > maxDimension || height > maxDimension || width*height > maxPixels {
		return nil, fmt.Errorf("PNG dimensions exceed the limit of %d px per side or %d pixels; reduce the export scale or use SVG/PDF", maxDimension, maxPixels)
	}
	w := int(width)
	h := int(height)
	if w < 1 || h < 1 {
		return nil, fmt.Errorf("invalid svg dimensions %dx%d", w, h)
	}
	// SetTarget subtracts viewBox origins before scaling, leaving nonzero
	// origins shifted at export scales other than 1. Map world coordinates
	// to pixels explicitly, using the actual rounded raster dimensions.
	sx, sy := float64(w)/icon.ViewBox.W, float64(h)/icon.ViewBox.H
	icon.Transform = rasterx.Identity.Scale(sx, sy).Translate(-icon.ViewBox.X, -icon.ViewBox.Y)
	scaleStrokes(icon)
	rgba := image.NewRGBA(image.Rect(0, 0, w, h))
	dasher := rasterx.NewDasher(w, h, newScanner(rgba))
	icon.Draw(dasher, 1.0)
	return rgba, nil
}

// scaleStrokes converts stroke widths and dash lengths from user space to
// device pixels. SVG scales strokes with the current transform, but oksvg
// passes them to rasterx unscaled, so 2x PNGs and scaled slide groups drew
// connectors, borders and icons thinner than the SVG and PDF exports.
func scaleStrokes(icon *oksvg.SvgIcon) {
	for i := range icon.SVGPaths {
		p := &icon.SVGPaths[i]
		m := icon.Transform.Mult(pathTransform(p))
		s := math.Sqrt(math.Abs(m.A*m.D - m.B*m.C))
		if s == 1 || s == 0 || math.IsNaN(s) || math.IsInf(s, 0) {
			continue
		}
		p.LineWidth *= s
		p.DashOffset *= s
		if len(p.Dash) > 0 {
			dash := make([]float64, len(p.Dash))
			for j, v := range p.Dash {
				dash[j] = v * s
			}
			p.Dash = dash
		}
	}
}

// pathTransform reads the element transform oksvg keeps in an unexported
// field. Reading float fields through reflection is permitted; if a future
// oksvg renames the field, strokes fall back to the canvas transform alone.
func pathTransform(p *oksvg.SvgPath) rasterx.Matrix2D {
	adder := reflect.ValueOf(p.PathStyle).FieldByName("mAdder")
	if !adder.IsValid() || adder.Type() != reflect.TypeFor[rasterx.MatrixAdder]() {
		return rasterx.Identity
	}
	// Translation has no effect on a stroke's width.
	m := adder.FieldByName("M")
	return rasterx.Matrix2D{
		A: m.FieldByName("A").Float(), B: m.FieldByName("B").Float(),
		C: m.FieldByName("C").Float(), D: m.FieldByName("D").Float(),
	}
}
