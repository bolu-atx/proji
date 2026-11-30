//! Tests for the blocker rules. None of them run here; the coordinator runs
//! them with `-D warnings`.

use super::*;
use crate::day::Day;

fn issue(id: &str, key: Option<&str>, category: Option<&str>) -> IssueInput {
    IssueInput {
        id: id.to_owned(),
        key: key.map(str::to_owned),
        status_category: category.map(str::to_owned),
        start: None,
        due: None,
    }
}

fn dated(
    id: &str,
    key: Option<&str>,
    category: Option<&str>,
    start: Option<&str>,
    due: Option<&str>,
) -> IssueInput {
    IssueInput {
        id: id.to_owned(),
        key: key.map(str::to_owned),
        status_category: category.map(str::to_owned),
        start: start.and_then(Day::parse),
        due: due.and_then(Day::parse),
    }
}

fn link(id: &str, type_name: &str, source: &str, target: &str) -> LinkInput {
    LinkInput {
        id: id.to_owned(),
        type_name: type_name.to_owned(),
        source: source.to_owned(),
        target: target.to_owned(),
    }
}

fn keys(items: &[EndRef]) -> Vec<&str> {
    items
        .iter()
        .map(|item| item.key.as_deref().unwrap_or("?"))
        .collect()
}

fn ids(items: &[EndRef]) -> Vec<&str> {
    items.iter().map(|item| item.id.as_str()).collect()
}

#[test]
fn only_blocks_ignoring_case_and_spaces_is_a_blocker() {
    for name in [
        "Blocks",
        "blocks",
        "BLOCKS",
        " Blocks ",
        "\tBlocks\n",
        "bLoCkS",
    ] {
        assert!(is_blocker_type(name), "{name:?}");
    }
    for name in [
        "",
        "   ",
        "Block",
        "Blocked",
        "Blocker",
        "blocksx",
        "relates to",
        "is blocked by",
        "duplicates",
    ] {
        assert!(!is_blocker_type(name), "{name:?}");
    }
}

#[test]
fn other_link_types_are_never_blockers() {
    let issues = vec![
        issue("1", Some("APP-1"), Some("new")),
        issue("2", Some("APP-2"), Some("new")),
    ];
    for name in ["relates to", "is blocked by", "duplicates", "Cloners"] {
        let index = BlockerIndex::build(&issues, &[link("9", name, "1", "2")]);
        let second = index.report("2").unwrap();
        assert_eq!(second.state, BlockedState::Clear, "{name:?}");
        assert!(second.open.is_empty(), "{name:?}");
    }
}

#[test]
fn the_source_blocks_the_target() {
    let issues = vec![
        issue("1", Some("APP-1"), Some("new")),
        issue("2", Some("APP-2"), Some("new")),
    ];
    let index = BlockerIndex::build(&issues, &[link("9", "Blocks", "1", "2")]);
    let blocked = index.report("2").unwrap();
    assert_eq!(blocked.state, BlockedState::Blocked);
    assert_eq!(ids(&blocked.open), ["1"]);
    let blocker = index.report("1").unwrap();
    assert_eq!(blocker.state, BlockedState::Clear);
    assert!(blocker.open.is_empty());
    assert_eq!(ids(&blocker.blocks_open), ["2"]);
}

#[test]
fn both_link_directions_mirror_each_other() {
    let issues = vec![
        issue("1", Some("APP-1"), Some("new")),
        issue("2", Some("APP-2"), Some("new")),
    ];
    let forward = BlockerIndex::build(&issues, &[link("9", "Blocks", "1", "2")]);
    let backward = BlockerIndex::build(&issues, &[link("9", "Blocks", "2", "1")]);
    assert_eq!(ids(&forward.report("2").unwrap().open), ["1"]);
    assert!(forward.report("1").unwrap().open.is_empty());
    assert_eq!(ids(&backward.report("1").unwrap().open), ["2"]);
    assert!(backward.report("2").unwrap().open.is_empty());
}

