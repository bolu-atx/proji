# Relation map

The Map view (story 10.1) shows how saved issues connect: parents, blockers and other links, as a graph. Open it
with `Cmd+5`, `g m`, the rail or the palette. It reads saved data only. It needs no sync and sends nothing to Jira.

**Status:** built in story 10.1. The layout dialog (story 10.2) is built.

## Where the code is

| Part | Path |
| --- | --- |
| Graph, scope, filters, words of one edge | `ext/jira/src/map/graph.rs` (ported from ghit, with its tests) |
| Force layout | `ext/jira/src/map/physics.rs` (ported from ghit, with its tests) |
| The values that the layout dialog tunes: steps, ranges, defaults, saved text | `ext/jira/src/map/tuning.rs` (ported from ghit, with its tests) |
| Rank strip | `ext/jira/src/map/rank.rs` (ported from ghit, with its tests) |
| Camera, labels at each zoom, hit tests | `ext/jira/src/map/camera.rs` |
| The read of the store, the node limit, the layout | `ext/jira/src/map/build.rs` |
| Every sentence | `ext/jira/src/map/text.rs` |
| Answers from memory (labels, hits, focus, steps, fit, zoom, pins) | `ext/jira/src/map/answers.rs` |
| What crosses to TSX | `ext/jira/src/map/wire.rs`, the class `RelationMap` in `ext/jira/src/map.rs` |
| State, actions, drawing, sidebar | `src/map/` |
| The layout dialog | `src/map/map-layout-state.ts`, `src/map/map-layout-dialog.tsx` |

`Session.relationMap()` makes one `RelationMap`. TSX keeps one for each session. `prepare` reads SQLite and settles
the layout in `blocking(...)`, so it is `async`. The other members answer from memory in the same turn. Every call names
the prepared number. An old number answers `stale` or `null`, and TSX prepares again.

## Data

- **Nodes** are saved issues, normal and context issues. An epic is a normal node. A context issue is never a member
  of a project (as in `views::matches`): the project scope leaves it out, and a group shows it.
- **Edges** come only from saved data:
  - parent: `parent_id`, when the parent is saved and Jira did not say that it is not available;
  - blocks: a saved link whose type is a blocker type (`blockers::is_blocker_type`); the source blocks the target;
  - other: every other saved link type. It has no direction. Jira saves it on both ends: it counts once.
- Both ends of an edge must be saved. A link to an issue that is not saved is not drawn.
- **One edge per pair.** It holds all its kinds and directions. Rust writes its words, for example
  "APP-16 blocks APP-17" or "APP-1 blocks and is the parent of APP-2".
