#!/usr/bin/env bash
# The required gate. See docs/verification.md.
set -euo pipefail
self="$(cd "$(dirname "$0")" && pwd)/$(basename "$0")"
cd "$(dirname "$0")/.."

# Every step below can run app code (`nsh test`, `cargo test`), and the app runs `Setup.check()` when
# it starts: that can read the user's real settings and credentials.json (the token file) and call their Jira site. So the whole
# gate runs with new empty PROJI_CONFIG_DIR and PROJI_DATA_DIR folders, JIRA_API_BASE set to a loopback
# address with nothing on it, and no other JIRA_*, ATLASSIAN_* or PROJI_* variable. If the shell does not
# already have exactly these settings, the gate starts itself again under scripts/safe-env.sh, which
# sets them, stops (exit 97) if it cannot clear the old ones, and removes its folders when the gate ends.
# probes/packaged/verify.sh and scripts/e2e/run.sh set their own values below this. See
# docs/verification.md for how to prove that this stops the gate.
if ! scripts/safe-env.sh --check; then
  if [ -n "${SAFE_ENV_ACTIVE:-}" ]; then
    echo "error: the safe settings are not in place, so the gate did not start" >&2
    exit 97
  fi
  exec scripts/safe-env.sh "$self" "$@"
fi

# Only the shortcut code (src/shortcuts/) uses NSH's `keymap`. Components get key labels from
# src/shortcuts/labels.ts. A test file cannot read source files (`nsh.json` grants no `fs.read`),
# so the gate greps for the word, which also catches aliases, `keymap?.bind`, destructuring and
# calls split over two lines. It runs first: it is fast. A grep error (exit above 1) fails too.
grep_status=0
matches="$(grep -rlw keymap --include='*.ts' --include='*.tsx' . \
  --exclude-dir=probes --exclude-dir=.nsh --exclude-dir=node_modules --exclude-dir=target --exclude-dir=.worktrees)" || grep_status=$?
if [ "$grep_status" -gt 1 ]; then
  echo "error: the keymap check could not run (grep exit $grep_status)" >&2
  exit 1
fi
grep_status=0
stray="$(printf '%s\n' "$matches" | grep -Ev '^(\./)?src/shortcuts/')" || grep_status=$?
if [ "$grep_status" -gt 1 ]; then
  echo "error: the keymap check could not run (grep exit $grep_status)" >&2
  exit 1
fi
if [ -n "$stray" ]; then
  echo "error: only src/shortcuts/ may use keymap. Found it in:" >&2
  echo "$stray" >&2
  exit 1
fi

# Only src/setup/open-app.ts may open the real App.tsx: it replaces `Setup.check`. A grep cannot tell
# which paths a call opens, so a script reads the files. It fails on any other way to open App.tsx,
# and on a crash. It runs no app code.
if ! python3 -I scripts/check-app-opens.py; then
  echo "error: the App.tsx open check failed (see above)" >&2
  exit 1
fi

manifest=ext/jira/Cargo.toml
# probes/ holds technical tests. Each probe is its own NSH app with its own Rust crates and
# Cargo.lock files, so the gate checks each one by itself.
probe_manifests=(probes/fixture/Cargo.toml probes/list/ext/list-native/Cargo.toml probes/timeline/ext/timeline-native/Cargo.toml)

cargo fmt --manifest-path "$manifest" -- --check
cargo clippy --manifest-path "$manifest" --all-targets --locked -- -D warnings
for probe in "${probe_manifests[@]}"; do
  cargo fmt --manifest-path "$probe" -- --check
  cargo clippy --manifest-path "$probe" --all-targets --locked -- -D warnings
done
nsh check # tsconfig.json leaves probes/ out: their native modules have no types here
nsh check probes/list
nsh check probes/timeline
# tests/e2e is a test-only app for scripts/e2e/run.sh. It calls the real `jira` module.
nsh check tests/e2e

# `nsh build` exits 0 when it prints warnings, such as an unknown class, a
# destructured prop or an ignored theme. Each one is a bug, so fail on them.
build_log="$(mktemp)"
trap 'rm -f "$build_log"' EXIT
nsh build 2>&1 | tee "$build_log"
# Without -o, `nsh build` writes to .nsh/out in the current folder, which is the root app's.
nsh build probes/list -o probes/list/.nsh/out 2>&1 | tee -a "$build_log"
nsh build probes/timeline -o probes/timeline/.nsh/out 2>&1 | tee -a "$build_log"
nsh build tests/e2e -o tests/e2e/.nsh/out 2>&1 | tee -a "$build_log"
if grep -Eq '(^|[[:space:]])warn(ing)?([[:space:]]|:)' "$build_log"; then
  echo "error: nsh build printed warnings (see above)" >&2
  exit 1
fi

