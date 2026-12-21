# sceno.nheer.io

The static site includes a [repair demo](https://sceno.nheer.io/#demo), a searchable handbook, Studio, the Traffic lab simulation and a playable worker outage walkthrough. A Cloudflare Worker named `sceno` serves the files. Studio runs entirely in the browser.

## Build and test

Use stable Rust, Node.js 22 or newer and [mask](https://github.com/jacobdeichert/mask). The Studio build needs the WebAssembly target and a matching wasm-bindgen CLI. Install them once.

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked
mask site
```

The build writes to the ignored `website/dist` directory. Set `WASM_BINDGEN` to an executable path if the tool is outside your PATH. The example diagrams, CLI reference, shape and icon catalogs, and error list come from the Rust binary built from this checkout. The release link uses `rust/VERSION`.

The browser tests need Playwright and axe-core. Install them once, then run everything:

```sh
npm install --prefix website --no-save --package-lock=false playwright@1.63.0 axe-core@4.10.3
website/node_modules/.bin/playwright install chromium webkit
mask test-site
mask test-preview
```

- `mask test-preview` opens a temporary local deck in Chromium. It checks the source editor, alternative repairs, undo, external edits, downloads and accessibility.
- `docs.test.mjs` checks internal links and runs the KDL examples through the CLI.
- `unit.test.mjs` compares every result in the demo with `sceno validate`, and a sample of the downloads with `sceno render`. It also tests the Worker and the generated configuration.
- `browser.test.cjs` gives the built files to Chromium under the live site's content security policy. It uses the demo by mouse, keyboard and touch. It checks ten widths, accessibility, the download, the copied commands and the exact requests a visit would send. The touch part also runs in WebKit when it is installed. Add `--shots DIR` to save screenshots.

Check the Worker and its configuration without deploying. The service name is a placeholder:

```sh
mask site
COUNTER_SERVICE=example-counters node website/config.mjs
npx --yes wrangler@4.171.0 deploy --dry-run --config website/.wrangler/production.json
rm website/.wrangler/production.json
```

To look at the page, serve the folder, for example with `python3 -m http.server -d website/dist`.

## Editing the site

- Edit the homepage in `public/index.html`. The build wraps it and the docs in the navigation and page metadata from `layout.mjs`.
- Update chapters in `docs.mjs`. Each section gets a permanent link and a search entry. Search loads its index only when opened. Keep existing chapter and section IDs when revising the text.
- The three homepage examples live in `scenes/`. Their filenames also select Studio templates through the `example` query parameter. New examples need an entry in `build.mjs` and `../rust/web/build.mjs`.
- The build checks that Morrow still produces the committed outage example. It then exports the walkthrough and copies the offline Studio build. Each standalone HTML file includes its own content security policy. The homepage, docs and 404 page use a same-origin policy. Shared framing restrictions live in `public/_headers`.

## The demo

At build time, [the scene generator](../rust/src/site.rs) runs every supported edit to `scenes/checkout.kdl` through the Rust engine. It validates each layout, checks proposed repairs and renders the SVG. The browser looks up those results in `dist/scenes.json`.

The choices are limited so that all of them can be calculated:

- Visitors move one note in steps of 24 pixels and choose between two texts for it.
- The page offers a repair only when Sceno's check approved it. If every suggested move still blocks an arrow or another shape, the page asks the visitor to drag the note to an open spot.
- The page never offers `overlap=allow`, because whether an overlap is intentional is the author's decision.
- **Download KDL** saves the source shown in the demo, including any unresolved overlaps. Open it with `sceno preview checkout.kdl` to keep editing.
- **Download SVG** adds the four Inter fonts in the browser. The file is identical to the one `sceno render --format svg` writes.

To change the diagram, edit `scenes/checkout.kdl`. Update the constants in `../rust/src/site.rs` if the note's position changes, and the shape names in `public/demo.js` if the shapes change. Then run `mask test-site`.

## Daily totals

The page can report seven fixed actions, each at most once per page load:

| Action | Counted when |
| --- | --- |
| `view` | the page is visible |
| `edit` | the note is moved or its text is changed |
| `repair` | a repair is applied |
| `undo` | a change is undone |
| `export` | the SVG is downloaded |
| `install` | an install command is copied |
| `github` | a link to the repository is clicked |

A request has the action's name in its path and no body. The diagram, page addresses, cookies and visitor IDs are never sent. The page sends nothing for automated browsers, local previews, Do Not Track or Global Privacy Control.

Only `/_events/*` runs the Worker. It checks the request again, limits each action to 120 requests per minute and passes the name through a private service binding to the `ScenoMetrics` entrypoint, which adds one to that day's total. The page works the same when counting fails.

## Deploy

1. Deploy the private counter Worker with its `ScenoMetrics` entrypoint first. Its `record(action)` method takes one of the seven names and returns `true` when it has counted it.
2. Check that the GitHub release for the version in `rust/VERSION` exists, because the page links to it.
3. Run `mask test-site`.
4. Sign in to Cloudflare with Wrangler, set `COUNTER_SERVICE` to the counter Worker's name and run `mask deploy-site`. This writes the production configuration to `website/.wrangler/production.json`, which Git ignores, and deploys it with Wrangler 4.171.0. The first deployment creates the domain `sceno.nheer.io`.
5. Run `node website/browser.test.cjs --live`. It sends no counts.

To undo a deployment, open the `sceno` Worker in Cloudflare, choose the last good version under **Deployments** and roll back.

## Assets

The site uses Inter. Studio also uses Big Shoulders Stencil. The font licenses ship alongside the fonts. The build copies the full Inter fonts for SVG downloads.

The homepage illustration and the [README banner](../docs/sceno.png) are original generated illustrations. `public/social.png` is the 1200 × 630 image for link previews. After a change to the hero, run `node website/browser.test.cjs --shots DIR` and copy `DIR/social.png` to `public/social.png`.
