//! Story 4.5: blocked, blocking and unknown markers in the issue list, and the Blocked filter. Built from a real store that the real save code filled. The rules themselves are tested in
//! `src/blockers/tests.rs`: these tests check that the list uses them and that rows and filters agree.
//! NONE OF THESE TESTS HAS BEEN RUN. No timing: the 5,000-issue test counts rows only.

mod common;

use jira::views::choices::ChoicesQuery;
use jira::views::filter::{BLOCKED, BLOCKING, FilterKind, NONE, UNKNOWN};
use jira::views::{Layout, ViewQuery, ViewRow, read_choices};
use serde_json::json;

use common::batch::commit;
use common::blocker_data::*;
use jira::store::Store;

// ---- the markers --------------------------------------------------------------------------------

#[test]
fn open_done_mixed_and_unknown_blockers_give_the_right_marker_and_words() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            mk("1", "APP-1", 1), // blocked by 2 (open), 3 (done) and 4 (unknown): blocked, one open blocker
            mk("2", "APP-2", 2).blocks("L1", "1", "APP-1", Some("new")),
            mk("3", "APP-3", 3)
                .done()
                .blocks("L2", "1", "APP-1", Some("done")),
            mk("4", "APP-4", 4)
                .no_category()
                .blocks("L3", "1", "APP-1", None),
            mk("5", "APP-5", 5).blocked_by("L4", "3", "APP-3", Some("done")), // only a done blocker: clear
            mk("6", "APP-6", 6).blocked_by("L5", "4", "APP-4", None), // only an unknown blocker: unknown
            mk("7", "APP-7", 7).blocked_by("L6", "8", "APP-8", None), // the odd category is unknown too
            mk("8", "APP-8", 8).odd_category(),
            mk("9", "APP-9", 9)
                .blocked_by("L7", "2", "APP-2", None)
                .blocked_by("L8", "10", "APP-10", None), // two open blockers
            mk("10", "APP-10", 10),
        ],
    );
    for layout in [Layout::Tree, Layout::Status] {
        let r = read(&store, &query(layout));
        let one = row(&r, "1");
        assert_eq!(
            one.blocked.as_ref().unwrap().label,
            "1",
            "{layout:?}: only open blockers count"
        );
        assert_eq!(tip(&one.blocked), "1 open blocker. Blocked by APP-2");
        assert!(one.blocked_unknown.is_none(), "blocked wins over unknown");
        assert!(
            bare(row(&r, "5")),
            "all blockers done: clear, with no marker"
        );
        let six = row(&r, "6");
        assert!(six.blocked.is_none(), "unknown is never shown as blocked");
        assert_eq!(six.blocked_unknown.as_ref().unwrap().label, "");
        assert_eq!(
            tip(&six.blocked_unknown),
            "It is not known whether APP-4 is done"
        );
        assert!(
            row(&r, "7").blocked_unknown.is_some(),
            "an unrecognized category is unknown"
        );
        let nine = row(&r, "9");
        assert_eq!(
            tip(&nine.blocked),
            "2 open blockers. Blocked by APP-2 and APP-10"
        );
        // The words are in the accessible name.
        assert!(
            one.name.contains(" 1 open blocker. Blocked by APP-2."),
            "{}",
            one.name
        );
        assert!(
            six.name.contains(" It is not known whether APP-4 is done."),
            "{}",
            six.name
        );
    }
}

