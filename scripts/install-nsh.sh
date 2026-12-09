#!/usr/bin/env bash
# Installs the NSH that nsh.json pins, for CI (story 6.7). macOS on Apple silicon only.
#
#   scripts/install-nsh.sh [DIR]
#
# Downloads nsh-macos-arm64.tar.gz of that release from GitHub, checks it against the SHA-256 below
# (kept here, not taken from the download's own .sha256), and unpacks it whole into DIR (default
# ~/.nsh): nsh finds its runtimes next to bin/nsh. It prints the bin folder to add to PATH. When NSH
# is upgraded, change PINNED_VERSION and PINNED_SHA256 in the same change as nsh.json.
set -euo pipefail
cd "$(dirname "$0")/.."

PINNED_VERSION=0.8.0
PINNED_SHA256=b1e2c66a6bc33ccfc46d32fddf1ff7c28afa4cb77634524b5e614a0cbb6d2dd9
asset=nsh-macos-arm64.tar.gz

wanted="$(python3 -I -c 'import json,sys; print(json.load(open(sys.argv[1]))["nsh"].lstrip("="))' nsh.json)"
if [ "$wanted" != "$PINNED_VERSION" ]; then
  echo "error: nsh.json pins NSH $wanted, but this script pins $PINNED_VERSION. Update both together." >&2
  exit 1
fi
if [ "$(uname -s)/$(uname -m)" != Darwin/arm64 ]; then
  echo "error: this script installs NSH for macOS on Apple silicon only" >&2
  exit 1
fi

dir="${1:-$HOME/.nsh}"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
curl -fsSL --retry 3 -o "$work/$asset" "https://github.com/longbridge/nsh/releases/download/v$PINNED_VERSION/$asset"
echo "$PINNED_SHA256  $work/$asset" | shasum -a 256 -c - >/dev/null || {
  echo "error: the checksum of $asset does not match the pinned one" >&2
  exit 1
}
mkdir -p "$work/x"
tar -xzf "$work/$asset" -C "$work/x"
nsh_bin="$(find "$work/x" -type f -name nsh -perm -u+x -path '*/bin/*' | head -n 1)"
if [ -z "$nsh_bin" ]; then
  echo "error: found no bin/nsh in $asset" >&2
  exit 1
fi
root="$(dirname "$(dirname "$nsh_bin")")"
rm -rf "$dir"
mkdir -p "$(dirname "$dir")"
mv "$root" "$dir"
got="$("$dir/bin/nsh" -V)"
case "$got" in
  "nsh $PINNED_VERSION "*) ;;
  *) echo "error: installed '$got', expected nsh $PINNED_VERSION" >&2; exit 1 ;;
esac
echo "$dir/bin"
