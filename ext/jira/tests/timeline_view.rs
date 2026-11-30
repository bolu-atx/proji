//! The project timeline service (stories 5.1 to 5.3), built from a real store that the real save code
//! filled. NONE OF THESE TESTS HAS BEEN RUN. They check rows, ranges, filters, prepared data, frames,
//! blockers and what crosses to TSX. No timing: the 5,000-issue test counts rows.

mod common;

use std::sync::{Arc, Mutex};

use jira::day::Day;
use jira::timeline_view::{
    DetailsRequest, MoveKind, MoveRequest, Service, StepKind, StepRequest, build,
};
use jira::views::filter::Filters;
use jira::views::{Layout, ViewQuery, read_view};

use common::timeline::*;

// ---- rows are the list's rows ------------------------------------------------------------------

#[test]
fn the_rows_are_the_rows_of_the_list_for_the_same_project_and_closed_rows() {
    let (_d, store) = new_store();
    save(
        &store,
        &[
            mk("1", "APP-1", 1).level(1, "Epic"),
            mk("2", "APP-2", 2).parent("1", "APP-1"),
            mk("3", "APP-3", 3).parent("1", "APP-1"),
            mk("4", "APP-4", 4).parent("2", "APP-2"),
            mk("5", "APP-5", 5),
        ],
        &[],
        &[],
    );
    let mut q = query("1");
    q.closed = vec!["2".to_owned()];
    let prepared = prepare(&store, &q);
    let list = read_view(
        &store,
        &ViewQuery {
            view: "project:1".to_owned(),
            layout: Layout::Tree,
            group: jira::views::groups::GroupBy::Status,
            closed: q.closed.clone(),
            sort: jira::views::sort::SortKey::Created,
            reverse: false,
            filters: Filters::default(),
            filter_closed: Vec::new(),
            selected: None,
            selected_index: None,
        },
        2027,
        &jira::sync::clock::Shown {
            now: std::time::SystemTime::UNIX_EPOCH,
            mono: std::time::Duration::ZERO,
            zone: jira::sync::clock::fixed_zone(0),
        },
    )
    .unwrap();
    let list_ids: Vec<&str> = list.rows.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(visible_ids(&prepared), list_ids);
    assert_eq!(
        list_ids,
        ["1", "2", "3", "5"],
        "row 4 hides under the closed row 2"
    );
    // The timeline draws exactly those rows, in that order, with the list's levels and counts.
    let (service, number) = service(prepared);
    let frame = service.frame(&request(number, 0, 10));
    assert_eq!(frame_ids(&frame), list_ids);
    let by_id = |id: &str| frame.rows.iter().find(|r| r.id == id).unwrap();
    for row in &list.rows {
        let mine = by_id(&row.id);
        assert_eq!(mine.level, row.level);
        assert_eq!(mine.count_text, row.count_text);
        assert_eq!(mine.can_open, row.can_open);
        assert_eq!(mine.open, row.open);
    }
    assert!(by_id("2").can_open && !by_id("2").open);
    assert!(by_id("2").name.ends_with("Collapsed."));
}

#[test]
fn closed_and_filtered_out_descendants_still_make_the_calculated_range() {
    let (_d, store) = new_store();
    save(
        &store,
        &[
            mk("1", "APP-1", 1).level(1, "Epic"),
            mk("2", "APP-2", 2)
                .parent("1", "APP-1")
                .dates(Some("2027-02-01"), Some("2027-02-10"))
                .labels(&["a"]),
            mk("3", "APP-3", 3)
                .parent("1", "APP-1")
                .dates(Some("2027-03-01"), Some("2027-03-05"))
                .labels(&["b"]),
        ],
        &[],
        &[],
    );
    let words = "Calculated from children: Feb 1 to Mar 5";
    let open = prepare(&store, &query("1"));
    let (open_service, number) = service(open);
    let details = |s: &Service, n| {
        s.details(&DetailsRequest {
            prepared: n,
            id: "1".to_owned(),
        })
        .unwrap()
    };
    assert_eq!(details(&open_service, number).dates, words);
    // Closed: the children are hidden, the range is the same.
    let mut closed = query("1");
    closed.closed = vec!["1".to_owned()];
    let (closed_service, number) = service(prepare(&store, &closed));
    assert_eq!(details(&closed_service, number).dates, words);
    // Filtered: only label `a` matches, so APP-3 is out, and the range is the same.
    let filtered = with_filters("1", |f| f.labels = vec!["label:a".to_owned()]);
    let prepared = prepare(&store, &filtered);
    assert_eq!(matched(&prepared), ["2"]);
    assert_eq!(
        visible_ids(&prepared),
        ["1", "2"],
        "the parent stays, dimmed"
    );
    let (filtered_service, number) = service(prepared);
    assert_eq!(details(&filtered_service, number).dates, words);
}

