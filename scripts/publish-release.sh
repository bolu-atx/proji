#!/usr/bin/env bash
# Makes a draft GitHub release of proji from this Mac (story 6.7). It stops at the draft: a person
# reads it and publishes it.
#
#   scripts/publish-release.sh X.Y.Z TLDR_FILE
#
# TLDR_FILE holds a short Markdown summary, for people, of what changed. In order, it checks that
# this is a clean main that equals origin/main and that vX.Y.Z is new, runs the gate and
# scripts/release.sh, writes dist/notes.md (the summary, the install text, then
# scripts/release-changes.sh), pushes the tag vX.Y.Z and creates the draft with the zip and its
# .sha256. It never opens the app.
set -euo pipefail
cd "$(dirname "$0")/.."

version="${1:-}"
tldr="${2:-}"
if ! [[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || [ -z "$tldr" ]; then
  echo "usage: scripts/publish-release.sh X.Y.Z TLDR_FILE" >&2
  exit 2
fi
if [ ! -s "$tldr" ]; then
  echo "error: the summary file $tldr is missing or empty" >&2
  exit 1
fi
tag="v$version"

[ "$(git rev-parse --abbrev-ref HEAD)" = main ] || { echo "error: not on main" >&2; exit 1; }
[ -z "$(git status --porcelain)" ] || { echo "error: the checkout has changes" >&2; exit 1; }
git fetch -q origin main --tags
[ "$(git rev-parse HEAD)" = "$(git rev-parse origin/main)" ] || {
  echo "error: main is not the same as origin/main" >&2
  exit 1
}
if git rev-parse -q --verify "refs/tags/$tag" >/dev/null || git ls-remote --exit-code --tags origin "$tag" >/dev/null; then
  echo "error: the tag $tag already exists" >&2
  exit 1
fi
gh auth status >/dev/null

./scripts/verify.sh
scripts/release.sh "$version"

zip="dist/proji-$version-macos-arm64.zip"
install_text="$(cat dist/notes.md)"
{
  echo "## TL;DR"
  echo
  cat "$tldr"
  echo
  echo "## Install"
  echo
  echo "$install_text"
  echo
  scripts/release-changes.sh HEAD
} > dist/notes.md

git tag "$tag"
git push -q origin "$tag"
gh release create "$tag" --draft --verify-tag --title "proji $version" \
  --notes-file dist/notes.md "$zip" "$zip.sha256"
