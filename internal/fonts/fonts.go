// Package fonts embeds Inter (OFL) for identical typography across SVG, HTML, PNG, and PDF.
package fonts

import (
	_ "embed"
	"encoding/base64"
	"fmt"
	"math"
	"strings"
	"sync"

	"github.com/golang/freetype/truetype"
	"golang.org/x/image/font"
	"golang.org/x/image/math/fixed"
)

//go:embed data/Inter-Regular.ttf
var regularBytes []byte

//go:embed data/Inter-Medium.ttf
var mediumBytes []byte

//go:embed data/Inter-SemiBold.ttf
var semiBoldBytes []byte

//go:embed data/Inter-Bold.ttf
var boldBytes []byte

// Weight selects an Inter face.
type Weight int

const (
	WeightRegular Weight = iota
	WeightMedium
	WeightSemiBold
	WeightBold
)

var (
	loadOnce sync.Once
	loadErr  error
	regular  *truetype.Font
	medium   *truetype.Font
	semiBold *truetype.Font
	bold     *truetype.Font
)

func load() error {
	loadOnce.Do(func() {
		regular, loadErr = truetype.Parse(regularBytes)
		if loadErr != nil {
			return
		}
		medium, loadErr = truetype.Parse(mediumBytes)
		if loadErr != nil {
			return
		}
		semiBold, loadErr = truetype.Parse(semiBoldBytes)
		if loadErr != nil {
			return
		}
		bold, loadErr = truetype.Parse(boldBytes)
	})
	return loadErr
}

// Family is the CSS/SVG font-family name.
func Family() string { return "Inter" }

// Face returns a font.Face at the given pixel size (72 DPI).
func Face(w Weight, size float64) (font.Face, error) {
	f, err := fontFor(w)
	if err != nil {
		return nil, err
	}
	return truetype.NewFace(f, &truetype.Options{Size: size, DPI: 72}), nil
}

func fontFor(w Weight) (*truetype.Font, error) {
	if err := load(); err != nil {
		return nil, err
	}
	f := regular
	switch w {
	case WeightMedium:
		f = medium
	case WeightSemiBold:
		f = semiBold
	case WeightBold:
		f = bold
	}
	return f, nil
}

// Layout only needs glyph advances. A drawing face also allocates a raster
// cache proportional to the square of the font size, even for one short label.
var glyphBuffers = sync.Pool{New: func() any { return new(truetype.GlyphBuf) }}

// TextAdvance returns the fractional width in pixels, including kerning.
// Match the 72 DPI, unhinted scale and missing glyph behavior of Face.
func TextAdvance(s string, size float64, weight Weight) float64 {
	if s == "" {
		return 0
	}
	f, err := fontFor(weight)
	if err != nil {
		return float64(len(s)) * size * .55
	}
	if !(size > 0) {
		size = 12
	}
	scale := fixed.Int26_6(0.5 + size*72*64/72)
	buf := glyphBuffers.Get().(*truetype.GlyphBuf)
	defer glyphBuffers.Put(buf)
	var width int64
	var previous truetype.Index
	for i, r := range s {
		index := f.Index(r)
		if i != 0 {
			width += int64(f.Kern(scale, previous, index))
		}
		if buf.Load(f, scale, index, font.HintingNone) == nil {
			width += int64(buf.AdvanceWidth)
		}
		previous = index
	}
	return float64(width) / 64
}

// TextWidth rounds the complete line up once for integer layout bounds.
func TextWidth(s string, size float64, weight Weight) float64 {
	return math.Ceil(TextAdvance(s, size, weight))
}

// WeightFromCSS maps SVG/CSS font-weight strings to a face weight.
func WeightFromCSS(w string) Weight {
	switch w {
	case "500", "medium":
		return WeightMedium
	case "600", "semibold":
		return WeightSemiBold
	case "700", "bold":
		return WeightBold
	default:
		return WeightRegular
	}
}

// RegularBytes for PDF registration.
func RegularBytes() []byte { return regularBytes }

// MediumBytes for PDF registration.
func MediumBytes() []byte { return mediumBytes }

// SemiBoldBytes for PDF registration.
func SemiBoldBytes() []byte { return semiBoldBytes }

// BoldBytes for PDF registration.
func BoldBytes() []byte { return boldBytes }

// SVGStyle returns embedded @font-face rules for SVG/HTML.
func SVGStyle() string { return svgStyle() }

var svgStyle = sync.OnceValue(func() string {
	if err := load(); err != nil {
		return ""
	}
	return fmt.Sprintf(`<style type="text/css"><![CDATA[
%s
text{font-family:%s,sans-serif}
]]></style>`, cssFontFaces(), Family())
})

func cssFontFaces() string {
	faces := []struct {
		weight int
		data   []byte
	}{
		{400, regularBytes},
		{500, mediumBytes},
		{600, semiBoldBytes},
		{700, boldBytes},
	}
	var b strings.Builder
	b.Grow(base64.StdEncoding.EncodedLen(len(regularBytes)+len(mediumBytes)+len(semiBoldBytes)+len(boldBytes)) + 1024)
	for _, f := range faces {
		b64 := base64.StdEncoding.EncodeToString(f.data)
		fmt.Fprintf(&b, `@font-face{font-family:%s;font-weight:%d;font-style:normal;src:url("data:font/ttf;base64,%s") format("truetype");}`, Family(), f.weight, b64)
	}
	return b.String()
}

// HTMLStyle returns a <style> block with @font-face for standalone HTML.
func HTMLStyle() string {
	return `<style>` + cssFontFaces() + `</style>`
}