- **Node states** are the list's (`views::blocks`): Done (Jira's done category), Blocked (the list's blocked marker),
  Ready (to do or in progress, not blocked and not unknown), else Other ("Not known").

## Scope

- By default the map shows the **connected group** of the selected issue, with no hop limit. With no selection it shows
  the current project.
- `s` switches between the group and the **project**. The map is then about the issue selected at that moment.
- The project is the selected issue's, else the project of the Issues view, else the first saved project.
- **Limit: 300 nodes.** Above it, Rust keeps the nodes nearest to the centre: the fewest hops from the selected issue
  (with none, from the node with the most edges), then by key. It writes "N more issues are not shown".

## Filters

- Switches for blocker links, parent links and other links. An edge kind that is off does not join a group either.
- Closed issues: by default a done issue shows only when it blocks an open issue in scope, or when it is the selected
  issue. The "closed issues" switch shows every done issue in scope.
- Labels and epics, with the list's filter menu (`f`) and chips. An issue that does not match is not drawn, except the
  selected issue.
- The switches and the scope are saved in `map.view`, the filters in `map.filters` (NSH `Storage`). Pins are not saved.

## Layout

- ghit's force layout runs in Rust in `blocking(...)` until the layout settles or reaches 1,500 steps. The seed is
  fixed, so the same data gives the same layout.
- A node that was on the last map keeps its place when the data, the scope or a filter changes. Only new nodes
  move while the layout settles. A map with no new node runs no step.
- **Pins.** A drag of a node moves it, and it stays pinned where it is dropped. Nothing else moves. `x` unpins the
  selected node, and only that node settles again: the other nodes stay. A pin or an unpin made while a new map is
  prepared applies to that map too. If two unpins run at once, only the newer one is kept: the older one
  would undo it. Pins last for the session only.
- After a change in the layout dialog, the next prepare settles every node that is not pinned, not only the new ones.

## Layout dialog

`Shift+P`, the button at the top right of the canvas, or the palette ("Tune the map's layout") opens it. It lists seven
values. Each row has the name, the range, a step down, the value and a step up. Rust gives the names, the values, the
ranges, the steps and the defaults (`RelationMap.layoutSettings`). They are ghit's:

| Value | Step | Range | Default |
| --- | --- | --- | --- |
| Repulsion | 10 | 0 to 300 | 60 |
| Spring length | 1 | 1 to 30 | 6 |
| Spring strength | 0.01 | 0.00 to 0.50 | 0.08 |
| Gravity | 0.01 | 0.00 to 0.20 | 0.03 |
| Growth direction | one direction | Off, Left, Up, Right or Down (it goes round) | Right |
| Growth strength | 0.05 | 0.00 to 2.00 | 0.30 |
| Damping | 0.05 | 0.10 to 0.95 | 0.60 |

- A step at the end of a range does nothing, and its button is off.
- A change goes to Rust (`RelationMap.tune`), and TSX then prepares the map again. That prepare settles the map in
  `blocking(...)` with the new values: every node that is not pinned can move, and pinned nodes stay where they are. A
  prepare that was already running when the values changed settled with the old values, so Rust does not keep it, and the
  new prepare replaces it.
- "Reset to defaults" sets every value to its default and settles the map again. It is off when every value is the default.
- The values are saved in `map.layout` (NSH `Storage`), as Rust's text. At start, TSX gives the saved text to Rust
  (`RelationMap.loadLayout`). Rust checks it: a missing or bad value gets its default, a number out of range is held to
  the range, and a number is put on its step. TSX keeps the latest saved text, so the map of a new session gets the
  values of the last change.
- The dialog is a layer: no other action key runs while it is open. `Tab` moves through its buttons, and `Esc`, "Done" or
  a press on the backdrop closes it.

## Drawing

- One NSH `Canvas` draws the edges, then the nodes. The selected node and its chain of blockers are drawn last, in
  front.
- A blocker edge has an arrow at the blocked end. Parent edges are plain lines. Other links are dashed.
- A node is a box with its key and short title. The ring color is its state. A pinned node has a dot. A node with a
  label and pull requests (story 6.11) has a dot in the marker's color at the bottom right.
- Rust decides the label level of detail for the zoom: key and title, key only, or a dot.
- Only theme tokens give colors.
- TSX does no graph logic. Rust gives positions, states, words, labels and hit tests (`nodeAt`, `edgeAt`).

## Moving around

| What | Keys and pointer |
| --- | --- |
| Next or previous issue (by key) | `.` / `,` |
| Next or previous link of the selected issue | `]` / `[`; the link's words show at the bottom left |
| Details of the selected issue | `Enter`: the shared details pane |
| Move the map | `←` `→` `↑` `↓` or `h` `l` `k` `j`, a drag on empty space, the wheel |
| Zoom | `=` / `-`, a pinch, or Control and the wheel; about the pointer |
| Fit the map in the window | `0`, and the Fit button |
| Group or project | `s`, and the header button |
| Unpin | `x`, and the Unpin button |
| Layout dialog | `Shift+P`, and the button at the top right of the canvas |
| Rank strip | `n` / `Shift+N` step through ready work and bottlenecks |
| Select | a click on a node, or a row of the sidebar |
| Words of a link | a click on an edge |

`Enter`, `f`, `o`, `y`, `Shift+O`, `Shift+Y` and `r` work as in the list. The change screens' `a`, `p` and `c`
(assignee, parent, comment) act on the selected node. Their `s` and `l` (status, labels) do not work in the map context,
because `s` and `l` are the map's. They work from the details pane.

## Rank strip

The sidebar shows, from `rank.rs`:

- **Ready**: open issues that are not blocked, in a blocker link, those that unblock the most first;
- **Bottlenecks**: open issues that block open work, and how much;
- **Longest blocker chains**: the longest open chain of blockers in each epic.

It is safe with loops of blockers: each issue counts once and the walk ends.

## Screen readers

The canvas is hidden from screen readers. The same facts are in words:

- the card of the selected issue: key, title, status, state, epic, assignee, the pull request marker with its words
  (story 6.11) and every edge in words;
- the sidebar's list of the issues on the map, each with its state, its number of links and whether it is pinned.

## States

- Loading: "Loading the saved issues…".
- No saved issues: Rust's sentence and Sync now.
- Nothing matches: Rust's sentence and Clear filters (or the closed issues switch).
- An issue with no edges: it shows alone, with a note.
- The node limit: the note "N more issues are not shown".
- A loop of blockers: it is drawn, with the note "A loop of blockers: …". Nothing hangs.

## Tests

- Rust: the ported tests in `ext/jira/src/map/*_tests.rs` (`tuning_tests.rs`: the steps, ranges, the growth cycle and the
  check of saved text), and `ext/jira/tests/map_view.rs` (the Jira data, the scopes, the limit, a deterministic layout,
  kept positions, pins, a loop, a tuned value that settles the map again with its pins, a prepare that runs during a
  change, and two unpins at once). `src/map/map-layout-state.test.ts` checks that a new session gets the latest saved
  values.
- UI: `src/map/map.test.tsx` (also the layout dialog: its keys, button and palette entry, a step, a reset, saving and the
  saved values at start) and `src/map/map-actions.test.ts`, with the stand-ins `src/map/sample-map.ts` and
  `src/map/sample-tuning.ts`.
- End to end: `scripts/e2e/scenarios/full-map` (`tests/e2e/full-map.test.tsx`).
