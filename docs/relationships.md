# Relationships

Parents, children, blockers and links are core data. They are saved with each
issue, work offline and can be used from the keyboard.

**Status (stories 2.5 and 2.6 and 4.2):** the tree and the grouped list, counts, context
parents, "Parent not available" and loop warnings are built in `ext/jira/src/views/` and drawn by `src/issues/`.
Blockers (story 4.5: see [architecture.md](architecture.md#blocked-markers-and-the-blocked-filter-story-45)), filters and sorting (story 4.3) are built too. Story 2.3 reads parents, links, issue type levels and IDs from search results
into typed Rust values (`ext/jira/src/issue.rs`). Story 2.4 saves parents, links and context
issues (`ext/jira/src/store/save.rs`, `sync/fetch.rs`).

**What story 2.4 decided.**

- **Parent.** The request names `parent`, and real Jira leaves it out when an issue has no parent.
  So `Absent` or `Null` in a search result clears the saved parent. An unreadable parent, or one with
  no ID, fails the whole sync. **Not checked against a real site:** that Jira leaves `parent` out and
  does not send `null` for an issue with no parent, and that `Absent` never means "not returned".
- **Links.** An issue's list is *complete* if every entry could be stored. A link that is saved is
  removed only if an issue at one end was fetched in this sync with a complete list, and no list of
  this sync (complete or not) still has it. If the lists disagree, the link stays. A list that is
  absent, invalid or partly unreadable adds what can be read and removes nothing, and counts as a
  warning (an absent `issuelinks` list too). A link without an ID, or whose other issue has no ID, is unreadable. Each link is stored once, with its real source and target.
  If the target is a saved issue, the saved data wins over the copy in the link.
- **Missing parents.** After all pages, parents that the sync did not return and that are not saved
  normal issues are looked up by ID in batches of 100, level by level (at most 50 levels: more fails
  the sync). Found ones are context issues. A parent that Jira does not find is marked in
  `parent_unavailable`, and the child keeps the ID. A lookup that fails fails the sync. Saved context
  issues are looked up again to refresh them. A context issue that no normal issue reaches through
  `parent_id` is removed (also a loop of them). A context issue that a later sync returns becomes a
  normal issue, and a normal issue is never made a context issue.

## Two kinds

| Kind | Examples | Shape |
| --- | --- | --- |
| Hierarchy | Epic > story > subtask | Each issue has at most one parent |
| Links | Blocks, relates to, duplicates | Any issue can link to any other. Most links have a direction |

Only hierarchy creates indentation. Links never do, because they can form loops
and one issue can have many.

## Data

- Both come from the `parent` and `issuelinks` fields in every full and delta
  sync. ghit already requests these fields. The tree does not make one request
  for each parent.
- Store the parent's issue ID on the child. Store each link with its Jira link
  ID, type ID, type name, both direction names, source ID and target ID. The
  same link appears on both issues, but is stored once.
- Use issue IDs, not keys. Parents and links can be in different projects. ghit
  drops parents in other projects and saves links to them only as text. Do not
  copy that.
- Use Jira's issue type level for the hierarchy. Do not rely on type names like
  "Epic", because sites can rename them. ghit does not read this level. Jira's
  API spec calls it `hierarchyLevel`, but does not explain its values. Story 2.3
  must find out what they mean and whether search results include them. If the
  level is missing, use parent IDs. See "What story 2.3 found" below.
- Support any depth. Do not assume three levels.
- Save issues, parents and links in one transaction. An issue's new data
  replaces its old parent and links, so removed ones disappear. When only one
  side of a link has been fetched, do not remove the link because of old data
  from the other side.
- We do not know whether a relationship change always updates the `updated`
  time of both issues. The full sync must correct anything a delta sync misses (tested in
  `ext/jira/tests/sync_delta.rs`).
- When a full sync removes an issue (story 3.3), a link stays while its other end is a saved
  issue, and `link_targets` keeps the removed issue's last key, title and status (unless a newer
  copy is there). A link goes if neither end is a saved issue.

## What story 2.3 found

Only Atlassian's public docs and the OpenAPI spec were read
(`https://dac-static.atlassian.com/cloud/jira/platform/swagger-v3.v3.json`). No Jira site was
called, so each "unknown" below is still unknown.

- **Search.** `POST /rest/api/3/search/jql` takes `jql`, `fields` (an array), `maxResults`,
  `nextPageToken` and `reconcileIssues`. The default `fields` is `id` only, so every search names
  its fields. The reply has `issues`, `nextPageToken` and `isLast`. `maxResults` is at most 5000,
  and Jira may send fewer when many fields are requested. A token expires in 7 days. The JQL must
  be bounded (`order by key desc` alone is refused). Search results may lag behind recent
  changes. `reconcileIssues` takes at most 50 IDs.
- **Lookup by ID.** `POST /rest/api/3/issue/bulkfetch` takes `issueIdsOrKeys` (IDs or keys), `fields`
  and `expand`. It takes up to 100 issues per call (up to 1000 if `fields` names only single-valued
  fields and `expand` has no `changelog`, `editmeta`, `operations`, `renderedFields`, `transitions`
  or `versionedRepresentations`). It returns issues in ascending ID order. An issue that does not
  exist or may not be seen is **left out, with no error**. `issueErrors` lists IDs that could not
  be fetched for an error that may go away: keep what is saved for those. Our client sends 100
  IDs per call. It never asks for 1000.
- **Links.** An `issuelinks` entry has `id`, `type` (`id`, `name`, `inward`, `outward`) and one of
  `outwardIssue` or `inwardIssue`, each with `id`, `key` and some `fields` (`summary`, `status`,
  `issuetype`, `priority`). The same link has the same `id` on both issues. On the source issue the
  other issue is `outwardIssue` and the type's `outward` text describes the link ("blocks"). On the
  target the other issue is `inwardIssue` and the `inward` text applies ("is blocked by").
  `Link` in `issue.rs` keeps all of this, and the direction as seen from the issue that holds it.
- **`hierarchyLevel`.** The spec describes it as "Hierarchy level of the issue type" (an `int32`,
  read-only) on `IssueTypeDetails`. It gives these values: `-1` for a subtask and `0` for a base
  type (`IssueTypeCreateBean`); "0, 1, 2, 3 .. n; negative values for subtasks"
  (`IssueTypePayload`); and, for `GET /rest/api/3/project/{id}/hierarchy`, Epic at level 1
  (optional) and Story, Task and Bug at level 0. So: **-1 subtask, 0 base, 1 epic, and a higher
  number for each level above epics.** Levels above 1 exist only on plans that add them: this
  comes from Atlassian's product documentation, which was not checked.
- **Unknown: are levels in search results?** The spec types `issuetype` inside a linked issue's
  `fields` as `IssueTypeDetails`, which has `hierarchyLevel`. It does not type `fields` of an issue
  in search results (it is an open object). Whether a real search returns `hierarchyLevel` in
  `fields.issuetype` is not proven. `IssueType.hierarchy_level` is an `Option`: `None` when the
  reply has none, and a value that is not a number counts as missing. The mock server sends the
  level, so the tests cover both cases. **The first run against a real site must check this.** If
  the level is missing, use parent IDs, as above. If it is missing in search results but `GET
  /rest/api/3/issuetype` has it, story 2.4 can read it from there. That is not built.
- **Unknown: is the epic link in `parent`?** The spec does not say whether the children of an
  epic in a company-managed project show the epic in `parent`. The client reads only `parent`.

## Setting or clearing a parent (story 8.12)

`p` ("Set parent") sets, moves or clears the parent of ONE issue. It goes to a local test server, or to a real site only
with the permission of story 8.6 (the action `parent`, off by default). The code: `sync/engine/writes_parent.rs` (choices and
the change), `writes/apply/parent.rs` (the request), `writes/reads.rs` `issue_parent` (the read before a send and for a check),
`overlay/parent.rs` (what shows), `src/changes/parent-*.ts(x)` (the menu).

**What the spec says** (the OpenAPI spec of Jira Cloud REST v3, `swagger-v3.v3.json`, read on 2026-12-12; Edit issue, `PUT
/rest/api/3/issue/{issueIdOrKey}`): "The parent field may be set by key or ID. For standard issue types, the parent may be removed
by setting `update.parent.set.none` to *true*." The answers: 204 done; 400 when the body is missing, a field cannot be edited by the
user, or "the request includes one or more fields that don't exist or aren't associated with the project and issue type"; 401; 403
(only for the screen-security overrides); 404 for an issue that is not found or not visible; 409 for "a conflicting update"; 422
for "a configuration problem". Create issue adds: "In a next-gen project any issue may be made a child providing that the parent
and child are members of the same project."

**What proji sends:** `{"fields":{"parent":{"id":"<ID>"}}}` to set or move, and `{"update":{"parent":[{"set":{"none":true}}]}}` to
clear. 204 is done; 400, 401, 403 and 404 are a clear no; everything else (409, 422, 5xx, a lost answer) is unclear, and a read
decides. **Not proven on a real site:** the exact JSON of both bodies (the spec gives a dotted path for the clear, not an example);
whether the clear works for an epic, which is not a "standard issue type"; what Jira answers for a parent at the wrong level or in
another project (the spec lists no such case, so proji only expects one of the 400s); whether older company-managed projects take
`parent` for the children of an epic, or need "Epic Link" (proji never sends "Epic Link": Jira's refusal shows, and nothing is
retried). The mock server refuses a wrong level, another project and a subtask with 400; real Jira may differ.

**Rules (each has a test, `tests/changes_parent.rs`):**

- **Choices** (`parentChoices`, no network): the saved issues exactly one level above the issue (`type_level + 1`: epics for a
  level-0 issue, level-2 issues for an epic if the site has them), never a subtask type, never the issue or a saved issue below it.
  Searched by key and title, ignoring case; by project key, then key; at most 50, with `more`. "No parent" comes first when the
  issue shows a parent. The parent that shows now (with an open change on top) is marked and cannot be chosen.
- **Disabled with a reason:** for a subtask (`type_subtask`, or a level below 0) and an issue with no known level the menu shows
  Rust's words and no rows: Jira's edit does not move a subtask (that needs Jira's Move screen, not in scope). A change for such an
  issue is refused before anything is saved.
- **The change** holds the issue and the old and new parent IDs (`ParentChange`, kind `parent`). The old one is what the person saw.
  The queue reads the parent from Jira right before the send: if it is the new one, nothing is sent; if it is not the old one, nothing
  is sent. One open parent change per issue. A check of an unclear one reads the parent: the new one is `Done`, with words that say
  that Jira shows it and that proji cannot tell who set it; the old one after 60 seconds is `NotMade`.
- **What shows** (agreed with the user on 2026-12-12): only readers that hold the parent in memory show the open change: the tree,
  the epic column and filter, the groups and the timeline (`apply_loaded`), `readIssues` (`apply_rows`) and the board cards
  (`ViewData`, `Overlay::apply_board`; a new parent that the board read does not hold is read too). Epic progress (`store/boards/
  below.rs`, `older.rs`) and the relationships pane (`relations/read.rs`) read children in SQL, so they keep the synced parent until
  a sync confirms the change; the relationships pane says so ("Pending parent: APP-50 (pending). ..."). Passing the open changes
  into those SQL readers is a possible later step. A rejected, not sent or not made change shows the synced parent again.

## Context issues

A parent may be outside the sync scope. It may be in another project, or have
been closed long ago. Save it as a **context issue** so that its children keep
their place.

- Find missing parents after reading all pages. Look them up by ID in batches,
  then repeat for their parents. Stop at loops and IDs already checked.
- Context issues appear only as parents in the tree. They are dimmed. They are
  not in counts, the status layout or quick find.
- Refresh context issues during a full sync. Remove one when no saved issue
  needs it. If a synced issue leaves the sync scope but is still needed as a
  parent, change it to a context issue (story 3.3). A delta sync refreshes
  none and removes none: it looks up only parents that are new.
- If Jira confirms that a parent is not available, show its children at the top
  level. Mark them "Parent not available". If a lookup fails for another
  reason, such as a timeout or rate limit, the whole sync fails and saves
  nothing.
- **Board issues (story 7.1).** An issue that a board needs and the sync does not own is not a
  context issue. It is a **board issue**, saved in `board_issues`, which no list, tree, count, status group, filter,
  quick find or timeline reads. `is_context` keeps its meaning, "only a parent". A board issue that is also needed as a
  parent shows as a context parent, as before: the sync saves it in `issues`, and the board copy goes at once. A
  context issue that nothing needs as a parent but a saved board needs (the issue is on a list of a board, or is a
  parent of one) is moved to `board_issues` by the cleanup of a FULL sync, never by a delta. It is deleted only if
  Jira says it is not available. Parents that a board issue names (the epic on a card is the nearest parent at the epic
  level) are saved as partial board issues when nobody saved them. The links of a board issue are in `board_links`,
  not in `links`. A blocker marker of an OTHER issue uses `link_targets` (what its own link said), as for a context
  issue: a board issue's saved copy is not read for it.
- Do not fetch full issues only because they are linked. Save the key, title
  and status that come with the link, and the time they were fetched. If the
  target is also saved as an issue, use its saved data instead.

## Issue list

The list has two layouts. `t` switches between them. The app remembers the
choice for each view.

| Layout | Shows |
| --- | --- |
| **Tree** (default) | Epics, then their stories, then subtasks, with indentation. Each row has its own status icon. There are no status groups |
| **Grouped** | One flat list under group headers: by status (default), assignee, reporter, epic, due date or label (story 7.5). Each row shows its parent's key |

The layouts are separate because a parent and its children often have different
statuses. Combining them would put issues under the wrong status.

```
▾ ◐ APP-100  Faster sync                       2/4
    ● APP-120  Store issues by ID
  ▾ ◐ APP-142  Keep the selected issue         1/2
      ● APP-143  Save the selected ID
      ○ APP-144  Test with reordered rows
    ○ APP-151  Retry after a rate limit        ⊘ 1
▸ ○ OPS-30   Renew certificates                0/3
  ○ APP-160  Fix a typo in settings
```

The marks above are only for this sketch. The app uses SVG icons.

- Indent each level by 20 points, up to 5 levels. Deeper rows stay at that
  indent and show their level number. The key, status icon and title move
  together. Labels and dates stay lined up.
- Rows with children have an arrow. Other rows leave the same space empty.
- A parent shows how many direct children are done, such as `2/4`. Count only
  saved children. The tooltip says this, because old closed children may not
  be saved.
- Sort only among issues with the same parent. Children never leave their
  parent. Issues without a parent are sorted with the top-level issues.
- Each issue appears once. If parents form a loop, break it in the same place
  every time, show a warning and keep every issue visible.
- Issues in a view or filter keep all their parents, even those that do not
  match. Non-matching parents are dimmed. Counts include only matches. My
  Issues works the same way.
- While a filter is on, show all matches. When it is cleared, restore the
  previous open and closed rows. Story 4.3: Rust ignores the saved closed rows while a filter is on. A row closed
  during a filter lasts only until the filter changes and is never saved
  ([architecture.md](architecture.md#sort-and-filter-story-43)).
- **Groups (story 7.5)**, chosen in the sort menu or the palette and remembered for each view (`issues.group.<view>`):
  - Status: to do, in progress, done, unknown.
  - Assignee and reporter: the signed-in person first, then A to Z, then nobody.
  - Epic: A to Z, then "No epic", with the epic rules of the timeline (story 5.2): an epic is in its own group, and
    the nearest epic counts. The order of the epics is a first choice.
  - Due date: overdue, today, the next 7 days, later, "Done, past due date" (a done issue is never overdue), no date.
    The day is this Mac's, and the list reads again when it ends.
  - Label: A to Z, then "No label". An issue shows under each of its labels.

  A person, epic, date or label that is not known has its own group, last. An issue counts once in the total. Grouped by
  label each row has its own ID (`label-row:<issue>:<group>`): the selection stays on its row, and goes to the issue's row when
  the grouping or the layout changes.
- **Sort (story 4.3):** updated, created, priority, key, due date or assignee (7.5), each reversible. The default is created, oldest first. Keys
  sort by project and number. Unknown values go last in both directions. Priority follows the site's order, never the
  name or ID. **Filter:** status (name and category), assignee, label, version (by ID), with "Unassigned", "No label"
  and "No version". `f` opens the filter menu. The sort and filters are saved for each view and shared by both layouts.
- Remember open and closed rows by issue ID for each view. New parents start
  open. Keep the selection and open rows after a sync. If the selected row is
  hidden by closing its parent, select that parent.

## Keys in the tree

| Action | Keys |
| --- | --- |
| Switch between the tree and the grouped list | `t` |
| Open the row, or go to its first child | `→` |
| Close the row, or go to its parent | `←` |
| Open or close the row | `Space` |
| Open or close all rows | No shortcut. Use the palette |
| Go to the next or previous visible row | `j` / `k` or `↓` / `↑` |

In this table, "open the row" means to show its children. `Enter` opens the
issue's details. People can also click the arrow. Clicking the rest of the row
selects the issue. Screen readers need each row's level and open or closed
state. Check what NSH supports in story 1.1.

## Blockers

- A link is a blocker if its type name is "Blocks", ignoring case. Show all
  other link types with their Jira names. If a site uses another name for
  blockers, show those links without blocker markers.
- An issue is **blocked** if at least one blocker is not done. It is not blocked
  if all of its blockers are done.
- If no blocker is known to be open but at least one has an unknown status, the
  issue's blocked state is **unknown**. Do not show it as unblocked.
- Blocked rows show an icon and the number of open blockers. Issues that block
  unfinished work have a different icon and count. Tooltips and screen readers
  list the issue keys. Do not use color alone.
- People can filter for blocked, blocking, or unknown blocked state: the Blocked type of the filter menu (story 4.5). It reads
  the same markers as the rows, so a done issue with open blockers is not "Blocked". It has no "none" choice.
- A blocker in another project, or known only from a link, still counts. Blocking means "blocks unfinished work". A
  blocked parent row in the tree is not marked because of its children. A closed parent shows "N below" (the issues
  below it that are blocked or unknown and not done).
- A parent is not blocked just because its child is. A closed parent row can
  show that issues below it are blocked, but must say so clearly.

## Issue details

Story 4.1 built the pane's properties, description and comments (see
[architecture.md](architecture.md#issue-details-story-41)). Story 4.2 adds the sections below.
They are NOT a field of `DetailsView`: `Session.readRelations(issueId)` (`ext/jira/src/relations.rs`, `relations/read.rs`)
reads them from SQLite in one read transaction, with no network, so they show as soon as the saved issue does, also when its
details were never fetched. The pane puts them as rows of its `List` between the properties and the description
(`src/issues/details.tsx`, `relations-parts.tsx`).

Show these sections in this order. Hide empty sections.

1. **Parents:** the full path, root first, such as `APP-100 > APP-142`. It stops at a loop (and says so), and shows "Parent not
   available" when Jira said so. A context parent says "Saved only as a parent."
2. **Children:** status, title and the done count of the list (the same tooltip: old closed children may not be saved). The
   count leaves out context issues. Each child with children of its own shows its own count. Oldest first, like the list.
3. **Blocked by:** open blockers first, then unknown, then done (`blockers.rs` owns the rule and the order). Each entry says
   `Open`, `Done` or `Not known whether it is done` in words. An unknown status is never called open or done.
4. **Blocks:** open first.
5. **Other links:** grouped by Jira's name for that direction as seen from this issue (the type's outward text if this issue is
   the source, the inward text if it is the target), such as "is duplicated by".

- **Entries.** Each has the key (or `an issue that is not saved` if no key is known), title, status, an accessible name, and a stable
  entry ID (an issue can be in two sections). A saved issue's data wins over what a link said. An issue that is not saved says
  `Not saved here` and, if a link told us about it, when ("What the link says is from 10:32. It may be old."). Nothing is
  scanned: a parent with 500 children is one range of `issues_parent` (plan tests in `ext/jira/tests/relations.rs`).
- `r` moves focus to the relationships (list or details). `j`/`k` and the arrow keys move the cursor between entries, `Enter` opens
  one, and a press opens it too. This is the action context `relations`: it exists only while the relationships have the focus,
  so the arrow keys still scroll the pane at any other time. Moving the cursor never changes or scrolls the list. `Esc` goes
  one step at a time: relationships, the rest of the pane, the list.
- **The shown issue** can differ from the list's selection. It follows the selection (a new selection, also a press on the selected
  row, shows that row again). Opening an entry sets it: if the rows show the issue, the list selects it. If it is under closed
  rows, they open as if the person opened them (the saved closed rows; while a filter is on, the filter's temporary closed rows),
  but only if that makes the issue show (a trial read decides, so nothing changes otherwise). Filters, view and saved choices
  never change. If the view cannot show the issue, the pane shows it alone and says so (Rust's sentence). Cmd+R, `o` and
  Cmd+Shift+C act on the shown issue when the details have the focus, and on the selected row when the list does. The pane's own
  buttons always act on the shown issue.
- **Back and forward** (`Go back`, `Go forward`: `Cmd+[`, `Cmd+]`, global; buttons in the pane) return to the issue and to the place
  in the pane: the entry that had the cursor and the scroll position. Rules (`src/issues/history.ts`): a step is an issue ID and
  its place; only IDs, in memory, at most 100 (the oldest go first). Opening an issue on purpose (an entry, a palette action, Enter
  in the list) is a step at once. Moving the selection by hand is a step only if the issue stays shown for 700 ms, so a quick
  j or k never fills the history. A new step after going back drops the forward history. An issue that is gone shows what is
  known (it never becomes another issue).
- The palette has "Open the parent", "Open the first child" and "Open the first open blocker" (no keys). Each is disabled if Rust
  has no such issue.
- **Issues that are not saved here** (a link target in another project, say) open in the pane with what the link says, marked as
  not saved here. "Open in Jira" is offered if the key is known. The app also loads their details, under the rules of 4.1
  (account, hold, pause, one fetch, 300 ms wait, one save), but ONLY for an issue that a saved link names: `store/details.rs`
  accepts an issue that is a row of `issues` or an end of a saved link, and a full sync's `remove_orphans` deletes those details
  when the link goes. A parent that is not saved is "not available" by definition, so it is not loaded.

## Not included

There is no dependency graph. The [timeline](timeline.md) shows blocker lines. Changing links is not in the plan. The
write stories (milestones M8 and M9) cover only status, assignment, comments, labels, the parent of one issue (story 8.12), and
moving issues between sprints, the backlog and board columns. Not in story 8.12: dragging rows under an epic (#34), more than one
issue at a time, moving subtasks, making epics, and the "Epic Link" field.

## Tests

| Area | Cases |
| --- | --- |
| Hierarchy | Renamed types, missing level, more than 5 levels, parent in another project, changed or removed parent, child fetched before its parent, loop |
| Context issues | Parent closed long ago, missing grandparent, shared parent, parent not available, failed lookup, no longer needed, changes between synced and context |
| Links | Both directions, the same link on both issues, link to another project, custom type, renamed type, removed link, old data from one side |
| Sync | Parent and link changes in delta and full syncs. Full sync corrects missed changes. Failures change nothing |
| Tree | Sorting, filters with parents, counts, saved open rows, selection after an update, hidden selection, switching layouts |
| Blockers | Open, done, mixed, unknown, not saved locally |
| Use | Keyboard, mouse, accessibility, offline, back and forward (`src/issues/relations.test.tsx`, `history.test.ts`, `relations-actions.test.ts`; end to end: scenario `relations`) |
| Speed | A 5,000-issue tree with at least 4 levels, one parent with 500 children, and many links |

Add these cases to the mock server's data. ghit's fixture has no parents or
type levels.
