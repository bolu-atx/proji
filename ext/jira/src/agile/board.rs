//! The Sprint board (story 7.3, `docs/views.md`, "Sprint").
//!
//! - The lanes are the board's columns in the board's order, also the ones with
//!   no statuses, then the issues whose status is mapped to no column, then the
//!   issues whose status is not known, then the issues that are not saved. The
//!   last two groups are separate because they mean different things: an
//!   unmapped status is known, and an unknown one is not known to be
//!   unmapped.
//! - The cards of a lane keep the sprint's order.
//! - A column's limit is checked against every card of that column, so a filter
//!   never changes a verdict. The board's constraint type decides what counts.
//! - With a filter on (`SprintInput::matching`), only the matching cards show, in the lanes and in
//!   the keyboard targets. The limits, the header and the totals still use every card.
//! - Each card has the keyboard targets of `nav`, and the selection follows the
//!   selected card by ID before it picks a nearby one.
//! - An issue is done by Jira's status category, not by its column, as in the epic progress. The header
//!   says how many issues have a category that is not known.
//! - Points and blocked counts cover the saved issues of the sprint. An issue
//!   that is not saved has nothing known about it, so the header says how many
//!   there are instead of counting them as missing estimates.

use super::fields::{self, BoardFields};
use std::collections::{HashMap, HashSet};

use crate::agile::LimitVerdict;
use crate::agile::columns::Place;
use crate::agile::days::Times;
use crate::agile::header::{self, Header};
use crate::agile::index::Index;
use crate::agile::limits::{self, Limit};
use crate::agile::nav;
use crate::agile::text::{self, NOT_AVAILABLE, NOT_AVAILABLE_NAME};
use crate::agile::{AgileIssue, BoardSettings};
use crate::blockers::BlockedState;
use crate::boards::Sprint;
use crate::boards::issues::Estimate;
use crate::views::StatusKind;
use crate::views::blocks::Marker;
use crate::views::groups::Group;
use crate::views::text::{issues, status_kind};

/// A card that was selected when the board was last read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectedCard {
    /// The card's issue ID.
    pub id: String,
    /// The lane it was in: a column's index, then the unmapped, unknown and
    /// not-available groups (see [`SprintBoard::lanes`]).
    pub lane: usize,
    /// Its place in that lane.
    pub index: usize,
}

/// What to select after a read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardSelection {
    /// The card to select, if the board has a card at all.
    pub id: Option<String>,
    /// Its lane.
    pub lane: Option<usize>,
    /// Its place in that lane.
    pub index: Option<usize>,
}

/// One card of the board.
#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    /// Jira's issue ID. It never changes.
    pub id: String,
    /// The issue key, or empty for an issue that is not available.
    pub key: String,
    /// The title, or `Not available`.
    pub title: String,
    /// The status name, or empty for an issue that is not available.
    pub status: String,
    /// The assignee, due date and labels, shown if a person chose them.
    pub fields: BoardFields,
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
    /// The assignee, `Unassigned` or `Assignee not known`. Empty for an issue
    /// that is not available.
    pub assignee: String,
    /// The move words, if an open move shows on this card. Its lane is from its synced status; an
    /// open move out of the sprint takes the card off this board, and one into it adds it (story 8.10).
    pub move_note: Option<String>,
    /// The lane: a column's index, then the groups after the columns.
    pub lane: usize,
    /// The card's place in its lane.
    pub place: usize,
    /// The next card in the lane.
    pub next: Option<String>,
    /// The previous card in the lane.
    pub previous: Option<String>,
    /// The card in the next lane that is not empty, at this place or its last.
    pub next_lane: Option<String>,
    /// The card in the previous lane that is not empty.
    pub previous_lane: Option<String>,
    /// The name a screen reader says.
    pub name: String,
}

