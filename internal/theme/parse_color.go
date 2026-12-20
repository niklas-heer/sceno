package theme

import (
	"math"
	"strconv"
	"strings"
)

// RGBA is a resolved sRGB color with straight alpha in [0, 1].
type RGBA struct {
	R, G, B uint8
	A       float64
}

var colorSeparators = strings.NewReplacer(",", " ", "/", " ")

// ParseColor resolves a color literal accepted by ValidColor to sRGB, so
// backends that cannot hand CSS to a browser (PDF, raster fallbacks) paint the
// same color SVG does. none and transparent resolve to fully transparent black.
// currentcolor and malformed values report false.
func ParseColor(value string) (RGBA, bool) {
	if strings.ContainsAny(value, "\r\n\t\f\b\x00") {
		return RGBA{}, false
	}
	v := strings.ToLower(strings.TrimSpace(value))
	switch v {
	case "none", "transparent":
		return RGBA{}, true
	case "currentcolor":
		return RGBA{}, false
	}
	if hexColor.MatchString(v) {
		return parseHexColor(v[1:])
	}
	if rgb, ok := namedColorRGB[v]; ok {
		return RGBA{R: uint8(rgb >> 16), G: uint8(rgb >> 8), B: uint8(rgb), A: 1}, true
	}
	open := strings.IndexByte(v, '(')
	if open < 0 || !functionColor.MatchString(v) {
		return RGBA{}, false
	}
	name := v[:open]
	args := strings.Fields(colorSeparators.Replace(v[open+1 : len(v)-1]))
	if len(args) != 3 && len(args) != 4 {
		return RGBA{}, false
	}
	alpha := 1.0
	if len(args) == 4 {
		a, ok := parseAlpha(args[3])
		if !ok {
			return RGBA{}, false
		}
		alpha = a
	}
	switch name {
	case "rgb", "rgba":
		var c [3]uint8
		for i := range c {
			ch, ok := parseRGBChannel(args[i])
			if !ok {
				return RGBA{}, false
			}
			c[i] = ch
		}
		return RGBA{R: c[0], G: c[1], B: c[2], A: alpha}, true
	case "hsl", "hsla":
		h, ok := parseHue(args[0])
		if !ok {
			return RGBA{}, false
		}
		s, okS := parseUnitPercent(args[1])
		l, okL := parseUnitPercent(args[2])
		if !okS || !okL {
			return RGBA{}, false
		}
		r, g, b := hslToRGB(h, s, l)
		return RGBA{R: r, G: g, B: b, A: alpha}, true
	}
	return RGBA{}, false
}

func parseHexColor(h string) (RGBA, bool) {
	if len(h) == 3 || len(h) == 4 {
		var long strings.Builder
		for _, c := range h {
			long.WriteRune(c)
			long.WriteRune(c)
		}
		h = long.String()
	}
	if len(h) != 6 && len(h) != 8 {
		return RGBA{}, false
	}
	n, err := strconv.ParseUint(h, 16, 32)
	if err != nil {
		return RGBA{}, false
	}
	if len(h) == 6 {
		return RGBA{R: uint8(n >> 16), G: uint8(n >> 8), B: uint8(n), A: 1}, true
	}
	return RGBA{R: uint8(n >> 24), G: uint8(n >> 16), B: uint8(n >> 8), A: float64(uint8(n)) / 255}, true
}

func splitNumber(s string) (float64, string, bool) {
	end := len(s)
	for end > 0 && s[end-1] >= 'a' && s[end-1] <= 'z' || end > 0 && s[end-1] == '%' {
		end--
	}
	f, err := strconv.ParseFloat(s[:end], 64)
	if err != nil || math.IsNaN(f) || math.IsInf(f, 0) {
		return 0, "", false
	}
	return f, s[end:], true
}

func clamp01(f float64) float64 { return math.Max(0, math.Min(1, f)) }

func parseRGBChannel(s string) (uint8, bool) {
	f, unit, ok := splitNumber(s)
	if !ok {
		return 0, false
	}
	switch unit {
	case "":
	case "%":
		f = f / 100 * 255
	default:
		return 0, false
	}
	return uint8(math.Round(math.Max(0, math.Min(255, f)))), true
}

func parseAlpha(s string) (float64, bool) {
	f, unit, ok := splitNumber(s)
	if !ok {
		return 0, false
	}
	switch unit {
	case "":
	case "%":
		f /= 100
	default:
		return 0, false
	}
	return clamp01(f), true
}

// parseUnitPercent reads an hsl saturation or lightness; CSS Color 4 allows the
// percent sign to be omitted.
func parseUnitPercent(s string) (float64, bool) {
	f, unit, ok := splitNumber(s)
	if !ok || (unit != "" && unit != "%") {
		return 0, false
	}
	return clamp01(f / 100), true
}

func parseHue(s string) (float64, bool) {
	f, unit, ok := splitNumber(s)
	if !ok {
		return 0, false
	}
	switch unit {
	case "", "deg":
	case "rad":
		f = f * 180 / math.Pi
	case "grad":
		f = f * 0.9
	case "turn":
		f *= 360
	default:
		return 0, false
	}
	f = math.Mod(f, 360)
	if f < 0 {
		f += 360
	}
	return f, true
}

func hslToRGB(h, s, l float64) (uint8, uint8, uint8) {
	f := func(n float64) uint8 {
		k := math.Mod(n+h/30, 12)
		a := s * math.Min(l, 1-l)
		v := l - a*math.Max(-1, math.Min(k-3, math.Min(9-k, 1)))
		return uint8(math.Round(clamp01(v) * 255))
	}
	return f(0), f(8), f(4)
}

