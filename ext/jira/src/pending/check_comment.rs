//! Settling an unclear comment from a later comment list.
//!
//! Only a COMPLETE comment list that started after the request ended counts.
//! A comment counts as posted only when it is by this account, its ID was
//! not known before sending, and its body is the same ADF as the draft's.
//! The comparison is strict: only a doc of paragraphs that hold plain text
//! nodes (no marks) and hard breaks can match. Neighbouring text nodes join.
//! Harmless attributes (`localId`) are ignored. A list, mention, link, mark,
//! media or any nested content never matches: "cannot tell" is the safe
//! answer. Times are never used. When the earlier IDs were not known, or the
//! end time is not known, nothing can ever be proved.
//!
//! Not found is NEVER "not posted": the result is `CannotTell`, with words
//! that warn that posting again can make a second comment. Two matches count
//! as posted, and the caller says that there are two. One posted comment can
//! prove only one change: IDs in `already_used` never match again.

use serde_json::{Map, Value};

/// One comment from the later list: plain data, no times used.
#[derive(Clone, PartialEq)]
pub struct CommentFact {
    /// The comment ID.
    pub id: String,
    /// The author's account ID, if the read had one.
    pub author: Option<String>,
    /// The body as ADF.
    pub body: Value,
}

/// Never prints the comment's text.
impl std::fmt::Debug for CommentFact {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CommentFact")
            .field("id", &self.id)
            .field("author", &self.author)
            .finish_non_exhaustive()
    }
}

/// What a later comment list says about an unclear comment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommentCheck {
    /// Posted. Holds the matching comment IDs: two matches are still
    /// posted, and the caller says that there are two.
    Posted {
        /// The matching comment IDs, in list order.
        matches: Vec<String>,
    },
    /// Cannot tell: look in Jira first, since posting again can leave the
    /// comment twice.
    CannotTell,
}

/// The facts for one comment check.
#[derive(Debug, Clone, Copy)]
pub struct CommentCheckInput<'a> {
    /// The ADF the draft was sent with.
    pub draft_body: &'a Value,
    /// The IDs of ALL comments known before sending, or `None` when not
    /// known: then never provable.
    pub known_ids: Option<&'a [String]>,
    /// The account that sent the comment.
    pub account: &'a str,
    /// The comments of the later list.
    pub comments: &'a [CommentFact],
    /// True only when the list is complete.
    pub list_complete: bool,
    /// When the list read started, seconds.
    pub list_started: i64,
    /// When the request ended, seconds. `None` when not known.
    pub request_ended: Option<i64>,
    /// IDs that already proved another draft.
    pub already_used: &'a [String],
}

/// One piece of a paragraph, after neighbouring text nodes join.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Piece {
    Text(String),
    Break,
}

/// Keys of `object` must all be in `allowed`.
fn keys_within(object: &Map<String, Value>, allowed: &[&str]) -> bool {
    object.keys().all(|key| allowed.contains(&key.as_str()))
}

fn type_is(object: &Map<String, Value>, expected: &str) -> bool {
    object.get("type").and_then(Value::as_str) == Some(expected)
}

/// Attributes that do not change the meaning: only a `localId`, and for a
/// hard break Jira's `text` of a new line.
fn harmless_attrs(object: &Map<String, Value>, allow_break_text: bool) -> bool {
    let Some(attrs) = object.get("attrs") else {
        return true;
    };
    let Some(attrs) = attrs.as_object() else {
        return false;
    };
    attrs.iter().all(|(key, value)| match key.as_str() {
        "localId" => value.is_string(),
        "text" => allow_break_text && value.as_str() == Some("\n"),
        _ => false,
    })
}

fn parse_paragraph(block: &Value) -> Option<Vec<Piece>> {
    let block = block.as_object()?;
    if !type_is(block, "paragraph")
        || !keys_within(block, &["type", "content", "attrs"])
        || !harmless_attrs(block, false)
    {
        return None;
    }
    let empty = Vec::new();
    let nodes = match block.get("content") {
        None => &empty,
        Some(content) => content.as_array()?,
    };
    let mut pieces: Vec<Piece> = Vec::new();
    for node in nodes {
        let node = node.as_object()?;
        if type_is(node, "hardBreak") {
            if !keys_within(node, &["type", "attrs"]) || !harmless_attrs(node, true) {
                return None;
            }
            pieces.push(Piece::Break);
        } else if type_is(node, "text") {
            if !keys_within(node, &["type", "text", "marks"]) {
                return None;
            }
            if let Some(marks) = node.get("marks")
                && !marks.as_array()?.is_empty()
            {
                return None;
            }
            let text = node.get("text")?.as_str()?;
            if text.is_empty() {
                return None;
            }
            match pieces.last_mut() {
                Some(Piece::Text(last)) => last.push_str(text),
                _ => pieces.push(Piece::Text(text.to_owned())),
            }
        } else {
            return None;
        }
    }
    Some(pieces)
}

