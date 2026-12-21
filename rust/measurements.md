# Rust evaluation, 21 December 2026

Rust is now the default Sceno engine. On this machine, the Rust CLI took less than half the time of the Go reference on all six workloads. The 93 report and exit code comparisons in this benchmark used the Go reference at commit `437fa8b`. All matched. The [release checks](README.md#check-compatibility) cover the published v0.5.4 binary separately.

## Results on this machine

These results are medians from separate process launches on Linux x86-64. The machine used an AMD Ryzen 7 PRO 7840U, Go 1.27.5 and Rust 1.100.1. The [benchmark](tools/benchmark.rs) alternates which executable runs first. It discards one warmup per executable and takes nine validation samples and five export samples per file. Memory is the median of each process's peak resident set, in MiB.

| KDL file | Command | Go time | Rust time | Go peak | Rust peak |
| --- | --- | ---: | ---: | ---: | ---: |
| relative-placement | validate | 12.41 ms | 4.86 ms | 13.4 | 7.2 |
| self-service | validate | 29.62 ms | 11.97 ms | 16.5 | 7.4 |
| slides-demo | validate | 19.50 ms | 8.69 ms | 15.8 | 7.3 |
| relative-placement | render | 180.44 ms | 79.93 ms | 39.4 | 20.9 |
| self-service | render | 567.01 ms | 250.95 ms | 117.1 | 65.2 |
| slides-demo | render | 1038.75 ms | 442.58 ms | 222.1 | 78.6 |

Validation uses `validate --json`. Rendering uses `render --all` and includes file writes. Both implementations embed all four Inter weights in standalone SVGs. Differences in the rendering libraries, font handling and HTML output also affect these measurements.

The Go executable was 12.38 MiB. The Rust executable with Morrow, PNG and PDF support was 12.61 MiB. The WebAssembly module measured 2.08 MiB before compression. The complete HTML editor measured 1.19 MiB, including compressed WebAssembly and four Inter weights in WOFF2. WebAssembly measures text using tables generated from the same Inter files that the CLI uses.

## Compatibility and browser checks

- The 21 examples and starters cover 26 canvases, 154 node bounds, 146 measured interiors, 105 routes and 50 edge labels. All 21 Go visual scores matched. Ten extra cases cover collisions, conflicting overlap settings, relative cycles, an unknown property, grid limits and missing IDs. They also test slide scope, quoted URLs and syntax highlighting. Across all valid inputs, 359 visible SVG text runs matched in content and position.
- [The command comparison](tools/reports.mjs) checked the JSON and exit status of `validate`, `advise` and `describe` on all 31 inputs. It ignores JSON object key order, allows extra source line numbers and compares numbers within 0.000001.
- Native exports for all 23 valid inputs produced the expected SVG shapes, PNG dimensions, PDF page count and HTML slide count. These checks do not compare every pixel or every diagnostic field.
- Linux x86-64 and Linux arm64 under QEMU produced identical SVG, PNG and HTML files for `slides-demo.kdl`. PDF resource ordering varied between runs. Poppler rendered all three pages identically at 72 dpi and extracted the same text.
- Chromium and WebKit loaded the standalone file and matched native Rust reports and SVG markup on the entire corpus after removing the native export's font block. Tests also cover editing, placement, undo, invalid input, collision repairs, Morrow, keyboard navigation, small screens and downloads.
- In one Chromium run the warm worker processed the 21 inputs in 4.9 ms at the median and 11.2 ms at the 95th percentile. This measures a request through the worker and back, including serialization. It excludes file load, initial compilation, the original 120 ms typing delay, DOM updates and paint.

## Studio edit latency, 21 December 2026

The v0.6.1 editor waited 120 ms after each input event. Studio now checks the first edit immediately. While the worker runs, the editor keeps only the latest pending revision. [The burst test](web/browser.test.cjs) holds the first worker response, sends 17 more edits and checks that only the first and last revisions reach the worker.

These local medians measure a label change from the input event to the next animation frame after the updated SVG appears in the DOM. Each file had one warmup and 16 measured edits in a 1360 × 800 window. The measurement includes worker processing and layout. It ends before the browser displays the frame.

| Diagram | Chromium v0.6.1 | Chromium with immediate checks | WebKit v0.6.1 | WebKit with immediate checks |
| --- | ---: | ---: | ---: | ---: |
| illustrated | 129 ms | 15.5 ms | 135.5 ms | 34 ms |
| self-service | 133.9 ms | 13.6 ms | 145 ms | 29.5 ms |
| worker-outage | 130.5 ms | 14.8 ms | 142 ms | 27 ms |

Repeat when changing the editor scheduler, syntax highlighting or SVG import. Use the same files and browser versions on both builds. Browser load, display refresh rate and competing work affect these numbers.

## Repeat the checks

Follow the [setup instructions](README.md), then run these commands from the repository root.

```sh
mask rust-check
mask test-studio
SCENO_WEBKIT=1 node --test rust/web/browser.test.cjs
cargo run --locked --manifest-path rust/Cargo.toml --example benchmark -- /path/to/previous/sceno
```

The benchmark uses Linux resource counters. Timing depends on CPU power settings, filesystem speed and other activity. For differences between formats and limits on dense diagrams, see the [compatibility notes](README.md#compatibility-notes).
