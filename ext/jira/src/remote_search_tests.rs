//! Unit tests for [`super`]: JQL shape, escaping, keys and empty queries.
//! None of these touch the network.

use super::jql::{escape_text, sanitize};
use super::*;
use crate::search::quote as quote_jql;

fn one_project() -> [String; 1] {
    ["APP".to_owned()]
}

fn jql_for(text: &str) -> String {
    prepare(7, text, &one_project()).unwrap().jql().to_owned()
}

/// Reads every `text ~ "..."` string of a JQL back out, with JQL unescaping.
/// A text that broke out of its string would read back as zero or several
/// strings, or with another value.
fn text_strings(jql: &str) -> Vec<String> {
    let bytes = jql.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i + 8 <= bytes.len() {
        if &bytes[i..i + 8] == b"text ~ \"" {
            i += 8;
            let mut raw = Vec::new();
            loop {
                match bytes.get(i) {
                    None => break,
                    Some(b'\\') => {
                        i += 1;
                        if let Some(c) = bytes.get(i) {
                            raw.push(*c);
                            i += 1;
                        } else {
                            break;
                        }
                    }
                    Some(b'"') => {
                        i += 1;
                        break;
                    }
                    Some(c) => {
                        raw.push(*c);
                        i += 1;
                    }
                }
            }
            out.push(String::from_utf8(raw).expect("the JQL is UTF-8"));
        } else {
            i += 1;
        }
    }
    out
}

#[test]
fn plain_text_gives_the_exact_shape() {
    assert_eq!(
        jql_for("login crash"),
        "project IN (\"APP\") AND text ~ \"login crash\" ORDER BY updated DESC, key DESC"
    );
}

#[test]
fn several_projects_are_all_listed() {
    let projects = ["APP".to_owned(), "OPS".to_owned()];
    let query = prepare(7, "login crash", &projects).unwrap();
    assert_eq!(
        query.jql(),
        "project IN (\"APP\", \"OPS\") AND text ~ \"login crash\" ORDER BY updated DESC, key DESC"
    );
    assert_eq!(query.search_id(), 7);
    assert_eq!(query.key(), None);
}

#[test]
fn a_key_shaped_word_matches_the_key_or_the_text() {
    let projects = ["APP".to_owned(), "OPS".to_owned()];
    let query = prepare(7, "app-142", &projects).unwrap();
    assert_eq!(
        query.jql(),
        "project IN (\"APP\", \"OPS\") AND (key = \"APP-142\" OR text ~ \"app\\\\-142\") \
         ORDER BY updated DESC, key DESC"
    );
    assert_eq!(query.key(), Some("APP-142"));
}

#[test]
fn project_keys_are_quoted() {
    let projects = ["A\"B".to_owned()];
    let query = prepare(1, "hi there", &projects).unwrap();
    assert!(query.jql().starts_with("project IN (\"A\\\"B\") AND "));
}

#[test]
fn every_special_character_alone_means_no_request() {
    for c in [
        '+', '-', '&', '|', '!', '(', ')', '{', '}', '[', ']', '^', '~', '*', '?', '\\', ':', '"',
    ] {
        let text: String = [c].iter().collect();
        assert_eq!(
            prepare(1, &text, &one_project()),
            Err(EmptyQuery::PunctuationOnly),
            "a lone {c:?} has no word to search for"
        );
    }
}

#[test]
fn every_special_character_inside_a_word_is_escaped() {
    let cases: [[&str; 2]; 18] = [
        ["a+b", "a\\+b"],
        ["a-b", "a\\-b"],
        ["a&b", "a\\&b"],
        ["a|b", "a\\|b"],
        ["a!b", "a\\!b"],
        ["a(b", "a\\(b"],
        ["a)b", "a\\)b"],
        ["a{b", "a\\{b"],
        ["a}b", "a\\}b"],
        ["a[b", "a\\[b"],
        ["a]b", "a\\]b"],
        ["a^b", "a\\^b"],
        ["a~b", "a\\~b"],
        ["a*b", "a\\*b"],
        ["a?b", "a\\?b"],
        ["a\\b", "a\\\\b"],
        ["a:b", "a\\:b"],
        ["a\"b", "a\\\"b"],
    ];
    for [input, escaped] in cases {
        assert_eq!(text_strings(&jql_for(input)), [escaped], "for {input:?}");
    }
}

