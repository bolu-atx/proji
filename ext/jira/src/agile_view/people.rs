//! Planning by person (story 7.6): the rows of one section, under the people they are assigned to.
//! Pure. It only places the rows: the section's counts, points and synced order stay the same.

use std::collections::{BTreeMap, HashMap};

use crate::agile::planning::PlanRow;
use crate::agile_view::wire::PersonHeading;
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
            heading: PersonHeading {
                count: u32::try_from(rows.len()).unwrap_or(u32::MAX),
                name: format!("{}, {}", group.title, issues(rows.len())),
                title: group.title,
            },
            rows,
        })
        .collect()
}
