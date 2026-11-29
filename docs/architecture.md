# Architecture

**Works today:** TSX calls a synchronous Rust function. In `probes/list` (story
1.2), a Rust thread saves to SQLite and updates the UI. Everything else here is
the target design. The last section lists what is still not tested.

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
missing or stale.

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
- Planned tables: `projects`, `issues`, `details` (including comments),
  `links`, `versions` and `sync_state`.
- SQLite is a cache of Jira. It can be rebuilt. Do not store anything there
  that exists nowhere else.

## Sync rules

| Trigger | Action |
| --- | --- |
| Launch | Show the cache. Then run a delta sync, or a full sync if there is no previous sync |
| Every 30 seconds | Delta sync with a 3-minute overlap. The interval is configurable |
| Every 30 minutes | Full sync |
| `Cmd+R` | Full sync, plus the open issue and versions |

By default, sync covers open issues and issues closed in the last 90 days.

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
   `Cmd+R`, obey `Retry-After`.
7. The cache stays readable during a sync and after an error.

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

## Credentials

Read the token in this order: `JIRA_API_TOKEN`, `token_command`, then the
macOS keychain through Rust's `keyring` crate. Run `token_command` without a
shell. NSH `Storage` is plaintext, so never use it for tokens. Redact tokens in
errors and debug output.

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

## NSH risks to test first

| Risk | What must work |
| --- | --- |
| Background updates | **Works in story 1.2's functional tests:** the channel pattern in [nsh.md](nsh.md#sending-background-updates-to-the-ui), without moving the user's scroll position, selection, focus or typed text. Not done yet: speed tests, the 10-minute run, and real trackpad momentum |
| List performance | A 5,000-issue tree and grouped list feel fast, using the targets in [vision.md](vision.md) as guidance |
| Timeline | Issue names stay in place while dates scroll sideways. Rows stay lined up, and it meets agreed targets with 5,000 issues. A failure here means we review only the timeline design |
| List keyboard use | NSH's `Tree` uses letter keys to select rows. These must not conflict with our shortcuts. Selection, collapse, `j`/`k` and left/right tree keys work. The NSH docs we read do not describe them for `List` |
| Shortcuts | Headless tests pass in `probes/packaged` for `g i`, typing, wrong keys, `Space` and `Return` on a focused button, timeout, `Esc`, `Cmd` keys, focus, dialogs (the probe removes its bindings while one is open) and leaving the app. The user reported on 2026-11-29 that story 1.3 is okay. There are no notes for each step. `Dialog` does not block `keymap.bind`. `Cmd+Q`, `Cmd+H` and `Cmd+M` cannot cancel a sequence through a binding |
| Packaged app | SQLite and the keychain work in the packaged app, including after a rebuild. The user reported on 2026-11-29 that story 1.3 is okay. There are no notes for each step, such as whether macOS showed keychain prompts |

If background updates or list performance fail, review this design before
building features on it.
