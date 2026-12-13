//! The Planning view (story 7.2, `docs/views.md`, "Planning").
//!
//! - Groups: every active sprint in Jira's order, then every future sprint in
//!   Jira's order, then the backlog. A sprint with another state (closed, or one
//!   this app does not know) is not a group.
//! - Rows keep the order that the store gives: the sprint's order or the
//!   backlog's order. An issue that is in two groups is a row in both, and its
//!   row ID starts with its group's stable ID.
//! - An issue that is a member of a group but is not saved is a "not available"
//!   row: it has no key, status, epic or points, because none of those is known.
//!   It counts in the group's issue count but not in the points or the epic
//!   progress: nothing about it is known.
//! - With a filter on, only the matching rows show, and every group shows the
//!   matching amount and the whole amount. A filter never changes a row's data.
//! - The epic sidebar has one item for each epic of the board, then "No epic"
//!   and, when some issues' epic chain is not known, "Epic not known". Progress
//!   counts every issue of every group once (also a filtered-out one), and the
//!   other saved issues below the same epics (`store/boards/below.rs`). It is
//!   done by Jira's status category, not by the board's done column, which is for
//!   placing issues. A category that is not known is named separately.
//! - Completed work can be hidden (`hide`). That comes after the counts and changes none of them.

use super::fields::{self, BoardFields};
use std::collections::{HashMap, HashSet};

use crate::agile::days::{Dates, Times};
use crate::agile::epics::Epic;
use crate::agile::hide::{self, Hide};
use crate::agile::index::Index;
use crate::agile::points::PointsTotal;
use crate::agile::text::{self, NO_EPIC, NOT_AVAILABLE, NOT_AVAILABLE_NAME, UNKNOWN_EPIC};
use crate::agile::{AgileIssue, BoardSettings};
use crate::blockers::cmp_keys;
use crate::boards::issues::Estimate;
use crate::boards::{Sprint, SprintState};
use crate::store::boards::below::Below;
use crate::views::StatusKind;
use crate::views::blocks::Marker;
use crate::views::text::{issues, status_kind};

/// What a Planning group is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupKind {
    /// An active sprint.
    Active,
    /// A future sprint.
    Future,
    /// The backlog.
    Backlog,
}

impl GroupKind {
    /// The words for the group's state: `Active`, `Planned`, or empty for the
    /// backlog, which is not a sprint.
    fn state_text(self) -> &'static str {
        match self {
            GroupKind::Active => "Active",
            GroupKind::Future => "Planned",
            GroupKind::Backlog => "",
        }
    }
}

/// Everything the Planning view reads, as plain data.
#[derive(Debug, Clone)]
pub struct PlanningInput {
    /// The board's settings.
    pub board: BoardSettings,
    /// The board's sprints, in Jira's order. Closed and unknown states may be
    /// passed: they are not groups.
    pub sprints: Vec<Sprint>,
    /// `members[i]`: the issue IDs of `sprints[i]`, in Jira's order.
    pub members: Vec<Vec<String>>,
    /// The backlog's issue IDs, in Jira's order.
    pub backlog: Vec<String>,
    /// `members` and `backlog` as Jira last said, before open moves put issues in their new place
    /// (story 8.10). The totals and the points use these.
    pub synced_members: Vec<Vec<String>>,
    /// See `synced_members`.
    pub synced_backlog: Vec<String>,
    /// Every issue the rules may read: the members and every parent that an epic
    /// chain reaches.
    pub issues: Vec<AgileIssue>,
    /// The saved issues below the epics, for the epic progress only.
    pub below: Vec<Below>,
    /// The epics whose older done work is not known to be complete.
    pub older_missing: Vec<String>,
    /// The IDs that match the filter. `None` when no filter is on.
    pub matching: Option<Vec<String>>,
    /// The stable IDs of the groups that are collapsed.
    pub collapsed: Vec<String>,
    /// The completed work to hide.
    pub hide: Hide,
    /// The current moment and the time zone.
    pub times: Times,
}

