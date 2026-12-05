package render

import "strings"

// pdfMissingRune stands in for characters go-pdf/fpdf cannot encode. Inter
// includes this glyph.
const pdfMissingRune = '□'

// pdfText prepares text for go-pdf/fpdf, which panics on runes outside the
// Basic Multilingual Plane. Each unsupported emoji becomes one placeholder;
// joiners, variation selectors, skin tones, and tags are dropped so measured
// and drawn text stay identical. Apply it before measuring and drawing.
func pdfText(s string) string {
	var out strings.Builder
	joined := false
	var last rune
	for _, r := range s {
		switch {
		case r == '‍':
			joined = last == pdfMissingRune
			continue
		case r >= '︀' && r <= '️', r >= 0xE0000:
			continue
		case r >= 0x1F3FB && r <= 0x1F3FF && last == pdfMissingRune:
			continue
		case r > 0xFFFF:
			if joined {
				joined = false
				continue
			}
			r = pdfMissingRune
		}
		joined = false
		last = r
		out.WriteRune(r)
	}
	return out.String()
}
