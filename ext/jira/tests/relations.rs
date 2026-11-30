//! Story 4.2: the relationships of one issue (`src/relations.rs`), read from a real store that the real
//! save code filled. The blocker RULES are tested in `src/blockers/tests.rs`: these tests check that the
//! pane's data uses them, and the sections, the order, the texts and the plans of the queries.
//! NONE OF THESE TESTS HAS BEEN RUN. No timing: the 500-children test counts rows only.

mod common;

use jira::relations::read::{CHILDREN_SQL, links_sql};
use jira::relations::{self, RelEntry, RelRow, RelRowKind, RelationsView};
use jira::store::Store;
use jira::views::StatusKind;
use jira::views::text::COUNT_TIP;
use serde_json::{Value, json};

use common::batch::commit;
use common::blocker_data::*;
use common::{EMAIL, assert_clean};

fn view(store: &Store, id: &str) -> RelationsView {
    relations::view(store, id, &shown()).unwrap()
}

/// `S:Title` for a section, `G:name` for a group and the entry ID for an entry.
fn shape(v: &RelationsView) -> Vec<String> {
    v.rows
        .iter()
        .map(|row| match row.kind {
            RelRowKind::Section => format!("S:{}", row.text),
            RelRowKind::Group => format!("G:{}", row.text),
            RelRowKind::Entry => row.entry.as_ref().unwrap().entry_id.clone(),
        })
        .collect()
}

fn section<'a>(v: &'a RelationsView, id: &str) -> &'a RelRow {
    v.rows
        .iter()
        .find(|row| row.id == format!("section:{id}"))
        .unwrap_or_else(|| panic!("no section {id}: {:?}", shape(v)))
}

fn entry<'a>(v: &'a RelationsView, entry_id: &str) -> &'a RelEntry {
    v.rows
        .iter()
        .filter_map(|row| row.entry.as_ref())
        .find(|e| e.entry_id == entry_id)
        .unwrap_or_else(|| panic!("no entry {entry_id}: {:?}", shape(v)))
}

/// A link of another type and direction names. This issue holds it, with the other issue as the source
/// (`inward`) or the target (`outward`).
fn typed(b: B, link: &str, names: (&str, &str, &str), source: bool, other: (&str, &str)) -> B {
    let (name, inward, outward) = names;
    let (other, key) = other;
    let kind = json!({"id": "10009", "name": name, "inward": inward, "outward": outward});
    let r = reference_to(other, Some(key), Some("new"));
    let side = if source {
        "outwardIssue"
    } else {
        "inwardIssue"
    };
    b.link(json!({"id": link, "type": kind, side: r}))
}

fn save_with(store: &Store, issues: &[B], context: &[B], unavailable: &[&str]) {
    let mut b = full_batch(issues, context);
    b.unavailable = unavailable.iter().map(|s| (*s).to_owned()).collect();
    commit(store, &b);
}

// ---- sections and order -------------------------------------------------------------------------

#[test]
fn every_section_shows_in_the_documented_order() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            mk("1", "APP-1", 1),
            mk("2", "APP-2", 2).parent("1", "APP-1"), // the issue under test: parent 1
            mk("3", "APP-3", 3).parent("2", "APP-2"), // child
            mk("4", "APP-4", 4).blocks("L1", "2", "APP-2", Some("new")), // blocks 2
            typed(
                mk("5", "APP-5", 5),
                "L2",
                ("Duplicate", "is duplicated by", "duplicates"),
                true,
                ("2", "APP-2"),
            ),
            mk("6", "APP-6", 6).blocked_by("L3", "2", "APP-2", Some("new")), // 2 blocks 6
        ],
    );
    let v = view(&store, "2");
    assert_eq!(
        shape(&v),
        [
            "S:Parents",
            "parents:1",
            "S:Children",
            "children:3",
            "S:Blocked by",
            "blocked-by:4",
            "S:Blocks",
            "blocks:6",
            "S:Other links",
            "G:is duplicated by",
            "link:L2",
        ]
    );
    assert_eq!(v.parent_id.as_deref(), Some("1"));
    assert_eq!(v.first_child_id.as_deref(), Some("3"));
    assert_eq!(v.first_open_blocker_id.as_deref(), Some("4"));
}

