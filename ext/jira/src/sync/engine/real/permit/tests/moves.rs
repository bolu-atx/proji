//! Story 8.9: the permit of a move. Same rules as in `tests.rs`: nothing can leave this Mac.

use super::*;

#[test]
fn a_move_gets_a_permit_for_one_issue_one_address_and_one_body() {
    let body = "{\"issues\":[\"101\"]}";
    let mut back = World::moving();
    back.moved = Some((vec![Place::Sprint(5)], Place::Backlog, Some(facts())));
    back.facts().lists[0].issues = vec!["100".to_owned()];
    back.facts().lists[1].issues = vec!["101".to_owned()];
    for (world, path) in [
        (World::moving(), "/rest/agile/1.0/sprint/5/issue"),
        (back, "/rest/agile/1.0/backlog/7/issue"),
    ] {
        let permit = world.grant("101").unwrap();
        assert!(permit.is_move());
        let address = format!("{SITE}{path}");
        assert!(permit.allows(&Method::POST, &address, Some(body)), "{path}");
        for other in other_bodies() {
            let other = other.map(|value| value.to_string());
            assert!(!permit.allows(&Method::POST, &address, other.as_deref()));
        }
        for wrong in [
            "/rest/agile/1.0/sprint/6/issue",
            "/rest/agile/1.0/backlog/8/issue",
            "/rest/agile/1.0/backlog/issue",
            "/rest/agile/1.0/board/7/issue",
            "/rest/agile/1.0/issue/rank",
        ] {
            let wrong = format!("{SITE}{wrong}");
            assert!(!permit.allows(&Method::POST, &wrong, Some(body)), "{wrong}");
            assert!(!permit.allows(&Method::PUT, &wrong, Some(body)), "{wrong}");
        }
    }
}

/// Issues 100 and 101 from the backlog to sprint 5.
fn moving_two() -> World {
    let mut world = World::moving();
    world.moved.as_mut().unwrap().0 = vec![Place::Backlog; 2];
    world
}

#[test]
fn a_permit_for_several_issues_is_for_exactly_those_and_every_one_is_checked() {
    let permit = moving_two().grant_all(&["100", "101"]).unwrap();
    let address = format!("{SITE}/rest/agile/1.0/sprint/5/issue");
    let allows = |ids: &[&str]| {
        let body = serde_json::json!({"issues": ids}).to_string();
        permit.allows(&Method::POST, &address, Some(&body))
    };
    assert!(allows(&["100", "101"]));
    for other in [
        &["100"][..],
        &["101"],
        &["101", "100"],
        &["100", "101", "102"],
    ] {
        assert!(!allows(other), "{other:?}");
    }
    // Only the second issue is wrong.
    type Change = fn(&mut World);
    let cases: [(&str, Change, Refusal); 4] = [
        (
            "another project",
            |w| {
                drop(
                    w.facts()
                        .projects
                        .insert("101".to_owned(), project("11", "OPS")),
                )
            },
            Refusal::OtherProject,
        ),
        (
            "no project",
            |w| drop(w.facts().projects.remove("101")),
            Refusal::ProjectUnknown,
        ),
        (
            "another place",
            |w| w.moved.as_mut().unwrap().0[1] = Place::Sprint(6),
            Refusal::NotThere,
        ),
        (
            "no place",
            |w| w.moved.as_mut().unwrap().0.truncate(1),
            Refusal::BadIssue,
        ),
    ];
    for (what, change, refusal) in cases {
        let mut world = moving_two();
        change(&mut world);
        assert_eq!(world.grant_all(&["100", "101"]), Err(refusal), "{what}");
    }
    assert_eq!(
        moving_two().grant_all(&["101", "101"]),
        Err(Refusal::BadIssue)
    );
    assert_eq!(World::moving().grant_all(&[]), Err(Refusal::BadIssue));
    // Jira takes 50 in one request. Another action takes one issue.
    let many = |count: usize| {
        let ids: Vec<String> = (1000..1000 + count).map(|id| id.to_string()).collect();
        let mut world = World::moving();
        world.moved.as_mut().unwrap().0 = vec![Place::Backlog; count];
        for id in &ids {
            world
                .facts()
                .projects
                .insert(id.clone(), project("10", "APP"));
        }
        world.facts().lists[0].issues = ids.clone();
        world.grant_all(&ids.iter().map(String::as_str).collect::<Vec<_>>())
    };
    assert!(many(50).is_ok());
    assert_eq!(many(51), Err(Refusal::BadIssue));
    let two = World::right().grant_all(&["100", "101"]);
    assert_eq!(two, Err(Refusal::BadIssue));
}

