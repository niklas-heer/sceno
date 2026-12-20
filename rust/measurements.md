# Rust evaluation, 21 December 2026

The Rust prototype matched the recorded Go checks on all 21 examples and starters and seven focused inputs. It also used less peak memory on three local export workloads. Go remains the release engine. We still need broader stress coverage, CLI compatibility and release testing before a switch.

## Results on this machine

Each value is the median of separate process launches on Linux x86-64, AMD Ryzen 7 PRO 7840U, with Go 1.27.5 and Rust 1.100.1. The [benchmark](tools/benchmark.go) alternates which executable runs first. It discards one warmup per executable and takes nine validation samples and five export samples per file. Memory is the median of each process's peak resident set, in MiB.

| KDL file | Command | Go time | Rust time | Go peak | Rust peak |
| --- | --- | ---: | ---: | ---: | ---: |
| relative-placement | validate | 7.23 ms | 3.23 ms | 13.4 | 5.9 |
| self-service | validate | 25.38 ms | 9.85 ms | 16.3 | 6.3 |
| slides-demo | validate | 13.33 ms | 5.51 ms | 15.8 | 6.2 |
| relative-placement | render | 121 ms | 55 ms | 38.5 | 17.5 |
| self-service | render | 455 ms | 180 ms | 114.2 | 61.0 |
| slides-demo | render | 905 ms | 384 ms | 222.1 | 73.0 |

Validation uses `validate --json`. Rendering uses `render --all` and includes file writes. These timings compare two implementations, each with its own JSON schema, renderers, font packaging and HTML output. They cannot isolate the effect of the programming language. Use the same binaries and workload on your own machine to assess speed.

The Go executable was 12.38 MiB. The Rust executable with both optional features was 10.77 MiB. The WebAssembly module was 3.73 MiB before compression. The complete HTML editor, including compressed WebAssembly, was 2.21 MiB.

## Compatibility and browser checks

- The recorded comparison covers 26 canvases, 154 node bounds, 146 measured interiors, 105 routes and 50 edge labels. All 21 Go visual scores matched. The seven extra cases exercise overlapping shapes, relative cycles, an unknown property, grid limits, missing IDs, slide scope and a quoted URL.
- Each of the 21 native exports produced the expected SVG shapes, PNG dimensions, PDF page count and HTML slide count. These checks do not compare every pixel or every diagnostic field.
- Chromium and WebKit loaded the standalone file and matched native Rust reports and SVG markup on the entire corpus after removing the native export's font block. Tests also cover editing, placement, undo, invalid input, collision repairs, Morrow, keyboard navigation, small screens and downloads.
- In one Chromium run the warm worker processed the 21 inputs in 4.2 ms at the median and 7.3 ms at the 95th percentile. This measures a request through the worker and back, including serialization. It excludes file load, initial compilation, the 120 ms typing delay, DOM updates and paint.

## Repeat the checks

Follow the [setup instructions](README.md), then run these commands from the repository root.

```sh
mask rust-check
mask test-studio
SCENO_WEBKIT=1 node --test rust/web/browser.test.cjs
go run rust/tools/benchmark.go
```

The benchmark uses Linux resource counters. Timing depends on CPU power settings, filesystem speed and other activity. The [remaining compatibility gaps](README.md#what-still-needs-go) apply even if every recorded check passes.
