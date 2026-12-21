#!/usr/bin/env bash
# Build sceno with the one native build command and copy the binary to OUT.
#
#   ci/build.sh OUT [RUST_TARGET]
#
# Run it from the repository root. Without RUST_TARGET it builds for the host.
# The Dagger pipeline passes the raw commit and build time in SCENO_COMMIT and
# SCENO_BUILD_DATE; the commit is cut to seven characters and empty values
# become "unknown", which `sceno version` then reports.
set -euo pipefail
export LC_ALL=C

out="${1:?usage: ci/build.sh OUT [RUST_TARGET]}"
target="${2:-}"

case "$target" in
  "" | x86_64-unknown-linux-musl | aarch64-unknown-linux-musl) ;;
  *)
    echo "build: unsupported target '$target': macOS builds run on native runners through ci/package.sh" >&2
    exit 1
    ;;
esac

commit="${SCENO_COMMIT:-}"
commit="${commit//[[:space:]]/}"
commit="${commit:0:7}"
export SCENO_COMMIT="${commit:-unknown}"
built_at="${SCENO_BUILD_DATE:-}"
built_at="${built_at//[[:space:]]/}"
export SCENO_BUILD_DATE="${built_at:-unknown}"

args=(--manifest-path rust/Cargo.toml --release --locked --all-features --bin sceno)
release_dir="${CARGO_TARGET_DIR:-rust/target}/release"
if [[ -n "$target" ]]; then
  rustup target add "$target"
  args+=(--target "$target")
  release_dir="${CARGO_TARGET_DIR:-rust/target}/$target/release"
fi
cargo build "${args[@]}"

mkdir -p "$(dirname "$out")"
if [[ ! "$release_dir/sceno" -ef "$out" ]]; then
  cp "$release_dir/sceno" "$out"
fi
test -s "$out"
echo "built $out (${target:-host}, commit $SCENO_COMMIT, date $SCENO_BUILD_DATE)"
