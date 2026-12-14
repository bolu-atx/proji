# Relation map

The Map view (story 10.1) shows how saved issues connect: parents, blockers and other links, as a graph. Open it
with `Cmd+5`, `g m`, the rail or the palette. It reads saved data only. It needs no sync and sends nothing to Jira.

**Status:** built in story 10.1. Story 10.3 replaced the force layout (and the layout dialog of story 10.2) with epic
lanes in blocker order.

## Where the code is

| Part | Path |
| --- | --- |
| Graph, scope, filters, words of one edge | `ext/jira/src/map/graph.rs` (ported from ghit, with its tests) |
| The three hierarchies, subtask anchors, the folded tree of `Epics and stories` | `ext/jira/src/map/tree.rs` |
| Epic lanes: which lane an issue is in, their order, counts and default folding | `ext/jira/src/map/lanes.rs` |
| The layered layout: columns, rows, loop breaking, barycenter order, critical path | `ext/jira/src/map/layered.rs` (with `layered_tests.rs`) |
| The answers for every issue in scope, taken to the issues that show | `ext/jira/src/map/shown.rs` |
| Rank strip | `ext/jira/src/map/rank.rs` (ported from ghit, with its tests) |
| Camera, titles at each zoom, curves, hit tests | `ext/jira/src/map/camera.rs` |
| The read of the store, the hierarchy, the lanes, the node limit, the layout | `ext/jira/src/map/build.rs` |
| Every sentence | `ext/jira/src/map/text.rs` |
| Answers from memory (labels, hits, focus, steps, fit, zoom) | `ext/jira/src/map/answers.rs` |
| What crosses to TSX | `ext/jira/src/map/wire.rs`, the class `RelationMap` in `ext/jira/src/map.rs` |
| State, actions, sidebar | `src/map/`; one lane toggle in `src/map/map-lanes.ts` |
| Drawing on the canvas | `src/map/map-draw.ts` (lanes, columns, curves, headers), `src/map/map-draw-card.ts` (one card) |

`Session.relationMap()` makes one `RelationMap`. TSX keeps one for each session. `prepare` reads SQLite and lays
out the map in `blocking(...)`, so it is `async`. The other members answer from memory in the same turn. Every call names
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
- **Limit: 300 nodes in open lanes.** Every node of an open lane counts, the epic at its head too. A folded lane's
  issues and its epic do not count. A subtask whose story is cut goes too. Above the limit, Rust keeps the nodes nearest to the centre: the fewest hops from the selected issue (with none, from
  the node with the most edges), then by key. It writes "N more issues are not shown".

## Filters

- Switches for blocker links, parent links and other links. An edge kind that is off does not join a group either.
- Closed issues: by default a done issue shows only when it blocks an open issue in scope, or when it is the selected
  issue. The "closed issues" switch shows every done issue in scope.
- Labels and epics, with the list's filter menu (`f`) and chips. An issue that does not match is not drawn, except the
  selected issue.
- The switches, the scope and the hierarchy are saved in `map.view`, the filters in `map.filters` (NSH `Storage`).
  Which lanes are open is not saved. The first read deletes `map.layout`, the values of the old layout dialog.

## Hierarchy

`Shift+P`, the header's tree button or the palette ("Change the map's hierarchy") goes to the next one, and round again:

| Hierarchy | Words | What shows |
| --- | --- | --- |
| `full` (default) | Full tree | Epic lanes. Each subtask sits in a row under its story (its topmost parent that is not an epic). |
| `stories` | No subtasks | Epic lanes. Subtasks are not drawn: their links go to their story, and the story's card counts them. |
| `blockers` | Blockers only | No lanes and no rows: only the blocker order places the issues. |

## Layout

Rust lays out the map with the layered (Sugiyama) method in `blocking(...)`. It is deterministic: the same data and the
same choices always give the same positions. Nothing moves by hand, and nothing is pinned.

- **Lanes** run across, one for each epic, in key order. "No epic" is the last lane. The epic heads its lane: it has no
  card, and the lane header shows its key, name, a progress bar and the counts ("N issues · B blocked", "P% done").
  The counts include done issues that the map does not show.
- **Folding.** In the group scope every lane starts open. In the project scope only the lane of the selected issue
  starts open. `Space` (the chosen lane), a click on a lane header, a row of the sidebar's "Lanes" list, or the palette
  ("Open or fold the lane") opens or folds it. A toggle decides from the choices not yet laid out first, so a second
  toggle before the map is laid out again undoes the first. A folded lane is one summary row. The choice lasts while the map is about
  the same issue: `s` and a new issue go back to the defaults.
- **Whole map first.** The columns, the broken loops, the critical path, the "blocks N" pills and the rank strip come
  from every issue in scope, before lanes fold and before the limit. So folding a lane never moves another lane's
  issues: an issue whose blocker is in a folded lane stays in "Next". Rank strip rows show only for issues on the map.
