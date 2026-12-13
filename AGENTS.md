# proji agent guide

proji is a keyboard-first macOS app for Jira Cloud. It is built with
[NSH](https://nsh.dev): a TSX UI and an in-process Rust core. Its bundle ID is
`com.boluatx.proji`. Do not change the ID: saved data (and keychain items, if the
app ever uses the keychain again) can depend on it.

**Status:** all the planned screens are built: onboarding, Issues, Planning, Sprint, the project timeline (Gantt), issue
details and relationships, sort and filter, the find window, the command palette, Settings, and the change screens. Rust
syncs issues and boards in the background. Moving and ranking issues works in Planning and Sprint. A Sprint card can be dragged to
another lane, which opens the same column menu as `m`; dragging Planning rows is not built (story 8.4, #34). Their Rust and headless UI
tests run in the gate, and so do the end-to-end scenarios, which do not cover every screen. The tests use made-up data and
a mock Jira.
**Changes to Jira can be sent to a local test server, and to a real site only with a permission that a person turns
on in Settings (stories 8.6 and 8.9).** On 2026-12-01 the user approved one trial: a script, not the app, moved one SCRUM issue
to a sprint and back (results on #100). **No other change by an agent is approved.** The user can make changes in the app. Not done: the speed checks (#27 and story 1.2), the release
checklist (#20) and most checks by a person in a real window. The local Jira launcher has opened the app (2026-12-12, jira-full and jira-demo); no person has gone through its cases yet. The only other results
from a real Jira site are those of reads (GET). The docs describe the target unless they say that something works today.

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
| Change the relation map | [docs/map.md](docs/map.md) |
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
- The user must approve specific live Jira writes before anyone makes one, and
  before M8 or M9 is released. A milestone or an issue approves none.
- A PR starts with `Closes #N` and reports results as described in
  [docs/verification.md](docs/verification.md).

## Commands

```bash
./scripts/verify.sh          # required gate. The coordinator runs it at the end of each phase
scripts/safe-env.sh nsh run --background         # dev app, does not take keyboard focus
scripts/safe-env.sh nsh test --filter "<name>"   # matching UI and Rust tests
nsh package --target macos   # .nsh/out/proji.app, ad hoc signed
scripts/release.sh X.Y.Z     # the release zip and notes in dist/ (docs/verification.md#releases)
scripts/publish-release.sh X.Y.Z TLDR_FILE   # gate, build, tag and a draft GitHub release (or /release X.Y.Z)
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
| `src/changes/` | The screens for changes to Jira (stories 8.1 to 8.3, 8.5 and 8.12): status menu `s`, assignee menu `a`, label menu `l`, parent menu `p`, comment editor `c`, the changes of the shown issue, the list of open changes. A local test server, or a real site with a permission (story 8.6) |
| `src/app-actions.ts` | The app's action list |
| `src/onboarding/` | First-run onboarding screen, its state and actions, and a test app. Rust side: `ext/jira/src/onboarding/` |
| `src/start/` | The root of the app: onboarding or the Issues view, and the way between them |
| `src/find/`, `ext/jira/src/finder.rs`, `remote_view.rs`, `sync/engine/search.rs` | The find window (`Cmd+F`): quick find and Jira search, stories 6.1 and 6.2 |
| `src/fields/` | The shown fields (story 7.4): the "Display" menu, the choices for each view and board, and which columns have room. Rust writes the values |
| `src/toasts/` | The window's toasts (story 8.11): what each action did, for every view. Every `say` of the views and the change screens ends here |
| `src/hint-bar.tsx` | Hint bar, with its `?` that opens the help. `src/ui/kbd.tsx` is `Kbd` |
| `src/palette/` | The command palette (`Cmd+K`) and the shortcut help (`?`): their two actions, the layers they open, the rows made from the action list, and the one place where a chosen action runs |
| `src/issues/` sort and filter | `list-filter-state.ts` (choices, layer), `filter-menu.tsx`, `sort-menu.tsx`, `filter-chips.tsx`; `src/ui/popup-menu.tsx` and `choice-list.tsx` wrap `Popover` and `Command`. Rust: `ext/jira/src/views/{sort,filter,choices}.rs`, `priorities.rs` |
| `src/issues/details*.ts(x)`, `src/ui/rich-text.tsx` | The details pane (story 4.1). `RichText` is the only file that imports `TextView`: all Jira text goes through it |
| `src/usage/`, `ext/jira/src/usage.rs` | The request light at the bottom of the rail (story 6.5). Rust counts, decides the light and writes the words |
| `src/settings/` | The Settings view (story 6.3): state, actions, screen, stand-in and test app. Rust: `ext/jira/src/settings/`, called as `Session` members |
| `src/boards/` | Planning and Sprint (stories 7.2 and 7.3): the shared board choice, the two states, the lists, lanes, cards, the sidebars, the actions and a stand-in. Rust side: `ext/jira/src/agile/` (rules), `ext/jira/src/agile_view/` (what crosses), `ext/jira/src/store/boards/view.rs` (the one read) |
| `ext/jira/src/sync/engine/queue.rs`, `queue_send.rs`, `queue_ask.rs`, `store/seen.rs`, `store/outbox/{queue,owner}.rs`, `pending/queue_time.rs`, `permission/stamp.rs`, `src/changes/quit-*` | Changes sent in the background (story 8.10: status, assignee, labels, parents, moves and comments) and the question before quitting. See [docs/architecture.md](docs/architecture.md#the-queue-story-810-syncenginequeuers) |
| `ext/jira/` | Rust core, imported in TSX as `jira`. `src/folders.rs` decides the data and config folders. `src/timeline_view*` is the timeline service |
| `ext/jira/src/store/outbox*`, `overlay.rs`, `sync/engine/writes*.rs`, `sync/engine/moves*.rs`, `pending/moves.rs`, `moves_view.rs`, `writes_view.rs`, `library/changes.rs`, `library/moves.rs` | Changes to Jira (stories 8.1 to 8.5, a test server, or a permitted real site: `permission.rs`, `sync/engine/real.rs`, `settings/real.rs`; labels are in `sync/engine/writes_labels.rs`, parents in `sync/engine/writes_parent.rs` and `overlay/parent.rs`): the outbox file, the send protocol, the display overlay, the words, and moving/ranking issues in groups of 50 (the screens are in `src/boards/`). See [docs/architecture.md](docs/architecture.md#changes-to-jira-stories-81-to-83-rust-half) |
| `src/timeline/` | The project timeline (Gantt): state, rows, layers, actions, and its stand-in for tests |
| `src/map/`, `ext/jira/src/map/` | The relation map (story 10.1): graph, layout, rank strip and words in Rust (`RelationMap`, from `Session.relationMap()`); the state, actions, `Canvas` drawing, sidebar and stand-in in TSX. See [docs/map.md](docs/map.md) |
| `probes/timeline/` | Story 1.4's timeline probe: 5,000 issues with dates and blocker links, drawn in two ways to compare. Its own NSH app and Rust crate. Test code that never ships in the app |
| `probes/packaged/` | Packaged-app probe: its own NSH app, bundle ID and gate (`verify.sh`). Test code that never ships in the app |
| `tests/e2e/` | Test-only NSH app and tests for the end-to-end runner. Never ships |
| `scripts/e2e/` | End-to-end runner, mock Jira server, fixtures and scenarios |
| `scripts/verify.sh` | Required gate |
| `scripts/install-nsh.sh`, `scripts/release*.sh`, `scripts/publish-release.sh`, `.claude/commands/release.md` | Releases (story 6.7), built on this Mac: the zip, the notes (TL;DR, pull requests, commits), the tag and a draft GitHub release. macOS arm64 only, ad hoc signed |
| `.claude/skills/` | NSH's guides for v0.8.0, also linked from `.agents/skills`. Do not edit |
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
- Upgrade NSH in its own change. Update `nsh.json`, every `nsh-*` crate and the pinned
  version and SHA-256 in `scripts/install-nsh.sh` together, replace the copied guides in `.claude/skills/`, then run the gate, the visual check and the package check.
- Do not run `nsh update` as part of other work.

## Git

- Branch: `{feat,fix,docs,refactor,chore}/change-slug`
- PR title: `<prefix>: outcome`
- Commit or push only when the user asks.
- Give each parallel writer its own worktree.
