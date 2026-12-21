#!/usr/bin/env bash
# Compute the next semver from Conventional Commits since the newest version tag.
#
#   scripts/next-version.sh [next|current|base|tag|explain]
#
#   next     next version without prefix, e.g. 0.6.1
#   current  version of the newest tag without prefix, e.g. 0.6.0
#   base     exact tag used for the commit range, or empty for a new repository
#   tag      next version as a tag, e.g. v0.6.1
#   explain  the commit that decides the bump (empty when nothing warrants one)
#
# Uses only git and bash. The rules match `svu next --v0` (svu v3.4.0), which
# this script replaced:
#   - the newest semver tag by version sort (all branches) is the current
#     version; no tag means 0.0.0 and every commit in HEAD counts
#   - commits are read from `git log <tag>..HEAD`, merges included
#   - breaking: a title containing `<word>!:` or `<word>(scope)!:`, or a body
#     containing `BREAKING CHANGE:` / `BREAKING-CHANGE:` (case-sensitive)
#   - minor: a title containing `feat:` or `feat(scope):`
#   - patch: a title containing `fix:` or `fix(scope):`
#   - title matches ignore case and may appear anywhere in the title
#   - breaking bumps major, except before 1.0.0 where it bumps minor (--v0)
#   - no matching commit keeps the version (minus any pre-release suffix)
set -euo pipefail
export LC_ALL=C

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

semver_tag_re='^v?([0-9]+)\.([0-9]+)\.([0-9]+)(-[0-9A-Za-z.-]+)?(\+[0-9A-Za-z.-]+)?$'
breaking_title_re='[[:alnum:]_]+(\(.*\))?!:'
feature_title_re='feat(\(.*\))?:'
patch_title_re='fix(\(.*\))?:'
breaking_body_re='BREAKING[ -]CHANGE:'

latest_tag() {
  local t
  while IFS= read -r t; do
    if [[ "$t" =~ $semver_tag_re ]]; then
      printf '%s\n' "$t"
      return
    fi
  done < <(git -c versionsort.suffix=- tag --sort=-version:refname)
}

# Sets MAJOR MINOR PATCH PRE META from TAG (0.0.0 when empty).
parse_current() {
  MAJOR=0 MINOR=0 PATCH=0 PRE="" META=""
  if [[ -n "$TAG" && "$TAG" =~ $semver_tag_re ]]; then
    MAJOR=$((10#${BASH_REMATCH[1]}))
    MINOR=$((10#${BASH_REMATCH[2]}))
    PATCH=$((10#${BASH_REMATCH[3]}))
    PRE="${BASH_REMATCH[4]}"
    META="${BASH_REMATCH[5]}"
  fi
}

# Case-insensitive regex match: title_matches TEXT REGEX.
title_matches() {
  local rc=1
  shopt -s nocasematch
  [[ "$1" =~ $2 ]] && rc=0
  shopt -u nocasematch
  return "$rc"
}

# Sets BUMP (major|minor|patch|none) and REASON ("<sha> <title>") from the
# commits since TAG, newest first, like svu.
classify() {
  local range=HEAD rec sha msg title body
  local minor_reason="" patch_reason=""
  BUMP=none REASON=""
  [[ -n "$TAG" ]] && range="refs/tags/${TAG}..HEAD"
  git rev-parse --verify --quiet HEAD >/dev/null || return 0

  while IFS= read -r -d '' rec; do
    rec="${rec#$'\n'}"
    sha="${rec%%$'\n'*}"
    msg="${rec#*$'\n'}"
    title="${msg%%$'\n'*}"
    body=""
    [[ "$msg" == *$'\n'* ]] && body="${msg#*$'\n'}"

    if [[ "$body" =~ $breaking_body_re ]] || title_matches "$title" "$breaking_title_re"; then
      BUMP=major REASON="${sha} ${title}"
      return 0
    fi
    if [[ -z "$minor_reason" ]] && title_matches "$title" "$feature_title_re"; then
      minor_reason="${sha} ${title}"
    fi
    if [[ -z "$patch_reason" ]] && title_matches "$title" "$patch_title_re"; then
      patch_reason="${sha} ${title}"
    fi
  done < <(git -c log.showSignature=false log --no-decorate --no-color -z --format='%H%n%B' "$range")

  if [[ -n "$minor_reason" ]]; then
    BUMP=minor REASON="$minor_reason"
  elif [[ -n "$patch_reason" ]]; then
    BUMP=patch REASON="$patch_reason"
  fi
}

# Sets NEXT and EXPLAIN.
compute_next() {
  classify
  local major=$MAJOR minor=$MINOR patch=$PATCH
  EXPLAIN=""
  case "$BUMP" in
    major)
      if (( major == 0 )); then
        EXPLAIN="found major change, but 'keep v0' is set: ${REASON}"
        minor=$((minor + 1)) patch=0
      else
        EXPLAIN="found major change: ${REASON}"
        major=$((major + 1)) minor=0 patch=0
      fi
      ;;
    minor)
      EXPLAIN="found minor change: ${REASON}"
      minor=$((minor + 1)) patch=0
      ;;
    patch)
      EXPLAIN="found patch change: ${REASON}"
      # A pre-release such as 1.0.0-rc.1 patches to 1.0.0.
      [[ -n "$PRE" ]] || patch=$((patch + 1))
      ;;
  esac
  NEXT="${major}.${minor}.${patch}"
}

main() {
  local cmd="${1:-next}"
  case "$cmd" in
    next|current|base|tag|explain) ;;
    *)
      echo "Usage: next-version.sh [next|current|base|tag|explain]" >&2
      exit 1
      ;;
  esac
  if ! git rev-parse --git-dir >/dev/null 2>&1; then
    echo "next-version: not a git repository" >&2
    exit 1
  fi

  TAG="$(latest_tag)"
  parse_current

  case "$cmd" in
    base) printf '%s\n' "$TAG" ;;
    current) printf '%s.%s.%s%s%s\n' "$MAJOR" "$MINOR" "$PATCH" "$PRE" "$META" ;;
    next) compute_next; printf '%s\n' "$NEXT" ;;
    tag) compute_next; printf 'v%s\n' "$NEXT" ;;
    explain) compute_next; [[ -z "$EXPLAIN" ]] || printf '%s\n' "$EXPLAIN" ;;
  esac
}

main "$@"