#[test]
fn a_done_issue_shows_no_blocked_or_unknown_marker_even_with_open_blockers() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            mk("1", "APP-1", 1),
            mk("2", "APP-2", 2)
                .done()
                .blocked_by("L1", "1", "APP-1", None),
            mk("3", "APP-3", 3)
                .done()
                .blocked_by("L2", "9", "APP-9", None), // unknown blocker
        ],
    );
    let r = read(&store, &query(Layout::Tree));
    assert!(row(&r, "2").blocked.is_none() && row(&r, "2").blocked_unknown.is_none());
    assert!(row(&r, "3").blocked.is_none() && row(&r, "3").blocked_unknown.is_none());
    // Its blocker still blocks nothing that is done.
    assert!(
        row(&r, "1").blocking.is_none(),
        "APP-1 blocks only a done issue"
    );
    for id in [BLOCKED, UNKNOWN, BLOCKING] {
        assert!(
            keys(&read(&store, &blocked_only(Layout::Tree, &[id]))).is_empty(),
            "{id}"
        );
    }
}

#[test]
fn both_directions_give_blocked_and_blocking_and_a_row_can_have_both() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            // The link is saved from the blocker's side, or from the blocked side, or from both.
            mk("1", "APP-1", 1).blocks("L1", "2", "APP-2", Some("new")),
            mk("2", "APP-2", 2).blocks("L2", "3", "APP-3", Some("new")),
            mk("3", "APP-3", 3).blocked_by("L2", "2", "APP-2", Some("new")),
        ],
    );
    let r = read(&store, &query(Layout::Tree));
    assert_eq!(tip(&row(&r, "1").blocking), "Blocks APP-2");
    assert!(row(&r, "1").blocked.is_none());
    let two = row(&r, "2");
    assert_eq!(tip(&two.blocked), "1 open blocker. Blocked by APP-1");
    assert_eq!(tip(&two.blocking), "Blocks APP-3");
    assert_eq!(two.blocking.as_ref().unwrap().label, "1");
    assert!(two.name.contains("Blocked by APP-1.") && two.name.contains("Blocks APP-3."));
    assert_eq!(
        tip(&row(&r, "3").blocked),
        "1 open blocker. Blocked by APP-2"
    );
    assert!(row(&r, "3").blocking.is_none());
}

#[test]
fn a_blocker_in_another_project_and_one_known_only_from_a_link_target_still_count() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            mk("1", "APP-1", 1)
                .blocked_by("L1", "50", "OPS-50", Some("new")) // saved, in another project
                .blocked_by("L2", "99", "FAR-99", Some("indeterminate")), // not saved: known from the link only
            mk("50", "OPS-50", 2).project("2", "OPS"),
            mk("2", "APP-2", 3).blocked_by("L3", "98", "FAR-98", Some("done")), // link target is done: clear
            mk("3", "APP-3", 4).blocked_by("L4", "97", "FAR-97", None), // link target with no status: unknown
        ],
    );
    // In the project view the other project's issue is not a row, but it still blocks.
    let r = read(
        &store,
        &ViewQuery {
            view: "project:1".to_owned(),
            ..query(Layout::Tree)
        },
    );
    assert_eq!(
        tip(&row(&r, "1").blocked),
        "2 open blockers. Blocked by FAR-99 and OPS-50"
    );
    assert!(bare(row(&r, "2")));
    assert_eq!(
        tip(&row(&r, "3").blocked_unknown),
        "It is not known whether FAR-97 is done"
    );
    assert!(r.rows.iter().all(|row| row.id != "50"));
}

#[test]
fn a_blocker_known_only_by_its_id_is_unknown_and_named_as_not_saved() {
    let (_d, store) = new_store();
    let no_key = json!({"id": "L1", "type": kind_named("Blocks"), "inwardIssue": reference_to("77", None, None)});
    save_all(&store, &[mk("1", "APP-1", 1).link(no_key)]);
    let r = read(&store, &query(Layout::Tree));
    assert_eq!(
        tip(&row(&r, "1").blocked_unknown),
        "It is not known whether an issue that is not saved is done"
    );
    assert!(row(&r, "1").blocked.is_none());
}

