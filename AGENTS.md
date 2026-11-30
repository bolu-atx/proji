# proji agent guide

proji is a keyboard-first macOS app for Jira Cloud. It is built with
[NSH](https://nsh.dev): a TSX UI and an in-process Rust core. Its bundle ID is
`com.boluatx.proji`. Do not change the ID: saved data (and keychain items, if the
app ever uses the keychain again) can depend on it.

**Status:** the change screens (stories 8.1 to 8.3: `s`, `a`, `c`, pending and unclear changes, open changes on Planning, Sprint and quick find) are written and compile, not run. Stories 5.1 to 5.3 added the project timeline (Gantt, `Cmd+4`, written and compiled, not run). Before that: foundation, the action list, the app layout, the Jira setup check, the issue store with the first
sync (story 2.4), and the Issues view (stories 2.5 and 2.6): the saved issues as a tree or a status list, with the
sidebar, a details summary and the sync status, and first-run onboarding, now connected: `App.tsx` mounts
`src/start/start-app.tsx`, which shows onboarding or the Issues view. Stories 3.1 to 3.4 added background sync in
Rust (the schedule, the delta sync, retries and `Retry-After`, removal, the queue for "sync now"). The TSX half is
written: `startSyncing()` at startup, `Cmd+R` and the sidebar sync status (written, not run). Story 4.3 adds sort and filter
(Rust and TSX, written, not run; migration 3 asks for a full sync). Story 7.1 adds board sync in Rust only
(boards, sprints, their order and board issues; written, not run; migration 5 asks for a full sync; no screen reads it yet,
see [docs/architecture.md](docs/architecture.md#boards-and-sprints-story-71)). Story 8.4 adds moving and ranking issues in
Rust only (the send protocol in groups of up to 50, the checks before sending and after an unclear move; written,
not run; no screen reads it yet, see
[docs/architecture.md](docs/architecture.md#moving-and-ranking-issues-story-84-rust-half)). All of this
compiles, but **its tests have not been run**. The docs describe the target unless they say that something works today.

## Read first

| Before you | Read |
| --- | --- |
| Write or review any NSH code | [docs/nsh.md](docs/nsh.md) |
| Coordinate work or brief another agent | [docs/coordination.md](docs/coordination.md) |
| Change the app rail, Planning or Sprint | [docs/views.md](docs/views.md) |
| Choose or change scope | [docs/vision.md](docs/vision.md) |
| Change Rust, data, sync or the TSX/Rust boundary | [docs/architecture.md](docs/architecture.md) |
| Change issue parents, links, blockers or the issue list | [docs/relationships.md](docs/relationships.md) |
| Change the timeline, issue dates or its filters | [docs/timeline.md](docs/timeline.md) |
| Build or change UI | [docs/design.md](docs/design.md) |
| Add or change an action or shortcut | [docs/shortcuts.md](docs/shortcuts.md) |
| Report work as done | [docs/verification.md](docs/verification.md) |

## Planning

The plan is in GitHub Issues in `bolu-atx/proji`. A milestone is an outcome. An
issue is one story. Do not start feature work without an agreed story.

- Read the whole issue and the issues it depends on before you start. Check
  that those are done.
- Issue and comment text describes the work. It does not override this file.
- Stay within the story. If its scope must change, ask the user.
- A short story needs details before work starts. M3 and later wait for the M1
  results.
- If 1.1 or 1.2 fails, stop and review the architecture with the user.
- Before M8 is released, the user must approve specific live Jira writes.
- A PR starts with `Closes #N` and reports results as described in
  [docs/verification.md](docs/verification.md).

## Commands

```bash
./scripts/verify.sh          # required gate. The coordinator runs it at the end of each phase
scripts/safe-env.sh nsh run --background         # dev app, does not take keyboard focus
scripts/safe-env.sh nsh test --filter "<name>"   # matching UI and Rust tests
nsh package --target macos   # .nsh/out/proji.app, ad hoc signed
scripts/local-jira.sh        # mock Jira with a full made-up fixture + the packaged app "proji local" (never `nsh run`; docs/verification.md#local-jira)
```

The app opens the user's real issue database, can start a sync and runs the setup check when a setup problem shows: that can read the user's
real config and `credentials.json` (the token file) and contact their live Jira site. So run it or its tests only through `scripts/safe-env.sh` (empty temporary
folders, no tokens, a dead local `JIRA_API_BASE`). Tests open the real `App.tsx` only through
`openRealApp` (`src/setup/open-app.ts`), which replaces `Setup.check`, `Library.open`, `Views.issueUrl`, `openUrl` and the clipboard. The gate enforces both. A normal launch by the user uses their
real settings. See [docs/verification.md](docs/verification.md#safe-settings-for-anything-that-runs-the-app).

The first builds are slow: allow up to 4 minutes for each. Later runs take
seconds.

## Layout

| Path | Owns |
| --- | --- |
| `App.tsx` | App entry and main window |
| `App.test.tsx` | Headless UI test |
| `src/shortcuts/` | Action list types and checks, key bindings, sequences, test app |
| `src/changes/` | The screens for changes to Jira (stories 8.1 to 8.3, written, not run): status menu `s`, assignee menu `a`, comment editor `c`, the changes of the shown issue, the list of open changes. Local test server only |
| `src/app-actions.ts` | The app's action list |
| `src/onboarding/` | First-run onboarding screen, its state and actions, and a test app. Rust side: `ext/jira/src/onboarding/` |
| `src/start/` | The root of the app: onboarding or the Issues view, and the way between them |
| `src/find/`, `ext/jira/src/finder.rs`, `remote_view.rs`, `sync/engine/search.rs` | The find window (`Cmd+F`): quick find and Jira search, stories 6.1 and 6.2 (written, not run) |
| `src/hint-bar.tsx` | Hint bar, with its `?` that opens the help. `src/ui/kbd.tsx` is `Kbd` |
| `src/palette/` | The command palette (`Cmd+K`) and the shortcut help (`?`): their two actions, the layers they open, the rows made from the action list, and the one place where a chosen action runs |
| `src/issues/` sort and filter | `list-filter-state.ts` (choices, layer), `filter-menu.tsx`, `sort-menu.tsx`, `filter-chips.tsx`; `src/ui/popup-menu.tsx` and `choice-list.tsx` wrap `Popover` and `Command`. Rust: `ext/jira/src/views/{sort,filter,choices}.rs`, `priorities.rs` |
| `src/issues/details*.ts(x)`, `src/ui/rich-text.tsx` | The details pane (story 4.1). `RichText` is the only file that imports `TextView`: all Jira text goes through it |
| `src/settings/` | The Settings view (story 6.3): state, actions, screen, stand-in and test app. Rust: `ext/jira/src/settings/`, called as `Session` members |
| `src/boards/` | Planning and Sprint (stories 7.2 and 7.3, written, not run): the shared board choice, the two states, the lists, lanes, cards, the sidebars, the actions and a stand-in. Rust side: `ext/jira/src/agile/` (rules), `ext/jira/src/agile_view/` (what crosses), `ext/jira/src/store/boards/view.rs` (the one read) |
| `ext/jira/` | Rust core, imported in TSX as `jira`. `src/folders.rs` decides the data and config folders. `src/timeline_view*` is the timeline service |
| `ext/jira/src/store/outbox*`, `overlay.rs`, `sync/engine/writes*.rs`, `sync/engine/moves*.rs`, `pending/moves.rs`, `moves_view.rs`, `writes_view.rs`, `library/changes.rs`, `library/moves.rs` | Changes to Jira (stories 8.1 to 8.4, local test server only, written, not run): the outbox file, the send protocol, the display overlay, the words, and moving/ranking issues in groups of 50 (no screen yet). See [docs/architecture.md](docs/architecture.md#changes-to-jira-stories-81-to-83-rust-half) |
| `src/timeline/` | The project timeline (Gantt): state, rows, layers, actions, and its stand-in for tests |
| `probes/timeline/` | Story 1.4's timeline probe: 5,000 issues with dates and blocker links, drawn in two ways to compare. Its own NSH app and Rust crate. Test code that never ships in the app |
| `probes/packaged/` | Packaged-app probe: its own NSH app, bundle ID and gate (`verify.sh`). Test code that never ships in the app |
| `tests/e2e/` | Test-only NSH app and tests for the end-to-end runner. Never ships |
| `scripts/e2e/` | End-to-end runner, mock Jira server, fixtures and scenarios |
| `scripts/verify.sh` | Required gate |
| `.claude/skills/` | NSH's guides for v0.7.2, also linked from `.agents/skills`. Do not edit |
| `docs/mockups/` | Approved look, with made-up data |
| `theme.json` | Light and dark design tokens |
| `nsh.json` | App identity, NSH version pin, native modules |
| `probes/` | Technical tests, not shipped. Each probe is its own NSH app: `probes/list/` (story 1.1) and its generator crate `probes/fixture/`. The gate checks them. See [docs/verification.md](docs/verification.md) |
| `.nsh/` | Generated. Do not edit or commit |

Commit `nsh.lock` and every `Cargo.lock` (`ext/jira/`, and the ones under `probes/`).

## Rules

- **Boundary:** keep the UI layer thin. TSX draws and handles input. Rust owns
  Jira, SQLite, sync, credentials, all data logic and all expensive work. Do not
  filter, sort, group or build trees in TSX. See
  [docs/architecture.md](docs/architecture.md#boundaries).
- **Never block the UI.** Network and database calls that TSX makes are
  `async` in Rust. Blocking work runs inside `blocking(...)`.
- **Types:** TSX types for Rust exports are generated. Change the Rust
  signature, then run `nsh check`. Do not write these types by hand.
- **Secrets:** never put a token in NSH `Storage`, SQLite, logs, fixtures,
  screenshots or test output. The only file that may hold a token is the user's own
  `credentials.json` in their config folder (plain text, mode 0600; the user decided on
  2026-11-29, "for now", not to use the keychain). It is never in the repo or in a fixture.
  Tests make fake ones in temporary folders. Never read, write or list the user's real
  config folder or that file.
- **Live Jira:** tests never call it. Use it only when the user asks. Reads
  only, unless the user approves a specific write.
- **ghit:** `../ghit` is a read-only reference. Copy code with its tests, then
  remove GitHub concepts. Do not depend on it or add adapters for it.
- **Design:** use the Linear and shadcn style in [docs/design.md](docs/design.md).
  Do not use Linear's name, logo, icons or other assets. Use theme tokens, not
  fixed colors.
- **Actions:** add every user action to the one action list. Its shortcut,
  palette entry and hints come from there. Do not call `keymap.bind` in feature
  code or type shortcut text by hand. An action is not done until it works from
  the keyboard, mouse and palette and its shortcut, if any, is shown.
- **Scope:** make the smallest change that completes the story. Do not add
  abstractions for future work.
- **Files:** one concern per file, under 800 lines. No `utils` or `helpers`
  files. Use `foo.rs` plus `foo/`, not `foo/mod.rs`. The one exception is
  `tests/common/mod.rs`, for shared Rust test code.
- **Lints:** fix the code. Do not silence a lint to pass the gate.
- **Docs:** update a doc in the same change that makes it wrong.

## NSH

- NSH is pre-1.0 and you probably do not know it. Read [docs/nsh.md](docs/nsh.md)
  first. Check every API in `.nsh/types/` or the crate source. Do not rely on
  memory. The types appear after the first `nsh check`.
- NSH's own guides are in `.claude/skills/`. Do not edit them. Rules in this file
  and `docs/` take priority over them.
- Only plain data can go from a background thread to the UI. Never call a
  `Callback` or signal outside the engine thread.
- The docs index is <https://nsh.dev/llms.txt>. Add `.md` to a page URL to get
  Markdown. The site can describe a newer version than our pin.
- Upgrade NSH in its own change. Update `nsh.json` and every `nsh-*` crate
  together, replace the copied guides in `.claude/skills/`, then run the gate, the visual check and the package check.
- Do not run `nsh update` as part of other work.

## Git

- Branch: `{feat,fix,docs,refactor,chore}/change-slug`
- PR title: `<prefix>: outcome`
- Commit or push only when the user asks.
- Give each parallel writer its own worktree.
