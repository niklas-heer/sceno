# Sceno CI (Dagger)

The [Dang module](main.dang) runs the same Dagger functions locally and in GitHub Actions. Its shell scripts also run directly from the repository root.

## Prerequisites

- [Docker](https://docs.docker.com/get-docker/), Colima or rootless Podman. For Podman, set `_EXPERIMENTAL_DAGGER_RUNNER_HOST=image+podman://registry.dagger.io/engine:v1.0.0-beta.32`.
- Dagger CLI v1.0.0-beta.32. Run `mise install` from the repository root to install the pinned CLI and mask. Then use `mise run ci` or run the commands below with mise active.

The pipeline uses Rust **1.100.1** (`rustImage` in `main.dang`). When you change it, update `RUST_TOOLCHAIN` in both workflows. The native build runs

```bash
cargo build --manifest-path rust/Cargo.toml --release --locked --all-features --bin sceno
```

`ci/build.sh OUT [RUST_TARGET]` runs it inside Dagger and copies the binary to `OUT`.

`SCENO_COMMIT` (seven characters) and `SCENO_BUILD_DATE` are read at compile time and reported by `sceno version`. The version comes from `rust/VERSION`. `ci/build.sh` shortens the commit and reports empty values as `unknown`.

## Commands

Run these commands from the repository root. Dagger reads the project directory by default and skips Git metadata, local builds, environment files and website dependencies before uploading the source. `dagger call build`, `build-all` and `release` sync their output, so a failed build fails the command.

```bash
dagger functions                     # list pipeline functions
dagger call test
dagger call smoke --commit=$(git rev-parse HEAD)
dagger call ci --commit=$(git rev-parse HEAD)
dagger call build-all export --path=dist
dagger call release-check --tag="v$(cat rust/VERSION)"
dagger call release --tag="v$(cat rust/VERSION)" export --path=dist   # Linux archives only

ci/smoke.sh rust/target/release/sceno                            # smoke-test any native binary
ci/package.sh aarch64-apple-darwin sceno_darwin_arm64.tar.gz dist # build, package, smoke on this host
```

## Functions

| Function | Description |
|----------|-------------|
| `test` | Release version tests, preview state tests in Node.js 22, `cargo fmt --check`, `cargo clippy -D warnings` and `cargo test`, all features |
| `smoke` | Build the CLI, run `ci/smoke.sh`, verify every example and starter template and compare the results with the [saved baselines](../rust/README.md#check-compatibility) |
| `lint-scripts` | `bash -n` on `scripts/*.sh` and `ci/*.sh` |
| `build` | Static Linux build for `x86_64-unknown-linux-musl` (default) or `aarch64-unknown-linux-musl` |
| `build-all` | Both Linux binaries, named `sceno-linux-amd64` and `sceno-linux-arm64` |
| `ci` | Full pipeline: test, smoke, lint-scripts, build-all |
| `release-check` | `ci/release-check.sh` verifies the tag matches `rust/VERSION`, then lint-scripts, test and smoke |
| `release` | `release-check`, then Linux release archives (`ci/archive.sh`), `SHA256SUMS` and `install.sh` |

## Smoke tests

`ci/smoke.sh` runs a binary with an empty environment, so it cannot fall back to another `sceno` on `PATH`. It checks the version, commit and build date, `--help`, `docs`, `init --list`, `validate` (including standard input and a rejected broken diagram), `advise`, `describe`, and every export format by file signature, for a diagram and a deck.

## Release archives

GitHub Actions runs `ci/package.sh` on each target platform. Each runner builds the binary, packages it, then unpacks the archive and tests the executable. For local cross-builds, use `mask dist` with Zig.

| Archive | Runner | Rust target |
|---------|--------|-------------|
| `sceno_darwin_arm64.tar.gz` | `macos-15` | `aarch64-apple-darwin` |
| `sceno_darwin_amd64.tar.gz` | `macos-15-intel` | `x86_64-apple-darwin` |
| `sceno_linux_amd64.tar.gz` | `ubuntu-24.04` | `x86_64-unknown-linux-musl` |
| `sceno_linux_arm64.tar.gz` | `ubuntu-24.04-arm` | `aarch64-unknown-linux-musl` |

Each archive holds `sceno`, `LICENSE`, `README.md` and `install.sh`, as before. Linux binaries are static, as in earlier releases. macOS binaries target macOS 13 or later and link only system libraries.

## GitHub Actions

- `ci.yml` runs `dagger call ci` and the four native package jobs.
- `release.yml` runs `release-check` and the four native builds in parallel, then publishes the archives, `SHA256SUMS` and `install.sh`.
- `nix.yml` builds the flake on Linux amd64, Linux arm64 and macOS arm64 when Nix, Rust or embedded inputs change.
