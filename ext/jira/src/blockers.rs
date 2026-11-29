//! Blocker rules for saved issues (stories 4.2, 4.5 and 5.3).
//!
//! Pure data logic: no SQL, no TSX, no network, no I/O and no clock. The caller
//! merges saved issues, context issues and link targets into one [`IssueInput`]
//! list first, so that saved data has already won, then calls
//! [`BlockerIndex::build`] once and [`BlockerIndex::report`] for each issue it
//! draws.
//!
//! - A link is a blocker only if its type name is `Blocks`, ignoring case and
//!   outer spaces. The SOURCE blocks the TARGET: [`store::save::storable`]
//!   stores `Direction::Outward` as `(holder, other)` and `Direction::Inward`
//!   as `(other, holder)` (`ext/jira/src/store/save.rs:218-221`), and
//!   `Direction::Outward` is the issue whose list holds `outwardIssue`
//!   (`ext/jira/src/issue.rs:353-354`), on which the type's `outward` text
//!   applies (`docs/relationships.md:86-90`, e.g. `blocks`). Other link types
//!   are never blockers.
//! - An end's state comes from its status category key. Only `done` means
//!   done; `new` and `indeterminate` mean open. These are the keys the code
//!   already treats as known: [`Status::category`]
//!   (`ext/jira/src/issue.rs:135`) names `new`, `indeterminate` and `done`,
//!   [`views::text::status_kind`] (`ext/jira/src/views/text.rs:75-82`) maps
//!   exactly those three, and the tree counts `done`
//!   (`ext/jira/src/views/tree.rs:121`). A missing issue, or a missing, empty
//!   or unrecognized category, is unknown.
//! - A done issue can still have open blockers: they are reported as they are,
//!   and the caller decides whether to show a marker.
//!
//! [`store::save::storable`]: crate::store::save
//! [`Status::category`]: crate::issue::Status
//! [`views::text::status_kind`]: crate::views::text::status_kind

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use crate::day::Day;

#[cfg(test)]
#[path = "blockers/tests.rs"]
mod tests;

/// The status category keys the code treats as known: `new`, `indeterminate`
/// and `done` (`ext/jira/src/issue.rs:135`,
/// `ext/jira/src/views/text.rs:75-82`).
pub const KNOWN_CATEGORIES: [&str; 3] = ["new", "indeterminate", "done"];

/// The only category that means done.
pub const DONE_CATEGORY: &str = "done";

/// One issue the caller knows: a saved issue, a context issue or a link
/// target, all merged already so that saved data has won.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssueInput {
    /// Jira's issue ID. It never changes.
    pub id: String,
    /// The issue key, if known.
    pub key: Option<String>,
    /// The status category key, if known.
    pub status_category: Option<String>,
    /// The start day, if known.
    pub start: Option<Day>,
    /// The due day, if known.
    pub due: Option<Day>,
}

/// One link the caller knows: its ID, type name and direction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkInput {
    /// Jira's link ID.
    pub id: String,
    /// The link type name, such as `Blocks`.
    pub type_name: String,
    /// The issue the link starts at. For a blocker, this issue blocks.
    pub source: String,
    /// The issue the link points to. For a blocker, this issue is blocked.
    pub target: String,
}

/// Whether one end of a blocker link looks finished.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndState {
    /// Its category is known and is not `done`.
    Open,
    /// Its category is `done`.
    Done,
    /// It is missing, or its category is missing, empty or unrecognized.
    Unknown,
}

/// Whether an issue is held back by its blockers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockedState {
    /// At least one blocker is open.
    Blocked,
    /// No blocker is open, but at least one is unknown.
    Unknown,
    /// There is no open or unknown blocker.
    Clear,
}

/// The state of a date conflict between a blocked issue and one blocker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateConflictState {
    /// The blocker is open and the blocked issue starts before its due day.
    Conflict,
    /// There is no conflict.
    NoConflict,
    /// The blocker's state or either day is unknown.
    Unknown,
}