#[test]
fn empty_sections_are_left_out_and_an_issue_with_nothing_has_no_rows() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            mk("1", "APP-1", 1),
            mk("2", "APP-2", 2).parent("1", "APP-1"),
        ],
    );
    let child = view(&store, "2");
    assert_eq!(
        shape(&child),
        ["S:Parents", "parents:1"],
        "no empty Children, Blocked by or Blocks"
    );
    let top = view(&store, "1");
    assert_eq!(shape(&top), ["S:Children", "children:2"]);
    save_all(&store, &[mk("7", "APP-7", 7)]);
    let alone = view(&store, "7");
    assert!(alone.rows.is_empty());
    assert!(
        alone.parent_id.is_none()
            && alone.first_child_id.is_none()
            && alone.first_open_blocker_id.is_none()
    );
    assert!(alone.subject.saved);
}

// ---- parents ------------------------------------------------------------------------------------

#[test]
fn the_parent_path_runs_from_the_root_down() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            mk("1", "APP-100", 1),
            mk("2", "APP-142", 2).parent("1", "APP-100"),
            mk("3", "APP-143", 3).parent("2", "APP-142"),
        ],
    );
    let v = view(&store, "3");
    assert_eq!(shape(&v), ["S:Parents", "parents:1", "parents:2"]);
    assert_eq!(
        section(&v, "parents").summary.as_deref(),
        Some("APP-100 > APP-142")
    );
    assert_eq!(v.parent_id.as_deref(), Some("2"), "the nearest parent");
    assert_eq!(
        v.ancestor_ids,
        ["2", "1"],
        "nearest first, for the closed rows above"
    );
}

#[test]
fn a_loop_of_parents_stops_before_it_repeats_and_says_so() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            mk("1", "APP-1", 1).parent("2", "APP-2"),
            mk("2", "APP-2", 2).parent("3", "APP-3"),
            mk("3", "APP-3", 3).parent("1", "APP-1"),
        ],
    );
    let v = view(&store, "1");
    assert_eq!(
        shape(&v),
        [
            "S:Parents",
            "parents:3",
            "parents:2",
            "S:Children",
            "children:3"
        ],
        "the path stops before it repeats, and the real child still shows in its own section"
    );
    assert!(
        section(&v, "parents")
            .note
            .as_deref()
            .unwrap()
            .contains("loop")
    );
    // A parent that is its own parent.
    save_all(&store, &[mk("9", "APP-9", 9).parent("9", "APP-9")]);
    let own = view(&store, "9");
    assert!(own.rows.is_empty() || section(&own, "parents").note.is_some());
}

#[test]
fn an_issue_that_is_its_own_parent_is_never_its_own_child_and_its_real_children_stay() {
    let (_d, store) = new_store();
    // APP-9 names itself as its parent (Jira should not allow it, but saved data is not trusted); APP-10 is a real child of APP-9.
    save_all(
        &store,
        &[
            mk("9", "APP-9", 9).parent("9", "APP-9"),
            mk("10", "APP-10", 10).parent("9", "APP-9"),
        ],
    );
    let own = view(&store, "9");
    let children: Vec<String> = shape(&own)
        .into_iter()
        .filter(|id| id.starts_with("children:"))
        .collect();
    assert_eq!(
        children,
        ["children:10"],
        "not itself, and the real child stays: {:?}",
        shape(&own)
    );
    // Alone, it has no children at all.
    save_all(&store, &[mk("11", "APP-11", 11).parent("11", "APP-11")]);
    let alone = view(&store, "11");
    assert!(
        !shape(&alone)
            .iter()
            .any(|id| id.starts_with("children:") || id == "S:Children"),
        "{:?}",
        shape(&alone)
    );
}

#[test]
fn a_parent_that_jira_says_is_not_available_is_shown_as_such() {
    let (_d, store) = new_store();
    save_with(
        &store,
        &[mk("5", "APP-5", 5).parent("50", "OPS-50")],
        &[],
        &["50"],
    );
    let v = view(&store, "5");
    let parent = entry(&v, "parents:50");
    assert_eq!(parent.key, "Parent not available");
    assert!(!parent.saved);
    assert!(parent.note.as_deref().unwrap().contains("not available"));
    assert_eq!(parent.status_kind, StatusKind::Unknown);
    assert!(parent.open_key.is_none(), "no key to open in Jira");
    assert_eq!(
        v.parent_id.as_deref(),
        Some("50"),
        "it can still be opened: the pane then says what is known"
    );
}