#[test]
fn a_link_of_another_type_is_never_a_blocker_and_the_name_check_ignores_case() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            mk("1", "APP-1", 1).related("L1", "Relates", "2", "APP-2"),
            mk("2", "APP-2", 2),
            mk("3", "APP-3", 3).related("L2", "Duplicate", "2", "APP-2"),
            mk("4", "APP-4", 4)
                .link(json!({"id": "L3", "type": kind_named("  BLOCKS "), "inwardIssue": reference_to("2", Some("APP-2"), Some("new"))})),
        ],
    );
    let r = read(&store, &query(Layout::Tree));
    assert!(bare(row(&r, "1")) && bare(row(&r, "3")));
    assert!(
        row(&r, "2").blocked.is_none() && row(&r, "2").blocked_unknown.is_none(),
        "row 2 is only blocking, never blocked"
    );
    assert_eq!(
        tip(&row(&r, "4").blocked),
        "1 open blocker. Blocked by APP-2"
    );
    assert_eq!(tip(&row(&r, "2").blocking), "Blocks APP-4");
}

#[test]
fn a_saved_issue_overrides_what_the_link_says_about_its_status() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            // The link says APP-2 is open, but APP-2 is saved as done: not blocked.
            mk("1", "APP-1", 1).blocked_by("L1", "2", "APP-2", Some("new")),
            mk("2", "APP-2", 2).done(),
            // The link says APP-4 is done, but APP-4 is saved as open: blocked.
            mk("3", "APP-3", 3).blocked_by("L2", "4", "APP-4", Some("done")),
            mk("4", "APP-4", 4),
        ],
    );
    let r = read(&store, &query(Layout::Tree));
    assert!(bare(row(&r, "1")));
    assert_eq!(
        tip(&row(&r, "3").blocked),
        "1 open blocker. Blocked by APP-4"
    );
}

#[test]
fn context_issues_follow_the_same_rules_as_blockers_and_as_dimmed_rows() {
    let (_d, store) = new_store();
    // 100 is a context parent (not in "mine", dimmed) that is blocked by APP-3. 5 is mine, under it.
    // 6 is mine, under 101 and blocked by it. The link calls 101 open, but the saved context issue is done.
    let child = mk("5", "APP-5", 5).who("acc-1").parent("100", "OPS-100");
    let other = mk("6", "APP-6", 6)
        .who("acc-1")
        .parent("101", "OPS-101")
        .blocked_by("L2", "101", "OPS-101", Some("new"));
    let blocker = mk("3", "APP-3", 3).blocks("L1", "100", "OPS-100", Some("new"));
    let ctx_parent = mk("100", "OPS-100", 1).project("2", "OPS").cat("new");
    let ctx_done = mk("101", "OPS-101", 2).project("2", "OPS").done();
    commit(
        &store,
        &full_batch(&[child, other, blocker], &[ctx_parent, ctx_done]),
    );
    let r = read(
        &store,
        &ViewQuery {
            view: "mine".to_owned(),
            ..query(Layout::Tree)
        },
    );
    let parent = row(&r, "100");
    assert!(parent.dimmed);
    assert_eq!(
        tip(&parent.blocked),
        "1 open blocker. Blocked by APP-3",
        "a dimmed row follows the same rules"
    );
    assert!(
        bare(row(&r, "6")),
        "the saved context issue wins over the link: done"
    );
    assert!(
        r.rows.iter().all(|row| row.id != "3"),
        "the blocker is not mine, and is no row"
    );
}

#[test]
fn a_view_with_no_links_has_no_markers_and_the_choices_still_show() {
    let (_d, store) = new_store();
    save_all(&store, &[mk("1", "APP-1", 1)]);
    let r = read(&store, &query(Layout::Tree));
    assert!(r.rows.iter().all(bare));
    let c = read_choices(&store, &blocked_choices(&[], "")).unwrap();
    assert_eq!(
        c.choices.iter().map(|c| c.count).collect::<Vec<_>>(),
        [0, 0, 0]
    );
}

// ---- markers and filters agree ----------------------------------------------------------------------

