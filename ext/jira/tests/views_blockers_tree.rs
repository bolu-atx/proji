//! Story 4.5, part 2: the closed-parent marker, updates after a delta, and the size of a read. Built from a real
//! store that the real save code filled (see `views_blockers.rs` for the markers and the filter).
//! NONE OF THESE TESTS HAS BEEN RUN. No timing: the 5,000-issue test counts rows only.

mod common;

use jira::store::Store;
use jira::views::Layout;
use jira::views::filter::{BLOCKED, UNKNOWN};

use common::blocker_data::*;

// ---- closed parents -----------------------------------------------------------------------------------

/// A parent 1 with: 2 and 3 blocked, 4 done and blocked, 5 unknown, 6 clear. 7 is the open blocker.
fn family(store: &Store) {
    save_all(
        store,
        &[
            mk("1", "APP-1", 1),
            mk("2", "APP-2", 2)
                .parent("1", "APP-1")
                .blocked_by("L1", "7", "APP-7", None)
                .label("x"),
            mk("3", "APP-3", 3)
                .parent("1", "APP-1")
                .blocked_by("L2", "7", "APP-7", None),
            mk("4", "APP-4", 4)
                .parent("1", "APP-1")
                .done()
                .blocked_by("L3", "7", "APP-7", None),
            mk("5", "APP-5", 5)
                .parent("1", "APP-1")
                .blocked_by("L4", "90", "FAR-90", None)
                .label("x"),
            mk("6", "APP-6", 6).parent("1", "APP-1"),
            mk("7", "APP-7", 7),
        ],
    );
}

#[test]
fn a_closed_parent_counts_blocked_and_unknown_issues_below_it_and_never_done_ones() {
    let (_d, store) = new_store();
    family(&store);
    let r = read(&store, &closed(&["1"]));
    let parent = row(&r, "1");
    assert_eq!(
        tip(&parent.below_blocked),
        "2 issues below are blocked, 1 issue below is unknown"
    );
    assert_eq!(parent.below_blocked.as_ref().unwrap().label, "3 below");
    assert!(
        parent
            .name
            .contains("2 issues below are blocked, 1 issue below is unknown.")
    );
    assert!(
        parent.blocked.is_none() && parent.blocked_unknown.is_none(),
        "the parent is not blocked"
    );
    // An open parent shows nothing, and so do the children, which have their own markers.
    let open = read(&store, &query(Layout::Tree));
    assert!(row(&open, "1").below_blocked.is_none());
    assert_eq!(row(&open, "2").blocked.as_ref().unwrap().label, "1");
    // The status layout has no such marker, and neither do its group headers.
    let status = read(&store, &query(Layout::Status));
    assert!(status.rows.iter().all(|r| r.below_blocked.is_none()));
}

#[test]
fn the_counts_of_a_closed_parent_follow_the_filters() {
    let (_d, store) = new_store();
    family(&store);
    // Label x: 2 (blocked) and 5 (unknown) match. 3 is blocked but does not match.
    let mut q = closed(&["1"]);
    q.filters.labels = vec!["label:x".to_owned()];
    q.filter_closed = vec!["1".to_owned()]; // while a filter is on, Rust reads this list
    q.closed = Vec::new();
    let r = read(&store, &q);
    assert_eq!(
        tip(&row(&r, "1").below_blocked),
        "1 issue below is blocked, 1 issue below is unknown"
    );
    assert!(row(&r, "1").dimmed);
    // Only the unknown ones.
    q.filters.labels = Vec::new();
    q.filters.blocked = vec![UNKNOWN.to_owned()];
    assert_eq!(
        tip(&row(&read(&store, &q), "1").below_blocked),
        "1 issue below is unknown"
    );
    // Only the done issue matches (it is blocked, but done): nothing below counts, so the parent says nothing.
    q.filters.blocked = Vec::new();
    q.filters.statuses = vec!["status:done:done".to_owned()];
    let r = read(&store, &q);
    assert_eq!(keys(&r), ["APP-1"], "the closed parent hides the match");
    assert!(row(&r, "1").below_blocked.is_none());
}

