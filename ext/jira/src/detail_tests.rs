//! Tests of the detail reply parser and the comment paging rules. Written, not run. Ideas from ghit's
//! `jira/detail_tests.rs` (people, ADF, dates, null description), changed to the rules of `detail.rs`.

use serde_json::{Value, json};

use super::*;

fn reply() -> Value {
    json!({"id": "10", "key": "APP-10", "fields": {
        "summary": "Title",
        "status": {"name": "In Progress", "statusCategory": {"key": "indeterminate"}},
        "issuetype": {"name": "Story"},
        "priority": {"id": "2", "name": "High"},
        "assignee": {"accountId": "a1", "displayName": "Ada", "emailAddress": "ada@example.com"},
        "reporter": null,
        "labels": ["x", "y"],
        "created": "2027-01-01T10:00:00.000+0100",
        "updated": "2027-01-02T10:00:00.000+0000",
        "duedate": "2027-02-03",
        "customfield_10015": null,
        "fixVersions": [{"name": "1.0"}],
        "parent": {"id": "5", "key": "APP-5"},
        "description": {"type": "doc", "version": 1, "content": []}
    }})
}

#[test]
fn the_properties_are_read_and_a_person_keeps_no_email() {
    let detail = parse_detail(&reply(), "10", Some("customfield_10015")).unwrap();
    assert_eq!(detail.props["priority"], json!("High"));
    assert_eq!(detail.props["priorityId"], json!("2"));
    assert_eq!(detail.props["statusCategory"], json!("indeterminate"));
    assert_eq!(detail.props["labels"], json!(["x", "y"]));
    assert_eq!(detail.props["versions"], json!(["1.0"]));
    assert_eq!(detail.props["parent"], json!("APP-5"));
    assert_eq!(detail.props["due"], json!("2027-02-03"));
    assert_eq!(detail.props["created"], json!("2027-01-01T09:00:00Z"));
    assert_eq!(detail.updated.as_deref(), Some("2027-01-02T10:00:00Z"));
    assert_eq!(
        detail.props["assignee"],
        json!({"accountId": "a1", "displayName": "Ada"})
    );
    assert!(
        !Value::Object(detail.props.clone())
            .to_string()
            .contains("example.com")
    );
}

#[test]
fn null_is_known_empty_and_absent_is_unknown() {
    let detail = parse_detail(&reply(), "10", Some("customfield_10015")).unwrap();
    assert_eq!(detail.props["reporter"], Value::Null, "null: known empty");
    assert_eq!(detail.props["start"], Value::Null);
    let mut thin = reply();
    thin["fields"].as_object_mut().unwrap().remove("priority");
    thin["fields"].as_object_mut().unwrap().remove("labels");
    thin["fields"]["duedate"] = json!("not a day");
    let detail = parse_detail(&thin, "10", None).unwrap();
    assert!(!detail.props.contains_key("priority"));
    assert!(!detail.props.contains_key("priorityId"));
    assert!(!detail.props.contains_key("labels"));
    assert!(!detail.props.contains_key("due"), "unreadable is unknown");
    assert!(!detail.props.contains_key("start"), "no start field is set");
}

#[test]
fn the_description_has_three_states() {
    let detail = parse_detail(&reply(), "10", None).unwrap();
    assert!(matches!(detail.description, Doc::Doc(_)));
    let mut none = reply();
    none["fields"]["description"] = Value::Null;
    assert_eq!(
        parse_detail(&none, "10", None).unwrap().description,
        Doc::None
    );
    none["fields"]
        .as_object_mut()
        .unwrap()
        .remove("description");
    assert_eq!(
        parse_detail(&none, "10", None).unwrap().description,
        Doc::Unknown
    );
    none["fields"]["description"] = json!("plain text, not ADF");
    assert_eq!(
        parse_detail(&none, "10", None).unwrap().description,
        Doc::Unknown
    );
}

#[test]
fn a_reply_for_another_issue_or_without_a_key_is_bad() {
    assert_eq!(
        parse_detail(&reply(), "11", None).unwrap_err(),
        ApiError::BadReply
    );
    let mut no_key = reply();
    no_key.as_object_mut().unwrap().remove("key");
    assert_eq!(
        parse_detail(&no_key, "10", None).unwrap_err(),
        ApiError::BadReply
    );
    let mut number = reply();
    number["id"] = json!(10);
    assert!(
        parse_detail(&number, "10", None).is_ok(),
        "a number ID is the same ID"
    );
}

