//! The request that moves or ranks Planning rows (story 8.4, point 1). `PreparedPlanning`
//! answers from memory, so this builds the `IssueMoveRequest` for `moveIssues` here, or the
//! ready words that say why not. It reads nothing and sends nothing. Written, not run.
//!
//! Rules, in one place:
//!
//! - The prepared number and the revision must be this answer's: old data is refused with ready
//!   words, like the other prepared calls.
//! - Every row must be a row of the same group, in any order: the issues move in their synced
//!   order. A row of another group, an unknown row and an empty selection are refused. The same
//!   issue in two groups (two rows) moves only with the group of the selected row.
//! - Rows that are not saved cannot be moved. At most 1,000 issues.
//! - The full synced order of the group is used, INCLUDING rows that filters or closed groups
//!   hide: only the visible rows show, but the hidden ones are still there.
//! - Several issues move as ONE block in their synced order: the block is taken out and put back
//!   next to the anchor, keeping its order, wherever its members stood before.
//! - `Up` and `Down` move the block past the next VISIBLE issue above or below it. With a filter
//!   on, hidden issues between the block and that anchor travel with the block: in the full order
//!   the block ends up just past every hidden issue up to and including the next visible one.
//!   At the visible top (`Up`) or bottom (`Down`) there is no visible anchor, so the answer says
//!   that nothing would change. `First` and `Last` work on the full order instead.
//! - `Place` moves the block to another group of this board, with no `before` or `after`: it
//!   lands at the end of the target group. The target must be another group of this board, never
//!   a closed sprint (closed sprints are never groups, so every group here can be a target, and
//!   `pending/moves.rs` allows a place move with no anchor).

use std::collections::HashSet;

use crate::agile_view::planning::{PreparedPlanning, group_place};
use crate::agile_view::wire::{PlanningMove, PlanningMoveKind, PlanningMoveRequest};
use crate::moves_view::IssueMoveRequest;
use crate::pending::Words;
use crate::pending::move_words;

/// Which way a rank moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MoveDirection {
    Up,
    Down,
    First,
    Last,
}

fn refused(stale: bool, request: Option<IssueMoveRequest>, words: Words) -> PlanningMove {
    PlanningMove {
        stale,
        request,
        title: words.title.to_owned(),
        what_to_do: words.what_to_do.to_owned(),
        screen_name: words.screen_name.to_owned(),
    }
}

/// Old prepared data: read again. The words say so, like the other prepared calls.
pub(crate) fn stale() -> PlanningMove {
    refused(true, None, move_words::board_changed())
}

/// A move that was built: no words, only the request. TSX sends `request` or shows nothing.
fn ready(request: IssueMoveRequest) -> PlanningMove {
    PlanningMove {
        stale: false,
        request: Some(request),
        title: String::new(),
        what_to_do: String::new(),
        screen_name: String::new(),
    }
}

/// Builds the request that `moveIssues` sends for the selected rows of one group of `prepared`,
/// or the ready words that say why not.
pub(crate) fn request(prepared: &PreparedPlanning, request: &PlanningMoveRequest) -> PlanningMove {
    if request.prepared != prepared.id || request.revision != prepared.read.revision {
        return stale();
    }
    let bad = || refused(false, None, move_words::bad_move());
    if request.rows.is_empty() || request.rows.len() > 1000 {
        return bad();
    }
    // Every row names its group (`<group>/<issue>`): all rows must share one.
    let mut group: Option<&str> = None;
    let mut issues: Vec<String> = Vec::new();
    for row in &request.rows {
        let Some((row_group, issue)) = row.split_once('/') else {
            return bad();
        };
        if group
            .replace(row_group)
            .is_some_and(|first| first != row_group)
        {
            return bad();
        }
        if issue.is_empty() {
            return bad();
        }
        issues.push(issue.to_owned());
    }
    let group = group.expect("rows are not empty");
    let Some(full) = full_order(prepared, group) else {
        return bad();
    };
    if request.kind == PlanningMoveKind::Place {
        let Some(to_place) = request.to_place.as_deref() else {
            return bad();
        };
        let from_place = group_place(group);
        if to_place == from_place || !places_ok(prepared, to_place) {
            return bad();
        }
        return place_request(prepared, group, &full, &issues, to_place);
    }
    if request.to_place.is_some() {
        return bad();
    }
    // The visible rows of the group, in order: hidden rows are not in them.
    let Some(visible) = visible_order(prepared, group) else {
        return bad();
    };
    let direction = match request.kind {
        PlanningMoveKind::Up => MoveDirection::Up,
        PlanningMoveKind::Down => MoveDirection::Down,
        PlanningMoveKind::First => MoveDirection::First,
        PlanningMoveKind::Last => MoveDirection::Last,
        PlanningMoveKind::Place => return bad(),
    };
    rank_request(prepared, group, &full, &visible, &issues, direction)
}