#[test]
fn mixed_blocker_states_report_each_group() {
    let issues = vec![
        issue("0", Some("APP-0"), Some("new")),
        issue("1", Some("APP-1"), Some("new")),
        issue("2", Some("APP-2"), Some("done")),
        issue("3", Some("APP-3"), None),
    ];
    let links = vec![
        link("a", "Blocks", "1", "0"),
        link("b", "Blocks", "2", "0"),
        link("c", "Blocks", "3", "0"),
    ];
    let index = BlockerIndex::build(&issues, &links);
    let report = index.report("0").unwrap();
    assert_eq!(report.state, BlockedState::Blocked);
    assert_eq!(keys(&report.open), ["APP-1"]);
    assert_eq!(keys(&report.unknown), ["APP-3"]);
    assert_eq!(keys(&report.done), ["APP-2"]);
    assert_eq!(keys(&report.all_blockers), ["APP-1", "APP-3", "APP-2"]);
}

#[test]
fn done_blockers_leave_the_issue_clear() {
    let issues = vec![
        issue("0", Some("APP-0"), Some("new")),
        issue("1", Some("APP-1"), Some("done")),
    ];
    let index = BlockerIndex::build(&issues, &[link("a", "Blocks", "1", "0")]);
    let report = index.report("0").unwrap();
    assert_eq!(report.state, BlockedState::Clear);
    assert!(report.open.is_empty());
    assert!(report.unknown.is_empty());
    assert_eq!(keys(&report.done), ["APP-1"]);
    assert_eq!(report.blocked_by_text(), "");
    assert_eq!(report.unknown_text(), "");
}

#[test]
fn unknown_blockers_with_no_open_ones_are_unknown_not_clear() {
    let issues = vec![
        issue("0", Some("APP-0"), Some("new")),
        issue("1", Some("APP-1"), Some("To do")),
        issue("2", Some("APP-2"), Some("")),
    ];
    let links = vec![link("a", "Blocks", "1", "0"), link("b", "Blocks", "2", "0")];
    let index = BlockerIndex::build(&issues, &links);
    let report = index.report("0").unwrap();
    assert_eq!(report.state, BlockedState::Unknown);
    assert_eq!(report.blocked_by_text(), "");
    assert!(!report.unknown_text().contains("not blocked"));
}

#[test]
fn an_issue_with_no_blockers_is_clear() {
    let issues = vec![issue("0", Some("APP-0"), Some("new"))];
    let index = BlockerIndex::build(&issues, &[]);
    let report = index.report("0").unwrap();
    assert_eq!(report.state, BlockedState::Clear);
    assert!(report.open.is_empty());
    assert!(report.all_blockers.is_empty());
    assert!(report.all_blocked.is_empty());
    assert_eq!(report.open_count_text(), "0 open blockers");
}

#[test]
fn empty_and_unrecognized_categories_are_unknown() {
    assert_eq!(end_state_of(None), EndState::Unknown);
    assert_eq!(end_state_of(Some("")), EndState::Unknown);
    assert_eq!(end_state_of(Some("To do")), EndState::Unknown);
    assert_eq!(end_state_of(Some("DONE")), EndState::Unknown);
    assert_eq!(end_state_of(Some("done")), EndState::Done);
    assert_eq!(end_state_of(Some("new")), EndState::Open);
    assert_eq!(end_state_of(Some("indeterminate")), EndState::Open);
}

#[test]
fn a_blocker_in_another_project_sorts_by_its_key() {
    let issues = vec![
        issue("0", Some("APP-1"), Some("new")),
        issue("1", Some("APP-2"), Some("new")),
        issue("2", Some("OPS-1"), Some("new")),
        issue("3", Some("APP-10"), Some("new")),
        issue("4", Some("APP-9"), Some("new")),
    ];
    let links = vec![
        link("a", "Blocks", "1", "0"),
        link("b", "Blocks", "2", "0"),
        link("c", "Blocks", "3", "0"),
        link("d", "Blocks", "4", "0"),
    ];
    let index = BlockerIndex::build(&issues, &links);
    let report = index.report("0").unwrap();
    assert_eq!(keys(&report.open), ["APP-2", "APP-9", "APP-10", "OPS-1"]);
}

#[test]
fn a_blocker_that_is_not_saved_is_unknown_and_sorts_last() {
    let issues = vec![issue("0", Some("APP-1"), Some("new"))];
    let links = vec![
        link("a", "Blocks", "ghost", "0"),
        link("b", "Blocks", "1", "0"),
    ];
    let more = vec![issue("1", Some("APP-2"), Some("new"))];
    let index = BlockerIndex::build(&[issues, more].concat(), &links);
    let report = index.report("0").unwrap();
    assert_eq!(report.state, BlockedState::Blocked);
    assert_eq!(keys(&report.unknown), ["?"]);
    assert_eq!(ids(&report.unknown), ["ghost"]);
    assert_eq!(keys(&report.open), ["APP-2"]);
    assert_eq!(
        report.unknown_text(),
        "It is not known whether an issue that is not saved is done."
    );
}