/// One row of a Planning group.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanRow {
    /// `<group ID>/<issue ID>`. It never changes, and an issue in two groups has
    /// two rows.
    pub id: String,
    /// Jira's issue ID.
    pub issue_id: String,
    /// The status name, or empty for an issue that is not available.
    pub status: String,
    /// The assignee, due date and labels, shown if a person chose them.
    pub fields: BoardFields,
    /// The issue key, or empty for an issue that is not available.
    pub key: String,
    /// The title, or `Not available`.
    pub title: String,
    /// The blocked marker and the keys of its blockers.
    pub blocked: Option<Marker>,
    /// The unknown blocked state.
    pub blocked_unknown: Option<Marker>,
    /// The marker for the work this issue blocks.
    pub blocking: Option<Marker>,
    /// The pull request marker (story 6.11).
    pub pulls: Option<crate::pull_mark::PullMark>,
    /// The epic's title, `No epic` or `Epic not known`. Empty for an issue that
    /// is not available.
    pub epic: String,
    /// The points as text, or `No estimate` / `Estimate not known`. Empty when
    /// the board shows no amount per issue.
    pub points: Option<String>,
    /// True when the issue is not saved.
    pub unavailable: bool,
    /// The move words, if an open move shows on this row. An open move to another place shows the row
    /// in its new group (story 8.10).
    pub move_note: Option<String>,
    /// The name a screen reader says. It holds the same move words as `move_note`.
    pub name: String,
}

/// One group of the Planning view.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanGroup {
    /// `sprint:<ID>` or `backlog`. It never changes.
    pub id: String,
    /// What the group is.
    pub kind: GroupKind,
    /// The sprint's name, or `Backlog`.
    pub title: String,
    /// The header line: `Active · Nov 19 – Dec 2 · 4 issues`.
    pub meta_text: String,
    /// The dates as words. Empty for the backlog.
    pub dates_text: String,
    /// The number of issues that match the filter, also the hidden ones.
    pub count: usize,
    /// How many of them are completed and hidden.
    pub hidden: usize,
    /// The number of issues of the group.
    pub total: usize,
    /// The count as words: `4 issues`, or `2 of 4 issues` with a filter on.
    pub count_text: String,
    /// The matching points, or all of them when no filter is on.
    pub points: PointsTotal,
    /// True when the group is collapsed.
    pub collapsed: bool,
    /// The rows that show, in Jira's order.
    pub rows: Vec<PlanRow>,
    /// The name a screen reader says for the group's header.
    pub name: String,
}

/// One item of the epic sidebar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EpicItem {
    /// `epic:<issue ID>`, `epic:none` or `epic:unknown`. It never changes.
    pub id: String,
    /// The epic's key, if the item is an epic.
    pub key: Option<String>,
    /// The epic's title, `No epic` or `Epic not known`.
    pub title: String,
    /// The issues of the board that are done under it.
    pub done: usize,
    /// The issues of the board under it.
    pub total: usize,
    /// The issues under it whose status category is not known. They may be done.
    pub status_unknown: usize,
    /// `1/4`, with `, 1 status not known` when that applies.
    pub progress_text: String,
    /// The line below the number, if the number can be too low.
    pub note: Option<String>,
    /// The name a screen reader says.
    pub name: String,
}

/// The Planning view, worked out once.
#[derive(Debug, Clone, PartialEq)]
pub struct Planning {
    /// The groups, in the order they show.
    pub groups: Vec<PlanGroup>,
    /// The epic sidebar, without the "All epics" choice, which is a filter.
    pub epics: Vec<EpicItem>,
    /// How many completed epics are hidden.
    pub epics_hidden: usize,
}