// ---- other projects and context parents ----------------------------------------------------------

#[test]
fn a_context_parent_is_a_dimmed_row_and_other_projects_only_fill_blocker_ends() {
    let (_d, store) = new_store();
    save(
        &store,
        &[
            mk("1", "APP-1", 1)
                .parent("50", "OPS-50")
                .dates(Some("2027-02-01"), Some("2027-02-10")),
            // An issue of another project that blocks APP-1.
            mk("60", "OPS-9", 2)
                .project("2", "OPS")
                .dates(None, Some("2027-02-20"))
                .blocks("L1", "1", "APP-1"),
        ],
        &[mk("50", "OPS-50", 3).project("2", "OPS")],
        &[],
    );
    let prepared = prepare(&store, &query("1"));
    assert_eq!(
        visible_ids(&prepared),
        ["50", "1"],
        "the context parent is a row"
    );
    assert!(prepared.visible[0].dimmed);
    assert!(
        prepared.tree.iter().all(|row| row.id != "60"),
        "no row for another project"
    );
    let (service, number) = service(prepared);
    let mut asked = request(number, 0, 10);
    asked.show_all_blockers = true;
    let frame = service.frame(&asked);
    assert!(frame.lines.is_empty());
    assert_eq!(frame.markers.len(), 1);
    assert_eq!(frame.markers[0].key, "OPS-9");
    assert_eq!(
        frame.markers[0].reason,
        jira::timeline_view::MarkerKind::AnotherProject
    );
    // The context parent draws its own saved dates only: it has none, so it is calculated.
    let parent = frame.rows.iter().find(|r| r.id == "50").unwrap();
    assert!(parent.calculated && parent.dimmed);
}

// ---- prepared data, days, frames ------------------------------------------------------------------

#[test]
fn old_prepared_data_is_never_used_after_a_new_one_is_installed() {
    let (_d, store) = new_store();
    save(&store, &[mk("1", "APP-1", 1)], &[], &[]);
    let mut service = Service::new(Arc::new(now));
    let number = service.next_id();
    let first = build(&store, &query("1"), now(), number).unwrap();
    let old = service.install(first);
    assert!(!service.frame(&request(old.prepared, 0, 5)).stale);
    // A new revision (another sync saved an issue), a filter, the closed rows and the project each give
    // a new prepared answer; the old number is then stale.
    save(
        &store,
        &[mk("1", "APP-1", 1), mk("2", "APP-2", 2)],
        &[],
        &[],
    );
    let mut filtered = query("1");
    filtered.filters.labels = vec!["label:z".to_owned()];
    for next in [query("1"), filtered, query("2")] {
        let number = service.next_id();
        let before = service.install(build(&store, &next, now(), number).unwrap());
        assert!(!service.frame(&request(before.prepared, 0, 5)).stale);
        assert!(service.frame(&request(old.prepared, 0, 5)).stale);
        assert!(
            service
                .details(&DetailsRequest {
                    prepared: old.prepared,
                    id: "1".to_owned()
                })
                .is_none()
        );
        let moved = service.mv(&MoveRequest {
            prepared: old.prepared,
            kind: MoveKind::Today,
            zoom: "month".to_owned(),
            position: 0.0,
            width: 800.0,
            selected: None,
            amount: 0.0,
        });
        assert!(moved.stale);
        let step = service.step(&StepRequest {
            prepared: old.prepared,
            kind: StepKind::Next,
            selected: None,
            no_dates_only: false,
        });
        assert!(step.stale);
    }
    // The new revision has the new issue.
    let number = service.next_id();
    let fresh = build(&store, &query("1"), now(), number).unwrap();
    assert_eq!(visible_ids(&fresh), ["1", "2"]);
}

