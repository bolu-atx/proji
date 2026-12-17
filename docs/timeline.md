# Project timeline

The timeline is a Gantt view of one project. It shows when epics, stories and
subtasks are planned, and what blocks them. People can filter it by label,
epic, progress (hide done issues) or level (such as epics only). It is
read-only, uses saved data and works offline.

**Status (stories 5.1 to 5.3):** the timeline is built. `Cmd+4` or `g t` shows it in the rail's Gantt
view: `ext/jira/src/timeline_view*` (the service over the rules, with Rust tests in `ext/jira/tests/timeline_view.rs` and
`timeline_epics.rs`) and `src/timeline/` (the screen). How it works is in [architecture.md](architecture.md#the-project-timeline-stories-51-to-53). What
the first version decided or left out is in "What stories 5.1 to 5.3 decided" below.

**The dates:** story 2.3 reads `duedate` and the start date field and checks the field list
(`ext/jira/src/{issue,fields,check}.rs`). Story 2.4 saves both dates as days with the ID of the
field the start date came from (`store/save.rs`).

**What story 2.4 decided about the start field.** Saved start dates carry their field ID. If the
configured field changes (or is added or removed), the next sync is a full sync, and the old dates
stay, marked with the old field, until it succeeds. Then: an issue that the sync returns gets the
date of the new field (`Absent` or `Invalid` clears an old-field date). Every saved issue (normal or
context) that the sync did not return is looked up by ID in the same sync, in batches, also when no
start field was set before (but not on the very first sync): a day or an empty date replaces the old date. If
the lookup finds nothing, or the date is `Absent` or `Invalid`, the old date is **cleared**, because
keeping it would show a date of the old field next to dates of the new one. A lookup that fails fails
the sync. Afterwards no row has a start date from another field. If the field is removed, all start
dates are cleared.

## Dates

| Date | Source |
| --- | --- |
| Due | Jira's `duedate` field |
| Start | A date field chosen for the site |

- Jira's public API spec has examples with `duedate`, but no standard start
  date field. Do not hardcode a custom field ID. Use `GET /rest/api/3/field` to
  list the fields, and show the date fields by name and ID. Save the chosen ID.
  Names may not be unique, so never choose a field by name alone.
- Until setup screens exist, set the field ID in the config file. If there is
  no start field, the timeline still works with due dates. If the chosen field
  is no longer available, show a setup error. Do not choose another field.
- Changing the start field needs a full sync. Until it succeeds, keep the old
  dates and say that they are old. Do not mix dates from two fields. Since story 3.3 the
  saved issues that the sync did not return are looked up by ID in the same lookup that decides
  removals: one with an error keeps its row and loses its old date.
- Get both dates in every full and delta sync. Save them with the issue. If a
  date becomes empty in Jira, clear the saved date. A field that is missing from
  the response is unknown, not empty. See "What story 2.3 decided" below.
- Accept only date fields without a time. Save dates as calendar days, such as
  `2026-12-01`. Never convert them between time zones. "Today" is the current
  day on this Mac. A bar includes its due date.
- Never use created, updated, sprint or version dates to fill in missing dates.

## What story 2.3 decided

- **A date has four states** (`DateField` in `ext/jira/src/issue.rs`):
  - `Absent`: the field is not in the reply. The date is unknown. A sync keeps the saved date.
  - `Empty`: the field is `null`. A sync clears the saved date.
  - `Day`: a plain `YYYY-MM-DD` calendar day (`ext/jira/src/day.rs`). No time zone is involved.
  - `Invalid`: the field is there, but it is not a plain day (it has a time, or is not text).
    It is treated like `Absent`: never saved as a date.
- **When `Absent` happens.** A search returns only the fields it asks for. The client always asks
  for `duedate` and the configured start field, so an absent field means that Jira left it out.
  Story 2.4 must not clear a saved date for `Absent`. It has no start field when none is set:
  `start` is then always `Absent`, and the timeline uses due dates only.
- **The start field check** runs at setup: `GET /rest/api/3/field`, then a lookup **by ID**.
  The field must have schema type `date`. A `datetime`, a text field or a field with no schema
  fails with `startFieldWrongType`. An ID that is not listed fails with `startFieldMissing`. The
  code never picks another field. Fields with the same name are fine: only the ID counts.
- **Setting.** `start_date_field` in `config.toml`, as `customfield_<number>`. See
  [architecture.md](architecture.md#credentials).
- **Not checked against a real site:** that Jira sends date-picker fields as `YYYY-MM-DD`, and that
  `GET /rest/api/3/field` lists a field that the account can use but that is not on any screen.
  The spec only says the list holds fields "used in at least one project that the user has Browse
  Projects permission for".

## What each row shows

| Issue dates | Display |
| --- | --- |
| Start and due | Solid bar |
| Due only | Diamond on the due date |
| Start only | Marker on the start date with a fading line. It has no end date |
| Neither | "No dates" |
| Start after due | Warning with both dates, and no bar |

- A parent's own dates always come first. If it has none, show a thin bracket
  from the earliest to the latest date of its saved descendants. Label it
  "Calculated from children". Do not mix a parent's own date with a calculated
  one. Ignore descendants with invalid dates.
- If a descendant's dates are outside its parent's own dates, show a marker on
  the parent. Do not change either issue's dates.
- A calculated range can be incomplete, because old closed issues may not be
  saved. The tooltip says this. Filters do not change the range.
- An issue is overdue if it is not done and its due date is before today. Show
  an icon as well as color.
- Choose bar colors from the status category, using the status tokens. Show
  progress as a count of direct children that are done, as in the tree.
- **An epic's percent.** An epic's bar (or calculated bracket) fills from the left to the
  share of the saved issues below it, at any depth, that are done. The percent (rounded
  down) shows after the bar, in its tooltip and in the row's name for screen readers. Only
  epics have one, and only when something is saved below them. Filters do not change it.
  Old closed issues that are no longer saved are not counted, and the tooltip says so
  (`progress_of` in `timeline_view/build.rs`).

## Old closed issues

By default, the app saves issues closed in the last 90 days. The period is the
setting `closed_issue_days` (7 to 365). Older completed work is missing, so the
timeline always shows a notice such as "Closed issues older than 90 days are not
included", with the days of the setting (Rust: `closed_notice`, from the days that the
engine last read). The notice has a "Change" link that opens Settings at that field
(action `settings.closedIssues`; story 6.3).

## Layout

```
My project   Labels: backend   Epic: APP-100        Week [Month] Quarter
                              │ Nov          │ Dec      ┊       │ Jan
▾ APP-100  Faster sync    2/4 │    ┌─────────────────────────┐
    APP-120  Store by ID      │    ████████             ┊
    APP-142  Keep selection   │             ████████████████
    APP-151  Retry requests   │                         ┊   ◆
    APP-133  Collapse groups  │ No dates                ┊
                              │                         ┊ Today
```

- The left side is the tree from [relationships.md](relationships.md), with the
  same parents, context issues, open rows and selection rules. It stays in
  place while the dates scroll sideways. Both sides always scroll up and down
  together. Date headings stay at the top.
- Rows are 36 points high. The issue column starts at 320 points and can be
  resized.
- Zoom levels are week, month (default) and quarter. Zooming keeps the date in
  the center. If the selected issue's dates are on screen, it keeps those in
  place instead. The first time, show today. Remember the zoom level, date and
  issue column width for each project.
- Draw a line for today. In week view, shade weekends. Do not assume that
  weekends are days off.
- The details pane starts closed. `Enter` opens it over the dates if there is
  not enough room for both. At 1000x640, the timeline must still be usable.
- Issues without dates stay in the tree. A toggle shows only those issues and
  their parents.
- Read the data from SQLite through Rust. Scrolling and zooming never use the
  network. Only create what is on screen.

## Filters

- **Labels:** choose one or more. An issue matches if it has any of them. "No
  label" is also a choice. Children do not inherit their parent's labels.
- **Epics:** choose one or more. Each choice includes the epic and all issues
  below it. "No epic" includes issues without an epic above them. Find epics by
  issue type level, not by the name "Epic". If the levels are not available,
  say so and let people choose a top-level parent instead.
- **Progress:** "Not done" hides every done issue (status category Done), epics
  included; "Done" shows only them. A done parent of a shown issue stays, dimmed.
- **Level:** the issue type's hierarchy level: "Epics", "Stories and tasks",
  "Subtasks" (and "Level N" for other levels). "Epics" alone shows only the epic
  rows; "Epics" and "Stories and tasks" hides the subtasks. An issue with no saved
  level matches no level choice.
- Choices of the same type are combined with "or". Different types are combined
  with "and". For example: (`backend` or `api`) and (`APP-100` or `APP-200`).
- Keep the parents of matching issues, but dim them if they do not match.
  Counts include only matches.
- Use the filter code from story 4.3 (`ext/jira/src/views/filter.rs`: a pure module over plain data, with
  `FilterKind`, `Filters`, `Facts` and `matches`; choices and the chips are in `views/choices.rs`). Epics and blocked
  state are kinds too, with the same matching code. Search within long lists of labels and
  epics. Remember the filters for each project. Show active filters above the
  timeline, with a button to clear them.
- If nothing matches, say so and offer to clear the filters. If a chosen label
  or epic no longer exists, keep it visible so that it can be removed.
- A filter never changes an issue's dates, calculated range, blocked state or
  what is synced.

## Blockers

- Show lines for the selected issue's blockers and the issues it blocks. `b`
  shows or hides all lines for the visible issues. They start hidden.
- Use only the blocker links defined in [relationships.md](relationships.md).
  Draw the line from the blocker to the issue that it blocks.
- If the issue at the other end is filtered out, in another project or has no
  dates, show a marker with its key. Do not invent a place for it.
- Show a **date conflict** if the blocker is not done and the blocked issue
  starts before the blocker's due date. Starting on that due date is not a
  conflict. If either date or the blocker's status is unknown, do not say
  whether there is a conflict.
- Use an icon and a text explanation, not color alone. Put the icon next to the
  bar, where it fits. Put the explanation in its tooltip and the issue details.
  Text next to a bar can be cut off.

## Keys

| Action | Keys |
| --- | --- |
| Go to the current project's timeline. If there is none, choose a project | `Cmd+4` or `g` `t` |
| Scroll to earlier or later dates | `Shift+←` / `Shift+→` |
| Zoom out or in | `-` / `=` |
| Go to today | `.` |
| Scroll to the selected issue's dates | `z` |
| Filter by label, epic or another field | `f` |
| Show or hide all blocker lines | `b` |
| Show only issues without dates | No shortcut. Use the palette |

Tree keys, `Enter`, `r`, `o` and `Cmd+K` work as they do in the list, but `t`
does nothing here. All timeline actions are in the action list. The mouse can
also scroll, zoom, choose filters and select rows or bars.

Screen readers read each row's key, title, level, status, start date, due date
and warnings. They also say when a range is calculated. This must not depend on
reading a drawing.

## What stories 5.1 to 5.3 decided

- **One session.** The session and the sync belong to the window. Both views use them: a view switch opens nothing, waits for nothing and
  starts no sync. Each view keeps its own state (selection, closed rows, filters, scroll), and the selected issue stays selected in the
  other view when that view has it.
- **Details.** The pane is the Issues view's pane and code. It starts closed in this view. `Enter` opens it beside the dates, or over
  them when the panes together are narrower than 1100 points (at 1000x640). `Esc` closes it and returns the focus. It shows the dates, the
  problems with them and the date conflicts as text from Rust, also when nothing is drawn.
- **Relationships and history.** The timeline's pane has its OWN shown issue and back and forward history (`createShown`), like the list. While
  the pane is closed, or another view shows, it reads no relationships, fetches no details and adds no step. When it opens it catches up once.
  **Limit:** opening an entry in the pane selects its row only if the row shows now. Otherwise only the pane changes, and Rust's `outsideText` says
  that the issue is not in these rows. The timeline never opens closed rows for it and never makes a trial `prepareTimeline`, because that would replace
  the prepared data. (The list keeps its own rule: it may open closed rows above the issue.)
- **Dates in the pane** are for the issue that the pane SHOWS. If the pane shows an issue that the timeline does not have, or any issue other than the one the
  words belong to, there are no dates.
- **Target of `o`, `Cmd+Shift+C` and the refresh part of `Cmd+R`:** the shown issue while the details or relationships have the focus (also when the pane is
  open over the dates), else the selected row. The pane's own buttons always use the shown issue. Both views use one function to open a URL and one to copy a key.
- **Sidebar.** It lists the saved projects and starts hidden in a window narrower than 1100 points, unless a saved choice says otherwise.
- **Keys.** `=` is the key named `plus` in NSH. `Esc` also closes the details in the `timeline` context, because an overlay is inside the main pane.
  While the details are over the dates, `j`, `k` and the arrows still move the selection (the keys of the timeline win).
- **Name column.** 200 to 800 points, 320 at first, and the date lane keeps at least 240 points (so the most is the body's width minus 240). A person drags the edge
  between the names and the bars (`names-edge`, named "Resize the name column"), or uses "Make the name column wider / narrower" (buttons and palette, no key).
  A double click on the edge, or the palette action "Reset the name column width", puts back 320. The width is saved for each project. The tooltip of a name shows
  the key and the whole title.
- **Filters.** The timeline offers label, epic, progress and level (`TIMELINE_KINDS`); the relation map offers label and epic (`MAP_KINDS`). A saved type that a view does not offer never filters there: the list drops `epics`, `progress` and `levels`, the timeline drops everything but `labels`, `epics`, `progress` and `levels`, the map everything but `labels` and `epics`, both when saved filters load and in Rust. See [architecture.md](architecture.md#the-project-timeline-stories-51-to-53) for the epic rules.

**Left out of the first version (polish):** a grid or heading for weeks inside the month zoom; the blocker lines are elbow
lines drawn from views (no arrow head, up to 200); a marker sits on its row's first date and may cover the bar's start; a very fast fling can show blank
names for one frame before the next frame arrives; Shift and the wheel are read from the wheel event (not checked whether the List also scrolls up and down
then); the keys j and k in an overlay keep moving the selection; speed with 5,000 issues is not measured.

## Not included

Changing dates by dragging or in any other way, several projects in one
timeline, sprints, versions, critical path, workload, baselines and export.

## Tests

| Area | Cases |
| --- | --- |
| Fields | No start field, two fields with the same name, wrong type, unavailable field, changed field, cleared date, missing field |
| Dates | Each display type, one-day bar, leap day, daylight saving change, time zone change, midnight, overdue, start after due |
| Parents | Own dates, calculated range, one known date, descendants outside the range, context issue, old closed issues |
| Filters | Each type, both types, several choices, no label, no epic, renamed epic type, nested issues, removed choice, no matches, saved filters |
| Blockers | Each direction, filtered out, other project, no dates, done, unknown, date conflict, same day |
| View | Zoom position, today, scrolling both ways, lined-up rows, open rows, selection after a sync, details pane at 1000x640 |
| Use | Keyboard, mouse, screen reader text, offline |
| Speed | 5,000 issues, at least 4 levels, 5 years of dates and 2,000 blocker links |

Use a fixed day and time zone in tests.
