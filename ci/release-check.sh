#!/usr/bin/env bash
# Check that a release tag matches rust/VERSION.
#
#   ci/release-check.sh v0.1.0
set -euo pipefail

tag="${1:-}"
tag="${tag//[[:space:]]/}"
version="${tag#v}"
if [[ -z "$version" ]]; then
  echo "release-check: tag is required (e.g. v0.1.0)" >&2
  exit 1
fi
expected="$(tr -d '[:space:]' < rust/VERSION)"
if [[ "$version" != "$expected" ]]; then
  echo "release-check: tag v$version does not match VERSION file ($expected)" >&2
  exit 1
fi
echo "release version: $expected"
