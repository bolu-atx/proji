# Vision

proji makes daily Jira work fast and calm. Open the app, see your work at once, and
move through it from the keyboard, even when Jira is slow or offline.

The app is for one person who works in Jira Cloud on a Mac. Jira stays the
source of truth. The app keeps a local copy to make reading fast.

## Goals

1. **Instant:** show cached issues without waiting for the network.
2. **Trustworthy:** show the last sync time and any error. Never show a failed
   or partial sync as complete.
3. **Keyboard-first:** every action works from the keyboard and mouse, and is
   in the command palette. The app shows its shortcuts where people need them.
   See [shortcuts.md](shortcuts.md).
4. **Connected:** show how work fits together. Epics, stories and subtasks
   form a tree. Blockers and links are easy to see and follow. See
   [relationships.md](relationships.md). A project timeline shows when work is
   planned. See [timeline.md](timeline.md).
5. **Focused:** a dense, quiet, Linear-like interface in light and dark themes.
6. **Private:** data goes only between this Mac and the user's Jira site. No
   telemetry. No proxy: the app ignores proxy settings (the user needs none). Tokens come
   from the environment, a token command or the user's own `credentials.json` file in the
   config folder. For now the app does not use the macOS keychain (the user's decision,
   2026-11-29). The file holds the token as plain text: programs that run as this user can
   read it, and backups may include it.

## First release

- My Issues, All Issues and project views
- Issues as an indented tree or a grouped list, with collapse, sort and
  filter
- An app rail to switch between views. Planning and Sprint appear once they are
  built
- Blocked and blocking markers in the list
- A read-only Gantt timeline for each project, filtered by label or epic
- Issue details: description, comments, properties, parents, children, blockers
  and other links
- Shortcuts, `g` sequences, a hint bar and a searchable `?` help screen
- Command palette, local search and Jira search
- Background sync, forced refresh and visible sync status
- Open in browser and copy issue key

Read-only Planning and Sprint views come next. After that come status changes,
assignment, comments, and moving issues between sprints, the backlog and board
columns. ghit has none of these for Jira, so they are new work.

Next is milestone M9, "Edit and organize issues": adding and removing labels,
changes on a real Jira site (off by default, and only where the user allows
them), a choice of the shown fields, and more ways to group issues. Adding and
removing labels works against the local test server (#77). The rest is not built
yet.

## Relation map (story 10.1)

The Map view shows how saved issues connect: parents, blockers and other links, as a graph. It opens on the
connected group of the selected issue, and `s` shows the whole project. A rank strip beside it lists ready work,
bottlenecks and the longest open chain of blockers in each epic. It reads only saved data and sends nothing to Jira.
The rules are in [map.md](map.md).

## Not in the first release

GitHub PRs beyond the read-only list of an issue's linked pull requests in its details (story 4.6), boards, sprints, custom
fields other than the chosen start date, editing dates, issue creation, offline writes, Jira Server or Data Center, multiple
Jira sites, and platforms other than macOS.

## Principles

- **Speed is a feature.** Interaction never waits for the network.
- **Honest state beats a clean screen.** Show stale, loading and failed states.
- **Do less, well.** This is not a full Jira replacement.
- **Prove risky parts first.** NSH is new. Test it before we depend on it.

## Performance targets

These targets are guidance, not pass or fail limits. Use them to find slow
parts. If a result is over a target, consider how far over it is and how the
app feels. Do not build special tools only to prove that a target is met.
Measure with 5,000 cached issues in a packaged release build, and say what the
measurement leaves out.

| Measure | Target |
| --- | --- |
| Launch to cached list | under 1 second |
| Key press to visible selection change | under 50 ms |
| Open an issue with cached details | under 100 ms |
| List scrolling | no visible stutter |

## Decisions

**Agreed:** NSH for the UI, a modern Linear and shadcn look
([design.md](design.md)), local SQLite, periodic sync and
forced refresh, plus:

| Topic | Decision |
| --- | --- |
| Name | proji |
| Bundle ID | `com.boluatx.proji` |
| Writes | After the read-only release |
| Jira scope | One site, many projects |
| GitHub PRs | Left out |
| Platform | macOS only |
| Architecture | TSX UI with an in-process Rust core |
| ghit code | Copy the useful parts and their tests |
| Views | App rail with Issues, Planning, Sprint and Gantt. See [views.md](views.md) |
| First release | Issues and Gantt. Planning and Sprint come next and are read-only at first |
| Closed issues | Keep for 90 days by default |
| Testing | ghit's approach: unit tests and a mock Jira server |