/// One end of a blocker link, as reported for an issue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndRef {
    /// Jira's issue ID.
    pub id: String,
    /// The issue key, if known. `None` means the issue is not saved.
    pub key: Option<String>,
}

/// True if the link type name means a blocker: `Blocks`, ignoring case and
/// outer spaces.
pub fn is_blocker_type(type_name: &str) -> bool {
    type_name.trim().eq_ignore_ascii_case("blocks")
}

/// The state of one end from its status category key. Only `done` means
/// done; `new` and `indeterminate` mean open; anything else is unknown.
pub fn end_state_of(category: Option<&str>) -> EndState {
    match category {
        Some(DONE_CATEGORY) => EndState::Done,
        Some("new" | "indeterminate") => EndState::Open,
        _ => EndState::Unknown,
    }
}

/// The words for an issue with no known key.
pub const UNSAVED_ISSUE: &str = "an issue that is not saved";

/// The display name of a key: the key, or a word for an issue that is not saved.
fn display_key(key: Option<&str>) -> &str {
    key.unwrap_or(UNSAVED_ISSUE)
}

/// Splits `APP-10` into (`APP`, `Some("10")`). Anything without a trailing
/// ASCII number after a dash has no number part.
fn split_key(key: &str) -> (&str, Option<&str>) {
    match key.rsplit_once('-') {
        Some((project, number))
            if !project.is_empty()
                && !number.is_empty()
                && number.bytes().all(|b| b.is_ascii_digit()) =>
        {
            (project, Some(number))
        }
        _ => (key, None),
    }
}

/// Compares two keys: the project part as text, the number part as a number
/// (`APP-9` before `APP-10`), then the whole key as text. The epic sidebar of
/// the Planning view sorts its epics with it.
pub(crate) fn cmp_keys(a: &str, b: &str) -> Ordering {
    let (project_a, number_a) = split_key(a);
    let (project_b, number_b) = split_key(b);
    project_a
        .cmp(project_b)
        .then_with(|| match (number_a, number_b) {
            (Some(x), Some(y)) => x.len().cmp(&y.len()).then_with(|| x.cmp(y)),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        })
        .then_with(|| a.cmp(b))
}

/// The fixed order of blocker lists: by key, then by ID. An unknown key goes
/// last, whatever its ID.
pub fn cmp_ends(a: &EndRef, b: &EndRef) -> Ordering {
    match (&a.key, &b.key) {
        (None, None) => a.id.cmp(&b.id),
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(x), Some(y)) => cmp_keys(x, y).then_with(|| a.id.cmp(&b.id)),
    }
}

/// Names up to five keys, then says how many more: `APP-1 and APP-2`,
/// `APP-1, APP-2 and APP-3`, `APP-1, APP-2 and 3 more`.
fn name_list(items: &[EndRef]) -> String {
    const SHOWN: usize = 5;
    let mut text = String::new();
    let end = items.len().min(SHOWN);
    for (n, item) in items.iter().take(end).enumerate() {
        if n > 0 {
            text.push_str(if n + 1 == items.len() && items.len() <= SHOWN {
                " and "
            } else {
                ", "
            });
        }
        text.push_str(display_key(item.key.as_deref()));
    }
    let rest = items.len() - end;
    if rest > 0 {
        if end > 0 {
            text.push_str(" and ");
        }
        text.push_str(&format!("{rest} more"));
    }
    text
}

/// The blocker rules over merged issues and links.
///
/// Building is linear in the number of links. Answering for one issue touches
/// only its own links.
#[derive(Debug, Clone, Default)]
pub struct BlockerIndex {
    /// Every known issue ID, then one entry per unknown referenced ID.
    ids: Vec<String>,
    /// The key of each entry, if known.
    keys: Vec<Option<String>>,
    /// The status category of each entry, if known.
    categories: Vec<Option<String>>,
    /// The start day of each entry, if known.
    starts: Vec<Option<Day>>,
    /// The due day of each entry, if known.
    dues: Vec<Option<Day>>,
    /// `blockers_of[t]`: who blocks `t`.
    blockers_of: Vec<Vec<usize>>,
    /// `blocked_of[s]`: who `s` blocks, whatever their states.
    blocked_of: Vec<Vec<usize>>,
    /// The entry of each issue ID.
    position: HashMap<String, usize>,
}

