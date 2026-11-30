//! Tests for quick find. None of them have been run: the user forbids running
//! tests. Each one fails if the rule it names breaks.

use super::*;

fn issue(id: &str, key: &str, title: &str) -> IssueInput {
    IssueInput {
        id: id.to_owned(),
        key: key.to_owned(),
        title: title.to_owned(),
        status_category: Some("new".to_owned()),
        status_name: Some("To Do".to_owned()),
        parent_key: None,
        updated: None,
        project_id: None,
        is_context: false,
    }
}

fn updated(mut input: IssueInput, stamp: &str) -> IssueInput {
    input.updated = Some(stamp.to_owned());
    input
}

fn keys(output: &SearchOutput) -> Vec<String> {
    output
        .results
        .iter()
        .map(|found| found.key.clone())
        .collect()
}

#[test]
fn exact_key_beats_key_prefix() {
    let index = FindIndex::build(&[
        issue("1", "APP-1420", "Other work"),
        issue("2", "APP-142", "Login page slow"),
    ]);
    let out = index.search("app-142", 10);
    assert_eq!(keys(&out), ["APP-142".to_owned(), "APP-1420".to_owned()]);
    assert_eq!(out.total, 2);
}

#[test]
fn key_number_alone_matches_every_project() {
    let index = FindIndex::build(&[
        issue("1", "APP-142", "Login page slow"),
        issue("2", "OPS-142", "Renew certificates"),
        issue("3", "APP-143", "Checkout flow"),
    ]);
    let out = index.search("142", 10);
    assert_eq!(keys(&out), ["APP-142".to_owned(), "OPS-142".to_owned()]);
    assert_eq!(out.total, 2);
}

#[test]
fn key_prefix_matches_and_sorts_by_number() {
    let index = FindIndex::build(&[
        issue("1", "APP-142", "Second"),
        issue("2", "APP-2", "Other project work"),
        issue("3", "APP-140", "First"),
        issue("4", "APP-14", "Exact-ish"),
    ]);
    let out = index.search("app-1", 10);
    assert_eq!(
        keys(&out),
        [
            "APP-14".to_owned(),
            "APP-140".to_owned(),
            "APP-142".to_owned()
        ]
    );
    assert_eq!(out.total, 3);
}

#[test]
fn joined_key_matches_without_dash() {
    let index = FindIndex::build(&[issue("1", "APP-142", "Unrelated words here")]);
    let out = index.search("app142", 10);
    assert_eq!(out.total, 1);
    assert_eq!(out.results[0].key_ranges, [(0, 7)]);
}

#[test]
fn spaced_key_matches_across_words() {
    let index = FindIndex::build(&[issue("1", "APP-142", "Unrelated words here")]);
    let out = index.search("app 142", 10);
    assert_eq!(out.total, 1);
    assert_eq!(out.results[0].key_ranges, [(0, 3), (4, 7)]);
    assert!(out.results[0].title_ranges.is_empty());
}

#[test]
fn title_prefix_beats_title_word_start() {
    let index = FindIndex::build(&[
        issue("1", "APP-1", "Slow login page"),
        issue("2", "APP-2", "Login page slow"),
    ]);
    let out = index.search("login", 10);
    assert_eq!(keys(&out), ["APP-2".to_owned(), "APP-1".to_owned()]);
}

#[test]
fn title_word_start_beats_substring() {
    let index = FindIndex::build(&[
        issue("1", "APP-1", "Relogin wall"),
        issue("2", "APP-2", "Fast login form"),
    ]);
    let out = index.search("login", 10);
    assert_eq!(keys(&out), ["APP-2".to_owned(), "APP-1".to_owned()]);
}

#[test]
fn every_word_must_match() {
    let index = FindIndex::build(&[
        issue("1", "APP-1", "Login page"),
        issue("2", "APP-2", "Checkout flow"),
    ]);
    let out = index.search("login checkout", 10);
    assert_eq!(out.total, 0);
    assert!(out.results.is_empty());
    assert_eq!(
        out.empty_text,
        Some("No issues match \"login checkout\".".to_owned())
    );
    assert_eq!(out.cut_text, None);
}