#[test]
fn repeated_link_ids_are_ignored() {
    let issues = vec![
        issue("0", Some("APP-0"), Some("new")),
        issue("1", Some("APP-1"), Some("new")),
    ];
    let links = vec![link("a", "Blocks", "1", "0"), link("a", "Blocks", "1", "0")];
    let index = BlockerIndex::build(&issues, &links);
    let report = index.report("0").unwrap();
    assert_eq!(report.open.len(), 1);
}

#[test]
fn two_links_for_the_same_blocker_count_it_once() {
    let issues = vec![
        issue("0", Some("APP-0"), Some("new")),
        issue("1", Some("APP-1"), Some("new")),
    ];
    let links = vec![link("a", "Blocks", "1", "0"), link("b", "Blocks", "1", "0")];
    let index = BlockerIndex::build(&issues, &links);
    let report = index.report("0").unwrap();
    assert_eq!(report.open.len(), 1);
    assert_eq!(report.all_blockers.len(), 1);
}

#[test]
fn an_issue_linked_to_itself_is_not_a_blocker() {
    let issues = vec![issue("0", Some("APP-0"), Some("new"))];
    let index = BlockerIndex::build(&issues, &[link("a", "Blocks", "0", "0")]);
    let report = index.report("0").unwrap();
    assert_eq!(report.state, BlockedState::Clear);
    assert!(report.open.is_empty());
    assert!(report.all_blocked.is_empty());
}

#[test]
fn a_loop_of_blockers_reports_both_sides() {
    let issues = vec![
        issue("1", Some("APP-1"), Some("new")),
        issue("2", Some("APP-2"), Some("new")),
    ];
    let links = vec![link("a", "Blocks", "1", "2"), link("b", "Blocks", "2", "1")];
    let index = BlockerIndex::build(&issues, &links);
    assert_eq!(index.report("1").unwrap().state, BlockedState::Blocked);
    assert_eq!(index.report("2").unwrap().state, BlockedState::Blocked);
    assert_eq!(ids(&index.report("1").unwrap().open), ["2"]);
    assert_eq!(ids(&index.report("2").unwrap().open), ["1"]);
}

#[test]
fn keys_sort_by_project_then_number_then_id() {
    let issues = vec![
        issue("0", Some("APP-0"), Some("new")),
        issue("a", None, Some("new")),
        issue("b", None, Some("new")),
        issue("1", Some("APP-10"), Some("new")),
        issue("2", Some("APP-9"), Some("new")),
        issue("3", Some("ABB-100"), Some("new")),
        issue("4", Some("APP-9"), Some("new")),
    ];
    let links = vec![
        link("1", "Blocks", "a", "0"),
        link("2", "Blocks", "b", "0"),
        link("3", "Blocks", "1", "0"),
        link("4", "Blocks", "2", "0"),
        link("5", "Blocks", "3", "0"),
        link("6", "Blocks", "4", "0"),
    ];
    let index = BlockerIndex::build(&issues, &links);
    let report = index.report("0").unwrap();
    assert_eq!(
        keys(&report.open),
        ["ABB-100", "APP-9", "APP-9", "APP-10", "?", "?"]
    );
    assert_eq!(&ids(&report.open)[4..], &["a", "b"]);
    assert_eq!(&ids(&report.open)[1..3], &["2", "4"]);
}

#[test]
fn blocker_text_names_one_key() {
    let issues = vec![
        issue("0", Some("APP-0"), Some("new")),
        issue("1", Some("APP-1"), Some("new")),
    ];
    let index = BlockerIndex::build(&issues, &[link("a", "Blocks", "1", "0")]);
    let report = index.report("0").unwrap();
    assert_eq!(report.open_count_text(), "1 open blocker");
    assert_eq!(report.blocked_by_text(), "Blocked by APP-1");
}

#[test]
fn blocker_text_names_two_keys() {
    let issues = vec![
        issue("0", Some("APP-0"), Some("new")),
        issue("1", Some("APP-1"), Some("new")),
        issue("2", Some("APP-2"), Some("new")),
    ];
    let links = vec![link("a", "Blocks", "1", "0"), link("b", "Blocks", "2", "0")];
    let index = BlockerIndex::build(&issues, &links);
    let report = index.report("0").unwrap();
    assert_eq!(report.open_count_text(), "2 open blockers");
    assert_eq!(report.blocked_by_text(), "Blocked by APP-1 and APP-2");
}

