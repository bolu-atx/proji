//! Made-up values in the shape a real site sent (story 6.11). No real data.

use serde_json::json;

use super::*;

/// The string form a real site sent, with made-up values.
fn text(count: u64, state: &str, open: bool) -> String {
    format!(
        "{{pullrequest={{dataType=pullrequest, state={state}, stateCount={count}}}, json={{\"cachedValue\":\
         {{\"errors\":[],\"summary\":{{\"pullrequest\":{{\"overall\":{{\"count\":{count},\"lastUpdated\":\
         \"2026-01-02T03:04:05.000+0000\",\"stateCount\":{count},\"state\":\"{state}\",\"dataType\":\
         \"pullrequest\",\"open\":{open}}},\"byInstanceType\":{{\"made-up-source\":{{\"count\":{count},\
         \"name\":\"Made up\"}}}}}}}}}},\"isStale\":true}}}}"
    )
}

/// The made-up `lastUpdated` of [`text`].
fn at() -> Option<i64> {
    millis("2026-01-02T03:04:05.000+0000")
}

#[test]
fn the_real_shape_reads_count_state_open_and_time() {
    assert_eq!(at(), millis("2026-01-02T03:04:05Z"));
    assert!(at().is_some());
    assert_eq!(millis("yesterday"), None);
    assert_eq!(
        parse_text(&text(1, "DECLINED", false)),
        PullField::Some(Summary {
            count: 1,
            state: Overall::Declined,
            open: false,
            updated: at()
        })
    );
    assert_eq!(
        parse_text(&text(3, "OPEN", true)),
        PullField::Some(Summary {
            count: 3,
            state: Overall::Open,
            open: true,
            updated: at()
        })
    );
    assert_eq!(
        parse_text(&text(2, "MERGED", false)),
        PullField::Some(Summary {
            count: 2,
            state: Overall::Merged,
            open: false,
            updated: at()
        })
    );
    assert_eq!(
        parse_text(&text(1, "SOMETHING_NEW", false)),
        PullField::Some(Summary {
            count: 1,
            state: Overall::Other,
            open: false,
            updated: at()
        })
    );
}

#[test]
fn empty_forms_are_none() {
    for empty in ["", "  ", "{}"] {
        assert_eq!(parse_text(empty), PullField::None, "{empty:?}");
    }
    assert_eq!(parse_text(&text(0, "OPEN", false)), PullField::None);
}

#[test]
fn errors_or_a_summary_with_no_pull_requests_are_unknown_never_none() {
    let no_pulls = r#"{json={"cachedValue":{"errors":[],"summary":{}},"isStale":false}}"#;
    assert_eq!(parse_text(no_pulls), PullField::Unknown);
    let errors = r#"{json={"cachedValue":{"errors":[{"message":"made up"}],"summary":{"pullrequest":{"overall":{"count":0}}}}}}"#;
    assert_eq!(parse_text(errors), PullField::Unknown);
    let reply = json!({"errors": [], "summary": {"pullrequest": {"overall": {"count": 0, "lastUpdated": null}}}});
    assert_eq!(of_summary(&reply), PullField::None);
}

#[test]
fn no_json_part_or_bad_json_is_unknown() {
    assert_eq!(
        parse_text("{pullrequest={dataType=pullrequest, state=OPEN, stateCount=1}}"),
        PullField::Unknown
    );
    assert_eq!(
        parse_text("{json={\"cachedValue\":{\"summ"),
        PullField::Unknown
    );
    assert_eq!(parse_text("{json=[1, 2]}"), PullField::Unknown);
    let no_count =
        r#"{json={"cachedValue":{"summary":{"pullrequest":{"overall":{"state":"OPEN"}}}}}}"#;
    assert_eq!(parse_text(no_count), PullField::Unknown);
}

#[test]
fn a_reply_entry_is_read_only_when_the_field_was_asked_for() {
    let entry = json!({"id": "1", "fields": {"customfield_1": text(1, "OPEN", true)}});
    assert_eq!(read(&entry, None), PullField::Absent);
    assert!(matches!(
        read(&entry, Some("customfield_1")),
        PullField::Some(_)
    ));
    // Jira leaves an empty field out: asked for and missing is none.
    assert_eq!(
        read(&json!({"id": "1", "fields": {}}), Some("customfield_1")),
        PullField::None
    );
    let null = json!({"id": "1", "fields": {"customfield_1": null}});
    assert_eq!(read(&null, Some("customfield_1")), PullField::None);
    let number = json!({"id": "1", "fields": {"customfield_1": 7}});
    assert_eq!(read(&number, Some("customfield_1")), PullField::Unknown);
}

#[test]
fn the_field_is_found_by_its_schema_never_by_name() {
    let info = |id: &str, name: &str, custom: Option<&str>| FieldInfo {
        id: id.to_owned(),
        name: name.to_owned(),
        schema_type: Some("any".to_owned()),
        schema_custom: custom.map(str::to_owned),
    };
    let fields = [
        info("customfield_1", "Development", Some("x:textfield")),
        info(
            "customfield_2",
            "Dev",
            Some("com.atlassian.jira.plugins.jira-development-integration-plugin:devsummarycf"),
        ),
    ];
    assert_eq!(find_field(&fields), Some("customfield_2".to_owned()));
    assert_eq!(find_field(&fields[..1]), None);
    // An ID that is not a custom field ID is never sent.
    let odd = [info("dev summary", "Development", Some("y:devsummarycf"))];
    assert_eq!(find_field(&odd), None);
}

#[test]
fn saved_columns_round_trip() {
    for field in [
        PullField::None,
        PullField::Unknown,
        PullField::Some(Summary {
            count: 4,
            state: Overall::Merged,
            open: true,
            updated: None,
        }),
    ] {
        let saved = columns(field).unwrap();
        let back = from_columns(
            Some(saved.state),
            saved.count.map(i64::from),
            saved.open.map(i64::from),
        );
        assert_eq!(back, field);
    }
    assert_eq!(columns(PullField::Absent), None);
    assert_eq!(from_columns(None, None, None), PullField::Absent);
}

#[test]
fn rust_writes_the_words() {
    let some = |count, state, open| {
        PullField::Some(Summary {
            count,
            state,
            open,
            updated: None,
        })
    };
    assert_eq!(
        words(some(1, Overall::Declined, false)).as_deref(),
        Some("1 pull request, declined")
    );
    assert_eq!(
        words(some(3, Overall::Merged, true)).as_deref(),
        Some("3 pull requests, merged, one or more open")
    );
    assert_eq!(
        words(some(2, Overall::Other, false)).as_deref(),
        Some("2 pull requests")
    );
    assert_eq!(
        words(PullField::Unknown).as_deref(),
        Some("Pull requests not known")
    );
    assert_eq!(words(PullField::None), None);
    assert_eq!(words(PullField::Absent), None);
}
