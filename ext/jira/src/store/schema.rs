//! The schema and its migrations. The version is SQLite's `user_version`.
//!
//! Each migration runs in its own transaction, together with the new `user_version`. A migration
//! that fails changes nothing, and the version stays where it was. A database with a newer version
//! than this code knows is never touched (see `store.rs`).

use rusqlite::{Connection, TransactionBehavior};

use crate::store::StoreError;

/// Marks the file as proji's. A file with another ID, or none, and any content is not ours.
/// `0x70726F6A` is "proj". It is also set inside migration 1.
pub const APPLICATION_ID: i64 = 0x7072_6F6A;

/// The migrations. Migration `n` (counting from 1) takes the database from version `n - 1` to `n`.
pub const MIGRATIONS: &[&str] = &[
    MIGRATION_1,
    MIGRATION_2,
    MIGRATION_3,
    MIGRATION_4,
    MIGRATION_5,
    MIGRATION_6,
    MIGRATION_7,
    MIGRATION_8,
    MIGRATION_9,
    MIGRATION_10,
];

/// The newest version this code knows.
pub const LATEST: i64 = MIGRATIONS.len() as i64;

const MIGRATION_1: &str = "
PRAGMA application_id = 1886547818;

-- One row. `revision` grows with every committed sync. `account_id` is the account whose data the
-- file holds. `start_field` is the start date field the saved start dates come from.
CREATE TABLE sync_state (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    revision INTEGER NOT NULL,
    account_id TEXT,
    account_name TEXT,
    start_field TEXT,
    last_started_at TEXT,
    last_finished_at TEXT,
    issue_count INTEGER,
    context_count INTEGER,
    project_count INTEGER,
    unreadable_links INTEGER NOT NULL DEFAULT 0,
    incomplete_link_lists INTEGER NOT NULL DEFAULT 0
) STRICT;
INSERT INTO sync_state (id, revision) VALUES (1, 0);

-- The projects of the config file, as Jira described them in the last sync.
CREATE TABLE projects (
    id TEXT PRIMARY KEY,
    key TEXT NOT NULL,
    name TEXT,
    last_synced_at TEXT NOT NULL
) STRICT;

-- Jira's issue ID is the key. The issue key is data: a move changes it.
-- `parent_id` is the parent as Jira last said, also if the parent is not available.
-- `start_field` is the field `start_date` came from. Dates are plain days, `YYYY-MM-DD`.
CREATE TABLE issues (
    id TEXT PRIMARY KEY,
    key TEXT NOT NULL,
    project_id TEXT,
    project_key TEXT,
    summary TEXT,
    status_name TEXT,
    status_category TEXT,
    type_id TEXT,
    type_name TEXT,
    type_level INTEGER,
    type_subtask INTEGER,
    parent_id TEXT,
    labels TEXT NOT NULL DEFAULT '[]',
    assignee_account_id TEXT,
    assignee_name TEXT,
    created TEXT,
    updated TEXT,
    due_date TEXT,
    start_date TEXT,
    start_field TEXT,
    is_context INTEGER NOT NULL DEFAULT 0 CHECK (is_context IN (0, 1)),
    fetched_at TEXT NOT NULL
) STRICT;
CREATE INDEX issues_created ON issues (created, id);
CREATE INDEX issues_project ON issues (project_id, created, id);
CREATE INDEX issues_key ON issues (key);
CREATE INDEX issues_parent ON issues (parent_id) WHERE parent_id IS NOT NULL;
CREATE INDEX issues_assignee ON issues (assignee_account_id) WHERE assignee_account_id IS NOT NULL;
CREATE INDEX issues_start_field ON issues (start_field) WHERE start_field IS NOT NULL;
CREATE INDEX issues_context ON issues (id) WHERE is_context = 1;

-- Parents that Jira said are not available. The child keeps its `parent_id`.
CREATE TABLE parent_unavailable (
    parent_id TEXT PRIMARY KEY,
    checked_at TEXT NOT NULL
) STRICT;

-- Each link once, by Jira's link ID, with its real source and target.
CREATE TABLE links (
    id TEXT PRIMARY KEY,
    type_id TEXT,
    type_name TEXT NOT NULL,
    inward TEXT NOT NULL,
    outward TEXT NOT NULL,
    source_id TEXT NOT NULL,
    target_id TEXT NOT NULL
) STRICT;
CREATE INDEX links_source ON links (source_id);
CREATE INDEX links_target ON links (target_id);

