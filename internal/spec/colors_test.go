package spec

import (
	"errors"
	"testing"
)

func TestParseRejectsInvalidColors(t *testing.T) {
	const payload = `red\"/><script>alert(1)</script>`
	for name, source := range map[string]string{
		"fill":         "diagram {\n shape box a \"A\" fill=\"" + payload + "\"\n}",
		"stroke":       "diagram {\n shape box a \"A\" stroke=\"" + payload + "\"\n}",
		"accent":       "diagram {\n shape info a \"A\" accent=\"" + payload + "\"\n}",
		"slide fill":   "diagram {\n slide \"S\" {\n  shape box a \"A\" fill=\"" + payload + "\"\n }\n}",
		"edge color":   "diagram {\n shape box a \"A\"\n shape box b \"B\"\n edge a -> b color=\"" + payload + "\"\n}",
		"theme accent": "diagram accent=\"" + payload + "\" {\n shape box a \"A\"\n}",
		"background":   "diagram background=\"</style><script>x</script>\" {\n shape box a \"A\"\n}",
		"theme var":    "diagram var.card=\"" + payload + "\" {\n shape box a \"A\"\n}",
	} {
		var invalid *ColorError
		if _, err := LoadKDL([]byte(source)); !errors.As(err, &invalid) {
			t.Errorf("%s: expected ColorError, got %v", name, err)
		}
	}
	valid := "diagram background=transparent accent=\"rebeccapurple\" var.transparent=\"true\" var.card=\"rgb(1, 2, 3)\" {\n shape box a \"A\" fill=#abc stroke=\"none\"\n}"
	if _, err := LoadKDL([]byte(valid)); err != nil {
		t.Fatal(err)
	}
}
