#!/usr/bin/env bash
# Shared build metadata for mask tasks and release scripts.
set -euo pipefail

sceno_root() {
  local src="${BASH_SOURCE[1]:-${BASH_SOURCE[0]}}"
  cd "$(dirname "$src")/.." && pwd
}

sceno_env() {
  ROOT="$(sceno_root)"
  cd "$ROOT"
  BINARY="${BINARY:-sceno}"
  VERSION_FILE="${ROOT}/rust/VERSION"
  VERSION="$(tr -d '[:space:]' < "$VERSION_FILE")"
  COMMIT="$(git rev-parse --short HEAD 2>/dev/null || echo unknown)"
  DATE="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
  export ROOT BINARY VERSION_FILE VERSION COMMIT DATE
}

sceno_build() {
  SCENO_COMMIT="$COMMIT" SCENO_BUILD_DATE="$DATE" cargo build --manifest-path rust/Cargo.toml --release --locked --all-features --bin sceno
  local exe="${CARGO_TARGET_DIR:-rust/target}/release/sceno"
  install -m 755 "$exe" "$BINARY"
}

sceno_cross() {
  local -a targets=() names=() flags=()
  while (( $# )); do
    targets+=("$1")
    names+=("$2")
    flags+=(--target "$1")
    shift 2
  done
  MACOSX_DEPLOYMENT_TARGET=13.0 SCENO_COMMIT="$COMMIT" SCENO_BUILD_DATE="$DATE" \
    cargo zigbuild --manifest-path rust/Cargo.toml --release --locked --all-features --bin sceno "${flags[@]}"
  mkdir -p dist
  local i
  for i in "${!targets[@]}"; do
    install -m 755 "${CARGO_TARGET_DIR:-rust/target}/${targets[i]}/release/sceno" "dist/sceno-${names[i]}"
  done
}