#[test]
fn words_may_span_the_key_and_the_title() {
    let index = FindIndex::build(&[issue("1", "OPS-9", "Deploy server")]);
    let out = index.search("ops deploy", 10);
    assert_eq!(out.total, 1);
    assert_eq!(out.results[0].key_ranges, [(0, 3)]);
    assert_eq!(out.results[0].title_ranges, [(0, 6)]);
}

#[test]
fn open_beats_done_despite_newer_update() {
    let index = FindIndex::build(&[
        updated(issue("1", "APP-3", "Login fix"), "2020-01-01T00:00:00Z"),
        {
            let mut done = updated(issue("2", "APP-5", "Login fix"), "2026-12-01T00:00:00Z");
            done.status_category = Some("done".to_owned());
            done
        },
    ]);
    let out = index.search("login", 10);
    assert_eq!(keys(&out), ["APP-3".to_owned(), "APP-5".to_owned()]);
}

#[test]
fn unknown_status_counts_as_open_only_for_order() {
    let mut unknown = issue("1", "APP-1", "Login fix");
    unknown.status_category = None;
    unknown.status_name = None;
    let mut done = updated(issue("2", "APP-2", "Login fix"), "2026-12-01T00:00:00Z");
    done.status_category = Some("done".to_owned());
    let index = FindIndex::build(&[done, unknown]);
    let out = index.search("login", 10);
    assert_eq!(keys(&out), ["APP-1".to_owned(), "APP-2".to_owned()]);
    assert_eq!(out.results[0].status_kind, StatusKind::Unknown);
    assert_eq!(out.results[0].status_name, "No status");
    assert_eq!(out.results[1].status_kind, StatusKind::Done);
}

#[test]
fn newest_update_first() {
    let index = FindIndex::build(&[
        updated(issue("1", "APP-1", "Deploy"), "2026-01-01T00:00:00Z"),
        updated(issue("2", "APP-2", "Deploy"), "2026-06-01T00:00:00Z"),
    ]);
    let out = index.search("deploy", 10);
    assert_eq!(keys(&out), ["APP-2".to_owned(), "APP-1".to_owned()]);
}

#[test]
fn missing_update_goes_last() {
    let index = FindIndex::build(&[
        issue("1", "APP-1", "Deploy"),
        updated(issue("2", "APP-2", "Deploy"), "2020-01-01T00:00:00Z"),
    ]);
    let out = index.search("deploy", 10);
    assert_eq!(keys(&out), ["APP-2".to_owned(), "APP-1".to_owned()]);
}

#[test]
fn keys_sort_by_number_not_text() {
    let index = FindIndex::build(&[
        issue("1", "APP-10", "Deploy"),
        issue("2", "APP-9", "Deploy"),
    ]);
    let out = index.search("deploy", 10);
    assert_eq!(keys(&out), ["APP-9".to_owned(), "APP-10".to_owned()]);
}

#[test]
fn id_breaks_the_last_tie() {
    let index = FindIndex::build(&[
        issue("10", "APP-1", "Deploy"),
        issue("9", "APP-1", "Deploy"),
    ]);
    let out = index.search("app-1", 10);
    assert_eq!(out.total, 2);
    assert_eq!(out.results[0].id, "9");
    assert_eq!(out.results[1].id, "10");
}

#[test]
fn accents_match_case_insensitively_with_char_ranges() {
    let index = FindIndex::build(&[issue("1", "APP-1", "Café fix")]);
    let out = index.search("CAFÉ", 10);
    assert_eq!(out.total, 1);
    assert_eq!(out.results[0].title_ranges, [(0, 4)]);
}

