# Verification

Work is done when the required checks pass and the report says what was run
and seen. Passing tests alone do not prove a visual or live-Jira change.

## Setup

You need macOS 14 or later, NSH 0.8.0 and rustup. `rust-toolchain.toml` sets
the Rust version, and `nsh.json` rejects other NSH versions. The first run
needs network access to download dependencies.

```bash
nsh --version                       # nsh 0.8.0
rustc --version                     # rustc 1.100.0, from the repo root
```

## Required gate

The coordinator runs this at the end of each phase. During a phase, run only the
compile checks. See [coordination.md](coordination.md#when-tests-run):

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
| `cargo test` for `ext/jira`, then `nsh test` for each root test file | Headless UI test failures and `ext/jira` Rust test failures. `native/` is skipped: its `.test.` files need a real macOS window (`nsh test --target macos`) |
| The same steps for `probes/list` and `probes/fixture` | Format, Clippy, type check, build warnings, Rust tests and headless UI tests of each probe. See below |
| `probes/packaged/verify.sh` | The same checks for the packaged-app probe: format, Clippy, `nsh check`, `nsh build` with no warnings, Rust tests and each headless test file. See [Probes](#probes) |

A probe in `probes/` is its own NSH app with its own Rust crates. The root commands do not cover it, so
`scripts/verify.sh` runs each step again for it. It also runs the root's `nsh test` file by file: a bare
`nsh test` would find the probes' test files and run them in the root's runner, which has no probe
crates. `tsconfig.json` leaves `probes/` out of the root type check for the same reason.
`nsh build` and `nsh package` write to `.nsh/out` in the current folder, not in the app's folder, so
give a probe `-o`.

`--locked` makes Clippy fail if `Cargo.lock` is out of date. `nsh check` does not
run Clippy. There is no TypeScript linter or formatter yet. There is no CI,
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
| NSH, dependencies, token storage or app identity | Gate, visual check and package check |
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
    | scripts/safe-env.sh nsh test App.tsx --target macos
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

**These run in the gate.** The client, token, settings and
setup checks (2.3) and the store and first full sync (2.4) have Rust tests and end-to-end
scenarios. Stories 3.1 to 3.4 (delta sync, retries, removal, the queue for "sync now") have Rust tests and three
end-to-end scenarios. Follow ghit's two test layers. Neither layer calls live Jira.

1. **Rust unit tests** use inline JSON. They cover JQL, parsing, mapping, auth
   and rich text. Copy ghit's tests with the code. Use temporary databases, and
   control time instead of waiting.
2. **End-to-end tests** run the app with its real Rust core against a local
   mock Jira server. ghit drives its terminal UI. We use `nsh test` instead. Do
   not replace the `jira` module with a fake in these tests. Some of these tests (`tests/e2e/app-*.test.tsx`)
   open the real `App.tsx` and check what the setup screen draws from Rust's real result. They refuse to
   start outside `scripts/e2e/run.sh`: it sets `PROJI_E2E=1`, a variable that a test file can read.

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

`scripts/e2e/run.sh` is the runner, and `verify.sh` runs it last. It gives each scenario its own
temporary config and data folders, mock server (`scripts/e2e/mock_jira.py`, standard library only),
port and log. It sets `PROJI_CONFIG_DIR`, `PROJI_DATA_DIR`, `JIRA_API_BASE` and `JIRA_API_TOKEN`,
and removes every other `JIRA_*`, `ATLASSIAN_*` and `PROJI_*` variable. A scenario is a folder in
`scripts/e2e/scenarios/` with `scenario.conf`, `config.toml` and optional rules for the mock. Its
test is a file in `tests/e2e/`, a test-only NSH app that calls the real `jira` module and draws
what Rust returns. (A scenario may name a `client=` Python script instead. It sends requests that
the app cannot send, such as a wrong method.) The runner fails a scenario if:

- the test or client fails;
- the mock logs an unknown request. An unknown request is logged before the sign-in check. These
  are unknown: a path that is not a route, a query name that a route does not take (or a repeated
  one), any query string on a route that takes none, and a method that a route does not accept. The
  log never holds a query value;
- the fake token is in the nsh log, the mock log, the data folder or the config folder, in **any
  form** (`scripts/e2e/leaks.py`): plain, percent-encoded, and the Base64 of `email:token` for the
  fixture's email and the email in `config.toml`, standard and URL-safe, with and without padding.
  The failure names the form and the file, never a value. Each test also checks the UI text and
  NSH `Storage` for the same forms (`expectNoToken`);
- `config.toml` in the config folder differs from the scenario's input (the file is compared, not
  skipped). A scenario with `config=none` in `scenario.conf` has no config file at all, and the
  runner fails it if one appears;
- a `credentials.json` is in the scenario's input, or appears in the config folder during the run.
  A run that sets `JIRA_API_BASE` never reads that file (only `JIRA_API_TOKEN` counts), so it
  must not exist. The leak scan covers any such file too. The real-site path of the token file is
  tested in Rust only (`ext/jira/tests/credentials.rs`, `setup_check.rs`), and never uses the
  network;
- it finds no scenario at all.

The runner starts the mock server, `nsh test` and a watchdog each in its own process group. On
EXIT, INT, TERM and HUP it stops only those, by ID, and removes its temporary folder. The exit code
after a signal is 130 (INT), 143 (TERM) or 129 (HUP). It works with macOS Bash 3.2.

**The mock server for sync (stories 3.1 to 3.3).** `mock_jira.py` checks the WHOLE JQL for
both forms that a sync sends: the full one, and the delta one that adds `AND updated >= "-Dm"` (D from 9 up to
one day more). It filters by `updated` for a delta. `statuscategorychangedate` is in a reply only if the request
asked for it (only the removal lookup does). A rule may have `times: N` ("fail N times, then work") and `headers`
(`Retry-After`). `after_page` may insert, patch or remove an issue after a page, to change data between pages.
A fixture issue may be out of date for the search only: `search_hidden` (the search leaves it out, bulk fetch
has it) and `search_stale` (the search shows these fields changed back). `mutate` has the ops `patch` and `remove`.
Any other JQL or request is still an unknown request and fails the scenario. Scenarios: `sync-delta` (a delta
picks up an edit), `sync-retry-after` (a 429 with `Retry-After: 2`, then success), `sync-remove` (a removal that
bulk fetch confirms, and an out-of-date search that removes nothing). The Rust tests with the fake server in
`ext/jira/tests/common/fake_jira.rs` cover the rest (`api_retry.rs`, `sync_delta.rs`, `sync_remove.rs`,
`sync_schedule.rs`, `store_remove.rs`).

**Quick find and Jira search (stories 6.1 and 6.2).** Rust tests: `ext/jira/src/finder/tests.rs` (rows, texts, context
issues left out, 5,000 issues counted by rows), `ext/jira/tests/finder.rs` (one index for each revision and shared, a new revision, two searches
at once, nothing written) and `ext/jira/tests/engine_search.rs` (on request only, saved projects, pages, the 400 rule, special characters, every
error, 401, pause, account, site, hold and its sidebar text, the gate between two pages, one search at a time, cancel by new text, by closing the
window and by `stop`, nothing saved, saved and unsaved results). Headless: `src/find/find.test.tsx`, `jira-search.test.tsx` and
`find-actions.test.ts`. End to end: the scenario `find` (`find-first`, shutdown, `find-restart`): quick find offline after a first sync, and the
scenario `find-jira`, which presses "Search Jira" (`find-jira`): page 1 of a word search, the "load more" page, an issue that is not saved
(closed 150 days ago, so the sync leaves it out), and nothing written. `scripts/e2e/mock_search.py` answers that route: it accepts only
the two JQL forms above (`project IN (...) AND text ~ "..."` and the `key = "..." OR text ~ ...` one) with the field list and `maxResults`
that the app sends, and its page tokens (`find-<digest>-<page>`) only work for the same JQL, never for a sync's `page-N` and never the
other way around. Screenshots: `native/screenshots.test.tsx` ("find window").

**The relationships (story 4.2).** Rust tests: `ext/jira/tests/relations.rs` (every section and its order,
paths, loops, context and unavailable parents, counts, blockers, both directions, saved data winning, old link data,
the query plans, 500 children, a delta, no token or email) and `relations_load.rs` (loading an issue that a saved link names,
under the 4.1 rules). Headless: `src/issues/relations.test.tsx`, `relations-actions.test.ts` and `history.test.ts`.
End to end: the scenario `relations` (`relations-first`, shutdown, `relations-restart`) on the fixture `jira-multi.json`: it
follows a parent, a child and a blocker link into another project, goes back, and restarts with no server. Screenshots:
`native/screenshots.test.tsx` ("relationships").

**The mock server for the details (story 4.1).** Two more GET routes, by the issue's numeric ID
only: `/rest/api/3/issue/<ID>` (one query name: `fields`) and `/rest/api/3/issue/<ID>/comment` (the names `startAt`,
`maxResults` and `orderBy`, which must be `created`). Each name may appear once. A key (`/issue/APP-1`), another query
name and a repeated one are unknown requests and fail the scenario. A fixture issue may hold a `comments` list (raw
Jira comments) and extra `fields` (`description`, `priority`, `reporter`); `comment_page` (fixture level, default 100)
caps a page. Existing scenarios with a selected issue (`app-good`, `list-tree`) now send these requests when the pane
opens: the mock answers them, so they still pass. The scenario `details` (steps `details-first`, shutdown,
`details-restart`) reads one issue and two pages of comments through the real app, then restarts with no server and
shows the saved details, with Rust's offline sentence above them. The Rust tests are `ext/jira/tests/details_fetch.rs`,
`details_auto.rs` and `details_store.rs` (with the fake server in `tests/common/{fake_jira,details}.rs`) and the unit
tests in `src/detail_tests.rs`. The headless tests are `src/issues/details.test.tsx` and `src/ui/safe-link.test.ts`.
`native/screenshots.test.tsx` takes the states of the pane (it is not in the gate).

**The mock server's modules.** `mock_jira.py` owns the routes, the fixture and the scenario rules. The board, sprint and
board-issue routes are in `mock_boards.py`, the write routes in `mock_writes.py`, the remote text search in `mock_search.py`, the search for older done work in `mock_older.py`, and
the fixture's times (`@now-3h`, `@date+2`) in `mock_times.py`; `mock_jira.py` imports all four.

**The mock server for the boards and sprints (story 7.1).** Six GET routes live in
`scripts/e2e/mock_boards.py`, which `mock_jira.py` imports and calls; `mock_jira.py` owns no board route of its
own. The paths and the query names are the ones `ext/jira/src/boards.rs` and `ext/jira/src/boards/issues.rs`
send, and each name may appear once:

| Route | Query names |
| --- | --- |
| `/rest/agile/1.0/board` | `projectKeyOrId`, `startAt`, `maxResults` |
| `/rest/agile/1.0/board/<boardId>/configuration` | none |
| `/rest/agile/1.0/board/<boardId>/sprint` | `state`, `startAt`, `maxResults` |
| `/rest/software/1.0/board/<boardId>/issue` | `fields`, `maxResults`, then `nextPageToken` |
| `/rest/software/1.0/board/<boardId>/sprint/<sprintId>/issue` | `fields`, `maxResults`, `nextPageToken` |
| `/rest/software/1.0/board/<boardId>/backlog` | `fields`, `maxResults`, `nextPageToken` |

A missing required name, a name that the route does not take, a repeated name, another method and any other
path are unknown requests, so they fail the scenario. **The deprecated `/rest/agile/1.0/` issue lists**
(`.../board/<id>/issue`, `.../sprint/<id>/issue`, `.../backlog`) are not routes: the app must use
`/rest/software/1.0/` only. Sign-in works as on every other route, and an unknown request is logged before it.

The fixture's optional `boards` section holds the boards with their columns, limits, estimation, ranking field,
ordered issue lists, backlogs and sprints (each with its state, dates, goal, backlog position and ordered issues).
**A fixture without it answers 404 on all six routes**, like a site without Jira Software, so every existing
scenario behaves as before. Boards and sprints page with `startAt`; issue lists page with `nextPageToken`, which
holds the offset of the next page plus a digest of the list and its query, so a token is only valid for the same
list, `fields` and `maxResults`. Page sizes come from the fixture (`board_page_size`, `sprint_page_size`,
`issue_page_size`). Sprints are ordered as the spec orders them, by state (`closed`, `active`, `future`) and then
by backlog position, and `state` filters them. A list that changes between pages shows what a real one shows,
because a token holds an offset. Scenario rules work here too (`status`, `times`, `headers` for `Retry-After`,
`delay`, `bad_json`, `unknown`), and `when` may name `board`, `sprint` and `page`. `after_page` stays a search
rule: a board's data changes between pages with a `mutate` op between two requests. `/__e2e/mutate` has three more
ops: `board_order`, `sprint_membership` and `sprint_state`, each checked like the existing ones. The fixture is
`fixtures/jira-boards.json`: two scrum boards that share one issue, a kanban board, a simple board, 2 active, 2
future and 6 closed sprints (the newest closed one is not last in Jira's order), a sprint with no dates, a
board-only issue from a project that is not in the config, five columns with one that has no statuses, an
unmapped status, an exceeded column limit, every estimate shape and epics with stories. Issue replies now carry a
`status.id` in every fixture. Boards need it.
**Story 7.1 reads these routes.** After every successful full sync the app asks for the boards of each configured
project (one request each). A fixture without `boards` answers 404 for it, which the app saves as "the list is not
available" and never as a failure, so the existing scenarios only see one more known request and no change of a
revision or a count. The scenario `sync-board` uses `jira-boards.json`: it syncs APP, wants board 11 and reads it
(`board-sync.test.tsx`), then changes the mock's data and fails page 2 of the backlog, so the read must keep the old
data and show the reason (`board-fail.test.tsx`), then the mock is shut down and the app restarts offline
(`board-restart.test.tsx`). For this the backlog of board 11 in the fixture is now `8006, 8007, 8001` (it was
`8003, 8005, 8006`, which made the backlog and two open sprints list the same issues, a contradiction that the app
refuses). The test app `tests/e2e/Sync.tsx` has the buttons "Want board" and "Refresh board" and the lines `Board list`,
`Board 11`, `Board 11 lists`, `Board 11 estimates`, `Board 11 issues` and `Board 11 sprints`.

**Board tests in Rust (story 7.1).** The fake Jira has the board routes
(`ext/jira/tests/common/fake_boards.rs`: failures at the nth request, a hook between requests, a page that repeats an
item, estimates by board). The files: `store_unknown.rs` (migration 6 and the fields that are not known),
`store_reporter.rs` (migration 7 and the reporter), `views_groups.rs` (the groupings of the list),
`boards_store.rs` (migration 5 from a version 4 file with data, the list of
boards, wanted boards, boards that disappear), `boards_data.rs` (one board's data, every estimate state, failures at
every save step, the four-state rules, old data never replacing new, the revision rule), `boards_removal.rs` (every
change between normal, context and board issues, removal and cleanup in full and delta saves, the status ID),
`boards_readers.rs` (board issues are in no list, tree, status group, count, filter choice, quick find, snapshot,
blocker marker or sync number: one test for each reader), `boards_sync.rs` (the requests for one board, many boards,
timing on an injected clock, a failure at every page and every save step, moved and contradicting lists),
`boards_limits.rs` (closed sprints and the limits, an issue on two boards, boards that disappear, a list that fails)
and `boards_engine.rs` (403, 404, 401, `Retry-After`, a short retry, no tight loop, the wrong account, a stop, a
manual sync during a board read, a delta that is overdue, a restart with no network and no token).

**The mock server for the writes (stories 8.1 to 8.5 and 8.12).** The write routes live in
`scripts/e2e/mock_writes.py` (the assignee and label handlers in `mock_writes_fields.py`, the parent handler in
`mock_writes_parent.py`), which `mock_jira.py` imports and calls, like `mock_boards.py`. They exist
**only if the fixture has a `"writes"` object**: without it every one of them is an unknown request, so
every existing fixture and scenario behaves exactly as before. A live Jira write is not approved; this
mock only accepts the requests of the local-test-server client (`ext/jira/src/writes/`).

| Route | Query names or body |
| --- | --- |
| `GET /rest/api/3/issue/<ID>/transitions` | `expand=transitions.fields`, exactly |
| `GET /rest/api/3/user/assignable/search` | `issueId`, `query`, `maxResults` (1 to 50), `startAt`, each once |
| `POST /rest/api/3/issue/<ID>/transitions` | `{"transition":{"id":"<change ID>"}}` |
| `PUT /rest/api/3/issue/<ID>` | `{"update":{"labels":[{"add":".."}]}}` or `remove`: exactly one operation; or `{"fields":{"parent":{"id":".."}}}`, or `{"update":{"parent":[{"set":{"none":true}}]}}`. A parent at the wrong level, in another project, or for a subtask is a 400 that is NOT an unknown request (Jira itself would say no) |
| `PUT /rest/api/3/issue/<ID>/assignee` | `{"accountId":"<account ID>"}` or `{"accountId":null}` |
| `POST /rest/api/3/issue/<ID>/comment` | `{"body": <ADF document>}` |
| `POST /rest/agile/1.0/sprint/<S>/issue` | `issues`, and at most one of `rankBeforeIssue` and `rankAfterIssue` |
| `POST /rest/agile/1.0/backlog/issue` | `issues` only |
| `POST /rest/agile/1.0/backlog/<B>/issue` | like the sprint route |
| `POST /rest/agile/1.0/board/<B>/issue` | like the sprint route |
| `PUT /rest/agile/1.0/issue/rank` | like the sprint route, with exactly one anchor |

The comment page is the existing `GET /rest/api/3/issue/<ID>/comment` route, so a posted comment appears
in it. A key instead of an ID, an unknown or missing body key, an unknown change or account, an empty or
over-long comment, a non-document body, more than 50 issues, a repeated issue, and both rank anchors (or,
for the rank route, none) are a 400 **and** an `unknown mock request:` line, so the runner fails the
scenario. A well-formed request for a missing issue, board, sprint or change is a 404, as Jira answers.
A successful write changes the fixture in memory, so later reads, searches, delta syncs and board lists
show it; it sets `updated` (and, after a status change, `changed`), keeps one issue in at most one sprint
or backlog across boards, and keeps rank order in the lists that hold the anchor. The same comment twice
makes two comments with new IDs. The fixture's optional `writes` section holds the transitions (an issue
may have its own list), the assignable people and the first new comment ID. A change with a screen or a
required field without a default value "needs fields"; one with `isAvailable: false` is refused. The
fixture is `fixtures/jira-writes.json`: one change that needs no fields, two that need fields, one that
is not available, two people with the same name (one inactive), a person with no account ID, comments,
a Scrum board with two active and two future sprints and a backlog, and two epics (APP-101, APP-102) for story 8.12.

The `changes` scenario (stories 8.1 to 8.3 and 8.5) uses this fixture with the real app: step 1 changes a status, assigns an issue, posts a comment and adds and removes
a label; its `client.py` (an extra step `expectWrites`) asks `GET /__e2e/writes` that each write arrived exactly once; rules refuse one label change and drop another; a
`drop: true` rule makes the next assignee write unclear; `changes-parent.test.tsx` (story 8.12) sets, moves and clears a parent, and rules refuse one
parent change (as for a wrong level) and drop another; the app restarts and the client checks again that nothing was sent. The test-only app is not needed: the real one does it all. The `boards-moves` scenario (story 8.4)
does the same for one Planning rank move and one Sprint column move: its test ranks a row within its group and sends a card to another column with `columnMoves`
and `changeStatus`, the notes show on the row, and `expectWrites` asks that exactly one `rank` and one `transition` request arrived.

Scenario rules work here with the existing keys (`status`, `body`, `headers`, `times`, `delay`,
`bad_json`, `when`, which may name `issue`, `board` or `sprint`) and three write keys: `apply: false`
validates and changes nothing (for a chosen status, a 429 or 503 with `Retry-After`, or a redirect),
`drop: true` closes the connection with no reply (after applying, or with `apply: false` before),
and `partial: {"<id>": <status>}` answers 207 with one entry per issue and applies only the 200s.
A rule with `delay` applies the write and answers late. Every write that reached the module is kept in
memory with `GET /__e2e/writes` (test control, no sign-in): `seq`, `method`, `path`, `kind`, `at`,
`status`, `applied`, `dropped`, `issues`, `applied_issues`, `body_len` and `body_sha256`. It never holds
the Authorization header, the token, an email, a name or any body text, so a scenario can check that
each write was sent exactly once. Its unit tests are `scripts/e2e/mock_writes_test.py` (not in the gate).
The `changes` and `boards-moves` scenarios use these routes.

**Checks that must fail.** None of these run in the gate. Each command must exit with a non-zero
code, and its output must hold the text in the last column. They are in `scripts/e2e/must-fail/`.

| Command (`scripts/e2e/run.sh scripts/e2e/must-fail/<name>`) | Why it fails |
| --- | --- |
| `unknown-request` | The app asks for the field list and the mock treats it as unknown: "the mock server got an unknown request" |
| `unknown-path-bad-token` | A client asks for a path that is not a route, with a wrong token. It must still be caught: "the mock server got an unknown request" |
| `project-search-unknown-query` | A client sends the project search with a query name that is not known (`query=`): "the mock server got an unknown request" (the value is never logged) |
| `project-search-repeated-query` | A client repeats `startAt` in the project search: "the mock server got an unknown request" |
| `query-string` | A client adds `?expand=groups` to a route: "the mock server got an unknown request" (the log says "with a query string", not the value) |
| `unexpected-method` | A client sends `DELETE`: "the mock server got an unknown request" |
| `wrong-method-on-a-route` | A client sends `GET` to a `POST` route: "the mock server got an unknown request" |
| `issue-by-key` | A client reads an issue by its key (`/issue/APP-1`): "the mock server got an unknown request" |
| `issue-unknown-query` | A client adds `expand=` to the issue route: "the mock server got an unknown request" |
| `comment-unknown-query` | A client repeats `startAt` and adds `expand=` to the comment route: "the mock server got an unknown request" |
| `board-unknown-query` | A client adds `type=scrum` to the board list: "the mock server got an unknown request" (the value is never logged) |
| `board-deprecated-issue-list` | A client reads `/rest/agile/1.0/board/11/issue`: a path that is not a route, so "the mock server got an unknown request" |
| `broken-scenario` | The test expects text that is never drawn: "the test or client failed with exit code" |
| `config-changed` | The run rewrites `config.toml`: "config.toml was changed during the run" |
| `leak-plain` | The mock logs the plain token: "LEAK: mock.log holds the plain form" |
| `leak-percent` | The mock logs the percent-encoded token: "holds the percent form" |
| `leak-b64-std-pad`, `leak-b64-std-nopad`, `leak-b64-url-pad`, `leak-b64-url-nopad` | The mock logs that Base64 form of `email:token`. The output names that form, and may also name the padded or unpadded twin, which contains it. For the fixture's email the standard and URL-safe forms are equal, because that text has no `+` or `/` |
| `leak-config-email-b64-std-pad`, `leak-config-email-b64-url-pad` | The config uses another email, and the mock logs the Base64 for it: "holds the b64-std-pad (config-email) form" and "b64-url-pad (config-email)". Here the standard and URL-safe forms differ |
| `credentials-appears` | The run makes a `credentials.json` in the config folder: "a credentials.json appeared in the config folder during the run" (and, because it is in the config folder, the scan covers it) |
| `unknown-jql` | A client searches with a JQL that a full sync never sends: "the mock server got an unknown request" (the log says "unexpected JQL") |
| `sync-partial` | The test expects the 100 issues of page 1 after a first sync that failed on page 2. The real code saves nothing: "the test or client failed with exit code". If the code ever saved partial data, the real scenario `sync-first-failure` would fail |

Three more commands must fail:

```bash
d="$(mktemp -d)"; E2E_SCENARIOS="$d" scripts/e2e/run.sh; rmdir "$d"   # "found no end-to-end scenarios"
scripts/e2e/run.sh /nonexistent                                      # "the folder has no scenario.conf or config.toml"
# A scenario input with a credentials.json (made here, with a fake value, and removed after):
d="$(mktemp -d)"; cp -R scripts/e2e/scenarios/good/. "$d"; printf '{}\n' > "$d/credentials.json"
scripts/e2e/run.sh "$d"; rm -rf "$d"   # "the scenario input must not hold credentials.json"
```

**Sync scenarios (story 2.4).** Fixture `fixtures/jira-sync.json` makes 750
issues from a seed in the mock (`generate`), plus parents, a link, a move and 90-day edge cases. The
test-only app is `tests/e2e/Sync.tsx` (helpers in `tests/e2e/syncCommon.ts`). The mock's search
checks the whole JQL (project, filter, order, and a window of 90 days plus the 60 minute margin, at most a day more) and treats any other JQL as unknown. A rule may have
`when: {project, page}`. The mock has test control routes (`POST /__e2e/rules`, `/__e2e/mutate`,
`/__e2e/shutdown`, no sign-in). A scenario with several phases uses `client=client.py`, which runs
`scripts/e2e/sync_driver.py` over its `steps.json`: run a test file (an app restart), change the
mock's rules or data, stop the mock server. Scenarios: `sync-first` (several projects, 656 rows,
context chain, unavailable parent, link, dates, 90-day rule, token check), `sync-restart` (the mock
server is stopped and the app starts again: the same issues are read, no sync starts),
`sync-fail-page` (page 2 of OPS fails after a good sync), `sync-fail-project` (the OPS lookup fails),
`sync-fail-lookup` (the parent lookup fails), `sync-move` (a moved issue is one row),
`sync-first-failure` (a first sync that fails saves nothing). A phase can take minutes the first
time: use `E2E_TIMEOUT=900 scripts/e2e/run.sh scripts/e2e/scenarios/sync-restart`.