#[test]
fn a_context_parent_is_saved_and_says_it_is_only_a_parent() {
    let (_d, store) = new_store();
    save_with(
        &store,
        &[mk("6", "APP-6", 6).parent("60", "OPS-60")],
        &[
            mk("60", "OPS-60", 1)
                .project("2", "OPS")
                .parent("61", "OPS-61"),
            mk("61", "OPS-61", 1).project("2", "OPS"),
        ],
        &[],
    );
    let v = view(&store, "6");
    assert_eq!(shape(&v), ["S:Parents", "parents:61", "parents:60"]);
    let near = entry(&v, "parents:60");
    assert!(near.saved);
    assert_eq!(near.note.as_deref(), Some("Saved only as a parent."));
    assert!(near.not_saved_text.is_none());
}

// ---- children -----------------------------------------------------------------------------------

#[test]
fn children_show_status_title_and_the_done_count_like_the_list() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            mk("1", "APP-1", 1),
            mk("2", "APP-2", 2).parent("1", "APP-1").done(),
            mk("3", "APP-3", 3).parent("1", "APP-1"),
            mk("4", "APP-4", 4).parent("1", "APP-1").done(),
            mk("5", "APP-5", 5).parent("4", "APP-4").done(),
            mk("6", "APP-6", 6).parent("4", "APP-4"),
        ],
    );
    let v = view(&store, "1");
    assert_eq!(
        shape(&v),
        ["S:Children", "children:2", "children:3", "children:4"],
        "oldest first, like the list"
    );
    let head = section(&v, "children");
    assert_eq!(head.count_text.as_deref(), Some("2/3"));
    assert_eq!(
        head.count_tip.as_deref(),
        Some(COUNT_TIP),
        "the same note that old closed children may not be saved"
    );
    let two = entry(&v, "children:2");
    assert_eq!(two.status_kind, StatusKind::Done);
    assert_eq!(two.title, "Summary of APP-2");
    assert!(two.count_text.is_none(), "no children of its own");
    assert_eq!(entry(&v, "children:4").count_text.as_deref(), Some("1/2"));
    assert!(entry(&v, "children:4").name.contains("1/2 done"));
}

#[test]
fn a_parent_with_500_children_is_one_list_and_counts_them() {
    let (_d, store) = new_store();
    let mut issues = vec![mk("1", "APP-1", 1)];
    for n in 0..500u32 {
        let id = (1000 + n).to_string();
        let child = mk(&id, &format!("APP-{}", 1000 + n), 2).parent("1", "APP-1");
        issues.push(if n % 5 == 0 { child.done() } else { child });
    }
    save_all(&store, &issues);
    let v = view(&store, "1");
    assert_eq!(v.rows.len(), 501, "one title and 500 entries");
    assert_eq!(
        section(&v, "children").count_text.as_deref(),
        Some("100/500")
    );
    assert_eq!(
        v.first_child_id.as_deref(),
        Some("1000"),
        "equal dates: by ID, as numbers"
    );
    // The child's own view is short: its parent only. It does not read the siblings.
    assert_eq!(shape(&view(&store, "1250")), ["S:Parents", "parents:1"]);
}

// ---- blockers -----------------------------------------------------------------------------------

#[test]
fn blocked_by_lists_open_then_unknown_then_done_with_words_for_each_state() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            mk("1", "APP-1", 1)
                .blocked_by("L1", "2", "APP-2", Some("done"))
                .blocked_by("L2", "3", "APP-3", None) // saved below with no category
                .blocked_by("L3", "4", "APP-4", Some("new"))
                .blocked_by("L4", "40", "OPS-40", Some("indeterminate")) // another project: not saved, open
                .blocked_by("L5", "41", "OPS-41", None), // not saved, no status: unknown
            mk("2", "APP-2", 2).done(),
            mk("3", "APP-3", 3).no_category(),
            mk("4", "APP-4", 4),
        ],
    );
    let v = view(&store, "1");
    assert_eq!(
        shape(&v),
        [
            "S:Blocked by",
            "blocked-by:4",
            "blocked-by:40",
            "blocked-by:3",
            "blocked-by:41",
            "blocked-by:2"
        ],
        "open by key, then unknown, then done"
    );
    assert_eq!(
        section(&v, "blocked-by").summary.as_deref(),
        Some("2 open blockers")
    );
    assert_eq!(v.first_open_blocker_id.as_deref(), Some("4"));
    let state = |id: &str| entry(&v, id).state_text.clone().unwrap();
    assert_eq!(state("blocked-by:4"), "Open");
    assert_eq!(state("blocked-by:40"), "Open");
    assert_eq!(state("blocked-by:2"), "Done");
    assert_eq!(state("blocked-by:3"), "Not known whether it is done");
    assert_eq!(state("blocked-by:41"), "Not known whether it is done");
    for unknown in ["blocked-by:3", "blocked-by:41"] {
        let e = entry(&v, unknown);
        assert_eq!(
            e.status_kind,
            StatusKind::Unknown,
            "never open and never done"
        );
        assert!(
            e.name.contains("Not known whether it is done."),
            "{}",
            e.name
        );
    }
    assert!(!entry(&v, "blocked-by:40").saved);
}