#[test]
fn quotes_and_backslashes_at_the_end_stay_inside_the_string() {
    assert_eq!(text_strings(&jql_for("say \"hi\"")), ["say \\\"hi\\\""]);
    assert_eq!(text_strings(&jql_for("foo\\")), ["foo\\\\"]);
    assert_eq!(text_strings(&jql_for("foo\\\\")), ["foo\\\\\\\\"]);
}

#[test]
fn new_lines_become_spaces_and_unicode_stays() {
    assert_eq!(text_strings(&jql_for("a\nb\tc")), ["a b c"]);
    assert_eq!(text_strings(&jql_for("café naïve")), ["café naïve"]);
    assert_eq!(text_strings(&jql_for("日本語テスト")), ["日本語テスト"]);
    assert_eq!(text_strings(&jql_for("🐛 fix")), ["🐛 fix"]);
}

#[test]
fn reserved_words_cannot_become_operators() {
    for [input, expected] in [
        ["AND", "and"],
        ["OR", "or"],
        ["NOT", "not"],
        ["And", "and"],
        ["oR", "or"],
        ["fish AND chips", "fish and chips"],
        ["a OR b NOT c", "a or b not c"],
    ] {
        assert_eq!(text_strings(&jql_for(input)), [expected], "for {input:?}");
    }
    // Words that only contain a reserved word stay untouched.
    for input in ["android", "ORANGE", "notable", "anecdote"] {
        assert_eq!(text_strings(&jql_for(input)), [input]);
    }
}

#[test]
fn clause_and_project_injections_stay_inside_the_one_string() {
    let attacks = [
        "\") OR project = \"OPS",
        "foo\" AND statusCategory = Done",
        "APP-142\" OR text ~ \"x",
        "*",
        "?",
        "~",
        "ORDER BY key ASC",
        "key = \"APP-1",
        "\\",
        "\"",
        "a\" OR \"b\" AND \"c",
    ];
    for input in attacks {
        match prepare(1, input, &one_project()) {
            // Only punctuation: no request, so nothing to break out of.
            Err(EmptyQuery::PunctuationOnly) => {}
            Err(other) => panic!("unexpected empty reason {other:?} for {input:?}"),
            Ok(query) => {
                let jql = query.jql();
                assert_eq!(
                    text_strings(jql).len(),
                    1,
                    "exactly one text string for {input:?}"
                );
                let expected = format!(
                    "project IN (\"APP\") AND text ~ {} ORDER BY updated DESC, key DESC",
                    quote_jql(&escape_text(&sanitize(input)))
                );
                assert_eq!(
                    jql.to_owned(),
                    expected,
                    "the JQL is only the scope, the one string and the order for {input:?}"
                );
            }
        }
    }
}

#[test]
fn long_text_is_cut_before_escaping_so_no_escape_is_split() {
    let long = format!("{}+", "a".repeat(199));
    assert_eq!(long.chars().count(), 200);
    let jql = jql_for(&long);
    assert_eq!(
        text_strings(&jql),
        [format!("{}+", "a".repeat(199)).replace('+', "\\+")]
    );
    let over = "b".repeat(250);
    assert_eq!(text_strings(&jql_for(&over)), ["b".repeat(200)]);
    // A 201st character never survives, even a plain one.
    assert_eq!(jql_for(&over).matches('b').count(), 200);
}

#[test]
fn keys_and_things_that_only_look_like_keys() {
    let projects = ["APP".to_owned(), "OPS".to_owned()];
    for [input, key] in [
        ["APP-142", "APP-142"],
        ["app-142", "APP-142"],
        ["App-007", "APP-007"],
        ["A1_B2-9", "A1_B2-9"],
        ["12-34", "12-34"],
        ["  APP-142  ", "APP-142"],
    ] {
        let query = prepare(3, input, &projects).unwrap();
        assert_eq!(query.key(), Some(key), "for {input:?}");
        let want = format!("key = \"{key}\"");
        assert!(query.jql().contains(want.as_str()), "for {input:?}");
        assert_eq!(
            text_strings(query.jql()).len(),
            1,
            "one text string for {input:?}"
        );
    }
    for input in [
        "APP-",
        "-142",
        "APP-14x",
        "A-B",
        "APP--142",
        "APP 142",
        "APP-142 extra",
        "APP_142",
        "APP.142",
        "APP-142!",
    ] {
        let query = prepare(3, input, &projects).unwrap();
        assert_eq!(query.key(), None, "for {input:?}");
        assert!(!query.jql().contains("key ="), "for {input:?}");
    }
}

