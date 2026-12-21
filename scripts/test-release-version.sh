#!/usr/bin/env bash
# Test the release version tooling in throwaway git repositories.
#
#   scripts/test-release-version.sh
#
# Covers next-version.sh (next, current, tag, explain) and release.sh dry runs
# with and without --version. Never touches this checkout's tags or VERSION.
#
set -euo pipefail
export LC_ALL=C

SRC="$(cd "$(dirname "$0")/.." && pwd)"
work="$(mktemp -d "${TMPDIR:-/tmp}/sceno-version-test.XXXXXX")"
trap 'rm -rf "$work"' EXIT

# Keep the user's git config (signing, hooks, default branch) out of the tests.
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1
export GIT_AUTHOR_NAME=test GIT_AUTHOR_EMAIL=test@example.invalid
export GIT_COMMITTER_NAME=test GIT_COMMITTER_EMAIL=test@example.invalid

failures=0
cases=0
repo=""

fail() {
  echo "FAIL: $*" >&2
  failures=$((failures + 1))
}

new_repo() {
  repo="${work}/repo-$((++cases))"
  mkdir -p "${repo}/scripts" "${repo}/rust"
  cp "${SRC}/scripts/next-version.sh" "${SRC}/scripts/release.sh" "${SRC}/scripts/release-notes.sh" "${repo}/scripts/"
  git -C "$repo" init -q -b main
  printf '0.0.0\n' > "${repo}/rust/VERSION"
  printf '# Changelog\n\nAll notable changes to this project are documented in this file.\n\n\n\n' > "${repo}/CHANGELOG.md"
  git -C "$repo" add -A
  git -C "$repo" commit -q -m "chore: init"
}

commit() {
  git -C "$repo" commit -q --allow-empty -m "$1"
}

tag() {
  git -C "$repo" tag -a "$1" -m "$1"
}

nv() {
  "${repo}/scripts/next-version.sh" "$@"
}

# expect NAME next current tag
expect() {
  local name="$1" next="$2" current="$3" tagged="$4" got
  got="$(nv next)"; [[ "$got" == "$next" ]] || fail "$name: next = $got, want $next"
  got="$(nv current)"; [[ "$got" == "$current" ]] || fail "$name: current = $got, want $current"
  got="$(nv tag)"; [[ "$got" == "$tagged" ]] || fail "$name: tag = $got, want $tagged"
}

# expect_explain NAME PREFIX: explain starts with PREFIX and names HEAD's title.
expect_explain() {
  local got
  got="$(nv explain)"
  [[ "$got" == "$2"* ]] || fail "$1: explain = '$got', want prefix '$2'"
}

# --- no tags --------------------------------------------------------------
new_repo
expect "untagged, no conventional change" 0.0.0 0.0.0 v0.0.0
[[ -z "$(nv explain)" ]] || fail "untagged chore: explain should be empty"
commit "feat: first feature"
expect "untagged feature" 0.1.0 0.0.0 v0.1.0
expect_explain "untagged feature" "found minor change: "

# --- before 1.0 (svu --v0) ------------------------------------------------
new_repo
commit "feat: base"; tag v0.6.0
expect "v0 nothing since tag" 0.6.0 0.6.0 v0.6.0
commit "docs: fixes typos"
expect "v0 docs only" 0.6.0 0.6.0 v0.6.0
commit "fix: crash"
expect "v0 patch" 0.6.1 0.6.0 v0.6.1
expect_explain "v0 patch" "found patch change: "
commit "feat(cli): flag"
expect "v0 minor" 0.7.0 0.6.0 v0.7.0
commit "refactor(api)!: drop field"
expect "v0 breaking title" 0.7.0 0.6.0 v0.7.0
expect_explain "v0 breaking title" "found major change, but 'keep v0' is set: "

new_repo
commit "feat: base"; tag v0.6.0
commit $'chore: rework\n\nBREAKING CHANGE: config moved'
expect "v0 breaking body" 0.7.0 0.6.0 v0.7.0