impl Planning {
    /// Builds the view. Every step is linear in the issues; only the epic
    /// sidebar sorts (by key).
    pub fn build(input: PlanningInput) -> Planning {
        let PlanningInput {
            board,
            sprints,
            members,
            backlog,
            synced_members,
            synced_backlog,
            issues,
            below,
            older_missing,
            matching,
            collapsed,
            hide,
            times,
        } = input;
        let index = Index::new(&board, &issues, &times);
        let matches: Option<HashSet<&str>> = matching
            .as_ref()
            .map(|ids| ids.iter().map(String::as_str).collect());
        let collapsed: HashSet<&str> = collapsed.iter().map(String::as_str).collect();
        let mut epics = epic_items(&index, &sprints, &members, &backlog, &below);
        say_missing(&mut epics, &older_missing);
        let hidden = hide::Rows::new(&hide, &epics);
        let mut groups = Vec::new();
        for (kind, state) in [
            (GroupKind::Active, SprintState::Active),
            (GroupKind::Future, SprintState::Future),
        ] {
            for (at, sprint) in sprints.iter().enumerate() {
                if sprint.state != state {
                    continue;
                }
                let ids = members.get(at).map_or(&[][..], Vec::as_slice);
                let synced = synced_members.get(at).map_or(&[][..], Vec::as_slice);
                groups.push(group(
                    &index,
                    GroupSpec {
                        kind,
                        id: format!("sprint:{}", sprint.id),
                        title: sprint.name.clone(),
                        dates: index
                            .times()
                            .dates(sprint.start.as_deref(), sprint.end.as_deref()),
                    },
                    Ids { shown: ids, synced },
                    matches.as_ref(),
                    &collapsed,
                    &hidden,
                ));
            }
        }
        groups.push(group(
            &index,
            GroupSpec {
                kind: GroupKind::Backlog,
                id: "backlog".to_owned(),
                title: "Backlog".to_owned(),
                dates: Dates::empty(),
            },
            Ids {
                shown: &backlog,
                synced: &synced_backlog,
            },
            matches.as_ref(),
            &collapsed,
            &hidden,
        ));
        let epics_hidden = hide::epics(&hide, &index, &mut epics);
        Planning {
            groups,
            epics,
            epics_hidden,
        }
    }
}

/// What names one Planning group.
struct GroupSpec {
    kind: GroupKind,
    /// `sprint:<ID>` or `backlog`.
    id: String,
    title: String,
    dates: Dates,
}

/// One group, from its member IDs in Jira's order.
/// The issue IDs of one group: as shown (open moves in their new place) and as Jira last said.
struct Ids<'a> {
    shown: &'a [String],
    synced: &'a [String],
}

/// The words when a group's totals are from the last sync and its rows are not (story 8.10).
pub const TOTALS_FROM_SYNC: &str = "Totals are from the last sync";

fn unique_of(ids: &[String]) -> Vec<&str> {
    let mut seen: HashSet<&str> = HashSet::new();
    ids.iter()
        .map(String::as_str)
        .filter(|id| seen.insert(id))
        .collect()
}

fn group(
    index: &Index,
    spec: GroupSpec,
    ids: Ids<'_>,
    matches: Option<&HashSet<&str>>,
    collapsed: &HashSet<&str>,
    hidden: &hide::Rows,
) -> PlanGroup {
    let GroupSpec {
        kind,
        id: group_id,
        title,
        dates,
    } = spec;
    let title = title.as_str();
    let shown = unique_of(ids.shown);
    // The totals and the points: what Jira last said.
    let unique = unique_of(ids.synced);
    let differs = {
        let synced: HashSet<&str> = unique.iter().copied().collect();
        shown.len() != synced.len() || shown.iter().any(|id| !synced.contains(id))
    };
    let shows = |id: &str| matches.is_none_or(|set| set.contains(id));
    let mut rows = Vec::new();
    for id in &shown {
        if shows(id) && !index.find(id).is_some_and(|(_, one)| hidden.hides(one)) {
            rows.push(row(index, &group_id, id));
        }
    }
    // The rows follow open moves; `count`, `total` and the points are what Jira last said.
    let hidden = shown.iter().filter(|id| shows(id)).count() - rows.len();
    let count = unique.iter().filter(|id| shows(id)).count();
    let total = unique.len();
    let hidden_text = hide::rows_text(hidden);
    let all_estimates: Vec<Estimate> = unique
        .iter()
        .filter_map(|id| index.find(id).map(|(_, issue)| issue.estimate))
        .collect();
    let matching_estimates: Vec<Estimate> = unique
        .iter()
        .filter(|id| shows(id))
        .filter_map(|id| index.find(id).map(|(_, issue)| issue.estimate))
        .collect();
    let points = match matches {
        Some(_) => index.unit().part(&matching_estimates, &all_estimates),
        None => index.unit().total(&all_estimates),
    };
    let count_text = if matches.is_some() {
        format!("{count} of {}", issues(total))
    } else {
        issues(total)
    };
    let state_text = kind.state_text();
    let mut meta = Vec::new();
    if !state_text.is_empty() {
        meta.push(state_text.to_owned());
    }
    if !dates.text.is_empty() {
        meta.push(dates.text.clone());
    }
    meta.push(count_text.clone());
    if differs {
        meta.push(TOTALS_FROM_SYNC.to_owned());
    }
    let is_collapsed = collapsed.contains(group_id.as_str());
    // An open section says it on a line of its own: a narrow header has no room for it.
    if is_collapsed && !hidden_text.is_empty() {
        meta.push(hidden_text.clone());
    }
    let meta_text = meta.join(" · ");
    let mut parts = vec![title.to_owned()];
    if !state_text.is_empty() {
        parts.push(state_text.to_owned());
    }
    if !dates.text.is_empty() {
        parts.push(dates.text.clone());
    }
    parts.push(count_text.clone());
    parts.push(points.text.clone());
    if differs {
        parts.push(TOTALS_FROM_SYNC.to_owned());
    }
    if !hidden_text.is_empty() {
        parts.push(hidden_text);
    }
    parts.push(
        if is_collapsed {
            "Collapsed"
        } else {
            "Expanded"
        }
        .to_owned(),
    );
    PlanGroup {
        id: group_id,
        kind,
        title: title.to_owned(),
        meta_text,
        dates_text: dates.text,
        count,
        hidden,
        total,
        count_text,
        points,
        collapsed: is_collapsed,
        rows,
        name: format!("{}.", parts.join(". ")),
    }
}