-- What a link says about the issue at its other end, and when. Used only if that issue is not a
-- saved issue.
CREATE TABLE link_targets (
    id TEXT PRIMARY KEY,
    key TEXT,
    summary TEXT,
    status_name TEXT,
    status_category TEXT,
    type_name TEXT,
    fetched_at TEXT NOT NULL
) STRICT;
";

// Story 3.1. `last_full_finished_at` is when the last FULL sync ended (the schedule runs the next
// full sync 30 minutes after it). `full_projects` is the list of project keys, as written in the
// settings, that the last full sync was made for (a JSON array, sorted). A file from version 1 has
// neither, so it needs a full sync. Migration 1 is never edited.
const MIGRATION_2: &str = "
ALTER TABLE sync_state ADD COLUMN last_full_finished_at TEXT;
ALTER TABLE sync_state ADD COLUMN full_projects TEXT;
";

// Story 4.3. `priority_id` and `priority_name` are the issue's priority. `fix_versions` is a JSON
// array of `{"id","name"}`: NULL means unknown (the issue was saved before this version), `[]` means
// the issue has none. `priorities` is the site's priority order from the last full sync that could
// read it: `position` 0 is the first. Rows from version 2 have no values yet, so the migration
// clears the scope of the last full sync (`full_projects`): the next sync is a FULL one and fills
// them. It removes no row.
const MIGRATION_3: &str = "
ALTER TABLE issues ADD COLUMN priority_id TEXT;
ALTER TABLE issues ADD COLUMN priority_name TEXT;
ALTER TABLE issues ADD COLUMN fix_versions TEXT;
CREATE TABLE priorities (
    id TEXT PRIMARY KEY,
    name TEXT,
    position INTEGER NOT NULL
) STRICT;
UPDATE sync_state SET full_projects = NULL;
";

// Story 4.1: the details of an issue and its comments. They are a cache that the details pane fills,
// separate from `issues`: saving them never changes an issue row or the sync revision. The
// description and each comment are the RAW ADF JSON, converted when they are read. A document past
// the size limit is not saved: its kind is `large`. `props` is a JSON object that holds only the
// properties that Jira sent (a missing key is unknown, `null` is known to be empty). `fetched_at` is
// when the fetch started and `issue_updated` the `updated` value of the issue that was fetched.
// Comments are deleted with their details. No email is saved here.
const MIGRATION_4: &str = "
CREATE TABLE details (
    issue_id TEXT PRIMARY KEY,
    key TEXT NOT NULL,
    fetched_at TEXT NOT NULL,
    issue_updated TEXT,
    props TEXT NOT NULL,
    description_kind TEXT NOT NULL CHECK (description_kind IN ('unknown', 'none', 'doc', 'large')),
    description TEXT
) STRICT;

CREATE TABLE comments (
    issue_id TEXT NOT NULL REFERENCES details (issue_id) ON DELETE CASCADE,
    id TEXT NOT NULL,
    position INTEGER NOT NULL,
    author_id TEXT,
    author_name TEXT,
    created TEXT,
    body_kind TEXT NOT NULL CHECK (body_kind IN ('unknown', 'none', 'doc', 'large')),
    body TEXT,
    PRIMARY KEY (issue_id, id)
) STRICT;
CREATE INDEX comments_order ON comments (issue_id, position);
";

// Story 7.1: boards, sprints and their order. Rules (docs/views.md, docs/architecture.md):
// - `issues.status_id` is the status ID (boards map columns to statuses by ID). Rows from version 4
//   have none, so the migration clears the scope of the last full sync (`full_projects`): the next
//   sync is a FULL one and fills them. It removes no row.
// - `board_issues` holds the issues that boards need and the normal sync does not own ("board
//   issues"). No existing reader reads this table, so a board issue is in no list, tree, count,
//   filter, quick find or timeline. Its columns match `issues` so that one SQL text saves both.
//   `partial` is 1 for a parent that was only named by a child (key, title, status and type, no
//   parent of its own). `is_context` is always 0 here.
// - Order belongs to a list: `board_members` has one row for each place of an issue in the list of a
//   sprint (`list_kind` sprint, `sprint_id` set) or of the backlog (`sprint_id` 0), for each board.
//   `unavailable` marks a place whose issue Jira said is not available (no data is made up).
// - `board_estimates` is the estimate of an issue ON ONE BOARD (it depends on the board's field).
//   `state` is `unknown` (not in the reply), `none` (null), `value` or `invalid`. Zero is a value.
// - `boards.availability` and `board_lists.availability` keep the reason a board or a list is not
//   usable, with its time. `synced_at` is when the last GOOD data sync of the board started, and the
//   age of everything the board shows. `problem` is the code of the last failed try that kept old
//   data. Times are UTC `YYYY-MM-DDTHH:MM:SSZ`.
const MIGRATION_5: &str = "
ALTER TABLE issues ADD COLUMN status_id TEXT;
UPDATE sync_state SET full_projects = NULL;