/// Every state: 10 blocked, 11 blocked and blocking, 12 blocked, 13 unknown, 14 done with an open blocker, 15
/// clear, 16 blocks a done issue only, 17 done, 18 blocks an issue whose state is unknown, 19 unknown state
/// and blocked, 20 blocks three open issues.
fn every_state(store: &Store) {
    save_all(
        store,
        &[
            mk("10", "APP-10", 1).blocked_by("L1", "20", "APP-20", None),
            mk("11", "APP-11", 2)
                .blocked_by("L2", "20", "APP-20", None)
                .blocks("L3", "12", "APP-12", None),
            mk("12", "APP-12", 3),
            mk("13", "APP-13", 4).blocked_by("L4", "90", "FAR-90", None),
            mk("14", "APP-14", 5)
                .done()
                .blocked_by("L5", "20", "APP-20", None),
            mk("15", "APP-15", 6),
            mk("16", "APP-16", 7).blocks("L6", "17", "APP-17", None),
            mk("17", "APP-17", 8).done(),
            mk("18", "APP-18", 9).blocks("L7", "19", "APP-19", None),
            mk("19", "APP-19", 10).no_category(),
            mk("20", "APP-20", 11),
        ],
    );
}

#[test]
fn the_markers_and_the_filter_choices_agree_for_every_state_in_both_layouts() {
    let (_d, store) = new_store();
    every_state(&store);
    for layout in [Layout::Tree, Layout::Status] {
        let all = read(&store, &query(layout));
        let with = |pick: fn(&ViewRow) -> bool| -> Vec<String> {
            let mut v: Vec<String> = all
                .rows
                .iter()
                .filter(|r| !r.key.is_empty() && pick(r))
                .map(|r| r.key.clone())
                .collect();
            v.sort();
            v
        };
        let by_filter = |id: &str| -> Vec<String> {
            let mut v: Vec<String> = keys(&read(&store, &blocked_only(layout, &[id])))
                .iter()
                .map(|s| (*s).to_owned())
                .collect();
            v.sort();
            v
        };
        assert_eq!(
            by_filter(BLOCKED),
            with(|r| r.blocked.is_some()),
            "{layout:?} blocked"
        );
        assert_eq!(
            by_filter(BLOCKING),
            with(|r| r.blocking.is_some()),
            "{layout:?} blocking"
        );
        assert_eq!(
            by_filter(UNKNOWN),
            with(|r| r.blocked_unknown.is_some()),
            "{layout:?} unknown"
        );
        // The states themselves.
        assert_eq!(by_filter(BLOCKED), ["APP-10", "APP-11", "APP-12", "APP-19"]);
        assert_eq!(
            by_filter(BLOCKING),
            ["APP-11", "APP-20"].map(String::from),
            "18 blocks an unknown issue, 16 a done one"
        );
        assert_eq!(by_filter(UNKNOWN), ["APP-13"]);
        assert!(
            bare(row(&all, "14"))
                && bare(row(&all, "15"))
                && bare(row(&all, "16"))
                && bare(row(&all, "18"))
        );
    }
}

