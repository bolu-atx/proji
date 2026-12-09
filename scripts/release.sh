#!/usr/bin/env bash
# Builds a release of proji for macOS on Apple silicon (story 6.7), on this Mac.
#
#   scripts/release.sh VERSION [BUILD]
#
# VERSION must equal nsh.json's "version" (raise it in a pull request, then tag vVERSION).
# BUILD (default nsh.json's "build") is the bundle's build number.
# Writes, in dist/: proji-VERSION-macos-arm64.zip (the app, ad hoc signed, zipped with ditto so the
# signature stays), its .sha256, and notes.md, the text of the GitHub release. It checks the bundle with scripts/check-bundle.py before zipping.
# It never opens the app.
set -euo pipefail
cd "$(dirname "$0")/.."

version="${1:-}"
if ! [[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "usage: scripts/release.sh X.Y.Z [BUILD]" >&2
  exit 2
fi
read -r app_version app_build < <(python3 -I -c 'import json,sys; d=json.load(open(sys.argv[1])); print(d["version"], d.get("build", 1))' nsh.json)
if [ "$version" != "$app_version" ]; then
  echo "error: the release is $version, but nsh.json's version is $app_version" >&2
  exit 1
fi
build="${2:-$app_build}"
if ! [[ "$build" =~ ^[0-9]+$ ]]; then
  echo "error: the build must be a whole number, not '$build'" >&2
  exit 2
fi

out=.nsh/release
rm -rf "$out" dist
mkdir -p dist
nsh package --target macos --arch arm64 --build "$build" -o "$out"
app="$out/proji.app"
if [ ! -d "$app" ]; then
  echo "error: nsh package wrote no $app" >&2
  exit 1
fi
lipo -archs "$app/Contents/MacOS/proji" | grep -qx arm64 || {
  echo "error: the program is not arm64 only: $(lipo -archs "$app/Contents/MacOS/proji")" >&2
  exit 1
}
codesign --verify --deep --strict "$app"
python3 -I scripts/check-bundle.py "$app"

zip="proji-$version-macos-arm64.zip"
ditto -c -k --keepParent "$app" "dist/$zip"
(cd dist && shasum -a 256 "$zip" > "$zip.sha256")
cat > dist/notes.md <<NOTES
proji $version for macOS 14 or later on Apple silicon (arm64). There is no Intel build.

**Install:** download \`$zip\`, unzip it and move \`proji.app\` to Applications.

This build is signed ad hoc, not with an Apple Developer ID, and is not notarized. macOS blocks it on the first open. To open it, open proji once, then go to **System Settings > Privacy & Security** and choose **Open Anyway** for this app. A managed Mac may not allow this.

Check the download: \`shasum -a 256 -c $zip.sha256\`
NOTES
echo "dist/$zip"
