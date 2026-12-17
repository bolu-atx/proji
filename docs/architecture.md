# Architecture

**Works today, with made-up data and a mock Jira:** the settings, the token sources, the Jira client, the setup check, the
store, full and delta sync, board sync, all the views, and changes to Jira (a LOCAL TEST SERVER ONLY). The gate runs
their tests. No results from a real Jira site or a real `credentials.json` have been recorded. "NSH risks to test first"
lists what is still not tested.

```
TSX UI ── async calls ──> ext/jira ──> SQLite
       <─ change events ─          └─> Jira Cloud REST v3
```

## Boundaries

**Keep the UI layer thin** (user, 2026-11-29). Expensive work is native Rust.
Data logic is also in Rust, even when it is cheap. Do not wait for a measurement
to put it there. Rust filters, searches, sorts, groups, builds and flattens the
tree, counts, applies the blocker and date rules, merges changes and validates
data. It returns rows that are ready to draw. TSX draws them, handles input, and
tells Rust what the user chose, such as the open rows, layout and filters. Do
not copy the TSX data code in `probes/list`. It is test code.

| Part | Owns | Must not |
| --- | --- | --- |
| TSX | Drawing, input, focus, scrolling, and choices such as the selected issue, open rows and layout | Call Jira, open SQLite, read tokens, or filter, sort, group or build trees |
| Action list (TSX) | Actions, shortcuts, contexts and hints. See [shortcuts.md](shortcuts.md) | Hold issue data or bypass the Rust API |
| Rust API | Typed calls and change events for TSX | Contain sync or SQL logic |
| Jira client | Auth, requests, paging, retries, parsing | Write to SQLite |
| Store | Schema, queries, transactions | Make network requests |
| Sync | Schedule, full and delta sync, removal | Know about the UI |