#[test]
fn dotted_capital_i_matches_plain_i_and_maps_ranges() {
    let index = FindIndex::build(&[issue("1", "APP-1", "İstanbul fix")]);
    let out = index.search("istanbul", 10);
    assert_eq!(out.total, 1);
    assert_eq!(out.results[0].title_ranges, [(0, 8)]);
}

#[test]
fn sharp_s_matches_itself_with_char_ranges_and_never_double_s() {
    let index = FindIndex::build(&[issue("1", "APP-1", "Straße fest")]);
    let out = index.search("STRAßE", 10);
    assert_eq!(out.total, 1);
    assert_eq!(out.results[0].title_ranges, [(0, 6)]);
    // Only lower-casing, no folding (`find.rs`): "ss" is not "ß".
    assert_eq!(index.search("STRASSE", 10).total, 0);
}

#[test]
fn emoji_matches_with_char_ranges() {
    let index = FindIndex::build(&[issue("1", "APP-1", "Fix 🐛 bug")]);
    let out = index.search("🐛", 10);
    assert_eq!(out.total, 1);
    assert_eq!(out.results[0].title_ranges, [(4, 5)]);
}

#[test]
fn japanese_matches_with_char_ranges() {
    let index = FindIndex::build(&[issue("1", "APP-1", "ログイン画面を修正")]);
    let out = index.search("ログイン", 10);
    assert_eq!(out.total, 1);
    assert_eq!(out.results[0].title_ranges, [(0, 4)]);
}

#[test]
fn punctuation_matches_only_itself() {
    let index = FindIndex::build(&[
        issue("1", "APP-1", "Login page"),
        issue("2", "APP-2", "Fix (login)"),
    ]);
    for query in ["!!!", "...", "*", "."] {
        assert_eq!(index.search(query, 10).total, 0, "query: {query}");
    }
    let out = index.search("(login)", 10);
    assert_eq!(out.total, 1);
    assert_eq!(out.results[0].key, "APP-2");
    assert_eq!(out.results[0].title_ranges, [(4, 11)]);
}

#[test]
fn empty_text_returns_open_newest_first() {
    let mut done = updated(issue("1", "APP-1", "Sync"), "2026-11-29T00:00:00Z");
    done.status_category = Some("done".to_owned());
    let index = FindIndex::build(&[
        done,
        updated(issue("2", "APP-2", "Sync"), "2026-11-20T00:00:00Z"),
        updated(issue("3", "APP-3", "Sync"), "2026-11-10T00:00:00Z"),
    ]);
    let out = index.search("   ", 10);
    assert_eq!(keys(&out), ["APP-2".to_owned(), "APP-3".to_owned()]);
    assert_eq!(out.total, 2);
    assert_eq!(out.empty_text, None);
    assert_eq!(out.cut_text, None);
}

#[test]
fn query_is_capped_at_two_hundred_characters() {
    assert_eq!(MAX_QUERY_CHARS, 200);
    let index = FindIndex::build(&[issue("1", "APP-1", &"a".repeat(200))]);
    let long_query = "a".repeat(200) + "b" + &"a".repeat(50);
    let capped = "a".repeat(200);
    let full = index.search(&long_query, 10);
    let prefix = index.search(&capped, 10);
    assert_eq!(full.total, 1);
    assert_eq!(full.total, prefix.total);
    assert_eq!(full.results, prefix.results);
}

#[test]
fn context_issues_are_skipped() {
    let mut context = issue("2", "APP-2", "Login parent");
    context.is_context = true;
    let index = FindIndex::build(&[issue("1", "APP-1", "Login page"), context]);
    assert_eq!(index.len(), 1);
    let out = index.search("login", 10);
    assert_eq!(keys(&out), ["APP-1".to_owned()]);
    assert_eq!(out.total, 1);
}

