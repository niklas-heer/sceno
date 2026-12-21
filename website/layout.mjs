// Shared document shell for the homepage and handbook.
export const repo = "https://github.com/niklas-heer/sceno";
export const origin = "https://sceno.nheer.io";
export const escape = (text) =>
  text.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;").replaceAll('"', "&quot;");

const paths = {
  arrow: "M4 12h16m-7-7 7 7-7 7",
  open: "M5 19 19 5M6 5h13v13",
  play: "M6 4v16l13-8Z",
  search: "M16 16l5 5M18 10a8 8 0 1 1-16 0 8 8 0 1 1 16 0Z",
  copy: "M9 9h11v12H9zM5 16H3V3h11v2",
  menu: "M3 7h18M3 17h18",
  code: "M7 6l-6 6 6 6M17 6l6 6-6 6M14 3l-4 18",
};
export const icon = (name) =>
  `<svg aria-hidden="true" class="i" viewBox="0 0 24 24"><path d="${paths[name]}"/></svg>`;
export function page({ path, title, description, body, docs = false }) {
  const name = escape(title);
  const summary = escape(description);
  return `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta http-equiv="Content-Security-Policy" content="default-src 'self'">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>${name}</title>
  <meta name="description" content="${summary}">
  <meta name="theme-color" content="#faf9f5">
  <link rel="canonical" href="${origin}${path}">
  <meta property="og:url" content="${origin}${path}">
  <meta property="og:type" content="website">
  <meta property="og:title" content="${name}">
  <meta property="og:description" content="${summary}">
  <meta property="og:image" content="${origin}/social.png">
  <meta property="og:image:alt" content="Sceno. Architecture diagrams from text.">
  <meta name="twitter:card" content="summary_large_image">
  <link rel="icon" href="/icon.svg">
  <link rel="preload" href="/fonts/Inter-Bold.woff2" as="font" type="font/woff2" crossorigin>
  <link rel="stylesheet" href="/style.css">
  ${docs ? '<link rel="stylesheet" href="/docs.css">' : ""}
  <script src="/site.js" type="module"></script>
  <script src="/${docs ? "docs" : "app"}.js" type="module"></script>
</head>
<body${docs ? ' class="docs"' : ""}>
  <a class="skip" href="#main">Skip to content</a>
  <header class="mast">
    <div class="wrap">
      <a class="brand" href="/"><img src="/icon.svg" width="38" height="38" alt="">Sceno</a>
      <nav id="menu" aria-label="Main">
        <a href="/docs/"${docs ? ' aria-current="true"' : ""}>Documentation</a>
        <a href="/#examples">Examples</a>
        <a href="/#demo">Repair demo</a>
        <a href="/#install">Install</a>
      </nav>
      <div class="toolbar">
        <a class="github" href="${repo}" data-count="github">GitHub ${icon("open")}</a>
        <a class="button ink" href="/studio/">Open Studio ${icon("open")}</a>
        <button id="toggle" aria-expanded="false" aria-controls="menu" aria-label="Menu" hidden>${icon("menu")}</button>
      </div>
    </div>
  </header>
  <main id="main">${body}</main>
  <footer>
    <div class="wrap">
      <nav aria-label="Footer">
        <a class="brand" href="/"><img src="/icon.svg" width="28" height="28" alt="">Sceno</a>
        <a href="/docs/">Docs</a>
        <a href="${repo}#readme" data-count="github">README</a>
        <a href="${repo}/blob/main/LICENSE" data-count="github">MIT license</a>
        <a href="https://nheer.io/?v=1">More projects</a>
        <a href="https://nheer.com/imprint/">Imprint</a>
      </nav>
      <p>Built by <a href="https://nheer.com/">Niklas Heer</a>.</p>
      ${docs ? "" : "<p>Daily totals count visits, edits, repairs, undos, SVG downloads, install copies and GitHub clicks once per page load. No cookies or visitor IDs. Do Not Track and Global Privacy Control disable counting.</p>"}
    </div>
  </footer>
  <p id="copied" class="sr" role="status"></p>
</body>
</html>`;
}

// Only decorate tokens. Selecting or copying a sample returns the original KDL.
function highlight(source) {
  return source
    .split(/("(?:[^"\\]|\\.)*"|\b(?:diagram|shape|edge|slide|code)\b|\b[\w.]+(?==)|#[a-fA-F0-9]{3,8}|->)/g)
    .map((s, i) => {
      if (i % 2 === 0) return escape(s);
      const kind =
        s[0] === '"' || s[0] === "#" ? "value" : /^(diagram|shape|slide|edge|code|->)$/.test(s) ? "keyword" : "prop";
      return `<span class="${kind}">${escape(s)}</span>`;
    })
    .join("");
}
export function snippet(text, name = "Terminal", kdl = false) {
  return `<figure class="snippet"><figcaption>${icon("code")}${name}
    <button class="copy" aria-label="Copy ${name}">${icon("copy")}<span>Copy</span></button></figcaption>
    <pre${kdl ? " data-kdl" : ""} tabindex="0" aria-label="${name}"><code>${kdl ? highlight(text) : escape(text)}</code></pre></figure>`;
}