/// One column of the board.
#[derive(Debug, Clone, PartialEq)]
pub struct ColumnView {
    /// Its index in the board's order.
    pub index: usize,
    /// The column's name.
    pub name: String,
    /// The status IDs of this column, for `columnMoves`. The lane keeps them so TSX can ask which
    /// of its statuses this issue may move to.
    pub status_ids: Vec<String>,
    /// The cards, in the sprint's order.
    pub cards: Vec<Card>,
    /// The number of cards that show. While an open move takes a card in or out of the sprint it is
    /// the synced number instead, with the note (`SprintBoard::take_totals`).
    pub count: usize,
    /// The number of cards of the column, also the ones that a filter hides.
    pub total: usize,
    /// `1 issue` or `3 issues`, and `2 of 5 issues` with a filter on.
    pub count_text: String,
    /// `Min 2, max 4`, or empty when the column has no limit.
    pub limit_text: String,
    /// What the limits say.
    pub limit_verdict: LimitVerdict,
    /// The warning when a limit is broken or may be.
    pub limit_warning: Option<String>,
    /// The name a screen reader says for the column.
    pub name_text: String,
}

/// The issues that are not in a column: unmapped, unknown or not saved.
#[derive(Debug, Clone, PartialEq)]
pub struct CardGroup {
    /// `unmapped`, `unknown` or `unavailable`. It never changes.
    pub id: String,
    /// The group's title.
    pub title: String,
    /// Why the group exists, in words.
    pub note: String,
    /// The cards, in the sprint's order.
    pub cards: Vec<Card>,
    /// The number of cards that show. While an open move takes a card in or out of the sprint it is
    /// the synced number instead, with the note (`SprintBoard::take_totals`).
    pub count: usize,
    /// The number of cards of the group, also the ones that a filter hides.
    pub total: usize,
    /// `1 issue` or `3 issues`, and `2 of 5 issues` with a filter on.
    pub count_text: String,
    /// The name a screen reader says for the group.
    pub name: String,
}

/// Everything the Sprint board reads, as plain data.
#[derive(Debug, Clone)]
pub struct SprintInput {
    /// The board's settings.
    pub board: BoardSettings,
    /// The sprint that shows.
    pub sprint: Sprint,
    /// The sprint's issue IDs, in Jira's order.
    pub members: Vec<String>,
    /// Every issue the rules may read: the members and every parent that an epic
    /// chain reaches.
    pub issues: Vec<AgileIssue>,
    /// The card that was selected, if any.
    pub selected: Option<SelectedCard>,
    /// The IDs that match the filter. `None` when no filter is on.
    pub matching: Option<Vec<String>>,
    /// The person's group of each saved issue, to put the cards of each lane under people (story
    /// 7.7). An issue that is not in it comes last. `None` keeps the sprint's order.
    pub people: Option<HashMap<String, Group>>,
    /// The current moment and the time zone.
    pub times: Times,
}

/// The Sprint board, worked out once.
#[derive(Debug, Clone, PartialEq)]
pub struct SprintBoard {
    /// The sprint's ID.
    pub sprint_id: u64,
    /// The sprint's name.
    pub title: String,
    /// The header.
    pub header: Header,
    /// The board's columns, in the board's order.
    pub columns: Vec<ColumnView>,
    /// The issues whose status is in no column.
    pub unmapped: CardGroup,
    /// The issues whose status is not known.
    pub unknown: CardGroup,
    /// The issues on the sprint that are not saved.
    pub unavailable: CardGroup,
    /// How many lanes the board has: its columns, then the three groups. A
    /// card's lane is one of these.
    pub lanes: usize,
    /// What to select.
    pub selected: BoardSelection,
}

impl SprintBoard {
    /// Takes the header numbers and the column numbers of `synced`, the same board built from the
    /// members that Jira last said, and says that they are from the last sync (story 8.10). The
    /// cards stay this board's: open moves put them in or out of the sprint.
    pub fn take_totals(&mut self, synced: SprintBoard) {
        let note = crate::agile::planning::TOTALS_FROM_SYNC;
        self.header.points = synced.header.points;
        self.header.points_text = format!("{} · {note}", synced.header.points_text);
        self.header.blocked_text = synced.header.blocked_text;
        // What a screen reader says has the same numbers and the note.
        self.header.name = format!("{}, {note}", synced.header.name);
        self.header.not_available_text = synced.header.not_available_text;
        for (column, numbers) in self.columns.iter_mut().zip(synced.columns) {
            column.name_text = numbers.name_text;
            column.count = numbers.count;
            column.total = numbers.total;
            column.count_text = numbers.count_text;
            column.limit_text = numbers.limit_text;
            column.limit_verdict = numbers.limit_verdict;
            column.limit_warning = numbers.limit_warning;
        }
    }