# Rust tests. `nsh test <file>` does not run them, so run them here.
cargo test --manifest-path "$manifest" --locked
for probe in "${probe_manifests[@]}"; do
  cargo test --manifest-path "$probe" --locked
done

# UI tests. A bare `nsh test` also finds the test files under probes/ and runs them in the root
# app's runner, which has no probe crates, so run the root's files and the probes' files
# separately, each in its own runner.
# `native/` holds macOS-only screenshot scripts. They are `.test.` files so that
# `nsh test --target macos` runs them, but the gate skips them here: they need a
# real window and never run headless.
root_tests="$(find . \( -path ./probes -o -path ./tests/e2e -o -path ./native -o -path ./.nsh -o -path ./.worktrees -o -name node_modules -o -name target \) -prune -o \
  \( -name '*.test.ts' -o -name '*.test.tsx' \) -print)"
if [ -z "$root_tests" ]; then
  echo "error: found no UI test files outside probes/" >&2
  exit 1
fi
while IFS= read -r file; do
  nsh test "$file"
done <<<"$root_tests"
# probes/list/bench/ is not in the gate: it takes timings. See the comment in its file.
for file in probes/list/tests/*.test.tsx; do
  nsh test "$file"
done
# The gate runs probes/timeline's tests like probes/list's.
for file in probes/timeline/tests/*.test.tsx; do
  nsh test "$file"
done

# This probe needs its own folders and environment, so it has its own gate.
probes/packaged/verify.sh

# End-to-end tests: the real Rust core against a local mock Jira. The runner gives each
# scenario its own folders, and fails on an unknown mock request, a leaked token, or if it finds
# no scenario. scripts/e2e/must-fail/ holds scenarios that must fail: they are not run here.
# See docs/verification.md for the commands that prove it.
bash -n scripts/e2e/run.sh
bash -n scripts/safe-env.sh
bash -n scripts/local-jira.sh
bash -n scripts/install-nsh.sh
bash -n scripts/release.sh
bash -n scripts/release-changes.sh
bash -n scripts/publish-release.sh
python3 -c "import ast,sys; ast.parse(open(sys.argv[1]).read())" scripts/e2e/mock_jira.py
python3 -c "import ast,sys; ast.parse(open(sys.argv[1]).read())" scripts/e2e/mock_boards.py
python3 -c "import ast,sys; ast.parse(open(sys.argv[1]).read())" scripts/e2e/mock_devstatus.py
python3 -c "import ast,sys; ast.parse(open(sys.argv[1]).read())" scripts/e2e/mock_older.py
python3 -c "import ast,sys; ast.parse(open(sys.argv[1]).read())" scripts/e2e/mock_search.py
python3 -c "import ast,sys; ast.parse(open(sys.argv[1]).read())" scripts/e2e/mock_times.py
python3 -c "import ast,sys; ast.parse(open(sys.argv[1]).read())" scripts/e2e/mock_pulls.py
python3 -c "import ast,sys; ast.parse(open(sys.argv[1]).read())" scripts/e2e/mock_writes.py
python3 -c "import ast,sys; ast.parse(open(sys.argv[1]).read())" scripts/e2e/mock_writes_fields.py
python3 -c "import ast,sys; ast.parse(open(sys.argv[1]).read())" scripts/e2e/mock_writes_parent.py
python3 -c "import ast,sys; ast.parse(open(sys.argv[1]).read())" scripts/e2e/mock_writes_test.py
python3 -c "import ast,sys; ast.parse(open(sys.argv[1]).read())" scripts/check-app-opens.py
python3 -c "import ast,sys; ast.parse(open(sys.argv[1]).read())" scripts/local-jira-prep.py
python3 -c "import ast,sys; ast.parse(open(sys.argv[1]).read())" scripts/make-icon.py
python3 -c "import ast,sys; ast.parse(open(sys.argv[1]).read())" scripts/check-bundle.py
python3 -c "import ast,sys; ast.parse(open(sys.argv[1]).read())" scripts/check-bundle-test.py
python3 -c "import ast,sys; ast.parse(open(sys.argv[1]).read())" scripts/e2e/make-demo-fixture.py
python3 -m json.tool scripts/e2e/fixtures/jira-full.json >/dev/null
# The demo fixture must be exactly what its script makes from jira-full.json.
demo_check="$(mktemp)"
python3 -I scripts/e2e/make-demo-fixture.py scripts/e2e/fixtures/jira-full.json "$demo_check" >/dev/null
cmp -s "$demo_check" scripts/e2e/fixtures/jira-demo.json || { rm -f "$demo_check"; echo "jira-demo.json is out of date: run scripts/e2e/make-demo-fixture.py" >&2; exit 1; }
rm -f "$demo_check"
scripts/e2e/run.sh