/// The full synced order of a group, INCLUDING hidden rows. `None` for an unknown group.
fn full_order(prepared: &PreparedPlanning, group: &str) -> Option<Vec<String>> {
    if group == "backlog" {
        return Some(prepared.assembled.backlog.clone());
    }
    let id: u64 = group.strip_prefix("sprint:")?.parse().ok()?;
    let at = prepared
        .assembled
        .sprints
        .iter()
        .position(|sprint| sprint.id == id)?;
    prepared.assembled.members.get(at).cloned()
}

/// The visible rows of a group, in order. `None` for an unknown group or a closed one (a closed
/// group shows no rows, so nothing of it can be selected).
fn visible_order(prepared: &PreparedPlanning, group: &str) -> Option<Vec<String>> {
    prepared
        .planning
        .groups
        .iter()
        .find(|one| one.id == group)
        .filter(|one| !one.collapsed)
        .map(|one| one.rows.iter().map(|row| row.issue_id.clone()).collect())
}

/// True if `place` is a group of this board.
fn places_ok(prepared: &PreparedPlanning, place: &str) -> bool {
    prepared
        .planning
        .groups
        .iter()
        .any(|one| group_place(&one.id) == place)
}

/// The issues the rules may read, by ID: a member that is not in here is not saved.
fn saved_ids(prepared: &PreparedPlanning) -> HashSet<&str> {
    prepared
        .assembled
        .issues
        .iter()
        .map(|issue| issue.id.as_str())
        .collect()
}

/// The block in synced order, each issue once. `None` when an issue is unknown to the group or
/// not saved: nothing to send.
fn block_of(
    prepared: &PreparedPlanning,
    full: &[String],
    issues: &[String],
) -> Option<Vec<String>> {
    let saved = saved_ids(prepared);
    for issue in issues {
        if !full.iter().any(|one| one == issue) || !saved.contains(issue.as_str()) {
            return None;
        }
    }
    let mut at: Vec<usize> = issues
        .iter()
        .filter_map(|issue| full.iter().position(|one| one == issue))
        .collect();
    at.sort_unstable();
    at.dedup();
    let block: Vec<String> = at.iter().map(|&i| full[i].clone()).collect();
    (!block.is_empty()).then_some(block)
}

/// Ranks the block within its group.
fn rank_request(
    prepared: &PreparedPlanning,
    group: &str,
    full: &[String],
    visible: &[String],
    issues: &[String],
    direction: MoveDirection,
) -> PlanningMove {
    let bad = || refused(false, None, move_words::bad_move());
    let nothing = || refused(false, None, move_words::nothing_to_move());
    let Some(block) = block_of(prepared, full, issues) else {
        return bad();
    };
    let moved: HashSet<&str> = block.iter().map(String::as_str).collect();
    let rest: Vec<String> = full
        .iter()
        .filter(|one| !moved.contains(one.as_str()))
        .cloned()
        .collect();
    // The anchor is always a VISIBLE issue outside the block, so it is never moved.
    let (new_full, before, after) = match direction {
        MoveDirection::Up => {
            let Some(first) = visible.iter().position(|id| moved.contains(id.as_str())) else {
                return bad();
            };
            let Some(anchor) = visible[..first]
                .iter()
                .rev()
                .find(|id| !moved.contains(id.as_str()))
                .cloned()
            else {
                return nothing();
            };
            let mut new_full: Vec<String> = rest.clone();
            let at = new_full.iter().position(|one| one == &anchor).unwrap_or(0);
            new_full.splice(at..at, block.clone());
            (new_full, Some(anchor), None)
        }
        MoveDirection::Down => {
            let Some(last) = visible.iter().rposition(|id| moved.contains(id.as_str())) else {
                return bad();
            };
            let Some(anchor) = visible[last + 1..]
                .iter()
                .find(|id| !moved.contains(id.as_str()))
                .cloned()
            else {
                return nothing();
            };
            let mut new_full: Vec<String> = rest.clone();
            let at = new_full
                .iter()
                .position(|one| one == &anchor)
                .map_or(new_full.len(), |at| at + 1);
            new_full.splice(at..at, block.clone());
            (new_full, None, Some(anchor))
        }
        MoveDirection::First => {
            if rest.is_empty() {
                return nothing();
            }
            let mut new_full = block.clone();
            new_full.extend(rest.clone());
            let anchor = rest.first().cloned();
            (new_full, anchor, None)
        }
        MoveDirection::Last => {
            if rest.is_empty() {
                return nothing();
            }
            let mut new_full = rest.clone();
            new_full.extend(block.clone());
            let anchor = rest.last().cloned();
            (new_full, None, anchor)
        }
    };
    if new_full == full {
        return nothing();
    }
    let place = group_place(group);
    ready(IssueMoveRequest {
        board: prepared.board,
        issues: block.clone(),
        from_places: block.iter().map(|_| place.clone()).collect(),
        to_place: place,
        before,
        after,
    })
}