#[test]
fn blocker_text_names_five_keys() {
    let mut issues = vec![issue("0", Some("APP-0"), Some("new"))];
    let mut links = Vec::new();
    for n in 1..=5 {
        issues.push(issue(
            &n.to_string(),
            Some(&format!("APP-{n}")),
            Some("new"),
        ));
        links.push(link(&format!("l{n}"), "Blocks", &n.to_string(), "0"));
    }
    let index = BlockerIndex::build(&issues, &links);
    let report = index.report("0").unwrap();
    assert_eq!(report.open_count_text(), "5 open blockers");
    assert_eq!(
        report.blocked_by_text(),
        "Blocked by APP-1, APP-2, APP-3, APP-4 and APP-5"
    );
}

#[test]
fn blocker_text_names_five_keys_and_counts_the_rest() {
    let mut issues = vec![issue("0", Some("APP-0"), Some("new"))];
    let mut links = Vec::new();
    for n in 1..=6 {
        issues.push(issue(
            &n.to_string(),
            Some(&format!("APP-{n}")),
            Some("new"),
        ));
        links.push(link(&format!("l{n}"), "Blocks", &n.to_string(), "0"));
    }
    let index = BlockerIndex::build(&issues, &links);
    let report = index.report("0").unwrap();
    assert_eq!(report.open_count_text(), "6 open blockers");
    assert_eq!(
        report.blocked_by_text(),
        "Blocked by APP-1, APP-2, APP-3, APP-4, APP-5 and 1 more"
    );
}

#[test]
fn blocks_text_lists_unfinished_work() {
    let issues = vec![
        issue("0", Some("APP-0"), Some("new")),
        issue("1", Some("APP-1"), Some("new")),
        issue("2", Some("APP-2"), Some("done")),
    ];
    let links = vec![link("a", "Blocks", "0", "1"), link("b", "Blocks", "0", "2")];
    let index = BlockerIndex::build(&issues, &links);
    let report = index.report("0").unwrap();
    assert_eq!(report.blocks_text(), "Blocks APP-1");
    assert_eq!(keys(&report.all_blocked), ["APP-1", "APP-2"]);
}

#[test]
fn unknown_text_uses_singular_and_plural() {
    let issues = vec![
        issue("0", Some("APP-0"), Some("new")),
        issue("1", Some("APP-1"), None),
        issue("2", Some("APP-2"), None),
    ];
    let links = vec![link("a", "Blocks", "1", "0"), link("b", "Blocks", "2", "0")];
    let index = BlockerIndex::build(&issues, &links);
    let report = index.report("0").unwrap();
    assert_eq!(
        report.unknown_text(),
        "It is not known whether APP-1 and APP-2 are done."
    );
    let single = BlockerIndex::build(&issues, &[link("a", "Blocks", "1", "0")]);
    assert_eq!(
        single.report("0").unwrap().unknown_text(),
        "It is not known whether APP-1 is done."
    );
}

#[test]
fn a_done_issue_keeps_its_open_blockers_but_blocks_nothing() {
    let issues = vec![
        issue("0", Some("APP-0"), Some("done")),
        issue("1", Some("APP-1"), Some("new")),
        issue("2", Some("APP-2"), Some("new")),
    ];
    let links = vec![link("a", "Blocks", "1", "0"), link("b", "Blocks", "0", "2")];
    let index = BlockerIndex::build(&issues, &links);
    let report = index.report("0").unwrap();
    assert_eq!(report.state, BlockedState::Blocked);
    assert_eq!(keys(&report.open), ["APP-1"]);
    assert!(report.blocks_open.is_empty());
    assert!(report.blocks_unknown.is_empty());
    assert_eq!(report.blocks_text(), "");
    assert_eq!(keys(&report.all_blocked), ["APP-2"]);
    // And a done blocker clears the issue it blocks.
    assert_eq!(index.report("2").unwrap().state, BlockedState::Clear);
}