// namedColorRGB maps CSS named colors to 0xRRGGBB.
var namedColorRGB = map[string]uint32{
	"aliceblue": 0xf0f8ff, "antiquewhite": 0xfaebd7, "aqua": 0x00ffff, "aquamarine": 0x7fffd4,
	"azure": 0xf0ffff, "beige": 0xf5f5dc, "bisque": 0xffe4c4, "black": 0x000000,
	"blanchedalmond": 0xffebcd, "blue": 0x0000ff, "blueviolet": 0x8a2be2, "brown": 0xa52a2a,
	"burlywood": 0xdeb887, "cadetblue": 0x5f9ea0, "chartreuse": 0x7fff00, "chocolate": 0xd2691e,
	"coral": 0xff7f50, "cornflowerblue": 0x6495ed, "cornsilk": 0xfff8dc, "crimson": 0xdc143c,
	"cyan": 0x00ffff, "darkblue": 0x00008b, "darkcyan": 0x008b8b, "darkgoldenrod": 0xb8860b,
	"darkgray": 0xa9a9a9, "darkgreen": 0x006400, "darkgrey": 0xa9a9a9, "darkkhaki": 0xbdb76b,
	"darkmagenta": 0x8b008b, "darkolivegreen": 0x556b2f, "darkorange": 0xff8c00, "darkorchid": 0x9932cc,
	"darkred": 0x8b0000, "darksalmon": 0xe9967a, "darkseagreen": 0x8fbc8f, "darkslateblue": 0x483d8b,
	"darkslategray": 0x2f4f4f, "darkslategrey": 0x2f4f4f, "darkturquoise": 0x00ced1, "darkviolet": 0x9400d3,
	"deeppink": 0xff1493, "deepskyblue": 0x00bfff, "dimgray": 0x696969, "dimgrey": 0x696969,
	"dodgerblue": 0x1e90ff, "firebrick": 0xb22222, "floralwhite": 0xfffaf0, "forestgreen": 0x228b22,
	"fuchsia": 0xff00ff, "gainsboro": 0xdcdcdc, "ghostwhite": 0xf8f8ff, "gold": 0xffd700,
	"goldenrod": 0xdaa520, "gray": 0x808080, "green": 0x008000, "greenyellow": 0xadff2f,
	"grey": 0x808080, "honeydew": 0xf0fff0, "hotpink": 0xff69b4, "indianred": 0xcd5c5c,
	"indigo": 0x4b0082, "ivory": 0xfffff0, "khaki": 0xf0e68c, "lavender": 0xe6e6fa,
	"lavenderblush": 0xfff0f5, "lawngreen": 0x7cfc00, "lemonchiffon": 0xfffacd, "lightblue": 0xadd8e6,
	"lightcoral": 0xf08080, "lightcyan": 0xe0ffff, "lightgoldenrodyellow": 0xfafad2, "lightgray": 0xd3d3d3,
	"lightgreen": 0x90ee90, "lightgrey": 0xd3d3d3, "lightpink": 0xffb6c1, "lightsalmon": 0xffa07a,
	"lightseagreen": 0x20b2aa, "lightskyblue": 0x87cefa, "lightslategray": 0x778899, "lightslategrey": 0x778899,
	"lightsteelblue": 0xb0c4de, "lightyellow": 0xffffe0, "lime": 0x00ff00, "limegreen": 0x32cd32,
	"linen": 0xfaf0e6, "magenta": 0xff00ff, "maroon": 0x800000, "mediumaquamarine": 0x66cdaa,
	"mediumblue": 0x0000cd, "mediumorchid": 0xba55d3, "mediumpurple": 0x9370db, "mediumseagreen": 0x3cb371,
	"mediumslateblue": 0x7b68ee, "mediumspringgreen": 0x00fa9a, "mediumturquoise": 0x48d1cc, "mediumvioletred": 0xc71585,
	"midnightblue": 0x191970, "mintcream": 0xf5fffa, "mistyrose": 0xffe4e1, "moccasin": 0xffe4b5,
	"navajowhite": 0xffdead, "navy": 0x000080, "oldlace": 0xfdf5e6, "olive": 0x808000,
	"olivedrab": 0x6b8e23, "orange": 0xffa500, "orangered": 0xff4500, "orchid": 0xda70d6,
	"palegoldenrod": 0xeee8aa, "palegreen": 0x98fb98, "paleturquoise": 0xafeeee, "palevioletred": 0xdb7093,
	"papayawhip": 0xffefd5, "peachpuff": 0xffdab9, "peru": 0xcd853f, "pink": 0xffc0cb,
	"plum": 0xdda0dd, "powderblue": 0xb0e0e6, "purple": 0x800080, "rebeccapurple": 0x663399,
	"red": 0xff0000, "rosybrown": 0xbc8f8f, "royalblue": 0x4169e1, "saddlebrown": 0x8b4513,
	"salmon": 0xfa8072, "sandybrown": 0xf4a460, "seagreen": 0x2e8b57, "seashell": 0xfff5ee,
	"sienna": 0xa0522d, "silver": 0xc0c0c0, "skyblue": 0x87ceeb, "slateblue": 0x6a5acd,
	"slategray": 0x708090, "slategrey": 0x708090, "snow": 0xfffafa, "springgreen": 0x00ff7f,
	"steelblue": 0x4682b4, "tan": 0xd2b48c, "teal": 0x008080, "thistle": 0xd8bfd8,
	"tomato": 0xff6347, "turquoise": 0x40e0d0, "violet": 0xee82ee, "wheat": 0xf5deb3,
	"white": 0xffffff, "whitesmoke": 0xf5f5f5, "yellow": 0xffff00, "yellowgreen": 0x9acd32,
}