/// Moves the block to another group, with no anchor: it lands at the end of that group.
/// `to_place` was checked by the caller: another group of this board.
fn place_request(
    prepared: &PreparedPlanning,
    group: &str,
    full: &[String],
    issues: &[String],
    to_place: &str,
) -> PlanningMove {
    let bad = || refused(false, None, move_words::bad_move());
    let Some(block) = block_of(prepared, full, issues) else {
        return bad();
    };
    let from_place = group_place(group);
    ready(IssueMoveRequest {
        board: prepared.board,
        issues: block.clone(),
        from_places: block.iter().map(|_| from_place.clone()).collect(),
        to_place: to_place.to_owned(),
        before: None,
        after: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use std::time::{Duration, SystemTime};

    use crate::agile::days::Times;
    use crate::agile_view::planning;
    use crate::store::boards::BoardState;
    use crate::store::boards::read::{
        BoardIssueRaw, BoardRaw, BoardSummary, ColumnRaw, EstimateState, IssueSource, ListRaw,
        MemberRaw, SprintRaw,
    };
    use crate::store::boards::view::ViewData;
    use crate::sync::clock::{Shown, fixed_zone};
    use crate::views::filter::Filters;

    /// 2026-11-29T12:00:00Z.
    const NOW: u64 = 1_795_953_600;

    fn times() -> Times {
        Times {
            now: SystemTime::UNIX_EPOCH + Duration::from_secs(NOW),
            zone: fixed_zone(0),
        }
    }

    fn shown() -> Shown {
        Shown {
            now: SystemTime::UNIX_EPOCH + Duration::from_secs(NOW),
            mono: Duration::ZERO,
            zone: fixed_zone(0),
        }
    }

    fn summary() -> BoardSummary {
        BoardSummary {
            id: 7,
            name: "App board".to_owned(),
            kind: "simple".to_owned(),
            project_key: Some("APP".to_owned()),
            project_name: Some("App".to_owned()),
            wanted: true,
            state: BoardState::Ready,
            not_listed: false,
            has_data: true,
            synced_at: Some("2026-11-29T11:00:00Z".to_owned()),
            problem: None,
            problem_at: None,
            text: None,
        }
    }

    fn issue(id: &str, labels: &[&str]) -> BoardIssueRaw {
        BoardIssueRaw {
            id: id.to_owned(),
            key: format!("APP-{id}"),
            source: IssueSource::Synced,
            member: true,
            partial: false,
            project_key: Some("APP".to_owned()),
            summary: Some(format!("Issue {id}")),
            status_id: Some("1".to_owned()),
            status_name: Some("To do".to_owned()),
            status_category: Some("new".to_owned()),
            type_id: None,
            type_name: None,
            type_level: Some(0),
            type_subtask: Some(false),
            parent_id: None,
            labels: labels.iter().map(|label| (*label).to_owned()).collect(),
            assignee_account_id: None,
            assignee_name: None,
            created: None,
            updated: None,
            due_date: None,
            start_date: None,
        }
    }

    fn member(id: &str, unavailable: bool) -> MemberRaw {
        MemberRaw {
            issue_id: id.to_owned(),
            unavailable,
            estimate_state: EstimateState::Value,
            estimate: Some(2.0),
            text: None,
        }
    }

    /// A board with sprint 1 (active), sprint 2 (future) and the backlog. `labels` gives each
    /// saved issue its labels; every member without a saved issue is not available.
    fn data(
        sprint: &[&str],
        future: &[&str],
        backlog: &[&str],
        labels: &[(&str, Vec<&str>)],
        unavailable: &[&str],
        filters: Filters,
    ) -> (ViewData, crate::agile_view::wire::PlanningQuery) {
        let label_of = |id: &str| {
            labels
                .iter()
                .find(|(one, _)| *one == id)
                .map_or(Vec::new(), |(_, got)| got.clone())
        };
        let mut issues: Vec<BoardIssueRaw> = Vec::new();
        let mut seen: HashSet<&str> = HashSet::new();
        for id in sprint
            .iter()
            .chain(future.iter())
            .chain(backlog.iter())
            .chain(unavailable.iter())
        {
            if seen.insert(id) && !unavailable.contains(id) {
                issues.push(issue(id, &label_of(id)));
            }
        }
        let list = |sprint: Option<u32>, ids: &[&str]| ListRaw {
            sprint_id: sprint,
            members: ids
                .iter()
                .map(|id| member(id, unavailable.contains(id)))
                .collect(),
        };
        let data = ViewData {
            raw: BoardRaw {
                revision: 5,
                found: true,
                board: Some(summary()),
                constraint_type: Some("issueCount".to_owned()),
                estimation_kind: Some("field".to_owned()),
                estimation_field_id: Some("customfield_1".to_owned()),
                estimation_field_name: Some("Story Points".to_owned()),
                ranking_field_id: None,
                closed_more: false,
                closed_text: None,
                columns: vec![ColumnRaw {
                    name: "To do".to_owned(),
                    status_ids: vec!["1".to_owned()],
                    min: None,
                    max: None,
                }],
                sprints: vec![
                    SprintRaw {
                        id: 1,
                        name: "Sprint 1".to_owned(),
                        state: "active".to_owned(),
                        start: None,
                        end: None,
                        complete: None,
                        start_text: None,
                        end_text: None,
                        complete_text: None,
                        dates_text: String::new(),
                        goal: None,
                        origin_board_id: None,
                    },
                    SprintRaw {
                        id: 2,
                        name: "Sprint 2".to_owned(),
                        state: "future".to_owned(),
                        start: None,
                        end: None,
                        complete: None,
                        start_text: None,
                        end_text: None,
                        complete_text: None,
                        dates_text: String::new(),
                        goal: None,
                        origin_board_id: None,
                    },
                ],
                lists: vec![
                    list(Some(1), sprint),
                    list(Some(2), future),
                    list(None, backlog),
                ],
                issues,
                links: Vec::new(),
            },
            parent_unavailable: HashSet::new(),
            ends: Vec::new(),
            overlay: None,
        };
        let query = crate::agile_view::wire::PlanningQuery {
            board: 7,
            filters,
            collapsed: Vec::new(),
            selected: None,
            selected_index: None,
        };
        (data, query)
    }

    fn plan(
        sprint: &[&str],
        future: &[&str],
        backlog: &[&str],
        labels: &[(&str, Vec<&str>)],
        unavailable: &[&str],
        filters: Filters,
    ) -> PreparedPlanning {
        let (data, query) = data(sprint, future, backlog, labels, unavailable, filters);
        planning::build(&data, &query, &times(), &shown(), 1)
    }

    fn ask(
        prepared: &PreparedPlanning,
        rows: &[&str],
        kind: PlanningMoveKind,
        to_place: Option<&str>,
    ) -> PlanningMove {
        request(
            prepared,
            &PlanningMoveRequest {
                prepared: prepared.id,
                revision: prepared.read.revision,
                rows: rows.iter().map(|row| (*row).to_owned()).collect(),
                kind,
                to_place: to_place.map(str::to_owned),
            },
        )
    }

    fn labels_filter(label: &str) -> Filters {
        Filters {
            labels: vec![format!("label:{label}")],
            ..Filters::default()
        }
    }

    #[test]
    fn up_moves_past_the_visible_issue_above() {
        let prepared = plan(&["1", "2", "3"], &[], &[], &[], &[], Filters::default());
        let got = ask(&prepared, &["sprint:1/2"], PlanningMoveKind::Up, None);
        let request = got.request.expect("a request is built");
        assert_eq!(request.issues, vec!["2".to_owned()]);
        assert_eq!(request.from_places, vec!["sprint-1".to_owned()]);
        assert_eq!(request.to_place, "sprint-1");
        assert_eq!(request.before, Some("1".to_owned()));
        assert_eq!(request.after, None);
        assert_eq!(request.board, 7);
    }

    #[test]
    fn down_moves_past_the_visible_issue_below() {
        let prepared = plan(&["1", "2", "3"], &[], &[], &[], &[], Filters::default());
        let got = ask(&prepared, &["sprint:1/2"], PlanningMoveKind::Down, None);
        let request = got.request.expect("a request is built");
        assert_eq!(request.issues, vec!["2".to_owned()]);
        assert_eq!(request.before, None);
        assert_eq!(request.after, Some("3".to_owned()));
    }

    #[test]
    fn at_the_top_up_and_first_say_nothing_would_change() {
        let prepared = plan(&["1", "2", "3"], &[], &[], &[], &[], Filters::default());
        for kind in [PlanningMoveKind::Up, PlanningMoveKind::First] {
            let got = ask(&prepared, &["sprint:1/1"], kind, None);
            assert!(got.request.is_none(), "{kind:?} sends nothing");
            assert!(!got.stale);
            assert_eq!(got.title, "Nothing to change");
        }
    }

    #[test]
    fn at_the_bottom_down_and_last_say_nothing_would_change() {
        let prepared = plan(&["1", "2", "3"], &[], &[], &[], &[], Filters::default());
        for kind in [PlanningMoveKind::Down, PlanningMoveKind::Last] {
            let got = ask(&prepared, &["sprint:1/3"], kind, None);
            assert!(got.request.is_none(), "{kind:?} sends nothing");
            assert_eq!(got.title, "Nothing to change");
        }
    }

    #[test]
    fn several_non_adjacent_issues_move_as_one_block() {
        // The block keeps its synced order, wherever its members stood: [2, 4] goes before 1.
        let prepared = plan(
            &["1", "2", "3", "4", "5"],
            &[],
            &[],
            &[],
            &[],
            Filters::default(),
        );
        let got = ask(
            &prepared,
            &["sprint:1/4", "sprint:1/2"],
            PlanningMoveKind::Up,
            None,
        );
        let request = got.request.expect("a request is built");
        assert_eq!(request.issues, vec!["2".to_owned(), "4".to_owned()]);
        assert_eq!(request.before, Some("1".to_owned()));
        assert_eq!(request.after, None);
        assert!(
            !request.issues.contains(request.before.as_ref().unwrap()),
            "the anchor is never moved"
        );
    }

    #[test]
    fn up_with_a_filter_uses_the_next_visible_anchor() {
        // Full order [1, 2, 3]: only 1 and 3 show. Moving 3 up anchors before 1, so in the
        // full order 3 ends up before 1, ahead of the hidden 2.
        let prepared = plan(
            &["1", "2", "3"],
            &[],
            &[],
            &[("1", vec!["keep"]), ("3", vec!["keep"])],
            &[],
            labels_filter("keep"),
        );
        let got = ask(&prepared, &["sprint:1/3"], PlanningMoveKind::Up, None);
        let request = got.request.expect("a request is built");
        assert_eq!(request.issues, vec!["3".to_owned()]);
        assert_eq!(request.before, Some("1".to_owned()));
        assert_eq!(request.after, None);
    }

    #[test]
    fn down_with_a_filter_lands_after_the_next_visible_issue() {
        // Full order [1, 2, 3]: only 1 and 3 show. Moving 1 down anchors after 3, so in the
        // full order 1 ends up after 3, behind the hidden 2.
        let prepared = plan(
            &["1", "2", "3"],
            &[],
            &[],
            &[("1", vec!["keep"]), ("3", vec!["keep"])],
            &[],
            labels_filter("keep"),
        );
        let got = ask(&prepared, &["sprint:1/1"], PlanningMoveKind::Down, None);
        let request = got.request.expect("a request is built");
        assert_eq!(request.after, Some("3".to_owned()));
    }

    #[test]
    fn a_filter_with_no_visible_anchor_says_nothing_would_change() {
        // Only 1 shows: it is already at the visible top and bottom.
        let prepared = plan(
            &["1", "2", "3"],
            &[],
            &[],
            &[("1", vec!["keep"])],
            &[],
            labels_filter("keep"),
        );
        let up = ask(&prepared, &["sprint:1/1"], PlanningMoveKind::Up, None);
        assert!(up.request.is_none());
        assert_eq!(up.title, "Nothing to change");
        let down = ask(&prepared, &["sprint:1/1"], PlanningMoveKind::Down, None);
        assert!(down.request.is_none());
        assert_eq!(down.title, "Nothing to change");
    }

    #[test]
    fn a_place_move_has_no_anchor_and_goes_to_the_other_group() {
        let prepared = plan(&["1", "2"], &["3"], &["4"], &[], &[], Filters::default());
        let got = ask(
            &prepared,
            &["sprint:1/2"],
            PlanningMoveKind::Place,
            Some("backlog"),
        );
        let request = got.request.expect("a request is built");
        assert_eq!(request.issues, vec!["2".to_owned()]);
        assert_eq!(request.from_places, vec!["sprint-1".to_owned()]);
        assert_eq!(request.to_place, "backlog");
        assert_eq!(request.before, None);
        assert_eq!(request.after, None);
    }

    #[test]
    fn a_place_move_to_the_same_or_an_unknown_place_is_refused() {
        let prepared = plan(&["1", "2"], &[], &[], &[], &[], Filters::default());
        let same = ask(
            &prepared,
            &["sprint:1/2"],
            PlanningMoveKind::Place,
            Some("sprint-1"),
        );
        assert!(same.request.is_none());
        assert_eq!(same.title, "Cannot send this move");
        let unknown = ask(
            &prepared,
            &["sprint:1/2"],
            PlanningMoveKind::Place,
            Some("sprint-99"),
        );
        assert!(unknown.request.is_none());
        assert_eq!(unknown.title, "Cannot send this move");
    }

    #[test]
    fn rows_of_two_groups_are_refused_and_each_group_moves_on_its_own() {
        // Issue 1 is in two groups. Both rows together are refused …
        let prepared = plan(&["1", "2"], &[], &["1", "3"], &[], &[], Filters::default());
        let both = ask(
            &prepared,
            &["sprint:1/1", "backlog/1"],
            PlanningMoveKind::Down,
            None,
        );
        assert!(both.request.is_none());
        assert_eq!(both.title, "Cannot send this move");
        // … but the row of one group moves with that group.
        let one = ask(&prepared, &["backlog/1"], PlanningMoveKind::Down, None);
        let request = one.request.expect("a request is built");
        assert_eq!(request.issues, vec!["1".to_owned()]);
        assert_eq!(request.from_places, vec!["backlog".to_owned()]);
        assert_eq!(request.after, Some("3".to_owned()));
    }

    #[test]
    fn unavailable_rows_cannot_be_moved() {
        let prepared = plan(&["1", "9"], &[], &[], &[], &["9"], Filters::default());
        let got = ask(&prepared, &["sprint:1/9"], PlanningMoveKind::Down, None);
        assert!(got.request.is_none());
        assert_eq!(got.title, "Cannot send this move");
    }

    #[test]
    fn old_prepared_data_is_refused() {
        let prepared = plan(&["1", "2"], &[], &[], &[], &[], Filters::default());
        let wrong_number = request(
            &prepared,
            &PlanningMoveRequest {
                prepared: prepared.id + 1,
                revision: prepared.read.revision,
                rows: vec!["sprint:1/2".to_owned()],
                kind: PlanningMoveKind::Down,
                to_place: None,
            },
        );
        assert!(wrong_number.request.is_none());
        assert!(wrong_number.stale);
        assert_eq!(wrong_number.title, "The board has changed");
        let wrong_revision = request(
            &prepared,
            &PlanningMoveRequest {
                prepared: prepared.id,
                revision: prepared.read.revision + 1,
                rows: vec!["sprint:1/2".to_owned()],
                kind: PlanningMoveKind::Down,
                to_place: None,
            },
        );
        assert!(wrong_revision.request.is_none());
        assert!(wrong_revision.stale);
    }

    #[test]
    fn more_than_a_thousand_issues_are_refused() {
        let prepared = plan(&["1", "2"], &[], &[], &[], &[], Filters::default());
        let rows: Vec<String> = (0..1001).map(|_| "sprint:1/1".to_owned()).collect();
        let got = request(
            &prepared,
            &PlanningMoveRequest {
                prepared: prepared.id,
                revision: prepared.read.revision,
                rows,
                kind: PlanningMoveKind::Down,
                to_place: None,
            },
        );
        assert!(got.request.is_none());
        assert_eq!(got.title, "Cannot send this move");
    }
}