#[test]
fn only_unknown_blockers_never_say_the_issue_is_free() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[mk("1", "APP-1", 1).blocked_by("L1", "8", "OPS-8", None)],
    );
    let summary = section(&view(&store, "1"), "blocked-by")
        .summary
        .clone()
        .unwrap();
    assert_eq!(summary, "It is not known whether OPS-8 is done");
    assert!(
        view(&store, "1").first_open_blocker_id.is_none(),
        "no open blocker is known"
    );
    save_all(
        &store,
        &[
            mk("2", "APP-2", 2).blocked_by("L2", "3", "APP-3", Some("done")),
            mk("3", "APP-3", 3).done(),
        ],
    );
    assert_eq!(
        section(&view(&store, "2"), "blocked-by").summary.as_deref(),
        Some("All blockers are done")
    );
}

#[test]
fn blocks_lists_what_the_issue_blocks_open_first_and_it_does_not_hide_done_ones() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            mk("1", "APP-1", 1)
                .blocks("L1", "2", "APP-2", Some("done"))
                .blocks("L2", "3", "APP-3", Some("new"))
                .blocks("L3", "9", "OPS-9", None),
            mk("2", "APP-2", 2).done(),
            mk("3", "APP-3", 3),
        ],
    );
    let v = view(&store, "1");
    assert_eq!(shape(&v), ["S:Blocks", "blocks:3", "blocks:9", "blocks:2"]);
    assert_eq!(entry(&v, "blocks:9").status_kind, StatusKind::Unknown);
    assert!(!section(&v, "blocks").summary.clone().unwrap().is_empty());
}

#[test]
fn the_type_name_decides_what_a_blocker_is_and_other_names_are_other_links() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            mk("1", "APP-1", 1).related("L1", "Blocks", "2", "APP-2"), // "Blocks" in any case is a blocker
            mk("3", "APP-3", 3).related("L2", "Relates", "2", "APP-2"),
            mk("2", "APP-2", 2),
        ],
    );
    assert_eq!(shape(&view(&store, "1")), ["S:Blocked by", "blocked-by:2"]);
    let other = view(&store, "3");
    assert_eq!(
        shape(&other),
        ["S:Other links", "G:is blocked by", "link:L2"],
        "no blocker markers for another type name"
    );
    assert!(other.first_open_blocker_id.is_none());
}

// ---- other links, directions --------------------------------------------------------------------

#[test]
fn other_links_group_by_the_name_of_their_direction_from_this_issue() {
    let (_d, store) = new_store();
    let dup = ("Duplicate", "is duplicated by", "duplicates");
    let relates = ("Relates", "relates to", "relates to");
    let one = typed(mk("1", "APP-1", 1), "L1", dup, true, ("2", "APP-2"));
    let one = typed(one, "L2", dup, true, ("3", "APP-3"));
    let one = typed(one, "L3", dup, false, ("4", "APP-4"));
    let one = typed(one, "L4", relates, true, ("5", "APP-5"));
    save_all(
        &store,
        &[
            one,
            mk("2", "APP-2", 2),
            mk("3", "APP-3", 3),
            mk("4", "APP-4", 4),
            mk("5", "APP-5", 5),
        ],
    );
    let v = view(&store, "1");
    assert_eq!(
        shape(&v),
        [
            "S:Other links",
            "G:duplicates",
            "link:L1",
            "link:L2",
            "G:is duplicated by",
            "link:L3",
            "G:relates to",
            "link:L4"
        ],
        "groups by name, in key order inside"
    );
}

