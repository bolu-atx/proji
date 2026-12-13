# App rail and views

The app rail is a narrow strip on the far left. It switches between the main
views.

| View | Keys | Shows | Story |
| --- | --- | --- | --- |
| Issues | `Cmd+1` | Tree and status layouts, see [relationships.md](relationships.md) | 2.5, 2.6 |
| Planning | `Cmd+2` | Sprints and backlog | 7.2 |
| Sprint | `Cmd+3` | Board for one sprint | 7.3 |
| Gantt | `Cmd+4` | Project timeline, see [timeline.md](timeline.md) | 5.1 |
| Map | `Cmd+5` | Relation map, see [map.md](map.md) | 10.1 |

**Status:** the rail, the sidebar and `Cmd+\` exist (story 2.2). The Issues view works since
stories 2.5 and 2.6: the rail shows it, and `Cmd+1` moves the focus to
the list. **Planning and Sprint exist since stories 7.2 and 7.3:** `Cmd+2` or `g p`, `Cmd+3` or `g s`. People can reorder issues only with a local test server (story 8.4). They can move issues between sprints and the backlog there too, and on a real site with a permission (story 8.9). With a permission (story 8.6) a Sprint card can move to another column on a real site, which is a status change. They show a Scrum board or a team-managed board with sprints (Rust's saved board state decides, never a type check in TSX). The code is in `ext/jira/src/agile/` (the rules, plus `assemble.rs` and `filters.rs`), `ext/jira/src/agile_view/` (what crosses to TSX) and `src/boards/`. **Gantt exists since stories 5.1 to
5.3:** `Cmd+4` or `g t`, with the project of the Issues view if it shows one, else the last project, else a choice of the saved
projects. **The Map exists since story 10.1:** `Cmd+5` or `g m`, on the connected group of the selected issue ([map.md](map.md)). The last view is saved (`app.view`) and shown at the next start. The sidebar starts hidden in Gantt in a window narrower than 1100 points. The
rail takes a typed list of views (`src/layout/rail.tsx`). A test-only app shows
it with four views. The sidebar choice is saved for each view in `Storage`, as
`sidebar.<view>`, and `sidebar.none` while there is no view. The app reads the choices
of all views once at start. The sidebar does not show until its choice is known, so it
never shows and then hides. A failed read, or one that takes over 300 ms, shows it, and a
late result changes nothing. A toggle before then wins. Story 7.1
saves the board data that Planning and Sprint show. The user approved the [mockups](mockups/). They use
made-up data and only show the look. They do not show exact behavior. If a
mockup and a doc differ, follow the doc. Do not copy the mockup code.

## Title bar

- After the sidebar button, the title bar shows the project of the view on screen. My Issues and All Issues show "All
  projects", or the name of the project if only one is saved. Planning and Sprint show the project of the board. With no
  project, it shows nothing.
- At the right, it shows the name of the account of the saved issues (`SyncStatus.accountName`). It needs no request, so it
  works offline. Before the first sync, it shows nothing.
- Beside the person's icon, at its left, a button switches between light and dark (`src/color-scheme-state.ts`, no key, also in the palette).
  Its icon shows what a press gives. The choice is saved (`colorScheme`). With no choice the app follows the Mac, and "Use the
  light or dark setting of this Mac" in the palette goes back to that. Onboarding has no button.
- The project and the name are plain text, so a press on them still moves the window. Long names are cut off with "…".

## Rail

- The rail is 64 points wide. Each view has an icon and a label. Settings is at
  the bottom (story 6.3: `Cmd+,`, the palette, and the timeline's closed-issue
  notice open it). It has no sidebar and no details pane. Leave space at the top for the macOS window
  buttons.
- Show a view only when it works. Its keys never change, so Gantt is always
  `Cmd+4`. Until a view exists, its keys do nothing.
- **Request light (story 6.5).** Below Settings, three lamps (green, yellow, red) and a word. At most one lamp is on: none is "No data",
  then "OK", "Near" and "Limited". The pointer shows the requests of the last minute and hour, by kind, and what Jira said.
  It is not an action: a press does nothing. Rust counts and decides (`ext/jira/src/usage.rs`, rules in
  [architecture.md](architecture.md#request-use-story-65)). `src/usage/` reads it again every 2 seconds, with no request.
- Every other rail item is an action, with a tooltip that shows its shortcut. The
  current view does not rely on color alone. Screen readers announce it.
- The sidebar changes with the view. `Cmd+\` shows or hides it, and the app
  remembers the choice for each view. The rail stays visible.
- At 1000x640, Gantt starts with the sidebar hidden. Opening it uses space from
  the dates. The mockup shows only about four weeks of dates with it open.
- Each view remembers its project or board, filters, selection and scroll
  position. If the selected issue is also in the next view, keep it selected.
- Switching views uses saved data. It never waits for the network or starts a
  sync.

## Planning and Sprint

**Open changes (story 8).** Status, assignee, label and parent changes and moves between sprints and the backlog are sent in the background (story 8.10): the menu closes when the change is saved, not when Jira answers. An open parent change (story 8.12) shows the issue under its new parent in the tree, the epic column and filter and on a card; epic progress and the relationships pane keep the synced parent until a sync confirms it, and the list of open changes says `Parent APP-50` or `No parent`. A row or card shows a status or an assignee that a person changed and Jira has not confirmed, with words (`In Progress (pending)`, `Bo (unclear)`). An open move or rank has words too (`Moving to Sprint 15 (pending)`, `May have moved to Backlog (unclear)`, `New order (pending)`), and an open move to another place shows the row or card in its new sprint or the backlog at once, at the end, while it is pending or unclear, and after it is done until the board is read again. If it is rejected, not sent or not made, or a person closes it, it goes back. An open status change (also a Sprint column move) shows the card in the lane of its new status at once, and it goes back if the change fails or is closed. The lanes, limits, totals, counts, points, epic progress and blocked states use the synced values, and a group or a Sprint header says "Totals are from the last sync" when its issues differ from them (`ext/jira/src/agile/pending.rs`). The selection stays on a moved issue, and a done issue with an open move stays visible when completed work is hidden. The assignee filter and its choices use the pending person, so they agree with the rows.

On a real site, reordering is refused. Moves between sprints and the backlog need their own permission (story 8.9),
with at most 50 issues at a time. The move menu then says the site and the project, and nothing can be chosen in its first
half second, or in the half second after that text changes. A move is done only when Jira's lists show the issues in their new place: until then it is
unclear. Story 8.4 adds moving Planning rows: `x` chooses the highlighted row, `Esc` clears the choice,
`Shift+↑`/`Shift+↓` move, `Shift+Home`/`Shift+End` go first or last, `m` opens the other groups. On a Sprint
card `m` moves it to another column: the column, then Rust's list, then the person's choice. Dragging a card onto another lane
(`src/boards/card-drag.ts`) opens the same menu with that column chosen: the drop sends nothing. The drag starts after the pointer
moves 6 points, so a press still selects; the lane under the pointer is highlighted and a copy of the card follows the pointer. A move's result
belongs to the board it was sent from: another board never shows it, and it stays until dismissed. While a
move is being sent, and until a board read that started after its answer arrives, the move actions are
disabled; a failed read says why, and "Refresh this board" tries again.

### Jira data

We checked Jira's public API spec on 2026-11-29 (`handover/session3/reference/jira-spec/boards-extract.json`),
but not a live site. Story 7.1 built the client and the sync on it. The rules that it
enforces are in [architecture.md](architecture.md#boards-and-sprints-story-71).

| Data | Endpoint |
| --- | --- |
| Boards | `GET /rest/agile/1.0/board` with `projectKeyOrId` |
| Columns, points field and ranking field | `GET /rest/agile/1.0/board/{boardId}/configuration` |
| Sprints | `GET /rest/agile/1.0/board/{boardId}/sprint` with `state` |
| Issues in a sprint | `GET /rest/software/1.0/board/{boardId}/sprint/{sprintId}/issue` |
| Backlog | `GET /rest/software/1.0/board/{boardId}/backlog` |
| Issues on a board | `GET /rest/software/1.0/board/{boardId}/issue` (the client has it; the sync does not read it) |

**What the spec confirms.** The three issue lists page with `nextPageToken` and `isLast`, and the board, the sprint and
the list of boards page with `startAt` and `maxResults`. The deprecated `/rest/agile/1.0/` versions of the issue lists
are never used. 403 means no valid licence, and 404 means a board that is missing or hidden (the list of boards has no
documented 404). The configuration gives the columns in order, with status IDs and limits (`min`, `max`), the
constraint type, the estimation (`none`, `issueCount` or a field) and the ranking field. Sprints come in an order
that is not a date (by state, then backlog position), so every closed sprint is read and the newest are chosen by
completion time. A search or a board list can lag: `reconcileIssues` exists for search, but it does not give a board
list's membership or order (see architecture.md).

**What the spec leaves open, and a real site must confirm.** Which project types, boards and permissions work (and
what a company-managed and a team-managed board return); whether `status.id` is in every issue reply (the sync saves
it with the usual four-state rule, and a column without a saved status ID shows its issues as unmapped); whether the
backlog holds no issue of an active or future sprint (the sync assumes it, and reads again once, then keeps the old
data, if a list contradicts another); whether `hierarchyLevel` is in the issue replies of the board lists (if not,
the epic on a card is the top-level parent); what a board answers when nobody may see it; and whether `total` is
sent (paging follows `isLast`, then `total`).

- **Board issues.** An issue on a board that is not in the sync scope is saved in its own table (`board_issues`). It is
  never in a list, tree, count, status group, filter, quick find, timeline or sync number, because no reader of `issues`
  reads that table. If the sync later has it, it becomes a normal issue, and a context issue if it is a parent. Removal
  never deletes an issue that a saved board needs: it becomes a board issue, unless Jira says it is not available. In
  that case its place in the lists stays, marked, until the board's next sync. See
  [relationships.md](relationships.md#context-issues).
- A board can include several projects, or only part of one. An issue can be on several boards. Order and estimates are
  saved for each board and list. There is no single order or estimate for an issue.
- One board's data is saved in one transaction, after every page of every list worked. A failure keeps the old data
  and shows its age and its reason (words from Rust). A project's list of boards says if it is not available.
- **Only wanted boards that can have sprints are read** (at most 5 at once, saved in the database): scrum boards, and
  `simple` boards (team-managed projects). A real team-managed project had a `simple` board with sprints (2026-11-29).
  If Jira answers 400 to the sprint request, the board may not use sprints, and it says so. Kanban boards are listed and
  marked "not supported yet". Each board keeps the newest 5 closed sprints, and says that older ones are not synced.
  The other limits (open sprints, issues) are in architecture.md.

### Rules for both views

- Widths and long titles (story 7.5). The divider between the sidebar and the main area is the app's: a person drags it
  and the width is saved, one for all views (`layout.sidebarWidth`, 180 points at least, 224 at first). In Sprint, a person drags
  the right edge of any lane. Every lane takes the new width, 200 to 600 points, 288 at first, saved for each board
  (`sprint.lane.<board>`). A double click on a lane edge puts back 288, and so does the palette action "Reset the lane width".
  The palette action "Reset the sidebar width" puts back the sidebar's width (NSH has no double click on a pane divider). A title in a Planning
  row or a Sprint card always has a tooltip with the whole title: NSH cannot tell whether the text was cut off.
- People choose a board. The app remembers it for each project.
- Use the board's points field. Do not guess a field by its name. Boards can
  also use issue counts or no estimates. Show the right unit. Show missing
  estimates as "no estimate", not zero. Every issue on the board counts for
  points, subtasks included: the estimation and these rules do not exclude any.
- Use the board's column order and status mapping. A board can have any number
  of columns. An issue is done by Jira's status category, not by its column. Do not assume
  three columns, and do not put an unmapped status in a column. Show unmapped
  issues separately.
- Blocker markers follow [relationships.md](relationships.md). The epic is the
  nearest parent at the epic level. If Jira does not provide levels, show the
  top-level parent instead.
- People can filter by epic, label and assignee, using story 4.3's filter code (`ext/jira/src/views/filter.rs`,
  see [architecture.md](architecture.md#sort-and-filter-story-43)). The epic is one of its kinds.
  With a filter on, totals show both the matching and full amounts.
- Show sprint dates in this Mac's time zone. If a sprint has no dates, say so.
  Do not calculate days left without an end date.

### Planning

- Show active sprints first, then future sprints, then the backlog. Keep Jira's
  order. There can be more than one active sprint.
- Each group can be collapsed. Its header shows its dates, issue count and
  points. Each row shows the status, key, title, blockers, epic and points. An
  open move shows its words on the row, in the same text (never color only).
- `x` adds the highlighted row to the move choice, or removes it (a checkbox
  before the row does the same with the mouse; an unavailable row is refused).
  `Esc` clears the choice first. Gone rows drop out of the choice on a refresh
  and are never replaced. With no choice, the moves act on the highlighted row.
  A chosen row that cannot move refuses the whole move with words: nothing is
  sent for the rest. `Shift+↑`/`Shift+↓` move past the next shown issue,
  `Shift+Home`/`Shift+End` go first or last, `m` moves to another group. The
  menu sends the rows it opened with, even if the choice changed behind it.
  One press sends at most one request; a move that is still open blocks the
  next one until the next sync. When the move is not all done, Rust's summary
  and each issue's key, words and what to do stay until dismissed, with "Check
  again", "Close without checking" (Rust's warning and a yes, never skipped)
  and "Dismiss" on the change's local ID — found from any of its issues and
  from the list of open changes. A thrown error after a send stays as a banner
  until dismissed (`Esc` does not dismiss it): its result is not known, and it is never sent again.
- The sidebar lists epics with their progress. Choosing one filters the view. An epic is listed if an issue below it is in an
  active or future sprint or the backlog. Its progress counts those issues and every other saved issue below it, subtasks too, once
  each, but nothing below another epic (`store/boards/below.rs`). The second part matters: on a real site (2026-11-30, GET only) Jira's
  backlog list left out the done issues, so every epic stayed at 0. The rows, counts and points do not change. The issue sync keeps
  done issues only for the days in the settings (90 by default). After each full sync proji also reads the older done issues below the
  epics of the wanted boards (story 7.9), only in the synced projects and only for this progress. So the numbers normally do not go down
  because time passes (docs/architecture.md, "Older done work", has the limits). If that set is missing for an epic, or no longer meets what
  the issue sync saves, a line below the bar says "Older done
  work not counted" (the spoken name says it too). What is saved still counts. An issue of a closed sprint counts if the issue sync has saved it. An issue that is saved only
  as a parent does not count, but the issues below it do. Nothing counts below an issue with no level (if the board has levels) or
  below a parent that is not available, because there the epic is not known. Nor does an issue below a board-only one that is on no list. "No epic" and "Epic not known" count only the issues of the lists. Done follows Jira's status category, as the status
  icons do, not the board's done column: a board can have columns after Done, or no column for a done status. Statuses with an
  unknown category are named. The points done in Sprint use the same rule, and the header names the unknown ones too.

### Sprint

- Show one sprint as a board. The sidebar lists active, future and recent closed
  sprints. Start with the active sprint. If there are several, start with the
  last one chosen, or else the first in Jira's order. If there are none, explain
  that.
- The header shows dates, days left, done and total points, and the number of
  blocked issues. Days left counts whole calendar days in this Mac's time zone,
  not counting today: the end day itself is "Last day", and a later day says
  how long ago the sprint ended. A future or closed sprint has no days left.
  For a closed sprint, warn that the totals may not match Jira's report. Show
  column limits, and warn when one is broken.
- Each card shows the status, key, title, blockers, epic, points and assignee.
  The "Display" menu can hide the assignee and the pull request marker and add the due date and the labels.
  All cards have the same height, which depends on the chosen fields.
  `←`/`→` move between columns, and `j`/`k` move between cards. `Enter` opens
  the details. `m` moves one card to another column: first the column (never
  its own lane, never a lane without statuses), then Rust's list from
  `columnMoves`, then the person's choice, sent with `changeStatus` and the
  list number. Even a single allowed change needs the choice; a late answer
  never changes another menu.
- **Number keys (story 7.10).** In Planning's "Move to…" and in both lists of Sprint's "Move to column…", `1` to `9` choose the
  first nine rows and `0` the tenth. The rows show their numbers. A number does what choosing the row does, with the same checks, so
  it can change a real site at once, as Return does. It acts only on the list that is on screen (`src/ui/menu-numbers.ts`). In Sprint's second
  list a number, Return or a press chooses only after half a second on screen, so the second tap of a double tap never sends a change
  that nobody read. Planning's menu lists the places first (active sprints, future sprints, the backlog), then the four moves inside the group. A row that
  cannot be chosen keeps its number, and the key does nothing. Holding a key does not repeat it. The
  keypad gives the same keys. NSH matches the character that a key types, so on a layout whose number row types other characters
  (such as AZERTY) only the keypad works. Screen readers do not say the numbers.

### Not included

Kanban boards in the first version of these views, creating or changing
sprints, burndown charts, velocity, capacity planning and reports.

### How Planning and Sprint work (stories 7.2 and 7.3)

- **One board choice for both views.** A project (its key) and a board, remembered for each project (`boards.project`, `boards.board.<key>`). Choosing a board calls `setBoardWanted` (at most five synced boards; Rust's sentence says why a sixth is refused, and the board menu then lists the synced boards with "Stop syncing") and says so. It starts no issue sync: the schedule reads the board, or "Refresh this board" (`refreshBoard`, no key, in the palette and the header). The age of the data shows in the header. States, all with Rust's text: no project, no board, not supported, no permission, not available, never read, the first read running, the first read failed, no sprints (a team-managed board may have none), and a banner above saved data after a failed try. A failure never hides saved data, and a board that was never read never shows as an empty board.
- **What crosses.** `preparePlanning` and `prepareSprint` read ONE board in ONE SQLite transaction in `blocking`, work everything out with `agile/*.rs`, keep the answer in memory (one for each view) and return a small read: states, groups or lanes, the epic list and the IDs of the items or cards (about 40 KB for a 2,000-issue backlog). Items, cards, keyboard steps, issue facts and filter choices come from that memory through sync calls (`planningItem`, `sprintCard`, `planningStep`, `sprintStep`, `planningFacts`, `sprintFacts`, `planningChoices`, `sprintChoices`). Scrolling asks nothing: a row that a `List` builds costs one lookup.
- **Blocked states** use `blockers.rs` with every copy: normal, context and board-only issues, the other ends of links (`issues`, then `board_issues`, then `link_targets`, then the link's own copy) and both link tables (`links` and `board_links`). A saved normal issue wins. A board read writes nothing, so no other view changes. A parent that Jira marked as not available wins over a saved copy, and its child's epic is "Epic not known", never "No epic".
- **The epic rule.** One rule for the filter and the row: the epic is the nearest parent at issue type level 1 (`agile/epics.rs`). The choice `epic:<ID>` matches the issues whose row shows that epic (the epic itself is not one of them), `none` matches an issue that is known to have no epic, and an issue whose epic is not known matches no epic choice.
- **Sprint by person (story 7.7).** "Group by person" in the Display menu of Sprint puts the cards of each column, and of the lanes
  after the columns, under their assignees. It has the order and the rules of Planning by person (below), and its own saved choice
  (`sprint.person.<board>`). It is not rows across the board: people do not line up from lane to lane. Rust sorts the cards of each lane
  by person before it makes their places and their keyboard targets (`agile/board.rs`), so the keys follow what shows. Limits, counts,
  points and the blocked total do not change, and a card can still move to another column. `BoardLane.items` holds the cards and the
  headings, and `BoardLane.people` says where each heading is. A heading is lower than a card, so `src/boards/reveal.ts` works with the
  top and the height of each item. The first card of a person is shown together with its heading, if both fit. When the grouping
  changes, the selected card is shown again, unless the user is scrolling.
- **Planning by person (story 7.6).** "Group by person" in the Display menu (`board.byPerson`, no key, one action for Planning and Sprint) puts the issues of each sprint and the
  backlog under their assignees. It is off by default and saved for each board (`planning.person.<board>`). Rust does it
  (`agile_view/people.rs`): the signed-in person, the others A to Z, Unassigned, Assignee unknown, then "Not available" for issues with no
  data. Inside a person the issues keep Jira's order. The person is the one of the last sync (`Assembled.people`): an open change moves no
  issue. A heading shows the number of rows that show. It cannot be selected or closed, so each row's spoken name says whose it is. Row
  IDs, and the counts and points of the sections, do not change. While the rows on screen are grouped, reordering is off and the move menu
  says why (`PlanningRead.rankOff`). Rust refuses it too (`planning_move.rs`). Moving to another sprint or the backlog still works with a
  test server.
- **Hidden completed work (story 7.8).** In the Display menu of Planning, "Hide completed issues" and "Hide completed epics"
  (`plan.hideIssues`, `plan.hideEpics`, no keys) are off by default and saved for each board (`planning.hide.<board>`). Completed is
  Jira's done category of the last sync. An unknown category, an issue that is not available and an open change hide nothing. An epic
  is an issue at the epic level, or one that the sidebar lists. Only the second choice hides it (its row and its sidebar entry), by its
  OWN status: its other issues stay. An epic that the filter names stays in the sidebar. Rust hides rows after the counts
  (`agile/hide.rs`), so the counts, points and epic progress do not change. An open section says how many are hidden on its last
  line (the keys skip it), a closed one in its header, and the sidebar for epics. A section with only hidden issues says so.
  A done issue (or epic) that was just reopened shows at once: it has an open change to a status that is known not to be done. The
  counts, points and progress still wait for the sync. For moves it is a row like the others. Hidden rows drop out of the move choice. Reordering treats them like rows that a filter hides.
- **Planning.** Groups (active sprints, future sprints, backlog) can be closed, remembered for each board (`planning.closed.<board>`). An issue in two groups is two rows with two IDs (`<group>/<issue>`). The epic sidebar shows progress with text and a bar. Filters (epic, label, assignee) are saved for each board and view (`planning.filters.<board>`, `sprint.filters.<board>`); with a filter on, totals show the matching and the whole amount.
- **Sprint.** Any number of lanes in one sideways scroll, plus lanes for unmapped, unknown and not-saved issues. Limits, the header and the totals use every card: a filter only hides cards. `j`/`k` and `←`/`→` use Rust's targets. The sprint choice is saved for each board (`sprint.pick.<board>`: the chosen sprint and the last active one, rules in `agile/sprints.rs`). Days left follow this Mac's time zone, and the view prepares again at the end of the day (`dayEndsInMs`, and a card that Rust says is stale).
- **Shown fields (story 7.4).** "Display" (`d`) turns the assignee, the due date, the labels and the pull request marker
  (story 6.11, on by default in every screen) on or off. The choice is
  kept for each Issues view, and for each board in Planning and in Sprint (`issues.fields.<view>`,
  `planning.fields.<board>`, `sprint.fields.<board>`). With nothing saved, the screens are as before: labels in Issues,
  none in Planning, the assignee in Sprint. In Issues and Planning a column shows only if the titles keep their room
  (`fields/fields.ts`): the due date hides first, then the assignee, then the labels. The pull request marker has no
  column: it sits in the blocker markers' slot, so it never hides for room. A choice saved before story 6.11 gets the
  marker by default. Beside an added column the Issues
  labels keep to one column and give way, so that a title keeps at least 96 points. In Planning a chosen column takes the epic's room. The column of an open change starts with
  its state (`Pending: Bo`, `Unclear: ...`, `Changed: ...`).
  Screen readers get the chosen values also when a column is hidden. Rust writes every value (`views/text.rs`,
  `agile/fields.rs`): not known never looks like none. A Sprint card with no due date or labels leaves that line out
  and keeps the height.
- **Details.** Each view has its own shown issue and history. A board-only issue shows the board's data and Rust's sentence; nothing is fetched for an issue that is not saved or not available.

## Tests

| Area | Cases |
| --- | --- |
| Rail | Keys, mouse, screen reader, missing views, saved sidebar, saved view state, switching views offline |
| Boards | No boards, no permission, several projects, an issue on two boards, changed columns, unmapped status, any number of columns |
| Sprints | None active, several active, future, closed, no dates, time zones |
| Points | Each estimate type, missing values, filters, changed field |
| Sync | Several pages, a failure on a later page, changed order, board-only issues, removal, old search results |
| Speed | 5,000 issues, a 500-card sprint and a 2,000-issue backlog (counts only are tested in Rust; timing waits for the end) |