- **Columns** follow blocker depth, left to right. Only open blocker links count (both ends not done). The column of an
  open issue is the length of the longest chain of open blocker links that ends at it. Every done issue goes in one last
  column, "Done", right after the last column that has an open issue on the map. The headers are "Start now", "Next", "Then +2", "Then +3", … and "Done".
- **Units.** A story and the subtasks under it move as one unit. A blocker link inside one unit does not count.
- **Loops.** A walk in key order breaks each loop of open blocker links between units: it drops the link that closes
  the loop. A loop through a done issue is no loop. A loop through a subtask is a loop of its story. The broken link is
  drawn red and dashed, and the note "A loop of blockers: …" names the units of the first loop whose broken link is on
  the map, so the note and the red link always match.
- **Resizing.** When the canvas changes size (a note, the details pane), the top left of the map stays where it was.
- **Order** in a cell (one lane, one column) starts in key order. Four barycenter sweeps, left to right and back, move
  each unit toward its blocker neighbours. Ties go to the lower key.
- **Critical path.** The longest chain of open blocker links (without broken links) is drawn with thicker accent curves
  and card borders.

## Drawing

- One NSH `Canvas`. TSX draws Rust's positions, sizes, curves, titles and words with the camera, in this order: lane
  bands, column guides, curves, cards, then the sticky lane headers at the left and the column headers at the top.
- **Cards** are rounded. Each has a state bar and dot, the key in a mono font, the title cut to fit (Rust's), the
  assignee's initials in a circle, and the pull request dot (story 6.11). A subtask has a smaller one-line card. Rust
  decides the level of detail for the zoom: card with title, key only, or a block of color.
- **"Blocks N"** pill over a card that blocks open work: warning for 1 to 2, a stronger warning for 3 to 5, danger for
  more (`pillTone`).
- **Curves** run smoothly from the right side of a card to the left side of the next, with an arrow at the blocked end.
  Blocker links always show. Parent links and other links show only on the selected issue (dashed).
- **Focus.** When an issue is selected, the cards and curves outside its blocker chain (upstream and downstream) dim.
  Selecting an epic dims nothing.
- Only theme tokens give colors.
- TSX does no graph logic. Rust gives positions, states, words, titles and hit tests (`laneAt`, `nodeAt`, `edgeAt`).

## Moving around

| What | Keys and pointer |
| --- | --- |
| Next or previous issue (by key) | `.` / `,` |
| Next or previous link of the selected issue | `]` / `[`; the link's words show at the bottom left |
| Details of the selected issue | `Enter`: the shared details pane |
| Move the map | `←` `→` `↑` `↓` or `h` `l` `k` `j`, a drag, the wheel |
| Zoom | `=` / `-`, a pinch, or Control and the wheel; about the pointer |
| Fit the map in the window | `0`, and the Fit button |
| Group or project | `s`, and the header button |
| Open or fold the chosen lane | `Space`, a click on its header, a row of the sidebar's "Lanes" list |
| Next hierarchy | `Shift+P`, and the header's tree button |
| Rank strip | `n` / `Shift+N` step through ready work and bottlenecks |
| Select | a click on a card, or a row of the sidebar; a click on a lane header selects its epic |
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
- the sidebar's "Lanes" list: each lane's epic, its counts, and whether it is open or folded;
- the sidebar's list of the issues on the map, each with its state, its column, how many open issues it blocks, its
  subtasks and its number of links.

## States

- Loading: "Loading the saved issues…".
- No saved issues: Rust's sentence and Sync now.
- Nothing matches: Rust's sentence and Clear filters (or the closed issues switch).
- An issue with no edges: it shows alone, with a note.
- The node limit: the note "N more issues are not shown" (only issues in open lanes count).
- A loop of blockers: it is drawn, with one link red and dashed and the note "A loop of blockers: …". Nothing hangs.

## Tests

- Rust: the ported tests in `ext/jira/src/map/*_tests.rs` (`layered_tests.rs`: columns, the done column, the loop break
  order, loops through a done issue and through a subtask, a hidden blocker, subtask rows, lane heights and folded
  lanes, barycenter order, the critical path, the same layout twice), and `ext/jira/tests/map_view.rs` (the Jira data,
  the scopes, lanes from epics, folded lanes and their counts, the three hierarchies, the filters, the limit that counts
  only open lanes, a blocker in a folded lane and one cut by the limit, loops, the same layout twice, and the demo
  fixture `jira-demo.json` laid out: exactly 300 nodes and 545 more).
- UI: `src/map/map.test.tsx` (lanes open and fold with `Space`, a click on the header, the sidebar and the palette;
  `Shift+P` goes through the hierarchies and is saved; the top left stays put on a resize; `map.layout` is deleted),
  `src/map/map-lanes.test.ts` (a double toggle), `src/map/map-draw.test.ts` (focus dimming and the "blocks N"
  pill, on a recording context) and `src/map/map-actions.test.ts`, with the stand-in `src/map/sample-map.ts`.
- End to end: `scripts/e2e/scenarios/full-map` (`tests/e2e/full-map.test.tsx`: the columns of a chain, lanes in the
  project scope, `Space` and `Shift+P` on the real Rust core).
