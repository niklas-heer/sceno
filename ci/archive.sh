#!/usr/bin/env bash
# Package one prebuilt sceno binary in the release archive layout.
#
#   ci/archive.sh BINARY ARCHIVE OUT_DIR
#
# Run it from the repository root. The archive holds sceno, LICENSE,
# README.md and install.sh at its root.
set -euo pipefail
export LC_ALL=C

binary="${1:?usage: ci/archive.sh BINARY ARCHIVE OUT_DIR}"
archive="${2:?usage: ci/archive.sh BINARY ARCHIVE OUT_DIR}"
out="${3:?usage: ci/archive.sh BINARY ARCHIVE OUT_DIR}"
test -s "$binary"

stage="$(mktemp -d "${TMPDIR:-/tmp}/sceno-archive.XXXXXX")"
trap 'rm -rf "$stage"' EXIT
mkdir -p "$out"
cp "$binary" "$stage/sceno"
cp LICENSE README.md "$stage/"
cp scripts/install.sh "$stage/install.sh"
chmod 755 "$stage/sceno" "$stage/install.sh"
tar -C "$stage" -czf "$out/$archive" sceno LICENSE README.md install.sh
echo "archived $out/$archive"
