//! The schema of the outbox file: its own migrations and its own `user_version`, counted from 1.
//! Never edit an existing migration. A migration runs in its own transaction (see
//! `store/schema.rs`, which does the work for the outbox too). The issue cache has other
//! migrations and never touches this file.

/// The outbox migrations. Migration `n` (counting from 1) takes the file from version `n - 1` to `n`.
pub const MIGRATIONS: &[&str] = &[MIGRATION_1, MIGRATION_2, MIGRATION_3, MIGRATION_4];

/// The newest outbox version this code knows.
pub const LATEST: i64 = MIGRATIONS.len() as i64;

// `application_id` is the same as the issue cache's (`store/schema.rs`): `Store` checks it on every open and
// before each migration. The file NAME tells the two apart. A file of one kind under the other's name fails to
// migrate or is "newer", and is not changed.
//
// Rows are in scope for ONE site and ONE account (`site` is the name of the issue-cache file, a
// hash of the site; `account` is the Jira account ID). A reader never shows or sends a row of
// another account.
// - `changes.kind` and `changes.parts` are JSON that `outbox::codec` writes and
//   `PendingChange::restore` checks. A row that does not restore is kept and never sent.
// - `changes.shown` holds only display names (status or person), never an email or a token.
// - Times are seconds since 1970 from the wall clock. `auto_boot` is the run of the app that last
//   checked the change by itself. `draft_edit` is the edit number of the draft that a comment
//   change posts.
// - `drafts.edit_no` grows with every edit. A save with a lower number never replaces a higher one.
// - `used_comments` says which comment IDs already proved a posted comment: one comment proves one
//   change.
const MIGRATION_1: &str = "
PRAGMA application_id = 1886547818;

CREATE TABLE changes (
    local_id TEXT PRIMARY KEY,
    site TEXT NOT NULL,
    account TEXT NOT NULL,
    issue_id TEXT NOT NULL,
    field TEXT NOT NULL CHECK (field IN ('status', 'assignee', 'comment', 'move')),
    kind TEXT NOT NULL,
    parts TEXT NOT NULL,
    shown TEXT NOT NULL DEFAULT '{}',
    message_title TEXT,
    message_todo TEXT,
    message_screen TEXT,
    message_dismissed INTEGER NOT NULL DEFAULT 0 CHECK (message_dismissed IN (0, 1)),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    finished_at INTEGER,
    auto_boot TEXT,
    last_check_at INTEGER,
    draft_edit INTEGER
) STRICT;
CREATE INDEX changes_scope ON changes (site, account, issue_id);

CREATE TABLE drafts (
    site TEXT NOT NULL,
    account TEXT NOT NULL,
    issue_id TEXT NOT NULL,
    body TEXT NOT NULL,
    edit_no INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (site, account, issue_id)
) STRICT;

CREATE TABLE used_comments (
    site TEXT NOT NULL,
    account TEXT NOT NULL,
    comment_id TEXT NOT NULL,
    change_id TEXT NOT NULL,
    used_at INTEGER NOT NULL,
    PRIMARY KEY (site, account, comment_id)
) STRICT;
";

// Version 2 (story 8.5) lets the `field` column hold `labels`. SQLite cannot change a CHECK, so the
// table is made again and every row is copied. No row is changed, and the other tables stay.
const MIGRATION_2: &str = "
CREATE TABLE changes_new (
    local_id TEXT PRIMARY KEY,
    site TEXT NOT NULL,
    account TEXT NOT NULL,
    issue_id TEXT NOT NULL,
    field TEXT NOT NULL CHECK (field IN ('status', 'assignee', 'comment', 'move', 'labels')),
    kind TEXT NOT NULL,
    parts TEXT NOT NULL,
    shown TEXT NOT NULL DEFAULT '{}',
    message_title TEXT,
    message_todo TEXT,
    message_screen TEXT,
    message_dismissed INTEGER NOT NULL DEFAULT 0 CHECK (message_dismissed IN (0, 1)),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    finished_at INTEGER,
    auto_boot TEXT,
    last_check_at INTEGER,
    draft_edit INTEGER
) STRICT;
INSERT INTO changes_new (local_id, site, account, issue_id, field, kind, parts, shown, message_title,
    message_todo, message_screen, message_dismissed, created_at, updated_at, finished_at, auto_boot,
    last_check_at, draft_edit)
