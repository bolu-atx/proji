//! Reads one issue's relationships from SQLite, in ONE read transaction. No network, no token.
//!
//! Every query is by key of an index (see the plan tests in `tests/relations.rs`): the issue and its
//! ancestors by primary key, its children by `issues_parent`, its links by `links_source` and
//! `links_target`, and the issue at the other end of a link by primary key (`issues`, then
//! `link_targets`). Nothing scans all the issues. A parent with 500 children is one range of
//! `issues_parent`, plus one range of it for each child to count its own children.
//!
//! A saved issue's own data wins over what a link said ([`Known::saved`]).

use std::collections::HashSet;

use rusqlite::{OptionalExtension, Transaction};

use crate::store::{Store, StoreError};

/// The most parents the path follows. Sync stops at 50 levels, so this is only a safety limit.
pub const MAX_PARENTS: usize = 200;

/// What is known about one issue.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Known {
    /// Jira's issue ID.
    pub id: String,
    /// True if the issue has a row in `issues` (a normal or a context issue). Then the fields below are its own.
    pub saved: bool,
    /// True if it is saved only as a parent of other issues.
    pub context: bool,
    /// The key, if known.
    pub key: Option<String>,
    /// The title, if known.
    pub summary: Option<String>,
    /// The status name, if known.
    pub status_name: Option<String>,
    /// The status category key, if known.
    pub status_category: Option<String>,
    /// When a link said what the fields above hold. Only for an issue that is not saved.
    pub link_fetched_at: Option<String>,
}

/// One parent on the path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parent {
    /// What is known about it.
    pub known: Known,
    /// True if Jira said that this parent is not available. It wins over a saved copy.
    pub unavailable: bool,
}

/// One child, with the count of its own children.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Child {
    /// The child.
    pub known: Known,
    /// When it was created, for the order.
    pub created: Option<String>,
    /// Its own saved children that are not context issues.
    pub below_total: usize,
    /// Those of them that are done.
    pub below_done: usize,
}

/// One link that touches the issue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawLink {
    /// Jira's link ID.
    pub id: String,
    /// The link type name, such as `Blocks`.
    pub type_name: String,
    /// The type's inward text.
    pub inward: String,
    /// The type's outward text.
    pub outward: String,
    /// True if this issue is the source of the link (its outward text applies to this issue).
    pub outgoing: bool,
    /// The issue at the other end.
    pub other: Known,
}

/// Everything one read returns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Raw {
    /// The revision these rows were read at.
    pub revision: i64,
    /// The issue itself.
    pub subject: Known,
    /// The parents, nearest first.
    pub parents: Vec<Parent>,
    /// True if the parents form a loop and the path stopped before it repeated.
    pub looped: bool,
    /// True if the path stopped at [`MAX_PARENTS`].
    pub too_deep: bool,
    /// The saved children, in no useful order.
    pub children: Vec<Child>,
    /// Every link of the issue, once.
    pub links: Vec<RawLink>,
}

const ISSUE: &str =
    "SELECT key, summary, status_name, status_category, is_context, parent_id, created
                     FROM issues WHERE id = ?1";
const TARGET: &str = "SELECT key, summary, status_name, status_category, fetched_at
                      FROM link_targets WHERE id = ?1";

/// The children of one issue, with the counts of their own children. An issue that names itself as its parent is not its own child.
/// (So no child counts itself either: that would need a self-parent child.) Public so a test can read its plan.
pub const CHILDREN_SQL: &str = "
SELECT c.id, c.key, c.summary, c.status_name, c.status_category, c.is_context, c.created,
       (SELECT count(*) FROM issues g WHERE g.parent_id = c.id AND g.is_context = 0),
       (SELECT count(*) FROM issues g WHERE g.parent_id = c.id AND g.is_context = 0
                                        AND g.status_category = 'done')
FROM issues c WHERE c.parent_id = ?1 AND c.id <> ?1";

/// The links of one issue: those it is the source of, then those it is the target of. Each branch
/// uses one index. The other end comes from `issues` or else from `link_targets`, never a mix: a
/// status that a saved issue does not know stays unknown, whatever an older link says. Public for the plan test.
pub fn links_sql() -> String {
    let branch = |own: &str, other: &str, outgoing: u8| {
        format!(
            "SELECT l.id, l.type_name, l.inward, l.outward, {outgoing},
                    l.{other}, o.id IS NOT NULL, COALESCE(o.is_context, 0),
                    CASE WHEN o.id IS NULL THEN t.key ELSE o.key END,
                    CASE WHEN o.id IS NULL THEN t.summary ELSE o.summary END,
                    CASE WHEN o.id IS NULL THEN t.status_name ELSE o.status_name END,
                    CASE WHEN o.id IS NULL THEN t.status_category ELSE o.status_category END,
                    CASE WHEN o.id IS NULL THEN t.fetched_at END
             FROM links l
             LEFT JOIN issues o ON o.id = l.{other}
             LEFT JOIN link_targets t ON t.id = l.{other}
             WHERE l.{own} = ?1"
        )
    };
    format!(
        "{} UNION ALL {}",
        branch("source_id", "target_id", 1),
        branch("target_id", "source_id", 0)
    )
}

