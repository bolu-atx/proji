# Verification

Work is done when the required checks pass and the report says what was run
and seen. Passing tests alone do not prove a visual or live-Jira change.

## Setup

You need macOS 14 or later, NSH 0.7.2 and rustup. `rust-toolchain.toml` sets
the Rust version, and `nsh.json` rejects other NSH versions. The first run
needs network access to download dependencies.

```bash
nsh --version                       # nsh 0.7.2
rustc --version                     # rustc 1.100.0, from the repo root
```

## Required gate

Run this after every code or configuration change:

```bash
./scripts/verify.sh
```

It stops at the first failure:

| Step | Catches |
| --- | --- |
| `cargo fmt --check` | Rust formatting |
| `cargo clippy -D warnings` | Rust errors and lints |
| `nsh check` | TypeScript errors, including wrong calls to Rust |
| `nsh build`, with no warnings | Plain text in a `View`, missing assets, unknown classes, destructured props, undocumented Rust exports and an ignored theme. `nsh build` succeeds even with warnings, so the script makes them fail |
| `cargo test` for `ext/jira`, then `nsh test` for each root test file | Headless UI test failures and `ext/jira` Rust test failures. Plain `nsh test` also runs the files under `probes/`, which need their own app, so the script names the root files |
| `probes/packaged/verify.sh` | The same checks for the packaged-app probe: format, Clippy, `nsh check`, `nsh build` with no warnings, Rust tests and each headless test file. See [Probes](#probes) |

`--locked` makes Clippy fail if `Cargo.lock` is out of date. `nsh check` does not
run Clippy. There is no TypeScript linter or formatter yet. There is no CI yet,
so run the gate locally.

On 2026-11-28, we broke one thing at a time to test the gate. It failed for
Rust formatting, a Clippy lint, a type error, a UI test, a Rust test and a
wrong NSH version. We then did the same for each of these `nsh build` warnings:
an unknown class, destructured props, an undocumented export and an ignored
theme. The gate passed after all the files were restored. If you change
`verify.sh`, repeat this for each step you change.

## Which checks to run

| Change | Run |
| --- | --- |
| Docs only | Check links, and run any command you changed |
| Rust logic | Gate, with a Rust test |
| TSX behavior | Gate, with a headless UI test |
| Layout, theme or visible state | Gate and visual check |
| Action or shortcut | Gate, tests from [shortcuts.md](shortcuts.md) and interaction check |
| Focus or mouse | Gate and interaction check |
| TSX/Rust boundary | Gate, with a UI test that calls the real Rust code |
| Jira client, store or sync | Gate and data checks |
| NSH, dependencies, keychain or app identity | Gate, visual check and package check |
| Performance | Gate and a before/after measurement |

For a bug fix, first write a test that fails because of the bug.

## Headless UI tests

**Always set the platform and size.** Without them, NSH tests run as a 390x844
iPhone:

```tsx
const app = await open("./App.tsx", { platform: "macos", width: 1280, height: 800 });
```

- Find controls by `testID`, for example `id:core-version`. Check visible text
  with `app.texts()`.
- Wait for a result with `waitFor`, not for a fixed time. Before you press keys,
  wait until the app is ready and has focus. Use the `clock` option for timers.
- Some mistakes pass every tool. Check the list in
  [nsh.md](nsh.md#tsx-mistakes-to-avoid), and look at the app.
- NSH can replace native modules with fakes through the `modules` option
  (headless only). Use fakes for UI states that are hard to create. Keep at
  least one test that calls the real Rust code for each exported feature.
- NSH ignores a theme file with the wrong structure and only prints a warning.
  The `nsh build` step now fails on it. A test also in `App.test.tsx` checks the background in both themes. If you
  change `background`, update the test. Check that new tokens appear in
  `.nsh/types/nsh/tokens.d.ts`.
- Do not use an empty `app.accessibility()` result as proof of anything. It
  returned no children for the current app, even though its text was visible.

## Visual check

Headless tests cannot take screenshots. This command opens a real macOS window
and takes one in each theme. It does not take keyboard focus.

```bash
out="$(mktemp -d)"
for scheme in light dark; do
  echo "await app.setViewport(1280, 800); await app.setColorScheme('$scheme'); await app.screenshot('$out/$scheme.png')" \
    | nsh test App.tsx --target macos
done
echo "$out"
```

`setViewport` is required here too. Without it, the window is phone-sized.

1. Open both images. A saved file does not prove that the screen is right.
2. Check alignment, clipping, contrast, the selected item and the focus
   indicator.
3. Check each state you changed: loading, empty, error, stale and long text.
4. For layout changes, repeat at 1000x640, the smallest supported size.
5. Compare the result with [design.md](design.md).

**Limit:** NSH may warn `screenshot drawn in process, which differs from the
screen`. It did when we set this up. Such an image can check layout, text and
app colors. It does not prove how the title bar, system materials or
window-server effects look. For those, look at the running app or ask the user
to check it. Report the warning.

Use mock data in screenshots. Never capture real Jira data.

## Interaction check

Add a headless test for each changed action. Then use the real window:

```bash
nsh run --background
```

This command keeps running. Stop it when you finish. To send scripted input to
a real window, pipe steps such as `await app.press("id:...")` into
`nsh test App.tsx --target macos`.

Check each changed action with the keyboard, the mouse and, once it exists, the
palette. Check that the app shows the correct shortcut for it. Check that
single-key shortcuts do not fire while the user types. Check that focus returns
to the right place after a dialog closes. If you cannot operate the running
app, say so and ask the user to check it.

## Data checks

**Not available yet.** Build these with the first client, store and sync work.
Follow ghit's two test layers. Neither layer calls live Jira.

1. **Rust unit tests** use inline JSON. They cover JQL, parsing, mapping, auth
   and rich text. Copy ghit's tests with the code. Use temporary databases, and
   control time instead of waiting.
2. **End-to-end tests** run the app with its real Rust core against a local
   mock Jira server. ghit drives its terminal UI. We use `nsh test` instead. Do
   not replace the `jira` module with a fake in these tests.

Adapt `../ghit/scripts/e2e/mock_jira.py` and `fixtures/jira-default.json`. Keep
these parts of ghit's setup:

- The server uses a free local port and writes it to a port file.
- `JIRA_API_BASE` points the app at the server. `JIRA_API_TOKEN` holds the
  fixture's fake token. Our Rust core must support both. Set both in every
  end-to-end run, so that a real token is never used.
- Each scenario gets its own config and data folders. ghit uses
  `XDG_CONFIG_HOME` and `XDG_DATA_HOME`. Our core needs an equivalent.
- Fixture times such as `@now-3h` stay current.
- An unknown request fails the scenario. ghit's `run.sh` checks this for its
  GitHub mock. Our runner must check it for the Jira mock too.
- Each scenario has its own log. The runner stops the server when it exits.

Add the end-to-end runner to `verify.sh` when the first scenario exists. Check
that a broken scenario makes the gate fail.

ghit's mock cannot test all of our sync rules. Add these parts when a story
needs them:

- More than one project. ghit's fixture has one.
- Parents, issue type levels, and links between projects. ghit's fixture has
  links, but no parents or levels.
- Start and due dates, a list of fields with duplicate names, search results
  that are out of date, and `reconcileIssues`.
- Numeric issue IDs that stay the same when a key changes. The mock uses the
  key when a fixture has no ID.
- Data that changes between syncs and between pages, and lookup by ID. ghit's fixture is loaded once.
- Real delta results. The mock returns the same pages for full and delta sync.
- 403, 429 with `Retry-After`, timeouts, bad JSON and a failure on page 2.

| Area | Cases to test |
| --- | --- |
| Client | Multiple pages, 401, 403, 404, 429 with `Retry-After`, timeout, bad JSON, retry limit |
| Store | New database, migration, rollback, reads during a write |
| Delta sync | Overlap without duplicates; no removals |
| Full sync | Looks up missing issues by ID after every page succeeds. Removes only confirmed ones. Keeps an issue if its lookup fails, or if it was missed because data changed between pages |
| Failed sync | A failure on page 2 changes neither the issues nor the sync time |
| Moves | A new key with the same ID updates one row |
| Refresh | Repeated `Cmd+R` during a delta queues one full sync and obeys the rate limit |
| Secrets | Tokens do not appear in errors, logs, SQLite or NSH `Storage` |

Each sync rule in [architecture.md](architecture.md) needs at least one test.
Also cover the cases in [relationships.md](relationships.md#tests) and
[timeline.md](timeline.md#tests).

For Rust tests that need the whole UI, use `nsh_testing::Headless`. See
`rust-testing.md` in the NSH guides. Put shared test code in
`ext/jira/tests/common/mod.rs`. Use a different temporary folder for each test.

## Live Jira

Live Jira is not part of verification. ghit's Jira tests do not use it either.
The mock cannot prove that a real site behaves the same way, so do not claim
that the app works with live Jira based on these tests. If the user asks for a
live check, follow the rules in [AGENTS.md](../AGENTS.md). Use a separate
database. Report only counts and results.

## Package check

```bash
nsh package --target macos
codesign -dv .nsh/out/proji.app
```

This builds an ad hoc signed app. We have tested the build and read its
signature, but we have not launched the packaged app. Building it does not
prove that it works, so launch it and check the changed behavior. Keychain
access can depend on app identity and signing, so test it in the packaged app,
not only with `nsh run`.

`PROJI_DATA_DIR` and `PROJI_CONFIG_DIR` choose the data and config folders
(`ext/jira/src/folders.rs`). Setting only `XDG_*` is not enough: the Rust `dirs`
crate ignores it on macOS. A variable that is set but unusable is an error. It
never falls back to the normal folder. Launch every data-saving test build with
both variables set to temporary folders. Never launch one with the user's real
data. The normal app does not save any data yet.

## Probes

A probe is test code in its own NSH app under `probes/`, so that it never ships
in the normal app. The root commands do not cover a probe, so it has its own
`verify.sh`, and `scripts/verify.sh` calls it.

- A nested app works. Its `nsh.json` may use `"theme": "../../theme.json"`, and
  `.nsh/` and `.nsh/types/` appear inside the probe's folder. Run `nsh check`,
  `nsh build`, `nsh test` and `nsh package --target macos` from that folder.
- Root `nsh check` and `nsh test` do not skip a nested app. Root `tsconfig.json`
  excludes `probes`. The root gate names its own test files.
- A probe uses `ext/jira` code through a Cargo path dependency. That does not
  register the `jira` module in the probe. Only crates listed in `nsh.json`
  register.
- `probes/packaged` has headless tests for the Rust folder rules, SQLite,
  the keychain seam and shortcut sequences. It fakes the keychain in every test.
  Only a person can check the real keychain, the packaged app and a real
  window. Its manual steps are on GitHub issue #3.

## Performance check

**Not available yet.** We need a 5,000-issue fixture and a repeatable way to
measure the targets in [vision.md](vision.md). Use a packaged release build for
final results, with no other builds or agents running.

Also add benchmarks that print their times and fail if they exceed a loose time
limit. Keep them out of the normal gate, so that a slow computer does not fail
it. nsvim's `tests/flows_bench.rs` is an example. Headless times do not include
drawing on the screen, so they cannot prove that a target was met.

Report the Mac model, data size, number of runs, median and slowest result. Do
not use debug timings to claim that a target was met.

## Reporting

```
Changed:     what is different for the user
Gate:        command and result
Other:       each other check, with what you saw
Not checked: what you skipped, and why
```

- Report only checks that you ran on the final version of the code.
- Include the important output from any failure. Do not hide a failed check by
  running it again. If it passes only sometimes, report it as flaky.
- When you use another agent, read its diff and run the gate yourself. Its
  report is not proof.
- Do not weaken or remove a test to make the gate pass. If the expected
  behavior changed, update the test and explain why.
