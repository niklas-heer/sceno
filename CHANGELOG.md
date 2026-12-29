# Changelog

All notable changes to this project are documented in this file.

Release notes are generated from conventional commits by `mask release` and published to GitHub Releases from `CHANGELOG.md`.

## [0.6.3](https://github.com/niklas-heer/sceno/releases/tag/v0.6.3) (2026-12-29)

This release fixes two medium-severity vulnerabilities in the local web server behind `sceno preview`. Diagrams, exports and all other commands work as in v0.6.2.

### Security
* `sceno preview` now rejects malformed HTTP requests with `400 Bad Request`. Sceno v0.6.2 accepted requests with an ambiguous body length ([GHSA-5hc2-r3jq-vc45](https://github.com/advisories/GHSA-5hc2-r3jq-vc45)) and line breaks inside header values ([GHSA-5wm6-g4fr-88x8](https://github.com/advisories/GHSA-5wm6-g4fr-88x8)). The fix comes from version 0.12.2 of the `tiny_http` library ([dfb0204](https://github.com/niklas-heer/sceno/commit/dfb02042093dc880d03f6b7e74259cb6f44eab06)).

[View all changes since v0.6.2](https://github.com/niklas-heer/sceno/compare/v0.6.2...v0.6.3)

## [0.6.2](https://github.com/niklas-heer/sceno/releases/tag/v0.6.2) (2026-12-21)

Studio now shows each edit as you type and adds Traffic lab, a simulation of a request queue feeding a pool of workers. The `sceno` command line works as in v0.6.1.

### Studio
* Studio checks your first edit immediately instead of waiting 120 ms. In local Chromium tests, a label change appeared in about 15 ms instead of 130 ms ([574e177](https://github.com/niklas-heer/sceno/commit/574e1779a95737ee9af4be021541709971ed433e)).
* With **Snap** on, drag a shape toward an open slot to preview its new position and routes. Dropping it writes a relative position such as `below=queue`. Hold **Alt** or turn off **Snap** for four-pixel nudges ([574e177](https://github.com/niklas-heer/sceno/commit/574e1779a95737ee9af4be021541709971ed433e)).
* Drag guides stay visible for shapes inside groups, and Studio retries a preview that failed ([ece695d](https://github.com/niklas-heer/sceno/commit/ece695d541b31ea55e4c341988307bbe649b8dfc)).

### Traffic lab
* Open **Traffic lab** in Studio to see how fast a queue grows during a traffic spike. Turn on **Autoscale** or raise worker capacity to clear the backlog. **Save HTML** creates an offline copy, and **Edit snapshot** opens the current frame as editable KDL ([5260860](https://github.com/niklas-heer/sceno/commit/5260860cbef8882a4dc3f6b44ea8f797ec1c2584), [cffc4d3](https://github.com/niklas-heer/sceno/commit/cffc4d3f357628509b71754334915f6927d7d428)).
* The queue length, autoscaling advice and animation now show the same step ([b7e8854](https://github.com/niklas-heer/sceno/commit/b7e88542f78c661c6390adeac62994505e18f73d)).
* To run one step from the command line, use `sceno expand -i rust/examples/traffic.mr --data rust/examples/traffic.input`. The [Traffic lab guide](https://github.com/niklas-heer/sceno/blob/v0.6.2/rust/README.md#try-traffic-lab) explains the model.

### Morrow components
* When you edit the input of a Morrow component, Studio reuses the checked program instead of compiling the unchanged script again. Every run still gets its own limits ([7a854de](https://github.com/niklas-heer/sceno/commit/7a854dedca5ca7e085537bb49346f4d58bbcf5d1)).

[View all changes since v0.6.1](https://github.com/niklas-heer/sceno/compare/v0.6.1...v0.6.2)

## [0.6.1](https://github.com/niklas-heer/sceno/releases/tag/v0.6.1) (2026-12-21)

You can now build Sceno, run its compatibility tests and prepare releases without installing Go. Existing diagrams and CLI commands work as before.

* Sceno checks the Rust engine against saved inputs and results from the previous Go engine. These checks cover drawing geometry, text placement, diagnostic reports and exit codes.
* If you use `sceno --engine go` for comparisons, put the [v0.5.4 executable](https://github.com/niklas-heer/sceno/releases/tag/v0.5.4) on your PATH as `sceno-go`. The repository no longer includes the Go source or the `mask go-reference` task.

## [0.6.0](https://github.com/niklas-heer/sceno/releases/tag/v0.6.0) (2026-12-21)

[Open the illustrated example in Studio](https://sceno.nheer.io/studio/?example=illustrated.kdl), move a service and see the KDL change. The new Rust CLI and the offline editor share the same layout engine.

### Diagrams and slides

* Place shapes with `rightOf`, `leftOf`, `above`, `below` or `near`. Sceno makes room for labels and routes connectors around other shapes.
* Add `style=illustrated` to draw large vector icons on boxes and actors. Try it on an existing file with `sceno render -i diagram.kdl --style illustrated -o diagram.svg`.
* Export one slide with `--slide 2` or turn a deck into a standalone HTML walkthrough with `-format walkthrough`. [Play the worker outage example](https://sceno.nheer.io/walkthrough/) to see the queue build up and drain.
* Use `sceno expand` to generate editable KDL from [Morrow components](https://sceno.nheer.io/docs/morrow/). Ordinary KDL files never run scripts.

### Upgrading from v0.5.4

The command is still `sceno`. Run `sceno version --json` to check for version `0.6.0` and engine `rust`. If you installed the old CLI with Go, check which copy comes first on your PATH.

Sceno now reports mistakes that earlier versions silently ignored, including unknown properties and invalid grid coordinates. Run `sceno validate -i diagram.kdl --json` before regenerating your exports. The [compatibility notes](https://github.com/niklas-heer/sceno/blob/v0.6.0/rust/README.md#compatibility-notes) explain changes to parsing and rendering.

[Read the documentation](https://sceno.nheer.io/docs/) · [View all changes since v0.5.4](https://github.com/niklas-heer/sceno/compare/v0.5.4...v0.6.0)

## [0.5.4](https://github.com/niklas-heer/sceno/releases/tag/v0.5.4) (2026-12-17)

This maintenance release contains one website change. The `sceno` command behaves the same as in v0.5.3.

### Website
* **website**: allow pages on `nheer.io` to show [sceno.nheer.io](https://sceno.nheer.io) in a frame. Other sites still cannot embed it ([e85ab7a](https://github.com/niklas-heer/sceno/commit/e85ab7aa1c1412bc5247ed46040d420b7e640e3a))


## [0.5.3](https://github.com/niklas-heer/sceno/releases/tag/v0.5.3) (2026-12-16)

This maintenance release updates dependencies for security advisories. The `sceno` command behaves the same as in v0.5.2.

### Features
* **website**: [sceno.nheer.io](https://sceno.nheer.io) lets you inspect an overlapping diagram and repair it in the browser ([7707b95](https://github.com/niklas-heer/sceno/commit/7707b950be48c14049f7077790debe1eda0210b4))

### Bug Fixes
* **deps**: update `golang.org/x/net` to v0.64.0 for security advisories GO-2026-7051 and GO-2026-7052, which cover excessive CPU use in hostname and HTTP/2 trailer handling. This covers the module only: release binaries are still built with Go 1.27.1 and its standard library ([c383576](https://github.com/niklas-heer/sceno/commit/c383576ac7b58fa48a10d97244c3ab420897cb35))
* **ci**: build releases with Dagger v1.0.0-beta.32, which brings fixes for five OpenTelemetry security advisories to the build pipeline. The `sceno` binary does not include this pipeline module ([6abe40c](https://github.com/niklas-heer/sceno/commit/6abe40ce9674bc11bf3ee1766200f588d78c9f35))


## [0.5.2](https://github.com/niklas-heer/sceno/releases/tag/v0.5.2) (2026-12-06)

This patch release updates the image library for security fixes and makes `sceno render` refuse a protected output path before it renders anything.

### Bug Fixes
* **deps**: update `golang.org/x/image` to v0.48.0 for security advisories GO-2026-4961, GO-2026-5061, GO-2026-5062, GO-2026-5066 and GO-2026-6222, which cover panics and unbounded memory use when decoding WebP and TIFF images ([0dec7c4](https://github.com/niklas-heer/sceno/commit/0dec7c43deeda0e1f3acf652b880a9fef687c4f0))
* **export**: check the output path before rendering, so `sceno render` refuses an output that would replace the diagram source right away instead of after rendering the full PNG or PDF ([0dec7c4](https://github.com/niklas-heer/sceno/commit/0dec7c43deeda0e1f3acf652b880a9fef687c4f0))


## [0.5.1](https://github.com/niklas-heer/sceno/releases/tag/v0.5.1) (2026-12-05)

This patch release protects your diagram sources during export and closes a markup injection hole in color values. It also fixes two PDF export bugs and a preview shutdown hang.

### Upgrade notes

- Color and theme properties now accept only color values: hex, `rgb()` or `hsl()` functions, CSS color names, `none` and `transparent`. Files with any other value in these properties now report an `invalid color` error.
- `sceno render` now refuses output paths ending in `.kdl`, and any output that points at the input file.

### Features
* **nix**: add a Nix flake that builds Sceno from source ([86d625b](https://github.com/niklas-heer/sceno/commit/86d625b9a89e3b88777d10a70158937bde6a6ad8))

### Bug Fixes
* **export**: never overwrite diagram sources, and write exports atomically so a failed PDF export leaves no empty file behind ([9531e6c](https://github.com/niklas-heer/sceno/commit/9531e6cf58d96658776732cb049bd2f6190567f5))
* **security**: reject non-color values and escape exported markup, so a crafted `.kdl` file can no longer inject scripts into SVG, HTML or slide exports ([caf8e94](https://github.com/niklas-heer/sceno/commit/caf8e948aac0c1c22d024fe0d59d01a915331dac))
* **pdf**: export diagrams containing emoji instead of crashing. PDF output shows a placeholder box for characters such as emoji ([724fe2e](https://github.com/niklas-heer/sceno/commit/724fe2e1269a9dd7b09755e74159b0816c900546))
* **pdf**: stop striking through code, lane and frame titles ([9c4221c](https://github.com/niklas-heer/sceno/commit/9c4221c7fbe5ee1edf7de36599426ee3bec281da))
* **preview**: stop on Ctrl+C or SIGTERM while the browser launcher is still running ([3fe7dc9](https://github.com/niklas-heer/sceno/commit/3fe7dc9df73a0ff3cf0e8ee7c0e42bfa8a9c657e))
* **deps**: update the OpenTelemetry SDK and trace modules in the CI pipeline to v1.47.0 for a security advisory. The `sceno` binary does not include this pipeline module ([9ff6e05](https://github.com/niklas-heer/sceno/commit/9ff6e05874a171ec0ce87ad81b661ea5556f512f))
* **deps**: update `x/net`, gRPC and OpenTelemetry, and upgrade Dagger to v0.21.11 ([56b8fe6](https://github.com/niklas-heer/sceno/commit/56b8fe6086235780051efe8d1664d229f19e4347))

### Documentation
* **install**: Arch Linux and Omarchy users can install `sceno` from the signed `[nheer]` pacman repository, as described in the README ([2dbe39e](https://github.com/niklas-heer/sceno/commit/2dbe39e421082549fbb4510347dcb1d7a5bdbc01))


## [0.5.0](https://github.com/niklas-heer/sceno/releases/tag/v0.5.0) (2026-09-05)

Sceno now includes a local browser preview for editing KDL, inspecting exact bounds and spacing, and reviewing verified repairs before applying them. Four starter templates help you get to a useful diagram quickly.

### Upgrade notes

- Building Sceno requires **Go 1.27.1 or later**; macOS binaries require **macOS 13 or later**.
- `sceno init` protects existing files. Pass `--force` to overwrite one deliberately.
- The live preview uses polished rendering. Repairs preserve source formatting, reject stale or structurally unsafe edits, and offer session Undo.
- Grid indices must be between 0 and 10,000. Numeric geometry must be finite with absolute magnitude at most 1,000,000.
- Polished PNG exports are limited to 32 million pixels and 32,768 pixels per side; use SVG/PDF or smaller slides for larger canvases.

### Try the new workflow

```bash
sceno init --template service-architecture -o architecture.kdl
sceno preview architecture.kdl
```

### Features
* **preview**: add live editing with verified repairs and starter templates ([80bdd14](https://github.com/niklas-heer/sceno/commit/80bdd146c6f64e27b0e92dc871767ea4a360b1c5))
* **engine**: expose deterministic spacing and slide-scoped repairs ([807af38](https://github.com/niklas-heer/sceno/commit/807af383ef7578dd12e7331aa9e3582738646cc9))

### Bug Fixes
* **release**: support explicit versions with strict shell checks ([7b5e47e](https://github.com/niklas-heer/sceno/commit/7b5e47e97c129cea76c03df5fd9c942683ad9587))
* **ci**: match orchestration module to Dagger bootstrap compiler ([8afcfd0](https://github.com/niklas-heer/sceno/commit/8afcfd05d46d6a6c40fc4e9d50fa9a7cdd74c136))
* **render**: preserve canonical geometry across polished exports ([69e21c0](https://github.com/niklas-heer/sceno/commit/69e21c007ab06cd4a5196d11d25ba23def111dd5))

### Documentation
* publish preview workflows and geometry feedback reference ([091972e](https://github.com/niklas-heer/sceno/commit/091972e01d18fb59f783d07105801999cbeeb276))
* **install**: add Homebrew tap instructions ([1c25a0b](https://github.com/niklas-heer/sceno/commit/1c25a0bd03f4addebd02c137f22ba67a81c2df5e))


## [0.4.0](https://github.com/niklas-heer/sceno/releases/tag/v0.4.0) (2026-07-19)

### Features
* **layout**: fit content to shape silhouettes ([fa93389](https://github.com/niklas-heer/sceno/commit/fa933898bd1291cb30c5a1340869b95a9f92273e))
* **render**: redraw clouds with silhouette-safe content ([415d982](https://github.com/niklas-heer/sceno/commit/415d982766dd1a24a05d14bbaeeead077930a59a))
* **render**: establish measurable visual composition ([637dee8](https://github.com/niklas-heer/sceno/commit/637dee8dff8f06317f69c46fe255c3edbba26b13))
* **feedback**: expose exact scene geometry and repairs ([5479f74](https://github.com/niklas-heer/sceno/commit/5479f7471ed3f06ea515fe20c46856a0e5099225))
* **engine**: add collision-safe hybrid layout controls ([7f026fa](https://github.com/niklas-heer/sceno/commit/7f026fa6345e63ee0c65c8ab26940cee0b496f60))
* **examples**: add architecture fixtures for visual regression ([cee749e](https://github.com/niklas-heer/sceno/commit/cee749e0a2f14c9baa157de0345e6c6f4522f4a7))
* **engine**: interior grid, anchor rules, and deterministic layout ([1f07869](https://github.com/niklas-heer/sceno/commit/1f07869c2a0935e4a2c7a8f98e8219fcce77cb67))

### Bug Fixes
* **tasks**: report dist version from build environment ([6a75ebb](https://github.com/niklas-heer/sceno/commit/6a75ebb1d705a5f25135b81fdbbc96d83465032d))
* **geom**: keep sketch arrow approaches straight ([907c30d](https://github.com/niklas-heer/sceno/commit/907c30dbef04b560c2a097d17f071e9b07691517))
* **layout**: collapse tiny connector jogs ([e0f41c5](https://github.com/niklas-heer/sceno/commit/e0f41c5404aaccb074957aaad8cddfaf96c727f0))
* **render**: align cylinder anchors and silhouettes ([bdce04a](https://github.com/niklas-heer/sceno/commit/bdce04a1c868d565a24fa7a23ddea1758b46f3c6))
* **render**: align actor and lane PDF semantics ([0505ddb](https://github.com/niklas-heer/sceno/commit/0505ddb76802680a07a924cc0fbe90ea8303ddbd))
* **geom**: keep edge labels clear of chrome ([43e8ef7](https://github.com/niklas-heer/sceno/commit/43e8ef70af7e1aa4ab2fe4a5f0fd023ff4a82b31))
* **layout**: fan out and polish connector routes ([bd29b53](https://github.com/niklas-heer/sceno/commit/bd29b53dd7661ccc6bf0bf54d3006aaa886b8185))
* **layout**: improve connector spacing and routing ([0d1be33](https://github.com/niklas-heer/sceno/commit/0d1be33023013b1518bef7b4e9ba3e4b946739ee))
* **feedback**: detect overlapping edge labels ([56b5847](https://github.com/niklas-heer/sceno/commit/56b584760b535c73ab7a956b315bad86a80c6ff8))
* **export**: preserve visual parity across formats ([9d6e1b2](https://github.com/niklas-heer/sceno/commit/9d6e1b2c2d910b8239f61ffe7c8e3a1e2470b1ce))
* **install**: fall back to ~/.local/bin when /usr/local/bin is not writable ([081b762](https://github.com/niklas-heer/sceno/commit/081b762f07dfab96dd46ad59de13c0e83fb4a1a8))

### Documentation
* **agent**: complete geometry feedback reference ([d4311b4](https://github.com/niklas-heer/sceno/commit/d4311b4b25d2244e3db32b90659defa10e99a7fb))
* **examples**: refresh README workflow render ([daf451d](https://github.com/niklas-heer/sceno/commit/daf451d769ac7c5e560832db0a16218774b4e7b3))
* **repo**: synchronize geometry and release references ([7233237](https://github.com/niklas-heer/sceno/commit/72332378a2c12fcf0a91d09cd2d18fe726b33909))
* **agent**: expose silhouette geometry in runtime guide ([0c14559](https://github.com/niklas-heer/sceno/commit/0c1455925f04fc041e08576bd9684ff355b5dd53))
* **render**: evaluate canvas backend consolidation ([4306cc4](https://github.com/niklas-heer/sceno/commit/4306cc49416e9a4398ddf3734499e9283d7e9340))
* **agents**: clarify visual feedback goals ([a3f898e](https://github.com/niklas-heer/sceno/commit/a3f898ef83ad49a762b3718c6370774dd43149ff))

### Tests
* **ci**: enforce visual quality across corpus ([4044ee3](https://github.com/niklas-heer/sceno/commit/4044ee3b8ffdb6cebead255699eae47442189881))
* **ci**: verify the complete KDL corpus ([1984aea](https://github.com/niklas-heer/sceno/commit/1984aea111f87d617cddda645a2536ac3f9f1509))
* add fuzz, property, mutation, and render audit suite ([fdf8020](https://github.com/niklas-heer/sceno/commit/fdf8020bfd7fbc855e648ad52dbaa12ca6993f51))

## [0.3.0](https://github.com/niklas-heer/sceno/releases/tag/v0.3.0) (2026-06-05)

### Features
* **icons**: add catalog with CLI docs and validation rules ([ed7b7e2](https://github.com/niklas-heer/sceno/commit/ed7b7e2c4b8a53c3da9a5f811220061fb363f009))
* **pipeline**: unify build and scene evaluation across CLI ([a588d10](https://github.com/niklas-heer/sceno/commit/a588d109b30cf979da27535f27d951b478ce039c))
* **docs**: add goals JSON and align validation agent workflow ([9ae253c](https://github.com/niklas-heer/sceno/commit/9ae253c24a2eecd830cba8ae53228a058bfd0c06))
* **validate**: add stack engine and advise command ([9581414](https://github.com/niklas-heer/sceno/commit/9581414de3d529d56619c0d8df17d66b51c9251a))
* **layout**: improve alignment, icons, and edge labels ([ad53b74](https://github.com/niklas-heer/sceno/commit/ad53b74077ea4fbe79b29ade2eda912613f2cb88))
* **release**: generate release notes from conventional commits ([a065f10](https://github.com/niklas-heer/sceno/commit/a065f10a9bbc7dbcfa0eb1def872f5b293f80cbc))

### Bug Fixes
* **render**: land arrow tips on borders with continuous labeled connectors ([9376728](https://github.com/niklas-heer/sceno/commit/9376728fc905111b847c66c40d763c58348e6244))
* **render**: place edge labels above nodes with connector gaps ([3fffc6d](https://github.com/niklas-heer/sceno/commit/3fffc6d4452b49b3c79ab7688ec0edea28f3862b))
* **scene**: enforce edge label clearance and border anchoring rules ([06d7af3](https://github.com/niklas-heer/sceno/commit/06d7af3057ad7b2cb898fbdeb811e3f6e01a6473))
* **export**: correct PNG icons, PDF fonts, and multi-slide --all ([5db70d9](https://github.com/niklas-heer/sceno/commit/5db70d93347d17ea22087bc1a69a2f8fcf09f2ff))

### Refactoring
* **cli**: simplify to seven core commands with legacy aliases ([67cd7f3](https://github.com/niklas-heer/sceno/commit/67cd7f380f88228054060264e71d43ea08e45919))
* **docs**: generate documentation from code at runtime ([4926d56](https://github.com/niklas-heer/sceno/commit/4926d56f063db295db4e8789ae891240df32da53))

### Documentation
* **examples**: refresh README diagram and add visual audit fixtures ([0459a20](https://github.com/niklas-heer/sceno/commit/0459a208cba1567bf2a8f37f2730c25def8a6f44))
* sync references to docs hub and refresh README diagram ([eaf34e1](https://github.com/niklas-heer/sceno/commit/eaf34e1d9638c2058cd3ba45e31d219730a172d9))
* refresh README workflow diagram with advise and describe steps ([610b0dd](https://github.com/niklas-heer/sceno/commit/610b0ddbb847039191386a43fc956c8723ac44bd))
* **examples**: polish README diagram with advise and iconPos ([58c7bd8](https://github.com/niklas-heer/sceno/commit/58c7bd897f9c79e36de5cd6a73357ffb9d4ed188))
* document stack validation, advise, and self-doc topics ([8c60620](https://github.com/niklas-heer/sceno/commit/8c60620156ebb2a63270d1d78cd7a1b056cca36c))
* add dogfooded how-it-works diagram to README ([fdb501a](https://github.com/niklas-heer/sceno/commit/fdb501afc81039a6c402fcd0439cb93e4b56cb0b))
* **install**: default to latest release and update examples ([3c1609c](https://github.com/niklas-heer/sceno/commit/3c1609cba19cbfa68e20bc01a52be7512b0d0984))

## [0.2.0](https://github.com/niklas-heer/sceno/releases/tag/v0.2.0) (2026-06-05)

### Features
* add automated semver release scripts
* migrate pipeline to Go + Dagger

### Bug Fixes
* pin dagger-for-github action to v8.4.1 in release workflow
* pin dagger-for-github action to v8.4.0
* pin dagger-for-github action to v8.4.1

### Other
* refactor(tasks): replace Makefile with mask task runner
## [0.1.0](https://github.com/niklas-heer/sceno/releases/tag/v0.1.0) (2026-06-05)

### Features

* Initial public release — KDL diagrams, Dagger CI, docs command, edge labels
