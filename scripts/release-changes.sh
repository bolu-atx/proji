#!/usr/bin/env bash
# Prints, as Markdown, what went into a release: the pull requests merged into main and the
# commits since the last vX.Y.Z tag (all history if there is none), up to REF.
#
#   scripts/release-changes.sh [REF]     # REF defaults to HEAD
#
# It reads only local git history. GitHub's merge commits name each pull request and its title;
# for a merge with no title, it uses the subject of the pull request's last commit.
set -euo pipefail
cd "$(dirname "$0")/.."

ref="${1:-HEAD}"
since="$(git describe --tags --abbrev=0 --match 'v[0-9]*.[0-9]*.[0-9]*' "$ref" 2>/dev/null || true)"
range="$ref"
[ -n "$since" ] && range="$since..$ref"

echo "## Pull requests"
echo
git log --first-parent --merges --format='%H%x1f%s%x1f%b%x1e' "$range" | python3 -I -c '
import re, subprocess, sys
for entry in sys.stdin.read().split("\x1e"):
    if not entry.strip():
        continue
    sha, subject, body = entry.strip("\n").split("\x1f", 2)
    m = re.match(r"Merge pull request #(\d+) from ", subject)
    if m:
        # A merge with no title: use the last commit of the pull request instead.
        title = body.strip().splitlines()[0] if body.strip() else subprocess.run(
            ["git", "log", "-1", "--format=%s", sha + "^2"], capture_output=True, text=True, check=True).stdout.strip()
        print(f"- #{m.group(1)} {title}")
'
echo
count="$(git rev-list --count --no-merges "$range")"
echo "<details><summary>Commits ($count${since:+ since $since})</summary>"
echo
git log --no-merges --format='- %h %s' "$range"
echo
echo "</details>"