#[test]
fn the_same_link_reads_from_both_sides_with_each_sides_own_name() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            typed(
                mk("1", "APP-1", 1),
                "L1",
                ("Duplicate", "is duplicated by", "duplicates"),
                true,
                ("2", "APP-2"),
            ),
            mk("2", "APP-2", 2),
            mk("3", "APP-3", 3).blocks("B1", "4", "APP-4", Some("new")),
            mk("4", "APP-4", 4),
        ],
    );
    assert_eq!(
        shape(&view(&store, "1")),
        ["S:Other links", "G:duplicates", "link:L1"]
    );
    let from_target = view(&store, "2");
    assert_eq!(
        shape(&from_target),
        ["S:Other links", "G:is duplicated by", "link:L1"]
    );
    assert_eq!(entry(&from_target, "link:L1").id, "1");
    assert_eq!(shape(&view(&store, "3")), ["S:Blocks", "blocks:4"]);
    assert_eq!(shape(&view(&store, "4")), ["S:Blocked by", "blocked-by:3"]);
}

// ---- saved data, link data, unsaved issues ------------------------------------------------------

#[test]
fn saved_data_wins_over_what_the_link_says() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            // The link says APP-2 is `done` and titled "From a link". The saved issue is open and has its own title.
            mk("1", "APP-1", 1).blocked_by("L1", "2", "APP-2", Some("done")),
            mk("2", "APP-2", 2),
        ],
    );
    let v = view(&store, "1");
    let e = entry(&v, "blocked-by:2");
    assert!(e.saved);
    assert_eq!(e.title, "Summary of APP-2");
    assert_eq!(e.status_kind, StatusKind::Progress);
    assert_eq!(e.state_text.as_deref(), Some("Open"));
    assert!(
        e.not_saved_text.is_none() && e.link_data_text.is_none(),
        "no old-data note for a saved issue"
    );
}

#[test]
fn an_issue_that_is_not_saved_says_so_and_when_the_link_said_it() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[mk("1", "APP-1", 1).blocked_by("L1", "40", "OPS-40", Some("indeterminate"))],
    );
    let e = entry(&view(&store, "1"), "blocked-by:40").clone();
    assert!(!e.saved);
    assert_eq!(e.key, "OPS-40");
    assert_eq!(e.open_key.as_deref(), Some("OPS-40"));
    assert_eq!(e.title, "From a link");
    assert!(
        e.not_saved_text
            .as_deref()
            .unwrap()
            .starts_with("Not saved here")
    );
    let when = e.link_data_text.unwrap();
    assert!(
        when.contains("12:0") && when.contains("may be old"),
        "{when}"
    );
    assert!(
        e.name.contains("Not saved here") && e.name.contains("may be old"),
        "{}",
        e.name
    );
}

#[test]
fn an_id_only_issue_has_words_for_its_key_and_no_status() {
    let (_d, store) = new_store();
    let id_only = json!({"id": "L1", "type": kind_named("Blocks"), "inwardIssue": reference_to("77", None, None)});
    save_all(&store, &[mk("1", "APP-1", 1).link(id_only)]);
    let v = view(&store, "1");
    let e = entry(&v, "blocked-by:77");
    assert_eq!(e.key, jira::blockers::UNSAVED_ISSUE);
    assert!(e.open_key.is_none(), "no \"Open in Jira\" without a key");
    assert_eq!(e.status_kind, StatusKind::Unknown);
    assert_eq!(
        e.state_text.as_deref(),
        Some("Not known whether it is done")
    );
}

#[test]
fn opening_an_issue_that_is_not_saved_shows_what_the_links_say() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[mk("1", "APP-1", 1).blocks("L1", "40", "OPS-40", Some("new"))],
    );
    let v = view(&store, "40");
    assert!(!v.subject.saved);
    assert_eq!(v.subject.key, "OPS-40");
    assert!(v.subject.not_saved_text.is_some());
    assert_eq!(
        shape(&v),
        ["S:Blocked by", "blocked-by:1"],
        "the link, read from its other end"
    );
    assert!(!v.outside_text.is_empty());
    // Nothing at all is known about this ID.
    let nothing = view(&store, "123456");
    assert_eq!(nothing.subject.key, jira::blockers::UNSAVED_ISSUE);
    assert!(nothing.rows.is_empty());
}

// ---- updates, plans, privacy --------------------------------------------------------------------

