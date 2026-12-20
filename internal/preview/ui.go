package preview

import (
	"bytes"
	"embed"
	"io/fs"
	"net/http"
	"time"

	"github.com/niklas-heer/sceno/internal/fonts"
)

//go:embed web/*.html web/*.css web/app.js web/state.js
var webAssets embed.FS

// WebHandler serves the self-contained preview interface. API routes should
// be registered before the root handler; assets require no network access.
func WebHandler() http.Handler {
	assets, err := fs.Sub(webAssets, "web")
	if err != nil {
		panic(err)
	}
	mux := http.NewServeMux()
	mux.Handle("/", http.FileServer(http.FS(assets)))
	// Serve each embedded face once per browser session, independent of slide count.
	for name, data := range map[string][]byte{
		"Regular": fonts.RegularBytes(), "Medium": fonts.MediumBytes(),
		"SemiBold": fonts.SemiBoldBytes(), "Bold": fonts.BoldBytes(),
	} {
		mux.HandleFunc("GET /fonts/Inter-"+name+".ttf", func(w http.ResponseWriter, r *http.Request) {
			w.Header().Set("Content-Type", "font/ttf")
			w.Header().Set("Cache-Control", "private, max-age=3600")
			http.ServeContent(w, r, name+".ttf", time.Time{}, bytes.NewReader(data))
		})
	}
	return mux
}
