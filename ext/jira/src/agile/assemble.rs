//! Turns one board read (`store::boards::view::ViewData`) into the plain input of the Planning and
//! Sprint rules. Pure: no SQL, no clock, no network.
//!
//! Which copy of an issue counts (rule 2 of the stories): a saved normal issue wins over a context
//! issue, which wins over a board-only issue. An issue that Jira says is not available is not an
//! issue here at all, so its places stay as "not available" rows and nothing is made up for it.
//!
//! The blocked states use the one blocker rule (`crate::blockers`) with every copy that the read
//! holds: the issues of the board, the other ends of the links (`ViewData::ends`) and BOTH link
//! tables (`links` for normal and context issues, `board_links` for board-only ones, merged in
//! `BoardRaw::links`). This reads and returns data only. It never writes, so no other view can change.

use std::collections::{HashMap, HashSet};

use crate::agile::{AgileIssue, Assignee, BoardSettings, MoveWaiting};
use crate::blockers::{BlockerIndex, IssueInput, LinkInput, end_state_of, is_blocker_type};
use crate::boards::issues::Estimate;
use crate::boards::{BoardColumn, ConstraintType, Estimation, EstimationType, Sprint, SprintState};
use crate::day::Day;
use crate::issue::unknown;
use crate::store::boards::read::{EstimateState, IssueSource, SprintRaw};
use crate::store::boards::view::ViewData;
use crate::views::blocks::Block;
use crate::views::groups::{self, Group};

/// One board, ready for the rules.
#[derive(Debug, Clone)]
pub struct Assembled {
    /// The columns, the constraint and the estimation.
    pub settings: BoardSettings,
    /// The sprints in Jira's order (active and future first, then the newest closed ones).
    pub sprints: Vec<Sprint>,
    /// `members[i]` is the issue IDs of `sprints[i]`, in Jira's order. Unavailable ones are in it.
    pub members: Vec<Vec<String>>,
    /// The backlog, in Jira's order.
    pub backlog: Vec<String>,
    /// Every issue the rules may read: the members that are saved, and every parent that is saved.
    pub issues: Vec<AgileIssue>,
    /// The account ID of the assignee of each issue (by issue ID), for the assignee filter.
    pub assignee_ids: HashMap<String, String>,
    /// The person's group of each issue (by issue ID), for Planning by person. It comes from the
    /// values of the last sync: an open change moves no issue to another person.
    pub people: HashMap<String, Group>,
    /// The open moves of this board, for the safety rule of `planning_move`. It covers the members
    /// that are not saved too, which `issues` leaves out.
    pub move_waiting: MoveWaiting,
    /// `members` and `backlog` as Jira last said, before open moves put issues in their new place
    /// (story 8.10). The totals, the points, the limits and the epic progress use these.
    pub synced_members: Vec<Vec<String>>,
    /// See `synced_members`.
    pub synced_backlog: Vec<String>,
}

fn sprint_state(text: &str) -> SprintState {
    match text {
        "active" => SprintState::Active,
        "future" => SprintState::Future,
        "closed" => SprintState::Closed,
        other => SprintState::Unknown(other.to_owned()),
    }
}

fn sprint(raw: &SprintRaw) -> Sprint {
    Sprint {
        id: u64::from(raw.id),
        name: raw.name.clone(),
        state: sprint_state(&raw.state),
        start: raw.start.clone(),
        end: raw.end.clone(),
        complete: raw.complete.clone(),
        origin_board_id: raw.origin_board_id.map(u64::from),
        goal: raw.goal.clone(),
    }
}

fn constraint(text: Option<&str>) -> Option<ConstraintType> {
    text.map(|text| match text {
        "none" => ConstraintType::None,
        "issueCount" => ConstraintType::IssueCount,
        "issueCountExclSubs" => ConstraintType::IssueCountExclSubs,
        other => ConstraintType::Other(other.to_owned()),
    })
}

fn estimation(
    kind: Option<&str>,
    field_id: &Option<String>,
    field_name: &Option<String>,
) -> Estimation {
    Estimation {
        kind: match kind {
            Some("field") => EstimationType::Field,
            Some("issueCount") => EstimationType::IssueCount,
            Some("none") | None => EstimationType::None,
            Some(other) => EstimationType::Other(other.to_owned()),
        },
        field_id: field_id.clone(),
        field_name: field_name.clone(),
    }
}

fn estimate(state: EstimateState, value: Option<f64>) -> Estimate {
    match (state, value) {
        (EstimateState::None, _) => Estimate::Null,
        (EstimateState::Value, Some(value)) => Estimate::Value(value),
        (EstimateState::Invalid, _) => Estimate::Invalid,
        (EstimateState::Value, None) | (EstimateState::Unknown, _) => Estimate::Absent,
    }
}

