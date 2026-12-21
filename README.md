# ![Sceno](docs/sceno.png)

**Draw architecture diagrams from text and turn them into interactive walkthroughs.**

Describe services and connections in a [KDL](https://kdl.dev/) file. Sceno places the shapes, routes arrows and reports the exact bounds of overlaps. Keep the source alongside your code and export SVG, PNG, PDF, HTML or slides.

[Open Studio](https://sceno.nheer.io/studio/) · [Read the docs](https://sceno.nheer.io/docs/) · [Play a walkthrough](https://sceno.nheer.io/walkthrough/) · [Install the CLI](#install)

To see a repair, drag the yellow note onto Orders in the [repair demo](https://sceno.nheer.io/#demo). Review the proposed move and check the change to the source before applying it.

[Sceno v0.6.0](https://github.com/niklas-heer/sceno/releases/tag/v0.6.0) brings illustrated diagrams, relative placement, Morrow components and walkthroughs to the CLI. [Upgrading from Go](#upgrading-from-go) explains how to check which version your shell runs.

## Draw an illustrated diagram

[Open this example in Studio](https://sceno.nheer.io/studio/?example=illustrated.kdl) and switch between **Illustrated** and **Polished** below the canvas. Sceno updates the KDL and lays out the diagram again.

![Order fulfillment from the storefront through payment and storage to shipping and a dispatch email](docs/illustrated.png)

Add `style=illustrated` to the diagram header and give each box or actor an `icon`. Use `iconPos=top-left` to keep an individual icon small. You can also try the style on an existing file without editing it.

```bash
sceno render -i rust/examples/illustrated.kdl -o docs/illustrated.png
sceno validate -i architecture.kdl --style illustrated
sceno render -i architecture.kdl --style illustrated -o architecture.svg
```

[View the source for this diagram](rust/examples/illustrated.kdl) · [Browse icons and shapes](https://sceno.nheer.io/docs/shapes/)

## How it works

![How Sceno works — KDL spec, validate, describe, render, export](docs/how-it-works.png)

1. **Write** a [KDL](https://kdl.dev/) spec (by hand or with an AI agent)
2. **Validate** — `sceno validate --json` catches errors with fix hints
3. **Advise** — stack validation, visual score, design recommendations
4. **Describe** — layout map and edge routes without opening images
5. **Render** — export SVG, PNG, PDF, HTML, and slide decks

The diagram above comes from [`examples/how-it-works.kdl`](examples/how-it-works.kdl). To check its layout and regenerate the PNG, run

```bash
sceno validate -i examples/how-it-works.kdl --json
sceno advise -i examples/how-it-works.kdl --json   # visual score + arrow/label checks
sceno render -i examples/how-it-works.kdl -o docs/how-it-works
```

## Start with a live preview

The live preview, named templates, and verified repairs are available in **v0.5.0 and later**. Install the latest release using the instructions below.

```bash
sceno init --list
sceno init --template service-architecture -o architecture.kdl
sceno preview architecture.kdl
```

Choose `service-architecture`, `deployment-pipeline`, `request-flow`, or `presentation`. Existing files are protected; use `init --force` only to replace one deliberately.

The preview opens in your browser. Click a shape to see its size, spacing and source line. Choose **Fit content** to zoom in on the diagram inside a slide.

- **Source** saves and checks your edits with Ctrl+S or ⌘+S. If another editor changes the file, Sceno keeps your unsaved draft and clears pending repairs and undo history.
- **Insights** separates issues that block export from optional readability and style suggestions. A dot marks slides that block export. Invalid source leaves the last valid diagram on screen with inspection disabled.
- **Review a repair** shows the proposed source change. If Sceno offers several moves, select one to check its effect. **Apply repair** saves the verified change. **Undo change** restores the previous edit.

Sceno checks that a repair resolves the selected issue without introducing or worsening structural problems. Other findings may remain. Edit the source yourself to change labels, delete shapes or allow an overlap.

Once you resolve the structural issues, **Export** downloads the selected slide as SVG, PNG or HTML. Choose PDF or Slides for the complete deck. Use `--no-open` to print the local URL or `--port 8080` to choose a port. Stop the session with Ctrl-C.

PNG exports use 2× resolution and support up to 32 million pixels total and 32,768 pixels per side. If the canvas exceeds either limit, the preview disables PNG. You can still download SVG or PDF.

The preview supports polished and illustrated diagrams. In KDL, `style=sketch` changes connector routing. For hand-drawn outlines in any CLI export, add `--style sketch` to `sceno render`. Sketch simplifies most shapes to boxes.

## For AI agents

**Start every session with:**

```bash
sceno docs guide --json
```

Browse all topics: `sceno docs --json` (guide, architecture, spec, goals, practices, visual, stack, validation, errors, shapes, icons). Use `sceno docs architecture --json` for the geometry source-of-truth chain and `sceno docs visual --json` for the measurable composition, shape-content, spacing, and connector contract. The handbook ships inside the executable and works offline.

**After every KDL edit:**

```bash
sceno validate -i sceno.kdl --json
sceno advise -i sceno.kdl --json   # visual score + stack rules (after ok)
sceno describe -i sceno.kdl --json # exact scene, routes, bounds, and ASCII map
```

The JSON report includes `ok`, `errors` (with `fix` + `example`), `warnings`, `recommendations`, and `agent.next_steps`. Only render when `ok` is true. For repository changes, `mask verify` additionally requires every shipped example to score at least 80 with no structural visual findings.

See [AGENTS.md](AGENTS.md) for the full agent playbook.

## Why KDL?

- **Readable** — `edge api -> queue`, `shape actor devs "Developers"`, `at=1,2`
- **Declarative** — like Mermaid/d2, but with PowerPoint-familiar shapes, icons, and slides
- **Single format** — the CLI only accepts `.kdl` (no YAML/JSON drift)
- **Self-documenting** — `sceno docs guide`, `sceno docs spec`, `sceno docs goals`, structured validation
- **Agent-friendly** — `validate` + `describe` (2D scene, ASCII map) without viewing images
- **Themed slides** — `theme=dark`, `background=transparent`, syntax-highlighted `code` blocks

Run `sceno docs goals` for the full product goals and ecosystem best practices.

## Install

### Homebrew (macOS & Linux)

```bash
brew install niklas-heer/tap/sceno
```

The fully qualified formula name lets Homebrew trust only Sceno instead of the complete third-party tap. Upgrade later with `brew upgrade niklas-heer/tap/sceno`.

### Arch Linux / Omarchy

Set up the signed [`[nheer]` pacman repository](https://github.com/niklas-heer/arch-repo) once:

```bash
curl -fsSL https://raw.githubusercontent.com/niklas-heer/arch-repo/main/scripts/install-repo.sh | bash
```

Then install sceno:

```bash
omarchy pkg add sceno    # Omarchy
sudo pacman -S sceno     # Arch Linux
```

The packages (`x86_64`) and the repository database are GPG-signed. See [`niklas-heer/arch-repo`](https://github.com/niklas-heer/arch-repo) for manual setup and to verify the key fingerprint.

### Nix flake (Linux & Apple Silicon macOS)

```bash
nix profile add github:niklas-heer/sceno
```

This builds the latest `main` from source. Try it without installing via `nix run github:niklas-heer/sceno -- --version`.

### One-line install (macOS & Linux)

Installs the **latest published release** — downloads the binary for your OS/arch, verifies SHA256, and installs to `/usr/local/bin`:

```bash
curl -fsSL https://raw.githubusercontent.com/niklas-heer/sceno/main/scripts/install.sh | bash
```

Custom install directory:

```bash
curl -fsSL https://raw.githubusercontent.com/niklas-heer/sceno/main/scripts/install.sh | bash -s -- --dir ~/.local/bin
```

Pin a specific version (optional):

```bash
curl -fsSL https://raw.githubusercontent.com/niklas-heer/sceno/main/scripts/install.sh | bash -s -- --version v0.3.0
```

Or from a [GitHub Release](https://github.com/niklas-heer/sceno/releases) tarball (includes `install.sh`; also installs latest unless you pass `--version`):

```bash
tar -xzf sceno_darwin_arm64.tar.gz
./install.sh --dir ~/.local/bin
```

### Build from source

Use stable Rust and Cargo. From a checkout, you can build and install Sceno without Go.

```bash
git clone https://github.com/niklas-heer/sceno.git
cd sceno
cargo install --path rust --locked
sceno version --json
```

With [mask](https://github.com/jacobdeichert/mask), run `mask build` for `./sceno` or `mask install` for a Cargo installation with the Git commit and build date. The version report identifies the engine as `rust`.

[Sceno Studio](rust/README.md) runs the same engine offline in a browser. Use it to drag shapes, try relative placement and review collision repairs. To generate editable KDL with a Morrow component, run

```bash
sceno expand -i rust/examples/deploy-flow.mr --data rust/examples/deploy-flow.input > deploy.kdl
sceno preview deploy.kdl
```

### Upgrading from Go

The executable is still called `sceno`. If you installed it with `go install`, check `command -v sceno` after installing the Rust build. An older copy earlier on your PATH will still run.

Run `sceno version --json` and look for `"engine": "rust"`. The [compatibility notes](rust/README.md#compatibility-notes) explain changes to parsing and rendering.

To check a diagram against the [last Go release](https://github.com/niklas-heer/sceno/releases/tag/v0.5.4), put that executable on your PATH as `sceno-go`. Run `sceno --engine go validate -i diagram.kdl --json` or set `SCENO_ENGINE=go`. The external binary is optional. The normal build and tests need no Go installation.

## Commands

Sceno accepts up to 2 MiB of KDL per file. Use one statement per line and put the contents of a diagram or slide on separate lines between its braces. Use `//` for comments. In a deck, put every shape and edge inside a slide.

Core commands and the self-documentation hub:

| Command | Description |
|---------|-------------|
| `sceno init [-o sceno.kdl] [--template NAME]` | Create a validated starter; `--list [--json]` lists templates |
| `sceno preview file.kdl` | Live local preview, source editing, geometry inspection, verified repairs, and export |
| `sceno validate -i f --json` | Validate + repair hints + stack rule warnings |
| `sceno advise -i f --json` | Stack engine + visual score + recommendations |
| `sceno advise -i f --ai` | Optional AI review via `SCENO_AI_CMD` |
| `sceno describe -i f --json` | **Visual feedback without images** — narrative, ASCII map, scene, engine, problems |
| `sceno render -i f -o out` | Export PNG by default. Use `-o out.pdf` for PDF or `--all` for the five standard formats. |
| `sceno render -i f -o out -format slides` | HTML presentation in 16:9 by default, or `slide=4x3` |
| `sceno render -i f -o out -format walkthrough` | Interactive offline HTML with captions, traffic and counters |
| `sceno expand -i component.mr --data input.txt` | Generate and validate editable KDL with Morrow |
| `sceno docs [TOPIC] [--json]` | **Self-doc hub** — guide, spec, goals, shapes, icons, stack, errors, … |
| `sceno version [--json]` | Version, engine, commit and build date |

Legacy aliases (`check`, `guide`, `spec`, `goals`, `shapes`, `icons`, `suggest`, `feedback`) still work and print a redirect hint to stderr.

## Quick start

```bash
sceno init -o platform.kdl
# edit platform.kdl
sceno validate -i platform.kdl --json
sceno render -i platform.kdl -o output/sceno
```

## Place shapes by name

To keep the database under the worker, write `below=worker`. If you insert a step before the worker or change a label, Sceno recalculates the spacing.

```kdl
diagram title="Order processing" layout=auto gap=36 {
  shape box api "API Gateway" icon=api
  shape box queue "Job Queue" rightOf=api icon=queue
  shape box worker "Worker" rightOf=queue icon=server
  shape cylinder db "Database" below=worker icon=database
  shape callout note "Retry on failure" near=queue icon=info

  edge api -> queue
  edge queue -> worker
  edge worker -> db
}
```

[Try this example](examples/relative-placement.kdl) with `sceno preview examples/relative-placement.kdl`. Change `below=worker` to `rightOf=worker` to put the database on the same row.

- `rightOf` and `leftOf` use the first open slot on that side in the same row. `above` and `below` do the same in the same column.
- `near` tries right, below, left and above in that order. If all four slots are taken, it searches one step farther out. Directional placements take priority over `near`.
- You can name a shape that appears later on the same slide. Leave at least one shape in each chain without a relative property so Sceno knows where to start.
- Use one relative property per shape in `auto` or `hybrid` layout. Both shapes need grid positions. The anchor can use `at`, `layer` or `row`. For a group that fits around its children, position the children.
- If a shape needs space before column or row zero, Sceno shifts the grid together. You can still nudge an individual shape with `dx` or `dy` after layout.

> The root block keyword in KDL specs is `diagram { }` — that is the file format, not the CLI name.

## Describe & advise (no vision required)

Agents that cannot view PNG/SVG can sanity-check layout and visual design:

```bash
sceno advise -i examples/how-it-works.kdl --json
sceno describe -i examples/self-service.kdl --json
```

**Advise** fields: `visual_score`, `stack` (plane counts), `engine.findings`, `recommendations`, optional `ai_review`.

`slides[]` preserves every slide's full engine, including measured geometry and spacing. Indices are 1-based; merged findings carry `slide_index`, and `engine_slide_index` identifies the lowest-scoring slide used for top-level geometry. AI review receives the per-slide measurements too.

**Describe** fields:

- `slides[0].narrative` — plain-language overview + scene summary
- `slides[0].scene` — paint order, groups, occlusion, edge visibility, aesthetic score, `stack`
- `slides[0].engine` — stack validation findings and visual score
- `slides[0].ascii_map` — coarse character grid of node positions and edge paths
- `slides[0].visual_problems` — overlaps, hidden/detached arrows, label collisions, text overflow, exact geometry, and repair candidates
- `slides[0].edges[].route` — step-by-step connector path

`slides[n].engine.scene_stack.planes.*[]` includes every semantic plane, source order, parent containment, outer `bounds`, visible `outline`, `internal_lines`, silhouette-safe `writable_bounds`, selected `effective_font_size`, and exact nested icon/title/subtitle `content` boxes. These are the same computed numbers consumed by SVG, PNG, PDF, HTML, and slides.

`slides[n].engine.spacing` makes spacing explicit in pixels: nearest-neighbor and below-clearance node pairs, signed horizontal/vertical gaps, content padding inside writable and outer bounds, parent insets, and canvas margins. Negative padding means overflow. Peer clearances use axis-aligned bounds, not silhouette distances; intentional overlap remains measurable. Large pair reports expose a limit and `truncated` flag so agents can tell when the list is incomplete.

Collision problems include exact `bounds`, the `overlap` rectangle, and candidate `repairs` such as `{ "dx": "48" }`. Apply one candidate to the KDL and run the loop again; candidates are local suggestions, not a substitute for revalidation.

### Layout control

- `layout=auto` keeps ordinary shapes collision-safe with `layer`, `row`, and `at=col,row`.
- `dx` / `dy` nudges one element after auto-layout while preserving its logical slot.
- `layout=hybrid` mixes the auto-grid with independently placed `x` / `y` callouts, text, or decorative elements.
- `layout=free` requires `x` and `y` on every shape for slide-like composition.
- `overlap=allow` marks deliberate overlap; the semantic plane and source order remain explicit in `slides[n].engine.scene_stack`.

Grid indices (`row`, `layer`, `at`) must be integers from 0 through 10,000. Positions, nudges, dimensions, font sizes, gap and padding must be finite and at most 1,000,000 in absolute value.

Sceno reports unknown diagram, shape and edge properties. If a file that worked in an earlier version fails validation, check the property names with `sceno docs spec`. Earlier versions silently ignored some misspellings.

KDL stays declarative. Use `sceno expand`, Studio’s **Generate KDL** action or **Traffic lab** to run Morrow. You can inspect and edit the generated KDL before using it.

Stack model details: `sceno docs stack --json`.

## Validation (AI-ready)

`sceno validate --json` returns machine-readable issues:

```json
{
  "ok": false,
  "errors": [
    {
      "code": "missing_node",
      "message": "edge references unknown node \"queue\"",
      "fix": "Add: shape box queue \"Label\" before the edge.",
      "example": "shape box queue \"queue\"\nedge api -> queue"
    }
  ],
  "agent": {
    "summary": "1 error(s) — fix errors before render.",
    "next_steps": ["Fix error 1 ...", "Run: sceno validate -i ..."]
  }
}
```

| Code | Blocks render? |
|------|----------------|
| `parse_error`, `missing_node`, `collision`, `text_overflow`, … | Yes |
| `edge_collision` (through node) | Yes |
| `edge_collision` (crossing) | Warning only |
| `suggest_compact` | Warning only |

## Theme & code (slides)

```kdl
diagram title="Talk" theme=dark background=transparent slide=16x9 layout=auto gap=36 {
  slide "Snippet" {
    code main lang=go source="package main\nfunc main() {}" at=0,0 w=480 h=140
  }
}
```

Override colors: `foreground=#fafafa`, `card=#18181b`, or `var.border=#3f3f46`.

## Slides (declarative decks)

```kdl
diagram title="Talk" slide=16x9 layout=auto gap=36 {
  slide "Problem" {
    shape callout note "Pain point" icon=info at=0,0
  }
  slide "Solution" {
    shape box api "API" icon=api layer=1
    shape box db "DB" icon=database layer=2
    edge api -> db
  }
}
```

```bash
sceno render -i examples/slides-demo.kdl -o output/talk.slides.html -format slides
```

Open `.slides.html` in a browser — **← / → / Space** to navigate. Use `--all` to also get `sceno.slides.html` alongside svg/png/pdf when `-o output/sceno`.

## Simulate a traffic spike

Open **Traffic lab** in [Studio](rust/README.md#try-traffic-lab) to see how quickly a request queue grows. Choose **Spike**, turn on **Autoscale** and adjust worker capacity to clear the backlog. Save a working HTML copy to share offline, or open one frame as editable KDL.

## Interactive walkthroughs

Show what happens when a worker goes offline. The [example deck](rust/examples/worker-outage.kdl) starts with 120 jobs arriving per minute. A ten-minute outage leaves 1,200 jobs waiting. Compare how one worker and three workers clear the same queue.

```sh
./sceno render -i rust/examples/worker-outage.kdl -o output/outage.walkthrough.html
```

Open the file offline. Click **Worker offline**, **Recovery** or **Scale out** to compare the outcomes. **Play** advances through the steps automatically. The file includes the diagrams, fonts and controls.

To change the workload, open [the example in Studio](https://sceno.nheer.io/studio/?example=worker-outage.kdl) and choose **Morrow → Worker outage walkthrough**. You can also use any KDL deck directly. The player follows shapes by ID, animates solid connectors and leaves dashed connectors still.

## Shapes & icons

Run `sceno docs shapes` and `sceno docs icons` (categories, suggested pairings, `iconPos` options), or see `examples/shapes-demo.kdl` and the README diagram in `examples/how-it-works.kdl`.

Highlights: `box`, `actor`, `cylinder`, `cloud`, `document`, `callout`, `lane`, `hexagon`, `note`, …

Shape text is fitted automatically: Sceno derives writable space from the visible silhouette, border stroke, and internal seams, then chooses the largest readable font that fits (10px minimum). If content still cannot fit, `text_overflow` reports the shape, writable, and content bounds with a size repair candidate.

## Export formats

The CLI reads the format from `.svg`, `.png`, `.pdf`, `.html`, `.slides.html` or `.walkthrough.html`, ignoring case. Other names default to PNG. An explicit `-format` takes precedence. Use `-format svg,pdf` to write both files.

| Format | Use |
|--------|-----|
| SVG | Reference vector (rounded connectors, embedded Inter) |
| PNG | 2× raster export from the same SVG and Inter fonts |
| PDF | Vector + Inter |
| HTML | Self-contained page with embedded Inter fonts |
| slides | 16:9 or 4:3 HTML deck for presentations |
| walkthrough | Interactive HTML. Request it explicitly with `-format walkthrough` or `.walkthrough.html`. |

For compatibility, `--all` still writes SVG, PNG, PDF, HTML and slides. Use `-format svg,png,pdf,html,slides,walkthrough` for all six.

## Examples

| File | Description |
|------|-------------|
| [examples/how-it-works.kdl](examples/how-it-works.kdl) | README workflow diagram (dogfooded) |
| [examples/self-service.kdl](examples/self-service.kdl) | Platform architecture |
| [examples/slides-demo.kdl](examples/slides-demo.kdl) | Three-slide deck |
| [examples/slides-dark.kdl](examples/slides-dark.kdl) | Dark theme + Go code slide |
| [examples/shapes-demo.kdl](examples/shapes-demo.kdl) | Shape gallery |

## Goals

Sceno's core goal is to bridge text and visual work: an agent authors one deterministic KDL source, receives an exact textual account of the computed canvas, applies actionable feedback, and exports the same scene in every format. Auto layout should prevent accidental collisions; hybrid/free placement and intentional overlap retain slide-like creative freedom without hiding geometry from the agent.

The runtime goals document is the source of truth for product goals, non-goals, quality targets, and the agent loop:

```bash
sceno docs goals --json
```

## Development

Use [mask](https://github.com/jacobdeichert/mask) for project tasks. With [mise](https://mise.jdx.dev/), run `mise install` to install the pinned versions of mask and Dagger. The compatibility checks need Node.js 22 or newer.

```bash
mask test      # release version checks and Rust tests
mask rust-check # check saved reports, geometry and exports
mask test-ui   # preview state tests (Node.js, included in Dagger CI)
mask test-preview  # local browser workflow (Chromium, see website/README.md)
mask verify    # all KDL examples: validate, advise, describe, and every export
mask ci        # full CI via Dagger (same as GitHub Actions)
mask build
```

For local cross-builds, install Zig and cargo-zigbuild, then run

```bash
rustup target add x86_64-unknown-linux-musl aarch64-unknown-linux-musl x86_64-apple-darwin aarch64-apple-darwin
mask dist
```

### CI with Dagger

The [Dagger pipeline](ci/main.dang) uses Dang. Run it locally before pushing.

```bash
# Requires Docker (or Colima) and the Dagger CLI: https://docs.dagger.io/install
mask ci                  # full pipeline: test, smoke, scripts, cross-build
mask ci-test             # tests only
mask ci-smoke            # build + integration smoke checks
dagger functions         # list all pipeline commands
dagger call ci
```

GitHub Actions runs the Dagger pipeline and tests each release archive on its own OS and CPU. See the [CI guide](ci/README.md) for the pinned Dagger version and rootless Podman setup.

### Repository hygiene

- Commit source, tests, KDL fixtures, runtime documentation, and `docs/how-it-works.png`. The PNG is a deliberate tracked README asset generated from `examples/how-it-works.kdl` with `mask docs-diagram`.
- Ignore local build and review output: `/sceno`, `/dist/`, `/output/`, profiling files, `.env*`, `.DS_Store` and `rust/target/`.
- Before committing, run `git status --short --ignored` to confirm every remaining file is intentionally tracked or ignored; do not commit generated release bundles or visual-audit output.

## Releasing

The release script uses Git and Bash to infer the next version from [Conventional Commits](https://www.conventionalcommits.org/) since the last tag. To start a release, run

```bash
mask release
```

| Commit prefix | Version bump (on 0.x) |
|---------------|------------------------|
| `fix:` | patch (0.1.0 → 0.1.1) |
| `feat:` | minor (0.1.0 → 0.2.0) |
| `feat!:` or `BREAKING CHANGE:` | minor (0.1.0 → 0.2.0) |

`mask release` will:

1. Suggest the next version (e.g. **0.4.0**) and show which commits drove the bump
2. Ask for confirmation (skip with `-y`)
3. Run full CI via Dagger
4. Update `rust/VERSION` and prepend the release notes to `CHANGELOG.md`
5. Commit, tag `vX.Y.Z` and push. GitHub Actions publishes binaries and copies the changelog section to the release page.

After GitHub publishes the archives, the [Homebrew workflow](https://github.com/niklas-heer/homebrew-tap/actions/workflows/sceno.yml) reads the four hashes from `SHA256SUMS`, tests the formula on macOS and Linux and opens a pull request. Review and merge it to publish the formula.

Preview without changing anything:

```bash
mask release --dry-run   # includes full release notes preview
mask next-version    # print suggested version only
```

Flags: `-y` confirm, `-n` dry-run, `--skip-ci`, `-V 0.3.1` override version, `-f` release off main.

Pushing `v*.*.*` triggers [`.github/workflows/release.yml`](.github/workflows/release.yml), which builds tarballs, `SHA256SUMS`, and `install.sh` for [GitHub Releases](https://github.com/niklas-heer/sceno/releases).

All tasks are defined in [`maskfile.md`](maskfile.md) (`mask --help`).

## License

MIT — see [LICENSE](LICENSE).
