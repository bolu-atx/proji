//! Which sprint the Sprint view shows, and the sprint sidebar (story 7.3,
//! `docs/views.md`: "Start with the active sprint. If there are several, start
//! with the last one chosen, or else the first in Jira's order").
//!
//! Two parameters decide the sprint to show, and they are kept apart:
//!
//! - `current`: the sprint that the person has chosen now. Any state is allowed,
//!   and it stays until it is changed or removed, so choosing a future or a
//!   closed sprint does not throw the choice away.
//! - `last_active`: the last active sprint that was chosen. It is used only when
//!   there is no `current` that still exists, and only while that sprint is still
//!   active.
//!
//! With neither, the first active sprint in Jira's order. With no active sprint,
//! none is shown and a sentence says why.
//!
//! The sidebar lists the active sprints, then the future ones, then the closed
//! ones, each in the order that the store gives (Jira's order; the newest closed
//! sprint first). A sprint whose state is not known is not listed. The text about
//! the closed sprints' limit is passed in and passed on: the app says how many
//! closed sprints it keeps.

use crate::agile::days::Times;
use crate::boards::{Sprint, SprintState};

/// What the view knows about the chosen sprint.
#[derive(Debug, Clone)]
pub struct SprintPick {
    /// The board's sprints: active, future and the recent closed ones.
    pub sprints: Vec<Sprint>,
    /// The sprint that the person has chosen now, of any state.
    pub current: Option<u64>,
    /// The last active sprint that was chosen.
    pub last_active: Option<u64>,
    /// The words about how many closed sprints are kept, if the app says so.
    pub closed_limit_text: Option<String>,
    /// The current moment and the time zone.
    pub times: Times,
}

/// One sprint of the sidebar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SprintItem {
    /// Jira's sprint ID. It never changes.
    pub id: u64,
    /// The sprint's name.
    pub title: String,
    /// `Active`, `Planned` or `Closed`.
    pub state_text: String,
    /// `Nov 19 – Dec 2`, `Starts Nov 19`, `Ends Dec 2` or `No dates`.
    pub dates_text: String,
    /// True for the sprint that the board shows.
    pub current: bool,
    /// The name a screen reader says.
    pub name: String,
}

/// The chosen sprint and the sidebar.
#[derive(Debug, Clone)]
pub struct SprintList {
    /// The sprint to show, if there is one.
    pub chosen: Option<Sprint>,
    /// Why there is none. Empty when there is one.
    pub notice: String,
    /// The sprints of the sidebar, in the order they show.
    pub items: Vec<SprintItem>,
    /// The words about how many closed sprints are kept, passed in.
    pub limit_text: Option<String>,
}

impl SprintPick {
    /// Chooses the sprint and builds the sidebar.
    pub fn build(self) -> SprintList {
        let SprintPick {
            sprints,
            current,
            last_active,
            closed_limit_text,
            times,
        } = self;
        let find = |id: u64| sprints.iter().find(|sprint| sprint.id == id);
        let chosen = current
            .and_then(find)
            .or_else(|| {
                last_active
                    .and_then(find)
                    .filter(|sprint| matches!(sprint.state, SprintState::Active))
            })
            .or_else(|| {
                sprints
                    .iter()
                    .find(|sprint| matches!(sprint.state, SprintState::Active))
            });
        let notice = if chosen.is_some() {
            String::new()
        } else if sprints.is_empty() {
            "This board has no sprints".to_owned()
        } else {
            "This board has no active sprint".to_owned()
        };
        let chosen_id = chosen.map(|sprint| sprint.id);
        let mut items = Vec::new();
        for state in [
            SprintState::Active,
            SprintState::Future,
            SprintState::Closed,
        ] {
            for sprint in sprints.iter().filter(|sprint| sprint.state == state) {
                items.push(item(sprint, chosen_id, &times));
            }
        }
        SprintList {
            chosen: chosen.cloned(),
            notice,
            items,
            limit_text: closed_limit_text,
        }
    }
}

/// One sidebar item.
fn item(sprint: &Sprint, chosen: Option<u64>, times: &Times) -> SprintItem {
    let dates = times.dates(sprint.start.as_deref(), sprint.end.as_deref());
    let state_text = state_text(&sprint.state);
    let current = chosen == Some(sprint.id);
    let name = format!(
        "{}. {state_text}. {}. {}.",
        sprint.name,
        dates.text,
        if current { "Shown now" } else { "Not shown" }
    );
    SprintItem {
        id: sprint.id,
        title: sprint.name.clone(),
        state_text,
        dates_text: dates.text,
        current,
        name,
    }
}

