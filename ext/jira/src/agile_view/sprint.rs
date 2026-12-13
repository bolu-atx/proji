//! Prepared Sprint (story 7.3). Like Planning: `prepare` reads the board in one transaction on a worker
//! thread and works the board out with `agile::board`. The answers after that come from memory: a card
//! by ID, a keyboard step (Rust's targets), the facts of an issue and the filter choices.
//!
//! The lanes are the board's columns, then the groups that hold cards (not in a column, status not
//! known, not saved). The header, the column limits and the totals use every card of the sprint: a
//! filter only hides cards.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::agile::assemble::Assembled;
use crate::agile::board::{Card, SelectedCard, SprintBoard, SprintInput};
use crate::agile::days::Times;
use crate::agile::filters;
use crate::agile::limits::LimitVerdict;
use crate::agile::sprints::{SprintList, SprintPick};
use crate::agile_view::facts::Copies;
use crate::agile_view::people;
use crate::agile_view::planning::ms_left;
use crate::agile_view::screen;
use crate::agile_view::wire::{
    BoardCard, BoardHeader, BoardLane, BoardScreen, BoardSprint, BoardStepKind, BoardStepRequest,
    BoardStepResult, IssueFacts, LaneKind, ScreenKind, SprintQuery, SprintRead, VerdictWire,
};
use crate::boards::SprintState;
use crate::day::Day;
use crate::store::boards::view::{ViewData, read_view};
use crate::store::{Store, StoreError};
use crate::sync::boards::CLOSED_SPRINTS;
use crate::sync::clock::Shown;
use crate::views::choices::ChoiceList;
use crate::views::filter::{FilterKind, Filters};
use crate::views::text::{Ctx, status_kind};

/// The sentence of a sprint with no issue.
pub const EMPTY_SPRINT: &str = "This sprint has no issues.";
/// The sentence of a filter that hides every card.
pub const NO_MATCH: &str = "No issue of this sprint matches the filters.";

/// Prepared Sprint.
#[derive(Debug, Clone)]
pub struct PreparedSprint {
    /// The number of this answer.
    pub id: u32,
    /// The board.
    pub board: u32,
    /// Today, when this was made. Another day makes it old.
    pub day: Day,
    /// What TSX gets with the answer.
    pub read: SprintRead,
    cards: HashMap<String, BoardCard>,
    /// The cards of each lane, with Rust's targets, by lane number.
    targets: HashMap<String, Card>,
    lanes: Vec<Vec<String>>,
    copies: Copies,
    assembled: Arc<Assembled>,
    members: Vec<String>,
    year: i32,
}

fn verdict(verdict: LimitVerdict) -> VerdictWire {
    match verdict {
        LimitVerdict::Passed => VerdictWire::Passed,
        LimitVerdict::Broken => VerdictWire::Broken,
        LimitVerdict::Unknown => VerdictWire::Unknown,
        LimitVerdict::NotChecked => VerdictWire::NotChecked,
    }
}

fn blank(
    id: u32,
    board: u32,
    state: BoardScreen,
    revision: u32,
    times: &Times,
    filters: &Filters,
) -> PreparedSprint {
    let read = SprintRead {
        prepared: id,
        revision,
        screen: state,
        sprints: Vec::new(),
        limit_text: None,
        notice: None,
        empty_text: None,
        sprint: None,
        header: None,
        lanes: Vec::new(),
        filters: filters::info(filters, &[], &[], &HashMap::new()),
        selected: None,
        selected_issue: None,
        selected_lane: None,
        selected_index: None,
        day_ends_in_ms: ms_left(times),
    };
    PreparedSprint {
        id,
        board,
        day: times.today(),
        read,
        cards: HashMap::new(),
        targets: HashMap::new(),
        lanes: Vec::new(),
        copies: Copies::default(),
        assembled: Arc::new(Assembled {
            settings: crate::agile::BoardSettings {
                columns: Vec::new(),
                constraint: None,
                estimation: crate::boards::Estimation {
                    kind: crate::boards::EstimationType::None,
                    field_id: None,
                    field_name: None,
                },
            },
            sprints: Vec::new(),
            members: Vec::new(),
            backlog: Vec::new(),
            issues: Vec::new(),
            assignee_ids: HashMap::new(),
            people: HashMap::new(),
            // A board that shows no board has no open move to guard either.
            move_waiting: crate::agile::MoveWaiting::default(),
            synced_members: Vec::new(),
            synced_backlog: Vec::new(),
        }),
        members: Vec::new(),
        year: times.this_year(),
    }
}