#[test]
fn a_delta_changes_the_relationships_and_the_revision() {
    let (_d, store) = new_store();
    save_all(&store, &[mk("1", "APP-1", 1), mk("2", "APP-2", 2)]);
    let before = view(&store, "1");
    assert!(before.rows.is_empty());
    delta(
        &store,
        "2027-01-16T10:00:00Z",
        &[
            mk("1", "APP-1", 1)
                .blocks("L1", "2", "APP-2", Some("new"))
                .f("summary", json!("Renamed")),
            mk("2", "APP-2", 2).done(),
        ],
    );
    let after = view(&store, "1");
    assert!(
        after.revision > before.revision,
        "a new revision: the pane reads again"
    );
    assert_eq!(shape(&after), ["S:Blocks", "blocks:2"]);
    assert_eq!(after.subject.title, "Renamed");
    assert_eq!(entry(&after, "blocks:2").status_kind, StatusKind::Done);
}

fn plan(store: &Store, sql: &str, param: &str) -> Vec<String> {
    store
        .read(|tx| {
            let mut statement = tx.prepare(&format!("EXPLAIN QUERY PLAN {sql}"))?;
            let rows = statement
                .query_map([param], |r| r.get::<_, String>(3))?
                .collect::<Result<_, _>>()?;
            Ok(rows)
        })
        .unwrap()
}

#[test]
fn the_queries_use_indexes_and_scan_no_table() {
    let (_d, store) = new_store();
    save_all(&store, &[mk("1", "APP-1", 1)]);
    let children = plan(&store, CHILDREN_SQL, "1");
    let links = plan(&store, &links_sql(), "1");
    let all = format!("{children:?} {links:?}");
    for index in ["issues_parent", "links_source", "links_target"] {
        assert!(all.contains(index), "{index} not used: {all}");
    }
    for line in children.iter().chain(links.iter()) {
        assert!(!line.starts_with("SCAN"), "a table scan: {line}");
    }
    // Each one-row lookup goes by primary key.
    for sql in [
        "SELECT key FROM issues WHERE id = ?1",
        "SELECT key FROM link_targets WHERE id = ?1",
        "SELECT 1 FROM parent_unavailable WHERE parent_id = ?1",
    ] {
        let lines = plan(&store, sql, "1");
        assert!(
            lines.iter().all(|l| l.contains("SEARCH")),
            "{sql}: {lines:?}"
        );
    }
}

#[test]
fn no_token_or_email_is_in_any_result() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            mk("1", "APP-1", 1)
                .who("acc-9")
                .blocks("L1", "2", "APP-2", Some("new")),
            mk("2", "APP-2", 2).parent("1", "APP-1"),
        ],
    );
    for id in ["1", "2", "40"] {
        let text = format!("{:?}", view(&store, id));
        assert_clean(&text);
        assert!(!text.contains(EMAIL));
    }
    let _: Value = json!(null);
}

#[test]
fn a_status_that_a_saved_issue_does_not_know_never_comes_from_an_old_link() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            mk("1", "APP-1", 1).blocked_by("L1", "2", "APP-2", Some("done")),
            mk("2", "APP-2", 2).no_category(),
        ],
    );
    // An old copy that says `done`, next to a saved issue whose category is not known.
    store
        .write(|tx| {
            tx.execute(
                "INSERT OR REPLACE INTO link_targets (id, key, status_category, fetched_at)
                 VALUES ('2', 'OLD-2', 'done', '2026-01-01T00:00:00Z')",
                [],
            )?;
            Ok(())
        })
        .unwrap();
    let v = view(&store, "1");
    let e = entry(&v, "blocked-by:2");
    assert!(e.saved);
    assert_eq!(e.key, "APP-2");
    assert_eq!(e.status_kind, StatusKind::Unknown);
    assert_eq!(
        e.state_text.as_deref(),
        Some("Not known whether it is done")
    );
}

#[test]
fn a_parent_marked_not_available_wins_over_a_saved_copy_as_in_the_tree() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            mk("1", "APP-1", 1),
            mk("2", "APP-2", 2).parent("1", "APP-1"),
            mk("3", "APP-3", 3).parent("2", "APP-2"),
        ],
    );
    store
        .write(|tx| {
            tx.execute(
                "INSERT INTO parent_unavailable (parent_id, checked_at)
                 VALUES ('2', '2026-01-01T00:00:00Z')",
                [],
            )?;
            Ok(())
        })
        .unwrap();
    let v = view(&store, "3");
    assert_eq!(v.ancestor_ids, ["2"], "the path ends there");
    assert_eq!(entry(&v, "parents:2").key, "Parent not available");
}