#[test]
fn an_unknown_issue_blocks_only_unknown_work() {
    let issues = vec![
        issue("0", Some("APP-0"), None),
        issue("1", Some("APP-1"), Some("new")),
        issue("2", Some("APP-2"), None),
    ];
    let links = vec![link("a", "Blocks", "0", "1"), link("b", "Blocks", "0", "2")];
    let index = BlockerIndex::build(&issues, &links);
    let report = index.report("0").unwrap();
    assert!(report.blocks_open.is_empty());
    assert_eq!(keys(&report.blocks_unknown), ["APP-1", "APP-2"]);
    assert_eq!(keys(&report.all_blocked), ["APP-1", "APP-2"]);
}

#[test]
fn date_conflict_needs_an_open_blocker_and_an_earlier_start() {
    let blocked = dated(
        "0",
        Some("APP-2"),
        Some("new"),
        Some("2026-12-01"),
        Some("2026-12-20"),
    );
    let blocker = dated(
        "1",
        Some("APP-1"),
        Some("new"),
        Some("2026-11-01"),
        Some("2026-12-10"),
    );
    let conflict = date_conflict(&blocked, &blocker);
    assert_eq!(conflict.state, DateConflictState::Conflict);
    let text = conflict.text.unwrap();
    assert!(text.contains("APP-2"), "{text}");
    assert!(text.contains("APP-1"), "{text}");
    assert!(text.contains("2026-12-01"), "{text}");
    assert!(text.contains("2026-12-10"), "{text}");
}

#[test]
fn starting_on_the_due_day_is_not_a_conflict() {
    let blocked = dated("0", Some("APP-2"), Some("new"), Some("2026-12-10"), None);
    let blocker = dated("1", Some("APP-1"), Some("new"), None, Some("2026-12-10"));
    let conflict = date_conflict(&blocked, &blocker);
    assert_eq!(conflict.state, DateConflictState::NoConflict);
    assert_eq!(conflict.text, None);
}

#[test]
fn starting_after_the_due_day_is_not_a_conflict() {
    let blocked = dated("0", Some("APP-2"), Some("new"), Some("2026-12-11"), None);
    let blocker = dated("1", Some("APP-1"), Some("new"), None, Some("2026-12-10"));
    let conflict = date_conflict(&blocked, &blocker);
    assert_eq!(conflict.state, DateConflictState::NoConflict);
    assert_eq!(conflict.text, None);
}

#[test]
fn a_done_blocker_never_conflicts() {
    let blocked = dated("0", Some("APP-2"), Some("new"), Some("2026-01-01"), None);
    let blocker = dated("1", Some("APP-1"), Some("done"), None, Some("2026-12-10"));
    let conflict = date_conflict(&blocked, &blocker);
    assert_eq!(conflict.state, DateConflictState::NoConflict);
    assert_eq!(conflict.text, None);
}

#[test]
fn an_unknown_blocker_or_day_is_unknown() {
    let open = dated("9", Some("APP-9"), Some("new"), None, Some("2026-12-10"));
    let unknown_blocker = dated("1", Some("APP-1"), None, None, Some("2026-12-10"));
    let no_start = dated("0", Some("APP-2"), Some("new"), None, None);
    let no_due = dated("2", Some("APP-3"), Some("new"), Some("2026-12-01"), None);
    assert_eq!(
        date_conflict(&no_start, &open).state,
        DateConflictState::Unknown
    );
    assert_eq!(
        // The blocked issue has a start. Only the open blocker's due day is missing.
        date_conflict(&no_due, &no_start).state,
        DateConflictState::Unknown
    );
    assert_eq!(
        date_conflict(&no_start, &unknown_blocker).state,
        DateConflictState::Unknown
    );
    assert_eq!(
        date_conflict(&open, &unknown_blocker).state,
        DateConflictState::Unknown
    );
}

#[test]
fn below_counts_follow_deep_trees_without_recursion() {
    let depth = 200;
    let mut states = vec![BlockedState::Clear; depth];
    states[depth - 1] = BlockedState::Blocked;
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); depth];
    for (n, kids) in children.iter_mut().enumerate().take(depth - 1) {
        kids.push(n + 1);
    }
    let counts = below_counts(&states, &children);
    assert_eq!(counts[0].blocked_below, 1);
    assert_eq!(counts[depth - 2].blocked_below, 1);
    assert_eq!(counts[depth - 1].blocked_below, 0);
    assert_eq!(counts[0].text(), "1 issue below is blocked");
}

