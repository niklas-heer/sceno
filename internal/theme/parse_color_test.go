package theme

import (
	"math"
	"strings"
	"testing"
)

func TestParseColorMatchesCSS(t *testing.T) {
	for _, tc := range []struct {
		in   string
		want RGBA
	}{
		{"#09090b", RGBA{9, 9, 11, 1}},
		{"#ABC", RGBA{0xaa, 0xbb, 0xcc, 1}},
		{"#f008", RGBA{255, 0, 0, float64(0x88) / 255}},
		{"#11223380", RGBA{0x11, 0x22, 0x33, float64(0x80) / 255}},
		{"rebeccapurple", RGBA{0x66, 0x33, 0x99, 1}},
		{" Tomato ", RGBA{0xff, 0x63, 0x47, 1}},
		{"rgb(255, 128, 0)", RGBA{255, 128, 0, 1}},
		{"rgb(100% 50% 0%)", RGBA{255, 128, 0, 1}},
		{"rgba(9,9,11,0.05)", RGBA{9, 9, 11, 0.05}},
		{"rgb(10 20 30 / 50%)", RGBA{10, 20, 30, 0.5}},
		{"hsl(120, 100%, 25%)", RGBA{0, 128, 0, 1}},
		{"hsl(0.5turn 100% 50%)", RGBA{0, 255, 255, 1}},
		{"hsla(240deg, 100%, 50%, 0.25)", RGBA{0, 0, 255, 0.25}},
		{"hsl(-120 100% 50%)", RGBA{0, 0, 255, 1}},
		{"transparent", RGBA{}},
		{"none", RGBA{}},
	} {
		got, ok := ParseColor(tc.in)
		if !ok || got.R != tc.want.R || got.G != tc.want.G || got.B != tc.want.B || math.Abs(got.A-tc.want.A) > 1e-9 {
			t.Errorf("ParseColor(%q) = %+v, %v; want %+v", tc.in, got, ok, tc.want)
		}
	}
}

func TestParseColorRejectsUnresolvable(t *testing.T) {
	for _, in := range []string{"", "currentColor", "#12", "notacolor", "rgb(1deg 2 3)", "url(#x)"} {
		if got, ok := ParseColor(in); ok {
			t.Errorf("ParseColor(%q) = %+v, want rejection", in, got)
		}
	}
}

// Every name ValidColor accepts must resolve, or PDF silently paints a default.
func TestParseColorCoversEveryValidName(t *testing.T) {
	for name := range namedColors {
		if name == "currentcolor" {
			continue
		}
		if _, ok := ParseColor(name); !ok {
			t.Errorf("valid color name %q has no RGB value", name)
		}
	}
	if len(namedColorRGB) != len(namedColors)-3 {
		t.Errorf("namedColorRGB has %d entries, ValidColor accepts %d names", len(namedColorRGB), len(namedColors)-3)
	}
}

var namedColors = func() map[string]bool {
	names := map[string]bool{}
	for _, name := range strings.Fields(`
		none transparent currentcolor
		aliceblue antiquewhite aqua aquamarine azure beige bisque black blanchedalmond blue blueviolet brown
		burlywood cadetblue chartreuse chocolate coral cornflowerblue cornsilk crimson cyan darkblue darkcyan
		darkgoldenrod darkgray darkgreen darkgrey darkkhaki darkmagenta darkolivegreen darkorange darkorchid
		darkred darksalmon darkseagreen darkslateblue darkslategray darkslategrey darkturquoise darkviolet
		deeppink deepskyblue dimgray dimgrey dodgerblue firebrick floralwhite forestgreen fuchsia gainsboro
		ghostwhite gold goldenrod gray green greenyellow grey honeydew hotpink indianred indigo ivory khaki
		lavender lavenderblush lawngreen lemonchiffon lightblue lightcoral lightcyan lightgoldenrodyellow
		lightgray lightgreen lightgrey lightpink lightsalmon lightseagreen lightskyblue lightslategray
		lightslategrey lightsteelblue lightyellow lime limegreen linen magenta maroon mediumaquamarine
		mediumblue mediumorchid mediumpurple mediumseagreen mediumslateblue mediumspringgreen mediumturquoise
		mediumvioletred midnightblue mintcream mistyrose moccasin navajowhite navy oldlace olive olivedrab
		orange orangered orchid palegoldenrod palegreen paleturquoise palevioletred papayawhip peachpuff peru
		pink plum powderblue purple rebeccapurple red rosybrown royalblue saddlebrown salmon sandybrown
		seagreen seashell sienna silver skyblue slateblue slategray slategrey snow springgreen steelblue tan
		teal thistle tomato turquoise violet wheat white whitesmoke yellow yellowgreen`) {
		names[name] = true
	}
	return names
}()