Background work sends plain data to a task on the engine thread. Only that task
calls UI callbacks. See [nsh.md](nsh.md#sending-background-updates-to-the-ui).

The UI reads issues from SQLite through Rust. Explicit Jira searches are the
exception. A change event tells the UI what to read again. It does not carry a
second copy of the data.

Opening an issue shows cached details first. Rust fetches them if they are
missing or stale (see "Issue details" below).

## Data rules

- Use one database per Jira site.
- Use Jira's issue ID as the primary key. Issue keys can change when an issue
  moves, so store the key as data.
- Store account IDs for people, not only display names. Assignment needs them.
- Save parents and links with their issues, in the same transaction. Keep
  parents outside the sync scope as context issues. See
  [relationships.md](relationships.md).
- Save start and due dates as calendar days. The start date field is chosen for
  each site. See [timeline.md](timeline.md).
- Tables: `projects`, `issues` (with `is_context`), `parent_unavailable`, `links`, `link_targets`
  and `sync_state` exist (story 2.4), `details` and `comments` (story 4.1), `pull_requests` (4.6, and the issue columns `pr_*` of 6.11), `priorities` (4.3), and
  the board tables (story 7.1, see "Boards and sprints" below). Planned: `versions`.
- An issue that only a board needs is a **board issue**. It is in `board_issues`, never in `issues`,
  so no list, count, filter, quick find, timeline or sync number can see it.
- SQLite is a cache of Jira. It can be rebuilt. Do not store anything there
  that exists nowhere else.

## Sync rules

| Trigger | Action |
| --- | --- |
| Launch | Show the cache. Then run a full sync if one is needed, else a delta sync (`Session.startSyncing()`) |
| Every 30 seconds | Delta sync with a 3-minute overlap. The interval is `sync_interval_seconds` (10 to 3600) |
| Every 30 minutes | Full sync |
| `Cmd+R` | Full sync, plus the open issue's details (story 4.1; versions come later). The open issue is refreshed once, also while a full sync runs or is queued: no second sync starts |

By default, sync covers open issues and issues closed in the last 90 days. The period is the setting `closed_issue_days` (7 to 365, default 90; see "Settings").
The epic progress of Planning also needs older done issues: see "Older done work".

These rules must always hold. Each one needs a test:

1. Only one sync runs at a time. If a delta is running, `Cmd+R` queues one full
   sync. Repeated presses do not queue more.
2. Save fetched issues and the new sync time in one transaction. The sync time
   is when the sync started, not when it ended.
3. A failed or partial sync changes neither the cached issues nor the sync
   time.
4. Remove issues only after a full sync reads every page with no row cap. Do
   not remove issues after a delta sync. Sort full syncs by creation date,
   oldest first, because an edit can move an issue between pages sorted by
   update time. A missing issue is only a candidate. Look it up by ID, and
   remove it only if a successful lookup shows that it is outside the sync
   scope or not available. Jira says that search results may not include recent
   changes, so a normal search is not enough. Use `reconcileIssues` (up to 50
   IDs, the same IDs on every page) or read each issue directly. A 404 alone
   does not prove that an issue was deleted. If it is outside the scope but still needed as a
   parent, change it to a context issue instead. If the lookup fails, keep the issue. Removal does
   not prove that Jira deleted it.
5. If a moved issue keeps its ID, update its row. Do not create a second one.
6. Every request has a timeout. Retries have a limit. All requests, including
   `Cmd+R`, obey `Retry-After`. (Written in 3.2: see "Requests".)
7. The cache stays readable during a sync and after an error.
8. Boards (story 7.1) are a separate step after the issue sync has committed. They never fail,
   undo or delay it, and a removal never deletes an issue that a saved board needs (see "Boards and
   sprints").

## Backend speed

The backend must respond quickly, even during a sync. Story 1.2 tests this
design first. Measure before adding a cache.

- Reads never wait for the network or for a sync to finish. Use SQLite's WAL
  mode, with separate connections for reading and writing.
- Finish network requests and parsing before a write transaction starts. Keep
  it short, but never split changes that must be saved together.
- Return only the fields the screen needs. List reads do not include
  descriptions or comments. Add an index for each common query, and check its
  query plan.
- Combine change events that are waiting. Read only what changed if that is
  faster. Drop results that are out of date.
- Sort, group and build trees in Rust, off the engine thread. Send TSX only the
  rows it needs.

Performance tests wait until all features are built (user, 2026-11-29). Follow
the rules above now. Then benchmark these in a release build with 5,000 issues: the first list read, one
issue's details, saving a batch of changes, reads during that save, and the
time from a commit to the change event. Report the median and slowest result.
Include the time to send results to TSX, or say that it is left out.

## Store and full sync (story 2.4)

Files: `store.rs` and `store/` (open, schema, save, read), `sync.rs` and
`sync/` (jql, fetch, plan, engine, lock, status, problem, open), `library.rs` (the TSX module).

**Store.** One SQLite file for each site in the data folder (`folders.rs`; no fallback). The name
is `jira-<host>-<hash>.sqlite`, and while `JIRA_API_BASE` is set it is `jira-_test-<base>-<hash>.sqlite`,
so test data never mixes with real data (`store/name.rs`; a real site's name never has a `_`). One writer connection and read
connections that can only read, WAL, foreign keys on, a 5-second busy timeout. The schema version is
`user_version`, each migration runs in its own transaction, and `application_id` marks the file as
proji's. A file that is not ours, is damaged, is newer than this code, is a link, is not a regular
file or is owned by another user is a clear error and is **never changed or followed**. Order of
opening: links and owners are checked with `symlink_metadata` (database, `-wal`, `-shm`, and the
`.lock` file, which is opened with `O_NOFOLLOW`); a read-only connection inspects an old file; a
read-write connection checks the application ID and version inside a transaction that is rolled
back; only then WAL mode is set (SQLite cannot set it inside a transaction); and every migration
transaction repeats the check, also when there is nothing to migrate. SQLite opens with
`SQLITE_OPEN_NOFOLLOW`, so the data folder is resolved once with `canonicalize` first (on macOS
`/var` is a link). Races that are left: a file can be swapped between the check and SQLite's open of
`-wal`, and between the check in a transaction and the switch to WAL mode (that sets one header flag
of the swapped file, not its data). The checks repeat before every write. Files are 0600 (set
through the open file, never by following a link). Folders: proji's own normal folder and a chosen
folder that proji has just created are set to 0700. An existing chosen folder is **never changed**:
it is refused if another user owns it or the group or others can write to it, and a 0755 folder is
fine (`folders::prepare_private`). Tables: `sync_state` (one row: revision, account,
start field, start and end time of the last good sync of any kind, saved totals, link warnings, and
since migration 2 the end time of the last FULL sync and the project keys of that sync), `projects`, `issues`
(Jira's issue ID is the key), `parent_unavailable`, `links` (once, by link ID, with real source and
target), `link_targets` (what a link says about the issue at its other end, with the time). A failed
sync is kept in memory only: it writes nothing to the file.

**The reporter (story 7.5).** Every search asks for `reporter`. Migration 7 adds `reporter_account_id` and
`reporter_name` to `issues` and `board_issues`, marks the reporter of every saved row as not known (bit 8 of
`unknown_fields`) and asks for a full sync. A reply without the field keeps the saved reporter. The save statement is
in `store/save/upsert.rs`.

**Fields that are not known (story 7.4; the screens are in `src/fields/`).** Migration 6 adds
`unknown_fields` to `issues` and `board_issues`: bits for the assignee, the labels and the due date that Jira's reply
did not give (`issue::unknown`). Not known is never "none". The migration clears the scope of the last full sync, so
the next sync is a full one. Until then an empty field of an older saved row is not known. Rust writes the words
(`views/text.rs`; `agile/fields.rs` for Planning rows and Sprint cards). The details pane shows `Unknown` for a due
date or labels that are not known (`agile_view/facts.rs` in Planning and Sprint), and an issue row says to screen
readers that its labels are not known. A label that an open change adds to such a list shows with "others unknown".
A change in what is known moves the revision. **Not changed:** the filters count unknown labels as "No label", the
Issues filter counts an unknown assignee as "Unassigned", the label menu reads an unknown list as empty, and the
timeline words an unknown due date as a missing one.

**Full sync.** `sync/engine.rs` runs one sync at a time on its own thread (own small runtime), never
on the engine thread. A flag gives one sync for each engine, and an OS file lock (`flock`, released
when the process dies) gives one for each database across processes. A second request gets
"already running". The start time is taken before the first request. The network work
(`sync/fetch.rs`) reads the account, the projects, every page of every project, the missing
parents and, after a start field change, the dates. It returns a finished batch. Then
`store/save.rs` saves everything and the new revision in one short transaction, and the engine
sends one change event after the commit (a revision, no issue data). Anything that fails, is stopped
or reads bad data saves nothing, not even the sync time. A stop (the app quits) ends a request at
once and rolls back a save at its next step. Only a full sync removes issues, after a lookup by ID
(story 3.3, see "Removal").

**The 90-day rule** (`sync/jql.rs`; every "90" in this section is the default of `closed_issue_days`, and `jql::cutoff(started, days)`, `jql::removal_age(days)`, the scope of the saved full sync and the timeline notice all take the days of the setting). JQL: `project = "KEY" AND (statusCategory != Done OR
statusCategoryChangedDate >= "-Nm") ORDER BY created ASC, key ASC`. An issue is kept if it is open, or
became Done in the last 90 days. `statusCategoryChangedDate` is the field that Atlassian documents as
the time a status category changed (`resolutiondate` can be empty for a closed issue, and `updated`
moves with every edit, so an old closed issue would stay for ever). It changes only when the
*category* changes. The cutoff is one instant for the sync (start time minus 90 days). It is sent as a
relative time in minutes (no time zone: an absolute time would be read in the account's profile
zone, which proji does not know), re-computed for each project from the same instant. Jira counts a
relative time from each request, so the window slides while pages are read: the minutes include a
**margin of 60** (`-129660m` at the start). The read of each project is timed with a clock that cannot
go backwards (`Instant`), and if it takes longer than the margin the sync fails (`syncTooSlow`) and
saves nothing, so no issue that was inside the 90 days at the start is lost. The window can hold
issues up to the margin older than 90 days. Not checked against a real site: that Jira accepts
this JQL and that `statusCategoryChangedDate` is set for old issues.

**Start field.** `needsFullSync` compares the saved start field with the field of the CURRENT
settings. `startSyncIfNeeded` reads the settings in `blocking` (no token, no network); a settings
problem is a `failed` result with the problem, never `notNeeded`. After a sync the status uses the field
that the sync really used. If the field changed (also if none was saved), every saved issue that the
sync did not return is looked up by ID in batches (not on the first sync). Since story 3.3 this is the
same lookup that decides removals (one request for each batch, never two), and saved context issues
are refreshed with the parents. An issue whose lookup gives an error keeps its row and loses its old
date (a date from another field is never shown).

**Accounts.** The sync reads the account first and saves its ID. A different account ID on the same
file is refused (`accountChanged`) before the big reads, and again inside the save. Two accounts see
different issues and "My issues" needs the saved ID, so proji never mixes them. Starting over with a
new account is a later story.

**API for TSX** (`library.rs`). `Library.open()` returns a `Session` and never rejects for a store
problem (its status then has state `closed` and the problem). `status()`, `readIssues()`,
`startSync()`, `startSyncIfNeeded()`, `startSyncing()` (story 3.1), `close()`, `onChange` and `onStatus`. Reading needs only the
site, to find the file: no network, no token. Results and errors carry a stable code
(`ProblemCode`) and Rust-written text. Progress is counts and a sentence, never a percentage.

## Blocked markers and the Blocked filter (story 4.5)

The rules are in `blockers.rs` and are never copied. `views/blocks.rs` reads them: it turns
an `IssueReport` into the three markers of a row (`blocked`, `blocked_unknown`, `blocking`, each a `Marker` with a short label
and Rust's words) and into the `Flags` that the filter reads, so a row and a filter cannot disagree. A done issue has no blocked
or unknown marker. Blocking means "blocks unfinished (open) work"; a blocked issue whose state is unknown does not count.

**One read.** `views/load.rs` reads the links (four columns: ID, type name, source, target; only those where
`is_blocker_type` is true are kept) and the link targets (ID, key, status category) in the SAME read transaction as the issues.
The saved issues (normal and context) are the first entries of the index, so they win over a link target; an end in neither is
unknown. The index is built once for each read, after the transaction, with no SQL in it: linear in issues plus links, with
one `report` for each issue (its own links only). No migration: `links_source`, `links_target` and `link_targets` already
exist. A link whose ends are not in the view still counts. The view decides only which rows show. `read_view` and
`read_choices` run in `blocking(...)`, never on the engine thread.

**Closed parents (tree only).** A closed parent row gets `below_blocked`: `blockers::below_counts` over the children lists of
the tree as drawn (after loops are cut), with only issues that are in the view, match the filters and are not done counted
(dimmed parents are not). An open parent and the status layout's group headers show nothing. **Filter.** The Blocked type has
the choices `blocked:blocked`, `blocked:blocking` and `blocked:unknown`. They always show, with counts (also 0), and there is no
`none` choice: a saved `none` matches nothing. Choices saved before 4.5 have no `blocked` list and still load. A delta changes
the list through `store/change.rs`: it already hashes every column of `links`, and `status_category` of `link_targets` and of
`issues`.

## Sort and filter (story 4.3)

Rust: `views/sort.rs` (the sorts), `views/filter.rs` (the pure filter rules, which
take plain data), `views/choices.rs` (the values to choose from, the chips, the words), `priorities.rs` (the read of the site's
priority order), and changes in `views.rs`, `views/{load,tree,status}.rs`, `issue.rs`, `store/{save,schema,change}.rs`
and `sync/{fetch,delta}.rs`. TSX: `src/issues/list-filter-state.ts`, `filter-menu.tsx`, `sort-menu.tsx`,
`filter-chips.tsx`, `src/ui/{popup-menu,choice-list}.tsx`.

**Data.** The sync asks for `priority` and `fixVersions` and saves them on the issue (`priority_id`, `priority_name`,
`fix_versions`). "Version" means Jira's `fixVersions`. Both follow the four-state rule of the dates: absent or unreadable
keeps what is saved, `null` clears. An empty `fixVersions` list also clears. A list with one entry that has no ID is
unreadable as a whole. The versions are a JSON column, like the labels, not a table: one upsert saves them, and a removed
issue takes them with its row (a table would need its own delete). `fix_versions` NULL means unknown (never synced),
`[]` means none: the filter "No version" matches only `[]`. A change of a priority, a version (also its name) or the
priority order changes the delta's fingerprint (`store/change.rs`). **Migration 3** adds the columns and the `priorities`
table, and clears `full_projects`, so that the next sync is a full one (`sync/kind.rs` `needs_full`). It removes no row.

**The order of the priorities.** Jira sites name and order their own priorities, so proji never ranks by name or ID. A FULL
sync reads `GET /rest/api/3/priority/search` (paged by `startAt`, `maxResults`) and saves each priority's place in the order
of the reply, in the sync's transaction (`priorities` table: replaced as a whole). Checked on 2026-11-29 in Atlassian's
OpenAPI file: `GET /rest/api/3/priority` is deprecated ("Use Search priorities"); `priority/search` is not, and needs only
"Permission to access Jira"; the endpoints that give a `sequence` (`PriorityWithSequence`, the priority schemes) need
"Administer Jira". **The file does not say in which order `priority/search` lists its values.** proji takes the order of
the reply as the site's order. This is an assumption that no real Jira has confirmed: check it with a real site before
trusting the "priority" sort (`priorities.rs` is the only place to change). A 403 or 404 does not fail the sync: the order is
then unknown and the last saved order stays. Any other failure fails the sync like every other request. A delta never reads
the order. The sort puts a priority that is not in the saved order after the known ones (by name), and an issue with no
priority last. Nothing invents an order. **Cmd+R "also refreshes versions"**: a full sync already brings fresh versions with
the issues, so there is no extra request for them.

**Sort.** `ViewQuery.sort` and `reverse`: created, updated, priority, key, due date or assignee (story 7.5: no date or nobody
goes after the known ones, and not known after that). The default is created, oldest first. Keys sort by
project and then by number (`APP-9` before `APP-10`). Unknown values go last in both directions. Ties break by issue ID as a
number, always ascending. In the tree the sort works only among issues with the same parent, in the grouped layout inside each
group (the groups keep their order). Loops are still cut at the oldest issue by created date, so the cut does not depend on
the sort.

**Filters.** `ViewQuery.filters` has four lists of choice IDs: `status:<category>:<name>`, `user:<account ID>`,
`label:<label>`, `version:<ID>`, and `none` ("Unassigned", "No label", "No version"). OR inside a type, AND between types. A
choice that no issue has matches nothing. Matches keep all their parents (dimmed). Counts include only matches. The header
says `3 of 12 issues`. With no match the read has the empty state "No issues match these filters" and the action
`clearFilters`. **Closed rows while filtering:** Rust ignores `closed` while a filter is on and uses `filterClosed` instead, so
every match shows under a closed parent. A row that a person closes during a filter goes into `filterClosed`, which TSX keeps in
memory only and empties whenever the filter changes or the person leaves the view. So a closed row lasts only until the
filter changes, it is never saved, and clearing the filter brings back the saved closed rows as they were.

**Choices.** `Session.readChoices({ view, kind, selected, text })` returns the values of one type from the SAVED issues of the
view, ignoring every filter: sorted, with a count and ready-made text, a search (case-insensitive, over the text and the
project) and a cap of 300 (`cutText` says it; chosen values are never cut). A chosen ID that no issue has any more is
returned marked `missing` ("no longer available"). A version shows its project, because two projects can have a version with
the same name. The same module gives the chips and the sort words in `ViewRead.filters` and `ViewRead.sort`. TSX draws them.

**TSX.** The sort and the filters of each view are saved as `issues.sort.<view>` and `issues.filters.<view>` (IDs only,
at most 50 for each type, every value checked, `choices.ts`). Both layouts of a view share them. A change keeps the old rows
until the new read arrives, drops late results, and scrolls the selected issue into view once. The menus are `Popover` and
`Command` from `nsh/base`, wrapped in `src/ui/`. While a menu is open, `AppLayout` gets a shortcut **layer**
(`list-filter-state.ts`, passed as `layer` to `AppLayout`): the app's keys are removed, so typing `j`, `g` or `f` in the
search field only types. The menus' own actions (`list.sort.*`, `list.filter.clear`) are on the layer's allow list. The
palette (story 4.4) adds its own layer: combine the two in the one `layer: () => props.layer?.() ?? null` line of
`src/layout/app-layout.tsx`.

## Request use (story 6.5)

`usage.rs` keeps one record for the app, in memory, since it started. It holds numbers and times of the last hour: no address, ID, name, query or
token. `api.rs` records in the only two places that send (`attempt` for each try of a read, `send_once` for a change), right before
the request goes out. So retries, failures and changes count. What a gate, a permit or the list of allowed reads stops does not. A redirect that a
read follows is not counted. Requests to a local test server count too.

**The light uses what Jira says, never the count.** Jira's burst limits are for each site and endpoint, and the site's other tools
can use them too. No fixed limit is used. On 2026-12-01 (4 GET requests, SCRUM, API token) the 3 endpoints sent `X-RateLimit-Limit: 350`
and `X-RateLimit-Remaining`, and no `X-RateLimit-NearLimit`. Whether two endpoints share one limit is not known: the least PART that was left decides.

| Light | When |
| --- | --- |
| `noData` | no request yet, or Jira sent no limit information that makes sense |
| `ok` | it sent some, and nothing below applies |
| `near` | in the last minute, `NearLimit` was `true`, or at most 20% of a limit was left |
| `limited` | a 429 in the last minute, or the wait of a `Retry-After` (on 429 or 503, at most an hour) is not over |

A limit can fill up again in seconds, so a warning stays for a minute. The light can be green while another tool uses the limit up, until Jira's next
answer. The words name a rate limit only if there was a 429 in the last hour: a 503 with a wait can be maintenance. The times use
the same kind of clock as the holds (`Instant`). It may stop while the Mac sleeps, so a warning can last longer after a wake. The record is for the app, not for
a site: after a change of the site, the old numbers can stay for up to an hour, and the light can show what the old site said until the new one answers.
Nothing here decides when a request goes out: retries and holds are as before.

## Background sync (stories 3.1 to 3.4, Rust half)

Files: `api/retry.rs`, `sync/{kind,schedule,delta,removal}.rs`,
`store/{remove,change}.rs`, `search/confirm.rs`, and changes in `sync/engine.rs`, `sync/fetch.rs`,
`sync/status.rs` and `store/save.rs`. The TSX half is in `src/issues/` (see "Sync status and Cmd+R" below).

**Requests (3.2).** A `Client` retries only if it holds a `Retry` policy (`api/retry.rs`). The setup
check and onboarding never do. The sync turns it on, because every request of a sync only reads data
(a search and a bulk fetch are POSTs, but they read), so a retry is safe. Timeouts, network errors and the
statuses 429, 502, 503 and 504 are tried at most 3 times in all, after about 1 s and then 2 s, with up to
20 percent jitter. 400, 401, 403, 404, any other status and bad JSON are never retried. `Retry-After`
counts on 429 and 503 only, as seconds or as an HTTP date. A value that cannot be read counts as absent.
A wait of 30 s or less is waited for, in place of the normal wait. A longer wait is not waited for in the
request: the request fails with `ApiError::RateLimited { wait }` (at most 1 hour), the engine holds ALL
requests until then (also a manual sync, which is queued: see below), and the problem code is
`rateLimited`, with text that says when proji tries again. A 429 that stays after the tries gives the
same code. The waits are part of the request's future, so a stop ends them at once. The hold is on the
monotonic clock (`Mono`). Every failure, also on page 2 and in each lookup, saves nothing.

**Schedule (3.1).** `Session.startSyncing()` starts it, once for each session. Rust owns it:
`sync/schedule.rs` is a pure decision, `engine.rs` runs it on one plain thread that sleeps on a channel
with a timeout (nothing blocks the engine thread). Launch: a full sync if one is needed, else a delta. Then
a delta `sync_interval_seconds` (default 30) after the END of the last sync of any kind, and a full sync 30
minutes after the end of the last FULL sync (the saved time, so a restart does not skip an overdue full
sync, and a saved time in the future counts as overdue). If both are due, only the full sync runs. A Mac
that wakes from sleep runs one sync, not a burst, because the next time counts from the end of a sync.
After a failure the next automatic try waits 1, 2, then 5 minutes (a success resets it). 401, 403 and any
settings or token problem (also another account) PAUSE automatic syncs until a manual sync succeeds, or the
session restarts: repeated bad sign-ins could lock the person's Jira account. A manual sync may always be
tried, except during a hold. If another process holds the file lock, the turn is skipped with no error.
`Session.close()` and dropping the session stop the schedule at once and join its thread. Tests use an
injected clock (`Clock`, `Mono`) and `Engine::tick()`.

**Which kind (`sync/kind.rs`).** A full sync is needed if no sync has succeeded, the start field changed,
or the configured project keys (as a set, as written) differ from the keys of the last full sync. That list is
saved (`sync_state.full_projects`, migration 2): the `projects` table is not used, because Jira can return
a renamed key. A version 1 file has no list, so it needs a full sync. A delta also gives way to a full sync if
the last sync is more than 24 hours old or in the future, or the last full sync is 30 minutes old or more.

**Delta (3.1, `sync/delta.rs`).** For each project: `project = "KEY" AND (the scope of a full sync) AND updated
>= "-Nm" ORDER BY created ASC, key ASC`. `N` is the time since the last successful sync STARTED, rounded up,
plus the overlap (3 minutes) and a margin (5 minutes). Jira counts a relative time from each request, so the
window slides while the pages of one project are read. The read of a project is timed with the monotonic
clock and fails (`syncTooSlow`) if it takes more than the 5-minute margin. So every request starts at most
5 minutes after `N` was worked out, and the window still reaches back to `since - 3 minutes`. The 60-minute
margin of the 90-day rule is not used for `updated`: it would make every delta read an hour of changes. The
account check (`/myself`) stays in every sync. A delta reads no project, looks up only NEW missing parents (not
a saved context issue, not a parent that is known to be unavailable), refreshes no context issue and REMOVES
NOTHING: no issue, no context issue. It saves the changed issues with their parents, links and dates (a cleared
date too) and the new sync time in one transaction. A link goes only under the existing complete-list rule.
**Known gap:** Jira's search can lag. A change that shows only after the overlap is missed by the delta. The
next full sync corrects it (tested), as it corrects a parent, link or date change that a delta missed.
If nothing changed that a screen shows (the fingerprint of `store/change.rs` ignores `fetched_at`), the new
time is saved, the revision stays and no change event is sent, so the UI does not read the list every 30 seconds.
The status counts are the saved totals (normal issues, context issues), not the size of the reply.

**Removal (3.3, `sync/removal.rs`, `store/remove.rs`).** Only a full sync that read every page of every
project removes issues. A candidate is a saved normal issue that the sync did not return, also in a project
that is no longer in the settings. It is never confirmed with a search. It is looked up by ID (`bulkfetch`,
100 at a time, with `statuscategorychangedate`, which no other request asks for):

| Jira says | Result |
| --- | --- |
| an error for the ID (`issueErrors`), or an entry that cannot be understood | keep, unchanged |
| neither found nor an error, in a reply that names only the IDs asked for | not available: it goes |
| found, in a project that is not one of this sync's projects (by ID) | outside the scope: it goes |
| found, category Done, and a readable change date older than the widest search window (the period, 90 days by default, the 60-minute margin and the rounding minute) | it goes |
| found, in scope (the search was out of date, or the issue moved between pages) | keep, saved fresh as a normal issue |
| found, but project, category or date is missing or unreadable | keep; the fresh copy is saved only if its parent is readable |

A reply that names an ID that was not asked for, or one twice, is a bad reply. A lookup request that fails as a
whole fails the sync. Either way nothing is saved. In the save, an issue that goes becomes a context issue
(with its fresh data, if Jira sent any) and stays only while a saved issue needs it as a parent, directly or
through other context issues. This is worked out after every other change of the same transaction. An issue
that is not available cannot stay: its children follow the `parent_unavailable` rule. A link of a removed issue
stays if its other end is still a saved issue (and `link_targets` keeps the removed issue's last key, title and
status, unless a newer copy is there). It goes if neither end is a saved issue. The save uses set-based SQL
(`json_each`), so a large removal is not quadratic. The status says `3 issues are no longer in scope.` in
plain words. No text says "deleted": proji only knows that Jira no longer shows the issue.

**Sync now (3.4, Rust half).** `startSync()` is always a full sync. If a delta runs, it queues ONE full sync
(outcome `queued`, and more presses queue nothing more). If a full sync runs, the outcome is `alreadyRunning`.
The queued sync starts as soon as the running one ends, also if that one failed, unless a hold is on or the
session is closed. It counts as manual, so a pause does not stop it. `SyncStatus` also says, with every word
from Rust: `kind` (`full` or `delta`), `manual`, `busy`, `queued`, `paused` and `pausedText`, `nextTryText`,
`sidebarText`, and `startedText`, `finishedText` and `atText` as local times (`10:32`, with the date if it is
not today). The times in the data stay UTC. A quiet delta is `state` running but NOT `busy`, and it sends no
status when it starts, so the sidebar does not flicker: draw a running sync only if `busy`.

**Config.** `sync_interval_seconds` is a whole number from 10 to 3600 (default 30). `closed_issue_days` is a whole
number from 7 to 365 (default 90, story 6.3). Onboarding keeps valid old values when it rewrites `config.toml`.

**Not checked:** all of the above against a real Jira site; that a real `bulkfetch` always sends `issueErrors`
(if it leaves the list out when it is empty, nothing is removed, because the reply is then not understood); that
`statuscategorychangedate` is in a real reply.

## Issue details (story 4.1)

Rust: `detail.rs` (the client: one issue by its ID, then every comment page),
`detail_view.rs` (what TSX gets, with every text), `store/details.rs` and migration 3 (`details`, `comments`),
`sync/engine/details.rs` (the rules below) and three `Session` methods: `readDetails(id)`, `refreshDetails(id,
explicit)` and `cancelDetails()`. TSX: `src/issues/details*.ts(x)` and `src/ui/rich-text.tsx`. Never tried against a real
Jira site.

- **Fetch.** `GET /rest/api/3/issue/{id}?fields=...` (summary, status, issue type, priority, assignee, reporter, labels,
  created, updated, due date, the start field, fixVersions, parent, description), then `GET .../comment?startAt=N&
  maxResults=100&orderBy=created` for every page, oldest first. Always by ID, never by key. The reply must be for the ID that
  was asked for. A bad total, a page that starts elsewhere, a page with no new comment before the total, a repeated
  comment ID, a total that changes or more than 100 pages is a bad reply: never a short list that looks complete. A
  property is saved only if Jira sent it (`null` is "known empty", absent is "unknown" and shows `Unknown`). Only a
  person's account ID and display name are kept: no email.
- **GitHub pull requests (story 4.6, `pull_requests.rs`).** After the comments, `GET /rest/dev-status/latest/issue/
  summary?issueId={id}`, then, for each source in `summary.pullrequest.byInstanceType` with a count above 0 (at most 5),
  `GET .../issue/detail?issueId={id}&applicationType={source}&dataType=pullrequest`. This is Jira's own undocumented
  API for its Development panel: it can change without notice. The source must be the key that the summary gave
  (`oAuth-com.github.integration.production` for the GitHub for Jira app): `GitHub` gives an empty list and no
  `applicationType` a 500 (checked on a real site, 2026-12-03, #125). Any problem with these reads is "could not be
  read" (`details.pull_requests = 'unavailable'`) and never fails the details; only a stop ends the read. Kept: the
  number, title (500 characters at most), state, URL, repository name and last update, at most 50, open and draft first,
  then the newest. Only an `https://github.com/` URL is kept. No author, reviewer or picture is kept. The requests count
  as Details in the request light. They are read only with a details refresh, and linking a PR does not change the
  issue's `updated`, so an automatic refresh can skip them; `Cmd+R` reads them again.
- **Pull request markers (story 6.11, `pull_summary.rs`, `pull_mark.rs`, `sync/pull_field.rs`, `store/pulls.rs`).** A
  summary for every issue, read in bulk with the sync search: no request per issue.
  - *The field.* Every FULL sync reads `GET /rest/api/3/field` (a delta never does) and finds Jira's "Development"
    field by its schema (`custom` ends in `:devsummarycf`), never by name or ID, so a field that is added, removed or
    made again is seen. The request stops at once with Stop or a settings change. Its answer, an ID or "none", is
    saved in `sync_state.pull_field` (with `pull_field_checked_at`) in the sync's own transaction, so a sync that stops
    saves nothing. A delta uses the saved answer. A failed read never fails the sync: it uses the saved answer, and
    the next full sync asks again. A site with no such field gets no markers and nothing extra in the search. With no
    field, every saved summary is kept: the absence of a field never says "none".
  - *The sync.* The client asks for the field in every issue read (`Client::wanted_fields`: the search, the bulk
    fetch of context issues, the removal lookup and the board lists), in full and delta syncs alike.
  - *Parsing.* A real site (2026-12-12) sent the value as a STRING: `{pullrequest={...}, json={"cachedValue":{...}}}`.
    Only the JSON after `json=` is read: `cachedValue.summary.pullrequest.overall`, its `count`, `state` (OPEN, MERGED,
    DECLINED, any other), `open` and `lastUpdated`. A field that the reply leaves out (Jira leaves an empty field
    out), `null`, `{}` or a count of 0 is "none". Text with no `json=` part, bad JSON, `errors` that are not empty, a
    `summary` with no `pullrequest` or another shape is "not known" (`unknown`), never a failed sync.
  - *Saving.* Migration 10: `pr_state` (`none`, `unknown`, `open`, `merged`, `declined`, `other`; NULL for "no summary
    saved", as in every row from before), `pr_count`, `pr_open` and `pr_updated`, in `issues` and `board_issues` (a
    context issue that becomes a board issue keeps them). An issue read without the field keeps its saved summary.
    "Not known" never replaces a known summary. The migration makes the next sync a full one. The fingerprint covers
    the shown columns, so a changed marker moves the revision.
  - *Which value wins.* The field's value is Jira's cache; the details read (below) is live. `pr_updated` is the time
    of the details read that saved the summary (NULL when it came from the cache). A cached value replaces it only if
    its `lastUpdated` is later; a cached value with no time ("none") does not. An older details read never replaces a
    newer one (`store/save/upsert.rs`, `store/pulls.rs`). Jira's dev-status summary sent `lastUpdated: null`, so the
    read's own time is used for it.
  - *Details refresh.* The dev-status summary of story 4.6 has the same `summary.pullrequest.overall` shape. When it
    answers, the details save also writes it to the issue's summary, in the same transaction, and moves the revision if
    it changed (so the screens read the rows again; the live revision only goes up). Opening an issue fixes a stale marker. "None" never replaces "no
    summary saved", so a site with no field does not reload the screens for every issue that is opened.
  - *Staleness.* Jira's value is its cached summary (`isStale` was `true` on the real site) and can be out of date. A
    delta sync reads only the issues whose `updated` is in its window. With the mock (and the Rust fake,
    `tests/sync_pull_summary.rs`), a summary that changes without a change of `updated` is missed by the delta and
    corrected by the next full sync. Story 4.6 found that linking a pull request does not change `updated`. So a new
    pull request may show only after a full sync (every 30 minutes) or after the issue's details are opened. No real
    site has shown otherwise.
  - *Words.* Rust writes the tooltip and the spoken words (`1 pull request, declined`, `3 pull requests, merged, one or
    more open`, `Pull requests not known`) and the count, only when it is above 1. See [design.md](design.md).
- **Store.** The description and each comment are saved as the RAW ADF JSON, and converted by `adf.rs` when they are read (off
  the engine thread, so converter fixes also apply to saved details). A document over 1 MB is not saved: it is marked too
  large. Details and all comments go in ONE transaction, after every request worked, with the fetch time and the
  issue's `updated` of that fetch. A failed or stopped fetch changes nothing. A save never changes an `issues` row, a link or
  the sync revision (the list does not read again), and is refused if the file's account is not the account of the fetch
  or no account is saved. It waits at most 2 s for the writer, so it never holds up a sync's save. A full sync deletes the
  details of an issue that leaves the store in the same save, unless it is still an issue or an end of a saved link. A delta
  removes none.
- **Account safety.** Before the first details request with a client, `/myself` is checked against the saved account. The
  checked client is kept for 5 minutes, and dropped after a 401, a settings or account problem or a change of the settings
  it was made from (the settings file is read again each time: no token, no network). With no saved account nothing is fetched.
- **Lockout and rate limits.** Details use the SAME engine state as syncs. No request goes out during a `Retry-After` hold, automatic
  or explicit. A `RateLimited` answer sets the hold for everything. While automatic syncs are paused, an AUTOMATIC refresh
  sends nothing and only an explicit one may try. A 401, a settings or token problem or another account pause automatic
  syncs exactly as a sync's failure does. A 403 or 404 for one issue (or one comment page) pauses nothing: the issue is "not
  available" and the saved details stay. The sync's retry policy is used. A details request may run during a sync.
  `Engine::stop` cancels the wait, the request and the save at once.
- **One fetch, and the wait.** At most one runs. A new request for any issue cancels the old one. The automatic refresh
  (the pane opened an issue) waits 300 ms in Rust (the retry policy's sleeper), so moving quickly with `j` and `k` sends nothing
  for issues that were only passed. Then it asks only if the details are missing, older than 5 minutes, or the saved issue's `updated` is
  newer than the one the details were fetched with. An explicit refresh (Cmd+R) skips the wait and these checks.
- **TSX.** The pane shows the row at once, then the saved details (`readDetails`), then the fresh ones (`refreshDetails`).
  An answer for another issue, or for an older request, is dropped (by ID and by request number). The old details stay on screen
  during a refresh and after a failure, with Rust's sentence above them. Jira text is shown by ONE component, `RichText`, which is the only
  importer of `TextView` and sets `html`, `math`, `alerts` and `images` off (see `adf.rs`). `TextView`'s links default to "report"
  (it opens nothing: `nsh-base` `text_view/view.rs` `link_press` is the only `open_url` call and needs `links="open"`), and
  `RichText` opens a link only through the app's `openUrl` and only for http and https. The pane is one `List` (only the rows
  near the viewport exist, so many comments keep selection quick) that is focusable and scrolls with the keyboard.
- **Relationships (story 4.2).** They are NOT a field of `DetailsView`. `Session.readRelations(id)`
  (`relations.rs`, `relations/read.rs`) is its own read: one SQLite read transaction, no network, no token, no migration. It
  uses only indexes (`issues` and `link_targets` by primary key, children by `issues_parent`, links by `links_source` and
  `links_target`; plan tests in `ext/jira/tests/relations.rs`), and `blockers.rs` for every blocker rule and order. The pane
  reads it for the shown issue and again when the list's revision changes; late answers are dropped by issue, request and
  revision. **Loading an issue that is not saved:** `store/details.rs` now accepts an issue that is a row of `issues` OR an end
  of a saved link (one extra `EXISTS` on `links_source` / `links_target`), and `Freshness.link_end` lets the engine fetch it. Every
  4.1 rule is unchanged for it (account first, hold, pause, one fetch, 300 ms, freshness, one transaction, no issue row, no
  revision change), `remove_orphans` already keeps the details of a link end and deletes them with the link in a full sync
  (`ext/jira/tests/relations_load.rs`). A parent that is not saved is "not available", so it is never loaded. **TSX:**
  `relations-state.ts` keeps the shown issue, the cursor and the history (`history.ts`); `details.tsx` draws the rows. The
  action context `relations` (the details pane while the relationships have the focus) is chosen by `AppLayout`'s
  `detailsContext` prop; `onFocusOut` of the pane ends it.
- **Not checked:** all of the above against a real Jira site; that a `List` of variable-height `TextView` rows scrolls well with
  hundreds of comments (the pane was chosen on the source and the docs, not measured); that Jira's `orderBy=created`
  gives oldest first on every site; the look of the pane in a real window (no check is recorded).

## Quick find and Jira search (stories 6.1 and 6.2)

`Cmd+F` ("Find an issue", global, in the palette) opens one window, a layer like the palette (`src/palette/layers.ts`, `src/find/`).
Rust owns everything else.

- **Quick find (`ext/jira/src/finder.rs`, ranking in `find.rs`).** `finder::Service` keeps ONE `FindIndex` for the newest
  revision. `index()` reads the saved issues in one read transaction with `views::load::read_in`, keeps the normal issues (no
  context issue), builds the index, and shares it (`Arc`). It runs inside `blocking(...)`. A caller that comes while a build runs
  waits for that build, so a key typed at once never builds twice. The index also keeps the IDs of the normal issues and the
  project key of each. `Session.find({text})` gives rows with every text (the name for a screen reader, `meta`, the cut text
  `Showing 50 of 312. 262 not shown.`, the empty text, the label `Search Jira for "..."`). TSX drops all but the newest text's
  answer (`seq`) and any answer from an older revision (`find-state.ts`). A new revision asks again for the same text and keeps the
  highlighted row by ID.
- **Showing a result in the tree (`issues-state.ts`, `showFound`).** It reads the parents (`readRelations`), then makes trial
  reads (`readView`) in this order: the view as it is, with its closed parents opened (saved rows, or the filter's temporary rows while
  a filter is on, as `showInList` does); All Issues in the tree with its own filters; All Issues in the tree with its filters cleared
  (only that view's). Nothing changes until a trial shows the row. Then one change is made and `Find.revealText` (Rust) says what
  changed. If no trial shows it, only the details pane opens it (`Find.paneOnlyText`). A late answer changes nothing if the person did
  something else since (`snapshot()`, `hooks.wanted`). In the timeline, a row that shows there is selected and its pane opens.
- **Jira search (`sync/engine/search.rs`, client in `remote_search.rs`).** It runs only when the person asks (the row "Search Jira for
  ...", `Cmd+Enter`, or the button). It follows the rules of the details of one issue and shares their code (`details_client`, `gated`,
  `guarded`, `account_flow`, `api_flow`): the saved projects only, the account of the saved data (`/myself`), the kept or a newly
  checked client, the gate before every send and retry, no request during a hold. It is "explicit", so a pause does not stop it. A
  `Retry-After` sets the engine's hold (the later end wins, the sidebar shows it). A 401 pauses the automatic syncs and drops the kept
  client, and that cancels a running search (`drop_client`). One search at a time: new text, a new search, `cancelJiraSearch` (the
  window closed), `Engine::stop` and a changed account cancel the old one. The engine keeps the JQL and the page token in memory. TSX
  gets a local search number (`JiraRead.number`). `searchMore(number)` checks that the account and the saved projects are the same, and
  that the token is for the same search. Each next page loads only on request, and the count is "N loaded", never a total.
- **Nothing is saved.** A search writes no issue, link, target, details, project, sync time, revision or removal, starts no sync, and does not
  delay one. Whether a result is saved comes from the index of the current revision (an ID lookup, no SQL, `recheckJiraSearch` repeats it
  when the revision changes). A context issue is not saved. The text lives only in memory, in the running search. It is in no log, error
  or message, and not in Storage or SQLite. Results from Jira show as plain text.
- **What TSX does.** Orders the calls, drops late answers, keeps the highlight, draws what Rust returned, and runs the window's keys
  (`src/find/find-actions.ts`: `Cmd+F`; the `dialog` actions Ctrl+N, Ctrl+P, Cmd+Enter, Cmd+O, Cmd+Shift+C, enabled only while the window is open).

## The issue list (stories 2.5 and 2.6)

Rust files: `views.rs` and `views/` (`load`, `tree`, `grouped`, `groups`, `status`, `text`,
`select`, `attention`, `url`). TSX files: `src/issues/`.

**One read gives rows that are ready to draw.** `Session.readView(query)` takes the choices (the view `mine`, `all` or
`project:<ID>`; the layout `tree` or `status` (the grouped list), the grouping; the closed row and group IDs; the selected ID and its place) and returns one
consistent snapshot, read in one SQLite read transaction in `blocking`: the revision, the rows (flat, in order, only the
ones that show), the title and count, the row to select, the IDs of every row that can open (for "close all"), the
sidebar entries and counts, an empty-state sentence with its one action, an `attention` (a problem and whether the setup
check can help) and `staleText`. Each row has its ID, kind, level, indent, level number, open state, parent row and
first child (for the arrow keys), key, title, status icon kind and name, labels, dates, count text with its tooltip,
dimmed flag, warning and accessible name. TSX calculates none of it.

**Rules in Rust.** The grouped layout (`views/grouped.rs`; the groups and their order are in `views/groups.rs`,
[relationships.md](relationships.md)) leaves context issues out and is oldest first inside a group by default. Status
groups are by name AND category (ID `status:<category>:<name>`), the others `group:<kind>:...`. `ViewRow.id` is the
row's own ID and `issueId` its issue: they differ only when grouped by label. Only status group headers have an icon.
Grouped by due date, `dayEndsInMs` says when to read again. The tree
follows [relationships.md](relationships.md): any depth, 20 points a level up to 5 levels, then the level number (`L6`),
dimmed parents, "Parent not available" (the `parent_unavailable` marker wins over a saved copy), loops cut at the oldest
issue of the ring with a warning and no issue hidden, counts of direct saved children in the view, siblings oldest first
(numeric ID breaks ties). New parents start open: TSX saves only the CLOSED IDs for each view. My Issues uses the account
ID saved by the sync, so it works offline. If the selected row is hidden by a closed parent or group, Rust selects the
outermost one. If it is gone, Rust selects the row in the same place. Every step is linear in the number of issues, and
the tree is walked without recursion.

**What TSX owns.** The view, the layout for each view, the closed IDs for each view, the selected ID, and the order of
calls. They are saved in NSH `Storage` as `issues.view`, `issues.layout.<view>`, `issues.group.<view>` and
`issues.closed.<view>` (the keys a person chose are `shortcuts.overrides`: docs/shortcuts.md): IDs and
choices only, never issue text, at most 2,000 closed IDs, and every value is checked when it is read
(`src/issues/choices.ts`). `j`, `k` and the arrows move to the next or previous row that TSX already has, so they never
wait for Rust. Everything that needs data starts a read (`src/issues/read-loop.ts`): one at a time, with one more if
something changed meanwhile, old answers dropped by request and revision, old rows kept until the new ones arrive, a
failed read keeps them and shows Rust's error.

**Startup.** `Library.open()` opens the store (no network, no token). The first read shows the saved issues at once.
Then `startSyncing()` (once for each mounted `Session`, after the first read was asked for, never before the saved issues show) starts Rust's
schedule: the launch sync (full if one is due, else a delta), then deltas and full syncs. The sync reads the settings and the token itself,
so the setup check does not run at startup. It runs when Rust reports a setup problem (`attention.setup`: missing or bad
settings or token, a project or start field that cannot be used) and there are no saved issues to show: the setup screen is
reused. With saved issues the same problem shows in a banner, and its button runs the check. A failed sync never hides saved
issues. Each opening of the window has one `Session`, closed with the window and when the app quits. The Dock icon opens the
window again, and its session waits for the old one to close (`src/start/app-window.tsx`).

**Sync status and Cmd+R (TSX side).** `src/issues/issues-state.ts` keeps the `SyncStatus`. `onStatus` asks for a new read only when `busy`,
the presence of `lastFailure` or `paused` changes: a quiet delta (`running`, not `busy`) causes no read, and a commit comes through `onChange`. The "syncing"
main screen needs `busy` (a first sync is full, so it is busy). `sync.now` (`Cmd+R`, the sidebar button) calls `startSync()`; it is off when there is no status,
the store is closed, a full sync runs or one is queued. For `queued` and for `alreadyRunning` with a busy status TSX adds no message: the sidebar
shows Rust's `sidebarText`. The sidebar draws `sidebarText`, and only the `pausedText`, `nextTryText`, `removedText`, warnings and the failure (`atText`, `fix`) that
it does not already say. Its live region speaks Rust's `sidebarText` only when the kind of state changes (busy, queued, paused, failed, idle).

**"Open in Jira" and "Copy issue key".** `Views.issueUrl(key)` builds `<site>/browse/<encoded key>` from the config file's
site. TSX opens it with `openUrl`. TSX copies with `Clipboard.writeText`. `Views.resultText` writes the message.

## The project timeline (stories 5.1 to 5.3)

The date, range, scroll and blocker rules are in `ext/jira/src/timeline*` (stories 1.4
and the rules story). `ext/jira/src/timeline_view.rs` and `timeline_view/` are the service over them, and the `Session`
exports it (`ext/jira/src/library.rs`).

- **Prepared data.** `prepareTimeline` (async, in `blocking`) reads one project in ONE read transaction (issues, links, link
  targets) and keeps the answer in memory in the `Session`: one prepared timeline, for one revision, project, set of closed rows
  and filters. A new one replaces it, and every other call names its number, so old data is `stale` and is never used. TSX asks
  again after each `onChange`, and when the project, the closed rows or the filters change. The engine thread never waits for it.
- **Frames are a SYNC call.** `timelineFrame`, `timelineMove`, `timelineStep` and `timelineDetails` are plain `fn`s: in NSH a plain
  `fn` runs inside the TSX call, on the engine thread (docs/nsh.md, "Calling Rust from TSX"), so a scroll or a key gets its answer in
  the same turn, and a row never draws empty while a promise is open. They do bounded work from memory: the rows near the viewport,
  the visible days and at most 200 lines and 200 markers. They never read SQLite and take no lock that a sync holds (the sync holds
  the store's locks and writes through its own connection). The cost of a sync call (the values made for TSX) was not measured: a frame
  holds about 40 rows, so it should be small. If a frame ever proves slow, the fix is a smaller frame, not an `async` call.
- **Rows are the list's rows.** `build.rs` runs `views::tree::layout` for one project twice: with nothing closed and no filter, for
  EVERY saved issue of the project in tree order (so a calculated range covers closed and filtered-out descendants and filters
  never change a range), and with the closed rows and the filters, for the rows that show. Counts, dimmed parents, loops,
  unavailable parents and the sort (oldest first) are the list's code, not a copy. Issues of other projects go in `others` and only fill in
  the far end of a blocker link. A parent that the tree shows only as a parent (a context issue, maybe of another project) is a
  row like any other: its own saved dates draw as they are, and with none it shows a calculated range from its saved children. A
  date that it has counts in the drawn range. Nothing is invented.
- **Today** is this Mac's calendar day, from a clock the service is given (`timeline_view::Clock`; tests give their own). A frame for
  another day is `stale`, and `prepareTimeline` says how many milliseconds are left of the day, so TSX asks again then: a change of
  day (midnight, or after sleep) updates the view without a restart.
- **The epic filter** (`views/epic.rs`, `FilterKind::Epic`, ID `epic:<issue ID>`) finds epics by the issue type's level 1
  (`type_level`), never by name. A choice includes the epic and every saved issue below it at any depth. "No epic" matches an issue
  that is known to have no epic above it. An issue whose chain of parents ends at a parent that is not available or not saved, or in
  a loop, is not known to have none: it does not match "No epic" (it still matches an epic found below the break). If no issue of the
  view has a level, the top-level parents (roots with saved children) are offered instead, and the choice list says so (`note`). The
  list does not offer the epic type (`KINDS` has four; `TIMELINE_KINDS` is label, epic, progress and level; `MAP_KINDS` is label and epic). Two more rules: an issue or ancestor whose type level is not saved could be an epic, so with no epic found the result is unknown (the issue's own missing level counts too); and in the top-level mode an issue whose parent is unavailable or not saved is not a known top-level parent (not a choice, chain unknown). Filters never change dates, ranges or what is blocked.
- **Frames cover more than the screen.** TSX asks for ten rows above and below and one lane width on each side. A scroll event costs
  one signal write and a few comparisons (`ensureFrame` in `src/timeline/timeline-state.ts`) and asks for a frame only when the
  viewport leaves the rows or the dates that the last frame covers (`coversFrom`, `coversTo`, `firstRow`, `rowCount`). Rows are one
  `List` of row NUMBERS, so names and bars scroll together natively. The layers behind and in front of the rows are one view each,
  moved by `translate(-offset, -scrollY)` with the List's own reported offset, and their children sit at the row number times 36.
- **What TSX owns.** The project, the zoom, the position as a DATE, the name column width, the closed rows, the blocker choice, the
  filters, "without dates" and the selected ID, in `Storage` for each project (`src/timeline/choices.ts`), and the order of calls.
  The window has ONE session and ONE sync: `createIssues` opens and starts them, and the timeline uses `issues.session`.

## Credentials

Read the token in this order: `JIRA_API_TOKEN`, `token_command`, then
`credentials.json` in the config folder. **Decision (user, 2026-11-29, "for now"): proji does not use
the macOS keychain, and needs no proxy.** The token file is plain text: programs that run as this
user can read it, and backups may include it. Run `token_command` without a
shell. NSH `Storage` is plaintext, so never use it for tokens. Redact tokens in
errors and debug output.

Story 2.3 built this (`ext/jira/src/{config,token,credentials,endpoint,api}.rs`):

- **Settings:** `config.toml` in the config folder (`PROJI_CONFIG_DIR` or the normal folder).
  Keys: `site` (https), `email`, `projects` (a list of keys), and the optional `token_command` (a
  list: program first, no shell) and `start_date_field` (`customfield_<number>`). The code checks
  every key by hand and refuses unknown keys, duplicate or empty project keys, and any key that
  looks like a token (`token`, `api_token`, `password`, `secret`). No error repeats a value from the
  file.
- **Token:** a source that is set but fails gives its own error. The code does not try the next
  source. The only exception: `credentials.json` is last, and a missing file means "no token". An empty
  token is an error, also from a variable that is set but empty. `token_command` has a 15-second
  limit and a 16 KiB output limit, and its output never appears in an error. It runs in its own
  process group, and the whole group is stopped when the command ends, fails, times out or prints
  too much, so no helper process stays behind. A helper that keeps the output pipe open does not
  delay the token: after 200 ms the code uses what the command had written when it exited. The
  output is read without a thread.
- **`credentials.json`** (`ext/jira/src/credentials.rs`) is one JSON object with exactly three text
  fields: `{"site": "https://example.atlassian.net", "email": "you@example.com", "token": "..."}`.
  The code reads only: it never changes permissions and never fixes a file. Rules:
  - It must have the same `site` (normalized as in `config.toml`) and exactly the same `email` (no
    letter-case folding, so a typo cannot pass) as `config.toml`. If not, it is an error, so that
    changing `site` never sends the token to another host.
  - No other, repeated or missing key, no other type, no data after the object, at most 8 KiB.
    A hand-written reader finds repeated keys (`serde_json` would keep the last). No error repeats
    any key, value or piece of the file. The placeholder `PASTE-YOUR-TOKEN-HERE` is refused.
  - The folder is opened once with `O_NOFOLLOW`, so it cannot be a link itself (links earlier in
    the path are followed, because macOS has some of its own). Then the file relative to it, once, with `O_NOFOLLOW`, `O_NONBLOCK`,
    `O_NOCTTY` and `O_CLOEXEC`. `fstat` on that open file: a regular file, owned by the effective
    user, one hard link, mode 0600 or 0400 and no other bits. The folder must be
    owned by the user and not writable by group or others (checked only when a file exists).
  - **Limit:** macOS ACLs can give others access to a 0600 file. Reading them needs an unsafe C
    call (`acl_get_fd`), so it is not checked. Access through an administrator account, a backup
    or any program that runs as this user is possible by design.
  - While `JIRA_API_BASE` is set, the file is not opened, not even to check that it exists.
  - Saving the token from the app is story 6.3: write a new 0600 temporary file in the same folder,
    `fsync` it, then `rename` it over the old one.
  - Story 1.3's packaged-app probe still has its own keychain code (the user reported on 2026-11-29
    that story 1.3 is okay, with no notes for each step). The main app does not use it.
- **`JIRA_API_BASE` (tests only):** must be a loopback IP address (`127.0.0.1`, `::1`). It is an
  error if it is set but empty, not an address, or not loopback. While it is set, only
  `JIRA_API_TOKEN` is read: `token_command` does not run and `credentials.json` is not opened. The client
  `PROJI_HTTP_TIMEOUT_MS` shortens the request time limit, and only
  while `JIRA_API_BASE` is set.
- **No proxy (decision, 2026-11-29; the user confirmed that they need none):** proji has no proxy support for now. Every client calls
  `no_proxy()`, so `HTTP_PROXY`, `HTTPS_PROXY` and `ALL_PROXY` are ignored, for a real site and for
  a test server alike. Data goes only between this Mac and the Jira site. Someone who needs a
  proxy needs a new story. `ext/jira/tests/proxy.rs` checks it.
- **Requests:** one `reqwest` client with a 10-second connect limit and a 30-second total limit
  on every request. The token goes only in the `Authorization` header. A redirect is followed
  only inside the same origin. Errors name the kind of problem and nothing from the reply.
  Retries and `Retry-After` come in story 3.2.
- **`Setup.check()`** is the TSX call. It returns a `Report` that is ready to draw: a summary
  sentence, the account (with its ID), one result for each project, the start field result, and
  a list of problems. A problem has a stable code, a title, one sentence that says how to fix
  it, and the setting or project it is about. One bad project does not hide the others. See
  `ext/jira/src/report.rs`.

## Onboarding

**Connected to the app.** `App.tsx` mounts `src/start/start-app.tsx`.
The user asked for it on 2026-11-29: on first start the app asks for a token, with links that say how
to get one, and (later) a second way with device OAuth. OAuth is not built and has no button.

- **Rust** (`ext/jira/src/onboarding/`): `Onboarding.status()` (whether to show it), `Onboarding.copy()`
  (every fixed text and the two links) and `Onboarding.open()`, which returns an `OnboardingSession`
  that holds one attempt. All checks and all texts are Rust's.
- **TSX** (`src/onboarding/`): a thin screen. It takes its controls as an object
  (`OnboardingControls`, which `OnboardingSession` satisfies), so tests give stand-ins.
  `src/ui/` has the new controls: `TextField` (label, help, error linked for screen readers, masked
  option), `LinkButton`, `CheckboxRow`, `ProgressText`.
- **Flow:** (1) welcome, how to get a token, site, email and token; (2) the confirm screen with the one
  address that the token will go to: nothing is sent before the person presses Connect there;
  (3) sign-in with `/myself`, then the projects (paged `GET /rest/api/3/project/search`, 100 a time,
  at most 20 pages, with a clear "cut off" line; Rust filters; at most 50 chosen, the limit of
  `config.toml`); (4) review of the files, with a yes if a real file would be replaced; (5) save, and
  "You're ready". Back keeps what was typed. Cancel before the save changes no file.
- **The site:** `your-company` always becomes `https://your-company.atlassian.net`
  (letters, digits and hyphens only). `your-company.atlassian.net` and a full `https://` address are
  accepted. Refused before any request: other schemes, a user name, path, query, port, IP address,
  non-ASCII text, and the reserved names (`.invalid`, `.example`, `.test`, `.localhost`,
  `example.com`, `.net`, `.org` and their subdomains). A full address that is not on `atlassian.net`
  is allowed, with a warning, and the person sees it on the confirm screen.
- **Where the token is, and for how long:** the person types it in a masked field (an
  `NSSecureTextField` on macOS, `nsh-platform-macos` `text_input.rs:1`, `:2624`; the field also sets
  autofill, autocorrect and capitals off). TSX passes it to Rust once, when Connect is pressed, then
  clears its signal. In Rust it is a `Secret` in the session (also in the request header, and in
  `reqwest`'s buffers while a request runs). Rust never returns it. A second try after an error uses the
  held token, so the field stays empty and says that a token is held. `close()` (and dropping the
  session, and cancelling) forgets it and stops the requests. After a save it is in `credentials.json`
  (plain text, 0600) and forgotten. **Memory is freed, not zeroed**: there is no wipe crate, and the JS
  string that the person typed cannot be wiped either. A JS string lives until it is collected.
- **Status** (`Onboarding.status()`, `ext/jira/src/onboarding/status.rs`; no network, never runs
  `token_command`, opens `credentials.json` only when no higher token source is set and no test server
  is in use):

  | `config.toml` | token source | answer |
  | --- | --- | --- |
  | missing, or the example values (site `https://your-company.invalid`) | any | not set up: show onboarding |
  | broken | any | broken config: do not show it. Say what is wrong. Never replaced unless the person starts again and agrees |
  | valid | `JIRA_API_TOKEN`, `token_command`, or a test server | ready (`credentials.json` is not opened) |
  | valid | none; `credentials.json` missing or the example | needs token: show it with site and email filled in |
  | valid | none; `credentials.json` real and matching | ready |
  | valid | none; `credentials.json` broken or for another site or email | broken token: do not show it |

  Only one part missing: the flow runs whole, with the site, email and projects filled in. If they do not
  change, `config.toml` is not rewritten. A real `credentials.json` with no valid `config.toml` is not
  looked at: replacing it needs a yes at the review.
- **The save** (`ext/jira/src/onboarding/save.rs`): the folder is opened once without following a link
  (a new one is created as 0700; an existing one is changed only if it is proji's own normal folder,
  and only to remove group and other write), then everything is relative to that open folder. Each
  file: a new temporary file (`O_EXCL | O_NOFOLLOW | O_CLOEXEC`, mode 0600, a random name), all of it
  written, `fsync`, a last check that the target is still the file that the person agreed to replace
  (device, inode, size and change time), `renameat`, `fsync` of the folder. The temporary file is
  removed on any failure. **`credentials.json` first, `config.toml` last.** `credentials.json` is read
  only if its `site` and `email` equal those of `config.toml`, so: before the first rename nothing
  changed; after it and before the second, the new token sits next to an old `config.toml` that names
  another site (refused as a mismatch), or none (no setup at all), or the same site and email (the
  site that the person confirmed); after both, both are in place. A half-finished save never sends a
  token to a wrong site. After saving, both files are read back with the normal code.
  - Refused: a link, a folder or a FIFO in the place of a file, a file owned by someone else, a link as
    the folder. A file with real content is replaced only after a yes, and only if it is still the file
    that was shown. The review shows file names and paths, never what is in them.
  - **A small race is left:** between the last check of the target and the rename, another program could
    swap the target (macOS has no "replace only this inode" rename). The window is microseconds long,
    in a folder that only this user can write to, so only this user's own programs can use it.
  - A valid old `config.toml` keeps its `token_command` and `start_date_field`, and the review says so.
    If `JIRA_API_TOKEN` is set, or the kept `token_command` exists, the review says that proji will not
    use the new token until that source is removed (it names the source, never shows a value).
  - **In a test run (`JIRA_API_BASE` set): neither file is opened or written, the config folder is not
    created, and the last screen says that nothing was saved.**
- **Startup and how it is connected** (`src/start/start-app.tsx`; one of `OnboardingHost` and `IssuesApp` is mounted
  at a time, each binds its own keys and removes them on unmount):
  1. `Onboarding.status()` is called once. It uses no network. The window shows its plain background until it answers.
  2. `notSetUp`: onboarding, with `Library.open` never called. Every other reason, and a rejected call: `IssuesApp` at
     once, so saved issues are never hidden by a setup problem.
  3. `needsToken`: `IssuesApp` opens as usual. Only when its mode becomes `setup` (nothing saved and a setup problem) it
     asks `takeOver`: onboarding then replaces it, once for each launch, with the site and email from the status, and the
     setup check does not run. With saved issues, the banner stays.
  4. `brokenConfig`, `brokenToken`: never automatic. The setup screen and the banner have "Set up again"
     (`setup.again`). It reads the status again, opens onboarding, and starts no check and no sync. It works after "Not
     now" too. `canStartOver` is not used to hide it: onboarding asks before it replaces a real file.
  5. "Not now" goes to a new `IssuesApp` and onboarding does not start again by itself in this launch.
  6. A save (`result.saved`) mounts a new `IssuesApp`: `Library.open`, the saved issues, then `startSyncing()`, as every start does. No special case is
     needed: the engine reads the saved settings when it opens (`open.rs`, `Settings::of`), the launch sync picks a full sync when the
     projects or the start field differ from the last full sync (`kind.rs` `needs_full`, used by `choose`; `engine.rs` `begin`), and a new session has no pause
     (`Live::new`). A save that changes only the token, or nothing, gets a delta, or a full sync if one is overdue. No `Setup.check()`: the sync
     checks the settings.
  7. `IssuesApp` closes its session when it unmounts, and `close()` joins the sync worker. `src/start/library-gate.ts` keeps
     those promises, and the next `Library.open` waits for them, so the new sync never meets the old one's file lock
     ("already running").
  8. `Onboarding.open()` is synchronous in Rust, but a test stand-in returns a Promise, so the app calls
     `await Onboarding.open()` behind an async prop. A session that arrives after the window is gone is closed at
     once. The typed token goes only to the `OnboardingSession`.
  9. The root `nsh.json` has no `capabilities`, so `openUrl` works. If capabilities are added, grant
     `openUrl` for `https`.

## Settings (story 6.3)

`Session` has the calls (`ext/jira/src/library.rs`, code in `ext/jira/src/settings/`):
`settingsCopy`, `readSettings`, `loadSettingsChoices`, `checkSettings`, `saveSettings`, `checkToken`, `saveToken`,
`forgetSettings`, `disconnectPlan`, `disconnect`. They are members of the session on purpose: a test that replaces
`Library.open` replaces all of them, and `scripts/check-app-opens.py` checks that the stand-in covers each one. TSX
(`src/settings/`, the view at the bottom of the rail, `Cmd+,`) only draws what Rust returns.

**Tabs** (`TABS` in `settings-state.ts`): Account (connection, token, Disconnect), Sync (what proji reads), Jira changes (what is
allowed on this site) and Files. Settings opens on Account, or on the tab of the setting it was opened for. What is typed stays when
another tab shows. A yes is only for what shows: another tab closes the Disconnect panel and the form of the changes with its review,
and no other tab can show while Disconnect runs. While something is allowed, that form is behind "Change what's allowed" and starts with
what is allowed now (`RealView.allowedProject`, `allowedActions`: only to fill the form). Nothing drops the answer to "Allow changes" or "Turn off changes" while Settings is open.
If that call fails, the file can still have changed, so the screen forgets what it showed and looks again. A look waits for a change
that is still being saved, also when Settings was closed and opened again (`real-state.ts`).

- **Reads** (`read.rs`): files only. No request, no command, no token. Shows the site, the email, the account name of the saved
  issues, which token source applies (`JIRA_API_TOKEN`, `token_command`, `credentials.json`, none), the projects, the start field, the
  period and the paths. In a test run (`JIRA_API_BASE`) nothing can be saved or removed, as in onboarding.
- **Change** (projects, start date field, period): `checkSettings` builds the new settings and runs them through `config::parse`
  (the same strict reader as the file), asks Jira with the token of the saved settings (`check::run`: account, each project, the start
  field by ID), refuses a token of another account than the saved issues, and says what will change and whether the next sync is a full
  one. It writes nothing. `saveSettings` writes only `config.toml` (`onboarding::save::write_config_only`: one temporary file, one
  rename, read back), after checking that `config.toml` is still the file that was reviewed. The file is written again from the
  settings: **comments and layout are not kept** (the reader refuses unknown keys, so nothing else is lost; `token_command` and every
  other setting are kept). The screen says so before saving. No backup is made. A double press saves once (the review is taken).
- **Period**: replaces the fixed 90 days everywhere: the JQL (`jql::cutoff`), the margin, the kind of sync (the saved scope
  `sync_state.full_projects` holds the period as `closed_issue_days=N`, nothing for the default, so no migration and old files read as 90),
  the removal rules (`jql::removal_age`), the timeline notice. Details and boards do not use it. Checked: the words "Closed sprints older
  than 90 days are not included" are only test data in `agile/sprints.rs`. The real text (`agile_view/sprint.rs`) says "Only the newest N
  closed sprints are synced" and names no number of days, so the period does not apply to it.
- **After a save** (`sync/engine/reset.rs`, `Engine::settings_saved`): one engine, one schedule. It counts a **generation**
  (`saved_generation`), reads the settings again, ends the running details request and search, drops the kept client, ends a pause because
  of a 401, and pokes the schedule. A sync that is running keeps the token and settings it started with; its result is saved if it worked
  (the saved scope then differs, so the next sync is full), its failure never pauses the schedule, and one full sync is queued. A changed
  period, project or start field makes the next sync a full one. A failed or partial sync removes nothing. A shorter period or a removed
  project removes saved issues only in a full sync that worked, by the lookup by ID of story 3.3. A full sync deletes the `projects` row of
  a project that left the settings (before: the rows stayed), so the sidebar and the project lists show only the settings' projects; search
  already used only those. The `boards` rows of a removed project follow the 7-day rule of the board list. The review says "at most N saved
  issues" for removed projects (exact upper bound) and never a number for a shorter period (Jira decides). A config that lists no project is
  refused by `config.rs`, so an empty list never reaches a sync.
  **The generation rule**. Every request that uses a token notes the generation from BEFORE it made its client: a sync
  (`Engine::run`, handed to the board step in `boards::Context::generation`), a board step that follows no sync (read at its start), and a
  details, search or change request (`Cancel::at`, read by `Engine::new_cancel`). When the generation has moved on: the **board step**'s gate
  closes (no further request with the old client, also for a board that a person asked for); an answer that comes after is dropped (nothing is
  saved or noted, no ask is forgotten, a 401 or a settings problem pauses nothing and drops no client: `board_halt`, `fail_at`, `account_flow`
  check it under the lock of the state, and `settings_saved` counts first and clears the pause after); a list or board read that ends after the
  save is not saved (the save hook rolls back too); a `Retry-After` still sets the hold (it comes from the server). Then the boards are read
  again soon with the new token: a step after a sync queues one full sync, a step for asked boards runs again at once (`Asks::again`), and the
  asked boards stay asked. A **details or search** request that began before the save ends as `Superseded`, and a client that was being made
  during the save is not kept (`details_client` keeps it only if the generation is the same). Not covered: the check of a change to Jira
  (`writes.rs`, test servers only) still pauses on a late 401. A save that comes between the generation check of `Engine::run` and the start of
  the board step is caught by the step's own comparison (`board_step`); the exact interleavings of a reply that is read just before the cancel
  cannot be forced in a test.
- **Token** (`token.rs`): the token is passed to `checkToken` once; TSX clears its field at once, also on failure and when the view closes.
  Rust checks `/myself` at the saved site with the saved email, and the account must be the saved issues' account. It is held as a
  `Secret` (`hold.rs`) until `saveToken` (which needs the yes to "plain text"), `forgetSettings` or a session close. The save
  writes `credentials.json` only, by `onboarding::save::write_files`, after a new look at both files (changed: nothing is written). With
  `JIRA_API_TOKEN` or `token_command`, or in a test run, the token cannot be replaced. After the save the engine forgets every request
  and client made with the old token (see "After a save"). `credentials.json` must have ONE hard link, at the check and at the save: that is the rule
  of `credentials::check_file`, stricter than onboarding's replace (`onboarding::save::check_target`: a regular file of this user, any number
  of links), which is not changed. A second name would keep the old token after the replace.
- **Disconnect** (`disconnect.rs`, `unsent.rs`, `remove.rs`): refused before anything is touched for no yes, a yes for other warnings, a
  test run, unreadable settings, `token_command` or `JIRA_API_TOKEN` (the app would connect again by itself), a sync in another copy, or a
  change that is being sent. **Unsent work only warns.** `changes-<site>.sqlite` (story 8.1, `store/outbox.rs`) holds the comment drafts and
  the changes to Jira of every account of the site. `unsent_work` (`unsent.rs`, the one place) reads it through `store::outbox::peek`
  without changing it (no creation, migration, recovery, pruning or WAL setup; links, owner, application ID and version are checked first;
  a draft is only tested for being empty) and makes the sentences: how many drafts with text, open changes and unclear ones (all accounts),
  that the work stays on this Mac in that file (the path), that proji does not show it while disconnected, and that it shows again for the
  same site and account. A file that cannot be read, is not safe or is newer gives "proji cannot tell whether there is unsent work" and the
  file stays. The plan carries `warnings` and a `fingerprint` of them; the panel shows them above the buttons, as text with an icon; the
  `disconnect` call sends the fingerprint back as the yes. If the warnings differ (before the stop, or again under the locks), nothing is
  removed and the answer carries the new plan.
  **Two locks, never waited for, never removed.** The sync lock `<db>.lock` and the write lock `changes-<site>.sqlite.lock`. Order: the sync
  lock, then the write lock (the sync worker takes the write lock for its checks of unclear changes in the same order; a change that is sent
  holds only the write lock; every taker uses `try_lock`, so there is no wait and no deadlock). `refusal` runs before the engine stops and
  probes both: `own_sync` (the engine's `holds_sync_lock()`) says that this app's own sync may hold the first, so it is not reported as
  another copy. A held write lock refuses with words before anything is stopped. `run` takes both and keeps them to the end, and looks at
  the warnings once more under them. A lock is only taken for a file that exists: no changes file means no changes file and no lock file is
  made. The lock files are never deleted: a lock belongs to the open file, and a deleted file that is held lets a second process lock a new
  file with the same name, so two processes would both "hold the lock".
  Then `Session.disconnect` stops the schedule and every request and waits. It removes, in this order and by name, relative to the open
  folders, never through a link: `credentials.json`, `config.toml`, `<db>-wal`, `<db>-shm`, `<db>`. Only regular files with one link that
  this user owns. A failure stops the run and says what is removed and what is left; running it again removes the rest. Never removed: the
  two lock files, the changes file and its `-wal` and `-shm`, other sites' databases, any other file, folders, your environment, your
  command, NSH `Storage` (it holds only view choices, no site data), the token at Atlassian (the screen links to where it is revoked). After
  it the session is closed and the app shows onboarding in the same window.
  What a crash or a failed step leaves: after the token file only, the settings have no token (onboarding asks for one); after `config.toml`,
  the app is "not set up" (the same site later finds its issues and its unsent work again, the account check protects them); after the
  database files, onboarding; always the lock files and the unsent work. The system frees a lock when its process ends.
  **A refusal after the stop.** If `run` refuses after the engine stopped (a race: another copy started a sync, a change began to be sent, the
  warnings changed), this app has no engine. The words say that pressing Disconnect again works (it needs no engine) and that, if the person
  does not disconnect, a restart brings the sync back. Nothing restarts the engine by itself.
  **Leaving Settings** (`src/issues/issues-app.tsx`): every way out asks first when something is not saved: `Cmd+1` to `Cmd+4`, the rail, the
  palette (they all run the view actions), `g i` and `g a` (`goTo`), and a result of the find window (`openFound`). A saved last view that is
  read after Settings opened is ignored (opening Settings counts as the person's own switch), and the relationship actions (`Cmd+[`,
  `Cmd+]`) do nothing while Settings is open.

## Boards and sprints (story 7.1)

This is the Rust half. Planning (7.2) and Sprint (7.3) show this data.
Files: `boards.rs` and `boards/issues.rs` (the client), `store/boards.rs` and `store/boards/{list,data,read}.rs`
(the store), `sync/boards.rs` (the network read of one board, the limits), `sync/engine/boards.rs` (the
step, the locks, the API of the engine), `boards_view.rs` (the words), `library.rs` (the Session).

**Tables** (migration 5, which also adds `issues.status_id` and clears `sync_state.full_projects`, so the next
sync is a FULL one and fills the status IDs; it removes no row). `boards` (name, type, location, wanted, `listed_at`,
`not_listed_since`, availability and its time, last problem and its time, `attempt_at`, `synced_at`, settings, the
estimation field, the ranking field), `board_lists` (the state of each project's list), `board_projects`,
`board_columns` and `board_column_statuses` (in order, with limits; a column with no statuses is kept),
`board_sprints`, `board_members` (one row for each place of an issue in a sprint list or the backlog, FOR EACH BOARD,
in Jira's order), `board_estimates` (an estimate belongs to a board and an issue, with the four states `unknown`,
`none`, `value`, `invalid`; zero is a value), `board_issues` (same columns as `issues`, plus `partial`) and
`board_links`. **Order belongs to a list, never to an issue.**

**Board issues.** An issue on a board that the normal sync does not own is saved in `board_issues`. `is_context`
is not used: it means "only a parent" in the whole code, and a new flag would have needed a change in every query
that reads `issues`. A separate table makes the rule true by construction (the readers are listed in the table of
the story 7.1 report, and none reads it). Rules, each tested (`ext/jira/tests/boards_*.rs`):

- A board save never writes `issues`. An issue that is in `issues` (normal or context) is only a place in a list:
  the issue sync owns its fields. A board list has no start field and may be older, so it never overwrites it.
- A board issue's copy is replaced only by data that is not older (the `updated` time decides; a copy with no time
  never replaces one that has a time, and the newest of the copies on several lists counts). Dates that the list did not send stay unknown (the four-state rule).
- A normal issue NEVER becomes a board issue because of a board sync. Only the cleanup of a FULL sync does it: an
  issue that left the scope, and that no normal issue needs as a parent, is moved to `board_issues` if a saved board
  needs it (the issue is on a list of a board, or is a parent of one: one recursive SQL query, run in the save
  after every other change). Jira's answer "not available" still removes it: its place in each list stays,
  marked `unavailable`, until that board's next sync, and no data is made up for it.
- An issue that is saved in `issues` is not also a board issue: every save drops the copy. So a board issue that
  enters the sync scope becomes a normal issue, and one that becomes a parent becomes a context issue, at once.
- Board issues that no board needs go in a full sync and in a board save, never in a delta (a delta only drops the
  duplicates).
- A parent that a board issue names and nobody saved is saved as a **partial** board issue (key, title, status and
  type from the child's reply), so that the epic on a card (the nearest parent at the epic level) can be found.
- The links of a board issue are in `board_links`, not in `links`, which other views read. A complete list replaces
  the saved one; an entry that cannot be read only adds.
- Blocker markers of OTHER issues use `link_targets` (what the issue's own link said), as for a context issue. A board
  issue's saved copy is not read for them.

**Which boards.** For each configured project, the boards that Jira lists for it (one request for each project and
page; a board that several projects list is saved once). Name, type and location are saved for all of them. Settings,
sprints and issues are read only for **wanted scrum and `simple` boards** (a team-managed project has a `simple` one). The user's choice is saved in the database
(`boards.wanted`, `Session.setBoardWanted`): it survives a restart, and Rust owns it. At most 5 boards are wanted at
once (more is refused with a sentence), so a site with many boards never has them all read. Kanban and other
types are saved as `unsupported` and cannot be wanted. A board that Jira no longer lists (from a COMPLETE list: every
project, every page, no cut) is marked not listed and keeps its data; it is deleted only if no complete list named
it for 7 days (the injected clock) AND it is not wanted. A project that left the settings is the same case. A list
that failed marks and deletes nothing.

**When.** After a successful FULL sync: the list of boards, then the wanted boards that are due. After a delta: only
the wanted boards that are due (a delta with none due sends no board request). A wanted board is due if it was never
tried, or the last try, good or bad, was 5 minutes ago or more. `Session.refreshBoard` asks for one board at once
(no five minute wait, all other rules stay), and `startSync` ("Sync now") is a full sync that also makes every wanted
board due at once. The list is read once for each full sync.

**The step and its locks.** The step runs on the sync worker, after the issue sync committed, holding the same OS
file lock and the same one-runner flag, with the same gate (hold, and a pause for automatic steps), retry policy,
stop signal and clock. A step that follows no sync (`refreshBoard`) starts its own worker through the same lock and
checks the account first (`/myself`); after a sync it uses the sync's client (the account was just checked). The
database checks are the store's own. A request goes out only if the hold is off. A 401, a `Retry-After` and a
settings or account problem set the SAME pause and hold as a sync's (every request obeys them) and end the step.
They touch nothing else of the issue sync: `last_failure`, the failure count and the schedule's times stay. A 403 or
404 for a board only makes that board unavailable (`boards.availability`), with the data kept. Any other error
keeps the old data and records a code (`boards.problem`) and the time. A timeout or lost connection ends the step.
Nothing retries in a tight loop: a try, good or bad, starts the five minutes.
**A delta never waits long.** The step gives way before every request if a person's full sync is queued, or if a sync
has been due for 30 seconds (`YIELD_AFTER`): the board that was being read keeps its old data and is read again later,
and giving way is no failure. So a delta waits for the step at most 30 s plus one request (a request takes at most its
30 s time limit and one retry wait of 30 s). A board step is usually a few requests.

**One board, one transaction.** The configuration, the sprints and every issue list are read first, every page. Only
then are settings, columns, sprints, lists, estimates and issues saved in ONE transaction (`store/boards/data.rs`),
with a hook after each step. A failure at any page or step keeps the old data and its age. A list whose items moved
while it was read (the client's `moved` flag) is read again at most 2 more times, then the board keeps its old data
(`moved`). Lists are read one after another, so an issue can move between two of them: if an issue is in the backlog
and in an open sprint, or in two open sprints, all issue lists are read once more, and if they still contradict the
board keeps its old data (`contradiction`). **Not detected:** an issue that leaves a list that was read and joins one
that was read before it (it is then on no list), a rank change inside a list that was already read, a sprint that is
deleted between the sprint list and its issue list (its 404 makes the board unavailable until the next good read),
and any lag of Jira's index. `reconcileIssues` is not used: it makes a search include the latest copies of named
issues. It does not say which issues a board list holds or in which order, and it needs the IDs of the issues that
are NOT yet in the list.

**Limits.** Wanted boards: 5. Boards saved from one project's list: 500 (more: the rest is not saved and the list
is not complete). Open sprints of one board: 30 (more: the board is not read). Closed sprints: the newest 5 by
completion time; the board says that more exist (`closedMore`) and Rust writes the sentence. Issues on all lists of
one board: 5,000, counted after each list. Re-reads of a moved list: 2; of contradicting lists: 1. A wanted board is read at most every
5 minutes. All are constants in `sync/boards.rs`.

**Requests for one board** (one page for each list): configuration 1, open sprints 1, closed sprints 1, each open
sprint's issues (A + F), each kept closed sprint's issues (C, at most 5) and the backlog 1: `4 + A + F + C`. Each
extra page of a list adds one. The board-wide issue list (`/board/{id}/issue`) is not read: the issues of a scrum
board are in its sprints and its backlog. The list of boards costs one request for each configured project (and page),
after every successful full sync. A step that follows no sync costs one more (`/myself`).

**API for TSX** (`library.rs`; TSX calls `setBoardWanted` and `refreshBoard`, and the screens read through the view
reads, such as `preparePlanning`, not through `listBoards` or `readBoard`):
`listBoards(project)` (the boards of one project with the state of the list and of each board, and a sentence for each),
`setBoardWanted(board, wanted)`, `refreshBoard(board)` (answers at once: `started` or `queued`; the result is saved and
the status and change events follow) and `readBoard(board)` (the raw saved structure in one read transaction: settings,
columns with statuses, sprints with local dates, the ordered lists with each issue's estimate on this board and its
state, the issues and their parents with their source, the links, the age and the sentences). Reads need no network
and no token and run off the engine thread. Every word is written in Rust, with local times. Rows ready to draw are 7.2
and 7.3.

**Revision.** A board save moves the revision only if something that a screen shows changed (a fingerprint of the
board tables before and after, without the times that grow with every try), and the engine sends one change event
after the commit. A project list's own state (403, 404, failed) does not move it: the status event at the end of the
step tells the screen, so a site with no boards never moves the revision.

**A real site must confirm** (only the public spec was read): that the board list returns `location.projectKey`
for team-managed boards; that `GET /board/{id}/sprint` with `state=closed` can be read in full for old boards; that the
two software issue endpoints accept `fields` with a custom field and return `status.id`; what the backlog holds (the
fixture and the contradiction check assume that it holds no issue of an active or future sprint); that
`nextPageToken` lists are stable; which project types and permissions give a 403 or a 404; and whether a board that
nobody can see answers 404.

## Changes to Jira (stories 8.1 to 8.3, Rust half)

A change goes to a local test server, or to a real site only with the permission of
[story 8.6](#changes-on-a-real-site-story-86). No change on a real site has been approved: nobody has made one.

**Layers on a test server** (each is checked again right before a request):

1. `store::name::is_test_name(db_name)` in `Engine::ready` (`sync/engine/writes.rs`): the data file belongs to
   a test server (`JIRA_API_BASE` made its name).
2. `prepared.client.endpoint().local` in `Engine::ready`, the same as the file name says.
3. `WriteClient::for_test_server` (`writes.rs`).
4. Every `WriteClient` method checks again (`writes/apply.rs`).
5. `Client::send_once` takes a test server only at a loopback address, never retries, never follows a redirect.

Drafts of comments, and reading the changes, work for a real site with no request.

### Changes on a real site (story 8.6)

Off by default. The only actions are: change the status (also by moving a Sprint card to another column), change the
assignee, add a comment, add or remove one label, set, move or clear the parent of one issue (story 8.12), and move issues between sprints and the backlog (see "Moves on a real
site"). **Reordering is never sent to a real site.**

**The permission** (`permission.rs`, `permission/file.rs`) is `real-changes.toml` in the config folder: one site, one
account ID, one project (ID and key) and a list of actions. It is read as strictly as the token file (owner, mode, no
link, small, exactly its five keys). Missing or unreadable means no. Only Settings writes it (`settings/real.rs`):
a person chooses one synced project and the actions, reads a review, and says yes to its fingerprint. A key that two
saved projects have cannot be chosen. The fingerprint stops a yes to something else than the review. It cannot prove
that a person pressed the button: the UI is trusted for that. "Turn off"
removes it. Disconnect removes it first.

**The checks** (`sync/engine/real.rs`), for a data file and an endpoint that are not a test server's:

1. With no readable permission a change is refused at once: no client, no request, nothing saved. A move or a rank is
   always refused there.
2. Before anything is saved: the permission names the site of the endpoint and of the data file, the account of the
   saved issues, the project of the saved issue and the action.
3. After "Sending" is saved, right before the request: Jira is asked who is signed in and which project the issue is
   in, the file is read again, the saved project is read again, and all of it must match, with no hold, no pause, no
   stop and no change of the settings. A question with no answer means no.
4. `Engine::real_permit` then makes a `Permit` for one method and one `https` address. What makes one
   in `real/permit.rs` is visible only to `real.rs` and its modules, so no other code can make one, and only unit tests can answer the two questions for Jira.
   `WriteClient::with_permit` holds it, and `Client::send_once` takes a real address only with a permit for exactly
   that request. Sending uses it up. A move's permit also covers the exact text of the body, because its address does not
   name the issues (see "Moves on a real site"). Ranking and kanban moves ask for a test server themselves.
5. `Client::post` (reads by POST) sends only the two search paths.

Checking an unclear change only reads. It needs the same site and account, not the permission, so turning the
permission off never leaves a change that cannot be checked. A local test server ignores the file.

**Left open:** Jira could move an issue to another project between the question and the request. A loopback tunnel in
`JIRA_API_BASE` counts as a test server, as before. Jira sends its usual notifications for a change. The app and its tests
have made no change on a real site that is recorded here. The Rust tests that get a permit are unit tests, and in those no HTTP client resolves any name
(`api/no_names.rs`), so a network that answers every name changes nothing. The tests in `ext/jira/tests/` cannot make a
permit or put a permission in place of the file. Like the app, they could get one only through every check, with a
permission file, a token and Jira's own answers. None of them does. After a change of site or account outside Settings, the file stays and allows nothing. It counts again if the
same site and account come back.

**Screens.** While changes are allowed, the title bar says `Real changes: <KEY>` and each change menu says the site and
the project (`ChangesAvailable.badge` and `note`, from the permission as it was last read or saved). These words
decide nothing: they do not check the account, and they can be old if another process changed the file. But Rust
refuses a change when the permission it reads is not the one it keeps for the screens, keeps the new one, and tells them
to look again (`Found.shown`). A change also keeps the permission it began with: another one at the end refuses it.
**Left open:** Rust does not know when a screen has drawn the new words. If another process changes the permission, and
something else here reads it first (such as the people search of the assignee menu), a change that starts before the
redraw can go out while its menu still names the old project. A comment that waits for its draft to be saved makes this
gap longer. The issue must be in the newly allowed project, and every other check still runs.

### The screens (stories 8.1 to 8.3, TSX half) and the open changes on boards and quick find

`src/changes/`: `session.ts` (the members of the `Session` that the screens use, `ChangesSession`, part of
`SessionLike` and passed on by `library-gate.ts`), `stand-in.ts` (made-up data, held or failed calls, a record of the calls; the check script
`scripts/check-app-opens.py` requires a stand-in for each member and no value import from `jira`), `changes-state.ts` (the one controller: the layer,
the kept target, the single `onChanges` listener, the changes of the shown issue and of every issue), `status-state.ts`, `assignee-state.ts`,
`comment-state.ts` (the draft rules) and the drawing files. Rules and where they are:

- **Which issue.** `target()` of each view (`changeTarget`, `target.ts`) is the issue that `o` acts on: the shown issue while the focus is in the details, else the
  selected one. A screen reads it once, when it opens, and keeps the ID. Not saved (`notSavedText`) or no key: no target.
- **One listener.** Rust keeps one `onChanges` listener for each session, and a stop clears the slot. `createChanges` adds it once (`registered`). The event
  calls `issues.notifyChanges` (the list reads again and every view hears it like a committed change: a view that is not on screen is only marked as old,
  and the find window asks again), `shown.reload()` (relationships) and `details.reread()` (saved details) of each view. TSX applies no open change: every reader
  applies Rust's overlay.
- **Draft.** `readDraft` before any edit (a failed read is a state with "Read the draft again" and never lets the editor save). Edit numbers only grow: loaded number
  plus 1, then +1 for each save, `max(loaded, kept for the issue)` after a post (Rust deletes a posted draft and reads it back as 0, ours keep growing), and a `stale` save moves
  the counter to Rust's number. Saves go out one at a time and in order after 700 ms of no typing, on close, when the view changes, when the window closes and before a
  post. A post waits for the newest text to be saved (also edits made meanwhile); a failed, `stale` or `tooLong` save posts nothing and shows Rust's words.
- **Post.** A second press is ignored. A `needsConfirmation` answer carries Rust's typed `question` (`QuestionKind`: `unchecked`, `repost`, `close`), and TSX asks only that
  question: a yes sets that one flag of that editor object and that post (`attempt`), never kept; the words are never compared. Every other answer has `question: null` and is a
  plain refusal. Only a `done` answer clears the editor, and only if the text was not edited since it was sent. A `queued` answer (story 8.10)
  closes the editor and does NOT clear or save its text: an empty save would be a newer draft, and the queued post would then refuse to send. The
  editor reads the draft from Rust each time it opens, and Rust deletes it after `Done`.
- **Quit and close.** The quit listeners all start at the same moment (nsh-core 0.7.2 `Core::start_quit`), and the engine allows 200 ms for all of them (`quit.rs`
  `QUIT_TIMEOUT`); a window's `cleanup` promise is not awaited and may not run on quit. So ONE quit listener in `issues-app.tsx` saves the draft and then closes the session, each
  step with its own limit (150 ms to save the draft, 40 ms to close), and `issues-state.ts` does the same order in its cleanup (flush, then close). A second listener that closed would race the flush.
- **Real sites.** `changesAvailable()` (read only, `library/changes.rs`, the same name check as layer 1; it decides nothing about sending) says before a call whether changes can be
  made. The menus and the editor show Rust's words and offer nothing; drafts can still be written, and the editor says so before the person types.
- **Boards and quick find (Rust).** `store/boards/view.rs` reads the overlay AFTER the board read (`ViewData::overlay`), and `agile/pending.rs` puts it on the issues: the row or card
  shows the pending status and assignee in words (`In Progress (pending)`), and the assignee filter and its choices use the pending person. An open move or rank has words too
  (`Moving to Sprint 15 (pending)`, `May have moved to Backlog (unclear)`, `New order (pending)`). Since story 8.10 an open move to another place also shows the row or card in its new sprint or the backlog (see "Display").
  Cards draw no labels, but the board's label filter and its choices use the pending ones. The status ID and the status category
  stay the synced ones, so a card never changes lane or group for a pending, unclear or waiting change, and the lanes, limits, totals, points, counts, epic progress and blocked states use synced values.
  Quick find (`finder.rs`) keeps its index per revision with synced values and puts the overlay on the result rows only (`answer_with`), so the order and the matching never depend on a status or assignee. Moves never reach quick find, the Issues view or the timeline.

### The outbox

A SEPARATE SQLite file next to the issue cache: `changes-<site>.sqlite` (the cache is `jira-<site>.sqlite`),
with its own migrations and `user_version` (`store/outbox/schema.rs`). Rebuilding, replacing or migrating the
cache never touches it. It is a `Store`, so it has the same private folder and mode 0600, link and owner
checks, and a foreign or newer file is an error that leaves the file as it is (never deleted or replaced).
Then changes are unavailable, with words, and the issues still read (`Engine::init_changes` ignores the
error at opening; each action says it). Every row has its site (the cache file name) and its account. Reads
take both, so rows of another account are never shown, checked or sent. A row that
`PendingChange::restore` refuses is kept, never sent, and listed as `unreadable` with words.
Tables: `changes`, `drafts`, `used_comments`. Version 4 (story 8.12) lets `changes.field` hold `parent`: like version 2, it makes the
table again and copies every row, with the queue columns (`tests/changes_parent.rs` opens a version 3 file with open and unclear rows). Version 3 (story 8.10) adds `queue_owner`, `queued_at` and `queue_guard` to `changes`, and changes no
row: an old row is never queued. A build that knows only version 2 refuses the file and leaves it as it is. Version 2 (story 8.5) lets `changes.field` hold `labels`: the migration
makes the table again and copies every row (`tests/changes_labels.rs` opens a version 1 file with open and unclear rows). The file holds draft and comment text (it is private to the
user), never a token or an email, and the text never goes to a log, an error, an event or `Debug` output.

**Durability.** `synchronous=FULL` and `fullfsync=ON` (`Store::make_durable`). After an app crash (the Mac
keeps running) every committed row is there. After a power failure the same holds, because a commit returns
only after the data is on disk (`fullfsync` makes macOS flush the drive's cache), and the request is sent only
after the commit of "Sending" returned. A commit that did not return may be lost, and then nothing went out.
The one file the app shares with the cache code is `Store::open_with`; nothing opens the cache as an outbox.

### The queue (story 8.10, `sync/engine/queue.rs`, `queue_send.rs`)

**Today:** status changes (also column moves), assignee changes, label changes, parent changes (story 8.12), and moves between sprints and the backlog
(`queue_move.rs`), and comments (`queue_comment.rs`). An open move shows its issue in its new place at once ("Display"). Every change
is queued: the old direct way (`run_change`) is gone.

- **Adding** uses saved data and the choices that were already loaded. It makes no request and no client. The change is saved as
  `Queued`, and the menu closes. The rules for a second open change are checked in the same transaction (`store/outbox/queue.rs`).
  An assignee change is based on what the person SEES (`store/seen.rs`): the saved value with the open changes on top. "Not known" is
  never "unassigned", and open changes that cannot be read make it not known. If the saved details name someone else, also older ones
  (they stay on screen when their refresh fails), nothing says which one the person looked at: nothing is queued until both agree
  (select the issue and press `Cmd+R`; if only a board has the issue, refresh the board too). The menu tells Rust when it opens (`assigneeMenuOpened`). If another assignee shows at the choice, nothing is queued.
- **Sending:** one thread for each session sends that session's changes, one at a time, in the order of the rows. It takes the write lock
  (and waits for it), recovers, makes the client with every check, reads what Jira shows now (`queue_ask.rs`), and checks the pass.
  Then it claims the change: `Queued` becomes `Saved`, only if the row is still exactly the one that was checked. So a cancel and a claim
  never both win. From there it is `send_saved`, the one way to send of every change that is not a move. It checks the pass once
  more, after the permit and right before the gate.
- **A refusal is final.** It is kept in memory first, with its first reason, and only then saved. If the save fails, only the save is
  tried again (every 5 seconds), with no request. A value, a clock or a pause that becomes right again never brings a change back.
- **Waiting:** before the claim, no connection, a timeout, a rate limit or a hold lets
  the change wait (2, 5, 15, then every 30 seconds), and so does a claim that cannot be saved. Each change has its own next try. Of those that are
  due, the one whose turn came first is sent, and one that was never tried has had its turn since it was queued. So changes that cannot
  go on do not starve the others. If the LAST try of any read gets a 429 with a `Retry-After`, also a short one, the client tells the engine
  (`Client::with_wait_report`), which sets the shared hold: nothing goes out before it ends. The read still fails as before, so a sync
  still backs off and a board still counts the try. This is so for the sync, the boards and the kept client of details and the queue. Only a hold and a failed check of the account make all of
  them wait. One read with its retries can still take up to about 90 seconds, and the thread does one thing at a time. Any other problem makes it `NotSent`. After the claim, nothing is ever tried
  again. Any 401 pauses, also when the result is unclear (an assignment) or Jira also asked to wait. It counts only for the settings that
  its request began with. Each new pause is COUNTED (`Engine::count_pause`), and a change has the number from when it began. So a pause
  also stops what was queued before it if it has ended when the thread looks.
- **The pass** is only in memory, so only the session that queued a change can send it. It has:
  - **the time** (`pending/queue_time.rs`): at most 10 minutes on the steady clock (`clock::steady`, `CLOCK_MONOTONIC`). It runs while the
    Mac sleeps, and nobody can set it. Rust's `Instant` stops during sleep, so it cannot do this: a wall clock that is set back by the time
    asleep would then look right. The wall clock can only end the wait earlier. If it falls more than 2 seconds behind the steady one, it was
    set back, and nothing is sent.
  - **the saved files** (`permission/stamp.rs`): the device, file number and `ctime` of `config.toml`, `credentials.json` and
    `real-changes.toml`. Only these facts are read, never what is in the files. Each save makes a new file. So a permission that is turned
    off and on again with the same choices is another one, also when another process did it or the old changes could not be cancelled.
    Other changes of a file's `ctime` (such as its mode) also stop what was queued.
  - the settings generation, and on a real site the permission and the settings of that moment. `real_permit` checks against these.
- **Owners** (`store/outbox/owner.rs`): each session that queues has a random ID and a lock file, `changes-<site>.sqlite.owner-<id>.lock`.
  It holds the lock before any row names it. Another session settles these rows only after it got that lock. It never makes the file: a
  missing file proves nothing, and the row is left alone (a person can cancel it). `Outbox::recover` never changes `Queued` rows.
- **The end:** adding and the last clean-up use one mutex, and adding checks the stop signal while it holds it. So a change is refused or
  settled. If that cannot be saved, the lock file stays as the proof. If the thread panics, the same clean-up runs, rows that say `Saved` or
  `Sending` are recovered if the write lock is free, and nothing more is queued until proji starts again. A request that is out when the session closes is waited for
  (it has a time limit), but quitting has only 40 ms for the close, so its row can become `Unclear` at the next start.
- **A save that fails after the claim:** nobody waits for the answer, so the thread recovers the row itself and keeps trying. A queued change
  that becomes `NotSent` always has a reason. A person's own cancel has no message to dismiss.
- **A person's checks** try the write lock for up to 30 seconds while this session has queued changes. They cannot
  tell who holds it, so they can also wait for another copy then. With nothing queued here they are refused at once, as before. An
  automatic check never waits. After a queued change, the details are read again only if no other refresh runs, so it never replaces
  the refresh of the issue on screen. The next change does not wait for that read. After several quick changes, some of these reads can be skipped. Then
  old details can stay until the issue is selected, and an assignee change can be refused until then.
- **Quitting:** `Session.quitQuestion` says if something would be lost. It, `stopQueue` and `Engine::stop` use only `queue::Signals`, which
  nothing holds during a save. The queue's own mutex IS held while a change is added, so the UI's thread never takes it.
  `src/changes/quit-state.ts` listens to `quitRequest`. While anything listens, NSH does not quit by itself, so no session or a failed
  check always quits. Before each quit it calls `stopQueue`, because the draft is saved before the session closes. From then on
  `Engine::stopping` is true: the last gate of EVERY change asks it (queued or not), and so
  does the gate of the shared client, before each read and each retry. A request that is already out is never interrupted. A stop also
  ends the reads of the queue, so closing does not wait for them. While proji is ending, what is not sent says so (`gate_words`). The question is above every other screen (`topLayer`). Its layer is
  `exclusive`: the `dialog` keys of a screen below it do nothing. Each request shows the window, also a minimized one. If that throws, proji quits.
- **Closing the window** closes the session too, so it asks the same question, with its own words (`quitQuestion` has both). The window
  does not close by itself (`closeOnPress={false}`): the close button, the Close item and Cmd+W only ask `src/start/close-guard.ts`.
  With no guard (onboarding, the start), with nothing to lose, or if the check or the guard fails, it closes at once. There is one question
  at a time: a quit takes the place of the question about the window, and never the other way around. A new window has a new session and its own guard.
- **Disconnect** says how many changes wait and that it cancels them. A yes has three parts (`disconnect::fingerprint`). After the engine has
  stopped, only the part about what stays must still fit. A third part says WHICH queued changes left the queue other than as
  `NotSent` (a hash of their IDs, `Unsent::went_out`), from the same read as the warnings. So if one is sent after the yes, here or by another
  copy, and whatever Jira answers, a new yes is needed, and the words say that a change may have been sent. A new
  draft or unclear change needs one too.
- **The thread** has its own runtime with a thread of its own, for as long as the session. The client is shared, and its connections must not end
  while another request uses them. It waits on its own channel. Its client and its details reads can wait on the shared `Cancel`, like
  other requests. One signal wakes every waiter there: each one passes the wake on, also one that has used it up (`cancel.rs`).

**Left open:** Jira can change between the last read and the request. A change that is too old is settled when the thread next wakes.
If the app
crashes before it ever queued a change again, an old lock file can stay: it is empty and harmless.

### The order of one change (`sync/engine/writes.rs`)

A queued change comes in at `mark_sending`, after its claim.


check (local, account, site, no hold, valid input, no other open change for it) > write lock > recover
orphans and check again > save `Saved` > `mark_sending`, save `Sending` > gate again > send ONCE > save the
result. A crash after each step leaves: nothing / nothing / rows made final / `Saved` (next start: `NotSent`) /
`Sending` (next start: `Unclear`) / `Sending` (`Unclear`) / `Sending` (`Unclear`) / `Sending` (`Unclear`).
If a save before the request fails, nothing is sent. If the save of the result fails, the file still says
`Sending`: the answer is "not known", and nothing is ever sent again (a part that is not `Saved` cannot be
marked `Sending`). Nothing is ever retried or sent again by itself. Closing the session or quitting during a
send drops the future: the row stays `Sending` and becomes `Unclear` at the next start. A cancel never turns a
started request into "not sent".

**Locks.** One write at a time for all windows and processes: the file lock `changes-<site>.sqlite.lock`
(`sync::lock::try_lock`, `flock`: the system frees it when its process dies, and two sessions of one process
also exclude each other). It is held from "write lock" to "save the result" (a queued change: from before its checks). A `Saved` or `Sending` row exists
only while its writer holds the lock, so whoever gets the lock knows that every such row belongs to a process
that is gone, and `Outbox::recover` (`after_restart`) runs for exactly those rows: when the outbox opens and
before each send. A second process that cannot get the lock answers "Another change is being sent" and sends
nothing. A check or a close takes the same lock for its save.

### Reads and results

- Requests use the same checked account, site, kept client, gate, hold and pause rules as an explicit details
  refresh (`Engine::details_client`, `gated`). A `Retry-After` in a result sets the shared hold (the later end
  wins; the sidebar shows it). A 401 pauses as a sync's 401 does (`WriteResult::status`).
- Status: the allowed changes are read just before choosing, with what Jira shows for the status by ID. The list
  is kept (`LIST_FOR`, 2 minutes) with a number; a choice must match both. A change that needs fields, is not
  available or is unclear is "open in Jira". If the old status cannot be read nothing is sent, and old = new is
  refused.
- Assignee: people are searched for the issue (`assignable/search`, 50 a page, account IDs only, a late answer
  is `stale`). Two people with the same name get a mark from the end of their account IDs. Inactive people
  cannot be chosen. "Assign to me" uses the checked account. The old assignee is read by ID.
- Comments: drafts are saved after each edit with an edit number (an older save never replaces a newer one),
  survive errors, restarts and cache rebuilds. Posting (story 8.10) reads the draft at that moment and QUEUES its
  exact text and edit number, with no request; later edits never change the queued comment. The queue's thread
  then checks that the saved draft is still that one (same edit number and text; if not, nothing is sent and the
  newer draft stays), and reads a COMPLETE list of comment IDs (`queue_comment.rs`). No connection or a rate limit
  lets it wait for the rest of its 10 minutes. Any other failure sends nothing: the change ends as not sent, with
  "Needs your answer". Posting the same draft (same edit number) again then asks the question
  (`needsConfirmation`, `unchecked`); the app never answers it. A yes skips only that read, only for that post
  (`Pass::unchecked`, in memory: a restart never uses it), every other check runs again, and the change can then
  never be proved. The claim saves the comment IDs that were read in the same transaction (`Outbox::claim` with
  a new body: only the IDs may differ). The draft is deleted in the same commit that saves `Done`, only if its edit
  number is the posted one. One comment ID proves one change (`used_comments`). A same-draft repost after an
  unclear one needs the warning accepted. The limit is 30,000 characters.
- After `Done`, the engine refreshes that issue by ID with the safe details code. If that fails the change is
  still `Done`. The details save does not write the status or assignee of the `issues` row: the next sync does
  (a delta every 30 seconds). Until then the pane and rows say "changed in Jira, waiting for the next sync".
- The changes event is sent only when something a screen shows changed: the engine keeps the local IDs of the
  `Done` changes that still wait for a newer read (`overlay::needed_for_display`) in its write state (`State.shown`),
  seeded when the outbox opens, recorded after a `Done` write, and compared after each good sync (`check_due`). A
  row that ended long ago no longer makes every check send one.

### Labels (story 8.5, `sync/engine/writes_labels.rs`)

One change is ONE label, added or removed. The request is `PUT /rest/api/3/issue/{id}` with
`{"update":{"labels":[{"add":".."}]}}` or `remove`. It never holds the issue's list, so it cannot replace another
person's labels. Just before saving, proji reads the issue's labels: if that read fails, or Jira already has what is
asked for, nothing is sent. 204 is done; 400, 401, 403 and 404 are a clear no; everything else is unclear. One open
label change for each issue. A check of an unclear one reads the labels: found as asked is `Done`, with words that
say Jira shows it and that proji cannot tell who changed it; the old presence after 60 seconds is `NotMade`.

A new label may have no spaces or control characters and at most 255 characters (`writes/labels.rs`). A label that is
removed only has to be there, so a label that breaks these rules can still be removed. The picker
(`labelChoices`) reads only saved data: the labels of the saved issues and board issues, with the open changes of
this issue on top. Rust returns the rows in order. With search text, labels to add come before the issue's own
matching labels, so Return does not remove a label that was only partly typed.

**A real site must confirm** (the first two come from Atlassian's pages, not from the API spec): no spaces; 255
characters, counted here as UTF-16 units; that labels differ by case; that 400 means nothing changed; and whether a
label can be changed on every issue type that proji shows.

### Parents (story 8.12, `sync/engine/writes_parent.rs`)

One change sets, moves or clears the parent of ONE issue: `ParentChange` holds the issue and the old and new parent IDs (`None`
is no parent), and the two differ. The request is `PUT /rest/api/3/issue/{id}` with `{"fields":{"parent":{"id":".."}}}`, or
`{"update":{"parent":[{"set":{"none":true}}]}}` to clear it (`writes/apply/parent.rs`); 204 is done; 400, 401, 403 and 404 are a
clear no; everything else is unclear. The permission action is `parent`, with the same request as `labels` (a PUT on the issue).
The choices, the rules, what the spec says and what shows where are in [relationships.md](relationships.md#setting-or-clearing-a-parent-story-812).
Jira's own error text is never shown (as for every write, `writes/outcome.rs`): a refusal says in proji's words that the parent
may be at the wrong level, in another project, or that the site may still use "Epic Link".

### Checks of unclear changes (`sync/engine/writes_check.rs`)

A check is a read by ID (a complete comment list for a comment) that starts after the request ended;
`pending::check_*` decide. When: a person asks (also during a pause, never during a hold); and by itself ONCE for
each run of the app and each change, after a sync that worked, at least 60 seconds after the request ended (the
run is saved before the check, so nothing loops), never during a hold or a pause. A check that proves nothing
leaves it unclear. A person can close an unclear change after a warning (`ClosedUnknown`, never done, never not
sent). Final rows are removed after a week, but never a `Done` row until a newer read is saved, and never a
message that was not dismissed. **Clock:** times are wall clock seconds. If the clock jumps back, a read that
starts at or before the request end proves nothing and the change stays unclear, and a `Done` row keeps showing
its value until a later read (the safe side). A jump forward can end the 60 seconds early, so "not made" may come
too soon; "done" never depends on that wait.

### Display: one function, every reader (`overlay.rs`)

`Overlay` is built from the open changes of the current site and account (`pending::show` for status, assignee,
labels and parents, raw per-issue move entries for 8.4). Each open label change adds or removes its one label on top of the
synced list. The engine sets it on
the issue `Store` (`Store::set_overlay`), so each reader calls it without a new parameter. A pending or unclear
status keeps the SYNCED category when it leads to `done`: the issue is not hidden and no issue it blocks looks
unblocked before Jira confirms. The blocked markers are always worked out from synced values. Rejected, not made
and not sent changes show the synced value and keep their message until dismissed. Rows and the pane say
"Pending" or "Unclear" in words (`ViewRow.warning` and `name`, the `Status` and `Assignee` properties).
Move entries carry the board, the places and the part times; the board view (`agile::pending::apply`, with the
board's sprint names and this board's `synced_at` from the same snapshot) turns them into words. A `Done` move
shows until a read of THIS board that started after the part's request ended is saved; a failed or partial read
never moves `synced_at`, and another board's read writes another row, so neither can end the words.

**Moves in their new place (story 8.10, `agile::pending::relocate`).** After the words, each issue whose move
shows (an unclear one first, then the newest open one, then a `Done` one that still shows; never a new order only)
leaves every list of this board and goes to the END of its new sprint or the backlog, in `Assembled`. So Planning
and the Sprint board, which both read `Assembled`, show it there. A target that the board does not show as a sprint
moves nothing. After `Rejected`, `NotSent`, `NotMade` or a close the issue is back in its synced place, and after
`Done` it stays until a newer read of this board. `Assembled::synced_members` and `synced_backlog` keep what Jira
last said: Planning's counts, totals and points and the Sprint board's header and column numbers (a second build
of the synced members, `SprintBoard::take_totals`) use them, and say "Totals are from the last sync" when the
issues differ. `planning_move` builds every order on the synced lists too. Epic progress counts every group once,
so a move changes nothing there. A done issue with an open move stays visible when completed work is hidden
(`hide.rs`). When the selected row's ID is gone because its group changed, the selection goes to the same issue in
its new group (`agile_view::planning::pick`).

| Reader | Uses the pending value? | How |
| --- | --- | --- |
| List and tree rows, status groups, filters, choices, counts, sidebar (`views::load::load`) | name, assignee, labels and parent (the tree, the epic column and filter) yes; category only if not `done` | `Overlay::apply_loaded` |
| Blocked, blocking and unknown markers | no, synced values only | computed before the overlay |
| Timeline (`timeline_view::build::read`) | as the list | `apply_loaded` |
| `readIssues` (`store::read::snapshot`) | as the list | `apply_rows` |
| Relationships (`relations::view`) | status as the list, for every end that is a saved issue; the parents and children stay synced (read in SQL), with a "Pending parent" note | `apply_known`, `parent_note` |
| Details pane (`Engine::read_details`) | status, assignee and labels properties, with words, and the status and assignee marks | `apply_detail_labels` before the view is built, then `apply_details` |
| Quick find, remote search | status and assignee on the result rows only; moves never | `answer_with` (quick find) |
| Board readers (`store/boards`) | status and assignee words plus the assignee filter, the label filter, move words (`move_note`), an open move's issue in its new group, an open status change's card in the lane of its new status (story 8.10, `lane_status_id`), and an open parent change's new parent on the card (story 8.12; epic progress stays synced); never an order, count, total, point or blocked change | `ViewData::overlay`, `Overlay::apply_board`, then `agile::pending::apply` |

A sync never changes an open change. Per issue, the start of the read that made the stored values is
`issues.fetched_at` (the sync start), so no migration of the issue cache was needed. `fresh_from` makes an older read
never bring the old value back. Syncs run one at a time, so a later sync is never older than the stored one.

### Older done work (story 7.9)

Only the epic progress uses it. The issues are never in `issues`, so no other view, count, search or removal rule sees them.

- **The read** (`sync/older.rs`, `sync/engine/older.rs`) is a part of the board step, after a FULL sync only, for the wanted boards that
  were read before. It comes after the list of boards and BEFORE the boards: a board that hangs can use up the time until the next sync is
  due. So a new epic can have the note until the next full sync. The board that was tried the longest ago comes first (in
  memory; after a start, the one whose last good read is the oldest). If the list of boards cannot be read because Jira cannot be reached, this
  read is skipped. If this read is the slow one, the boards are read after the next delta. It follows all the rules of that step (gate, hold, pause, stop, settings generation, and giving way
  to a sync). It never changes the result of the issue sync or the state of a board.
- **The search:** `project in (...) AND parent in (...) AND statusCategory = Done AND statusCategoryChangedDate < "-Nm"`, with the fields
  `parent`, `issuetype` and `status`. First the parents are the epics. Then they are the issues right below them: the saved ones and the ones
  that were just found. An epic that Jira does not show is left out (nothing below it counts). On 2026-12-01 (GET only, SCRUM), Jira
  answered 200 with the other issues when one ID did not exist. An ID that exists but is hidden was not checked. Each request names at most 100 parents, so there is none for each epic or issue. The real cost on a large
  site is not measured, and no company-managed project was checked.
- **All or nothing:** every page must work, and each issue must be below a parent that was asked for. Then one transaction replaces
  the whole set of the board (`store/boards/older.rs`). Any failure keeps the old set.
- **When a set is complete:** the search takes one day more than the issue sync leaves out. Each set keeps every parent that was asked
  about (and which are epics), the start of the sync that it followed and that sync's scope (projects and days). `below.rs` takes
  a set as complete for an epic only if it covers the epic, the scope is the same, the last sync started 0 to 1 day after that start (so a
  clock that was set back does not count), and every issue right below the epic was asked about or was made after that start. Otherwise the progress
  says so. **What it cannot see,** until the next read that works (normally at most 30 minutes): an issue that moves after the read and then
  gets too old for the issue sync, and an older done issue that moves. On a site with no type levels, work
  more than two levels below the top issue is not read, and no note says so.
- **The walk looks issues up by their parent** (`CROSS JOIN` fixes the order in SQLite). Without it, 3,000 older issues took seconds for
  each read of Planning. A test checks the query plan.
- **A newer copy wins:** an issue that is also in `issues` has the parent and the status of that copy. If it is there only as a parent, it still counts. So a reopened issue is right after the next
  delta. One that was deleted or moved goes at the next complete read.

### Moving and ranking issues (story 8.4, Rust half)

**With a local test server**, under the same five layers. A real site has more rules, at the end of this section. The rules are pure functions in
`pending/moves.rs` (`request_kind`, `plan_steps`, `check_before_send`, `check_unclear`, `issue_results`), a
place is `pending/place.rs` (`backlog` or `sprint-<digits>`), the words are `pending/move_words.rs`, the flow is
`sync/engine/moves.rs`, its reads `moves_read.rs`, its check `moves_check.rs`, and TSX gets
`moves_view.rs`. One move is at most 1,000 issues (`MAX_MOVE_ISSUES`), in groups of at most 50.

**Queued, then one request per group, one lock for the whole send** (story 8.10). `move_issues` checks the input
and queues the move (`queue_begin`, `queue_add`): it makes no request, and the answer is `queued`. The rules for a
second open move are checked when it is saved: a move is refused if one of its issues has an open move, and a move
next to an issue (an anchor) is refused while ANY move of the same board is open, because its order is not settled.
The queue's thread then sends it (`queue_move.rs`): the write lock, `Outbox::recover`, `ready`, the fresh reads and
`check_before_send` (no connection or a rate limit lets it wait; anything else makes it `NotSent` with the reason),
the pass, the claim (`Queued` becomes `Saved`), then steps 6 to 10 below with the pass checked again before each
request. A save that failed is settled at once under the same lock, as a restart would. Then the lock is released.
The order of the send, and what a crash right after each step leaves in the outbox (`S` = `Saved`, `G` = `Sending`, `D` = `Done`, `N` = `NotSent`, `U` = `Unclear`; after a
restart `Saved` becomes `NotSent` and `Sending` becomes `Unclear`):

| # | Step | A crash right after leaves |
| --- | --- | --- |
| 1 | check the input, then `Engine::ready` (a test server or a permission, the account, no hold) | nothing |
| 2 | take the write lock (`change-<site>.sqlite.lock`, held to the last save) | nothing |
| 3 | `Outbox::recover`, no other open change for these issues, no hold | rows made final |
| 4 | fresh reads (account, board, open sprints, one COMPLETE list per place), then `check_before_send` | nothing |
| 5 | the claim: every issue `Queued` becomes `Saved` | `S S S` > `N N N` |
| 6 | for each group: `gate_groups`, then the hold and the stop signal | this group and every later one `Saved`: `S S S` > `N N N` for the first group, `D S S` > `D N N` for the second |
| 7 | save the group's parts, and only those, as `Sending` | `G S S` > `U N N` for the first group; `D G S` > `D U N` for the second |
| 8 | on a real site, every check again and the permit; then gate again | same as 7 |
| 9 | send ONE request for the group | same as 7 |
| 10 | save each issue's result, before the next group is marked | `D S S` > `D N N`; for the second group `D D S` > `D D N`; a save that fails leaves the file saying `Sending` (`G S S` > `U N N`, or `D G S` > `D U N` for the second group) |

**Moves on a real site (story 8.9).** They need the action `move` in the permission. It is off by default, and an
older build reads a file with that word as no permission.

- **What can go out:** at most 50 issues (one request), each to another place, with no order and no rank field.
  `route_of` refuses the rest before any client is made. The request is `POST /rest/agile/1.0/sprint/{id}/issue` or
  `POST /rest/agile/1.0/backlog/{board}/issue`.
- **Right before the request** (`real/place.rs`): fresh, complete lists of the backlog and of every open sprint of the
  board. Each issue is in the place that the person saw, and only there, and the list names the allowed project for it.
  The target is the backlog or one of these sprints. Then the account, the project of the first issue, the permission
  file, the settings, the hold and the stop signal, as for other changes. No request is for each issue. proji does not
  check which project a board is for or which board made a sprint: Jira decides that.
- **After the request:** no answer is enough for `Done`. Issues that can have moved are saved as `Unclear`
  (`to_confirm`). Then `confirm_move` reads the lists of the new and old places, at most 5 times, 2 seconds apart.
  An issue is `Done` only if it is in the new list and not in the old one, in reads that started in a later second
  than the request ended. The rest stays unclear, for the normal check. The write lock is NOT held during these reads
  (story 8.10): they run on a task of their own, and other changes go on. Each proof is saved on the freshest row,
  under the write lock, only for parts that are still unclear (`Engine::settle_fresh`, shared with a person's check),
  so a check or a close in the meantime is never undone. Each new `Done` asks the board to read again. These reads are
  not counted by the question before quitting: if they stop, the issues stay unclear, which is true.
  No new look starts after the settings change, and a 401 of the old token then pauses nothing.
- **Never "not made":** neither these reads nor a later check says that a move on a real site was not made. Jira may have
  moved the issue, and someone may have moved it back. A person can close the change.
- **The words follow the results** (`Outbox::save_checked`): when every issue is done, the old "not confirmed" words go. When
  only some are done, the words say if the rest is not known or did not move (`part_words`). This also counts for the check on a test server.
- **Tests:** in unit tests, `Client::with_script` answers after the permit check. It does not exist in a normal build.
- **Why** (one issue of a team-managed project, 2026-12-01, #100): Jira answered 204 for the sprint and
  **200** for the backlog, and its reads showed the first move only at the third look.

A group after one that is not completely `Done` is held (`gate_groups`): it is saved `NotSent` and never sent,
because its anchor would not be certain. A `Retry-After` sets the shared hold and a 401 pauses (`write_result_
effects`), and the later groups are then not sent. Nothing is retried, sent twice or sent by itself: a
`Sending` row becomes `Unclear` at the next start and only a READ (the check below) can settle it. A
check runs that SAME recovery first, under the SAME write lock, before it looks at the row: with the lock
held no live process sends, so a leftover `Sending` row belongs to a process that is gone. It only changes
rows, never sends, and a check whose lock is taken refuses with the "busy" words instead of calling a change
that may still be going out "not known" (that would hide a change that is about to land).

A saved move that cannot be read (field `move`) may hold ANY issue, because the row names only its first
issue: it stops every new move, with words, before any read or request. A status, assignee or comment row that
cannot be read keeps its own rule: it stops only the issue that it names.

**Which request** (`pending::moves::request_kind`): to a sprint when an issue comes from another place,
`move_to_sprint` (204 only); to the backlog, `move_to_backlog_board` (the board endpoint, the only backlog one
that takes a rank); a new order only, `rank_issues`. `move_to_backlog` and `move_to_board` are not used. Every
request uses issue IDs. `plan_steps` chains the groups with `rank_plan`: the first goes next to the anchor, each
later group after the LAST issue of the group before it, and an anchor is never an issue that moves (a move whose
anchor is one of its issues is refused as input).

**Before sending**, from reads taken now and not from the cache: the account of the token (twice, or once
when `Engine::ready` reuses its kept check from the last five minutes: `ready` checks it, then
`read_before_move` reads it again), the board and its ranking field (1), the open sprints the board shows
(1 or more), and one complete list for each place an issue comes from, plus the target's list when an anchor
is given (1 or more pages each). The minimum for a move from one sprint to another with no anchor is 5 reads
(4 when the kept account check is reused: 1 `/myself`, the configuration, the open sprints, the old list) and
then one move request for each group. A list that is not complete (a page failed, a list kept moving across
pages) or an issue that is not where the person saw it stops the move with the words to refresh the board.
**Subtasks** are not special-cased: the specs say nothing that stops one from moving by itself, so Jira
answers and its answer is that issue's result.

**An unclear move** (`moves_check.rs`) is checked by reading only, under the same rules as the other changes
(a person at any time; by itself once for each run of the app, at least 60 s after the LATEST end of its unclear
parts, after a good sync, never during a hold or a pause), with reads that START after the request ended and
complete lists of the target and the old places. In the target and not in the old place is `Done`; in the old
place and not in the target is `NotMade`, only after the same 60 s; anything else (both, neither, a list that is
missing) stays `Unclear`. A change of ORDER only is proved only by a complete list that shows exactly the
wanted order next to the anchor: the place proves nothing and the answer is never `NotMade`, because other
people change orders. A place move with an anchor is done by its place, and the message says the order was not
checked. Closing an unclear move needs the same warning (`close_all_unclear`). A `Done` part still waits for a board
read that started after the check (`pending::move_still_showing`), so a check ends the guard only once the
board has read again; a `NotMade` or a close ends it at once. A move never goes through
`check_change`'s part-0 path or `apply_verdict`: `check_change` hands a move to `check_move` before it.

**After a move with a `Done` issue**, the board is asked to be read again with the existing
`Engine::refresh_board`; the move does not wait for it and a failure changes nothing. What a later job can use
to know whether a board read is newer than a move: the move stores its board and, for each issue, its old and
new place (`MoveChange.board`, `from_place`, `to_place`) and each part stores its request end
(`Part.request_ended`, seconds); a board read stores `boards.data.started_at` (a UTC stamp taken BEFORE its
reads). No migration was needed, and nothing else stores the start of a board read. Nothing drops an open move
today.

**Column moves** (`Engine::column_moves`): for one issue and a column's status IDs it returns the entries of
`allowed_status_changes` whose new status is in that column, with the same list number; `changeStatus` then
sends the chosen one, with the same checks. It is a read only.

The outbox format gained one field for a move (`board` in `store/outbox/codec.rs`). A move row saved without
it is not restored, and is kept and never sent; the app never wrote one, so no migration was added.

**What boards show for an open move (Rust half).** Planning rows (`BoardRow.move_note`) and
Sprint cards (`BoardCard.move_note`) carry the words, and the screen reader names hold the same string. The wire
adds one call for TSX logic: `planningMove` (a sync `Session` member, from memory, in
`agile_view/planning_move.rs`) takes the prepared number, the revision, the selected row IDs and what to do
(`up`, `down`, `first`, `last`, or a target `place`) and returns either an `IssueMoveRequest` for `moveIssues`
or ready words that say why not. It uses the full synced order of the group, INCLUDING rows that filters or
closed groups hide; every chosen row must still be VISIBLE, or the whole move is refused and nothing is sent
for the rest. Several issues move as one block in their synced order; hidden issues stay where they are. For
`up` and `down` the anchor is always a visible issue outside the block; `first` and `last` use the full order,
so their anchor can be hidden; a place move carries no anchor (it lands at the end of the target group). While
ANY move of an issue on the board is still open (saved, sending, unclear, or done and still waiting, per
`Assembled::move_waiting` from the same overlay entries as the words), a rank that would build on its order
is refused, and so is a place move of a waiting issue. The refusal NAMES what ends it: an `Unclear` or
`Partial` part is never ended by a sync, so the words say to check or close that change (in the issue's
changes, the open-changes list, or the move result's own actions); a `Saved`, `Sending` or `Done` part says
to wait for the next sync, and unclear words win when both kinds block. `Assembled::move_waiting` covers
every issue the overlay names for the board, not only the saved ones: a move of a member that Jira says is
not available still makes its group's order unknown. Each
Planning group carries its exact `place` (`backlog` or `sprint-<ID>`) for `from_places` and `to_place` (every
Planning group is active, future or backlog, so every group can be a target and none is closed), and each
Sprint lane carries its `status_ids` for `columnMoves`; for a column move TSX sends the issue with the lane's
`status_ids` to `columnMoves` and runs the chosen entry with `changeStatus` and the same list number.
A `Done` move row is pruned like a `Done` status change (after a week, once `needed_for_display` is false for its
board), and a terminal message lives until dismissed; nothing else drops an open move.

**The screens:** Planning has its selection, keys, "Move to…" menu, send path (one request at a
time, the summary as words, the boards read again), move results with check/close/dismiss by local ID, and the
thrown-error banner; Sprint has "Move to column…" (column, then Rust's list, then the choice, sent with
`changeStatus`); the `boards-moves` end-to-end scenario ranks a row and moves a card on the mock. Dragging
is not built.

**The TSX half of a move's lock and result (story 8.4).** A move result and a thrown error
belong to the board the move was built for: they show only on that board and are kept when the person switches
away and back. A new answer replaces the board's results that are not unclear. An unclear result stays until the
person dismisses it, or until a later `done` move and a fresh read show that its change is settled (`move-result.ts`).
An answer that comes after the status, assignee or column menu closed is always said in a toast (story 8.11) that stays
until it is dismissed, unless the change was taken; for an unclear one, the words also say that the list of open changes
has it (`answeredLate`). One press sends at most one request. After
an answer, moves stay locked until a prepared read that STARTED after the answer arrives; a read that started
BEFORE the send is dropped or ignored for the lock even if it ends after the answer, because it was prepared
from the old order (`readStarts`/`rereadFrom` in `planning-state.ts`). A failed read keeps the old rows, says
why in `readError` and offers "Refresh this board"; a later change event, that refresh or a return to the view
asks again, and only a good, newer read unlocks. While a move is locked or being sent, every move action is
disabled, so the keyboard, the mouse and the palette agree. The result's check, close and dismiss are actions
(`plan.resultCheck`, `plan.resultClose`, `plan.resultDismiss`, no keys) that act on its local change ID through
`changes.check`, `changes.close` and `changes.dismiss`, from any of its issues and from the open-changes list;
closing still asks Rust's warning first. A column menu with no open session says so, and a choice pressed while
another is being sent says that a change is being sent.

## Reference code in ghit

Paths are relative to `../ghit/crates/ghit-core/src`. The reviewed commit is
`18578e8`.

| Source | Use |
| --- | --- |
| `jira/{auth,search,query,detail,meta}.rs` | Copy and adapt, with tests |
| `model/adf.rs` | Copy and adapt the Jira rich-text converter, with tests |
| `jira/sync.rs`, `store.rs` | Reference only. Write new code |
| `../../../scripts/e2e/mock_jira.py` and its fixtures | Adapt for sync tests |

Copied tests define the behavior to keep. Change a copied test only for an
intended difference, and say why in the PR.

Do not copy these behaviors:

- Dropping parents in other projects, or saving links to them only as text
- Using the number in an issue key as its identity
- One global project key
- GitHub repository setup and PR sync
- No removal of deleted or moved issues
- Requests without timeouts or retries
- A 500-row cap with no way to get the remaining rows

## Planning and Sprint (stories 7.2 and 7.3)

`agile/assemble.rs` turns one board read (`store/boards/view.rs`, one SQLite read transaction) into the plain input of the rules in `agile/*.rs`: a saved normal issue wins over a context issue, which wins over a board-only issue; an issue that Jira says is not available is no issue (its places stay as "not available" rows); the blocked markers use `blockers.rs` with every copy and both link tables; the read writes nothing. `agile/filters.rs` is the filter (epic, label, assignee) and its choices, over the same matching code as the list. `agile_view/` prepares Planning or Sprint in `blocking` (`prepare`), keeps one answer per view in memory, and answers `planningItem`, `sprintCard`, the steps, the facts and the choices from it with sync calls. The read to TSX holds IDs, not rows. TSX state is in `src/boards/` (one board choice, one state for each view); the window has one session and one sync schedule. A `simple` (team-managed) board works like a Scrum board: no code checks the board type, only the saved board state. The text for a board with no sprints is Rust's (problem code `no_sprints`).

## NSH risks to test first

| Risk | What must work |
| --- | --- |
| Background updates | **Works in story 1.2's functional tests:** the channel pattern in [nsh.md](nsh.md#sending-background-updates-to-the-ui), without moving the user's scroll position, selection, focus or typed text. Not done yet: speed tests, the 10-minute run, and real trackpad momentum |
| List performance | A 5,000-issue tree and grouped list feel fast, using the targets in [vision.md](vision.md) as guidance |
| Timeline | Issue names stay in place while dates scroll sideways. Rows stay lined up, and it meets agreed targets with 5,000 issues. A failure here means we review only the timeline design. **Built in stories 5.1 to 5.3;** see [The project timeline](#the-project-timeline-stories-51-to-53). Speed is not measured yet |
| List keyboard use | NSH's `Tree` uses letter keys to select rows. These must not conflict with our shortcuts. Selection, collapse, `j`/`k` and left/right tree keys work. The NSH docs we read do not describe them for `List` |
| Shortcuts | Headless tests pass in `probes/packaged` for `g i`, typing, wrong keys, `Space` and `Return` on a focused button, timeout, `Esc`, `Cmd` keys, focus, dialogs (the probe removes its bindings while one is open) and leaving the app. The user reported on 2026-11-29 that story 1.3 is okay. There are no notes for each step. `Dialog` does not block `keymap.bind`. `Cmd+Q`, `Cmd+H` and `Cmd+M` cannot cancel a sequence through a binding |
| Packaged app | SQLite (and the probe's keychain code) worked in the packaged probe of story 1.3, including after a rebuild. The user reported on 2026-11-29 that story 1.3 is okay. There are no notes for each step. The main app does not use the keychain for now |
| `reqwest` in `background` | **Works with the mock server** (story 2.3). `Setup.check()` runs its requests in `background(...)`, and the end-to-end scenarios call it. No results with a real site have been recorded. See [nsh.md](nsh.md#what-we-learned-in-story-23) |

If background updates or list performance fail, review this design before
building features on it.
