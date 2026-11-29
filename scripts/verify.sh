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

nsh test # also runs the Rust tests in ext/jira