#[test]
fn choices_of_one_type_are_or_and_other_types_are_and_and_matches_keep_their_parents() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            mk("1", "APP-1", 1), // a parent that matches nothing
            mk("2", "APP-2", 2)
                .parent("1", "APP-1")
                .blocked_by("L1", "9", "APP-9", None)
                .label("a"),
            mk("3", "APP-3", 3)
                .parent("1", "APP-1")
                .blocked_by("L2", "90", "FAR-90", None)
                .label("b"), // unknown
            mk("4", "APP-4", 4)
                .blocked_by("L3", "9", "APP-9", None)
                .label("b"),
            mk("9", "APP-9", 9),
        ],
    );
    let r = read(&store, &blocked_only(Layout::Tree, &[BLOCKED]));
    assert_eq!(
        keys(&r),
        ["APP-1", "APP-2", "APP-4"],
        "blocked matches 2 and 4, the parent stays"
    );
    assert!(row(&r, "1").dimmed, "the parent does not match");
    let r = read(&store, &blocked_only(Layout::Tree, &[BLOCKED, UNKNOWN]));
    assert_eq!(
        keys(&r),
        ["APP-1", "APP-2", "APP-3", "APP-4"],
        "OR inside the type"
    );
    let mut q = blocked_only(Layout::Tree, &[BLOCKED, UNKNOWN]);
    q.filters.labels = vec!["label:b".to_owned()];
    assert_eq!(
        keys(&read(&store, &q)),
        ["APP-1", "APP-3", "APP-4"],
        "AND with another type"
    );
    // `none` is not a choice of this type: it matches nothing.
    assert!(keys(&read(&store, &blocked_only(Layout::Tree, &[NONE]))).is_empty());
    assert!(
        keys(&read(
            &store,
            &blocked_only(Layout::Tree, &["blocked:other"])
        ))
        .is_empty()
    );
}

fn blocked_choices(selected: &[&str], text: &str) -> ChoicesQuery {
    ChoicesQuery {
        view: "all".to_owned(),
        kind: FilterKind::Blocked,
        selected: selected.iter().map(|s| (*s).to_owned()).collect(),
        text: text.to_owned(),
    }
}

#[test]
fn the_blocked_choices_always_show_with_counts_also_zero_and_have_no_none_choice() {
    let (_d, store) = new_store();
    every_state(&store);
    let c = read_choices(&store, &blocked_choices(&[], "")).unwrap();
    assert_eq!(c.title, "Blocked");
    let ids: Vec<&str> = c.choices.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, [BLOCKED, BLOCKING, UNKNOWN]);
    assert_eq!(
        c.choices.iter().map(|c| c.count).collect::<Vec<_>>(),
        [4, 2, 1]
    );
    assert!(c.choices.iter().all(|c| !c.none && !c.missing));
    assert_eq!(c.choices[0].name, "Blocked (Has an open blocker), 4 issues");
    assert_eq!(
        c.choices[2].name,
        "Unknown (Blocked state is not known), 1 issue"
    );
    // The search narrows the list, a chosen unknown ID is listed as no longer available.
    let narrow = read_choices(&store, &blocked_choices(&[], "blocking")).unwrap();
    assert_eq!(narrow.choices.len(), 1);
    assert_eq!(narrow.choices[0].id, BLOCKING);
    let missing = read_choices(&store, &blocked_choices(&["blocked:gone", NONE], "")).unwrap();
    assert_eq!(missing.choices.iter().filter(|c| c.missing).count(), 2);
    assert!(
        missing
            .choices
            .iter()
            .filter(|c| c.missing)
            .all(|c| c.count_text == "no longer available")
    );
    // An empty store still lists the three, with a count of 0.
    let (_e, empty) = new_store();
    let c = read_choices(&empty, &blocked_choices(&[], "")).unwrap();
    assert_eq!(c.choices.len(), 3);
}

#[test]
fn the_menu_chips_and_kinds_know_the_blocked_type() {
    let (_d, store) = new_store();
    every_state(&store);
    let r = read(
        &store,
        &blocked_only(Layout::Tree, &[BLOCKED, "blocked:gone"]),
    );
    let titles: Vec<&str> = r.filters.kinds.iter().map(|k| k.title.as_str()).collect();
    assert_eq!(
        titles,
        ["Status", "Assignee", "Label", "Version", "Blocked"]
    );
    assert_eq!(r.filters.kinds[4].chosen_text, "2 chosen");
    let chips: Vec<&str> = r.filters.chips.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(
        chips,
        [
            "Blocked: Blocked",
            "Blocked: Unknown choice (no longer available)"
        ]
    );
    assert!(r.filters.chips[1].missing);
    assert!(r.filters.active && r.filtered);
}
