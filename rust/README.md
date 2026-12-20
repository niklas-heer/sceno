# Sceno Studio and the experimental Rust engine

Use Studio to edit KDL offline, place shapes by name and generate a diagram from a Morrow component. The Rust CLI and Studio use the same parser, layout, routing, scoring and SVG renderer. The released `sceno` command, local preview, website and packages still use Go.

## Open Studio

From the repository root, install [mask](https://github.com/jacobdeichert/mask), stable Rust and Node.js 22 or newer. Add the WebAssembly target and the CLI version pinned by this crate.

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked
mask rust-studio
```

Open `rust/target/sceno-studio.html` in a browser. You can copy that single file to another computer. It includes the engine, sample files, fonts and Morrow compiler. It needs no server or network connection.

1. Select **Receipt** in the sample. Choose **Below**, select **queue** and click **Place**. The editor replaces `leftOf=db` with `below=queue`. You can also drag a shape to adjust its position in four-pixel steps. If a move would cause a collision, Studio puts the shape back and keeps the source unchanged. The placement controls stay open so you can try another direction.
2. Open **Examples** and select **presentation.kdl** to step through a deck. The score in the preview applies to the selected slide.
3. Try **Morrow**. Change the value of `wrap` from 4 to 3 and choose **Generate KDL**. The component lays out the stages in alternating rows. You can edit the generated diagram or undo the replacement.
4. Save the source with **Export → KDL source** or Ctrl/⌘+S. The browser downloads a copy. Edits live in this tab until you save them. Reloading discards them.

Click **Review** under a collision to check a proposed move against the current source. If the move resolves that collision without creating a new structural problem, Studio shows the changed line and enables **Apply repair**. Otherwise, it explains why the move failed and leaves your source alone. Undo restores the previous line. Put each shape on its own line for automatic edits.

While the source is invalid, Studio dims the previous drawing and disables slide navigation and all downloads except KDL.

SVG and 2× PNG downloads use the current slide. HTML includes the whole deck. Use the native CLI for a vector PDF.

## Run the native engine

```sh
mask rust-build
bin=rust/target/release/sceno-rs
"$bin" validate -i examples/relative-placement.kdl --json
"$bin" advise -i examples/relative-placement.kdl --json
"$bin" describe -i examples/relative-placement.kdl --json
"$bin" render -i examples/relative-placement.kdl -o rust/target/flow --all
"$bin" render -i examples/slides-demo.kdl --slide 2 -o rust/target/page.svg
```

Use `-i -` for standard input. For an extensionless output name, Rust defaults to SVG. Use `-format png,pdf` to choose formats or `-format all` for every format. Sceno creates missing output directories. For decks, `--all` writes numbered SVG and PNG files, an HTML view of slide one, a PDF and a `.slides.html` presentation.

Use `validate` to gate a build. It exits with status 1 when the diagram has errors. You can still run `advise` and `describe` to inspect a collision. If parsing fails, `describe` exits with status 2 because it has no geometry to show.

With `--json`, the three diagnostic commands share a compact report. It includes the minimum slide score, individual scores, findings, shape bounds, title and icon positions, connector points and label boxes. Lines and slide numbers start at one. Zero means the issue has no associated line or slide. The report may suggest `overlap=allow` for an intentional overlap. You must make that edit by hand. Studio only applies position changes that pass review.

## Write a component

KDL stays declarative. Only the explicit **Generate KDL** action or `expand` command runs Morrow.

```sh
rust/target/release/sceno-rs expand -i rust/examples/deploy-flow.mr \
  --data rust/examples/deploy-flow.input > rust/target/deploy.kdl
./sceno validate -i rust/target/deploy.kdl --json
```

[The example component](examples/deploy-flow.mr) reads [a list of stages](examples/deploy-flow.input) and returns [ordinary KDL](examples/deploy-flow.kdl). Each component exports `pub fn expand(input: String) -> Result<String, String>` or returns a plain `String`. Expansion rejects host calls. The VM has a 16 MiB memory budget, five million fuel units and a call depth of 64. Script, input and output limits are 64, 32 and 256 KiB. These VM limits do not bound total compiler or browser memory.

A plain Cargo build leaves Morrow, PNG and PDF out. `mask rust-build` enables both Cargo features, `morrow` and `export`. Studio enables Morrow and uses browser rasterization for PNG.

## Check compatibility

Run `mask rust-check` from the repository root with the usual Go build prerequisites. It runs the Rust tests and lint checks, verifies the Go baseline, compares Rust with it and exercises every native export. For browser tests, follow the [website test setup](../website/README.md) to install Playwright, Chromium and axe-core, then run `mask test-studio`. Run `SCENO_WEBKIT=1 node --test rust/web/browser.test.cjs` to test WebKit too.

The [reference data](tests/contract.json) covers the repository examples, starter files and ten focused cases. [The comparison](tools/compare.mjs) records diagnostic codes, slide numbers, repair targets and properties, scores, node IDs, kinds, labels, bounds, interior measurements, routes, label boxes, SVG viewports and the text and position of each visible SVG text run. It normalizes line breaks for Go's display labels, rounds geometry to six decimal places and allows half a pixel for node bounds. Use `node rust/tools/compare.mjs --record` only after reviewing an intentional Go change. Review the fixture diff before committing it.

### What still needs Go

- The prototype covers a subset of the CLI. Keep using Go for `init`, `docs`, `preview`, explicit sketch painting, existing automation and the full scene stack, ASCII map and repair catalog. KDL `style=sketch` controls routing in both engines. Both default to polished painting. The Rust CLI prints a reminder when rendering a file that requests sketch styling.
- Studio can repair node collisions. Go also checks and offers repairs for other findings. The Rust parser rejects some ambiguous inputs Go accepts, including shapes outside slide blocks in a deck.
- Matching geometry does not guarantee identical pixels. SVG text sizes may be fractional. Rust PDF keeps text selectable and omits the soft SVG shadow. Its font subsets are per page. The browser and native PNG renderers differ.
- The router limits repeated work on very crowded diagrams. A stress test with 144 nodes and 200 edges produced different routes and collision counts after Rust reached its cap. Test dense diagrams with Go before relying on them.

The [evaluation decision](../decisions/2026-12-20_225348386_evaluate-rust-alongside-go.md) keeps Go as the release reference. See the [local comparison](measurements.md) for what the prototype has demonstrated.