#[test]
fn each_part_of_a_move_refuses_by_itself() {
    type Change = fn(&mut World);
    let cases: [(&str, Change, Refusal); 18] = [
        (
            "the list names another project",
            |w| {
                drop(
                    w.facts()
                        .projects
                        .insert("101".to_owned(), project("10", "OPS")),
                )
            },
            Refusal::OtherProject,
        ),
        (
            "the list names no project",
            |w| drop(w.facts().projects.remove("101")),
            Refusal::ProjectUnknown,
        ),
        ("no move", |w| w.moved = None, Refusal::BoardUnknown),
        (
            "a read failed",
            |w| w.moved.as_mut().unwrap().2 = None,
            Refusal::BoardUnknown,
        ),
        (
            "another action",
            |w| w.action = Action::Status,
            Refusal::BadIssue,
        ),
        (
            "moves are not listed",
            |w| {
                w.permission
                    .as_mut()
                    .unwrap()
                    .actions
                    .retain(|one| *one != Action::Move)
            },
            Refusal::NotAllowed,
        ),
        (
            "the issue is in another project",
            |w| w.jira = Some(project("11", "OPS")),
            Refusal::OtherProject,
        ),
        ("a hold", |w| w.held = true, Refusal::Held),
        (
            "a change of the settings",
            |w| w.unchanged = false,
            Refusal::Changed,
        ),
        (
            "the same place",
            |w| w.moved.as_mut().unwrap().1 = Place::Backlog,
            Refusal::BadIssue,
        ),
        (
            "a target that is not listed",
            |w| w.moved.as_mut().unwrap().1 = Place::Sprint(9),
            Refusal::BadTarget,
        ),
        (
            "a closed target",
            |w| w.facts().sprints[0].state = SprintState::Closed,
            Refusal::BadTarget,
        ),
        (
            "a target in a state that is not known",
            |w| w.facts().sprints[0].state = SprintState::Unknown("odd".to_owned()),
            Refusal::BadTarget,
        ),
        (
            "the issue left its place",
            |w| w.facts().lists[0].issues.clear(),
            Refusal::NotThere,
        ),
        (
            "the issue is also in another sprint",
            |w| w.facts().lists[2].issues.push("101".to_owned()),
            Refusal::NotThere,
        ),
        (
            "the issue is in the target already",
            |w| w.facts().lists[1].issues.push("101".to_owned()),
            Refusal::NotThere,
        ),
        (
            "a list is missing",
            |w| drop(w.facts().lists.pop()),
            Refusal::BoardUnknown,
        ),
        (
            "a place has two lists",
            |w| w.facts().lists.push(list(Place::Sprint(6), &[])),
            Refusal::BoardUnknown,
        ),
    ];
    assert!(World::moving().grant("101").is_ok());
    for (what, change, refusal) in cases {
        let mut world = World::moving();
        change(&mut world);
        assert_eq!(world.grant("101"), Err(refusal), "{what}");
    }
    // From a sprint that is closed now, with lists that still name the issue there.
    let mut closed = World::moving();
    closed.moved = Some((vec![Place::Sprint(6)], Place::Sprint(5), Some(facts())));
    closed.facts().lists[0].issues.clear();
    closed.facts().lists[2].issues = vec!["101".to_owned()];
    assert!(closed.grant("101").is_ok());
    closed.facts().sprints[1].state = SprintState::Closed;
    assert_eq!(closed.grant("101"), Err(Refusal::NotThere));
    for bad in ["", "APP-1", "101\"", "101,102"] {
        assert_eq!(World::moving().grant(bad), Err(Refusal::BadIssue), "{bad}");
    }
}

#[test]
fn a_write_client_with_a_move_permit_sends_only_that_move_once() {
    use crate::writes::RankTo;
    let writer =
        || WriteClient::with_permit(&client(SITE), World::moving().grant("101").unwrap()).unwrap();
    let one = ["101".to_owned()];
    let two = ["101".to_owned(), "102".to_owned()];
    let none = RankTo::default();
    let refused = |result: &crate::writes::WriteResult| {
        result.outcome == WriteOutcome::NotSent
            && ["Not allowed", "Not a test server"].contains(&result.title)
    };
    block_on(async {
        let kept = writer();
        // None of these uses the permit up.
        for rank in [
            RankTo {
                before: Some("100".to_owned()),
                ..RankTo::default()
            },
            RankTo {
                after: Some("100".to_owned()),
                ..RankTo::default()
            },
            RankTo {
                field: Some("10019".to_owned()),
                ..RankTo::default()
            },
        ] {
            assert!(
                refused(&kept.move_to_sprint(&one, "5", &rank).await),
                "{rank:?}"
            );
            assert!(refused(
                &kept.move_to_backlog_board(&one, "7", &rank).await.result
            ));
            assert!(refused(&kept.rank_issues(&one, &rank).await.result));
        }
        assert!(refused(&kept.move_to_backlog(&one).await));
        assert!(refused(&kept.move_to_board(&one, "7", &none).await.result));
        // The right one gets as far as the network, which no unit test has. Then the permit is used up.
        let sent = kept.move_to_sprint(&one, "5", &none).await;
        assert!(
            sent.outcome == WriteOutcome::NotSent && !refused(&sent),
            "{sent:?}"
        );
        assert!(refused(&kept.move_to_sprint(&one, "5", &none).await));
    });
    // Another issue, sprint, place or change is refused by the sender itself: no connection is tried.
    let held = crate::writes::outcome::not_sent_transport(true).title;
    let other = ["102".to_owned()];
    block_on(async {
        assert_eq!(writer().move_to_sprint(&two, "5", &none).await.title, held);
        assert_eq!(
            writer().move_to_sprint(&other, "5", &none).await.title,
            held
        );
        assert_eq!(writer().move_to_sprint(&one, "6", &none).await.title, held);
        let backlog = writer().move_to_backlog_board(&one, "7", &none).await;
        assert_eq!(backlog.result.title, held);
        assert_eq!(writer().add_comment("101", "Hello").await.title, held);
    });
}
