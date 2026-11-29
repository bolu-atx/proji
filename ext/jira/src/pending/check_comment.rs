//! Settling an unclear comment from a later comment list.
//!
//! Only a COMPLETE comment list that started after the request ended counts.
//! A comment counts as posted only when it is by this account, its ID was
//! not known before sending, and its text is the same after the same
//! clean-up as `comment_adf` (ADF is compared to ADF; times are never used).
//! When the earlier IDs were not known, nothing can ever be proved.
//!
//! Not found is NEVER "not posted": the result is `CannotTell`, with words
//! that warn that posting again can make a second comment. Two matches count
//! as posted, and the caller says that there are two. One posted comment can
//! prove only one change: IDs in `already_used` never match again.

use serde_json::Value;

use crate::writes::text::comment_adf;

/// One comment from the later list: plain data, no times used.
#[derive(Debug, Clone, PartialEq)]
pub struct CommentFact {
    /// The comment ID.
    pub id: String,
    /// The author's account ID, if the read had one.
    pub author: Option<String>,
    /// The body as ADF.
    pub body: Value,
}

/// What a later comment list says about an unclear comment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommentCheck {
    /// Posted. Holds the matching comment IDs: two matches are still
    /// posted, and the caller says that there are two.
    Posted {
        /// The matching comment IDs, oldest first.
        matches: Vec<String>,
    },
    /// Cannot tell: look in Jira first, since posting again can leave the
    /// comment twice.
    CannotTell,
}

/// True when two ADF bodies hold the same text after the same clean-up as
/// `comment_adf`: the text of each is pulled out and rebuilt, and the rebuilt
/// documents are compared. Times are never read.
pub fn bodies_equal(first: &Value, second: &Value) -> bool {
    let (Ok(built_first), Ok(built_second)) = (
        comment_adf(&adf_text(first)),
        comment_adf(&adf_text(second)),
    ) else {
        return false;
    };
    built_first == built_second
}

/// Pulls plain text out of an ADF body: text nodes in order, a soft break
/// inside a paragraph, and a blank line between blocks.
fn adf_text(body: &Value) -> String {
    let mut out = String::new();
    let empty = Vec::new();
    let blocks = body
        .get("content")
        .and_then(Value::as_array)
        .unwrap_or(&empty);
    for block in blocks {
        let empty_nodes = Vec::new();
        let nodes = block
            .get("content")
            .and_then(Value::as_array)
            .unwrap_or(&empty_nodes);
        if nodes.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        for node in nodes {
            let kind = node.get("type").and_then(Value::as_str).unwrap_or("");
            if kind == "hardBreak" {
                out.push('\n');
            } else if let Some(text) = node.get("text").and_then(Value::as_str) {
                out.push_str(text);
            }
        }
    }
    out
}

