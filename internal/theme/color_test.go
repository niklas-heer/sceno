package theme

import (
	"strings"
	"testing"

	"github.com/niklas-heer/sceno/internal/model"
)

func TestValidColor(t *testing.T) {
	for _, value := range []string{
		"#fff", "#FFFA", "#7c3aed", "#7c3aed80", "red", "RebeccaPurple", "none", "transparent", "currentColor",
		"rgb(1,2,3)", "rgba(9, 9, 11, 0.05)", "rgb(10% 20% 30% / .5)", "hsl(120deg, 50%, 50%)", "hsla(1,2%,3%,4%)",
	} {
		if !ValidColor(value) {
			t.Errorf("rejected %q", value)
		}
	}
	for _, value := range []string{
		"", "#12", "#12345", "#ggg", "7c3aed", "notacolor", "red;}", `red"/><script>`, "red</style>",
		"url(#x)", "javascript:alert(1)", "var(--x)", "rgb(1,2)", "rgb(1,2,3);color:red", "rgb(a,b,c)", "rgb(1deg 2 3)", "hsl(20% 50% 50%)", "rgba(0 1 2 / 1rad)", "red\n",
	} {
		if ValidColor(value) {
			t.Errorf("accepted %q", value)
		}
	}
}

func TestResolveIgnoresInvalidColors(t *testing.T) {
	p := Resolve(model.ThemeConfig{Vars: map[string]string{
		"background": "</style><script>alert(1)</script>",
		"card":       "red;}body{x:y",
		"foreground": "#123456",
	}})
	if strings.Contains(p.CSSVars()+p.SlideCSS()+p.BgCanvas, "script") || p.BgCard != LightPalette().BgCard {
		t.Fatalf("invalid color reached the palette: %+v", p)
	}
	if p.FgPrimary != "#123456" {
		t.Fatalf("valid color ignored: %s", p.FgPrimary)
	}
}
