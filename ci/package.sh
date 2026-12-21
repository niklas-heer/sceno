#!/usr/bin/env bash
# Build, package and smoke-test one release archive on its native runner.
#
#   ci/package.sh RUST_TARGET ARCHIVE [OUT_DIR]
#   ci/package.sh aarch64-apple-darwin sceno_darwin_arm64.tar.gz dist
#
# Run it from the repository root on a host that can execute RUST_TARGET.
# The archive keeps the historical layout: sceno, LICENSE, README.md and
# install.sh at its root. SCENO_COMMIT and SCENO_BUILD_DATE default to the
# short HEAD commit and its commit date.
set -euo pipefail
export LC_ALL=C

target="${1:?usage: ci/package.sh RUST_TARGET ARCHIVE [OUT_DIR]}"
archive="${2:?usage: ci/package.sh RUST_TARGET ARCHIVE [OUT_DIR]}"
out="${3:-dist}"

commit="${SCENO_COMMIT:-$(git rev-parse --short=7 HEAD 2>/dev/null || echo unknown)}"
export SCENO_COMMIT="${commit:0:7}"
# The commit date keeps all four archives, and rebuilds, on the same stamp.
build_date="$(git show -s --format=%cI HEAD 2>/dev/null || date -u +%Y-%m-%dT%H:%M:%SZ)"
export SCENO_BUILD_DATE="${SCENO_BUILD_DATE:-$build_date}"
# Match the macOS 13 floor of the Go releases.
case "$target" in *-apple-darwin) export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-13.0}" ;; esac

cargo build --manifest-path rust/Cargo.toml --release --locked --all-features \
  --bin sceno --target "$target"
binary="${CARGO_TARGET_DIR:-rust/target}/${target}/release/sceno"
test -s "$binary"

case "$target" in
  *-linux-musl)
    if command -v file >/dev/null; then
      file "$binary"
      grep -Eq 'static(-pie)? linked|statically linked' <<<"$(file "$binary")" ||
        { echo "package: $binary is not statically linked" >&2; exit 1; }
    fi
    ;;
  *-apple-darwin)
    otool -L "$binary"
    if otool -L "$binary" | tail -n +2 | grep -v '/usr/lib/\|/System/Library/'; then
      echo "package: $binary links a non-system library" >&2
      exit 1
    fi
    ;;
esac

stage="$(mktemp -d "${TMPDIR:-/tmp}/sceno-package.XXXXXX")"
trap 'rm -rf "$stage"' EXIT
mkdir -p "$stage/in" "$stage/check" "$out"
cp "$binary" "$stage/in/sceno"
cp LICENSE README.md "$stage/in/"
cp scripts/install.sh "$stage/in/install.sh"
chmod 755 "$stage/in/sceno" "$stage/in/install.sh"
tar -C "$stage/in" -czf "$out/$archive" sceno LICENSE README.md install.sh

# Check the archive as a user receives it, then run the extracted binary.
expected=$'LICENSE\nREADME.md\ninstall.sh\nsceno'
listed="$(tar -tzf "$out/$archive" | sort)"
if [[ "$listed" != "$expected" ]]; then
  printf 'package: unexpected archive contents:\n%s\n' "$listed" >&2
  exit 1
fi
tar -C "$stage/check" -xzf "$out/$archive"
ci/smoke.sh "$stage/check/sceno"
echo "packaged $out/$archive for $target"
