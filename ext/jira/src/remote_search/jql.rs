//! The JQL of a remote text search: the shape, the key rule and the two
//! escaping layers.
//!
//! Shape: `project IN ("APP", "OPS") AND <match> ORDER BY updated DESC,
//! key DESC`, where `<match>` is `text ~ "..."`, or
//! `(key = "APP-142" OR text ~ "...")` for key-shaped text.
//!
//! Escaping (two layers):
//!
//! 1. Jira's text search treats `+ - & | ! ( ) { } [ ] ^ ~ * ? \ :` as
//!    operators (Atlassian's "Search for issues using the text field";
//!    **not checked** against a live site: no network is used here, and the
//!    exact set comes from general Lucene knowledge). Each one is prefixed
//!    with a backslash. `"` is escaped the same way as a precaution
//!    (**not checked**). A word that is `AND`, `OR` or `NOT` in any case is
//!    lower-cased, because Lucene reads only the upper-case forms as
//!    operators while matching text case-insensitively (**not checked**).
//! 2. The JQL string itself: `\` and `"` are escaped the way
//!    [`crate::search::quote`] does (backslash first, then the quote).
//!    Control characters never reach either layer: they become spaces first.
//!
//! Because of both layers, the text can never end the string, add a clause,
//! change the projects, or become a wildcard or an operator. The text is cut
//! to [`MAX_TEXT_CHARS`] characters before escaping, so an escape is never
//! cut in two.

use crate::search::quote as quote_jql;

/// How many characters of the user's text are used. The rest is ignored. The
/// cut happens before escaping, so an escape is never cut in two.
pub const MAX_TEXT_CHARS: usize = 200;

/// Why no request goes out. Each reason has a ready text from [`message`].
///
/// [`message`]: EmptyQuery::message
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmptyQuery {
    /// The text is empty or only whitespace.
    EmptyText,
    /// The text has no word to search for: only punctuation or symbols.
    PunctuationOnly,
    /// No project keys were given.
    NoProjects,
}

impl EmptyQuery {
    /// The sentence TSX shows. It names no setting value and no query.
    pub fn message(self) -> String {
        match self {
            EmptyQuery::EmptyText => "Type to search Jira.".to_owned(),
            EmptyQuery::PunctuationOnly => "The text has no words to search for.".to_owned(),
            EmptyQuery::NoProjects => "Choose at least one project to search.".to_owned(),
        }
    }
}

/// A ready JQL query for one search. The caller picks the search ID and hands
/// it back with every page, so that late results can be dropped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Query {
    search_id: u64,
    jql: String,
    text_jql: String,
    key: Option<String>,
}

impl Query {
    /// The caller's search ID, returned with every result.
    pub fn search_id(&self) -> u64 {
        self.search_id
    }

    /// The JQL to send, starting with the key clause for key-shaped text.
    pub fn jql(&self) -> &str {
        &self.jql
    }

    /// The text-only JQL, for the one retry of the 400 rule. Empty for a
    /// query that never had a key clause.
    pub(crate) fn text_jql(&self) -> &str {
        &self.text_jql
    }

    /// The issue key the text looked like, in upper case, if any.
    pub fn key(&self) -> Option<&str> {
        self.key.as_deref()
    }
}

/// True if `text` looks like an issue key: letters, digits or `_`, one dash,
/// then digits. The check runs on the trimmed text and is case-insensitive.
pub(crate) fn key_like(text: &str) -> Option<String> {
    let trimmed = text.trim();
    let (head, tail) = trimmed.split_once('-')?;
    if head.is_empty()
        || tail.is_empty()
        || !head.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        || !tail.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    Some(format!("{}-{tail}", head.to_ascii_uppercase()))
}

/// Control characters become spaces. The text stays otherwise untouched.
pub(crate) fn sanitize(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(MAX_TEXT_CHARS)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// True for the characters that Jira's text search reads as operators.
/// (Lucene set; see the module docs. **Not checked** against a live site.)
fn is_text_special(c: char) -> bool {
    matches!(
        c,
        '+' | '-'
            | '&'
            | '|'
            | '!'
            | '('
            | ')'
            | '{'
            | '}'
            | '['
            | ']'
            | '^'
            | '~'
            | '*'
            | '?'
            | '\\'
            | ':'
            | '"'
    )
}

/// Escapes one sanitized text for Jira's text search: a backslash before every
/// operator character, and `AND`/`OR`/`NOT` as whole words in lower case.
/// Runs of any whitespace become one space. (**Not checked** against a live
/// site; see the module docs.)
pub(crate) fn escape_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for word in text.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        let plain = if word.eq_ignore_ascii_case("and")
            || word.eq_ignore_ascii_case("or")
            || word.eq_ignore_ascii_case("not")
        {
            word.to_ascii_lowercase()
        } else {
            word.to_owned()
        };
        for c in plain.chars() {
            if is_text_special(c) {
                out.push('\\');
            }
            out.push(c);
        }
    }
    out
}

/// Builds the JQL for one search. Empty text, text with no word in it, or no
/// projects mean no request: the reason tells TSX what to show.
pub fn prepare(search_id: u64, text: &str, projects: &[String]) -> Result<Query, EmptyQuery> {
    let kept: Vec<&str> = projects
        .iter()
        .map(String::as_str)
        .filter(|key| !key.is_empty())
        .collect();
    if kept.is_empty() {
        return Err(EmptyQuery::NoProjects);
    }
    let clean = sanitize(text);
    if clean.is_empty() {
        return Err(EmptyQuery::EmptyText);
    }
    if !clean.chars().any(|c| c.is_alphanumeric()) {
        return Err(EmptyQuery::PunctuationOnly);
    }
    let quoted: Vec<String> = kept.iter().map(|key| quote_jql(key)).collect();
    let scope = format!("project IN ({})", quoted.join(", "));
    let text_match = format!("text ~ {}", quote_jql(&escape_text(&clean)));
    let key = key_like(&clean);
    let (jql, text_jql) = match &key {
        Some(found) => (
            format!(
                "{scope} AND (key = {} OR {text_match}) ORDER BY updated DESC, key DESC",
                quote_jql(found)
            ),
            format!("{scope} AND {text_match} ORDER BY updated DESC, key DESC"),
        ),
        None => (
            format!("{scope} AND {text_match} ORDER BY updated DESC, key DESC"),
            String::new(),
        ),
    };
    Ok(Query {
        search_id,
        jql,
        text_jql,
        key,
    })
}
