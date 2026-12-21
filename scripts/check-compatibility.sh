#!/usr/bin/env bash
# Run after building the release CLI. Both mask and Dagger use these gates.
set -euo pipefail
node rust/tools/compare.mjs --check
node rust/tools/compare.mjs --strict
node rust/tools/reports.mjs
node rust/tools/exports.mjs