/// One row, or a "not available" row when the issue is not saved.
fn row(index: &Index, group_id: &str, issue_id: &str) -> PlanRow {
    let id = format!("{group_id}/{issue_id}");
    let Some((at, issue)) = index.find(issue_id) else {
        return PlanRow {
            id,
            issue_id: issue_id.to_owned(),
            status: String::new(),
            fields: BoardFields::default(),
            key: String::new(),
            title: NOT_AVAILABLE.to_owned(),
            blocked: None,
            blocked_unknown: None,
            blocking: None,
            pulls: None,
            epic: String::new(),
            points: None,
            unavailable: true,
            move_note: None,
            name: NOT_AVAILABLE_NAME.to_owned(),
        };
    };
    let epic = text::epic_title(index, at);
    let epic_name = text::epic_name(index, at);
    let points = index.unit().card_text(issue.estimate);
    let points_name = index.unit().access_text(issue.estimate);
    PlanRow {
        id,
        issue_id: issue.id.clone(),
        status: text::status_text(issue),
        fields: fields::of(issue, index.this_year()),
        key: issue.key.clone(),
        title: issue.title.clone(),
        blocked: issue.blockers.blocked.clone(),
        blocked_unknown: issue.blockers.unknown.clone(),
        blocking: issue.blockers.blocking.clone(),
        pulls: crate::pull_mark::mark(issue.pulls),
        epic,
        points,
        unavailable: false,
        move_note: issue.move_note.clone(),
        name: text::row_name(issue, &epic_name, points_name.as_deref()),
    }
}

/// One issue's counts under one epic.
#[derive(Debug, Clone, Default)]
struct Acc {
    key: Option<String>,
    title: String,
    done: usize,
    total: usize,
    status_unknown: usize,
}