**Interrupt check.** `scripts/e2e/check-interrupt.sh [TERM|INT|HUP]` runs the slow scenario
`must-fail/slow`, sends the signal to the runner only, and checks by process ID that the runner
exited with 143, 130 or 129, that the mock server, `nsh test`, its whole process group and the
watchdog are gone, that a bystander `sleep` that the check started is still running, and that the
runner's temporary folder is gone. It exits 0 only if all of that holds. It takes minutes, because
`nsh test` starts first.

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

## Local Jira

**The launcher has opened the app** (2026-12-12, with `jira-full` and `jira-demo`). No person has gone through its cases yet. `scripts/local-jira.sh` starts the mock server with a large made-up fixture and opens the real
app on it. Use it to try every relationship, status, date, board and write case by hand. It is not live Jira: it
proves nothing about a real site.

```bash
scripts/local-jira.sh                        # package the app, start the mock, open the app. Close the window or press Ctrl+C
scripts/local-jira.sh --server-only          # only the mock: prints its address and log path, starts no app
scripts/local-jira.sh --keep-data DIR --port 18080   # keep the app's data in DIR across runs
scripts/local-jira.sh --fixture jira-sync    # another fixture of scripts/e2e/fixtures
scripts/local-jira.sh --fixture jira-demo    # jira-full plus a DEMO project: 1,000 issues, 16 epics, about 320 blocker links (made by scripts/e2e/make-demo-fixture.py)
```