CREATE TABLE boards (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    kind TEXT NOT NULL,
    project_id TEXT,
    project_key TEXT,
    project_name TEXT,
    wanted INTEGER NOT NULL DEFAULT 0 CHECK (wanted IN (0, 1)),
    listed_at TEXT NOT NULL,
    not_listed_since TEXT,
    availability TEXT NOT NULL DEFAULT 'unknown' CHECK (availability IN
        ('unknown', 'ok', 'unsupported', 'not_permitted', 'not_available')),
    availability_at TEXT,
    problem TEXT,
    problem_at TEXT,
    attempt_at TEXT,
    synced_at TEXT,
    constraint_type TEXT,
    estimation_kind TEXT,
    estimation_field_id TEXT,
    estimation_field_name TEXT,
    ranking_field_id INTEGER,
    closed_more INTEGER CHECK (closed_more IN (0, 1))
) STRICT;

CREATE TABLE board_lists (
    project_key TEXT PRIMARY KEY,
    availability TEXT NOT NULL CHECK (availability IN
        ('ok', 'not_permitted', 'not_available', 'failed')),
    at TEXT NOT NULL,
    listed_at TEXT
) STRICT;

CREATE TABLE board_projects (
    board_id INTEGER NOT NULL,
    project_key TEXT NOT NULL,
    PRIMARY KEY (board_id, project_key)
) STRICT;

CREATE TABLE board_columns (
    board_id INTEGER NOT NULL,
    position INTEGER NOT NULL,
    name TEXT NOT NULL,
    min_issues INTEGER,
    max_issues INTEGER,
    PRIMARY KEY (board_id, position)
) STRICT;

CREATE TABLE board_column_statuses (
    board_id INTEGER NOT NULL,
    column_position INTEGER NOT NULL,
    position INTEGER NOT NULL,
    status_id TEXT NOT NULL,
    PRIMARY KEY (board_id, column_position, position)
) STRICT;

CREATE TABLE board_sprints (
    board_id INTEGER NOT NULL,
    sprint_id INTEGER NOT NULL,
    position INTEGER NOT NULL,
    name TEXT NOT NULL,
    state TEXT NOT NULL,
    start_at TEXT,
    end_at TEXT,
    complete_at TEXT,
    origin_board_id INTEGER,
    goal TEXT,
    PRIMARY KEY (board_id, sprint_id)
) STRICT;

CREATE TABLE board_members (
    board_id INTEGER NOT NULL,
    list_kind TEXT NOT NULL CHECK (list_kind IN ('sprint', 'backlog')),
    sprint_id INTEGER NOT NULL DEFAULT 0,
    position INTEGER NOT NULL,
    issue_id TEXT NOT NULL,
    unavailable INTEGER NOT NULL DEFAULT 0 CHECK (unavailable IN (0, 1)),
    PRIMARY KEY (board_id, list_kind, sprint_id, position)
) STRICT;
CREATE INDEX board_members_issue ON board_members (issue_id);

CREATE TABLE board_estimates (
    board_id INTEGER NOT NULL,
    issue_id TEXT NOT NULL,
    state TEXT NOT NULL CHECK (state IN ('unknown', 'none', 'value', 'invalid')),
    value REAL,
    PRIMARY KEY (board_id, issue_id)
) STRICT;

CREATE TABLE board_issues (
    id TEXT PRIMARY KEY,
    key TEXT NOT NULL,
    project_id TEXT,
    project_key TEXT,
    summary TEXT,
    status_name TEXT,
    status_category TEXT,
    type_id TEXT,
    type_name TEXT,
    type_level INTEGER,
    type_subtask INTEGER,
    parent_id TEXT,
    labels TEXT NOT NULL DEFAULT '[]',
    assignee_account_id TEXT,
    assignee_name TEXT,
    created TEXT,
    updated TEXT,
    due_date TEXT,
    start_date TEXT,
    start_field TEXT,
    is_context INTEGER NOT NULL DEFAULT 0 CHECK (is_context = 0),
    fetched_at TEXT NOT NULL,
    priority_id TEXT,
    priority_name TEXT,
    fix_versions TEXT,
    status_id TEXT,
    partial INTEGER NOT NULL DEFAULT 0 CHECK (partial IN (0, 1))
) STRICT;
CREATE INDEX board_issues_parent ON board_issues (parent_id) WHERE parent_id IS NOT NULL;