/// Reads and prepares Sprint. Blocking.
pub fn prepare(
    store: &Store,
    query: &SprintQuery,
    times: &Times,
    shown: &Shown,
    id: u32,
) -> Result<PreparedSprint, StoreError> {
    let data = read_view(store, query.board)?;
    Ok(build(&data, query, times, shown, id))
}

fn sidebar(list: &SprintList, sprints: &[crate::boards::Sprint]) -> Vec<BoardSprint> {
    list.items
        .iter()
        .map(|item| BoardSprint {
            id: u32::try_from(item.id).unwrap_or(u32::MAX),
            title: item.title.clone(),
            state_text: item.state_text.clone(),
            dates_text: item.dates_text.clone(),
            current: item.current,
            active: sprints
                .iter()
                .any(|sprint| sprint.id == item.id && matches!(sprint.state, SprintState::Active)),
            name: item.name.clone(),
        })
        .collect()
}

/// Prepares Sprint from one read. Pure.
pub fn build(
    data: &ViewData,
    query: &SprintQuery,
    times: &Times,
    shown: &Shown,
    id: u32,
) -> PreparedSprint {
    let state = screen::screen(query.board, data.raw.board.as_ref(), shown);
    if state.kind != ScreenKind::Ready {
        return blank(
            id,
            query.board,
            state,
            data.raw.revision,
            times,
            &query.filters,
        );
    }
    let assembled = Arc::new(Assembled::new(data));
    let list = SprintPick {
        sprints: assembled.sprints.clone(),
        current: query.current.map(u64::from),
        last_active: query.last_active.map(u64::from),
        closed_limit_text: data.raw.closed_more.then(|| {
            format!("Only the newest {CLOSED_SPRINTS} closed sprints are synced. Older ones are not shown.")
        }),
        times: times.clone(),
    }
    .build();
    let sprints = sidebar(&list, &assembled.sprints);
    let copies = Copies::new(&data.raw.issues);
    let year = times.this_year();
    let mut read = SprintRead {
        prepared: id,
        revision: data.raw.revision,
        screen: state,
        sprints,
        limit_text: list.limit_text.clone(),
        notice: (!list.notice.is_empty()).then(|| list.notice.clone()),
        empty_text: None,
        sprint: None,
        header: None,
        lanes: Vec::new(),
        filters: filters::info(&query.filters, &[], &[], &HashMap::new()),
        selected: None,
        selected_issue: None,
        selected_lane: None,
        selected_index: None,
        day_ends_in_ms: ms_left(times),
    };
    let Some(sprint) = list.chosen else {
        return PreparedSprint {
            id,
            board: query.board,
            day: times.today(),
            read,
            cards: HashMap::new(),
            targets: HashMap::new(),
            lanes: Vec::new(),
            copies,
            assembled,
            members: Vec::new(),
            year,
        };
    };
    let at = assembled.sprints.iter().position(|one| one.id == sprint.id);
    let members: Vec<String> = at.map_or_else(Vec::new, |at| assembled.members[at].clone());
    let matching = filters::matching(
        &members,
        &assembled.issues,
        &assembled.assignee_ids,
        &query.filters,
    );
    read.filters = filters::info(
        &query.filters,
        &members,
        &assembled.issues,
        &assembled.assignee_ids,
    );
    let input = SprintInput {
        board: assembled.settings.clone(),
        sprint: sprint.clone(),
        members: members.clone(),
        issues: assembled.issues.clone(),
        selected: match (&query.selected, query.selected_lane, query.selected_index) {
            (Some(id), Some(lane), Some(index)) => Some(SelectedCard {
                id: id.clone(),
                lane: lane as usize,
                index: index as usize,
            }),
            (Some(id), _, _) => Some(SelectedCard {
                id: id.clone(),
                lane: 0,
                index: 0,
            }),
            _ => None,
        },
        matching,
        people: query.by_person.then(|| assembled.people.clone()),
        times: times.clone(),
    };
    // The cards follow open moves (story 8.10). The header and the column numbers are what Jira
    // last said: they come from a board of the synced members, and say so when they differ.
    let synced: Vec<String> = at.map_or_else(Vec::new, |at| assembled.synced_members[at].clone());
    // An open status change puts its card in another lane: the numbers are the synced ones then too.
    let lanes_moved = assembled.issues.iter().any(|one| {
        one.lane_status_id.is_some()
            && one.lane_status_id != one.status_id
            && members.contains(&one.id)
    });
    let differs = lanes_moved || {
        let shown: HashSet<&str> = members.iter().map(String::as_str).collect();
        let before: HashSet<&str> = synced.iter().map(String::as_str).collect();
        shown != before
    };
    let mut board = SprintBoard::build(input.clone());
    if differs {
        let mut issues = input.issues.clone();
        for one in &mut issues {
            one.lane_status_id = None;
        }
        let numbers = SprintBoard::build(SprintInput {
            members: synced,
            issues,
            ..input
        });
        board.take_totals(numbers);
    }
    let status_of: HashMap<&str, Option<&str>> = assembled
        .issues
        .iter()
        .map(|issue| (issue.id.as_str(), issue.status_category.as_deref()))
        .collect();
    let mut cards: HashMap<String, BoardCard> = HashMap::new();
    let mut targets: HashMap<String, Card> = HashMap::new();
    let mut lanes: Vec<BoardLane> = Vec::new();
    let mut lane_cards: Vec<Vec<String>> = Vec::new();
    let mut add = |lane: &mut BoardLane, list: &[Card]| {
        for card in list {
            let unavailable = card.key.is_empty();
            cards.insert(
                card.id.clone(),
                BoardCard {
                    id: card.id.clone(),
                    issue_id: (!unavailable).then(|| card.id.clone()),
                    stale: false,
                    key: card.key.clone(),
                    title: card.title.clone(),
                    status: card.status.clone(),
                    status_kind: status_kind(status_of.get(card.id.as_str()).copied().flatten()),
                    blocked: card.blocked.clone(),
                    blocked_unknown: card.blocked_unknown.clone(),
                    blocking: card.blocking.clone(),
                    pulls: card.pulls.clone(),
                    epic: card.epic.clone(),
                    points: card.points.clone(),
                    assignee: card.assignee.clone(),
                    fields: card.fields.clone(),
                    unavailable,
                    move_note: card.move_note.clone(),
                    lane: u32::try_from(card.lane).unwrap_or(u32::MAX),
                    place: u32::try_from(card.place).unwrap_or(u32::MAX),
                    name: card.name.clone(),
                },
            );
            targets.insert(card.id.clone(), card.clone());
            lane.cards.push(card.id.clone());
        }
    };
    for column in &board.columns {
        let mut lane = BoardLane {
            lane: u32::try_from(column.index).unwrap_or(u32::MAX),
            kind: LaneKind::Column,
            id: column.index.to_string(),
            status_ids: column.status_ids.clone(),
            title: column.name.clone(),
            note: None,
            count_text: column.count_text.clone(),
            limit_text: column.limit_text.clone(),
            verdict: verdict(column.limit_verdict),
            warning: column.limit_warning.clone(),
            name: column.name_text.clone(),
            cards: Vec::new(),
            items: Vec::new(),
            people: Vec::new(),
        };
        add(&mut lane, &column.cards);
        lane_cards.push(lane.cards.clone());
        lanes.push(lane);
    }
    let first = board.columns.len();
    for (offset, (group, kind)) in [
        (&board.unmapped, LaneKind::Unmapped),
        (&board.unknown, LaneKind::Unknown),
        (&board.unavailable, LaneKind::Unavailable),
    ]
    .into_iter()
    .enumerate()
    {
        if group.count == 0 {
            continue;
        }
        let mut lane = BoardLane {
            lane: u32::try_from(first + offset).unwrap_or(u32::MAX),
            kind,
            id: group.id.clone(),
            status_ids: Vec::new(),
            title: group.title.clone(),
            note: Some(group.note.clone()),
            count_text: group.count_text.clone(),
            limit_text: String::new(),
            verdict: VerdictWire::NotChecked,
            warning: None,
            name: group.name.clone(),
            cards: Vec::new(),
            items: Vec::new(),
            people: Vec::new(),
        };
        add(&mut lane, &group.cards);
        lane_cards.push(lane.cards.clone());
        lanes.push(lane);
    }
    for lane in &mut lanes {
        if !query.by_person {
            lane.items = lane.cards.clone();
            continue;
        }
        (lane.items, lane.people) = people::of_lane(&lane.id, &lane.cards, &assembled.people);
        let mut title = "";
        for id in &lane.items {
            if let Some(heading) = lane.people.iter().find(|heading| heading.id == *id) {
                title = &heading.person.title;
            } else if let Some(card) = cards.get_mut(id) {
                card.name = people::spoken(&card.name, title);
            }
        }
    }
    let shown_cards: usize = lanes.iter().map(|lane| lane.cards.len()).sum();
    read.empty_text = if members.is_empty() {
        Some(EMPTY_SPRINT.to_owned())
    } else if shown_cards == 0 {
        Some(NO_MATCH.to_owned())
    } else {
        None
    };
    let header = &board.header;
    read.header = Some(BoardHeader {
        title: board.title.clone(),
        dates_text: header.dates_text.clone(),
        days_left_text: header.days_left_text.clone(),
        points_text: header.points_text.clone(),
        blocked_text: header.blocked_text.clone(),
        closed_warning: header.closed_warning.clone(),
        not_available_text: header.not_available_text.clone(),
        name: header.name.clone(),
    });
    read.sprint = Some(u32::try_from(sprint.id).unwrap_or(u32::MAX));
    read.selected = board.selected.id.clone();
    read.selected_issue = board
        .selected
        .id
        .as_ref()
        .and_then(|card| cards.get(card)?.issue_id.clone());
    read.selected_lane = board
        .selected
        .lane
        .map(|lane| u32::try_from(lane).unwrap_or(u32::MAX));
    read.selected_index = board
        .selected
        .index
        .map(|at| u32::try_from(at).unwrap_or(u32::MAX));
    read.lanes = lanes;
    PreparedSprint {
        id,
        board: query.board,
        day: times.today(),
        read,
        cards,
        targets,
        lanes: lane_cards,
        copies,
        assembled,
        members,
        year,
    }
}

