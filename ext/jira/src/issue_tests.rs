// Adapted from ghit's `jira/search_tests.rs` (`map_issue`, `map_links` and `utc`
// tests). Each change is explained next to the test.

use serde_json::json;

use super::*;

fn issue(key: &str, status: &str, category: &str) -> Value {
    json!({
        "id": "10123",
        "key": key,
        "fields": {
            "summary": "Fix login",
            "status": {"name": status, "statusCategory": {"key": category}},
            "labels": ["backend", "urgent"],
            "assignee": {"accountId": "acc-ada", "displayName": "Ada Lovelace"},
            "reporter": {"displayName": "Grace Hopper"},
            "created": "2026-11-01T09:30:00.000+0100",
            "updated": "2026-11-02T10:00:00.000+0000",
            "issuetype": {"id": "10004", "name": "Bug", "hierarchyLevel": 0},
            "priority": {"name": "High"},
            "project": {"id": "10001", "key": "PROJ"},
            "parent": {"id": "10007", "key": "PROJ-7"}
        }
    })
}

#[test]
fn an_open_issue_maps_to_an_issue() {
    let raw = issue("PROJ-123", "In Progress", "indeterminate");
    let issue = parse_issue(&raw, None).unwrap();
    // Changed from ghit: the issue keeps its ID and the key is only data.
    assert_eq!(
        (issue.id.as_str(), issue.key.as_str()),
        ("10123", "PROJ-123")
    );
    assert_eq!(issue.summary.as_deref(), Some("Fix login"));
    let status = issue.status.unwrap();
    assert_eq!(status.name.as_deref(), Some("In Progress"));
    assert_eq!(status.category.as_deref(), Some("indeterminate"));
    // Changed from ghit: the assignee keeps the account ID, not only the name.
    let assignee = issue.assignee.unwrap();
    assert_eq!(assignee.account_id.as_deref(), Some("acc-ada"));
    assert_eq!(assignee.display_name.as_deref(), Some("Ada Lovelace"));
    assert_eq!(issue.labels, ["backend", "urgent"]);
    assert_eq!(
        issue.created.as_deref(),
        Some("2026-11-01T08:30:00Z"),
        "offsets fold to UTC"
    );
    assert_eq!(issue.updated.as_deref(), Some("2026-11-02T10:00:00Z"));
    assert_eq!(issue.project_key.as_deref(), Some("PROJ"));
    assert_eq!(issue.project_id.as_deref(), Some("10001"));
    let parent = issue.parent.into_value().unwrap();
    assert_eq!(parent.id.as_deref(), Some("10007"));
    assert_eq!(parent.key.as_deref(), Some("PROJ-7"));
    let kind = issue.issue_type.unwrap();
    assert_eq!(kind.id.as_deref(), Some("10004"));
    assert_eq!(kind.hierarchy_level, Some(0));
}

#[test]
fn a_done_issue_has_the_done_category() {
    let issue = parse_issue(&issue("PROJ-9", "Done", "done"), None).unwrap();
    assert_eq!(issue.status.unwrap().category.as_deref(), Some("done"));
}

#[test]
fn keys_of_other_projects_are_kept() {
    // Changed from ghit (`keys_of_other_projects_are_rejected`): proji syncs
    // several projects and keeps parents and links in other projects.
    let other = parse_issue(&issue("OTHER-5", "To Do", "new"), None).unwrap();
    assert_eq!(other.key, "OTHER-5");
    let mut foreign_parent = issue("PROJ-2", "To Do", "new");
    foreign_parent["fields"]["parent"] = json!({"id": "20001", "key": "OTHER-1"});
    let parent = parse_issue(&foreign_parent, None)
        .unwrap()
        .parent
        .into_value()
        .unwrap();
    assert_eq!(parent.key.as_deref(), Some("OTHER-1"));
    assert_eq!(parent.id.as_deref(), Some("20001"));
}

