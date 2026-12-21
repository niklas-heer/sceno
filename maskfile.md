# Sceno tasks

Development and release commands for the Sceno CLI.

Requires [mask](https://github.com/jacobdeichert/mask) (`brew install mask`).

Run `mask --help` for the full list. Common commands:

| Task | Command |
|------|---------|
| Build | `mask build` |
| Test | `mask test` |
| Quick smoke | `mask verify` |
| Full CI | `mask ci` |
| Release | `mask release` |
| Cross-compile | `mask dist` |

For local cross-builds, install Zig, cargo-zigbuild and the four Rust targets listed under `dist`.

## build

> Build the sceno binary with embedded version metadata

```sh
source scripts/lib.sh
sceno_env
sceno_build
echo "built ./$BINARY ($VERSION)"
```

## test

> Run Rust unit and integration tests

```sh
cargo test --manifest-path rust/Cargo.toml --locked --all-features
```

## test-ui

> Test preview draft preservation and request ordering (requires Node.js)

```sh
node --test internal/preview/web/state.test.cjs
```

## install

> Install the Rust CLI in the Cargo bin directory

```sh
source scripts/lib.sh
sceno_env
SCENO_COMMIT="$COMMIT" SCENO_BUILD_DATE="$DATE" cargo install --path rust --locked --all-features --bin sceno
```

## clean

> Remove build artifacts

```sh
rm -f sceno
rm -rf dist/
cargo clean --manifest-path rust/Cargo.toml
```

## lint

> Check Rust formatting and lint all targets

```sh
set -e
cargo fmt --manifest-path rust/Cargo.toml --check
cargo clippy --manifest-path rust/Cargo.toml --locked --all-features --all-targets -- -D warnings
```

## examples

> Run pipeline example tests

```sh
cargo test --manifest-path rust/Cargo.toml --locked --test contract
```

## docs-diagram

> Regenerate both README diagrams from KDL

```sh
test -x ./sceno || mask build
./sceno validate -i examples/how-it-works.kdl --json | grep -q '"ok": true'
./sceno render -i examples/how-it-works.kdl -o docs/how-it-works.png --format png
./sceno validate -i rust/examples/illustrated.kdl --json | grep -q '"ok": true'
./sceno render -i rust/examples/illustrated.kdl -o docs/illustrated.png
echo "updated docs/how-it-works.png and docs/illustrated.png"
```

## verify

> Build and verify every shipped KDL file through analysis and all exports

```sh
source scripts/lib.sh
sceno_env
sceno_build
./"$BINARY" version
SCENO_BIN="./$BINARY" ./scripts/verify-corpus.sh
echo "verify ok ($VERSION)"
```

## ci

> Full CI via Dagger (same as GitHub Actions)

```sh
source scripts/lib.sh
sceno_env
dagger call ci --commit="$COMMIT" --built-at="$DATE"
```

## ci-test

> Run Rust and UI tests in Dagger

```sh
dagger call test
```

## ci-smoke

> Dagger: build + integration smoke checks

```sh
source scripts/lib.sh
sceno_env
dagger call smoke --commit="$COMMIT" --built-at="$DATE"
```

## ci-release

> Dagger: dry-run Linux release archives in dist/

```sh
source scripts/lib.sh
sceno_env
dagger call release --tag="v$VERSION" --commit="$COMMIT" --built-at="$DATE" export --path=dist
ls dist/*.tar.gz dist/SHA256SUMS dist/install.sh
```

## dist

> Cross-compile release binaries for all platforms into dist/

Install Zig, cargo-zigbuild and the four Rust targets listed below. The release workflow also tests each archive on a native runner.

```sh
source scripts/lib.sh
sceno_env
mkdir -p dist
sceno_cross aarch64-apple-darwin darwin-arm64 \
  x86_64-apple-darwin darwin-amd64 \
  x86_64-unknown-linux-musl linux-amd64 \
  aarch64-unknown-linux-musl linux-arm64
echo "dist ok ($VERSION)"
ls -la dist/sceno-*
```

## darwin-arm64

> Build macOS Apple Silicon binary into dist/

```sh
source scripts/lib.sh
sceno_env
mkdir -p dist
sceno_cross aarch64-apple-darwin darwin-arm64
echo "built dist/sceno-darwin-arm64 ($VERSION)"
```

## bump-patch

> Manually bump patch version in internal/version/VERSION

Prefer `mask release` for automated semver. Use this only to override manually.

```sh
./scripts/bump-version.sh patch
```

## bump-minor

> Manually bump minor version in internal/version/VERSION

```sh
./scripts/bump-version.sh minor
```

## bump-major

> Manually bump major version in internal/version/VERSION

```sh
./scripts/bump-version.sh major
```

## release-tag

> Create an annotated git tag for the current VERSION (does not push)

Prefer `mask release` for the full flow. Use after a manual VERSION bump.

```sh
source scripts/lib.sh
sceno_env
test -n "$VERSION" || (echo "VERSION file missing" && exit 1)
git diff --quiet internal/version/VERSION || (echo "Commit VERSION changes first" && exit 1)
git tag -a "v$VERSION" -m "Release v$VERSION"
echo "Created tag v$VERSION"
echo "Push with: git push origin main && git push origin v$VERSION"
```

## release

> Suggest semver from conventional commits, run CI, bump VERSION, tag, and push

Analyzes commits since the last tag and suggests the next version (`feat:` → minor, `fix:` → patch on 0.x). Then runs the full release pipeline.

**OPTIONS**

* yes
    * flags: -y --yes
    * desc: Skip confirmation prompt
* dry_run
    * flags: -n --dry-run
    * desc: Preview suggested version without making changes
* skip_ci
    * flags: --skip-ci
    * desc: Skip the CI pipeline before releasing
* force
    * flags: -f --force
    * desc: Allow release from a branch other than main
* version
    * flags: -V --version
    * type: string
    * desc: Override the suggested version (e.g. 0.2.1)

```sh
./scripts/release.sh
```

## next-version

> Print the suggested next semver (no v prefix)

```sh
./scripts/next-version.sh next
```

## next-version-tag

> Print the suggested next semver tag (with v prefix)

```sh
./scripts/next-version.sh tag
```

## site

> Build the website and Studio (Rust, wasm-bindgen and Node.js 22+, see website/README.md)

```sh
node website/build.mjs
```

## test-site

> Build and test the website (setup in website/README.md)

```sh
set -e
node website/build.mjs
node --test website/unit.test.mjs website/docs.test.mjs
node website/browser.test.cjs
```

## deploy-site

> Publish sceno.nheer.io with Cloudflare Wrangler (needs COUNTER_SERVICE)

```sh
set -e
node website/build.mjs
node website/config.mjs
npx --yes wrangler@4.171.0 deploy --config website/.wrangler/production.json
```

## test-preview

> Test a local preview session in Chromium using the Playwright setup in website/README.md

```sh
set -e
mask build
node --test internal/preview/web/browser.test.cjs
```

## rust-build

> Build the native CLI with Morrow, PNG and PDF support

```sh
cargo build --manifest-path rust/Cargo.toml --release --locked --all-features --bin sceno
```

## go-reference

> Build the optional Go compatibility reference as output/sceno-go

```sh
source scripts/lib.sh
sceno_env
mkdir -p output
go build -ldflags="$LDFLAGS" -o output/sceno-go "$CMD"
```

## rust-check

> Compare the Rust engine with Go and exercise all native exports

```sh
set -e
mask build
cargo fmt --manifest-path rust/Cargo.toml --check
cargo clippy --manifest-path rust/Cargo.toml --locked --all-features --all-targets -- -D warnings
cargo test --manifest-path rust/Cargo.toml --locked --all-features
mask go-reference
node rust/tools/compare.mjs --check
node rust/tools/compare.mjs --strict
node rust/tools/reports.mjs
node rust/tools/exports.mjs
```

## rust-studio

> Build the standalone offline editor (requires the wasm32 target and wasm-bindgen)

```sh
node rust/web/build.mjs
```

## test-studio

> Compare the offline editor with native Rust and test editing in Chromium

```sh
set -e
mask rust-build
mask rust-studio
node --test rust/web/browser.test.cjs
```