impl PreparedSprint {
    /// One card, from memory. `today` makes it stale when the day has changed.
    pub fn card(&self, id: &str, today: Day) -> Option<BoardCard> {
        let mut card = self.cards.get(id)?.clone();
        card.stale = today != self.day;
        Some(card)
    }

    /// The facts of one issue.
    pub fn facts(&self, issue: &str) -> Option<IssueFacts> {
        self.copies.facts(issue, &Ctx { year: self.year })
    }

    fn at(&self, id: &str) -> BoardStepResult {
        match self.cards.get(id) {
            Some(card) => BoardStepResult {
                stale: false,
                select: Some(id.to_owned()),
                issue_id: card.issue_id.clone(),
                index: Some(card.place),
                lane: Some(card.lane),
                toggle: None,
            },
            None => none(),
        }
    }

    /// What a key does: the card's own targets (`agile::nav`) decide, so a filter and the lanes agree.
    pub fn step(&self, request: &BoardStepRequest) -> BoardStepResult {
        let first = || self.lanes.iter().find_map(|lane| lane.first());
        let current = request
            .selected
            .as_ref()
            .and_then(|id| self.targets.get(id));
        let go = |id: Option<&String>| id.map_or_else(none, |id| self.at(id));
        match request.kind {
            BoardStepKind::First => go(first()),
            BoardStepKind::Last => go(self.lanes.iter().rev().find_map(|lane| lane.last())),
            BoardStepKind::Locate => request
                .issue
                .as_ref()
                .filter(|id| self.cards.contains_key(*id))
                .map_or_else(none, |id| self.at(id)),
            _ => match current {
                None => go(first()),
                Some(card) => match request.kind {
                    BoardStepKind::Next => go(card.next.as_ref()),
                    BoardStepKind::Previous => go(card.previous.as_ref()),
                    BoardStepKind::Right => go(card.next_lane.as_ref()),
                    BoardStepKind::Left => go(card.previous_lane.as_ref()),
                    _ => none(),
                },
            },
        }
    }

    /// The choices of one filter type.
    pub fn choices(&self, kind: FilterKind, selected: &[String], text: &str) -> ChoiceList {
        filters::choices(
            self.read.revision,
            kind,
            selected,
            text,
            &self.members,
            &self.assembled.issues,
            &self.assembled.assignee_ids,
        )
    }
}

fn none() -> BoardStepResult {
    BoardStepResult {
        stale: false,
        select: None,
        issue_id: None,
        index: None,
        lane: None,
        toggle: None,
    }
}

/// The answer when the store is not open: a board that is not saved.
pub fn closed(
    times: &Times,
    shown: &Shown,
    board: u32,
    filters: &Filters,
    id: u32,
) -> PreparedSprint {
    blank(
        id,
        board,
        screen::screen(board, None, shown),
        0,
        times,
        filters,
    )
}
