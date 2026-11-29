#!/usr/bin/env bash
# The required gate. See docs/verification.md.
set -euo pipefail
cd "$(dirname "$0")/.."

manifest=ext/jira/Cargo.toml

cargo fmt --manifest-path "$manifest" -- --check
cargo clippy --manifest-path "$manifest" --all-targets --locked -- -D warnings
nsh check

# `nsh build` exits 0 when it prints warnings, such as an unknown class, a
# destructured prop or an ignored theme. Each one is a bug, so fail on them.
build_log="$(mktemp)"
trap 'rm -f "$build_log"' EXIT
nsh build 2>&1 | tee "$build_log"
if grep -Eq '(^|[[:space:]])warn(ing)?([[:space:]]|:)' "$build_log"; then
  echo "error: nsh build printed warnings (see above)" >&2
  exit 1
fi

# `nsh test` with no path also runs the test files under probes/, which need
# their own app and environment. So run ext/jira's Rust tests and the root's
# test files by name, then each probe's own gate.
cargo test --manifest-path "$manifest" --locked
# A failed `find` or an empty list must fail the gate, so run `find` on its own.
test_files="$(find . \( -path ./probes -o -path ./.nsh -o -path ./.worktrees -o -name target \) -prune -o \
  \( -name '*.test.ts' -o -name '*.test.tsx' \) -print)"
if [ -z "$test_files" ]; then
  echo "error: no root test files found" >&2
  exit 1
fi
while IFS= read -r test_file; do
  nsh test "$test_file"
done <<< "$test_files"

probes/packaged/verify.sh
