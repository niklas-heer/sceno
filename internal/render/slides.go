package render

import (
	"fmt"
	"strings"

	"github.com/niklas-heer/sceno/internal/fonts"
	"github.com/niklas-heer/sceno/internal/model"
)

// SlidesHTML renders a self-contained presentation (keyboard + scroll-snap).
func SlidesHTML(deck model.Deck) string {
	useDeckPalette(deck)
	aspect := deck.SlideAspect
	if aspect == "" {
		aspect = Aspect16x9
	}
	sw, _ := SlideSize(aspect)
	title := deck.Title
	if title == "" {
		title = "Diagram"
	}
	bodyClass := ""
	if paint.Mode == "dark" {
		bodyClass = ` class="dark"`
	}
	var b strings.Builder
	b.WriteString("<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">")
	fmt.Fprintf(&b, "<title>%s</title>", xmlEsc(title))
	b.WriteString(fonts.HTMLStyle())
	b.WriteString("<style>")
	b.WriteString(paint.CSSVars())
	b.WriteString(paint.SlideCSS())
	b.WriteString(`
*{box-sizing:border-box}html,body{margin:0;height:100%;font-family:Inter,ui-sans-serif,system-ui,sans-serif;background:var(--background);color:var(--foreground)}
.deck{height:100vh;height:100dvh;overflow-y:auto;scroll-snap-type:y mandatory;scroll-behavior:smooth}
.slide{scroll-snap-align:start;height:100%;display:grid;grid-template-columns:minmax(0,1fr);place-items:center;padding:16px 3vw 76px}
.slide-inner svg{display:block;width:100%;height:100%}
.nav{position:fixed;inset:auto 3vw 16px;z-index:10;display:flex;align-items:center;gap:8px;font-size:14px}
.nav output{margin-right:auto;font-variant-numeric:tabular-nums}
.nav button{font:inherit;border:1px solid var(--border);background:var(--card);color:var(--foreground);padding:10px 14px;border-radius:var(--radius);cursor:pointer}
.nav button:hover{background:var(--muted)}
.nav button[aria-disabled=true]{opacity:.5;cursor:default}
.slide-inner{width:100%;max-width:min(94vw,` + fmt.Sprintf("%.0fpx", sw) + `,calc((100dvh - 92px) * (` + aspectRatioCSS(aspect) + `)));aspect-ratio:` + aspectRatioCSS(aspect) + `;border:1px solid var(--border);border-radius:calc(var(--radius) * 2);box-shadow:0 1px 2px var(--ring),0 16px 48px rgb(9 9 11 / 6%);overflow:hidden}
@media(prefers-reduced-motion:reduce){.deck{scroll-behavior:auto}}
@media print{.nav{display:none}.deck{overflow:visible;height:auto}.slide{height:100vh;padding:0;break-after:page}.slide:last-child{break-after:auto}.slide-inner{border:0;box-shadow:none}}
</style></head><body` + bodyClass + `>`)
	b.WriteString(`<nav class="nav" aria-label="Slide navigation"><output id="position" aria-live="polite"></output><button type="button" id="prev" title="Previous slide (←)">← Previous</button><button type="button" id="next" title="Next slide (→)">Next →</button></nav>`)
	b.WriteString(`<div class="deck" id="deck">`)
	for i, d := range deck.Slides {
		if d.SlideAspect == "" {
			d.SlideAspect = aspect
		}
		useDiagramPalette(d)
		b.WriteString(`<section class="slide" data-index="` + fmt.Sprint(i) + `">`)
		// Keep code, routes, and chrome in the same computed scene as every
		// other export; separate HTML flow would invalidate describe geometry.
		b.WriteString(`<div class="slide-inner">`)
		b.WriteString(PolishedSVGSlideWithOptions(d, SVGOptions{DropShadow: true, OmitFonts: true}))
		b.WriteString(`</div>`)
		b.WriteString(`</section>`)
	}
	b.WriteString(`</div><script>
(function(){
  const deck=document.getElementById('deck');
  const slides=[...deck.querySelectorAll('.slide')];
  const prev=document.getElementById('prev'), next=document.getElementById('next');
  const position=document.getElementById('position');
  let i=-1, syncTimer;
  function show(n){
    if(n===i)return;
    i=n;
    position.textContent=(i+1)+' / '+slides.length;
    prev.setAttribute('aria-disabled',String(i===0));
    next.setAttribute('aria-disabled',String(i===slides.length-1));
  }
  function go(n){
    if(n<0||n>=slides.length)return;
    clearTimeout(syncTimer);
    show(n);
    slides[i].scrollIntoView({block:'start'});
  }
  prev.onclick=()=>go(i-1);
  next.onclick=()=>go(i+1);
  document.onkeydown=(e)=>{
    if(e.altKey||e.ctrlKey||e.metaKey||e.key===' '&&e.target.closest('button'))return;
    switch(e.key){
      case 'ArrowRight':case ' ':case 'PageDown':go(i+1);break;
      case 'ArrowLeft':case 'PageUp':go(i-1);break;
      case 'Home':go(0);break;
      case 'End':go(slides.length-1);break;
      default:return;
    }
    e.preventDefault();
  };
  // A cancelled animation can fire scrollend after the next key press.
  // Keep the requested index until scrolling settles, including manual scrolls.
  deck.onscroll=()=>{
    clearTimeout(syncTimer);
    syncTimer=setTimeout(()=>{
      const visible=Math.round(deck.scrollTop/deck.clientHeight);
      show(Math.max(0,Math.min(slides.length-1,visible)));
    },120);
  };
  show(0);
})();
</script></body></html>`)
	return b.String()
}

func aspectRatioCSS(aspect string) string {
	switch aspect {
	case Aspect4x3:
		return "4 / 3"
	default:
		return "16 / 9"
	}
}
