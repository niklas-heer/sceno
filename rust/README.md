# Sceno Studio and the Rust CLI

Use Studio to edit KDL offline, place shapes by name and generate a diagram from a Morrow component. The Rust CLI and Studio use the same parser, layout, routing, scoring and SVG renderer. The local preview and website examples also use this engine.

## Open Studio

From the repository root, install [mask](https://github.com/jacobdeichert/mask), stable Rust and Node.js 22 or newer. Add the WebAssembly target and the CLI version pinned by this crate.

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked
mask rust-studio
```

Open `rust/target/sceno-studio.html` in a browser. You can copy that single file to another computer. It includes the engine, sample files, fonts and Morrow compiler. It needs no server or network connection.

1. Select **Receipt** in the sample. Choose **Below**, select **queue** and click **Place**. The editor replaces `leftOf=db` with `below=queue`. With **Snap** on, drag a shape toward an open slot to preview the new position and routes. Drop to write a relative position. Hold **Alt** or turn off **Snap** for four-pixel nudges. Press **Esc** to cancel. If a move would cause a collision, Studio puts the shape back and keeps the source unchanged. The placement controls stay open so you can try another direction.
2. Open **Examples** and select **presentation.kdl** to step through a deck. The score in the preview applies to the selected slide.
3. Try **Morrow**. Change the value of `wrap` from 4 to 3 and choose **Generate KDL**. The component lays out the stages in alternating rows. You can edit the generated diagram or undo the replacement.
4. Save the source with **Export → KDL source** or Ctrl/⌘+S. The browser downloads a copy. Edits live in this tab until you save them. Reloading discards them.

Click **Review** under a collision to check a proposed move against the current source. If the move resolves that collision without creating a new structural problem, Studio shows the changed line and enables **Apply repair**. Otherwise, it explains why the move failed and leaves your source alone. Undo restores the previous line. Put each shape on its own line for automatic edits.

While the source is invalid, Studio dims the previous drawing and disables slide navigation and all downloads except KDL.

SVG and 2× PNG downloads use the current slide. HTML includes the whole deck. Use the native CLI for a vector PDF.

## Try Traffic lab

Choose **Traffic lab** in Studio, or open the standalone `rust/target/traffic.simulation.html` built by `mask rust-studio`. The [Morrow model](examples/traffic.mr) simulates a queue feeding one to six workers. Each step adds the incoming requests, then processes as much of the queue as the active workers can handle.

1. Select **Reset** and press **+1 s**. Two workers each handle 1,000 requests per second. With 2,400 arriving, 400 wait.
2. Enable **Autoscale** and press **+1 s** again. The third worker brings capacity to 3,000. The pool handles all 2,800 requests, including the backlog.
3. Press **Play** and choose **Spike**. The pool adds at most one worker per second. Increase capacity per worker or lower the incoming rate to drain the queue.

Use the arrow keys to change incoming traffic by 100 requests per second or worker capacity by 50. Hold **Shift** for single requests. Changing either slider while paused updates the rates and queue color without advancing time.

**Save HTML** creates an offline copy that opens paused. **Edit snapshot** opens the current frame as editable KDL in Studio. Undo restores the previous document. The standalone lab offers **Save KDL** instead. To reproduce a snapshot in Studio, choose **Morrow → Traffic lab step → Use last snapshot input**. Open **Edit component code** to inspect or change the model for this draft.

To run one step in the CLI, edit [traffic.input](examples/traffic.input) and run the following command. The first line of the output records the resulting worker count, queue length and throughput. For the next step, copy the new `queued` and `workers` values into the input.

```sh
./sceno expand -i rust/examples/traffic.mr --data rust/examples/traffic.input
```

## Play a walkthrough

In Studio, choose **Examples → worker-outage.kdl**, then **Walkthrough** in the preview toolbar. Click any step, use the arrow keys or press **Play**. **Home** and **End** jump to the first and last steps. Press **Z** to zoom, **Esc** to return to the editor. **Export → Walkthrough** downloads one offline HTML file. The local `sceno preview` also offers this download for the saved deck.

Try **Morrow → Worker outage walkthrough** to change the example. Set `outage` to 30 and choose **Generate KDL**. The peak queue grows from 1,200 to 3,600 jobs. You can compare the two recovery options or undo the replacement. The component uses fixed arrival and processing rates. It rounds clearance times up to whole minutes and splits incoming work evenly across workers once the queue empties.

To build the same file from the command line, edit [the input](examples/worker-outage.input) and run these commands from the repository root.

```sh
mkdir -p output
./sceno expand -i rust/examples/worker-outage.mr --data rust/examples/worker-outage.input > output/outage.kdl
./sceno render -i output/outage.kdl -format walkthrough -o output/outage
```

To make your own walkthrough, start with any deck. Each slide becomes a step. Keep the same shape IDs and coordinates for services that stay put. The player fits the steps into one shared frame. Solid connectors show motion by default unless the browser requests reduced motion. Use **Animate flow** to toggle it.

```kdl
diagram slide=16x9 {
  slide "Worker offline" caption="Jobs accumulate for ten minutes." meter="Queued jobs" start=0 end=1200 durationMs=1500 {
    shape box q "Queue"
    shape box w "Offline" rightOf=q
    edge q -> w dashed=true
  }
  slide "Recovery" caption="The worker catches up." meter="Queued jobs" start=1200 end=0 durationMs=6000 {
    shape box q "Queue"
    shape box w "Running" rightOf=q
    edge q -> w
  }
}
```

`caption` and `meter` are optional. A meter needs a label and whole-number `start` and `end` values between 0 and 1,000,000,000. The bar uses the highest value for that label across the deck. `durationMs` sets the animation time from 100 to 6,000 milliseconds and defaults to 3,600. With reduced motion, the counter shows its final value immediately. The player interpolates the numbers you supply. The Morrow example computes them before export, so the HTML needs neither the component nor a running service.

## Run the native engine

```sh
mask build
bin=./sceno
"$bin" validate -i examples/relative-placement.kdl --json
"$bin" advise -i examples/relative-placement.kdl --json
"$bin" describe -i examples/relative-placement.kdl --json
"$bin" render -i examples/relative-placement.kdl -o rust/target/flow --all
"$bin" render -i examples/slides-demo.kdl --slide 2 -o rust/target/page.svg
```

Use `-i -` for standard input. For an extensionless output name, Sceno defaults to PNG. Use `-format png,pdf` to choose formats or `-format all` for every format. Sceno creates missing output directories. For decks, `--all` writes numbered SVG and PNG files, an HTML view of slide one, a PDF and a `.slides.html` presentation.

Use `validate` to gate a build. It exits with status 1 when the diagram has errors. You can still run `advise` and `describe` to inspect a collision. If parsing fails, `describe` exits with status 2 because it has no geometry to show.

Use `--json` for each command’s full report. With `--compact`, the three diagnostic commands share Studio’s report. It includes the minimum slide score, individual scores, findings, shape bounds, title and icon positions, connector points and label boxes. Lines and slide numbers start at one. Zero means the issue has no associated line or slide. The report may suggest `overlap=allow` for an intentional overlap. You must make that edit by hand. Studio only applies position changes that pass review.

## Write a component

KDL stays declarative. Only the explicit **Generate KDL** action or `expand` command runs Morrow.

```sh
./sceno expand -i rust/examples/deploy-flow.mr \
  --data rust/examples/deploy-flow.input > rust/target/deploy.kdl
./sceno validate -i rust/target/deploy.kdl --json
```

[The example component](examples/deploy-flow.mr) reads [a list of stages](examples/deploy-flow.input) and returns [ordinary KDL](examples/deploy-flow.kdl). Each component exports `pub fn expand(input: String) -> Result<String, String>` or returns a plain `String`. Expansion rejects host calls. The VM has a 16 MiB memory budget, five million fuel units and a call depth of 64. Script, input and output limits are 64, 32 and 256 KiB. These VM limits do not bound total compiler or browser memory.

If generated KDL fails validation, use `expand --raw` to inspect it. The command still exits with a failure status.

The CLI enables the `morrow` and `export` features by default. Studio enables Morrow and uses browser rasterization for PNG.

## Check compatibility

Run `mask rust-check` from the repository root with stable Rust, mask and Node.js 22 or newer. It runs the Rust tests, checks formatting and lints the code. It also checks compatibility against two versions of Sceno.

**Published Go release.** The [v0.5.4 baseline](tests/v0.5.4.json) includes all 22 KDL files in the release tag, three README examples and two examples from the bundled guide. The [release test](tests/released.rs) checks that each input still validates and preserves slide order, shapes, labels and connections. It checks bounds and scores too. Five shapes moved or changed size after fixes to grid snapping and callout alignment. Three scores rose because an edge that meets its own callout no longer counts as an obstruction. The test records the old and new values.

The [export check](tools/exports.mjs) compares the filenames from `render --all` with the release and checks SVG shape IDs, PNG dimensions, PDF page counts and HTML slide counts. It also runs the deployment example through Morrow, checks the generated KDL and verifies exports for new and changed examples.

Normal tests use the saved baseline. To verify it independently, check out the repository with the `v0.5.4` tag available and run `node rust/tools/released.mjs /path/to/sceno-0.5.4` with the published binary from commit `b610868`.

**Final Go reference.** The [saved reports](tests/go-reports.json.br) include fixes made after v0.5.4. The [report check](tools/reports.mjs) runs `validate`, `advise` and `describe` on 31 historical cases and the 27 release inputs. It compares JSON and exit codes across all 174 runs. It normalizes input paths and version stamps, allows extra source line numbers and accepts numeric differences below 0.000001. One reviewed wording change in `describe` removes the old Go function name from `agent.hint`.

To check the saved reports against a rebuilt Go executable, run `node rust/tools/reports.mjs --check /path/to/sceno-go`. The capture comes from commit `437fa8b`.

The [reference data](tests/contract.json) covers the 21 examples and starters available at the switch and ten focused cases. Run `mask verify` for current examples, including diagrams that use newer features. [The comparison](tools/compare.mjs) records diagnostic codes, slide numbers, repair targets and properties, scores, node IDs, kinds, labels, bounds, interior measurements, routes, label boxes, SVG viewports and the text and position of each visible SVG text run. It normalizes line breaks for Go's display labels, rounds geometry to six decimal places and allows half a pixel for node bounds. Keep the Go results fixed when changing Rust. For intentional differences, add a focused test and document why the result changed.

For browser tests, follow the [website test setup](../website/README.md) to install Playwright, Chromium and axe-core, then run `mask test-studio`. Run `SCENO_WEBKIT=1 node --test rust/web/browser.test.cjs` to test WebKit too.

### Compatibility notes

- The CLI paints polished diagrams by default. Pass `--style sketch` to render a hand-drawn diagram. The KDL property `style=sketch` controls connector routing.
- Studio can repair node collisions. Put each shape on its own line so the editor can update it safely.
- Each source file can contain up to 2 MiB of KDL and 1,000 slides. The parser rejects ambiguous input such as shapes outside slide blocks in a deck. Move those shapes into the slides where they belong.
- On very dense diagrams, the router can stop searching for detours and report `routing_budget_exhausted`. Inspect the remaining crossing reports or split the diagram into slides.
- SVG text sizes may be fractional. PDF keeps text selectable and omits the soft SVG shadow. Each page has its own font subsets. PDF resource order can vary between runs, so compare rendered pages or extracted text when testing changes. Browser and native PNG rendering can differ slightly.

Read [why Sceno switched to Rust](../decisions/2026-12-20_233236727_switch-sceno-to-rust.md), [what we measured](measurements.md) and [how to recover the earlier implementation](../decisions/2026-12-21_012747978_retire-the-go-reference-build.md).
