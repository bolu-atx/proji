//! Quick find for TSX (story 6.1): the saved issues by key or title, ready to draw.
//!
//! The ranking rules are in `find.rs` and nothing here adds one. This file owns three things:
//!
//! - **One index for each revision.** [`Service::index`] reads the saved issues in ONE read
//!   transaction (`views::load::read_in`, the same read as the lists), keeps the NORMAL issues
//!   (never a context issue), and builds a [`crate::find::FindIndex`]. It is shared (`Arc`): every
//!   search of that revision uses it, and a new revision builds a new one. Building is blocking
//!   work: callers run it inside `blocking(...)`. A second caller that comes while a build runs
//!   waits for that build and then uses its index, so a key typed at once never builds twice.
//! - **The rows.** [`read`] searches the index and adds what TSX shows: the project key and every
//!   text (the screen reader name, the cut text, the empty text, the headings and the label of the
//!   "Search Jira" row). TSX adds no wording.
//! - **The saved set.** The index also keeps the IDs of the normal issues. Jira search uses it to say,
//!   by ID and with no SQL, which of its results are saved issues.
//!
//! Nothing here writes to the store and nothing here touches the network.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use nsh_core::prelude::*;

use crate::find::{self, FindIndex, IssueInput, MAX_QUERY_CHARS};
use crate::overlay::Overlay;
use crate::store::{Store, StoreError};
use crate::views::StatusKind;
use crate::views::load;

pub mod reveal;

#[cfg(test)]
#[path = "finder/tests.rs"]
mod tests;

/// How many rows one search shows.
pub const LIMIT: usize = 50;

/// What TSX asks.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct FindQuery {
    /// What the person typed. Only the first 200 characters count.
    pub text: String,
}

/// One found issue, ready to draw.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct FoundRow {
    /// Jira's issue ID.
    pub id: String,
    /// The issue key.
    pub key: String,
    /// The title.
    pub title: String,
    /// The icon.
    pub status_kind: StatusKind,
    /// The status name.
    pub status_name: String,
    /// The key of the project, if known.
    pub project_key: Option<String>,
    /// The parent's key, if any.
    pub parent_key: Option<String>,
    /// The words after the title: the status, the project and the parent, such as
    /// `In Progress · APP · Parent APP-9`.
    pub meta: String,
    /// The name a screen reader says.
    pub name: String,
}

/// The answer to one search.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct FindRead {
    /// The revision of the index that answered. An answer from an older revision never replaces a
    /// newer one.
    pub revision: u32,
    /// The text this answer is for, trimmed and cut.
    pub text: String,
    /// The heading of the rows: the open issues for empty text, else the saved issues.
    pub heading: String,
    /// The best matches, at most [`LIMIT`], in rank order.
    pub rows: Vec<FoundRow>,
    /// How many issues matched, before the limit.
    pub total: u32,
    /// How many matches are not shown, in words, when some are cut.
    pub cut_text: Option<String>,
    /// Why there is nothing to show, if there is nothing.
    pub empty_text: Option<String>,
    /// True if no issue is saved at all.
    pub no_saved: bool,
    /// The label of the row that searches Jira, when there is text to search for.
    pub jira_text: Option<String>,
}

/// The index of one revision, and the facts that go with it.
#[derive(Debug)]
pub struct Built {
    /// The revision it was read at.
    pub revision: i64,
    index: FindIndex,
    /// The IDs of the normal issues.
    ids: HashSet<String>,
    /// The project key of each normal issue, by ID.
    project_of: HashMap<String, String>,
}

impl Built {
    /// Builds the index from one read. Context issues are left out.
    pub fn new(raw: &load::Raw) -> Built {
        let keys: HashMap<&str, &str> = raw
            .nodes
            .iter()
            .map(|node| (node.id.as_str(), node.key.as_str()))
            .collect();
        let mut inputs = Vec::new();
        let mut ids = HashSet::new();
        let mut project_of = HashMap::new();
        for node in raw.nodes.iter().filter(|node| !node.is_context) {
            let parent_key = node
                .parent_id
                .as_deref()
                .and_then(|id| keys.get(id))
                .map(|key| (*key).to_owned());
            ids.insert(node.id.clone());
            if let Some(project) = &node.project_key {
                project_of.insert(node.id.clone(), project.clone());
            }
            inputs.push(IssueInput {
                id: node.id.clone(),
                key: node.key.clone(),
                title: node.summary.clone(),
                status_category: node.status_category.clone(),
                status_name: node.status_name.clone(),
                parent_key,
                updated: node.updated.clone(),
                project_id: node.project_id.clone(),
                is_context: false,
            });
        }
        Built {
            revision: raw.revision,
            index: FindIndex::build(&inputs),
            ids,
            project_of,
        }
    }

    /// True if the ID is a saved normal issue.
    pub fn is_saved(&self, id: &str) -> bool {
        self.ids.contains(id)
    }

    /// The IDs of every normal issue.
    pub fn saved_ids(&self) -> &HashSet<String> {
        &self.ids
    }

    /// How many normal issues the index holds.
    pub fn len(&self) -> usize {
        self.index.len()
    }

    /// True if no normal issue is saved.
    pub fn is_empty(&self) -> bool {
        self.index.is_empty()
    }
}

/// Keeps the index of the newest revision. Cloning shares the same index.
#[derive(Debug, Clone, Default)]
pub struct Service {
    inner: Arc<Inner>,
}

