package theme

import (
	"regexp"
	"strings"
)

// ColorSyntax describes the values ValidColor accepts, for diagnostics.
const ColorSyntax = "#rgb, #rrggbb (optionally with alpha), rgb(), rgba(), hsl(), hsla(), a CSS color name, none, or transparent"

const colorComponent = `[+-]?(?:[0-9]+(?:\.[0-9]+)?|\.[0-9]+)(?:%|deg|rad|grad|turn)?`

var (
	hexColor = regexp.MustCompile(`^#(?:[0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})$`)
	// Three components and an optional alpha, comma or space separated.
	functionColor = regexp.MustCompile(`^(?:rgb|rgba|hsl|hsla)\( *` +
		colorComponent + `(?:(?: *, *| +)` + colorComponent + `){2}` +
		`(?:(?: *[,/] *| +)` + colorComponent + `)? *\)$`)
)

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

// ValidColor reports whether value is a plain color literal. The grammar is
// deliberately closed: colors are copied into SVG attributes and CSS.
func ValidColor(value string) bool {
	v := strings.ToLower(strings.TrimSpace(value))
	// Reject control characters before trimming could hide them.
	if strings.ContainsAny(value, "\r\n\t\f\b\x00") {
		return false
	}
	return namedColors[v] || hexColor.MatchString(v) || functionColor.MatchString(v)
}