#[test]
fn below_counts_stop_at_loops_and_skip_the_parent() {
    let states = vec![BlockedState::Clear, BlockedState::Unknown];
    let children = vec![vec![1], vec![0]];
    let counts = below_counts(&states, &children);
    assert_eq!(counts[0].unknown_below, 1);
    assert_eq!(counts[0].blocked_below, 0);
    assert_eq!(counts[1].unknown_below, 0);
    assert_eq!(counts[1].blocked_below, 0);
}

#[test]
fn below_counts_count_a_shared_issue_once() {
    let states = vec![
        BlockedState::Clear,
        BlockedState::Clear,
        BlockedState::Clear,
        BlockedState::Blocked,
    ];
    let children = vec![vec![1, 2], vec![3], vec![3], vec![]];
    let counts = below_counts(&states, &children);
    assert_eq!(counts[0].blocked_below, 1);
    assert_eq!(counts[1].blocked_below, 1);
    assert_eq!(counts[0].text(), "1 issue below is blocked");
}

#[test]
fn below_counts_combine_blocked_and_unknown() {
    let states = vec![
        BlockedState::Clear,
        BlockedState::Blocked,
        BlockedState::Unknown,
        BlockedState::Unknown,
    ];
    let children = vec![vec![1, 2, 3], vec![], vec![], vec![]];
    let counts = below_counts(&states, &children);
    assert_eq!(counts[0].blocked_below, 1);
    assert_eq!(counts[0].unknown_below, 2);
    assert_eq!(
        counts[0].text(),
        "1 issue below is blocked, 2 issues below are unknown"
    );
    assert_eq!(counts[1].text(), "");
}

#[test]
fn five_thousand_issues_with_ten_thousand_links_build() {
    let mut issues = Vec::with_capacity(5_000);
    for n in 0..5_000 {
        issues.push(issue(
            &n.to_string(),
            Some(&format!("APP-{n}")),
            Some(if n % 7 == 0 { "done" } else { "new" }),
        ));
    }
    let mut links = Vec::with_capacity(10_000);
    for n in 0..10_000 {
        let source = n % 5_000;
        let target = (n * 3 + 1) % 5_000;
        if source != target {
            links.push(link(
                &format!("l{n}"),
                "Blocks",
                &source.to_string(),
                &target.to_string(),
            ));
        }
    }
    let index = BlockerIndex::build(&issues, &links);
    // Target 1 is reached only from source 0 (n = 0 and n = 5000 give the
    // same pair, so they count once). Issue 0 is done, so issue 1 is clear.
    let first = index.report("1").unwrap();
    assert_eq!(first.state, BlockedState::Clear);
    assert_eq!(ids(&first.done), ["0"]);
    // Target 2 is reached only from source 1667 (n = 1667 and n = 6667),
    // which is open, so issue 2 is blocked.
    let second = index.report("2").unwrap();
    assert_eq!(second.state, BlockedState::Blocked);
    assert_eq!(keys(&second.open), ["APP-1667"]);
    assert!(index.report("missing").is_none());
}

#[test]
fn a_done_issue_still_lists_what_it_blocks_with_open_ones_first() {
    let issues = vec![
        issue("0", Some("APP-9"), Some("done")),
        issue("1", Some("APP-1"), Some("done")),
        issue("2", Some("APP-2"), None),
        issue("3", Some("APP-3"), Some("new")),
    ];
    let links = vec![
        link("a", "Blocks", "0", "1"),
        link("b", "Blocks", "0", "2"),
        link("c", "Blocks", "0", "3"),
    ];
    let report = BlockerIndex::build(&issues, &links).report("0").unwrap();
    assert_eq!(keys(&report.all_blocked), ["APP-3", "APP-2", "APP-1"]);
    assert!(report.blocks_open.is_empty() && report.blocks_unknown.is_empty());
}

#[test]
fn below_counts_add_up_through_every_level_whatever_the_index_order() {
    // 3 is the top: 3 > 1 > 0 and 2. The child indexes are lower than the parent's.
    let states = vec![
        BlockedState::Blocked,
        BlockedState::Blocked,
        BlockedState::Unknown,
        BlockedState::Blocked,
    ];
    let children = vec![vec![], vec![0, 2], vec![], vec![1]];
    let counts = below_counts(&states, &children);
    assert_eq!((counts[3].blocked_below, counts[3].unknown_below), (2, 1));
    assert_eq!((counts[1].blocked_below, counts[1].unknown_below), (1, 1));
    assert_eq!(counts[0], BelowCounts::default());
}