/// The epic sidebar, from every issue of every group once.
fn epic_items(
    index: &Index,
    sprints: &[Sprint],
    members: &[Vec<String>],
    backlog: &[String],
    below: &[Below],
) -> Vec<EpicItem> {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut order: Vec<usize> = Vec::new();
    for (at, sprint) in sprints.iter().enumerate() {
        if !matches!(sprint.state, SprintState::Active | SprintState::Future) {
            continue;
        }
        let ids = members.get(at).map_or(&[][..], Vec::as_slice);
        collect(index, ids, &mut seen, &mut order);
    }
    collect(index, backlog, &mut seen, &mut order);
    let mut named: HashMap<&str, Acc> = HashMap::new();
    let mut none = Acc {
        title: NO_EPIC.to_owned(),
        ..Acc::default()
    };
    let mut unknown = Acc {
        title: UNKNOWN_EPIC.to_owned(),
        ..Acc::default()
    };
    for at in order {
        let Some(issue) = index.issue_at(at) else {
            continue;
        };
        // Jira's category, as the status icons have it. Not the board's done column: a board can have
        // columns after Done, or no column for a done status, and then nothing would ever be done.
        let kind = status_kind(issue.status_category.as_deref());
        let done = usize::from(kind == StatusKind::Done);
        let status_unknown = usize::from(kind == StatusKind::Unknown);
        let acc = match index.epic_of(at) {
            Epic::Named(id) => named.entry(id.as_str()).or_insert_with(|| {
                let (key, title) = index
                    .find(id)
                    .map_or((None, UNKNOWN_EPIC.to_owned()), |(_, epic)| {
                        (Some(epic.key.clone()), epic.title.clone())
                    });
                Acc {
                    key,
                    title,
                    ..Acc::default()
                }
            }),
            Epic::None => &mut none,
            Epic::Unknown => &mut unknown,
        };
        acc.total += 1;
        acc.done += done;
        acc.status_unknown += status_unknown;
    }
    // The rest of the work of the same epics, such as the done issues that Jira's backlog list leaves
    // out. They add no epic. `seen` holds every member, also one that is not available.
    for issue in below {
        if let Some(acc) = named.get_mut(issue.epic.as_str())
            && seen.insert(issue.id.as_str())
        {
            let kind = status_kind(issue.category.as_deref());
            acc.total += 1;
            acc.done += usize::from(kind == StatusKind::Done);
            acc.status_unknown += usize::from(kind == StatusKind::Unknown);
        }
    }
    let mut items: Vec<EpicItem> = named
        .into_iter()
        .map(|(id, acc)| item(format!("epic:{id}"), acc))
        .collect();
    items.sort_by(|a, b| {
        let a_key = a.key.as_deref().unwrap_or("");
        let b_key = b.key.as_deref().unwrap_or("");
        cmp_keys(a_key, b_key).then_with(|| a.id.cmp(&b.id))
    });
    items.push(item("epic:none".to_owned(), none));
    if unknown.total > 0 {
        items.push(item("epic:unknown".to_owned(), unknown));
    }
    items
}

/// Says which epics can have older done work that is not counted. A number that may be too low must
/// not look complete.
fn say_missing(epics: &mut [EpicItem], missing: &[String]) {
    let missing: HashSet<&str> = missing.iter().map(String::as_str).collect();
    for epic in epics {
        let id = epic.id.strip_prefix("epic:").unwrap_or_default();
        if missing.contains(id) {
            epic.note = Some("Older done work not counted".to_owned());
            epic.name.push_str(" Older done work not counted.");
        }
    }
}

/// Collects the places of one group's saved issues, once each, in Jira's order.
fn collect<'a>(
    index: &Index,
    ids: &'a [String],
    seen: &mut HashSet<&'a str>,
    order: &mut Vec<usize>,
) {
    for id in ids {
        if !seen.insert(id.as_str()) {
            continue;
        }
        if let Some((at, _)) = index.find(id) {
            order.push(at);
        }
    }
}

/// One sidebar item from its counts.
fn item(id: String, acc: Acc) -> EpicItem {
    let mut progress_text = format!("{}/{}", acc.done, acc.total);
    if acc.status_unknown == 1 {
        progress_text.push_str(", 1 status not known");
    } else if acc.status_unknown > 1 {
        progress_text.push_str(&format!(", {} statuses not known", acc.status_unknown));
    }
    let mut name = format!("{}, {} of {} done", acc.title, acc.done, acc.total);
    if acc.status_unknown == 1 {
        name.push_str(", 1 status is not known");
    } else if acc.status_unknown > 1 {
        name.push_str(&format!(", {} statuses are not known", acc.status_unknown));
    }
    name.push('.');
    EpicItem {
        id,
        key: acc.key,
        title: acc.title,
        done: acc.done,
        total: acc.total,
        status_unknown: acc.status_unknown,
        progress_text,
        note: None,
        name,
    }
}

#[cfg(test)]
#[path = "planning_tests.rs"]
mod tests;
