//! Prepared Planning (story 7.2). `prepare` runs on a worker thread (`blocking`): it reads the board
//! in one transaction, works the groups out with `agile::planning`, and makes every item once. The
//! answers after that come from memory: an item by ID, a keyboard step, the facts of an issue and the
//! filter choices. Nothing here touches SQLite, the clock (only the `Times` it was given) or TSX.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::agile::assemble::Assembled;
use crate::agile::days::Times;
use crate::agile::filters;
use crate::agile::hide::{self, Hide};
use crate::agile::planning::{GroupKind, PlanGroup, Planning, PlanningInput};
use crate::agile_view::facts::Copies;
use crate::agile_view::people;
use crate::agile_view::screen;
use crate::agile_view::wire::{
    BoardEpic, BoardGroup, BoardRow, BoardScreen, BoardStepKind, BoardStepRequest, BoardStepResult,
    BoardStepToggle, GroupWire, IssueFacts, ItemKind, PlanItem, PlanningMove, PlanningMoveRequest,
    PlanningQuery, PlanningRead, ScreenKind,
};
use crate::day::Day;
use crate::store::boards::view::{ViewData, read_planning};
use crate::store::{Store, StoreError};
use crate::sync::clock::Shown;
use crate::views::choices::{ChoiceList, FilterInfo};
use crate::views::filter::Filters;
use crate::views::text::{Ctx, issues as issues_text, status_kind};

/// The sentence of an empty sprint.
pub const EMPTY_SPRINT: &str = "This sprint has no issues.";
/// The sentence of an empty backlog.
pub const EMPTY_BACKLOG: &str = "The backlog is empty.";
/// The sentence of a group that a filter empties.
pub const NO_MATCH: &str = "No issue of this group matches the filters.";
/// The sentence of a group that shows nothing only because its completed issues are hidden.
pub const ALL_HIDDEN: &str = "Only completed issues are here, and they are hidden.";
/// The same with a filter on.
pub const MATCHES_HIDDEN: &str = "Only completed issues match the filters, and they are hidden.";

/// One place in the flat list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Group(usize),
    Person,
    Row(usize, usize),
    Empty(usize),
}

/// Prepared Planning: the groups, the flat list of what shows, and what the answers need.
#[derive(Debug, Clone)]
pub struct PreparedPlanning {
    /// The number of this answer.
    pub id: u32,
    /// The board.
    pub board: u32,
    /// Today, when this was made. Another day makes it old.
    pub day: Day,
    /// What TSX gets with the answer.
    pub read: PlanningRead,
    pub(crate) planning: Planning,
    places: Vec<Place>,
    ids: Vec<String>,
    by_id: HashMap<String, usize>,
    by_issue: HashMap<String, usize>,
    items: HashMap<String, PlanItem>,
    copies: Copies,
    pub(crate) assembled: Arc<Assembled>,
    members: Vec<String>,
    year: i32,
}

fn wire_kind(kind: GroupKind) -> GroupWire {
    match kind {
        GroupKind::Active => GroupWire::Active,
        GroupKind::Future => GroupWire::Future,
        GroupKind::Backlog => GroupWire::Backlog,
    }
}

/// The place text for `moveIssues` from a group ID: `backlog` stays, `sprint:<ID>` becomes
/// `sprint-<ID>`. Planning shows only active sprints, future sprints and the backlog, so every
/// group can be a target and none is closed.
pub(crate) fn group_place(id: &str) -> String {
    id.strip_prefix("sprint:")
        .map_or_else(|| "backlog".to_owned(), |rest| format!("sprint-{rest}"))
}

fn empty_text(group: &PlanGroup) -> &'static str {
    if group.total == 0 {
        if group.kind == GroupKind::Backlog {
            EMPTY_BACKLOG
        } else {
            EMPTY_SPRINT
        }
    } else if group.hidden > 0 && group.count == group.total {
        ALL_HIDDEN
    } else if group.hidden > 0 {
        MATCHES_HIDDEN
    } else {
        NO_MATCH
    }
}