impl BlockerIndex {
    /// Builds the index. Repeated link IDs are ignored, and the same blocker
    /// counts only once for an issue even if two links say it. A link to or
    /// from itself is not a blocker. If an issue ID appears twice, the first
    /// entry wins.
    pub fn build(issues: &[IssueInput], links: &[LinkInput]) -> BlockerIndex {
        let mut index = BlockerIndex::default();
        for issue in issues {
            if index.position.contains_key(&issue.id) {
                continue;
            }
            let at = index.ids.len();
            index.position.insert(issue.id.clone(), at);
            index.ids.push(issue.id.clone());
            index.keys.push(issue.key.clone());
            index.categories.push(issue.status_category.clone());
            index.starts.push(issue.start);
            index.dues.push(issue.due);
            index.blockers_of.push(Vec::new());
            index.blocked_of.push(Vec::new());
        }
        // Entries for referenced but unknown issues: unknown state, no key.
        let entry = |index: &mut BlockerIndex, id: &str| -> usize {
            if let Some(&at) = index.position.get(id) {
                return at;
            }
            let at = index.ids.len();
            index.position.insert(id.to_owned(), at);
            index.ids.push(id.to_owned());
            index.keys.push(None);
            index.categories.push(None);
            index.starts.push(None);
            index.dues.push(None);
            index.blockers_of.push(Vec::new());
            index.blocked_of.push(Vec::new());
            at
        };
        let mut seen_ids: HashSet<&str> = HashSet::new();
        let mut seen_pairs: HashSet<(usize, usize)> = HashSet::new();
        for link in links {
            if link.id.is_empty() || !seen_ids.insert(link.id.as_str()) {
                continue;
            }
            if !is_blocker_type(&link.type_name) {
                continue;
            }
            // Split the borrows: resolve both ends first.
            let source = entry(&mut index, &link.source);
            let target = entry(&mut index, &link.target);
            if source == target || !seen_pairs.insert((target, source)) {
                continue;
            }
            index.blockers_of[target].push(source);
            index.blocked_of[source].push(target);
        }
        index
    }

    /// Answers for one issue ID, or `None` if the ID was never given or
    /// referenced. Costs no more than the issue's own links.
    pub fn report(&self, id: &str) -> Option<IssueReport> {
        let at = *self.position.get(id)?;
        let end_ref = |other: &usize| EndRef {
            id: self.ids[*other].clone(),
            key: self.keys[*other].clone(),
        };
        let mut open: Vec<EndRef> = Vec::new();
        let mut unknown: Vec<EndRef> = Vec::new();
        let mut done: Vec<EndRef> = Vec::new();
        for other in &self.blockers_of[at] {
            match end_state_of(self.categories[*other].as_deref()) {
                EndState::Open => open.push(end_ref(other)),
                EndState::Unknown => unknown.push(end_ref(other)),
                EndState::Done => done.push(end_ref(other)),
            }
        }
        open.sort_by(cmp_ends);
        unknown.sort_by(cmp_ends);
        done.sort_by(cmp_ends);
        let state = if !open.is_empty() {
            BlockedState::Blocked
        } else if !unknown.is_empty() {
            BlockedState::Unknown
        } else {
            BlockedState::Clear
        };
        let mut targets_open: Vec<EndRef> = Vec::new();
        let mut targets_unknown: Vec<EndRef> = Vec::new();
        let mut targets_done: Vec<EndRef> = Vec::new();
        for other in &self.blocked_of[at] {
            match end_state_of(self.categories[*other].as_deref()) {
                EndState::Open => targets_open.push(end_ref(other)),
                EndState::Unknown => targets_unknown.push(end_ref(other)),
                EndState::Done => targets_done.push(end_ref(other)),
            }
        }
        targets_open.sort_by(cmp_ends);
        targets_unknown.sort_by(cmp_ends);
        targets_done.sort_by(cmp_ends);
        // Every blocked issue, with open ones first: open, then unknown,
        // then done. Each group is already in key order.
        let every_blocked: Vec<EndRef> = targets_open
            .iter()
            .chain(targets_unknown.iter())
            .chain(targets_done.iter())
            .cloned()
            .collect();
        // A done issue does not block any work: it has no unfinished blocks.
        // If its own state is unknown, what it blocks is unknown as well.
        let (blocks_open, blocks_unknown) = match end_state_of(self.categories[at].as_deref()) {
            EndState::Open => (targets_open, targets_unknown),
            EndState::Done => (Vec::new(), Vec::new()),
            EndState::Unknown => {
                let mut both = targets_open;
                both.extend(targets_unknown);
                both.sort_by(cmp_ends);
                (Vec::new(), both)
            }
        };
        let all_blockers: Vec<EndRef> = open
            .iter()
            .chain(unknown.iter())
            .chain(done.iter())
            .cloned()
            .collect();
        Some(IssueReport {
            id: self.ids[at].clone(),
            state,
            open,
            unknown,
            done,
            blocks_open,
            blocks_unknown,
            all_blockers,
            all_blocked: every_blocked,
        })
    }
}