#[test]
fn a_change_of_day_makes_every_answer_stale_until_it_is_prepared_again() {
    let (_d, store) = new_store();
    save(&store, &[mk("1", "APP-1", 1)], &[], &[]);
    let clock = Arc::new(Mutex::new(now()));
    let shared = clock.clone();
    let mut service = Service::new(Arc::new(move || *shared.lock().unwrap()));
    let number = service
        .install(build(&store, &query("1"), service.now(), 7).unwrap())
        .prepared;
    assert!(!service.frame(&request(number, 0, 5)).stale);
    // Midnight passes (or the Mac wakes up on another day).
    clock.lock().unwrap().day = Day::parse("2027-01-21").unwrap();
    assert!(service.frame(&request(number, 0, 5)).stale);
    let read = service.install(build(&store, &query("1"), service.now(), 8).unwrap());
    assert_eq!(read.today_text, "Jan 21");
    assert!(!service.frame(&request(read.prepared, 0, 5)).stale);
}

#[test]
fn a_frame_covers_only_the_asked_rows_and_a_small_margin() {
    let (_d, store) = new_store();
    let issues: Vec<B> = (1..=100)
        .map(|n| mk(&n.to_string(), &format!("APP-{n}"), (n % 27 + 1) as u32))
        .collect();
    save(&store, &issues, &[], &[]);
    let prepared = prepare(&store, &query("1"));
    let (service, number) = service(prepared);
    let frame = service.frame(&request(number, 40, 5));
    assert_eq!(frame.total_rows, 100);
    assert_eq!(frame.row_count, 5 + 2 * jira::timeline::ROW_MARGIN);
    assert_eq!(frame.first_row, 40 - jira::timeline::ROW_MARGIN);
    assert_eq!(frame.rows.len() as u32, frame.row_count);
    assert!(
        frame
            .rows
            .iter()
            .all(|r| r.row >= frame.first_row && r.row < frame.first_row + frame.row_count)
    );
    // What it draws sideways is a few screens, not the whole range.
    assert!(frame.covers_to - frame.covers_from < frame.content_width);
}

#[test]
fn the_keys_of_the_tree_follow_the_rows_and_ask_for_open_and_close() {
    let (_d, store) = new_store();
    save(
        &store,
        &[
            mk("1", "APP-1", 1).level(1, "Epic"),
            mk("2", "APP-2", 2).parent("1", "APP-1"),
            mk("3", "APP-3", 3),
        ],
        &[],
        &[],
    );
    let (service, number) = service(prepare(&store, &query("1")));
    let step = |kind, selected: Option<&str>| {
        service.step(&StepRequest {
            prepared: number,
            kind,
            selected: selected.map(str::to_owned),
            no_dates_only: false,
        })
    };
    assert_eq!(step(StepKind::Next, None).select.as_deref(), Some("1"));
    assert_eq!(step(StepKind::Next, Some("1")).select.as_deref(), Some("2"));
    assert_eq!(
        step(StepKind::Previous, Some("1")).select.as_deref(),
        Some("1"),
        "stops at the first"
    );
    assert_eq!(
        step(StepKind::Next, Some("3")).select.as_deref(),
        Some("3"),
        "stops at the last"
    );
    assert_eq!(
        step(StepKind::Right, Some("1")).select.as_deref(),
        Some("2"),
        "open: go to the first child"
    );
    assert_eq!(
        step(StepKind::Left, Some("2")).select.as_deref(),
        Some("1"),
        "go to the parent"
    );
    let close = step(StepKind::Left, Some("1")).toggle.unwrap();
    assert!(close.id == "1" && !close.open);
    assert!(
        step(StepKind::Toggle, Some("3")).toggle.is_none(),
        "no children, nothing to toggle"
    );
    assert_eq!(step(StepKind::Locate, Some("3")).row, Some(2));
}