#[test]
fn a_dimmed_parent_is_not_counted_but_the_issues_below_it_are() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            mk("20", "APP-20", 1),
            mk("21", "APP-21", 2)
                .parent("20", "APP-20")
                .blocked_by("L1", "30", "APP-30", None), // blocked, dimmed
            mk("22", "APP-22", 3)
                .parent("21", "APP-21")
                .blocked_by("L2", "30", "APP-30", None)
                .label("x"),
            mk("30", "APP-30", 4),
        ],
    );
    let mut q = query(Layout::Tree);
    q.filters.labels = vec!["label:x".to_owned()];
    q.filter_closed = vec!["20".to_owned()];
    let r = read(&store, &q);
    assert_eq!(
        tip(&row(&r, "20").below_blocked),
        "1 issue below is blocked",
        "21 is dimmed and adds nothing"
    );
    q.filter_closed = vec!["21".to_owned()];
    let r = read(&store, &q);
    assert!(row(&r, "21").dimmed);
    assert_eq!(
        tip(&row(&r, "21").blocked),
        "1 open blocker. Blocked by APP-30",
        "a dimmed row has its own marker"
    );
    assert_eq!(
        tip(&row(&r, "21").below_blocked),
        "1 issue below is blocked"
    );
    assert!(row(&r, "20").below_blocked.is_none(), "open");
}

#[test]
fn deep_trees_and_parent_loops_are_counted_once_and_hide_no_issue() {
    let (_d, store) = new_store();
    // A chain of 60 levels with a blocked leaf, and a loop of two parents with a blocked child.
    let mut issues = vec![mk("1000", "APP-1000", 1)];
    for n in 1..60u32 {
        issues.push(
            mk(&format!("{}", 1000 + n), &format!("APP-{}", 1000 + n), 1)
                .parent(&format!("{}", 999 + n), &format!("APP-{}", 999 + n)),
        );
    }
    issues.push(
        mk("2000", "APP-2000", 2)
            .parent("1059", "APP-1059")
            .blocked_by("L1", "3000", "APP-3000", None),
    );
    issues.push(mk("3000", "APP-3000", 3));
    issues.push(mk("30", "APP-30", 4).parent("31", "APP-31"));
    issues.push(mk("31", "APP-31", 5).parent("30", "APP-30"));
    issues.push(
        mk("32", "APP-32", 6)
            .parent("30", "APP-30")
            .blocked_by("L2", "3000", "APP-3000", None),
    );
    save_all(&store, &issues);
    let r = read(&store, &closed(&["1000", "1030", "30"]));
    assert_eq!(
        tip(&row(&r, "1000").below_blocked),
        "1 issue below is blocked"
    );
    assert!(
        r.rows.iter().all(|x| x.id != "1031"),
        "hidden below the closed 1000"
    );
    // Close only a middle parent.
    let r = read(&store, &closed(&["1030"]));
    assert_eq!(
        tip(&row(&r, "1030").below_blocked),
        "1 issue below is blocked"
    );
    assert!(row(&r, "1000").below_blocked.is_none());
    // The loop is cut at the oldest issue (30). 30 is closed: 32 is counted once.
    let r = read(&store, &closed(&["30"]));
    assert_eq!(
        tip(&row(&r, "30").below_blocked),
        "1 issue below is blocked"
    );
    let open = read(&store, &query(Layout::Tree));
    assert_eq!(open.rows.len(), 60 + 2 + 3, "no issue is hidden");
}

// ---- updates --------------------------------------------------------------------------------------------

