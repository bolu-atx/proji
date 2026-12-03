//! Which mark each property gets from the saved details.

use serde_json::json;

use super::marks::{MarkKind, PriorityLevel};
use super::*;
use crate::views::StatusKind;

fn marks(props: Value, order: &[&str]) -> Vec<(String, Option<Mark>)> {
    let saved = SavedDetail {
        issue_id: "1".to_owned(),
        key: "APP-1".to_owned(),
        fetched_at: "2027-01-01T00:00:00Z".to_owned(),
        issue_updated: None,
        props: props.as_object().unwrap().clone(),
        priority_order: order.iter().map(|id| (*id).to_owned()).collect(),
        description: Body {
            kind: BodyKind::None,
            raw: None,
        },
        comments: Vec::new(),
        pull_requests: crate::pull_requests::PullRequests::NotRead,
    };
    let shown = Shown {
        now: std::time::UNIX_EPOCH,
        mono: std::time::Duration::ZERO,
        zone: crate::sync::clock::local_zone(),
    };
    build(&saved, &shown)
        .properties
        .into_iter()
        .map(|property| (property.id, property.mark))
        .collect()
}

fn mark(all: &[(String, Option<Mark>)], id: &str) -> Option<Mark> {
    all.iter().find(|(one, _)| one == id).unwrap().1.clone()
}

#[test]
fn saved_properties_get_their_marks_and_the_others_have_none() {
    let all = marks(
        json!({"status": "Doing", "statusCategory": "indeterminate", "priority": "Odd name",
               "priorityId": "7", "assignee": {"accountId": "a", "displayName": "Ada Example"},
               "reporter": null, "labels": ["x"]}),
        &["7", "3", "1"],
    );
    assert_eq!(mark(&all, "status").unwrap().status, StatusKind::Progress);
    assert_eq!(mark(&all, "priority").unwrap().level, PriorityLevel::Top);
    assert_eq!(mark(&all, "assignee").unwrap().initials, "AE");
    assert_eq!(mark(&all, "reporter").unwrap().kind, MarkKind::Nobody);
    assert_eq!(mark(&all, "labels"), None);
}

#[test]
fn older_saved_details_and_missing_parts_are_unknown_and_no_priority_has_no_mark() {
    // Saved before the category and the priority ID were, with a priority order.
    let old = marks(json!({"status": "Done", "priority": "High"}), &["1", "2"]);
    assert_eq!(mark(&old, "status").unwrap().status, StatusKind::Unknown);
    assert_eq!(
        mark(&old, "priority").unwrap().level,
        PriorityLevel::Unknown
    );
    assert_eq!(
        mark(&old, "assignee").unwrap().kind,
        MarkKind::UnknownPerson
    );
    // No order is saved yet, and values of another type.
    let odd = marks(
        json!({"statusCategory": 4, "priorityId": "1", "priority": "High", "assignee": "Ada"}),
        &[],
    );
    assert_eq!(mark(&odd, "status").unwrap().status, StatusKind::Unknown);
    assert_eq!(
        mark(&odd, "priority").unwrap().level,
        PriorityLevel::Unknown
    );
    assert_eq!(
        mark(&odd, "assignee").unwrap().kind,
        MarkKind::UnknownPerson
    );
    let none = marks(json!({"priority": null, "priorityId": null}), &["1"]);
    assert_eq!(mark(&none, "priority"), None);
}