#[test]
fn issue_links_keep_ids_direction_names_and_other_projects() {
    // Changed from ghit (`issue_links_map_each_direction_kind_and_external_target`):
    // ghit sorted links into blocks, blocked_by, related and external (text).
    // proji keeps every link as it is. The blocker rule runs later, in Rust,
    // on these values (docs/relationships.md).
    let mut raw = issue("PROJ-123", "In Progress", "indeterminate");
    raw["fields"]["issuelinks"] = json!([
        {"id": "30001", "type": {"id": "10000", "name": "Blocks", "inward": "is blocked by", "outward": "blocks"},
         "outwardIssue": {"id": "10002", "key": "PROJ-2"}},
        {"id": "30002", "type": {"id": "10000", "name": "Blocks", "inward": "is blocked by", "outward": "blocks"},
         "inwardIssue": {"id": "10003", "key": "PROJ-3"}},
        {"id": "30003", "type": {"id": "10001", "name": "Relates", "inward": "relates to", "outward": "relates to"},
         "outwardIssue": {"id": "10004", "key": "PROJ-4"}},
        {"id": "30004", "type": {"id": "10002", "name": "Duplicate", "inward": "is duplicated by", "outward": "duplicates"},
         "inwardIssue": {"id": "10005", "key": "PROJ-5"}},
        {"id": "30005", "type": {"id": "10900", "name": "Causes", "inward": "is caused by", "outward": "causes"},
         "outwardIssue": {"id": "10008", "key": "PROJ-8"}},
        {"id": "30006", "type": {"id": "10000", "name": "Blocks", "inward": "is blocked by", "outward": "blocks"},
         "outwardIssue": {"id": "20012", "key": "OTHER-12",
                          "fields": {"summary": "Elsewhere", "status": {"name": "To Do", "statusCategory": {"key": "new"}}}}},
        {"id": "30007", "type": {"id": "10001", "name": "Relates", "inward": "relates to", "outward": "relates to"},
         "inwardIssue": {"id": "20013", "key": "OTHER-13"}},
        {"type": {"name": "Blocks"}}
    ]);
    let links = parse_issue(&raw, None)
        .unwrap()
        .links
        .into_value()
        .unwrap()
        .items;
    assert_eq!(links.len(), 7, "the unreadable link is not among them");
    let shape: Vec<(&str, Direction, &str, &str)> = links
        .iter()
        .map(|link| {
            (
                link.id.as_deref().unwrap(),
                link.direction,
                link.label(),
                link.other.key.as_deref().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        shape,
        vec![
            ("30001", Direction::Outward, "blocks", "PROJ-2"),
            ("30002", Direction::Inward, "is blocked by", "PROJ-3"),
            ("30003", Direction::Outward, "relates to", "PROJ-4"),
            ("30004", Direction::Inward, "is duplicated by", "PROJ-5"),
            ("30005", Direction::Outward, "causes", "PROJ-8"),
            ("30006", Direction::Outward, "blocks", "OTHER-12"),
            ("30007", Direction::Inward, "relates to", "OTHER-13"),
        ]
    );
    assert_eq!(links[0].type_id.as_deref(), Some("10000"));
    assert_eq!(links[0].type_name, "Blocks");
    assert_eq!(
        (links[0].inward.as_str(), links[0].outward.as_str()),
        ("is blocked by", "blocks")
    );
    assert_eq!(links[5].other.id.as_deref(), Some("20012"));
    assert_eq!(links[5].other.summary.as_deref(), Some("Elsewhere"));
    assert_eq!(
        links[5].other.status.as_ref().unwrap().category.as_deref(),
        Some("new")
    );
}

#[test]
fn a_link_type_without_a_direction_text_falls_back_to_its_name() {
    let mut raw = issue("PROJ-1", "To Do", "new");
    raw["fields"]["issuelinks"] = json!([
        {"id": "1", "type": {"name": "Odd"}, "outwardIssue": {"id": "2", "key": "PROJ-2"}}
    ]);
    let links = parse_issue(&raw, None)
        .unwrap()
        .links
        .into_value()
        .unwrap()
        .items;
    assert_eq!(links[0].label(), "Odd");
}

#[test]
fn no_issuelinks_field_is_not_the_same_as_no_links() {
    let mut raw = issue("PROJ-1", "To Do", "new");
    assert_eq!(parse_issue(&raw, None).unwrap().links, Field::Absent);
    raw["fields"]["issuelinks"] = json!([]);
    let links = parse_issue(&raw, None).unwrap().links.into_value().unwrap();
    assert!(links.items.is_empty() && links.is_complete());
}

#[test]
fn a_sparse_issue_still_maps() {
    let sparse = json!({"id": "4", "key": "proj-4",
        "fields": {"summary": "s", "assignee": null, "labels": []}});
    let issue = parse_issue(&sparse, None).unwrap();
    assert_eq!(issue.key, "proj-4", "the key stays as Jira sent it");
    assert!(issue.assignee.is_none() && issue.status.is_none() && issue.parent == Field::Absent);
    assert_eq!(issue.due, DateField::Absent);
}

#[test]
fn a_whole_number_id_is_text_and_a_fractional_one_is_a_bad_reply() {
    // `id_of` (issue.rs): "an issue ID from a reply: text or a whole number".
    let issue = parse_issue(&json!({"id": 1, "key": "P-1"}), None).unwrap();
    assert_eq!(issue.id, "1");
    assert_eq!(
        parse_issue(&json!({"id": 1.5, "key": "P-1"}), None),
        Err(ApiError::BadReply)
    );
    assert_eq!(
        parse_issue(&json!({"id": "", "key": "P-1"}), None),
        Err(ApiError::BadReply)
    );
}

#[test]
fn an_issue_without_an_id_or_key_is_a_bad_reply() {
    // Changed from ghit: ghit used the key as the only identity.
    assert_eq!(
        parse_issue(&json!({"key": "P-1"}), None),
        Err(ApiError::BadReply)
    );
    assert_eq!(
        parse_issue(&json!({"id": "1"}), None),
        Err(ApiError::BadReply)
    );
    assert_eq!(
        parse_issue(&json!({"id": 1.5, "key": "P-1"}), None),
        Err(ApiError::BadReply)
    );
}

#[test]
fn unreadable_timestamps_stay_as_they_are() {
    assert_eq!(utc("2024-05-01T10:00:00.000+0000"), "2024-05-01T10:00:00Z");
    assert_eq!(utc("2024-05-01T10:00:00+02:00"), "2024-05-01T08:00:00Z");
    assert_eq!(utc("yesterday"), "yesterday");
}

#[test]
fn due_and_start_dates_keep_absent_null_and_a_value_apart() {
    let mut raw = issue("PROJ-1", "To Do", "new");
    // Neither field is in the reply: both unknown.
    let none = parse_issue(&raw, Some("customfield_10015")).unwrap();
    assert_eq!(
        (none.due, none.start),
        (DateField::Absent, DateField::Absent)
    );
    // Both are null: both empty.
    raw["fields"]["duedate"] = Value::Null;
    raw["fields"]["customfield_10015"] = Value::Null;
    let empty = parse_issue(&raw, Some("customfield_10015")).unwrap();
    assert_eq!(
        (empty.due, empty.start),
        (DateField::Empty, DateField::Empty)
    );
    // Both are days.
    raw["fields"]["duedate"] = json!("2026-12-31");
    raw["fields"]["customfield_10015"] = json!("2026-02-28");
    let days = parse_issue(&raw, Some("customfield_10015")).unwrap();
    assert_eq!(days.due, DateField::Day(Day::parse("2026-12-31").unwrap()));
    assert_eq!(
        days.start,
        DateField::Day(Day::parse("2026-02-28").unwrap())
    );
}

#[test]
fn a_start_field_is_read_only_when_configured() {
    let mut raw = issue("PROJ-1", "To Do", "new");
    raw["fields"]["customfield_10015"] = json!("2026-02-28");
    assert_eq!(parse_issue(&raw, None).unwrap().start, DateField::Absent);
    assert_eq!(
        parse_issue(&raw, Some("customfield_99999")).unwrap().start,
        DateField::Absent
    );
}

#[test]
fn a_date_with_a_time_or_the_wrong_type_is_invalid_and_never_a_day() {
    let mut raw = issue("PROJ-1", "To Do", "new");
    for bad in [
        json!("2026-12-31T10:00:00.000+0000"),
        json!("tomorrow"),
        json!(20261231),
        json!({"value": "2026-12-31"}),
        json!(true),
    ] {
        raw["fields"]["duedate"] = bad.clone();
        raw["fields"]["customfield_10015"] = bad;
        let parsed = parse_issue(&raw, Some("customfield_10015")).unwrap();
        assert_eq!(
            (parsed.due, parsed.start),
            (DateField::Invalid, DateField::Invalid)
        );
    }
}

#[test]
fn the_request_lists_the_relationship_and_date_fields() {
    let plain = request_fields(None);
    for name in [
        "parent",
        "issuelinks",
        "issuetype",
        "duedate",
        "project",
        "priority",
        "fixVersions",
    ] {
        assert!(plain.iter().any(|field| field == name), "{name}");
    }
    assert!(!plain.iter().any(|field| field.starts_with("customfield_")));
    let with = request_fields(Some("customfield_10015"));
    assert_eq!(with.last().map(String::as_str), Some("customfield_10015"));
    assert_eq!(with.len(), plain.len() + 1);
}

#[test]
fn hierarchy_levels_are_kept_including_negative_and_missing_ones() {
    let mut raw = issue("PROJ-1", "To Do", "new");
    for (value, expected) in [
        (json!(-1), Some(-1)),
        (json!(1), Some(1)),
        (json!(2), Some(2)),
    ] {
        raw["fields"]["issuetype"] = json!({"id": "1", "name": "T", "hierarchyLevel": value});
        let level = parse_issue(&raw, None)
            .unwrap()
            .issue_type
            .unwrap()
            .hierarchy_level;
        assert_eq!(level, expected);
    }
    raw["fields"]["issuetype"] = json!({"id": "1", "name": "T"});
    assert_eq!(
        parse_issue(&raw, None)
            .unwrap()
            .issue_type
            .unwrap()
            .hierarchy_level,
        None
    );
    raw["fields"]["issuetype"] = json!({"id": "1", "name": "T", "hierarchyLevel": "1"});
    assert_eq!(
        parse_issue(&raw, None)
            .unwrap()
            .issue_type
            .unwrap()
            .hierarchy_level,
        None,
        "a level that is not a number is treated as missing"
    );
}

#[test]
fn an_unreadable_link_makes_the_list_incomplete_and_is_counted() {
    let mut raw = issue("PROJ-1", "To Do", "new");
    raw["fields"]["issuelinks"] = json!([
        {"id": "1", "type": {"name": "Blocks"}, "outwardIssue": {"id": "2", "key": "PROJ-2"}},
        {"type": {"name": "Blocks"}},
        {"id": "3", "type": {"name": "Blocks"}, "outwardIssue": {"id": "2"}, "inwardIssue": {"id": "4"}},
        {"id": "5", "outwardIssue": {"id": "6", "key": "PROJ-6"}},
        {"id": "7", "type": {"name": "Blocks"}, "outwardIssue": {}},
        {"id": "8", "type": {"name": "Blocks"}, "outwardIssue": "PROJ-9"},
        "not an object",
        null
    ]);
    let links = parse_issue(&raw, None).unwrap().links.into_value().unwrap();
    assert_eq!(links.items.len(), 1);
    assert_eq!(links.unreadable, 7);
    assert!(!links.is_complete());
}

#[test]
fn a_relationship_field_of_the_wrong_type_is_invalid_never_none() {
    let mut raw = issue("PROJ-1", "To Do", "new");
    for bad in [
        json!("PROJ-7"),
        json!(7),
        json!(true),
        json!([]),
        json!({}),
        json!({"summary": "no id"}),
    ] {
        raw["fields"]["parent"] = bad;
        assert_eq!(parse_issue(&raw, None).unwrap().parent, Field::Invalid);
    }
    for bad in [json!({}), json!("x"), json!(7), Value::Null] {
        raw["fields"]["issuelinks"] = bad;
        assert_eq!(parse_issue(&raw, None).unwrap().links, Field::Invalid);
    }
    // A missing parent is Absent, and a null parent is "no parent".
    raw["fields"].as_object_mut().unwrap().remove("parent");
    assert_eq!(parse_issue(&raw, None).unwrap().parent, Field::Absent);
    raw["fields"]["parent"] = Value::Null;
    assert_eq!(parse_issue(&raw, None).unwrap().parent, Field::Null);
}

#[test]
fn the_priority_has_four_states() {
    let mut raw = issue("PROJ-1", "To Do", "new");
    // `issue()` above has a priority with a name and no ID.
    let parsed = parse_issue(&raw, None)
        .unwrap()
        .priority
        .into_value()
        .unwrap();
    assert_eq!((parsed.id, parsed.name.as_deref()), (None, Some("High")));
    raw["fields"]["priority"] = json!({"id": 3, "name": "Medium"});
    let parsed = parse_issue(&raw, None)
        .unwrap()
        .priority
        .into_value()
        .unwrap();
    assert_eq!(parsed.id.as_deref(), Some("3"), "a number ID reads as text");
    raw["fields"]["priority"] = Value::Null;
    assert_eq!(parse_issue(&raw, None).unwrap().priority, Field::Null);
    for bad in [json!("High"), json!(3), json!({}), json!([])] {
        raw["fields"]["priority"] = bad;
        assert_eq!(parse_issue(&raw, None).unwrap().priority, Field::Invalid);
    }
    raw["fields"].as_object_mut().unwrap().remove("priority");
    assert_eq!(parse_issue(&raw, None).unwrap().priority, Field::Absent);
}

#[test]
fn the_fix_versions_have_four_states_and_a_bad_entry_makes_the_whole_field_invalid() {
    let mut raw = issue("PROJ-1", "To Do", "new");
    assert_eq!(parse_issue(&raw, None).unwrap().versions, Field::Absent);
    raw["fields"]["fixVersions"] = json!([{"id": "7", "name": "1.0"}, {"id": 8}]);
    let list = parse_issue(&raw, None)
        .unwrap()
        .versions
        .into_value()
        .unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!((list[1].id.as_str(), list[1].name.clone()), ("8", None));
    raw["fields"]["fixVersions"] = json!([]);
    assert_eq!(
        parse_issue(&raw, None).unwrap().versions,
        Field::Value(vec![])
    );
    raw["fields"]["fixVersions"] = Value::Null;
    assert_eq!(parse_issue(&raw, None).unwrap().versions, Field::Null);
    for bad in [
        json!("1.0"),
        json!({}),
        json!([{"name": "no id"}]),
        json!([{"id": "7"}, 5]),
    ] {
        raw["fields"]["fixVersions"] = bad;
        assert_eq!(parse_issue(&raw, None).unwrap().versions, Field::Invalid);
    }
}