    /// Builds the board. Every step is linear in the sprint's issues.
    pub fn build(input: SprintInput) -> SprintBoard {
        let SprintInput {
            board,
            sprint,
            members,
            issues: all_issues,
            selected,
            matching,
            people,
            times,
        } = input;
        let matches: Option<HashSet<&str>> = matching
            .as_ref()
            .map(|ids| ids.iter().map(String::as_str).collect());
        let filtered = matches.is_some();
        let shows = |id: &str| matches.as_ref().is_none_or(|set| set.contains(id));
        let index = Index::new(&board, &all_issues, &times);
        let columns = index.columns();
        let column_count = columns.all().len();
        // The number of cards of each lane before the filter: columns, then the three groups.
        let mut totals: Vec<usize> = vec![0; column_count + 3];
        let mut lanes: Vec<Vec<Card>> = vec![Vec::new(); column_count];
        let mut levels: Vec<Vec<Option<i32>>> = vec![Vec::new(); column_count];
        let mut unmapped: Vec<Card> = Vec::new();
        let mut unknown: Vec<Card> = Vec::new();
        let mut unavailable: Vec<Card> = Vec::new();
        let mut seen: HashSet<&str> = HashSet::new();
        let mut done: Vec<Estimate> = Vec::new();
        let mut all: Vec<Estimate> = Vec::new();
        let mut status_unknown = 0usize;
        let mut blocked = 0usize;
        let mut blocked_unknown = 0usize;
        for id in &members {
            if !seen.insert(id.as_str()) {
                continue;
            }
            let Some((at, issue)) = index.find(id) else {
                totals[column_count + 2] += 1;
                // An issue that is not saved matches no filter: nothing about it is known.
                if !filtered {
                    unavailable.push(unavailable_card(id));
                }
                continue;
            };
            all.push(issue.estimate);
            match status_kind(issue.status_category.as_deref()) {
                StatusKind::Done => done.push(issue.estimate),
                StatusKind::Unknown => status_unknown += 1,
                StatusKind::Todo | StatusKind::Progress => {}
            }
            match issue.blockers.state() {
                BlockedState::Blocked => blocked += 1,
                BlockedState::Unknown => blocked_unknown += 1,
                BlockedState::Clear => {}
            }
            let show = shows(id);
            // An open status change shows the card in its new lane (story 8.10).
            let lane_status = issue
                .lane_status_id
                .as_deref()
                .or(issue.status_id.as_deref());
            match columns.place(lane_status) {
                Place::Column(lane) => {
                    levels[lane].push(issue.type_level);
                    totals[lane] += 1;
                    if show {
                        lanes[lane].push(card(&index, at, issue));
                    }
                }
                Place::Unmapped => {
                    totals[column_count] += 1;
                    if show {
                        unmapped.push(card(&index, at, issue));
                    }
                }
                Place::Unknown => {
                    totals[column_count + 1] += 1;
                    if show {
                        unknown.push(card(&index, at, issue));
                    }
                }
            }
        }
        let unavailable_count = totals[column_count + 2];
        let mut all_lanes = lanes;
        all_lanes.push(unmapped);
        all_lanes.push(unknown);
        all_lanes.push(unavailable);
        // Before the places and the targets, so that the keys follow what shows. The sort is stable:
        // under a person the cards keep the sprint's order.
        if let Some(people) = &people {
            for lane in &mut all_lanes {
                lane.sort_by_cached_key(|card| {
                    let person = people.get(&card.id).cloned();
                    (person.is_none(), person)
                });
            }
        }
        nav::assign(&mut all_lanes);
        let selection = nav::select(&all_lanes, selected.as_ref());
        let mut next = all_lanes.into_iter();
        let mut views = Vec::with_capacity(column_count);
        for (at, levels) in levels.into_iter().enumerate() {
            let cards = next.next().unwrap_or_default();
            let column = &index.columns().all()[at];
            let limit = limits::check(column, board.constraint.as_ref(), &levels);
            let count = cards.len();
            let total = totals[at];
            let count_text = counted(count, total, filtered);
            let name_text = column_name(&column.name, &count_text, &limit);
            views.push(ColumnView {
                index: at,
                name: column.name.clone(),
                status_ids: column.status_ids.clone(),
                cards,
                count,
                total,
                count_text,
                limit_text: limit.text,
                limit_verdict: limit.verdict,
                limit_warning: limit.warning,
                name_text,
            });
        }
        let unmapped = group(
            "unmapped",
            "Not in a column",
            "These issues' status is not mapped to a column on this board.",
            next.next().unwrap_or_default(),
            (totals[column_count], filtered),
        );
        let unknown = group(
            "unknown",
            "Status not known",
            "These issues' status is not known, so they are not known to be in a column.",
            next.next().unwrap_or_default(),
            (totals[column_count + 1], filtered),
        );
        let unavailable = group(
            "unavailable",
            NOT_AVAILABLE,
            "These issues are on the sprint but are not saved, so nothing else is known about them.",
            next.next().unwrap_or_default(),
            (totals[column_count + 2], filtered),
        );
        let dates = index
            .times()
            .dates(sprint.start.as_deref(), sprint.end.as_deref());
        let header = header::build(header::Facts {
            sprint: &sprint,
            dates,
            done,
            all,
            status_unknown,
            blocked,
            blocked_unknown,
            unavailable: unavailable_count,
            unit: index.unit().clone(),
            today: index.times().today(),
        });
        SprintBoard {
            sprint_id: sprint.id,
            title: sprint.name.clone(),
            header,
            columns: views,
            unmapped,
            unknown,
            unavailable,
            lanes: column_count + 3,
            selected: selection,
        }
    }
}

