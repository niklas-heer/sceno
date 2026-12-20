package main

import "testing"

func TestCheckRenderStyle(t *testing.T) {
	for _, style := range []string{"polished", "sketch"} {
		if err := checkRenderStyle(style); err != nil {
			t.Fatalf("%s: %v", style, err)
		}
	}
	for _, style := range []string{"", "Polished", "polish"} {
		if err := checkRenderStyle(style); err == nil {
			t.Fatalf("accepted unknown style %q", style)
		}
	}
}