#[test]
fn a_delta_that_changes_a_link_a_link_target_or_a_status_changes_the_list_after_that_sync() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            mk("1", "APP-1", 1).blocks("L1", "2", "APP-2", Some("new")),
            mk("2", "APP-2", 2),
            mk("3", "APP-3", 3).blocked_by("L2", "99", "FAR-99", Some("new")),
            mk("4", "APP-4", 4).blocked_by("L3", "5", "APP-5", None),
            mk("5", "APP-5", 5),
        ],
    );
    let before = read(&store, &query(Layout::Tree));
    assert!(
        row(&before, "2").blocked.is_some()
            && row(&before, "3").blocked.is_some()
            && row(&before, "4").blocked.is_some()
    );
    // 1. The link L1 is removed: the delta fetched APP-1 with a complete, empty list.
    delta(&store, T2, &[mk("1", "APP-1", 1)]);
    let r1 = read(&store, &query(Layout::Tree));
    assert!(
        r1.revision > before.revision,
        "the revision moves, so the UI reads again"
    );
    assert!(
        row(&r1, "2").blocked.is_none(),
        "the removed link no longer blocks"
    );
    // 2. The status of a link target changes (FAR-99 is not a saved issue).
    delta(
        &store,
        "2027-01-15T12:00:00Z",
        &[mk("3", "APP-3", 3).blocked_by("L2", "99", "FAR-99", Some("done"))],
    );
    let r2 = read(&store, &query(Layout::Tree));
    assert!(r2.revision > r1.revision);
    assert!(
        row(&r2, "3").blocked.is_none(),
        "the link target is done now"
    );
    // 3. The status of a saved issue changes: APP-5 is done, then open again.
    // A real delta still lists the link: its absence would mean the link was
    // deleted (step 1 shows what that does).
    delta(
        &store,
        "2027-01-15T13:00:00Z",
        &[mk("5", "APP-5", 5).done().blocks("L3", "4", "APP-4", None)],
    );
    let r3 = read(&store, &query(Layout::Tree));
    assert!(r3.revision > r2.revision);
    assert!(
        row(&r3, "4").blocked.is_none() && row(&r3, "4").blocked_unknown.is_none(),
        "a done blocker"
    );
    delta(
        &store,
        "2027-01-15T14:00:00Z",
        &[mk("5", "APP-5", 5).blocks("L3", "4", "APP-4", None)],
    );
    assert!(
        row(&read(&store, &query(Layout::Tree)), "4")
            .blocked
            .is_some()
    );
    // 4. A delta that changes nothing keeps the revision.
    let steady = read(&store, &query(Layout::Tree)).revision;
    delta(
        &store,
        "2027-01-15T15:00:00Z",
        &[mk("5", "APP-5", 5).blocks("L3", "4", "APP-4", None)],
    );
    assert_eq!(read(&store, &query(Layout::Tree)).revision, steady);
}

// ---- size ----------------------------------------------------------------------------------------------------

#[test]
fn five_thousand_issues_with_ten_thousand_links_are_read_whole_and_correctly() {
    let (_d, store) = new_store();
    let n = 5000u32;
    let issues: Vec<B> = (1..=n)
        .map(|i| {
            let mut b = mk(&i.to_string(), &format!("APP-{i}"), 1 + i % 28);
            // Issue i blocks i+1 and i+2 (about 10,000 links).
            for (step, tag) in [(1, "a"), (2, "b")] {
                if i + step <= n {
                    b = b.blocks(
                        &format!("L{i}{tag}"),
                        &(i + step).to_string(),
                        &format!("APP-{}", i + step),
                        None,
                    );
                }
            }
            b
        })
        .collect();
    save_all(&store, &issues);
    for layout in [Layout::Tree, Layout::Status] {
        let r = read(&store, &query(layout));
        assert_eq!(r.rows.iter().filter(|x| !x.key.is_empty()).count(), 5000);
        let mid = row(&r, "3000");
        assert_eq!(mid.blocked.as_ref().unwrap().label, "2");
        assert_eq!(
            tip(&mid.blocked),
            "2 open blockers. Blocked by APP-2998 and APP-2999"
        );
        assert!(row(&r, "1").blocked.is_none() && row(&r, "5000").blocking.is_none());
        let blocked = read(&store, &blocked_only(layout, &[BLOCKED]));
        assert_eq!(keys(&blocked).len(), 4999);
    }
}