/// `3 issues`, and `2 of 5 issues` with a filter on.
fn counted(shown: usize, total: usize, filtered: bool) -> String {
    if filtered {
        format!("{shown} of {}", issues(total))
    } else {
        issues(total)
    }
}

/// One card of a saved issue.
fn card(index: &Index, at: usize, issue: &AgileIssue) -> Card {
    let epic = text::epic_title(index, at);
    let epic_name = text::epic_name(index, at);
    let points = index.unit().card_text(issue.estimate);
    let points_name = index.unit().access_text(issue.estimate);
    let assignee = text::assignee_of(issue);
    Card {
        id: issue.id.clone(),
        key: issue.key.clone(),
        title: issue.title.clone(),
        status: text::status_text(issue),
        fields: fields::of(issue, index.this_year()),
        blocked: issue.blockers.blocked.clone(),
        blocked_unknown: issue.blockers.unknown.clone(),
        blocking: issue.blockers.blocking.clone(),
        pulls: crate::pull_mark::mark(issue.pulls),
        epic,
        points,
        assignee: assignee.clone(),
        move_note: issue.move_note.clone(),
        lane: 0,
        place: 0,
        next: None,
        previous: None,
        next_lane: None,
        previous_lane: None,
        name: text::card_name(issue, &epic_name, points_name.as_deref(), &assignee),
    }
}

/// One card for an issue on the sprint that is not saved.
fn unavailable_card(id: &str) -> Card {
    Card {
        id: id.to_owned(),
        key: String::new(),
        title: NOT_AVAILABLE.to_owned(),
        status: String::new(),
        fields: BoardFields::default(),
        blocked: None,
        blocked_unknown: None,
        blocking: None,
        pulls: None,
        epic: String::new(),
        points: None,
        assignee: String::new(),
        move_note: None,
        lane: 0,
        place: 0,
        next: None,
        previous: None,
        next_lane: None,
        previous_lane: None,
        name: NOT_AVAILABLE_NAME.to_owned(),
    }
}

/// One group of cards that are not in a column.
fn group(
    id: &str,
    title: &str,
    note: &str,
    cards: Vec<Card>,
    (total, filtered): (usize, bool),
) -> CardGroup {
    let count = cards.len();
    let count_text = counted(count, total, filtered);
    CardGroup {
        id: id.to_owned(),
        title: title.to_owned(),
        note: note.to_owned(),
        cards,
        count,
        total,
        count_text: count_text.clone(),
        name: format!("{title}. {count_text}. {note}"),
    }
}

/// The name a screen reader says for one column.
fn column_name(name: &str, count_text: &str, limit: &Limit) -> String {
    let mut text = format!("{name}. {count_text}");
    if !limit.text.is_empty() {
        text.push_str(&format!(". {}", limit.text));
    }
    if let Some(warning) = &limit.warning {
        text.push_str(&format!(". {warning}"));
    }
    text.push('.');
    text
}

#[cfg(test)]
#[path = "board_tests.rs"]
mod tests;