#[derive(Debug, Default)]
struct Inner {
    built: Mutex<Option<Arc<Built>>>,
    /// Held while an index is built, so that two callers never build the same one.
    building: Mutex<()>,
    builds: AtomicUsize,
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The revision now: a small read.
fn revision_now(store: &Store) -> Result<i64, StoreError> {
    store.read(|tx| {
        Ok(
            tx.query_row("SELECT revision FROM sync_state WHERE id = 1", [], |row| {
                row.get(0)
            })?,
        )
    })
}

impl Service {
    /// How many indexes were built. For tests.
    pub fn builds(&self) -> usize {
        self.inner.builds.load(Ordering::SeqCst)
    }

    /// The index of the current revision: the kept one, or a new one. Blocking: SQLite, and the
    /// work of the index. Call it inside `blocking(...)`.
    pub fn index(&self, store: &Store) -> Result<Arc<Built>, StoreError> {
        let kept = |revision: i64| {
            locked(&self.inner.built)
                .as_ref()
                .filter(|built| built.revision == revision)
                .cloned()
        };
        if let Some(built) = kept(revision_now(store)?) {
            return Ok(built);
        }
        let _building = locked(&self.inner.building);
        // The caller before us may have built it.
        if let Some(built) = kept(revision_now(store)?) {
            return Ok(built);
        }
        let raw = store.read(load::read_in)?;
        let built = Arc::new(Built::new(&raw));
        self.inner.builds.fetch_add(1, Ordering::SeqCst);
        *locked(&self.inner.built) = Some(built.clone());
        Ok(built)
    }

    /// Forgets the index (the session closed).
    pub fn clear(&self) {
        locked(&self.inner.built).take();
    }
}

/// The words after a title: the status, then the project and the parent when there are any.
pub fn meta(status_name: &str, project_key: Option<&str>, parent_key: Option<&str>) -> String {
    let mut parts = vec![status_name.to_owned()];
    parts.extend(project_key.map(str::to_owned));
    parts.extend(parent_key.map(|parent| format!("Parent {parent}")));
    parts.join(" · ")
}

/// The text that the search uses: trimmed, and cut to [`MAX_QUERY_CHARS`].
fn clean(text: &str) -> String {
    text.trim().chars().take(MAX_QUERY_CHARS).collect()
}

/// The words about the matches that are not shown.
fn cut_words(shown: usize, total: usize) -> String {
    format!(
        "{}. {} not shown.",
        find::cut_text(shown, total),
        total - shown
    )
}

/// The label of the row that searches Jira.
pub fn jira_row_text(text: &str) -> String {
    format!("Search Jira for \"{text}\"")
}

/// Searches the index and makes the answer. Pure: no store, no clock.
pub fn answer(built: &Built, text: &str) -> FindRead {
    answer_with(built, text, None)
}

/// Puts the open changes on the ROWS of an answer, in words (`In Progress (pending)`). The kept index is
/// never changed, and the order and the matching come from it, so they never depend on a status or an
/// assignee that a person changed and Jira has not confirmed.
fn show_changes(rows: &mut [FoundRow], overlay: &Overlay) {
    for row in rows {
        let Some(over) = overlay.status.get(&row.id) else {
            continue;
        };
        let Some(name) = &over.name else {
            continue;
        };
        let words = format!("{name} ({})", over.label);
        row.name = row.name.replacen(
            &format!("Status: {}.", row.status_name),
            &format!("Status: {words}."),
            1,
        );
        row.meta = meta(
            &words,
            row.project_key.as_deref(),
            row.parent_key.as_deref(),
        );
        row.status_name = words;
    }
}

/// [`answer`], with the open changes of the current site and account on the rows.
pub fn answer_with(built: &Built, text: &str, overlay: Option<&Overlay>) -> FindRead {
    let text = clean(text);
    let found = built.index.search(&text, LIMIT);
    let rows: Vec<FoundRow> = found
        .results
        .iter()
        .map(|one| {
            let project_key = built.project_of.get(&one.id).cloned();
            let mut name = one.name.clone();
            if let Some(project) = &project_key {
                name.push_str(&format!(" Project: {project}."));
            }
            FoundRow {
                meta: meta(
                    &one.status_name,
                    project_key.as_deref(),
                    one.parent_key.as_deref(),
                ),
                id: one.id.clone(),
                key: one.key.clone(),
                title: one.title.clone(),
                status_kind: one.status_kind,
                status_name: one.status_name.clone(),
                project_key,
                parent_key: one.parent_key.clone(),
                name,
            }
        })
        .collect();
    let mut rows = rows;
    if let Some(overlay) = overlay {
        show_changes(&mut rows, overlay);
    }
    let no_saved = built.is_empty();
    let empty_text = if no_saved {
        Some("No issues are saved yet. They appear after the first sync.".to_owned())
    } else {
        found.empty_text.clone()
    };
    FindRead {
        revision: u32::try_from(built.revision).unwrap_or(u32::MAX),
        heading: if text.is_empty() {
            "Open issues".to_owned()
        } else {
            "Saved issues".to_owned()
        },
        jira_text: (!text.is_empty()).then(|| jira_row_text(&text)),
        text,
        total: u32::try_from(found.total).unwrap_or(u32::MAX),
        cut_text: (found.total > rows.len()).then(|| cut_words(rows.len(), found.total)),
        empty_text,
        no_saved,
        rows,
    }
}

/// Reads the index of the current revision and searches it. Blocking: call it inside `blocking(...)`.
pub fn read(service: &Service, store: &Store, text: &str) -> Result<FindRead, StoreError> {
    let built = service.index(store)?;
    // After the index: the open changes are read each time and never kept with it.
    let overlay = Overlay::for_store(store);
    Ok(answer_with(&built, text, overlay.as_ref()))
}