/// Reads a doc strictly. `None` for anything that is not a plain doc, or a
/// doc without any text.
fn parse_doc(body: &Value) -> Option<Vec<Vec<Piece>>> {
    let doc = body.as_object()?;
    if !type_is(doc, "doc") || !keys_within(doc, &["type", "version", "content"]) {
        return None;
    }
    if doc
        .get("version")
        .is_some_and(|version| version.as_i64() != Some(1))
    {
        return None;
    }
    let blocks = doc.get("content")?.as_array()?;
    let paragraphs: Option<Vec<Vec<Piece>>> = blocks.iter().map(parse_paragraph).collect();
    let paragraphs = paragraphs?;
    let has_text = paragraphs
        .iter()
        .flatten()
        .any(|piece| matches!(piece, Piece::Text(_)));
    has_text.then_some(paragraphs)
}

/// True when the body is a plain doc that `comment_adf` could have made (and
/// that this module can compare).
pub(super) fn is_plain_doc(body: &Value) -> bool {
    parse_doc(body).is_some()
}

/// True when both bodies are plain docs with the same paragraphs, text and
/// breaks. Anything this module does not know makes it `false`. Times are
/// never read.
pub fn bodies_equal(first: &Value, second: &Value) -> bool {
    match (parse_doc(first), parse_doc(second)) {
        (Some(first), Some(second)) => first == second,
        _ => false,
    }
}

