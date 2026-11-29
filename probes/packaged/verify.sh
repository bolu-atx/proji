#!/usr/bin/env bash
# The gate for the packaged-app probe. scripts/verify.sh calls it.
# The probe is its own NSH app, so the root commands do not cover it.
set -euo pipefail
cd "$(dirname "$0")"

manifest=ext/probe/Cargo.toml

cargo fmt --manifest-path "$manifest" -- --check
cargo clippy --manifest-path "$manifest" --all-targets --locked -- -D warnings
nsh check

# Same rule as the root gate: `nsh build` warnings are bugs.
build_log="$(mktemp)"
work="$(mktemp -d)"
trap 'rm -rf "$build_log" "$work"' EXIT
nsh build 2>&1 | tee "$build_log"
if grep -Eq '(^|[[:space:]])warn(ing)?([[:space:]]|:)' "$build_log"; then
  echo "error: probe nsh build printed warnings (see above)" >&2
  exit 1
fi

# `nsh test` with a file name does not run the crate's Rust tests.
cargo test --manifest-path "$manifest" --locked

# Each test file runs on its own, because the folder variables differ:
# - storage.test.tsx runs the real Rust code on temporary folders.
# - Every other file runs with both variables unset, so that none of them can
#   reach a real folder. refusal.test.tsx needs them unset. The keychain is
#   faked in every file (open-probe.ts). No test uses the real keychain.
test_files="$(find . -maxdepth 1 \( -name '*.test.ts' -o -name '*.test.tsx' \) -print | sed 's|^\./||' | sort)"
if [ -z "$test_files" ]; then
  echo "error: no probe test files found" >&2
  exit 1
fi
while IFS= read -r file; do
  if [ "$file" = storage.test.tsx ]; then
    PROJI_DATA_DIR="$work/proji-probe-data" PROJI_CONFIG_DIR="$work/proji-probe-config" nsh test "$file"
  else
    env -u PROJI_DATA_DIR -u PROJI_CONFIG_DIR nsh test "$file"
  fi
done <<< "$test_files"
