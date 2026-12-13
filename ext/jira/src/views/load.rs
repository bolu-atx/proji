//! Reads the saved issues into plain nodes, in one read transaction. Only the columns that a row
//! needs: no description. The blocker links and the link targets are read in the same transaction,
//! with only the columns the blocker rules need, and turned into the markers of each node.

use crate::blockers::{IssueInput, LinkInput, is_blocker_type};
use crate::store::{Store, StoreError};
use crate::views::blocks::{self, Block, CLEAR};

/// One saved issue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    /// Jira's issue ID.
    pub id: String,
    /// The key.
    pub key: String,
    /// The project ID.
    pub project_id: Option<String>,
    /// The title.
    pub summary: String,
    /// The status name.
    pub status_name: Option<String>,
    /// The status category key.
    pub status_category: Option<String>,
    /// The parent's issue ID, also if the parent is not available.
    pub parent_id: Option<String>,
    /// True if Jira said that the parent is not available. It wins over a saved copy.
    pub parent_unavailable: bool,
    /// The labels.
    pub labels: Vec<String>,
    /// The assignee's account ID.
    pub assignee_id: Option<String>,
    /// The reporter's account ID.
    pub reporter_id: Option<String>,
    /// The reporter's display name.
    pub reporter_name: Option<String>,
    /// UTC `YYYY-MM-DDTHH:MM:SSZ`.
    pub created: Option<String>,
    /// UTC `YYYY-MM-DDTHH:MM:SSZ`.
    pub updated: Option<String>,
    /// `YYYY-MM-DD`.
    pub due: Option<String>,
    /// The start day, `YYYY-MM-DD`, if one is saved (story 5.1: the timeline).
    pub start: Option<String>,
    /// Jira's hierarchy level of the issue type: 1 is an epic. `None` if Jira sent none.
    pub type_level: Option<i64>,
    /// True if saved only as a parent.
    pub is_context: bool,
    /// The key of the issue's project.
    pub project_key: Option<String>,
    /// The assignee's display name.
    pub assignee_name: Option<String>,
    /// The priority ID.
    pub priority_id: Option<String>,
    /// The priority name.
    pub priority_name: Option<String>,
    /// The place of the priority in the site's order (0 is first), if proji knows that order.
    pub priority_pos: Option<usize>,
    /// The fix versions. `None` means unknown (never synced or unreadable), which is not the same
    /// as `Some(vec![])`, no version.
    pub versions: Option<Vec<VersionRef>>,
    /// The fields that are not known (bits of `issue::unknown`). Not known is never "none".
    pub unknown: u8,
    /// Words for a change to Jira that shows on this issue: `Pending: ...`, `Unclear: ...`, or the
    /// message of a change that did not work (`overlay.rs`). `None` for most issues.
    pub pending: Option<String>,
    /// The pull request summary (story 6.11). `Absent`: none saved, no marker.
    pub pulls: crate::pull_summary::PullField,
}

/// A fix version of an issue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionRef {
    /// The version ID. It is unique, also across projects.
    pub id: String,
    /// The name. Two projects can use the same name.
    pub name: Option<String>,
}

/// A saved project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    /// The project ID.
    pub id: String,
    /// The key.
    pub key: String,
    /// The name.
    pub name: Option<String>,
}

/// Everything one read returns.
#[derive(Debug, Clone, Default)]
pub struct Loaded {
    /// The revision.
    pub revision: i64,
    /// The account of the saved data. My Issues needs it, and not the network.
    pub account_id: Option<String>,
    /// When the last good sync started.
    pub last_started_at: Option<String>,
    /// The saved projects, by key.
    pub projects: Vec<Project>,
    /// The issues, in no useful order. Layouts sort them with `rank`.
    pub nodes: Vec<Node>,
    /// The blocked, blocking and unknown markers of each node, in the order of `nodes`. Empty
    /// means no marker for anyone.
    pub blocks: Vec<Block>,
}

impl Loaded {
    /// The markers of the node at `at`.
    pub fn block(&self, at: usize) -> &Block {
        self.blocks.get(at).unwrap_or(&CLEAR)
    }
}

const ISSUES: &str = "
SELECT i.id, i.key, i.project_id, i.summary, i.status_name, i.status_category, i.parent_id,
       EXISTS (SELECT 1 FROM parent_unavailable p WHERE p.parent_id = i.parent_id),
       i.labels, i.assignee_account_id, i.created, i.updated, i.due_date, i.is_context,
       i.project_key, i.assignee_name, i.priority_id, i.priority_name, pr.position, i.fix_versions,
       i.start_date, i.type_level, i.unknown_fields, i.reporter_account_id, i.reporter_name,
       i.pr_state, i.pr_count, i.pr_open
FROM issues i LEFT JOIN priorities pr ON pr.id = i.priority_id";

/// The fix versions as saved: a JSON array of `{"id","name"}`. NULL or text that cannot be read is
/// unknown, never "no version".
fn parse_versions(text: Option<String>) -> Option<Vec<VersionRef>> {
    let value: serde_json::Value = serde_json::from_str(&text?).ok()?;
    let mut versions = Vec::new();
    for item in value.as_array()? {
        versions.push(VersionRef {
            id: item.get("id")?.as_str()?.to_owned(),
            name: item.get("name").and_then(|n| n.as_str()).map(str::to_owned),
        });
    }
    Some(versions)
}