fn known_from_target(tx: &Transaction<'_>, id: &str) -> Result<Known, StoreError> {
    let found = tx
        .prepare_cached(TARGET)?
        .query_row([id], |row| {
            Ok(Known {
                id: id.to_owned(),
                saved: false,
                context: false,
                key: row.get(0)?,
                summary: row.get(1)?,
                status_name: row.get(2)?,
                status_category: row.get(3)?,
                link_fetched_at: row.get(4)?,
            })
        })
        .optional()?;
    Ok(found.unwrap_or_else(|| Known {
        id: id.to_owned(),
        ..Known::default()
    }))
}

/// A saved issue, with its parent's ID and creation time.
fn saved_issue(
    tx: &Transaction<'_>,
    id: &str,
) -> Result<Option<(Known, Option<String>)>, StoreError> {
    Ok(tx
        .prepare_cached(ISSUE)?
        .query_row([id], |row| {
            Ok((
                Known {
                    id: id.to_owned(),
                    saved: true,
                    context: row.get::<_, i64>(4)? == 1,
                    key: row.get(0)?,
                    summary: row.get(1)?,
                    status_name: row.get(2)?,
                    status_category: row.get(3)?,
                    link_fetched_at: None,
                },
                row.get::<_, Option<String>>(5)?,
            ))
        })
        .optional()?)
}

/// Reads the relationships of `issue_id` in one read transaction.
pub fn read(store: &Store, issue_id: &str) -> Result<Raw, StoreError> {
    store.read(|tx| {
        let revision: i64 =
            tx.query_row("SELECT revision FROM sync_state WHERE id = 1", [], |row| {
                row.get(0)
            })?;
        let (subject, first_parent) = match saved_issue(tx, issue_id)? {
            Some(found) => found,
            None => (known_from_target(tx, issue_id)?, None),
        };

        // The path up: stops at a loop, at a parent that is not there, and at the safety limit.
        let mut parents = Vec::new();
        let mut seen: HashSet<String> = HashSet::from([issue_id.to_owned()]);
        let (mut looped, mut too_deep) = (false, false);
        let mut next = first_parent;
        while let Some(id) = next {
            if !seen.insert(id.clone()) {
                looped = true;
                break;
            }
            if parents.len() >= MAX_PARENTS {
                too_deep = true;
                break;
            }
            // As in the tree (`views/tree.rs`): the marker wins over a saved copy, and the path ends.
            let unavailable: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM parent_unavailable WHERE parent_id = ?1)",
                [&id],
                |row| row.get(0),
            )?;
            let saved = if unavailable {
                None
            } else {
                saved_issue(tx, &id)?
            };
            next = match saved {
                Some((known, above)) => {
                    parents.push(Parent {
                        known,
                        unavailable: false,
                    });
                    above
                }
                None => {
                    parents.push(Parent {
                        known: known_from_target(tx, &id)?,
                        unavailable,
                    });
                    None
                }
            };
        }

        let children = tx
            .prepare_cached(CHILDREN_SQL)?
            .query_map([issue_id], |row| {
                let id: String = row.get(0)?;
                Ok(Child {
                    known: Known {
                        id,
                        saved: true,
                        context: row.get::<_, i64>(5)? == 1,
                        key: row.get(1)?,
                        summary: row.get(2)?,
                        status_name: row.get(3)?,
                        status_category: row.get(4)?,
                        link_fetched_at: None,
                    },
                    created: row.get(6)?,
                    below_total: usize::try_from(row.get::<_, i64>(7)?).unwrap_or(0),
                    below_done: usize::try_from(row.get::<_, i64>(8)?).unwrap_or(0),
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        let mut ids = HashSet::new();
        let links = tx
            .prepare_cached(&links_sql())?
            .query_map([issue_id], |row| {
                let other_id: String = row.get(5)?;
                Ok(RawLink {
                    id: row.get(0)?,
                    type_name: row.get(1)?,
                    inward: row.get(2)?,
                    outward: row.get(3)?,
                    outgoing: row.get::<_, i64>(4)? == 1,
                    other: Known {
                        id: other_id,
                        saved: row.get(6)?,
                        context: row.get::<_, i64>(7)? == 1,
                        key: row.get(8)?,
                        summary: row.get(9)?,
                        status_name: row.get(10)?,
                        status_category: row.get(11)?,
                        link_fetched_at: row.get(12)?,
                    },
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?
            .into_iter()
            // A link from the issue to itself shows twice in the two branches, and is no relation.
            .filter(|link| link.other.id != issue_id && ids.insert(link.id.clone()))
            .collect();

        Ok(Raw {
            revision,
            subject,
            parents,
            looped,
            too_deep,
            children,
            links,
        })
    })
}
