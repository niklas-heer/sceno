# Rust evaluation, 21 December 2026

The Rust prototype matched the recorded Go checks on all 21 examples and starters and ten focused inputs. It also used less peak memory on three local export workloads. Go remains the release engine. We still need broader stress coverage, CLI compatibility and release testing before a switch.

## Results on this machine

Each value is the median of separate process launches on Linux x86-64, AMD Ryzen 7 PRO 7840U, with Go 1.27.5 and Rust 1.100.1. The [benchmark](tools/benchmark.go) alternates which executable runs first. It discards one warmup per executable and takes nine validation samples and five export samples per file. Memory is the median of each process's peak resident set, in MiB.

| KDL file | Command | Go time | Rust time | Go peak | Rust peak |
| --- | --- | ---: | ---: | ---: | ---: |
| relative-placement | validate | 13.02 ms | 5.53 ms | 13.4 | 6.0 |
| self-service | validate | 33.33 ms | 12.46 ms | 17.2 | 6.3 |
| slides-demo | validate | 21.57 ms | 8.56 ms | 16.0 | 6.2 |
| relative-placement | render | 225.71 ms | 68.85 ms | 41.6 | 17.5 |
| self-service | render | 735.83 ms | 296.51 ms | 118.1 | 61.1 |
| slides-demo | render | 851.67 ms | 322.32 ms | 222.0 | 73.2 |

Validation uses `validate --json`. Rendering uses `render --all` and includes file writes. These timings compare two implementations, each with its own JSON schema, renderers, font packaging and HTML output. They cannot isolate the effect of the programming language. Use the same binaries and workload on your own machine to assess speed.

The Go executable was 12.38 MiB. The Rust executable with both optional features was 10.81 MiB. The WebAssembly module was 2.08 MiB before compression. The complete HTML editor, including compressed WebAssembly, shrank from 2.21 MiB to 1.17 MiB when we replaced the four TrueType files in WebAssembly with tables of glyph measurements. The HTML still embeds four Inter weights in WOFF2 for display and export.

## Compatibility and browser checks

- The 21 examples and starters cover 26 canvases, 154 node bounds, 146 measured interiors, 105 routes and 50 edge labels. All 21 Go visual scores matched. The ten extra cases exercise overlapping shapes, two simultaneous collisions, conflicting overlap settings, relative cycles, an unknown property, grid limits, missing IDs, slide scope, a quoted URL and code with syntax highlighting. Across all valid inputs, 359 visible SVG text runs matched in content and position.
- Native exports for all 23 valid inputs produced the expected SVG shapes, PNG dimensions, PDF page count and HTML slide count. These checks do not compare every pixel or every diagnostic field.
- Chromium and WebKit loaded the standalone file and matched native Rust reports and SVG markup on the entire corpus after removing the native export's font block. Tests also cover editing, placement, undo, invalid input, collision repairs, Morrow, keyboard navigation, small screens and downloads.
- In one Chromium run the warm worker processed the 21 inputs in 2.9 ms at the median and 6.4 ms at the 95th percentile. This measures a request through the worker and back, including serialization. It excludes file load, initial compilation, the 120 ms typing delay, DOM updates and paint.

## Repeat the checks

Follow the [setup instructions](README.md), then run these commands from the repository root.

```sh
mask rust-check
mask test-studio
SCENO_WEBKIT=1 node --test rust/web/browser.test.cjs
go run rust/tools/benchmark.go
```

The benchmark uses Linux resource counters. Timing depends on CPU power settings, filesystem speed and other activity. The [remaining compatibility gaps](README.md#what-still-needs-go) apply even if every recorded check passes.