/// Reads the state, the projects and the issues.
pub fn load(store: &Store) -> Result<Loaded, StoreError> {
    let raw = store.read(read_in)?;
    let mut loaded = finish(raw);
    if let Some(overlay) = store.overlay() {
        overlay.apply_loaded(&mut loaded);
    }
    Ok(loaded)
}

/// What one read transaction returns, before the markers are worked out. The timeline reads it in its own
/// transaction and calls [`finish`] after the transaction ends.
#[derive(Debug, Clone)]
pub struct Raw {
    /// The revision.
    pub revision: i64,
    /// The account of the saved data.
    pub account_id: Option<String>,
    /// When the last good sync started.
    pub last_started_at: Option<String>,
    /// The saved projects, by key.
    pub projects: Vec<Project>,
    /// The issues.
    pub nodes: Vec<Node>,
    /// The blocker links (only four columns).
    pub links: Vec<LinkInput>,
    /// What links say about issues that are not saved.
    pub targets: Vec<IssueInput>,
}

/// Works out the markers: pure work, after the read transaction has ended. One index for the whole read.
pub fn finish(raw: Raw) -> Loaded {
    let blocks = blocks::compute(&raw.nodes, &raw.links, raw.targets);
    Loaded {
        revision: raw.revision,
        account_id: raw.account_id,
        last_started_at: raw.last_started_at,
        projects: raw.projects,
        nodes: raw.nodes,
        blocks,
    }
}

/// Only reads, inside a transaction that the caller opened, so that it can read more in the same snapshot.
pub fn read_in(tx: &rusqlite::Transaction<'_>) -> Result<Raw, StoreError> {
    let (revision, account_id, last_started_at) = tx.query_row(
        "SELECT revision, account_id, last_started_at FROM sync_state WHERE id = 1",
        [],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )?;
    let projects = tx
        .prepare_cached("SELECT id, key, name FROM projects ORDER BY key")?
        .query_map([], |row| {
            Ok(Project {
                id: row.get(0)?,
                key: row.get(1)?,
                name: row.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let nodes = tx
        .prepare_cached(ISSUES)?
        .query_map([], |row| {
            let labels: String = row.get(8)?;
            Ok(Node {
                id: row.get(0)?,
                key: row.get(1)?,
                project_id: row.get(2)?,
                summary: row.get::<_, Option<String>>(3)?.unwrap_or_default(),
                status_name: row.get(4)?,
                status_category: row.get(5)?,
                parent_id: row.get(6)?,
                parent_unavailable: row.get(7)?,
                labels: serde_json::from_str(&labels).unwrap_or_default(),
                assignee_id: row.get(9)?,
                created: row.get(10)?,
                updated: row.get(11)?,
                due: row.get(12)?,
                is_context: row.get::<_, i64>(13)? == 1,
                project_key: row.get(14)?,
                assignee_name: row.get(15)?,
                priority_id: row.get(16)?,
                priority_name: row.get(17)?,
                priority_pos: row
                    .get::<_, Option<i64>>(18)?
                    .and_then(|p| usize::try_from(p).ok()),
                versions: parse_versions(row.get(19)?),
                start: row.get(20)?,
                type_level: row.get(21)?,
                unknown: row.get(22)?,
                reporter_id: row.get(23)?,
                reporter_name: row.get(24)?,
                pending: None,
                pulls: crate::pull_summary::from_columns(
                    row.get::<_, Option<String>>(25)?.as_deref(),
                    row.get(26)?,
                    row.get(27)?,
                ),
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    // Only the blocker links (the rule is `blockers::is_blocker_type`), and only four columns.
    let links = tx
        .prepare_cached("SELECT id, type_name, source_id, target_id FROM links")?
        .query_map([], |row| {
            Ok(LinkInput {
                id: row.get(0)?,
                type_name: row.get(1)?,
                source: row.get(2)?,
                target: row.get(3)?,
            })
        })?
        .filter(|link| {
            link.as_ref()
                .map_or(true, |link| is_blocker_type(&link.type_name))
        })
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let targets = if links.is_empty() {
        Vec::new()
    } else {
        tx.prepare_cached("SELECT id, key, status_category FROM link_targets")?
            .query_map([], |row| {
                Ok(IssueInput {
                    id: row.get(0)?,
                    key: row.get(1)?,
                    status_category: row.get(2)?,
                    start: None,
                    due: None,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?
    };
    Ok(Raw {
        revision,
        account_id,
        last_started_at,
        projects,
        nodes,
        links,
        targets,
    })
}

/// The order of issues: oldest first, then by ID (numbers by value). Gives each node its place
/// in that order, so that sorting a list of children is a sort of small numbers.
pub fn ranks(nodes: &[Node]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..nodes.len()).collect();
    order.sort_by(|&a, &b| {
        let (x, y) = (&nodes[a], &nodes[b]);
        // An issue with no creation date goes last.
        x.created
            .is_none()
            .cmp(&y.created.is_none())
            .then_with(|| x.created.cmp(&y.created))
            .then_with(|| id_order(&x.id, &y.id))
    });
    let mut rank = vec![0; nodes.len()];
    for (place, &index) in order.iter().enumerate() {
        rank[index] = place;
    }
    rank
}

/// Jira IDs are numbers: `9` comes before `10`. Other text compares as text.
pub(crate) fn id_order(a: &str, b: &str) -> std::cmp::Ordering {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    if digits(a) && digits(b) {
        a.len().cmp(&b.len()).then_with(|| a.cmp(b))
    } else {
        a.cmp(b)
    }
}