/// The rank of a copy: lower wins.
pub fn rank(source: IssueSource) -> u8 {
    match source {
        IssueSource::Synced => 0,
        IssueSource::Context => 1,
        IssueSource::Board => 2,
    }
}

impl Assembled {
    /// Assembles one board read.
    pub fn new(data: &ViewData) -> Assembled {
        let raw = &data.raw;
        let settings = BoardSettings {
            columns: raw
                .columns
                .iter()
                .map(|column| BoardColumn {
                    name: column.name.clone(),
                    status_ids: column.status_ids.clone(),
                    min: column.min,
                    max: column.max,
                })
                .collect(),
            constraint: constraint(raw.constraint_type.as_deref()),
            estimation: estimation(
                raw.estimation_kind.as_deref(),
                &raw.estimation_field_id,
                &raw.estimation_field_name,
            ),
        };
        let sprints: Vec<Sprint> = raw.sprints.iter().map(sprint).collect();
        let mut members: Vec<Vec<String>> = vec![Vec::new(); sprints.len()];
        let mut backlog: Vec<String> = Vec::new();
        let mut estimates: HashMap<&str, Estimate> = HashMap::new();
        let mut gone: HashSet<&str> = HashSet::new();
        for list in &raw.lists {
            let ids: Vec<String> = list.members.iter().map(|m| m.issue_id.clone()).collect();
            for member in &list.members {
                if member.unavailable {
                    gone.insert(member.issue_id.as_str());
                }
                estimates
                    .entry(member.issue_id.as_str())
                    .or_insert_with(|| estimate(member.estimate_state, member.estimate));
            }
            match list.sprint_id {
                Some(id) => {
                    if let Some(at) = sprints.iter().position(|s| s.id == u64::from(id)) {
                        members[at] = ids;
                    }
                }
                None => backlog = ids,
            }
        }
        // One copy of each issue: the best source wins. An issue that Jira says is not available is none.
        let mut best: HashMap<&str, usize> = HashMap::new();
        for (at, issue) in raw.issues.iter().enumerate() {
            if gone.contains(issue.id.as_str()) {
                continue;
            }
            match best.get(issue.id.as_str()) {
                Some(&old) if rank(raw.issues[old].source) <= rank(issue.source) => {}
                _ => {
                    best.insert(issue.id.as_str(), at);
                }
            }
        }
        let mut chosen: Vec<usize> = best.values().copied().collect();
        chosen.sort_unstable();
        let blocks = blocks(data, &chosen, &gone);
        let mut issues = Vec::with_capacity(chosen.len());
        let mut assignee_ids = HashMap::new();
        let mut people = HashMap::new();
        // Two issues can name one person differently: the copy that changed last names the group.
        let mut newest: HashMap<String, (Option<&str>, Group)> = HashMap::new();
        for (place, &at) in chosen.iter().enumerate() {
            let issue = &raw.issues[at];
            let not_known = |bit: u8| issue.unknown_fields & u32::from(bit) != 0;
            let assignee = if issue.partial || not_known(unknown::ASSIGNEE) {
                Assignee::Unknown
            } else {
                match (&issue.assignee_name, &issue.assignee_account_id) {
                    (Some(name), _) => Assignee::Named(name.clone()),
                    (None, Some(_)) => Assignee::Unknown,
                    (None, None) => Assignee::Unassigned,
                }
            };
            let person = groups::assignee(
                data.account_id.as_deref(),
                issue.assignee_account_id.as_deref(),
                issue.assignee_name.as_deref(),
                issue.partial || not_known(unknown::ASSIGNEE),
            );
            let updated = issue.updated.as_deref();
            let named = newest
                .entry(person.id.clone())
                .or_insert_with(|| (updated, person.clone()));
            if updated > named.0 {
                *named = (updated, person.clone());
            }
            people.insert(issue.id.clone(), person);
            if let Some(account) = &issue.assignee_account_id {
                assignee_ids.insert(issue.id.clone(), account.clone());
            }
            issues.push(AgileIssue {
                id: issue.id.clone(),
                key: issue.key.clone(),
                title: issue.summary.clone().unwrap_or_default(),
                status_id: issue.status_id.clone(),
                status_name: issue.status_name.clone(),
                status_category: issue.status_category.clone(),
                type_level: issue.type_level,
                parent: issue.parent_id.clone(),
                parent_unavailable: issue
                    .parent_id
                    .as_ref()
                    .is_some_and(|parent| data.parent_unavailable.contains(parent)),
                assignee,
                labels: issue.labels.clone(),
                due: issue.due_date.as_deref().and_then(day),
                // A `partial` issue has only what a child named: an empty field there is not "none".
                due_known: !not_known(unknown::DUE)
                    && !issue.partial
                    && (issue.due_date.is_none()
                        || issue.due_date.as_deref().and_then(day).is_some()),
                labels_known: !not_known(unknown::LABELS) && !issue.partial,
                labels_note: None,
                estimate: estimates
                    .get(issue.id.as_str())
                    .copied()
                    .unwrap_or(Estimate::Absent),
                blockers: blocks[place].clone(),
                pulls: crate::pull_summary::from_columns(
                    issue.pr_state.as_deref(),
                    issue.pr_count.map(i64::from),
                    issue.pr_open.map(i64::from),
                ),
                status_note: None,
                reopened: false,
                assignee_note: None,
                move_note: None,
                move_waiting: false,
                move_waiting_to: Vec::new(),
                lane_status_id: None,
            });
        }
        for person in people.values_mut() {
            person.clone_from(&newest[&person.id].1);
        }
        let mut assembled = Assembled {
            settings,
            sprints,
            synced_members: members.clone(),
            synced_backlog: backlog.clone(),
            members,
            backlog,
            issues,
            assignee_ids,
            people,
            move_waiting: crate::agile::MoveWaiting::default(),
        };
        // Open changes: words, the assignee filter, and open moves in their new place (story
        // 8.10). Lanes, limits, totals and the order of the synced issues keep synced values. `board_started` is from the same snapshot as the rows, so a
        // failed or partial read (which never moves `synced_at`) or another board's read can never
        // end a `Done` move's words.
        if let Some(overlay) = &data.overlay {
            let board = data.raw.board.as_ref().map_or(u32::MAX, |board| board.id);
            let board_started = data
                .raw
                .board
                .as_ref()
                .and_then(|board| board.synced_at.as_deref())
                .and_then(crate::sync::clock::parse_stamp)
                .and_then(|at| {
                    at.duration_since(std::time::UNIX_EPOCH)
                        .ok()
                        .and_then(|d| i64::try_from(d.as_secs()).ok())
                });
            crate::agile::pending::apply(&mut assembled, overlay, board, board_started);
        }
        assembled
    }
}