/// Everything about one issue's blockers, for the row and the details pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssueReport {
    /// Jira's issue ID.
    pub id: String,
    /// Blocked, unknown or clear.
    pub state: BlockedState,
    /// The open blockers, in key order.
    pub open: Vec<EndRef>,
    /// The unknown blockers, in key order.
    pub unknown: Vec<EndRef>,
    /// The done blockers, in key order.
    pub done: Vec<EndRef>,
    /// The issues it blocks that are unfinished (open), in key order. Empty
    /// if the issue itself is done or unknown.
    pub blocks_open: Vec<EndRef>,
    /// The issues it blocks that are unknown, in key order. If the issue
    /// itself is unknown, every unfinished issue it blocks is listed here.
    pub blocks_unknown: Vec<EndRef>,
    /// Every blocker, with open ones first, for the details pane.
    pub all_blockers: Vec<EndRef>,
    /// Every blocked issue, with open ones first, for the details pane.
    pub all_blocked: Vec<EndRef>,
}

impl IssueReport {
    /// The open blocker count: `1 open blocker`, `2 open blockers`.
    pub fn open_count_text(&self) -> String {
        if self.open.len() == 1 {
            "1 open blocker".to_owned()
        } else {
            format!("{} open blockers", self.open.len())
        }
    }

    /// `Blocked by APP-1 and APP-2`, naming the first 5 and then how many
    /// more. Empty when no blocker is open.
    pub fn blocked_by_text(&self) -> String {
        if self.open.is_empty() {
            String::new()
        } else {
            format!("Blocked by {}", name_list(&self.open))
        }
    }

    /// `Blocks APP-3`, naming the first 5 and then how many more. Empty when
    /// the issue blocks no unfinished work.
    pub fn blocks_text(&self) -> String {
        if self.blocks_open.is_empty() {
            String::new()
        } else {
            format!("Blocks {}", name_list(&self.blocks_open))
        }
    }

    /// `It is not known whether APP-4 is done.` Empty when no blocker is
    /// unknown. Never says "not blocked".
    pub fn unknown_text(&self) -> String {
        if self.unknown.is_empty() {
            String::new()
        } else if self.unknown.len() == 1 {
            format!(
                "It is not known whether {} is done.",
                display_key(self.unknown[0].key.as_deref())
            )
        } else {
            format!(
                "It is not known whether {} are done.",
                name_list(&self.unknown)
            )
        }
    }
}

/// A date conflict between a blocked issue and one of its blockers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DateConflict {
    /// Conflict, none, or unknown.
    pub state: DateConflictState,
    /// The explanation for a conflict only, with both keys and both days.
    pub text: Option<String>,
}