// ---- blockers ---------------------------------------------------------------------------------

#[test]
fn blocker_lines_markers_and_date_conflicts() {
    let (_d, store) = new_store();
    save(
        &store,
        &[
            // 1 blocks 2 and 3 and 4. 2 starts before 1 is due: a conflict.
            mk("1", "APP-1", 1)
                .dates(Some("2027-02-01"), Some("2027-02-10"))
                .blocks("L1", "2", "APP-2")
                .blocks("L2", "3", "APP-3")
                .blocks("L3", "4", "APP-4"),
            mk("2", "APP-2", 2).dates(Some("2027-02-05"), Some("2027-02-20")),
            mk("3", "APP-3", 3), // no dates
            mk("4", "APP-4", 4).dates(Some("2027-02-10"), Some("2027-02-12")), // same day: no conflict
        ],
        &[],
        &[],
    );
    let (service, number) = service(prepare(&store, &query("1")));
    // Nothing shows until a row is selected or all lines are on.
    assert!(service.frame(&request(number, 0, 10)).lines.is_empty());
    let mut all = request(number, 0, 10);
    all.show_all_blockers = true;
    let frame = service.frame(&all);
    assert_eq!(frame.lines.len(), 2);
    let conflict = frame.lines.iter().find(|l| l.to_key == "APP-2").unwrap();
    assert!(conflict.conflict.as_deref().unwrap().contains("starts on"));
    assert!(
        frame
            .lines
            .iter()
            .find(|l| l.to_key == "APP-4")
            .unwrap()
            .conflict
            .is_none()
    );
    assert_eq!(frame.markers.len(), 1);
    assert_eq!(
        frame.markers[0].reason,
        jira::timeline_view::MarkerKind::NoDates
    );
    // Only the selected issue's lines, when `b` is off.
    let mut one = request(number, 0, 10);
    one.selected = Some("2".to_owned());
    let selected = service.frame(&one);
    assert_eq!(selected.lines.len(), 1);
    assert_eq!(selected.lines[0].to_key, "APP-2");
    // The details say it in words, also when nothing is drawn.
    let words = service
        .details(&DetailsRequest {
            prepared: number,
            id: "2".to_owned(),
        })
        .unwrap();
    assert_eq!(words.conflicts.len(), 1);
    assert!(words.conflicts[0].contains("APP-2 starts on"));
}

#[test]
fn a_done_blocker_has_no_conflict() {
    let (_d, store) = new_store();
    save(
        &store,
        &[
            mk("1", "APP-1", 1)
                .done()
                .dates(Some("2027-02-01"), Some("2027-02-10"))
                .blocks("L1", "2", "APP-2"),
            mk("2", "APP-2", 2).dates(Some("2027-02-05"), Some("2027-02-20")),
        ],
        &[],
        &[],
    );
    let (service, number) = service(prepare(&store, &query("1")));
    let mut all = request(number, 0, 10);
    all.show_all_blockers = true;
    let frame = service.frame(&all);
    assert_eq!(frame.lines.len(), 1);
    assert!(frame.lines[0].conflict.is_none());
}

// ---- scale, words, secrets -------------------------------------------------------------------------

