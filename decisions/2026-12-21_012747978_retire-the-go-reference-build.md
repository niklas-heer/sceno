+++
schema_version = 1
id = "01MAB3CGGA04K9Y48K1SYRTTBA"
title = "Retire the Go reference build"
date = "2026-12-21"
status = "accepted"
related_to = ["01MAAWSK7QMQ609V65TPCX6E96"]
+++
## Decision

Maintain one Sceno engine in Rust. Keep the Go compatibility data and retire the in-tree Go build. Use Dang for Dagger CI.

## Why

After the v0.6.0 release, Niklas chose to remove the second implementation. The [compatibility checks](../rust/README.md#check-compatibility) can compare Rust output with recorded geometry, typography, reports and exit codes. They run without a Go toolchain.

## Consequences

- This replaces the reference build portion of [Switch Sceno to Rust](2026-12-20_233236727_switch-sceno-to-rust.md). Its other decisions still apply.
- Review changes to expected output independently. A recorded baseline covers only its inputs. For new comparisons, use the published v0.5.4 executable or recover the final reference source from the v0.6.0 tag.
- Keep shared fonts, templates, preview assets and version metadata with the Rust crate. Test native packages on each supported platform.