-- The links of a board issue, as it reports them (not read by any other view).
CREATE TABLE board_links (
    issue_id TEXT NOT NULL,
    link_id TEXT NOT NULL,
    type_id TEXT,
    type_name TEXT NOT NULL,
    inward TEXT NOT NULL,
    outward TEXT NOT NULL,
    outgoing INTEGER NOT NULL CHECK (outgoing IN (0, 1)),
    other_id TEXT NOT NULL,
    other_key TEXT,
    other_summary TEXT,
    other_status_name TEXT,
    other_status_category TEXT,
    PRIMARY KEY (issue_id, link_id)
) STRICT;
";

/// Checks, inside a transaction, that the file is ours or still empty, and that its version is not
/// newer than `known`. Returns the version. Writes nothing.
///
/// - Empty (no application ID, version 0, no tables): a new database. It passes.
/// - Our application ID: it passes if the version is at most `known`.
/// - Anything else is [`StoreError::NotOurs`], and a newer version is [`StoreError::Newer`].
fn check_in(tx: &rusqlite::Transaction<'_>, known: i64) -> Result<i64, StoreError> {
    let app: i64 = tx.pragma_query_value(None, "application_id", |row| row.get(0))?;
    let version: i64 = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
    let tables: i64 = tx.query_row("SELECT count(*) FROM sqlite_master", [], |row| row.get(0))?;
    let empty = app == 0 && version == 0 && tables == 0;
    if !empty && app != APPLICATION_ID {
        return Err(StoreError::NotOurs);
    }
    if version > known {
        return Err(StoreError::Newer {
            found: version,
            supported: known,
        });
    }
    Ok(version)
}

/// Checks the file in one write transaction that is rolled back: nothing is changed. Run it
/// before any change to the file, including the switch to WAL mode.
pub fn verify(conn: &mut Connection, migrations: &[&str]) -> Result<i64, StoreError> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    check_in(&tx, migrations.len() as i64)
}

/// Runs the migrations. `migrations[n]` takes version `n` to `n + 1`. Each runs in its own
/// transaction, and each transaction first repeats the check of [`check_in`], also when there is
/// nothing to migrate, so a file that changed after the first check (replaced, or upgraded by a
/// newer proji) is never migrated. A migration that fails rolls back and returns its error.
/// Earlier ones stay done.
pub fn migrate_with(conn: &mut Connection, migrations: &[&str]) -> Result<(), StoreError> {
    loop {
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let version = check_in(&tx, migrations.len() as i64)?;
        let index = usize::try_from(version).unwrap_or(0);
        let Some(sql) = migrations.get(index) else {
            return Ok(());
        };
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", version + 1)?;
        tx.commit()?;
    }
}

/// Runs the real migrations.
pub fn migrate(conn: &mut Connection) -> Result<(), StoreError> {
    migrate_with(conn, MIGRATIONS)
}

// Story 7.4. `unknown_fields` says which saved values are not known, which is not the same as "none":
// 1 the assignee, 2 the labels, 4 the due date. An older version saved "none" and "not given" the
// same way, so an empty field of an old row is not known. The migration clears the scope of the last
// full sync (`full_projects`): the next sync is a FULL one and reads them again. It removes no row.
// `board_issues` has the column too, so that one SQL text saves both.
const MIGRATION_6: &str = "
ALTER TABLE issues ADD COLUMN unknown_fields INTEGER NOT NULL DEFAULT 0;
ALTER TABLE board_issues ADD COLUMN unknown_fields INTEGER NOT NULL DEFAULT 0;
UPDATE issues SET unknown_fields =
    (assignee_account_id IS NULL AND assignee_name IS NULL)
    + 2 * (labels = '[]')
    + 4 * (due_date IS NULL);
UPDATE board_issues SET unknown_fields =
    (assignee_account_id IS NULL AND assignee_name IS NULL)
    + 2 * (labels = '[]')
    + 4 * (due_date IS NULL);
UPDATE sync_state SET full_projects = NULL;
";