/// A due day: `YYYY-MM-DD`, or the first ten characters of a longer date.
fn day(text: &str) -> Option<Day> {
    Day::parse(text.get(..10)?)
}

/// The blocked markers of the chosen issues, in their order. Every copy counts, the saved normal
/// one first: the index keeps the first entry of an ID, so the order below is the rule.
fn blocks(data: &ViewData, chosen: &[usize], gone: &HashSet<&str>) -> Vec<Block> {
    let raw = &data.raw;
    let mut known: Vec<IssueInput> = Vec::with_capacity(chosen.len() + data.ends.len());
    for &at in chosen {
        let issue = &raw.issues[at];
        known.push(IssueInput {
            id: issue.id.clone(),
            key: Some(issue.key.clone()),
            status_category: issue.status_category.clone(),
            start: None,
            due: None,
        });
    }
    let held: HashSet<&str> = chosen
        .iter()
        .map(|&at| raw.issues[at].id.as_str())
        .collect();
    for end in &data.ends {
        if !held.contains(end.id.as_str()) && !gone.contains(end.id.as_str()) {
            known.push(IssueInput {
                id: end.id.clone(),
                key: end.key.clone(),
                status_category: end.category.clone(),
                start: None,
                due: None,
            });
        }
    }
    let links: Vec<LinkInput> = raw
        .links
        .iter()
        .filter(|link| is_blocker_type(&link.type_name))
        .map(|link| {
            let (source, target) = if link.outgoing {
                (link.issue_id.clone(), link.other_id.clone())
            } else {
                (link.other_id.clone(), link.issue_id.clone())
            };
            LinkInput {
                id: link.link_id.clone(),
                type_name: link.type_name.clone(),
                source,
                target,
            }
        })
        .collect();
    if links.is_empty() {
        return vec![Block::default(); chosen.len()];
    }
    let index = BlockerIndex::build(&known, &links);
    chosen
        .iter()
        .map(|&at| {
            let issue = &raw.issues[at];
            index
                .report(&issue.id)
                .map_or_else(Block::default, |report| {
                    Block::of(&report, end_state_of(issue.status_category.as_deref()))
                })
        })
        .collect()
}