- **Never `nsh run`.** The CLI is closed source, and nothing proves that it gives its environment to the app. If it did
  not, the app would open the real settings, token and database. So the launcher packages the repository's own app with
  `nsh package --target macos --id com.boluatx.proji.local --name "proji local"` (the flags replace the ID and name of
  `nsh.json`; the app code is the same). A nested app with its own `nsh.json` does not work: NSH refuses an asset
  (`assets/fonts/*.ttf`) that is outside the app's folder. The launcher then checks the bundle (`local-jira-prep.py bundle`):
  the ID in `Contents/Info.plist` and in `Resources/nsh/app.json` must be exactly `com.boluatx.proji.local`, `app.json` has no
  `dataDir` or `logDir`, there is no `nsh-updater.json` and no URL scheme but `proji` (the `proji://issue/KEY` links;
  the user accepted on 2026-12-10 that such a link can also start this test app), and the program is a real file inside
  `.nsh/local-out` after symbolic links are resolved. It starts that program directly (never `open`, `nsh run` or Launch
  Services) with `/usr/bin/env -i` and only `HOME`, a fixed `PATH`, `TMPDIR`, `USER`, `LANG` and the four settings below.
- **Storage.** NSH keeps its `Storage`, logs and saved window position under
  `$HOME/Library/Application Support/<bundle ID>/` (`nsh-engine` `storage.rs`, `lib.rs` `data_dir`), and `PROJI_DATA_DIR` does not
  change that. With the ID `com.boluatx.proji.local` it is a separate folder. It stays between runs, and the launcher never
  deletes it. (Delete it by hand if you want a clean start.) The data of the app's own Rust core (the issue database, the
  config) uses `PROJI_DATA_DIR` and `PROJI_CONFIG_DIR` only (`ext/jira/src/folders.rs`).