# --- after 1.0 ------------------------------------------------------------
new_repo
tag v1.2.3
commit "FIX: shouting"
expect "v1 patch, any case" 1.2.4 1.2.3 v1.2.4
commit "Feat(Scope): mixed case"
expect "v1 minor, any case" 1.3.0 1.2.3 v1.3.0
commit $'chore: lower\n\nbreaking change: not the trailer'
expect "v1 lowercase body is not breaking" 1.3.0 1.2.3 v1.3.0
commit $'chore: trailer\n\nBREAKING-CHANGE: removed'
expect "v1 breaking body" 2.0.0 1.2.3 v2.0.0
expect_explain "v1 breaking body" "found major change: "
notes="$("${repo}/scripts/release-notes.sh" section v1.2.3 2.0.0 v2.0.0)"
[[ "$notes" == *"Breaking Changes"* && "$notes" == *"removed"* ]] || fail "missing breaking trailer"
[[ "$notes" != *"not the trailer"* && "$notes" != *"lower"* ]] || fail "lowercase trailer counted as breaking"

new_repo
tag v1.2.3
commit "feat!: remove api"
expect "v1 breaking title" 2.0.0 1.2.3 v2.0.0

# --- tag selection --------------------------------------------------------
new_repo
tag v0.9.0
commit "chore: x"; tag v0.10.0
commit "fix: y"
expect "version sort beats lexical sort" 0.10.1 0.10.0 v0.10.1

new_repo
tag v0.9.0
commit "chore: rc"; tag v1.0.0-rc.1
[[ "$(nv base)" == v1.0.0-rc.1 ]] || fail "release notes and version must use the same tag"
commit "fix: before final"
expect "patch from pre-release finalizes it" 1.0.0 1.0.0-rc.1 v1.0.0
commit "feat: late feature"
expect "minor from pre-release" 1.1.0 1.0.0-rc.1 v1.1.0

new_repo
tag v0.6.0
git -C "$repo" checkout -q -b topic
commit "feat: on topic"
git -C "$repo" checkout -q main
commit "chore: on main"
git -C "$repo" merge -q --no-ff -m "Merge branch 'topic'" topic
expect "merged feature counts" 0.7.0 0.6.0 v0.7.0

# --- release.sh dry runs --------------------------------------------------
new_repo
printf '0.6.0\n' > "${repo}/rust/VERSION"
git -C "$repo" commit -q -am "chore: release v0.6.0"
tag v0.6.0
git -C "$repo" remote add origin https://github.com/example/sceno.git
before="$(git -C "$repo" rev-parse HEAD) $(git -C "$repo" tag | tr '\n' ' ')"

if out="$(cd "$repo" && dry_run=1 ./scripts/release.sh 2>&1)"; then
  fail "release dry run with nothing to release should exit non-zero"
fi
[[ "$out" == *"Nothing to release."* ]] || fail "release nothing: missing message: $out"

commit "feat: new thing"
out="$(cd "$repo" && dry_run=1 ./scripts/release.sh 2>&1)" || fail "release dry run failed: $out"
[[ "$out" == *"Suggested: v0.7.0"* ]] || fail "release dry run: no suggestion: $out"
[[ "$out" == *"found minor change: "*"feat: new thing"* ]] || fail "release dry run: no reason: $out"
[[ "$out" == *"Dry run"* ]] || fail "release dry run: not a dry run: $out"

out="$(cd "$repo" && dry_run=1 version=2.0.0 ./scripts/release.sh 2>&1)" || fail "release override failed: $out"
[[ "$out" == *"Using override version: 2.0.0"* && "$out" == *"Suggested: v2.0.0"* ]] || fail "release override: $out"

if out="$(cd "$repo" && dry_run=1 version=2.0 ./scripts/release.sh 2>&1)"; then
  fail "release with invalid override should fail"
fi
[[ "$out" == *"Invalid version: 2.0"* ]] || fail "release invalid override: $out"

after="$(git -C "$repo" rev-parse HEAD~1) $(git -C "$repo" tag | tr '\n' ' ')"
[[ "$before" == "$after" ]] || fail "release dry runs changed commits or tags"
[[ "$(tr -d '[:space:]' < "${repo}/rust/VERSION")" == 0.6.0 ]] || fail "release dry runs changed rust/VERSION"
git -C "$repo" diff --quiet || fail "release dry runs left changes"

if (( failures )); then
  echo "release version tests: ${failures} failure(s)" >&2
  exit 1
fi
echo "release version tests ok"