/// Checks an unclear comment. `draft_body` is the ADF the draft was sent
/// with, `known_ids` the IDs of ALL comments known before sending (`None`
/// when not known: then never provable), and `already_used` the IDs that
/// already proved another draft. `list_complete` must be true and
/// `list_started` after `request_ended`, or nothing is proved.
pub fn check_comment(
    draft_body: &Value,
    known_ids: Option<&[String]>,
    account: &str,
    comments: &[CommentFact],
    list_complete: bool,
    list_started: i64,
    request_ended: i64,
    already_used: &[String],
) -> CommentCheck {
    if !list_complete || list_started <= request_ended {
        return CommentCheck::CannotTell;
    }
    let Some(known_ids) = known_ids else {
        return CommentCheck::CannotTell;
    };
    let mut matches = Vec::new();
    for comment in comments {
        if comment.author.as_deref() != Some(account) {
            continue;
        }
        if known_ids.iter().any(|id| id == &comment.id) {
            continue;
        }
        if already_used.iter().any(|id| id == &comment.id) {
            continue;
        }
        if !bodies_equal(draft_body, &comment.body) {
            continue;
        }
        matches.push(comment.id.clone());
    }
    if matches.is_empty() {
        CommentCheck::CannotTell
    } else {
        CommentCheck::Posted { matches }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn same_text_after_cleanup_is_a_match() {
        assert!(bodies_equal(&adf("hello"), &adf("hello")));
        assert!(bodies_equal(&adf("hi\r\n\nbye"), &adf("hi\n\nbye")));
        assert!(!bodies_equal(&adf("hello"), &adf("goodbye")));
    }

    #[test]
    fn matching_comment_is_posted() {
        let draft = adf("looks good");
        let comments = vec![
            fact("5", Some(ACCOUNT), "something else"),
            fact("6", Some(ACCOUNT), "looks good"),
        ];
        let checked = check_comment(
            &draft,
            Some(&["5".to_owned()]),
            ACCOUNT,
            &comments,
            true,
            1001,
            1000,
            &[],
        );
        assert_eq!(
            checked,
            CommentCheck::Posted {
                matches: vec!["6".to_owned()]
            }
        );
    }

    #[test]
    fn known_ids_never_match() {
        let draft = adf("looks good");
        let comments = vec![fact("5", Some(ACCOUNT), "looks good")];
        let checked = check_comment(
            &draft,
            Some(&["5".to_owned()]),
            ACCOUNT,
            &comments,
            true,
            1001,
            1000,
            &[],
        );
        assert_eq!(checked, CommentCheck::CannotTell);
    }

    #[test]
    fn other_accounts_do_not_match() {
        let draft = adf("looks good");
        let comments = vec![fact("7", Some("account-9"), "looks good")];
        let checked = check_comment(&draft, Some(&[]), ACCOUNT, &comments, true, 1001, 1000, &[]);
        assert_eq!(checked, CommentCheck::CannotTell);
    }

    #[test]
    fn incomplete_or_early_lists_prove_nothing() {
        let draft = adf("looks good");
        let comments = vec![fact("6", Some(ACCOUNT), "looks good")];
        assert_eq!(
            check_comment(
                &draft,
                Some(&[]),
                ACCOUNT,
                &comments,
                false,
                1001,
                1000,
                &[]
            ),
            CommentCheck::CannotTell
        );
        assert_eq!(
            check_comment(&draft, Some(&[]), ACCOUNT, &comments, true, 1000, 1000, &[]),
            CommentCheck::CannotTell
        );
        assert_eq!(
            check_comment(&draft, Some(&[]), ACCOUNT, &comments, true, 999, 1000, &[]),
            CommentCheck::CannotTell
        );
    }

    #[test]
    fn unknown_earlier_ids_can_never_be_proved() {
        let draft = adf("looks good");
        let comments = vec![fact("6", Some(ACCOUNT), "looks good")];
        assert_eq!(
            check_comment(&draft, None, ACCOUNT, &comments, true, 1001, 1000, &[]),
            CommentCheck::CannotTell
        );
    }

    #[test]
    fn not_found_is_cannot_tell_never_not_posted() {
        let draft = adf("looks good");
        let comments = vec![fact("6", Some(ACCOUNT), "nothing like it")];
        assert_eq!(
            check_comment(&draft, Some(&[]), ACCOUNT, &comments, true, 1001, 1000, &[]),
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
            check_comment(&draft, Some(&[]), ACCOUNT, &comments, true, 1001, 1000, &[]),
            CommentCheck::Posted {
                matches: vec!["6".to_owned(), "7".to_owned()]
            }
        );
    }

    #[test]
    fn one_posted_comment_proves_only_one_change() {
        let draft = adf("same words");
        let comments = vec![fact("6", Some(ACCOUNT), "same words")];
        assert_eq!(
            check_comment(
                &draft,
                Some(&[]),
                ACCOUNT,
                &comments,
                true,
                1001,
                1000,
                &["6".to_owned()]
            ),
            CommentCheck::CannotTell
        );
    }
}