/// The words for a sprint's state.
fn state_text(state: &SprintState) -> String {
    match state {
        SprintState::Active => "Active".to_owned(),
        SprintState::Future => "Planned".to_owned(),
        SprintState::Closed => "Closed".to_owned(),
        SprintState::Unknown(other) => format!("State not known ({other})"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::agile::test_data::{sprint, times};

    fn pick(sprints: Vec<Sprint>, current: Option<u64>, last_active: Option<u64>) -> SprintList {
        SprintPick {
            sprints,
            current,
            last_active,
            closed_limit_text: Some(
                "Closed sprints older than 90 days are not included".to_owned(),
            ),
            times: times(),
        }
        .build()
    }

    fn active(id: u64) -> Sprint {
        sprint(
            id,
            &format!("Sprint {id}"),
            SprintState::Active,
            Some("2026-11-19T09:00:00Z"),
            Some("2026-12-02T17:00:00Z"),
        )
    }

    fn future(id: u64) -> Sprint {
        sprint(
            id,
            &format!("Sprint {id}"),
            SprintState::Future,
            Some("2026-12-03T09:00:00Z"),
            Some("2026-12-16T17:00:00Z"),
        )
    }

    fn closed(id: u64) -> Sprint {
        sprint(
            id,
            &format!("Sprint {id}"),
            SprintState::Closed,
            Some("2026-11-05T09:00:00Z"),
            Some("2026-11-18T17:00:00Z"),
        )
    }

    #[test]
    fn the_current_choice_stays_in_any_state() {
        for sprint in [active(14), future(15), closed(13)] {
            let chosen = sprint.id;
            let list = pick(vec![active(14), future(15), closed(13)], Some(chosen), None);
            assert_eq!(list.chosen.map(|sprint| sprint.id), Some(chosen));
            assert_eq!(list.notice, "");
        }
    }

    #[test]
    fn the_last_active_sprint_is_used_before_the_first_one() {
        let list = pick(vec![active(14), active(15), future(16)], None, Some(15));
        assert_eq!(list.chosen.map(|sprint| sprint.id), Some(15));
        // A last active sprint that is closed now no longer counts.
        let list = pick(vec![active(14), closed(13)], None, Some(13));
        assert_eq!(list.chosen.map(|sprint| sprint.id), Some(14));
        // A current choice wins over the last active one, even in another state.
        let list = pick(vec![active(14), future(15)], Some(15), Some(14));
        assert_eq!(list.chosen.map(|sprint| sprint.id), Some(15));
    }

    #[test]
    fn without_a_choice_the_first_active_sprint_in_jiras_order_is_shown() {
        let list = pick(vec![future(15), active(14), active(16)], None, None);
        assert_eq!(list.chosen.map(|sprint| sprint.id), Some(14));
        // A choice that no longer exists falls through to the active sprint.
        let list = pick(vec![future(15), active(14)], Some(99), None);
        assert_eq!(list.chosen.map(|sprint| sprint.id), Some(14));
    }

    #[test]
    fn no_active_sprint_says_so_and_no_sprints_says_that() {
        let list = pick(vec![future(15), closed(13)], None, None);
        assert_eq!(list.chosen, None);
        assert_eq!(list.notice, "This board has no active sprint");
        let list = pick(Vec::new(), None, None);
        assert_eq!(list.chosen, None);
        assert_eq!(list.notice, "This board has no sprints");
    }

    #[test]
    fn the_sidebar_lists_active_then_future_then_closed_and_marks_the_shown_one() {
        let list = pick(
            vec![closed(13), future(15), active(14), future(16), closed(12)],
            Some(14),
            None,
        );
        let ids: Vec<u64> = list.items.iter().map(|item| item.id).collect();
        assert_eq!(ids, vec![14, 15, 16, 13, 12]);
        let states: Vec<&str> = list
            .items
            .iter()
            .map(|item| item.state_text.as_str())
            .collect();
        assert_eq!(
            states,
            vec!["Active", "Planned", "Planned", "Closed", "Closed"]
        );
        assert!(list.items[0].current);
        assert!(!list.items[1].current);
        assert_eq!(list.items[0].dates_text, "Nov 19 – Dec 2");
        assert_eq!(
            list.items[0].name,
            "Sprint 14. Active. Nov 19 – Dec 2. Shown now."
        );
        assert_eq!(
            list.items[1].name,
            "Sprint 15. Planned. Dec 3 – Dec 16. Not shown."
        );
        assert_eq!(
            list.limit_text.as_deref(),
            Some("Closed sprints older than 90 days are not included")
        );
    }

    #[test]
    fn a_sprint_with_an_unknown_state_is_not_listed() {
        let odd = sprint(
            20,
            "Odd",
            SprintState::Unknown("paused".to_owned()),
            None,
            None,
        );
        let list = pick(vec![active(14), odd], None, None);
        assert_eq!(list.items.len(), 1);
        assert_eq!(list.items[0].id, 14);
    }
}
