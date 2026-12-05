package render

import "testing"

func TestPDFText(t *testing.T) {
	for input, want := range map[string]string{
		"plain Ünïcode ✓":                   "plain Ünïcode ✓",
		"Launch \U0001F680":                 "Launch □",
		"two \U0001F680\U0001F680":          "two □□",
		"❤️":                                "❤",
		"\U0001F468‍\U0001F469‍\U0001F467!": "□!",
		"\U0001F44D\U0001F3FD":              "□",
		"\U0001F3F4\U000E0067\U000E007F":    "□",
		"a‍b":                               "ab",
		"1️⃣":                               "1⃣",
		"❤️‍\U0001F525":                     "❤□",
	} {
		if got := pdfText(input); got != want {
			t.Errorf("pdfText(%q) = %q, want %q", input, got, want)
		}
	}
}