- **The fixture** is `scripts/e2e/fixtures/jira-full.json`. Its top-level `note` lists each case and the keys that show it. APP
  (Scrum) and OPS (Kanban, 300 generated issues for scrolling and paging) are classic projects; TEAM and LAB are small
  team-managed projects (board type `simple`; TEAM's board has an active and a future sprint, LAB's sprint request answers 400,
  a GUESS that has not been seen on a real site); WEB is not synced: it is only the far end of parents and links. Labels that
  start with `lj-` give a test a few rows to look at. Its `writes` section makes the write routes of the mock work (status
  changes, assignment, comments, moves between sprints, backlog and columns).
- **Dates.** `duedate` and the start field are `@date`, `@date+N` or `@date-N`: a calendar day, counted on this Mac's local
  calendar (`scripts/e2e/mock_times.py`, `resolve_now`), so the mock resolves them at request time the way it resolves
  `@now-3h`, and the runner's numbers move with today. `anchor_date` names the day the fixture was written on, and the
  launcher's `local-jira-prep.py` still moves a plain `YYYY-MM-DD` day by it; after this form there is no such day left, so
  nothing moves twice. The timeline scenarios draw bars only near today and no longer need a date window.
- **Safe settings.** The script starts again under `scripts/safe-env.sh` (clears every `JIRA*`, `ATLASSIAN*` and `PROJI*` variable,
  exit 97 if it cannot; makes two new empty folders) and refuses to go on unless `safe-env.sh --check` holds. It writes a made-up
  `config.toml` there and passes exactly `PROJI_CONFIG_DIR`, `PROJI_DATA_DIR`, `JIRA_API_BASE` (the mock on `127.0.0.1`) and
  `JIRA_API_TOKEN` (the fixture's fake token; anything that does not start with `FAKE` is refused). It checks the values again just
  before it starts the app, and never writes a `credentials.json`. The Rust core accepts `JIRA_API_BASE` only as a loopback address
  and then reads the token only from `JIRA_API_TOKEN` (`endpoint.rs`, `token.rs`).
- **Stopping.** TERM, HUP, Ctrl+C, the close of the app, or a mock that dies stop the app, the package step and the mock (each in its own
  process group, by ID, never by name) and remove the script's temporary folder; `safe-env.sh` removes its two. The outer script
  turns INT into TERM, because a shell cannot trap a signal that was ignored at start, and `safe-env.sh` starts its command with `&`.
  It prints the mock's log path while it runs, and at the end every `unknown mock request:` line. A SIGKILL of the launcher cannot
  be handled.
- **`--keep-data DIR`.** DIR must be empty or hold the marker file `.local-jira-keep` that this script wrote. It can never be in
  `~/Library`, in the repository, or be `/` or your home folder (symbolic links are resolved first, and the check ignores case).
  The app names its database file after the mock's address, port included: a restart finds its data only with the same `--port`.
  A port that is in use is an error.

Scenarios on this fixture (the real app code; each folder is in `scripts/e2e/scenarios/`):

| Scenario | What it should catch |
| --- | --- |
| `full-sync` | Wrong row count (375: 373 issues and 2 context issues, in 4 projects), a parent in a project that is not synced, a parent closed long ago, a parent that Jira does not find, the 90-day rule, dates, people, a link whose far end Jira does not show, and every saved link (37) |
| `full-tree` | Wrong parent for a row, wrong level (down to level 7), blocked, blocking and "below" markers, counts, a loop that is cut in the wrong place, and the status groups |
| `full-relations` | The sections of APP-52: parent path, child, blockers in order (open, unknown, done), one group for each other link type, and links to issues that are not saved |
| `full-filter` | A version name in two projects, a status name in two categories, and the Blocked choices (16, 17, 2) |
| `full-details` | 17 comments over four pages, no description and no comments, and HTML or Markdown shown as plain text |
| `full-pulls` | The pull request markers (story 6.11) from the Development field in the search: open, declined, three (merged, one open), an empty value (no marker), an unreadable one ("not known"), and APP-1's stale summary fixed when its details are opened |
| `full-board` | Board 11 of APP after the sync: sprint order (2 active, 2 future, 4 closed), every list, every estimate state, board issues outside the sync |
| `full-timeline` | Bars, diamonds, a start marker, a warning for start after due, "No dates", a calculated bracket, a child outside its parent's dates, overdue, a blocker line with a date conflict |
| `full-simple-board` | Board 31 of TEAM (type `simple`): sprints 41 (active, TEAM-4 and TEAM-7) and 42 (future, empty), the backlog of TEAM-5, 8, 9, 10, 11, 12, 13, 14, 15, the estimates (TEAM-5, 9 and 14 null), and board 32 of LAB saving the problem code `no_sprints` for a 400 sprint request |

**Scenario ideas** (keys and results are from the fixture). The `boards-views`, `find` and `changes` scenarios may
cover some of them. Nobody has compared them:

| Story | Scenario to add |
| --- | --- |
| Planning and Sprint screens | Planning: sprints 23 and 24 first, then 25 and 26, then the backlog of 16. Sprint 23: "In Progress" holds 7 cards (max 3: broken), "In Review" holds 2 (limit 1 to 2: met), "Staging" is empty, APP-41 and APP-45 are unmapped, the points total of the estimates. |
| Quick find | "Rotate" finds OPS-1002 only. WEB-1 (context) and APP-12, APP-74, OPS-1017 (not synced) are never found. |
| Writes | The `writes` section is ready: a status change of APP-23, an assignment to acc-e2e-0001, a comment on OPS-1012, a move of APP-30 from the backlog to sprint 25. |

## Live Jira

Live Jira is not part of verification. ghit's Jira tests do not use it either.
The mock cannot prove that a real site behaves the same way, so do not claim
that the app works with live Jira based on these tests. If the user asks for a
live check, follow the rules in [AGENTS.md](../AGENTS.md). Use a separate
database. Report only counts and results.

## Safe settings for anything that runs the app

The app opens the real issue database when it starts (`Library.open`), can start a sync, and runs `Setup.check()` when a
setup problem shows. That can read the real config file, run the user's `token_command`, read their `credentials.json`,
open their real database and contact their live Jira site. "Open in Jira" reads the config file for the site and opens a
browser. So **every command of ours that can
run app code uses `scripts/safe-env.sh`**: `nsh run`, `nsh test`, the visual check, and the app that
`nsh package` builds. It removes every `JIRA*`, `ATLASSIAN*` and `PROJI*` variable, sets new empty
`PROJI_CONFIG_DIR` and `PROJI_DATA_DIR` folders, and sets `JIRA_API_BASE=http://127.0.0.1:9` (a loopback
address with nothing on it). It stops with exit 97, running nothing, if it cannot clear the old ones. It
removes its folders when the command ends, passes on TERM, INT and HUP, and returns the command's exit code.
It does not use `exec`, because it must clean up.

```bash
scripts/safe-env.sh nsh run --background
scripts/safe-env.sh nsh test --filter "<name>"
```

A normal launch by the user (double-click, `open proji.app`) uses their real settings, as it should. Do not
launch a packaged app from a script or an agent unless it goes through `scripts/safe-env.sh`.

`scripts/verify.sh` does the same for the whole gate: if the shell does not already have exactly these
settings (`scripts/safe-env.sh --check`), it starts itself again under `scripts/safe-env.sh`. Two more
parts protect the tests:

- Tests open the real `App.tsx` only through `openRealApp` in `src/setup/open-app.ts`. It replaces
  `Setup.check`, `Library.open`, `Views.issueUrl`, `Onboarding.status`, `Onboarding.open`, `openUrl` and
  `Clipboard.writeText` (`open`'s `modules`), and `open` rejects if it cannot. A test that replaced only some of them
  could open the user's real database, read the settings, save a token or open a real browser, so
  `scripts/check-app-opens.py`, run first by the gate, also fails (story 6.3) if a Settings member of the session (save, token check, Disconnect, ...) has no stand-in in `src/settings/sample-settings.ts` or is not passed on by `src/start/library-gate.ts`, fails the same way for a change member without a stand-in in `src/changes/stand-in.ts` (`CHANGE_MEMBERS`: stories 8.1 to 8.4, including `moveIssues` and `columnMoves`; the board side, `planningMove`, has its stand-in in `src/boards/stand-in.ts` but no script check yet), and fails if the helper's `modules` leave out any of the
  seven. The defaults: `Onboarding.status` says `ready`, and `Onboarding.open` gives the stand-in of
  `src/onboarding/fake-controls.ts`, whose save touches no file. A test passes its own with `onboardingStatus` and
  `onboardingOpen`.
  It fails for any other file that opens `App.tsx`, renames `open`, or names a path to `App.tsx`
  outside `openRealApp(`. The files in `tests/e2e/` and `probes/` are not checked: `run.sh` starts the
  first, and each probe is its own app. The check reads text, so a path built from pieces of a string
  can get past it. Review any new test that opens an app.
- A macOS test window cannot replace a module, so `native/` scripts never open the real `App.tsx`. They use
  `src/setup/test-app.tsx` or `src/issues/test-app.tsx` with scripted results and stand-in sessions. `native/onboarding.test.tsx` takes screenshots of every
  onboarding step with made-up data (`src/onboarding/fake-controls.ts`); it is not in the gate.
  The end-to-end onboarding tests (`tests/e2e/onboarding-*.test.tsx`) open `src/onboarding/test-app.tsx` with
  the real Rust module, refuse to start outside `run.sh`, and run in a test run, which saves no file.

**Prove each safety check.** Each of these is safe to run with real settings: nothing runs app code before
it stops. Each must exit non-zero with the message shown, and `git status` must show no change from you.

```bash
# 1. The helper is required. Make a test open App.tsx directly. Expect: "a path to App.tsx may appear only as the first
#    argument of openRealApp()" and exit 1. This is the first step of the gate; run it alone, not the gate.
printf 'import { open } from "nsh/test";\nopen("../App.tsx");\n' > src/zz-direct.test.tsx
python3 -I scripts/check-app-opens.py; echo "exit $?"; rm src/zz-direct.test.tsx
# (Also try: remove the openRealApp import from App.test.tsx and use open("./App.tsx") there. Restore it after.)

# 2. Clearing must succeed. SAFE_ENV_SELFTEST=clear-fails skips the clearing, as if it had failed.
#    Expect "could not clear the Jira and proji settings, so nothing was run" and exit 97, with
#    nothing started. The token below is a dummy.
JIRA_API_TOKEN=dummy SAFE_ENV_SELFTEST=clear-fails scripts/verify.sh; echo "exit $?"

# 3. The settings that reach a command are the safe ones. Expect JIRA_API_BASE=http://127.0.0.1:9, two
#    temporary folders, and none of the dummy values.
JIRA_API_TOKEN=dummy PROJI_CONFIG_DIR=/nonexistent scripts/safe-env.sh /usr/bin/env | grep -E '^(JIRA|ATLASSIAN|PROJI)'
```

Step 2 and 3 also hold for the visual check and the docs commands, because they use the same script. The
end-to-end tests that open the real app refuse to start by hand: `cd tests/e2e && env -u PROJI_E2E nsh test
must-run-under-runner.test.tsx` must pass, because it expects the refusal. (That command runs only a test
that stops before it opens anything.)

## Package check

```bash
nsh package --target macos
codesign -dv .nsh/out/proji.app
```

Building the app runs no app code, so it needs no safe settings. Launching the built app does: use
`scripts/safe-env.sh` for any launch from a script.

This builds an ad hoc signed app. We have tested the build and read its
signature. Story 1.3 launched the packaged probe, not a packaged build of the
main app. Building it does not prove that it works, so launch it and check the changed behavior. (The main
app does not use the keychain for now. If it does again, test that in the packaged app: access can depend
on app identity and signing.)

`PROJI_DATA_DIR` and `PROJI_CONFIG_DIR` choose the data and config folders
(`ext/jira/src/folders.rs`). Setting only `XDG_*` is not enough: the Rust `dirs`
crate ignores it on macOS. A variable that is set but unusable is an error. It
never falls back to the normal folder. Launch every data-saving test build with
both variables set to temporary folders. Never launch one with the user's real
data. The normal app saves its data in the user's own folders.

## Releases

Story 6.7. macOS on Apple silicon (`arm64`) only: no Intel and no universal build. Agreed with
the user on 2026-12-03. Releases are built on this Mac, not on CI (decided on 2026-12-09: every
CI run of the gate failed, after about 50 minutes each). There is no GitHub workflow.

- **A release:** raise `version` in `nsh.json` in a pull request and merge it. Then, on an
  up-to-date, clean `main`, run `scripts/publish-release.sh X.Y.Z TLDR_FILE` (or the Claude
  command `/release X.Y.Z`, which writes the summary from the pull requests and runs it). The
  script refuses another branch, local changes, a `main` that is not `origin/main` and a tag that
  exists. It runs `./scripts/verify.sh` and `scripts/release.sh`, writes `dist/notes.md`, pushes
  the tag `vX.Y.Z` and creates a **draft** GitHub release with the zip and its `.sha256`. A person
  reads the draft and publishes it.
- **The release text** (`dist/notes.md`): a TL;DR (`TLDR_FILE`, a few bullets for the people who
  use the app), the install text from `scripts/release.sh`, then `scripts/release-changes.sh`: the
  pull requests merged into `main` since the last `vX.Y.Z` tag (all of them for the first
  release), and the commits, folded.
- **`scripts/release.sh X.Y.Z [BUILD]`:** `X.Y.Z` must equal `nsh.json`'s version. `BUILD` is
  the bundle's build number (default: `nsh.json`'s `build`). It packages `arm64` only, checks the
  program is arm64, verifies the signature, runs the bundle check, and writes
  `dist/proji-X.Y.Z-macos-arm64.zip` (made with `ditto`, so the signature stays), its `.sha256`
  and `dist/notes.md` (the release text). It never opens the app.
- **`scripts/install-nsh.sh DIR`:** installs the NSH that `nsh.json` pins, from the NSH GitHub
  release, and checks it against the SHA-256 in the script. Upgrade both together.
- **Signing:** ad hoc, with no secret and no Apple account. Developer ID signing and notarization
  are a later story.

## Release (read-only)

Story 6.4 prepares a release that only reads. Releases are built on this Mac as drafts (see above); a
person publishes them. Developer ID signing and notarization are not done. Changes to Jira
on a real site are off unless a person turns them on in Settings (story
8.6), and none has been approved or made.

```bash
nsh package --target macos
python3 -I scripts/check-bundle.py .nsh/out/proji.app
```

Building runs no app code. The bundle check only reads and never starts
anything in the `.app`. Any scripted launch of the built app goes through
`scripts/safe-env.sh`, as above.

- **Build:** `nsh package --target macos` gives `.nsh/out/proji.app`, ad hoc
  signed.
- **Check:** the bundle check above. It must end with `ok` and exit 0.
- **Install:** copy `proji.app` to `/Applications` (or run it from anywhere).
- **First start:** onboarding asks for the Jira site and sign-in, then runs
  the first sync.
- **Update:** replace the app file. Data stays: it lives outside the bundle.
- **Remove:** in Settings use Disconnect first (after #19 is merged), then
  delete the app. What stays: the config folder (`config.toml`, and
  `credentials.json` unless Disconnect removed it), the data folder (the
  issue database and `changes-<site>.sqlite`), and NSH's `Storage`, logs
  and window position under
  `~/Library/Application Support/com.boluatx.proji/`.

The app is ad hoc signed and not notarized. On another Mac, macOS may refuse
to open it. The person can then decide, for this one app, in System Settings >
Privacy & Security ("Open Anyway"). On a managed Mac, this may not be allowed. Do
not turn off Gatekeeper and do not strip the quarantine flag.

### Release checklist

Every result is `not checked yet`. Speed targets are in
[vision.md](vision.md#performance-targets); measure them at the end, in a
packaged release build, and never claim live Jira was tested.

| Check | How it is checked | By whom | Result |
| --- | --- | --- | --- |
| Light and dark themes | Visual check, 1280x800 and 1000x640 | coordinator | not checked yet |
| Keyboard-only use | Every action from the keyboard, focus always visible | coordinator | not checked yet |
| Shortcuts | Palette, hint bar and `?` help show the right keys | coordinator | not checked yet |
| Accessibility | Focus outline, spoken names, no color-only status | user | not checked yet |
| Offline use with the mock | `scripts/local-jira.sh`, then stop the mock | coordinator | not checked yet |
| Install | Copy to Applications, first open on another Mac | user | not checked yet |
| Restart | View, selection and sync time survive a restart | coordinator | not checked yet |
| Issue tree | Indent, collapse, counts, status groups | coordinator | not checked yet |
| Relationship navigation | Parent path, child and blocker links, back and forward | coordinator | not checked yet |
| Blocker markers | Markers in the list and in the details pane | coordinator | not checked yet |
| Timeline with its filters | Bars, dates, warnings, epic percent, label, epic, progress and level filters | coordinator | not checked yet |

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
- `probes/timeline` is story 1.4's probe: 5,000 fake issues with 5 years of
  dates and 2,000 blocker links, drawn as a Gantt timeline in two ways that can
  be compared later. Both share one fixed name column and one list; the
  `views` approach draws each visible row's bars as views, and the `canvas`
  approach draws them on one canvas behind the list. Rust owns the dates, the
  tree, the zoom anchor and everything a frame contains; TSX draws and takes
  input. The gate runs its Rust and headless TSX tests. No speed
  measurement of it has been run. It has no `verify.sh` of
  its own: the root gate checks, builds and tests it like `probes/list`.
- `probes/packaged` has headless tests for the Rust folder rules, SQLite,
  the keychain seam and shortcut sequences. It fakes the keychain in every test. It is
  story 1.3's probe and keeps its own keychain code: the main app does not use it.
  Only a person can check the packaged app and a real window. Its manual steps are on GitHub issue #3. The user reported on
  2026-11-29 that the story is okay.

## Performance check

Do not run these checks until all features are built. See
[coordination.md](coordination.md#when-tests-run).

`probes/list/` is the 5,000-issue probe (story 1.1): a generator for fake issues (`probes/fixture/`), a
tree and a status list drawn with NSH Tree, TSX List, or Rust virtual_list, and tools that measure them. Its own checks are in the gate. Final results need
a packaged release build, with no other builds or agents running:

```bash
out="$(mktemp -d)"
nsh package --target macos probes/list -o "$out"
probes/list/tools/measure.sh "$out/proji list probe.app" results.json   # opens a window, quits when done
nsh test --release --target macos probes/list/bench/list.test.tsx       # real keys in a real window
```

The Rust variant is an M1 comparison only. Rust owns its data, rows, open IDs,
selection, layout and order; TSX owns shortcuts and mirrors only the toolbar
snapshot. Entering or leaving Rust resets view state, as the hint bar says.
`Update 100` applies the next deterministic round in all versions. The two TSX
versions receive only the 100 replacements; Rust keeps its replacements inside
Rust.

**Choice:** use the TSX `List` for both layouts. It can change its sticky headers
without being rebuilt, and TSX keeps drawing the UI. NSH's Rust API cannot do
that (see [nsh.md](nsh.md#what-we-learned-in-story-11)). This is not a speed
result. The user tested the UI on 2026-11-29 and is happy with it.

For a repeatable headless comparison (run alone), use:

```bash
CARGO_NET_OFFLINE=true python3 probes/list/tools/compare.py 3 "$out/commits.json"
```

This requests release mode, verifies the native module's compiled mode, and
warns if it is debug-built. Each sample starts a fresh app with only that
version's data loaded. It reports first-load, move, scroll, largest-parent
close/open, layout switch and Update 100 commits, first/total commit time,
list JS, mount items and quiet node counts. Commit sums omit pre-commit work
on both sides and are not fair action totals; see the report's timing fields.
The numbers are trial diagnostics, not packaged-app speed evidence.

Rust's ref commands are queued (`nsh-js` `components.rs:1369-1403`,
`classes.rs:669-708`). Its scripted `handler` omits execution of those commands
and must not compare versions. Rust reveal tasks are also not awaited by the
TSX reveal tracker. A low handler sample proves nothing about Rust speed.
Rust scripted loading is explicitly a reload; the headless tool measures
isolated first loads. The benchmark prints the actual Rust build mode too.

What the first command measures. The run calls the handlers that the keys call, so it leaves out key
delivery. A sample starts just before the handler. The times are:

| Time | Ends | Can it be wrong? |
| --- | --- | --- |
| `handler` | At the end of the handler's own work | It is never longer than the real time, so it alone can show a failure |
| `firstCallback` | In the first `requestAnimationFrame` callback after the handler | It can be before the change is applied, and after the pixels |
| `secondCallback` | In the second one | Same limits |
| `afterReveal` | In the second callback after the scroll was requested | It waits extra frames, so it can be longer |

Why, from the NSH source: the engine sends a turn's changes to the platform, then asks for a frame
(`nsh-engine` `lib.rs`, `submit_mount` and `request_frame`). At the next display tick the platform
applies queued changes for 4 ms at most, but at least one, and then sends the frame message
(`nsh-platform-macos` `surface.rs`, `tick` and `apply_queued`, lines 1398-1466). The engine thread runs
the callbacks when it gets it, while the main thread goes on. So a callback does not show that the
change was applied or drawn. It is not "the visible change". Rows that a scroll brings in bind a
frame after the platform reports the new viewport at the earliest (`nsh-core` `core/list.rs`). The
`Tree` gives no sign when its scroll is done, so its `afterReveal` ends at a different point than the
`List`'s: do not use the difference to choose between them.

So a run cannot show that a target is met. For each target it says `over target` (the slowest
`handler` sample is at or over it: the target is missed) or `not proven`. There is no pass. The targets
are guidance: neither result decides a story by itself. The full key to screen time needs a measure
outside the app, which we do not need. Scrolling is judged by the user, as recorded on issue #1:
a person scrolls the packaged app. The scroll numbers in the file are information only, with no
limit.

The second command presses real keys, so it includes key delivery, but it ends when the app is quiet,
not when the pixels change. Headless times do not include drawing, so they cannot prove that a target
was met.

Also keep benchmarks that print their times and fail if they exceed a loose time limit, outside the
normal gate, so that a slow computer does not fail it. nsvim's `tests/flows_bench.rs` is an example.

Report the Mac model, data size, number of runs, median and slowest result. Do not use debug timings to
claim that a target was met.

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

## Story 1.2: background updates

Story 1.2 tests whether a Rust thread can save to SQLite and update the TSX List without
disturbing the user. All of this lives in `probes/list/`. Only the first group is in the gate.

**In the gate** (`./scripts/verify.sh`): the Rust tests of the store and worker (WAL, separate
connections, rollback, query plans, every kind of change, shutdown and folder removal), and
`probes/list/tests/background-*.test.tsx`. These use the real Rust code. They cover both layouts,
scroll position, typed text and focus, selection, a removed selection, open rows, moved subtrees,
combined events, an event during a read, a late result after stop, a failed read, a commit before
subscribing, start/stop/start and close/reopen. They wait for results, not for fixed times.

**Outside the gate, native input checks.** The headless driver cannot set a cursor or a selected
range. `InputRef.setSelection` has no effect there, and `insertText` appends. A macOS test window
does it right. These tests check that a cursor in the middle of the text, and a selected range,
survive four real Rust batches. They insert text afterwards and check where it lands. Run them one
at a time:

```bash
CARGO_NET_OFFLINE=true nsh test --target macos probes/list/native/input-selection.test.tsx
CARGO_NET_OFFLINE=true nsh test --target macos probes/list/native/background-input.test.tsx
CARGO_NET_OFFLINE=true nsh test --target macos probes/list/native/background-scroll.test.tsx
```

The first has no background work and shows that the platform input works. The second uses the
real store, worker and List in both layouts. The third scrolls the List 12 times while real
batches arrive and checks that the app sent no scroll command in the middle of the scrolling. It
cannot make real trackpad momentum: check that by hand in the packaged probe, with updates on.

**Outside the gate, measurements.** Do not run them with other builds on the Mac. They open a real
window. Speed has no pass or fail limit. `PROJI_SOAK_SECONDS` defaults to 600.

```bash
out="$(mktemp -d)"
nsh package --target macos probes/list -o "$out"
probes/list/tools/background.sh "$out/proji list probe.app" background.json background   # store, reads, tree, actions
probes/list/tools/background.sh "$out/proji list probe.app" soak.json soak                # 10 minutes
```

The file's `timing` section says what each time leaves out. The soak run asks for no read at the end. It pauses the writer, reads the final revision, and waits up
to 10 seconds for TSX to reach it through the normal change events. It fails if TSX does not, if no
event arrived, if the last event is not for the final revision, if any read or save failed during
the run (even if it cleared), or if TSX's issues differ from the database. The result and
`tools/background.sh` show the event count, the read error and failed save counts, and how many
anchor corrections were made and skipped. The soak's own scroll commands are marked as the app's, so
the anchor still corrects. The run must also show a deleted folder and no listener left.