#[test]
fn limit_caps_results_but_keeps_the_total() {
    let inputs: [IssueInput; 5] = [
        issue("1", "APP-1", "Fix it"),
        issue("2", "APP-2", "Fix it"),
        issue("3", "APP-3", "Fix it"),
        issue("4", "APP-4", "Fix it"),
        issue("5", "APP-5", "Fix it"),
    ];
    let index = FindIndex::build(&inputs);
    let out = index.search("fix", 2);
    assert_eq!(keys(&out), ["APP-1".to_owned(), "APP-2".to_owned()]);
    assert_eq!(out.total, 5);
    assert_eq!(out.cut_text, Some("Showing 2 of 5".to_owned()));
    let none = index.search("fix", 0);
    assert!(none.results.is_empty());
    assert_eq!(none.total, 5);
    assert_eq!(none.cut_text, Some("Showing 0 of 5".to_owned()));
}

#[test]
fn result_texts_are_ready_to_show() {
    assert_eq!(cut_text(50, 312), "Showing 50 of 312");
    assert_eq!(no_match_text("foo"), "No issues match \"foo\".");
    assert_eq!(no_open_text(), "No open issues.");
}

#[test]
fn accessible_name_names_key_title_status_and_parent() {
    assert_eq!(
        accessible_name("APP-7", "Title here", "In Review", Some("APP-9")),
        "APP-7, Title here. Status: In Review. Parent: APP-9."
    );
    assert_eq!(
        accessible_name("APP-7", "Title here", "In Review", None),
        "APP-7, Title here. Status: In Review."
    );
}

#[test]
fn found_issue_carries_status_parent_and_name() {
    let mut input = updated(issue("7", "APP-7", "Title here"), "2026-11-20T00:00:00Z");
    input.status_category = Some("indeterminate".to_owned());
    input.status_name = Some("In Review".to_owned());
    input.parent_key = Some("APP-9".to_owned());
    input.project_id = Some("100".to_owned());
    let index = FindIndex::build(&[input]);
    let out = index.search("title", 10);
    assert_eq!(out.total, 1);
    let found = &out.results[0];
    assert_eq!(found.id, "7");
    assert_eq!(found.key, "APP-7");
    assert_eq!(found.title, "Title here");
    assert_eq!(found.status_kind, StatusKind::Progress);
    assert_eq!(found.status_name, "In Review");
    assert_eq!(found.parent_key, Some("APP-9".to_owned()));
    assert_eq!(found.project_id, Some("100".to_owned()));
    assert_eq!(
        found.name,
        "APP-7, Title here. Status: In Review. Parent: APP-9."
    );
}

#[test]
fn first_id_wins_on_duplicates() {
    let index = FindIndex::build(&[
        issue("1", "APP-1", "Login page"),
        issue("1", "APP-9", "Checkout flow"),
    ]);
    assert_eq!(index.len(), 1);
    assert_eq!(index.search("checkout", 10).total, 0);
    assert_eq!(index.search("login", 10).total, 1);
}

#[test]
fn five_thousand_issues_search_without_timing() {
    let mut inputs = Vec::new();
    for n in 1..=5000 {
        inputs.push(issue(
            &n.to_string(),
            &format!("APP-{n}"),
            &format!("Title {n}"),
        ));
    }
    let index = FindIndex::build(&inputs);
    assert_eq!(index.len(), 5000);
    let out = index.search("4999", 10);
    assert_eq!(out.total, 1);
    assert_eq!(out.results[0].key, "APP-4999");
    assert!(out.results[0].title_ranges.is_empty());
    assert_eq!(out.cut_text, None);
    assert_eq!(out.empty_text, None);
}

#[test]
fn text_with_nothing_left_after_lower_casing_matches_nothing() {
    let index = FindIndex::build(&[issue("1", "APP-1", "Login page slow")]);
    for text in ["\u{307}", " \u{307} \u{307}"] {
        let out = index.search(text, 10);
        assert_eq!(out.total, 0, "{text:?}");
        assert!(out.results.is_empty() && out.empty_text.is_some());
    }
}