// Story 7.5. The reporter, for grouping the list. No older version saved it, so it is not known for
// every row (bit 8 of `unknown_fields`) until a reply gives it. The next sync is a FULL one.
const MIGRATION_7: &str = "
ALTER TABLE issues ADD COLUMN reporter_account_id TEXT;
ALTER TABLE issues ADD COLUMN reporter_name TEXT;
ALTER TABLE board_issues ADD COLUMN reporter_account_id TEXT;
ALTER TABLE board_issues ADD COLUMN reporter_name TEXT;
UPDATE issues SET unknown_fields = unknown_fields | 8;
UPDATE board_issues SET unknown_fields = unknown_fields | 8;
UPDATE sync_state SET full_projects = NULL;
";

// Story 7.9. The older done issues below the epics of a board, for the epic progress only: no other
// reader uses them, and they are never in `issues`. A complete read replaces all rows of its board.
// `board_older_reads` holds the start of the sync that the read followed and the scope of that sync
// (as in `sync_state.full_projects`). `board_older_parents` holds every parent that the read asked
// about, and says which ones are the epics. With them, `below.rs` knows if the set still meets what
// the issue sync saves.
const MIGRATION_8: &str = "
CREATE TABLE board_older_done (
    board_id INTEGER NOT NULL,
    issue_id TEXT NOT NULL,
    parent_id TEXT NOT NULL,
    type_level INTEGER,
    status_category TEXT,
    PRIMARY KEY (board_id, issue_id)
);
CREATE INDEX board_older_done_parent ON board_older_done (board_id, parent_id);
CREATE TABLE board_older_reads (
    board_id INTEGER PRIMARY KEY,
    synced_at TEXT,
    scope TEXT
);
CREATE TABLE board_older_parents (
    board_id INTEGER NOT NULL,
    issue_id TEXT NOT NULL,
    epic INTEGER NOT NULL CHECK (epic IN (0, 1)),
    PRIMARY KEY (board_id, issue_id)
);
";

// Story 4.6. The GitHub pull requests of an issue, saved with its details and replaced with them.
// `details.pull_requests` says what the read found: `read` (the rows, maybe none) or `unavailable`.
// NULL: details saved before this story, which never read them.
const MIGRATION_9: &str = "
ALTER TABLE details ADD COLUMN pull_requests TEXT CHECK (pull_requests IN ('read', 'unavailable'));
CREATE TABLE pull_requests (
    issue_id TEXT NOT NULL REFERENCES details (issue_id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    number TEXT NOT NULL,
    title TEXT NOT NULL,
    state TEXT NOT NULL,
    url TEXT NOT NULL,
    repository TEXT NOT NULL,
    updated TEXT,
    PRIMARY KEY (issue_id, position)
) STRICT;
";

// Story 6.11. The pull request summary of an issue, from the site's Development field
// (`pull_summary.rs`). `pr_state` NULL: no summary saved (a row from before this version, or a site
// with no such field): no marker. `none`: no pull requests. `unknown`: the value could not be read.
// Otherwise the overall state, with `pr_count` (above 0) and `pr_open` (1 if any is open).
// `pr_updated` (milliseconds since 1970) is set only by a details read (live, not cached): the time of
// that read. NULL: the summary came from the field's cached value (see `store/save/upsert.rs`).
// `sync_state.pull_field` is the field's ID, and `pull_field_checked_at` when the field list was read
// (NULL: never; then `pull_field` NULL means the site has none). The next sync is a FULL one, so that
// every row gets a summary. It removes no row.
const MIGRATION_10: &str = "
ALTER TABLE issues ADD COLUMN pr_state TEXT
    CHECK (pr_state IN ('none', 'unknown', 'open', 'merged', 'declined', 'other'));
ALTER TABLE issues ADD COLUMN pr_count INTEGER;
ALTER TABLE issues ADD COLUMN pr_open INTEGER;
ALTER TABLE issues ADD COLUMN pr_updated INTEGER;
ALTER TABLE board_issues ADD COLUMN pr_state TEXT
    CHECK (pr_state IN ('none', 'unknown', 'open', 'merged', 'declined', 'other'));
ALTER TABLE board_issues ADD COLUMN pr_count INTEGER;
ALTER TABLE board_issues ADD COLUMN pr_open INTEGER;
ALTER TABLE board_issues ADD COLUMN pr_updated INTEGER;
ALTER TABLE sync_state ADD COLUMN pull_field TEXT;
ALTER TABLE sync_state ADD COLUMN pull_field_checked_at TEXT;
UPDATE sync_state SET full_projects = NULL;
";