/// A line that only says something. The keys skip it, and it cannot be selected.
fn sentence(id: String, text: String) -> PlanItem {
    PlanItem {
        id,
        kind: ItemKind::Empty,
        stale: false,
        issue_id: None,
        group: None,
        person: None,
        row: None,
        text: Some(text),
    }
}

/// Everything the answers need that is not a read.
fn day_ends_in_ms(times: &Times) -> f64 {
    let now = times
        .now
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64);
    let offset = i64::from((times.zone)(times.now)) * 1000;
    let into = (now + offset).rem_euclid(86_400_000);
    ((86_400_000 - into) as f64).max(1000.0)
}

/// The milliseconds until the day ends in the zone. Public for the Sprint view.
pub fn ms_left(times: &Times) -> f64 {
    day_ends_in_ms(times)
}

/// The plain input of the screen of a board that shows no board.
fn blank(
    id: u32,
    board: u32,
    shown_screen: BoardScreen,
    revision: u32,
    times: &Times,
    filters: &Filters,
) -> PreparedPlanning {
    let read = PlanningRead {
        prepared: id,
        revision,
        screen: shown_screen,
        items: Vec::new(),
        groups: Vec::new(),
        epics: Vec::new(),
        epics_hidden: None,
        filters: filters::info(filters, &[], &[], &HashMap::new()),
        rank_off: None,
        selected: None,
        selected_issue: None,
        selected_index: None,
        count_text: String::new(),
        day_ends_in_ms: day_ends_in_ms(times),
    };
    PreparedPlanning {
        id,
        board,
        day: times.today(),
        read,
        planning: Planning {
            groups: Vec::new(),
            epics: Vec::new(),
            epics_hidden: 0,
        },
        places: Vec::new(),
        ids: Vec::new(),
        by_id: HashMap::new(),
        by_issue: HashMap::new(),
        items: HashMap::new(),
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

/// Reads and prepares Planning. Blocking.
pub fn prepare(
    store: &Store,
    query: &PlanningQuery,
    times: &Times,
    shown: &Shown,
    id: u32,
) -> Result<PreparedPlanning, StoreError> {
    let data = read_planning(store, query.board)?;
    Ok(build(&data, query, times, shown, id))
}

/// Prepares Planning from one read. Pure.
pub fn build(
    data: &ViewData,
    query: &PlanningQuery,
    times: &Times,
    shown: &Shown,
    id: u32,
) -> PreparedPlanning {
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
    // Every issue of every group, once: what the filters and the sidebar count.
    let mut members: Vec<String> = Vec::new();
    let mut seen: HashSet<&str> = HashSet::new();
    let groups_of = assembled
        .sprints
        .iter()
        .zip(&assembled.members)
        .filter(|(sprint, _)| {
            matches!(
                sprint.state,
                crate::boards::SprintState::Active | crate::boards::SprintState::Future
            )
        })
        .flat_map(|(_, ids)| ids.iter())
        .chain(assembled.backlog.iter());
    for member in groups_of {
        if seen.insert(member.as_str()) {
            members.push(member.clone());
        }
    }
    let matching = filters::matching(
        &members,
        &assembled.issues,
        &assembled.assignee_ids,
        &query.filters,
    );
    let planning = Planning::build(PlanningInput {
        board: assembled.settings.clone(),
        sprints: assembled.sprints.clone(),
        members: assembled.members.clone(),
        backlog: assembled.backlog.clone(),
        synced_members: assembled.synced_members.clone(),
        synced_backlog: assembled.synced_backlog.clone(),
        issues: assembled.issues.clone(),
        below: data.below.clone(),
        older_missing: data.older_missing.clone(),
        matching: matching.clone(),
        collapsed: query.collapsed.clone(),
        hide: Hide {
            issues: query.hide_issues,
            epics: query.hide_epics,
            chosen: query.filters.epics.clone(),
        },
        times: times.clone(),
    });
    let copies = Copies::new(&data.raw.issues);
    let ctx = Ctx {
        year: times.this_year(),
    };
    let status_of: HashMap<&str, Option<&str>> = assembled
        .issues
        .iter()
        .map(|issue| (issue.id.as_str(), issue.status_category.as_deref()))
        .collect();
    let mut places = Vec::new();
    let mut ids = Vec::new();
    let mut items: HashMap<String, PlanItem> = HashMap::new();
    for (g, group) in planning.groups.iter().enumerate() {
        places.push(Place::Group(g));
        ids.push(group.id.clone());
        items.insert(
            group.id.clone(),
            PlanItem {
                id: group.id.clone(),
                kind: ItemKind::Group,
                stale: false,
                issue_id: None,
                group: Some(BoardGroup {
                    id: group.id.clone(),
                    place: group_place(&group.id),
                    kind: wire_kind(group.kind),
                    title: group.title.clone(),
                    meta_text: group.meta_text.clone(),
                    points_text: group.points.text.clone(),
                    collapsed: group.collapsed,
                    name: group.name.clone(),
                }),
                person: None,
                row: None,
                text: None,
            },
        );
        if group.collapsed {
            continue;
        }
        if group.rows.is_empty() {
            let empty = format!("empty:{}", group.id);
            places.push(Place::Empty(g));
            ids.push(empty.clone());
            items.insert(empty.clone(), sentence(empty, empty_text(group).to_owned()));
            continue;
        }
        // The places of the rows as they show: in Jira's order, or under the people.
        let mut order: Vec<(usize, Option<String>)> = Vec::new();
        let mut headings = HashMap::new();
        if query.by_person {
            for person in people::of(&group.id, &group.rows, &assembled.people) {
                let title = person.heading.title.clone();
                order.extend(person.rows.iter().map(|&r| (r, Some(title.clone()))));
                headings.insert(person.rows[0], person);
            }
        } else {
            order.extend((0..group.rows.len()).map(|r| (r, None)));
        }
        for (r, person) in order {
            let row = &group.rows[r];
            if let Some(heading) = headings.remove(&r) {
                places.push(Place::Person);
                ids.push(heading.id.clone());
                items.insert(
                    heading.id.clone(),
                    PlanItem {
                        id: heading.id,
                        kind: ItemKind::Person,
                        stale: false,
                        issue_id: None,
                        group: None,
                        person: Some(heading.heading),
                        row: None,
                        text: None,
                    },
                );
            }
            places.push(Place::Row(g, r));
            ids.push(row.id.clone());
            let issue_id = (!row.unavailable).then(|| row.issue_id.clone());
            items.insert(
                row.id.clone(),
                PlanItem {
                    id: row.id.clone(),
                    kind: ItemKind::Row,
                    stale: false,
                    issue_id,
                    group: None,
                    person: None,
                    row: Some(BoardRow {
                        id: row.id.clone(),
                        status: row.status.clone(),
                        status_kind: status_kind(
                            status_of.get(row.issue_id.as_str()).copied().flatten(),
                        ),
                        key: row.key.clone(),
                        fields: row.fields.clone(),
                        title: row.title.clone(),
                        blocked: row.blocked.clone(),
                        blocked_unknown: row.blocked_unknown.clone(),
                        blocking: row.blocking.clone(),
                        pulls: row.pulls.clone(),
                        epic: row.epic.clone(),
                        points: row.points.clone(),
                        unavailable: row.unavailable,
                        move_note: row.move_note.clone(),
                        name: match person {
                            Some(person) => people::spoken(&row.name, &person),
                            None => row.name.clone(),
                        },
                    }),
                    text: None,
                },
            );
        }
        if group.hidden > 0 {
            let note = format!("hidden:{}", group.id);
            places.push(Place::Empty(g));
            ids.push(note.clone());
            items.insert(note.clone(), sentence(note, hide::rows_note(group.hidden)));
        }
    }
    let by_id: HashMap<String, usize> = ids.iter().cloned().zip(0..).collect();
    let mut by_issue: HashMap<String, usize> = HashMap::new();
    for (at, place) in places.iter().enumerate() {
        if let Place::Row(g, r) = place {
            let row = &planning.groups[*g].rows[*r];
            if !row.unavailable {
                by_issue.entry(row.issue_id.clone()).or_insert(at);
            }
        }
    }
    let epics = planning
        .epics
        .iter()
        .map(|epic| BoardEpic {
            id: epic.id.clone(),
            filter: match epic.id.as_str() {
                "epic:unknown" => None,
                "epic:none" => Some("none".to_owned()),
                other => Some(other.to_owned()),
            },
            title: epic.title.clone(),
            key: epic.key.clone(),
            progress_text: epic.progress_text.clone(),
            note: epic.note.clone(),
            percent: (epic.done * 100)
                .checked_div(epic.total)
                .map_or(0, |share| u32::try_from(share).unwrap_or(100)),
            name: epic.name.clone(),
        })
        .collect();
    let selectable: Vec<bool> = places
        .iter()
        .map(|place| !matches!(place, Place::Empty(_) | Place::Person))
        .collect();
    let picked = pick(
        &ids,
        &selectable,
        query.selected.as_deref(),
        query.selected_index,
    );
    let selected_issue = picked.and_then(|at| items.get(&ids[at])?.issue_id.clone());
    let count_text = match &matching {
        Some(found) => format!("{} of {}", found.len(), issues_text(members.len())),
        None => issues_text(members.len()),
    };
    let read = PlanningRead {
        prepared: id,
        revision: data.raw.revision,
        screen: state,
        items: ids.clone(),
        groups: planning
            .groups
            .iter()
            .map(|group| group.id.clone())
            .collect(),
        epics,
        epics_hidden: hide::epics_text(planning.epics_hidden),
        filters: filters::info(
            &query.filters,
            &members,
            &assembled.issues,
            &assembled.assignee_ids,
        ),
        rank_off: query.by_person.then(|| people::RANK_OFF.to_owned()),
        selected: picked.map(|at| ids[at].clone()),
        selected_issue,
        selected_index: picked.map(|at| u32::try_from(at).unwrap_or(u32::MAX)),
        count_text,
        day_ends_in_ms: day_ends_in_ms(times),
    };
    PreparedPlanning {
        id,
        board: query.board,
        day: times.today(),
        read,
        planning,
        places,
        ids,
        by_id,
        by_issue,
        items,
        copies,
        assembled,
        members,
        year: ctx.year,
    }
}

/// The item to select after a read: the selected one if it still shows, else the nearest one that can
/// be selected (at its old place, or before it), else the first.
pub(crate) fn pick(
    ids: &[String],
    selectable: &[bool],
    selected: Option<&str>,
    hint: Option<u32>,
) -> Option<usize> {
    if let Some(at) = selected.and_then(|id| ids.iter().position(|one| one == id))
        && selectable[at]
    {
        return Some(at);
    }
    if ids.is_empty() {
        return None;
    }
    // The same issue in another group: an open move put it there (story 8.10). The selection and
    // the focus stay on it.
    if let Some((_, issue)) = selected.and_then(|id| id.rsplit_once('/'))
        && let Some(at) = ids
            .iter()
            .zip(selectable)
            .position(|(one, &yes)| yes && one.rsplit_once('/').is_some_and(|(_, i)| i == issue))
    {
        return Some(at);
    }
    if let (Some(_), Some(hint)) = (selected, hint) {
        let at = (hint as usize).min(ids.len() - 1);
        if let Some(found) = (at..ids.len())
            .chain((0..at).rev())
            .find(|&i| selectable[i])
        {
            return Some(found);
        }
    }
    selectable.iter().position(|&yes| yes)
}

impl PreparedPlanning {
    /// One item, from memory. `today` makes it stale when the day has changed.
    pub fn item(&self, id: &str, today: Day) -> Option<PlanItem> {
        let mut item = self.items.get(id)?.clone();
        item.stale = today != self.day;
        Some(item)
    }

    /// The facts of one issue.
    pub fn facts(&self, issue: &str) -> Option<IssueFacts> {
        self.copies.facts(issue, &Ctx { year: self.year })
    }

    /// Whether a visible row holds the issue, and where.
    fn locate(&self, issue: &str) -> Option<usize> {
        self.by_issue.get(issue).copied()
    }

    fn result_at(&self, at: usize) -> BoardStepResult {
        let id = &self.ids[at];
        BoardStepResult {
            stale: false,
            select: Some(id.clone()),
            issue_id: self.items.get(id).and_then(|item| item.issue_id.clone()),
            index: Some(u32::try_from(at).unwrap_or(u32::MAX)),
            lane: None,
            toggle: None,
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

    fn selectable(&self, at: usize) -> bool {
        !matches!(self.places[at], Place::Empty(_) | Place::Person)
    }

    /// What a key does. Rust decides from the items that show now.
    pub fn step(&self, request: &BoardStepRequest) -> BoardStepResult {
        let here = request
            .selected
            .as_ref()
            .and_then(|id| self.by_id.get(id))
            .copied();
        let count = self.places.len();
        let find = |from: usize, forward: bool| -> Option<usize> {
            if forward {
                (from + 1..count).find(|&i| self.selectable(i))
            } else {
                (0..from).rev().find(|&i| self.selectable(i))
            }
        };
        let to = |at: Option<usize>| at.map_or_else(Self::none, |at| self.result_at(at));
        match request.kind {
            BoardStepKind::First => to((0..count).find(|&i| self.selectable(i))),
            BoardStepKind::Last => to((0..count).rev().find(|&i| self.selectable(i))),
            BoardStepKind::Next => match here {
                None => to((0..count).find(|&i| self.selectable(i))),
                Some(at) => to(find(at, true)),
            },
            BoardStepKind::Previous => match here {
                None => to((0..count).find(|&i| self.selectable(i))),
                Some(at) => to(find(at, false)),
            },
            BoardStepKind::Locate => to(request.issue.as_deref().and_then(|id| self.locate(id))),
            BoardStepKind::Toggle | BoardStepKind::Right | BoardStepKind::Left => {
                let Some(at) = here else {
                    return Self::none();
                };
                match self.places[at] {
                    Place::Group(g) => {
                        let group = &self.planning.groups[g];
                        let toggle = |open: bool| BoardStepResult {
                            toggle: Some(BoardStepToggle {
                                id: group.id.clone(),
                                open,
                            }),
                            ..Self::none()
                        };
                        match request.kind {
                            BoardStepKind::Toggle => toggle(group.collapsed),
                            BoardStepKind::Right if group.collapsed => toggle(true),
                            BoardStepKind::Right => to(find(at, true).filter(
                                |&next| matches!(self.places[next], Place::Row(row, _) if row == g),
                            )),
                            _ if !group.collapsed => toggle(false),
                            _ => Self::none(),
                        }
                    }
                    Place::Row(g, _) if request.kind == BoardStepKind::Left => {
                        to(self.by_id.get(&self.planning.groups[g].id).copied())
                    }
                    _ => Self::none(),
                }
            }
        }
    }

    /// Builds the request that `moveIssues` sends for the selected rows of one group, or the
    /// ready words that say why not (the rules are in `planning_move.rs`). It reads nothing and
    /// sends nothing. From memory, at once, so it is not `async`.
    pub fn move_request(&self, request: &PlanningMoveRequest) -> PlanningMove {
        super::planning_move::request(self, request)
    }

    /// The choices of one filter type.
    pub fn choices(
        &self,
        kind: crate::views::filter::FilterKind,
        selected: &[String],
        text: &str,
    ) -> ChoiceList {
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

    /// The filter state, for tests.
    pub fn filter_info(&self) -> &FilterInfo {
        &self.read.filters
    }
}

/// The answer when the store is not open: a board that is not saved.
pub fn closed(
    times: &Times,
    shown: &Shown,
    board: u32,
    filters: &Filters,
    id: u32,
) -> PreparedPlanning {
    blank(
        id,
        board,
        screen::screen(board, None, shown),
        0,
        times,
        filters,
    )
}

#[cfg(test)]
mod tests {
    use super::group_place;

    #[test]
    fn group_places_are_exact_move_places_and_never_closed() {
        // Planning groups hold only active sprints, future sprints and the backlog, so every
        // group can be a target and none is closed. The place text is what `moveIssues` sends as
        // `from_places` and `to_place`: the group ID uses a colon, the place a dash.
        assert_eq!(group_place("backlog"), "backlog");
        assert_eq!(group_place("sprint:15"), "sprint-15");
        assert_eq!(group_place("sprint:1"), "sprint-1");
    }
}
