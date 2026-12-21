#!/usr/bin/env bash
# Smoke-test one native sceno binary from the repository root.
#
#   ci/smoke.sh path/to/sceno
#
# Checks the build metadata, the documented commands, every export format and
# that the binary runs without a PATH, so it cannot shell out to another
# sceno. Set SCENO_COMMIT to also require its first seven characters in
# `sceno version`.
set -euo pipefail
export LC_ALL=C

binary="${1:?usage: ci/smoke.sh path/to/sceno}"
case "$binary" in /*) ;; *) binary="$PWD/$binary" ;; esac
[[ -x "$binary" ]] || { echo "smoke: binary not executable: $binary" >&2; exit 2; }

version="$(tr -d '[:space:]' < rust/VERSION)"
work="$(mktemp -d "${TMPDIR:-/tmp}/sceno-smoke.XXXXXX")"
trap 'rm -rf "$work"' EXIT
example=examples/relative-placement.kdl
deck=examples/slides-demo.kdl

fail() { echo "smoke: $*" >&2; exit 1; }
# Run the binary with an empty environment: no PATH, no Go, no helper tools.
isolated() { env -i HOME="$work" "$binary" "$@"; }
# Match a JSON field whether the output is compact or pretty-printed.
has_json() { grep -Eq "\"$1\"[[:space:]]*:[[:space:]]*$2" "$3" || fail "$3 lacks \"$1\": $2"; }
magic() {
  local file="$1" want="$2" got
  [[ -s "$file" ]] || fail "missing or empty export: $file"
  got="$(head -c "${#want}" "$file")"
  [[ "$got" == "$want" ]] || fail "$file starts with '$got', expected '$want'"
}

echo "== version"
isolated version | tee "$work/version.txt"
grep -q "sceno ${version}" "$work/version.txt" || fail "version text does not report ${version}"
isolated version --json > "$work/version.json"
has_json version "\"${version}\"" "$work/version.json"
has_json engine '"rust"' "$work/version.json"
commit="${SCENO_COMMIT:-}"
commit="${commit//[[:space:]]/}"
if [[ -n "$commit" ]]; then
  has_json commit "\"${commit:0:7}\"" "$work/version.json"
fi
built_at="${SCENO_BUILD_DATE:-}"
built_at="${built_at//[[:space:]]/}"
if [[ -n "$built_at" ]]; then
  # The RFC3339 zone can contain a literal plus sign.
  tr -d '[:space:]' < "$work/version.json" | grep -qF "\"date\":\"${built_at}\"" ||
    fail "version lacks date ${built_at}"
fi

echo "== help and documentation"
isolated --help > "$work/help.txt"
grep -q validate "$work/help.txt" || fail "help does not list validate"
isolated docs --json > "$work/docs.json"
[[ -s "$work/docs.json" ]] || fail "docs --json printed nothing"
isolated docs guide --json > "$work/guide.json"
has_json tool '"sceno"' "$work/guide.json"
isolated init --list > "$work/templates.txt"
[[ -s "$work/templates.txt" ]] || fail "init --list printed nothing"

echo "== diagnostics"
isolated validate -i "$example" --json > "$work/validate.json"
has_json ok true "$work/validate.json"
isolated validate -i - --json < "$example" > "$work/stdin.json"
has_json ok true "$work/stdin.json"
isolated advise -i "$example" --json > "$work/advise.json"
has_json visual_score '[0-9]+' "$work/advise.json"
isolated describe -i "$example" --json > "$work/describe.json"
[[ -s "$work/describe.json" ]] || fail "describe --json printed nothing"

printf 'diagram {\n  shape box a "A"\n  edge a -> missing\n}\n' > "$work/broken.kdl"
if isolated validate -i "$work/broken.kdl" --json > "$work/broken.json"; then
  fail "validate accepted an edge to a missing node"
fi
grep -q missing_node "$work/broken.json" || fail "validate did not report missing_node"

echo "== exports"
isolated render -i "$example" -o "$work/out/flow" --all > "$work/render.log"
magic "$work/out/flow.png" $'\x89PNG'
magic "$work/out/flow.pdf" '%PDF-'
grep -q '<svg' "$work/out/flow.svg" || fail "flow.svg has no <svg> element"
grep -qi '<html' "$work/out/flow.html" || fail "flow.html is not HTML"
grep -qi '<html' "$work/out/flow.slides.html" || fail "flow.slides.html is not HTML"
isolated render -i "$deck" -o "$work/deck/deck" -format pdf,slides > "$work/deck.log"
magic "$work/deck/deck.pdf" '%PDF-'
grep -qi '<html' "$work/deck/deck.slides.html" || fail "deck.slides.html is not HTML"

echo "smoke ok: $binary (sceno ${version})"