#[test]
fn five_thousand_issues_and_two_thousand_links_prepare_and_frame_only_what_is_asked() {
    let (_d, store) = new_store();
    let mut issues: Vec<B> = Vec::new();
    for n in 1..=5000u32 {
        let key = format!("APP-{n}");
        let mut issue =
            mk(&n.to_string(), &key, n % 27 + 1).dates(Some("2027-02-01"), Some("2027-04-01"));
        // Four levels: 1 > 2..=11 > 12..=111 > the rest hang off the third level.
        if n > 1 {
            let parent = if n <= 11 {
                1
            } else if n <= 111 {
                (n - 2) % 10 + 2
            } else {
                (n - 12) % 100 + 12
            };
            issue = issue.parent(&parent.to_string(), &format!("APP-{parent}"));
        }
        if n <= 2000 {
            let other = n + 1;
            issue = issue.blocks(
                &format!("L{n}"),
                &other.to_string(),
                &format!("APP-{other}"),
            );
        }
        issues.push(issue);
    }
    save(&store, &issues, &[], &[]);
    let prepared = prepare(&store, &query("1"));
    assert_eq!(prepared.read.total_rows, 5000);
    let (service, number) = service(prepared);
    let mut asked = request(number, 100, 30);
    asked.show_all_blockers = true;
    let frame = service.frame(&asked);
    assert_eq!(frame.rows.len(), 34);
    assert!(frame.lines.len() + frame.markers.len() <= 400);
}

#[test]
fn no_result_holds_a_token_an_account_or_an_email() {
    let (_d, store) = new_store();
    save(
        &store,
        &[
            mk("1", "APP-1", 1)
                .dates(Some("2027-02-01"), Some("2027-02-10"))
                .blocks("L1", "2", "APP-2"),
            mk("2", "APP-2", 2).dates(Some("2027-02-05"), Some("2027-02-20")),
        ],
        &[],
        &[],
    );
    let prepared = prepare(&store, &query("1"));
    let read = format!("{:?}", prepared.read);
    let (service, number) = service(prepared);
    let mut all = request(number, 0, 10);
    all.show_all_blockers = true;
    let frame = format!("{:?}", service.frame(&all));
    let details = format!(
        "{:?}",
        service.details(&DetailsRequest {
            prepared: number,
            id: "2".to_owned()
        })
    );
    for text in [read, frame, details] {
        for secret in ["acc-1", "Test User", "@", "token", "Bearer"] {
            assert!(!text.contains(secret), "found {secret}");
        }
    }
}

#[test]
fn the_notice_and_the_empty_states_are_rusts_words() {
    let (_d, store) = new_store();
    save(&store, &[mk("1", "APP-1", 1)], &[], &[]);
    let read = prepare(&store, &query("1")).read;
    assert_eq!(
        read.notice,
        "Closed issues older than 90 days are not included"
    );
    assert!(read.no_dates_hint.is_some(), "no issue has dates");
    let missing = prepare(&store, &query("77")).read;
    assert!(!missing.found);
    assert_eq!(missing.empty.unwrap().text, "This project is not saved.");
    let none = prepare(&store, &query("2")).read;
    assert_eq!(
        none.empty.unwrap().text,
        "No issues are saved for this project yet."
    );
    let nothing = prepare(
        &store,
        &with_filters("1", |f| f.labels = vec!["label:q".to_owned()]),
    )
    .read;
    assert_eq!(nothing.empty.unwrap().text, "No issues match these filters");
    assert!(nothing.filters.chips[0].missing);
}

#[test]
fn a_padded_frame_covers_more_dates_but_keeps_the_lanes_own_position() {
    let (_d, store) = new_store();
    save(
        &store,
        &[mk("1", "APP-1", 1).dates(Some("2027-02-01"), Some("2027-02-10"))],
        &[],
        &[],
    );
    let (service, number) = service(prepare(&store, &query("1")));
    let plain = service.frame(&request(number, 0, 5));
    let mut padded_request = request(number, 0, 5);
    padded_request.pad = 400.0;
    let padded = service.frame(&padded_request);
    assert_eq!(padded.position, plain.position, "the lane's own place");
    assert_eq!(padded.offset, plain.offset);
    assert!(padded.covers_from <= plain.covers_from);
    assert!(padded.covers_to >= plain.covers_to);
    assert!(padded.covers_to - padded.covers_from > plain.covers_to - plain.covers_from);
}
