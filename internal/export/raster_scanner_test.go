package export

import (
	"fmt"
	"image"
	"testing"

	"github.com/srwiley/rasterx"
)

// The bounded scanner must paint what rasterx's full-canvas scanner paints:
// fills, strokes, dashes, gradients, text glyphs, nested transforms and shapes
// that leave the canvas on every side.
func TestBoundedScannerMatchesFullCanvasScanner(t *testing.T) {
	svg := `<svg xmlns="http://www.w3.org/2000/svg" viewBox="-20 -10 300 160">
<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="#ff0000"/><stop offset="1" stop-color="#0000ff"/></linearGradient></defs>
<rect x="-20" y="-10" width="300" height="160" fill="#fafafa"/>
<rect x="-40" y="-30" width="80" height="60" rx="8" fill="#22c55e" stroke="#111827" stroke-width="3"/>
<rect x="60" y="20" width="120" height="50" fill="url(#g)"/>
<circle cx="270" cy="140" r="30" fill="#f59e0b" fill-opacity="0.6"/>
<path d="M 0 120 L 120 120 Q 140 120 140 100 L 140 40" fill="none" stroke="#6366f1" stroke-width="1.75" stroke-dasharray="5 4" stroke-linecap="round"/>
<g transform="translate(190 30) scale(0.8)"><path d="M0 0 L40 40 M40 0 L0 40" stroke="#000" stroke-width="2" fill="none"/></g>
<text x="10" y="100" font-size="14" font-weight="600" fill="#09090b">Bounded scan</text>
</svg>`
	for _, scale := range []float64{1, 2, 0.5} {
		t.Run(fmt.Sprint(scale), func(t *testing.T) {
			got, err := rasterizeSVGImage(svg, scale, func(dst *image.RGBA) rasterx.Scanner { return newBoundedScanner(dst) })
			if err != nil {
				t.Fatal(err)
			}
			want, err := rasterizeSVGImage(svg, scale, func(dst *image.RGBA) rasterx.Scanner {
				return rasterx.NewScannerGV(dst.Bounds().Dx(), dst.Bounds().Dy(), dst, dst.Bounds())
			})
			if err != nil {
				t.Fatal(err)
			}
			worst, changed := 0, 0
			for i := range want.Pix {
				d := int(got.Pix[i]) - int(want.Pix[i])
				if d < 0 {
					d = -d
				}
				if d > 0 {
					changed++
				}
				worst = max(worst, d)
			}
			// Translating each path into its own box changes float32 rounding,
			// which may move a coverage value by one step.
			if worst > 2 || changed > len(want.Pix)/1000 {
				t.Fatalf("bounded scanner differs: max channel delta %d, %d of %d bytes changed", worst, changed, len(want.Pix))
			}
		})
	}
}

// darkRun returns the length of the first run of dark pixels along a column
// (vertical) or row.
func darkRun(img image.Image, fixed int, vertical bool) int {
	b := img.Bounds()
	limit := b.Dx()
	if vertical {
		limit = b.Dy()
	}
	run, started := 0, false
	for i := 0; i < limit; i++ {
		x, y := i, fixed
		if vertical {
			x, y = fixed, i
		}
		r, _, _, _ := img.At(x, y).RGBA()
		if r < 0x8000 {
			run++
			started = true
		} else if started {
			break
		}
	}
	return run
}

// SVG scales stroke widths and dashes with the export scale and with group
// transforms; PNG must match, or 2x exports and scaled slides get hairlines.
func TestPNGStrokesScaleLikeSVG(t *testing.T) {
	svg := `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 60 60">
<rect width="60" height="60" fill="#ffffff"/>
<path d="M 0 10 L 60 10" stroke="#000000" stroke-width="2" fill="none"/>
<g transform="translate(0 30) scale(2)"><path d="M 0 0 L 30 0" stroke="#000000" stroke-width="1" fill="none"/></g>
<path d="M 0 50 L 60 50" stroke="#000000" stroke-width="2" stroke-dasharray="6 4" fill="none"/>
</svg>`
	data, err := RasterizeSVG(svg, 2)
	img := decodeRaster(t, data, err)
	if got := darkRun(img, 40, true); got < 3 || got > 5 {
		t.Fatalf("2px stroke at 2x export is %dpx thick, want 4", got)
	}
	// Skip the first stroke to measure the grouped one.
	col := image.NewRGBA(image.Rect(0, 0, 1, 120))
	for y := 40; y < 120; y++ {
		col.Set(0, y, img.At(40, y))
	}
	for y := 0; y < 40; y++ {
		col.Set(0, y, image.White.C)
	}
	for y := 80; y < 120; y++ {
		col.Set(0, y, image.White.C)
	}
	if got := darkRun(col, 0, true); got < 3 || got > 5 {
		t.Fatalf("1px stroke under scale(2) at 2x export is %dpx thick, want 4", got)
	}
	if got := darkRun(img, 100, false); got < 11 || got > 13 {
		t.Fatalf("6-unit dash at 2x export is %dpx long, want 12", got)
	}
}
