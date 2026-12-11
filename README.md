# proji

A fast, keyboard-first macOS app for Jira Cloud.

proji keeps a local copy of your Jira issues, so the app opens at once and stays usable when Jira is slow
or offline. You move through your work from the keyboard. Jira stays the source of truth.

![proji: the issue tree, issue details, the timeline and quick find, with made-up data](docs/screenshots/tour.gif)

> **Status: early, for one person's daily use.** The screens below are built and tested against a mock Jira.
> Reads from a real Jira site work. Changes to a real site are off by default, and only a person can turn
> them on, in Settings. Few things have been checked by a person in a real window. See
> [What works today](#what-works-today).

## Goals

1. **Instant.** Show saved issues without waiting for the network.
2. **Trustworthy.** Show the last sync time and every error. Never show a failed or partial sync as complete.
3. **Keyboard-first.** Every action works from the keyboard, the mouse and the command palette, and its
   shortcut shows where you need it.
4. **Connected.** Show how work fits together: epics, stories and subtasks as a tree, blockers and links,
   and a project timeline.
5. **Focused.** A dense, quiet interface in light and dark themes.
6. **Private.** Data goes only between your Mac and your Jira site. No telemetry, no proxy.

More in [docs/vision.md](docs/vision.md).

## What works today

- **Issues:** My Issues, All Issues and project views, as an indented tree or a grouped list. Sort,
  filter, collapse, blocked and blocking markers.
- **Issue details:** description, comments, properties, parents, children, blockers and other links.
- **Planning and Sprint:** sprints, the backlog and the sprint board, grouped by person if you want.
- **Timeline:** a Gantt chart for each project, filtered by label or epic.
- **Find and palette:** `Cmd+F` for quick find and Jira search, `Cmd+K` for every action, `?` for all
  shortcuts.
- **Background sync:** issues and boards sync while you work. A light in the rail shows Jira request use and
  rate limits.
- **Changes to Jira:** status, assignee, labels, comments, and moves between sprints and the backlog.
  - Each change is saved at once and sent in the background. You never wait for Jira.
  - The issue shows the change at once, marked Pending, until Jira confirms it.
  - Drag a Sprint card to another lane, or press `m`, to move it to another column.
- **Links:** `proji://issue/APP-143` opens a saved issue in proji, as quick find does (an issue that is not saved
  opens in Jira). A launcher or a script can use it: `open "proji://issue/APP-143"`.

Not built yet: dragging Planning rows, the speed checks and the release checklist. The plan is in
[GitHub Issues](https://github.com/bolu-atx/proji/issues).

## Quick start

### Requirements

- macOS 14 or later
- [NSH](https://nsh.dev) 0.8.0 (the exact version: `nsh.json` refuses others)
- [rustup](https://rustup.rs). `rust-toolchain.toml` picks Rust 1.100.0 for you.
- A Jira Cloud site and an [API token](https://id.atlassian.com/manage-profile/security/api-tokens)

```bash
nsh --version     # nsh 0.8.0
rustc --version   # rustc 1.100.0 (run it in the repository)
```

The first build downloads dependencies and can take up to 4 minutes. Later builds take seconds.

### Build and open the app

```bash
git clone https://github.com/bolu-atx/proji.git
cd proji
nsh package --target macos   # makes .nsh/out/proji.app, signed ad hoc
open .nsh/out/proji.app
```

At the first start, proji sets up its files and asks for your Jira site, your email and an API token, with
links to where you make one.

### Try it with made-up data first

```bash
scripts/local-jira.sh
```

This starts a mock Jira with a full set of made-up issues, and a separate copy of the app named
"proji local". It never reads your real settings or token, and never contacts a real Jira site. Close the
window to stop both.

## Configuration

proji keeps its files in `~/Library/Application Support/com.boluatx.proji`. Two variables move them:
`PROJI_CONFIG_DIR` and `PROJI_DATA_DIR`.

- **`config.toml`:** `site` (https), `email`, `projects` (a list of project keys), and the optional
  `token_command` and `start_date_field`. The app refuses unknown keys, and any key that looks like a token.
- **The token** comes from the first of these that is set:
  1. the `JIRA_API_TOKEN` variable;
  2. `token_command` in `config.toml`: a program (no shell) that prints the token, for example a password
     manager's command line;
  3. `credentials.json` in the config folder, which onboarding writes: `{"site", "email", "token"}`.

## Architecture

proji is an [NSH](https://nsh.dev) app: a TSX user interface and a Rust core in the same process.

```text
┌──────────────────────────── proji.app ────────────────────────────┐
│  TSX UI (App.tsx, src/)            draws, handles input            │
│     │  generated types, async calls, plain data back               │
│  Rust core (ext/jira/)             all data logic and slow work    │
│     ├─ Jira client      REST v3 and Agile 1.0, retries, rate limits│
│     ├─ sync engine      background sync of issues and boards       │
│     ├─ SQLite store     the local copy of issues and boards        │
│     ├─ outbox + queue   changes: saved first, sent in the background│
│     └─ views            trees, groups, sort, filter, boards, Gantt │
└─────────────────────────────────────────────────────────────────────┘
```

- **The UI layer is thin.** TSX draws and handles input. Rust owns Jira, SQLite, sync, credentials, all data
  logic (filter, sort, group, trees) and every slow task. Network and database calls never block the UI.
- **One action list.** Every user action is in one list: its shortcut, palette entry and hints come from
  there.
- **Changes are queued.** A change is saved in a local outbox as `Queued` and sent by one background thread
  for each session, one at a time. Before each request, proji reads Jira again to check that nothing
  changed. A request that may have reached Jira is never sent twice: its result is "unclear" until a read
  proves it.
- **Types cross by generation.** TSX types for Rust exports are generated by `nsh check`. They are never
  written by hand.

More in [docs/architecture.md](docs/architecture.md).

## Security and privacy

- **Your token.** It lives only in your environment, your `token_command`, or your own `credentials.json`.
  It is never stored in the app's storage, the database, logs, screenshots or test data, and errors hide it.
- **`credentials.json` is plain text** (mode 0600). For now proji does not use the macOS keychain. Any
  program that runs as you can read the file, and backups may include it. Use `token_command` with a
  password manager if you want the token kept out of a file.
- **No telemetry and no proxy.** proji talks only to your Jira site. It ignores proxy settings.
- **Changes to a real site are off by default.** Nothing is sent until you turn on a permission in Settings.
  The permission names the site, the account, the projects and the kinds of change. Each change keeps the
  permission it was made under. Turning it off, disconnecting, or changing the account, site or token cancels
  what waits. Changes wait at most 10 minutes and are never sent after a restart.
- **Tests never call a real Jira site.** They use a mock server and made-up data. Anything that runs the app
  in development goes through `scripts/safe-env.sh`: empty temporary folders, no tokens, and no live Jira.

## Development

```bash
./scripts/verify.sh                               # the full gate: format, lint, Rust and UI tests, end-to-end
scripts/safe-env.sh nsh run --background          # the dev app, with empty folders and no live Jira
scripts/safe-env.sh nsh test --filter "<name>"    # matching UI and Rust tests
nsh package --target macos                        # .nsh/out/proji.app
```

Read [AGENTS.md](AGENTS.md) before you change code. It has the rules for the boundary, actions, files and
tests, and links to the docs for each area.

| Path | Holds |
| --- | --- |
| `App.tsx`, `src/` | The UI: views, actions, layout |
| `ext/jira/` | The Rust core |
| `tests/e2e/`, `scripts/e2e/` | End-to-end tests and the mock Jira |
| `probes/` | Technical experiments, not shipped |
| `docs/` | Vision, architecture, design, shortcuts, verification |

## License

[MIT](LICENSE)