/// The date conflict for one blocker link (`docs/timeline.md`): conflict if
/// the blocker is open and the blocked issue starts before the blocker's due
/// day. The same day is not a conflict. A done blocker never conflicts,
/// whatever its dates. An unknown blocker state or a missing day is unknown.
pub fn date_conflict(blocked: &IssueInput, blocker: &IssueInput) -> DateConflict {
    match end_state_of(blocker.status_category.as_deref()) {
        EndState::Done => DateConflict {
            state: DateConflictState::NoConflict,
            text: None,
        },
        EndState::Unknown => DateConflict {
            state: DateConflictState::Unknown,
            text: None,
        },
        EndState::Open => match (blocked.start, blocker.due) {
            (Some(start), Some(due)) if start < due => DateConflict {
                state: DateConflictState::Conflict,
                text: Some(format!(
                    "{} starts on {start}, before {} is due on {due}",
                    display_key(blocked.key.as_deref()),
                    display_key(blocker.key.as_deref())
                )),
            },
            (Some(_), Some(_)) => DateConflict {
                state: DateConflictState::NoConflict,
                text: None,
            },
            _ => DateConflict {
                state: DateConflictState::Unknown,
                text: None,
            },
        },
    }
}

/// How many issues below one parent row are blocked or unknown.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BelowCounts {
    /// Issues below the parent whose blocked state is blocked.
    pub blocked_below: usize,
    /// Issues below the parent whose blocked state is unknown.
    pub unknown_below: usize,
}

impl BelowCounts {
    /// `2 issues below are blocked`, also with the unknown part when both
    /// apply. Empty when nothing below is blocked or unknown. Never says that
    /// the parent itself is blocked.
    pub fn text(&self) -> String {
        let mut parts = Vec::new();
        if self.blocked_below == 1 {
            parts.push("1 issue below is blocked".to_owned());
        } else if self.blocked_below > 1 {
            parts.push(format!("{} issues below are blocked", self.blocked_below));
        }
        if self.unknown_below == 1 {
            parts.push("1 issue below is unknown".to_owned());
        } else if self.unknown_below > 1 {
            parts.push(format!("{} issues below are unknown", self.unknown_below));
        }
        parts.join(", ")
    }
}

/// For a closed parent row: how many issues BELOW each parent are blocked or
/// unknown, in the order of `states`. `children[i]` lists the saved children
/// of issue `i`. The parent itself is never counted.
///
/// Linear: one walk gives each issue one parent (the first that reaches it),
/// and one pass from the bottom up adds the counts. In a tree, where each
/// issue has one parent and loops are cut (`views/tree.rs`), that is exact.
/// In other input, each issue still counts once, under the parent that
/// reached it first, and a loop stops. There is no recursion.
pub fn below_counts(states: &[BlockedState], children: &[Vec<usize>]) -> Vec<BelowCounts> {
    let total = states.len();
    let kids = |at: usize| children.get(at).map_or(&[][..], Vec::as_slice);
    let mut is_child = vec![false; total];
    for at in 0..total {
        for &kid in kids(at) {
            if kid < total && kid != at {
                is_child[kid] = true;
            }
        }
    }
    // Top-level issues first. What is left after them is only in loops.
    let tops = (0..total).filter(|&at| !is_child[at]);
    let rest = (0..total).filter(|&at| is_child[at]);
    let mut seen = vec![false; total];
    // Each issue after its parent.
    let mut order: Vec<(usize, Option<usize>)> = Vec::with_capacity(total);
    let mut stack: Vec<(usize, Option<usize>)> = Vec::new();
    for start in tops.chain(rest) {
        stack.push((start, None));
        while let Some((at, parent)) = stack.pop() {
            if at >= total || seen[at] {
                continue;
            }
            seen[at] = true;
            order.push((at, parent));
            stack.extend(kids(at).iter().rev().map(|&kid| (kid, Some(at))));
        }
    }
    let mut out = vec![BelowCounts::default(); total];
    for &(at, parent) in order.iter().rev() {
        let Some(parent) = parent else {
            continue;
        };
        let below = out[at];
        let own = states[at];
        out[parent].blocked_below +=
            below.blocked_below + usize::from(own == BlockedState::Blocked);
        out[parent].unknown_below +=
            below.unknown_below + usize::from(own == BlockedState::Unknown);
    }
    out
}