/// Checks an unclear comment. See the module text and [`CommentCheckInput`].
pub fn check_comment(input: CommentCheckInput<'_>) -> CommentCheck {
    let (Some(known_ids), Some(ended)) = (input.known_ids, input.request_ended) else {
        return CommentCheck::CannotTell;
    };
    if !input.list_complete || input.list_started <= ended {
        return CommentCheck::CannotTell;
    }
    let matches: Vec<String> = input
        .comments
        .iter()
        .filter(|comment| comment.author.as_deref() == Some(input.account))
        .filter(|comment| !known_ids.contains(&comment.id))
        .filter(|comment| !input.already_used.contains(&comment.id))
        .filter(|comment| bodies_equal(input.draft_body, &comment.body))
        .map(|comment| comment.id.clone())
        .collect();
    if matches.is_empty() {
        CommentCheck::CannotTell
    } else {
        CommentCheck::Posted { matches }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::writes::text::comment_adf;
    use serde_json::json;

    const ACCOUNT: &str = "account-1";

    fn adf(text: &str) -> Value {
        comment_adf(text).unwrap()
    }

    fn fact(id: &str, author: Option<&str>, text: &str) -> CommentFact {
        CommentFact {
            id: id.to_owned(),
            author: author.map(str::to_owned),
            body: adf(text),
        }
    }

    fn input<'a>(
        draft: &'a Value,
        known: Option<&'a [String]>,
        comments: &'a [CommentFact],
    ) -> CommentCheckInput<'a> {
        CommentCheckInput {
            draft_body: draft,
            known_ids: known,
            account: ACCOUNT,
            comments,
            list_complete: true,
            list_started: 1001,
            request_ended: Some(1000),
            already_used: &[],
        }
    }

    fn doc(content: Value) -> Value {
        json!({"type": "doc", "version": 1, "content": content})
    }

    #[test]
    fn same_text_is_a_match_and_other_text_is_not() {
        assert!(bodies_equal(&adf("hello"), &adf("hello")));
        assert!(bodies_equal(&adf("hi\r\n\nbye"), &adf("hi\n\nbye")));
        assert!(!bodies_equal(&adf("hello"), &adf("goodbye")));
        assert!(!bodies_equal(&adf("a\nb"), &adf("a b")));
    }

    #[test]
    fn neighbouring_text_nodes_and_local_ids_do_not_matter() {
        let split = doc(json!([{"type": "paragraph", "attrs": {"localId": "x"},
            "content": [{"type": "text", "text": "hel"}, {"type": "text", "text": "lo"}]}]));
        assert!(bodies_equal(&adf("hello"), &split));
        let jira_break = doc(json!([{"type": "paragraph", "content": [
            {"type": "text", "text": "a"},
            {"type": "hardBreak", "attrs": {"text": "\n"}},
            {"type": "text", "text": "b"}]}]));
        assert!(bodies_equal(&adf("a\nb"), &jira_break));
    }

    #[test]
    fn anything_that_is_not_plain_never_matches() {
        let draft = adf("hello");
        let cases = [
            json!([{"type": "paragraph", "content": [
                {"type": "text", "text": "hello", "marks": [{"type": "strong"}]}]}]),
            json!([{"type": "paragraph", "content": [
                {"type": "text", "text": "hel"}, {"type": "mention", "attrs": {"id": "9"}},
                {"type": "text", "text": "lo"}]}]),
            json!([{"type": "paragraph", "content": [
                {"type": "text", "text": "hello", "marks": [{"type": "link", "attrs": {"href": "x"}}]}]}]),
            json!([{"type": "bulletList", "content": [{"type": "listItem", "content": [
                {"type": "paragraph", "content": [{"type": "text", "text": "hello"}]}]}]}]),
            json!([{"type": "paragraph", "content": [{"type": "text", "text": "hello"}]},
                   {"type": "mediaSingle", "content": []}]),
            json!([{"type": "paragraph", "attrs": {"align": "end"},
                "content": [{"type": "text", "text": "hello"}]}]),
            json!([{"type": "blockquote", "content": [{"type": "paragraph",
                "content": [{"type": "text", "text": "hello"}]}]}]),
        ];
        for content in cases {
            assert!(!bodies_equal(&draft, &doc(content.clone())), "{content}");
            // Two copies of the same odd doc never match each other either.
            assert!(!bodies_equal(&doc(content.clone()), &doc(content)));
        }
        let skipped = doc(json!([{"type": "paragraph", "content": [
            {"type": "text", "text": "hello"}, {"type": "emoji", "attrs": {"shortName": ":x:"}}]}]));
        assert!(!bodies_equal(&draft, &skipped));
    }

    #[test]
    fn matching_comment_is_posted() {
        let draft = adf("looks good");
        let comments = vec![
            fact("5", Some(ACCOUNT), "something else"),
            fact("6", Some(ACCOUNT), "looks good"),
        ];
        let known = ["5".to_owned()];
        let checked = check_comment(input(&draft, Some(&known), &comments));
        assert_eq!(
            checked,
            CommentCheck::Posted {
                matches: vec!["6".to_owned()]
            }
        );
    }

    #[test]
    fn known_ids_and_other_accounts_never_match() {
        let draft = adf("looks good");
        let comments = vec![fact("5", Some(ACCOUNT), "looks good")];
        let known = ["5".to_owned()];
        assert_eq!(
            check_comment(input(&draft, Some(&known), &comments)),
            CommentCheck::CannotTell
        );
        let other = vec![fact("7", Some("account-9"), "looks good")];
        assert_eq!(
            check_comment(input(&draft, Some(&[]), &other)),
            CommentCheck::CannotTell
        );
        let nobody = vec![fact("8", None, "looks good")];
        assert_eq!(
            check_comment(input(&draft, Some(&[]), &nobody)),
            CommentCheck::CannotTell
        );
    }

    #[test]
    fn incomplete_early_or_unknown_lists_prove_nothing() {
        let draft = adf("looks good");
        let comments = vec![fact("6", Some(ACCOUNT), "looks good")];
        let base = input(&draft, Some(&[]), &comments);
        assert!(matches!(check_comment(base), CommentCheck::Posted { .. }));
        let partial = CommentCheckInput {
            list_complete: false,
            ..base
        };
        assert_eq!(check_comment(partial), CommentCheck::CannotTell);
        let at_end = CommentCheckInput {
            list_started: 1000,
            ..base
        };
        assert_eq!(check_comment(at_end), CommentCheck::CannotTell);
        let before = CommentCheckInput {
            list_started: 999,
            ..base
        };
        assert_eq!(check_comment(before), CommentCheck::CannotTell);
        let no_end = CommentCheckInput {
            request_ended: None,
            ..base
        };
        assert_eq!(check_comment(no_end), CommentCheck::CannotTell);
        let no_ids = CommentCheckInput {
            known_ids: None,
            ..base
        };
        assert_eq!(check_comment(no_ids), CommentCheck::CannotTell);
    }

    #[test]
    fn not_found_is_cannot_tell_never_not_posted() {
        let draft = adf("looks good");
        let comments = vec![fact("6", Some(ACCOUNT), "nothing like it")];
        assert_eq!(
            check_comment(input(&draft, Some(&[]), &comments)),
            CommentCheck::CannotTell
        );
    }

    #[test]
    fn two_matches_are_posted_with_both_ids() {
        let draft = adf("same words");
        let comments = vec![
            fact("6", Some(ACCOUNT), "same words"),
            fact("7", Some(ACCOUNT), "same words"),
        ];
        assert_eq!(
            check_comment(input(&draft, Some(&[]), &comments)),
            CommentCheck::Posted {
                matches: vec!["6".to_owned(), "7".to_owned()]
            }
        );
    }

    #[test]
    fn one_posted_comment_proves_only_one_change() {
        let draft = adf("same words");
        let comments = vec![fact("6", Some(ACCOUNT), "same words")];
        let used = ["6".to_owned()];
        let checked = CommentCheckInput {
            already_used: &used,
            ..input(&draft, Some(&[]), &comments)
        };
        assert_eq!(check_comment(checked), CommentCheck::CannotTell);
    }
}