SELECT local_id, site, account, issue_id, field, kind, parts, shown, message_title,
    message_todo, message_screen, message_dismissed, created_at, updated_at, finished_at, auto_boot,
    last_check_at, draft_edit
FROM changes ORDER BY rowid;
DROP TABLE changes;
ALTER TABLE changes_new RENAME TO changes;
CREATE INDEX changes_scope ON changes (site, account, issue_id);
";

// Version 3 (story 8.10) adds what a queued change needs. No row is changed: an older row has none
// of these, so it is never queued and never claimed. An older build does not know the state
// `queued`, so it must not open this file: the new version number stops it.
// - `queue_owner` is the random ID of the open session that queued the change (`outbox/owner.rs`).
// - `queued_at` is when it was queued: whole milliseconds since 1970 from the wall clock, so that
//   the time that the Mac sleeps counts too.
// - `queue_guard` says which saved settings, token file and permission file it was queued under
//   (file identities only, never what is in them). It must still be the same when it is sent.
const MIGRATION_3: &str = "
ALTER TABLE changes ADD COLUMN queue_owner TEXT;
ALTER TABLE changes ADD COLUMN queued_at INTEGER;
ALTER TABLE changes ADD COLUMN queue_guard TEXT;
CREATE INDEX changes_queue ON changes (queue_owner) WHERE queue_owner IS NOT NULL;
";

// Version 4 (story 8.12) lets the `field` column hold `parent`. As in version 2, SQLite cannot change a
// CHECK, so the table is made again with the columns of version 3, and every row is copied as it is. No
// row is changed, and the other tables stay. A build that knows only version 3 refuses the file.
const MIGRATION_4: &str = "
CREATE TABLE changes_new (
    local_id TEXT PRIMARY KEY,
    site TEXT NOT NULL,
    account TEXT NOT NULL,
    issue_id TEXT NOT NULL,
    field TEXT NOT NULL
        CHECK (field IN ('status', 'assignee', 'comment', 'move', 'labels', 'parent')),
    kind TEXT NOT NULL,
    parts TEXT NOT NULL,
    shown TEXT NOT NULL DEFAULT '{}',
    message_title TEXT,
    message_todo TEXT,
    message_screen TEXT,
    message_dismissed INTEGER NOT NULL DEFAULT 0 CHECK (message_dismissed IN (0, 1)),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    finished_at INTEGER,
    auto_boot TEXT,
    last_check_at INTEGER,
    draft_edit INTEGER,
    queue_owner TEXT,
    queued_at INTEGER,
    queue_guard TEXT
) STRICT;
INSERT INTO changes_new (local_id, site, account, issue_id, field, kind, parts, shown, message_title,
    message_todo, message_screen, message_dismissed, created_at, updated_at, finished_at, auto_boot,
    last_check_at, draft_edit, queue_owner, queued_at, queue_guard)
SELECT local_id, site, account, issue_id, field, kind, parts, shown, message_title,
    message_todo, message_screen, message_dismissed, created_at, updated_at, finished_at, auto_boot,
    last_check_at, draft_edit, queue_owner, queued_at, queue_guard
FROM changes ORDER BY rowid;
DROP TABLE changes;
ALTER TABLE changes_new RENAME TO changes;
CREATE INDEX changes_scope ON changes (site, account, issue_id);
CREATE INDEX changes_queue ON changes (queue_owner) WHERE queue_owner IS NOT NULL;
";