#[test]
fn empty_text_punctuation_only_and_no_projects_send_nothing() {
    for input in ["", "   ", "\n\t "] {
        assert_eq!(
            prepare(1, input, &one_project()),
            Err(EmptyQuery::EmptyText)
        );
    }
    for input in ["!!!", "...", "---", "+ & |", "***"] {
        assert_eq!(
            prepare(1, input, &one_project()),
            Err(EmptyQuery::PunctuationOnly),
            "for {input:?}"
        );
    }
    let none: [String; 0] = [];
    assert_eq!(prepare(1, "hello", &none), Err(EmptyQuery::NoProjects));
    let blanks = ["".to_owned()];
    assert_eq!(prepare(1, "hello", &blanks), Err(EmptyQuery::NoProjects));
}

#[test]
fn control_characters_become_spaces() {
    assert_eq!(text_strings(&jql_for("a\u{0}b\u{7}c")), ["a b c"]);
    assert_eq!(
        prepare(1, "\u{0}\u{7}", &one_project()),
        Err(EmptyQuery::EmptyText)
    );
}

#[test]
fn empty_reasons_have_clear_texts() {
    assert_eq!(EmptyQuery::EmptyText.message(), "Type to search Jira.");
    assert_eq!(
        EmptyQuery::PunctuationOnly.message(),
        "The text has no words to search for."
    );
    assert_eq!(
        EmptyQuery::NoProjects.message(),
        "Choose at least one project to search."
    );
}

#[test]
fn rows_say_where_they_come_from_and_whether_they_are_saved() {
    assert_eq!(source_text(true), "From Jira, saved here.");
    assert_eq!(source_text(false), "From Jira, not saved here.");
    let name = accessible_name("APP-1", "Title", "To Do", Some("APP-9"), true);
    assert_eq!(
        name,
        "APP-1, Title. Status: To Do. Parent: APP-9. From Jira, saved here."
    );
    let plain = accessible_name("APP-2", "Other", "No status", None, false);
    assert_eq!(
        plain,
        "APP-2, Other. Status: No status. From Jira, not saved here."
    );
}

#[test]
fn the_request_body_asks_for_fifty_and_no_token_on_the_first_page() {
    let first = request_body(
        "project IN (\"APP\") AND text ~ \"x\" ORDER BY updated DESC, key DESC",
        None,
    );
    assert_eq!(first["maxResults"], 50);
    assert!(first.get("nextPageToken").is_none());
    let fields: Vec<&str> = first["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|field| field.as_str().unwrap())
        .collect();
    for name in ["summary", "status", "parent", "project", "updated"] {
        assert!(fields.contains(&name), "{name} in {fields:?}");
    }
    let second = request_body("jql", Some("tok"));
    assert_eq!(second["nextPageToken"], "tok");
}

#[test]
fn a_cursor_never_shows_its_token() {
    let cursor = Cursor {
        search_id: 1,
        jql: "jql".to_owned(),
        token: "secret-token".to_owned(),
    };
    let shown = format!("{cursor:?}");
    assert!(
        !shown.contains("secret-token"),
        "the token stays out of {shown:?}"
    );
    assert!(shown.contains('1'));
}

#[test]
fn error_texts_name_no_query() {
    for error in [
        SearchError::BadRequest,
        SearchError::Unauthorized,
        SearchError::Forbidden,
        SearchError::RateLimited { wait: None },
        SearchError::Timeout,
        SearchError::Network,
        SearchError::BadReply,
        SearchError::Held,
        SearchError::WrongSearch,
        SearchError::RepeatedToken,
        SearchError::NoProgress,
        SearchError::TooMany,
    ] {
        let problem = error.problem();
        let shown = format!("{error}");
        for banned in ["APP-142", "secret", "tokenabc", "SECRET-JQL"] {
            assert!(!shown.contains(banned), "{banned} in {shown:?}");
            assert!(
                !problem.fix.contains(banned),
                "{banned} in {:?}",
                problem.fix
            );
        }
        assert!(!problem.title.is_empty());
        assert!(!problem.fix.is_empty());
    }
}

#[test]
fn the_wait_that_jira_asks_for_is_kept_for_the_caller() {
    let wait = std::time::Duration::from_secs(120);
    assert_eq!(
        SearchError::from(ApiError::RateLimited { wait }),
        SearchError::RateLimited { wait: Some(wait) }
    );
}