#[test]
fn only_digits_are_an_issue_id() {
    assert!(is_issue_id("10001"));
    for bad in ["", "APP-1", "1/2", "1?x", "../1", "1 2", "-1"] {
        assert!(!is_issue_id(bad), "{bad:?}");
    }
}

fn page(start: usize, ids: &[&str], total: u64) -> Value {
    let comments: Vec<Value> = ids
        .iter()
        .map(|id| {
            json!({"id": id, "author": {"accountId": "a", "displayName": "Ada"},
                   "created": "2027-01-01T10:00:00.000+0000",
                   "body": {"type": "doc", "version": 1, "content": []}})
        })
        .collect();
    json!({"startAt": start, "maxResults": 100, "total": total, "comments": comments})
}

#[test]
fn two_pages_are_collected_in_order() {
    let mut c = Collector::default();
    assert_eq!(c.push(&page(0, &["1", "2"], 3), 0).unwrap(), Next::More(2));
    assert_eq!(c.start_at(), 2);
    assert_eq!(c.push(&page(2, &["3"], 3), 2).unwrap(), Next::Done);
    let ids: Vec<String> = c.finish().into_iter().map(|c| c.id).collect();
    assert_eq!(ids, ["1", "2", "3"]);
}

#[test]
fn no_comments_with_a_total_of_zero_is_known_empty() {
    let mut c = Collector::default();
    assert_eq!(c.push(&page(0, &[], 0), 0).unwrap(), Next::Done);
    assert!(c.finish().is_empty());
}

#[test]
fn every_broken_shape_is_a_bad_reply() {
    let bad = |first: Value, second: Option<Value>| {
        let mut c = Collector::default();
        let mut result = c.push(&first, 0);
        let at = match &result {
            Ok(Next::More(at)) => Some(*at),
            _ => None,
        };
        if let (Some(at), Some(second)) = (at, second) {
            result = c.push(&second, at);
        }
        assert_eq!(result.unwrap_err(), ApiError::BadReply);
    };
    // A total that is missing, negative, a text or absurd.
    for total in [json!(null), json!(-1), json!("3"), json!(1_000_000)] {
        let mut p = page(0, &["1"], 1);
        p["total"] = total;
        bad(p, None);
    }
    // A page that starts somewhere else than asked.
    bad(page(5, &["1"], 1), None);
    // No progress: an empty page before the total.
    bad(page(0, &[], 2), None);
    bad(page(0, &["1"], 3), Some(page(1, &[], 3)));
    // A repeated comment ID.
    bad(page(0, &["1", "1"], 2), None);
    bad(page(0, &["1"], 3), Some(page(1, &["1", "2"], 3)));
    // More comments than the total says.
    bad(page(0, &["1", "2"], 1), None);
    // The total changes between pages.
    bad(page(0, &["1"], 3), Some(page(1, &["2"], 4)));
    // No `comments` list, or a comment without an ID.
    bad(json!({"startAt": 0, "total": 1}), None);
    bad(
        json!({"startAt": 0, "total": 1, "comments": [{"body": null}]}),
        None,
    );
}

#[test]
fn more_than_the_page_limit_is_a_bad_reply() {
    let mut c = Collector::default();
    let total = (MAX_COMMENT_PAGES * COMMENT_PAGE) as u64;
    let mut result = Ok(Next::More(0));
    for n in 0..=MAX_COMMENT_PAGES {
        let at = c.start_at();
        let id = n.to_string();
        // One comment a page: the limit on pages is reached long before the total.
        result = c.push(&page(at, &[&id], total), at);
        if result.is_err() {
            break;
        }
    }
    assert_eq!(result.unwrap_err(), ApiError::BadReply);
}

#[test]
fn a_comment_keeps_the_three_body_states_and_a_missing_author() {
    let mut c = Collector::default();
    let reply = json!({"startAt": 0, "total": 3, "comments": [
        {"id": "1", "author": {"accountId": "a", "displayName": "Ada", "emailAddress": "a@example.com"},
         "created": "2027-01-01T10:00:00.000+0000", "body": null},
        {"id": "2", "body": {"type": "doc", "version": 1, "content": []}},
        {"id": "3", "author": null}]});
    assert_eq!(c.push(&reply, 0).unwrap(), Next::Done);
    let list = c.finish();
    assert_eq!(list[0].body, Doc::None);
    assert!(matches!(list[1].body, Doc::Doc(_)));
    assert_eq!(
        list[1].author_name, None,
        "no author: the reader says Unknown person"
    );
    assert_eq!(list[2].body, Doc::Unknown);
    assert!(!format!("{list:?}").contains("example.com"));
}
