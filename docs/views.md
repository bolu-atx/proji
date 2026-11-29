# App rail and views

The app rail is a narrow strip on the far left. It switches between the main
views.

| View | Keys | Shows | Story |
| --- | --- | --- | --- |
| Issues | `Cmd+1` | Tree and status layouts, see [relationships.md](relationships.md) | 2.5, 2.6 |
| Planning | `Cmd+2` | Sprints and backlog | 7.2 |
| Sprint | `Cmd+3` | Board for one sprint | 7.3 |
| Gantt | `Cmd+4` | Project timeline, see [timeline.md](timeline.md) | 5.1 |

**Status:** the rail, the sidebar and `Cmd+\` exist (story 2.2). The Issues view works since
stories 2.5 and 2.6 (written and compiled, not yet run): the rail shows it, and `Cmd+1` moves the focus to
the list. Planning and Sprint do not exist, so the rail does not show them and their keys do nothing. **Gantt exists since stories 5.1 to
5.3 (written and compiled, not run):** `Cmd+4` or `g t`, with the project of the Issues view if it shows one, else the last project, else a choice of the saved
projects. The last view is saved (`app.view`) and shown at the next start. The sidebar starts hidden in Gantt in a window narrower than 1100 points. The
rail takes a typed list of views (`src/layout/rail.tsx`). A test-only app shows
it with four views. The sidebar choice is saved for each view in `Storage`, as
`sidebar.<view>`, and `sidebar.none` while there is no view. The app reads the choices
of all views once at start. The sidebar does not show until its choice is known, so it
never shows and then hides. A failed read, or one that takes over 300 ms, shows it, and a
late result changes nothing. A toggle before then wins. The views
themselves are not built yet. The user approved the [mockups](mockups/). They use
made-up data and only show the look. They do not show exact behavior. If a
mockup and a doc differ, follow the doc. Do not copy the mockup code.

## Rail

- The rail is 64 points wide. Each view has an icon and a label. Settings is at
  the bottom, once story 6.3 adds it. Leave space at the top for the macOS window
  buttons.
- Show a view only when it works. Its keys never change, so Gantt is always
  `Cmd+4`. Until a view exists, its keys do nothing.
- Every rail item is an action, with a tooltip that shows its shortcut. The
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

These views are read-only at first and come after the first release. Story 8.4
adds moving issues, after the other write features.

### Jira data

We checked Jira's public API spec on 2026-11-28, but not a live site. Story 7.1
must check these details again before using them.

| Data | Endpoint |
| --- | --- |
| Boards | `GET /rest/agile/1.0/board` |
| Columns, points field and ranking field | `GET /rest/agile/1.0/board/{boardId}/configuration` |
| Sprints | `GET /rest/agile/1.0/board/{boardId}/sprint` |
| Issues on a board | `GET /rest/software/1.0/board/{boardId}/issue` |
| Issues in a sprint | `GET /rest/software/1.0/board/{boardId}/sprint/{sprintId}/issue` |
| Backlog | `GET /rest/software/1.0/board/{boardId}/backlog` |

- **Do not use the older `/rest/agile/1.0/` versions of the last three.** The
  spec marks them as deprecated. The newer ones use `nextPageToken` and
  support `reconcileIssues`.
- The spec lists email and API token login for these board and sprint
  endpoints. Check each issue endpoint too. Find out which project types,
  boards and permissions work. If boards are not available, explain why and
  keep the other views working.
- A board can include several projects, or only part of one. An issue can be on
  several boards. Save membership and order for each board and sprint. Do not
  save a single order for each issue.
- Some issues on a board may be outside our projects or sync scope. Save the
  ones the board needs as **board issues**. They do not appear in other views,
  counts or quick find. This is the same idea as context issues. Issue removal
  must not delete an issue that a board still needs.
- Save a board's details, membership and order in one transaction, after every
  page has loaded. A failure keeps the old data and shows its age. Limit how
  many closed sprints are synced, and say so in the app.

### Rules for both views

- People choose a board. The app remembers it for each project.
- Use the board's points field. Do not guess a field by its name. Boards can
  also use issue counts or no estimates. Show the right unit. Show missing
  estimates as "no estimate", not zero. Every issue on the board counts for
  points, subtasks included: the estimation and these rules do not exclude any.
- Use the board's column order and status mapping. A board can have any number
  of columns. The last column with statuses is its done column. Do not assume
  three columns, and do not put an unmapped status in a column. Show unmapped
  issues separately.
- Blocker markers follow [relationships.md](relationships.md). The epic is the
  nearest parent at the epic level. If Jira does not provide levels, show the
  top-level parent instead.
- People can filter by epic, label and assignee, using story 4.3's filter code (`ext/jira/src/views/filter.rs`,
  see [architecture.md](architecture.md#sort-and-filter-story-43)). Planning will need its own epic kind. Not built yet.
  With a filter on, totals show both the matching and full amounts.
- Show sprint dates in this Mac's time zone. If a sprint has no dates, say so.
  Do not calculate days left without an end date.

### Planning

- Show active sprints first, then future sprints, then the backlog. Keep Jira's
  order. There can be more than one active sprint.
- Each group can be collapsed. Its header shows its dates, issue count and
  points. Each row shows the status, key, title, blockers, epic and points.
- The sidebar lists epics with their progress. Choosing one filters the view.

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
  `←`/`→` move between columns, and `j`/`k` move between cards. `Enter` opens
  the details.

### Not included

Kanban boards in the first version of these views, creating or changing
sprints, burndown charts, velocity, capacity planning and reports.

## Tests

| Area | Cases |
| --- | --- |
| Rail | Keys, mouse, screen reader, missing views, saved sidebar, saved view state, switching views offline |
| Boards | No boards, no permission, several projects, an issue on two boards, changed columns, unmapped status, any number of columns |
| Sprints | None active, several active, future, closed, no dates, time zones |
| Points | Each estimate type, missing values, filters, changed field |
| Sync | Several pages, a failure on a later page, changed order, board-only issues, removal, old search results |
| Speed | 5,000 issues, a 500-card sprint and a 2,000-issue backlog |
