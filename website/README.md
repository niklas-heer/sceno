# sceno.nheer.io

The website is a static page with a [demo diagram](https://sceno.nheer.io/#demo). Visitors move a note, cause an overlap, read what Sceno measured, review a repair, apply it and undo it. A Cloudflare Worker named `sceno` serves the page.

## Build and test

You need Go 1.27.1 or newer, Node.js 22 or newer and [mask](https://github.com/jacobdeichert/mask). `mask site` builds the page in `website/dist`, which Git ignores. It reads the version from `internal/version/VERSION`.

The browser tests need Playwright and axe-core. Install them once, then run everything:

```sh
npm install --prefix website --no-save --package-lock=false playwright@1.63.0 axe-core@4.10.3
website/node_modules/.bin/playwright install chromium webkit
mask test-site
mask test-preview
```

- `mask test-preview` opens a temporary local deck in Chromium. It checks the source editor, alternative repairs, undo, external edits, downloads and accessibility.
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

## The demo

The demo doesn't run Sceno in the browser. During the build, `scenes/main.go` runs every edit a visitor can make in `scenes/checkout.kdl` through Sceno's Go packages: validation, the repair check that `sceno preview` uses, and the SVG export. `dist/scenes.json` holds the results, and `public/demo.js` looks them up.

The choices are limited so that all of them can be calculated:

- Visitors move one note in steps of 24 pixels and choose between two texts for it.
- The page offers a repair only when Sceno's check approved it. If every suggested move still blocks an arrow or another shape, the page asks the visitor to drag the note to an open spot.
- The page never offers `overlap=allow`, because whether an overlap is intentional is the author's decision.
- **Download KDL** saves the source shown in the demo, including any unresolved overlaps. Open it with `sceno preview checkout.kdl` to keep editing.
- **Download SVG** adds the four Inter fonts in the browser. The file is identical to the one `sceno render --format svg` writes.

To change the diagram, edit `scenes/checkout.kdl`. Update the constants in `scenes/main.go` if the note's position changes, and the shape names in `public/demo.js` if the shapes change. Then run `mask test-site`.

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
2. Check that the GitHub release for the version in `internal/version/VERSION` exists, because the page links to it.
3. Run `mask test-site`.
4. Sign in to Cloudflare with Wrangler, set `COUNTER_SERVICE` to the counter Worker's name and run `mask deploy-site`. This writes the production configuration to `website/.wrangler/production.json`, which Git ignores, and deploys it with Wrangler 4.171.0. The first deployment creates the domain `sceno.nheer.io`.
5. Run `node website/browser.test.cjs --live`. It sends no counts.

To undo a deployment, open the `sceno` Worker in Cloudflare, choose the last good version under **Deployments** and roll back.

## Assets

The headings use [Big Shoulders Stencil](https://github.com/xotypeco/big_shoulders) at weight 800, reduced to the characters the page needs ([license](public/fonts/BigShoulders-OFL.txt)). The text uses Inter, reduced in the same way from `internal/fonts/data`. The build copies Inter's license and its full fonts for the download.

`public/social.png` is the 1200 × 630 picture for link previews. After a change to the headline or the demo, run `node website/browser.test.cjs --shots DIR` and copy `DIR/social.png`.
