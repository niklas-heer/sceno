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

// ValidColor reports whether value is a plain color literal. The grammar is
// deliberately closed: colors are copied into SVG attributes and CSS.
func ValidColor(value string) bool {
	if strings.EqualFold(strings.Trim(value, " "), "currentcolor") {
		return true
	}
	_, ok := ParseColor(value)
	return ok
}
