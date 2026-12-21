+++
schema_version = 1
id = "01MAATJHF28ZEX4MWDQ1SVZNCW"
title = "Evaluate Rust alongside Go"
date = "2026-12-20"
status = "superseded"
tags = ["architecture", "rust", "compatibility"]
superseded_by = ["01MAAWSK7QMQ609V65TPCX6E96"]
+++

## Decision

Build a Rust engine alongside Sceno’s Go implementation. Keep the Go CLI and its file format as the compatibility reference until the Rust engine earns a switch.

## Why

Rust lets us test native Morrow components, shared SVG exports and a browser editor with one layout engine. Switching immediately risks changing existing diagrams, diagnostics and repair workflows.

## Consequences

- Compare the same KDL inputs in Go, native Rust and WebAssembly. Check geometry, export fidelity, diagnostics, repair behavior, speed, memory and download size.
- Keep the Rust commands and editor opt-in. Track discrepancies and maintain both builds during the evaluation.
- Make a separate release decision once compatibility and performance evidence justify changing the default.
