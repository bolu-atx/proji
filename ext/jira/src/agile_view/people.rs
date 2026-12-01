//! Planning and Sprint by person (stories 7.6 and 7.7): the rows of one section, or the cards of one
//! lane, under the people they are assigned to. Pure. It changes no count, limit, point or total.

use std::collections::{BTreeMap, HashMap};

use crate::agile::planning::PlanRow;
use crate::agile_view::wire::{LaneHeading, PersonHeading};
use crate::views::groups::Group;
use crate::views::text::issues;

/// Why rows cannot be reordered while they are grouped.
pub const RANK_OFF: &str = "Reordering is off while issues are grouped by person, because the rows are not in Jira's order. Moving to a sprint or the backlog still works.";

/// The group of rows with no data, after all people.
fn not_available() -> Group {
    Group {
        order: (u8::MAX, String::new()),
        title: "Not available".to_owned(),
        id: "group:unavailable".to_owned(),
    }
}

/// The person of an issue. `people` has none for an issue with no data.
fn person_of(people: &HashMap<String, Group>, issue: &str) -> Group {
    people.get(issue).cloned().unwrap_or_else(not_available)
}

fn heading(group: Group, count: usize) -> PersonHeading {
    PersonHeading {
        count: u32::try_from(count).unwrap_or(u32::MAX),
        name: format!("{}, {}", group.title, issues(count)),
        title: group.title,
    }
}

/// The people of one Sprint lane (story 7.7). Its `cards` are already in the order of the people
/// (`agile/board.rs`). The result is the items of the lane (headings and cards) and the headings.
pub(super) fn of_lane(
    lane: &str,
    cards: &[String],
    people: &HashMap<String, Group>,
) -> (Vec<String>, Vec<LaneHeading>) {
    let mut items = Vec::new();
    let mut headings = Vec::new();
    for under in cards.chunk_by(|a, b| person_of(people, a).id == person_of(people, b).id) {
        let group = person_of(people, &under[0]);
        let id = format!("person:{lane}:{}", group.id);
        headings.push(LaneHeading {
            id: id.clone(),
            at: u32::try_from(items.len()).unwrap_or(u32::MAX),
            person: heading(group, under.len()),
        });
        items.push(id);
        items.extend_from_slice(under);
    }
    (items, headings)
}

/// The spoken name of a row or a card under a person. The keys skip the headings, so it says whose
/// it is.
pub(super) fn spoken(name: &str, person: &str) -> String {
    format!("{name} Under {person}.")
}

/// One person of a section, and the places of their rows in `rows`, in Jira's order.
pub(super) struct Person {
    /// `person:<section ID>:<group ID>`. It never changes.
    pub(super) id: String,
    pub(super) heading: PersonHeading,
    pub(super) rows: Vec<usize>,
}

/// The people of one section, in order. Every row is under exactly one of them.
pub(super) fn of(section: &str, rows: &[PlanRow], people: &HashMap<String, Group>) -> Vec<Person> {
    let mut found: BTreeMap<Group, Vec<usize>> = BTreeMap::new();
    for (at, row) in rows.iter().enumerate() {
        let person = people.get(&row.issue_id).cloned();
        let person = person.filter(|_| !row.unavailable);
        let person = person.unwrap_or_else(not_available);
        found.entry(person).or_default().push(at);
    }
    found
        .into_iter()
        .map(|(group, rows)| Person {
            id: format!("person:{section}:{}", group.id),
            heading: heading(group, rows.len()),
            rows,
        })
        .collect()
}
