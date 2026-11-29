#!/usr/bin/env bash
# The required gate. See docs/verification.md.
set -euo pipefail
cd "$(dirname "$0")/.."

manifest=ext/jira/Cargo.toml

cargo fmt --manifest-path "$manifest" -- --check
cargo clippy --manifest-path "$manifest" --all-targets -- -D warnings
nsh check
nsh test # also runs the Rust tests in ext/jira
