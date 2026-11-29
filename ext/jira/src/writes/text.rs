//! Plain text to ADF for comments: paragraphs and line breaks only.
//!
//! Everything else is plain text: never a mention, link, macro or markup.
//! Line endings are normalized (`\r\n` and `\r` become `\n`), control
//! characters other than tabs and new lines are dropped, and the text is
//! split into paragraphs on blank lines with soft breaks inside them. Empty
//! text is refused, and so is text over [`MAX_COMMENT_CHARS`].
//!
//! The limit (30,000 chars) stays below Jira's own comment cap (32,767 chars
//! of rendered text, per Atlassian's REST v3 "Add comment" docs): a comment
//! that fits here always fits there. Tabs survive (they are kept as text);
//! carriage returns do not (they are normalized to `\n` first).

use serde_json::{Value, json};

/// The most chars of plain text one comment may hold. Below Jira's 32,767-char
/// comment cap, so a comment that fits here always fits there.
pub const MAX_COMMENT_CHARS: usize = 30_000;

/// Why plain text cannot become a comment body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextError {
    /// Nothing but white space.
    Empty,
    /// Over [`MAX_COMMENT_CHARS`] chars.
    TooLong,
}

/// Makes the ADF `body` for a comment from plain text. See the module text.
/// `Err` holds no input text.
pub fn comment_adf(text: &str) -> Result<Value, TextError> {
    let cleaned = clean(text);
    if cleaned.is_empty() {
        return Err(TextError::Empty);
    }
    if cleaned.chars().count() > MAX_COMMENT_CHARS {
        return Err(TextError::TooLong);
    }
    let mut blocks: Vec<Value> = Vec::new();
    for paragraph in cleaned.split("\n\n") {
        let lines: Vec<&str> = paragraph.split('\n').collect();
        let mut content: Vec<Value> = Vec::new();
        for (index, line) in lines.iter().enumerate() {
            if index > 0 {
                content.push(json!({"type": "hardBreak"}));
            }
            if !line.is_empty() {
                content.push(json!({"type": "text", "text": *line}));
            }
        }
        if content.is_empty() {
            continue;
        }
        blocks.push(json!({"type": "paragraph", "content": content}));
    }
    if blocks.is_empty() {
        return Err(TextError::Empty);
    }
    Ok(json!({"type": "doc", "version": 1, "content": blocks}))
}

/// Normalizes line endings and drops control characters other than tab and
/// new line. Runs of blank lines become one paragraph break, and leading and
/// trailing blank lines go.
fn clean(text: &str) -> String {
    let ends = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut out = String::with_capacity(ends.len());
    for c in ends.chars() {
        if c == '\n' || c == '\t' || !c.is_control() {
            out.push(c);
        }
    }
    // Collapse 3+ new lines to a paragraph break, then trim blank edges.
    let mut collapsed = String::with_capacity(out.len());
    let mut blanks = 0;
    for line in out.split('\n') {
        if line.trim().is_empty() {
            blanks += 1;
            continue;
        }
        if !collapsed.is_empty() && blanks > 0 {
            collapsed.push_str("\n\n");
        } else if !collapsed.is_empty() {
            collapsed.push('\n');
        }
        collapsed.push_str(line);
        blanks = 0;
    }
    collapsed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts_of(body: &Value) -> Vec<String> {
        body.get("content")
            .and_then(Value::as_array)
            .unwrap()
            .iter()
            .flat_map(|block| {
                block
                    .get("content")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default()
            })
            .filter_map(|node| node.get("text").and_then(Value::as_str).map(str::to_owned))
            .collect()
    }

    #[test]
    fn paragraphs_and_line_breaks_only() {
        let body = comment_adf("first\nsecond\n\nthird").unwrap();
        assert_eq!(body.get("type").and_then(Value::as_str), Some("doc"));
        let blocks = body.get("content").and_then(Value::as_array).unwrap();
        assert_eq!(blocks.len(), 2);
        assert_eq!(
            blocks[0].get("type").and_then(Value::as_str),
            Some("paragraph")
        );
        let first = blocks[0].get("content").and_then(Value::as_array).unwrap();
        assert_eq!(first.len(), 3);
        assert_eq!(
            first[1].get("type").and_then(Value::as_str),
            Some("hardBreak")
        );
    }

    /// Every node type in the body, depth first.
    fn node_types(value: &Value, out: &mut Vec<String>) {
        if let Some(kind) = value.get("type").and_then(Value::as_str) {
            out.push(kind.to_owned());
        }
        if let Some(content) = value.get("content").and_then(Value::as_array) {
            for child in content {
                node_types(child, out);
            }
        }
    }

    #[test]
    fn markup_like_text_stays_plain_text() {
        for text in [
            "[mention](https://example.com)",
            "<a href=\"https://example.com\">x</a>",
            "{panel}hi{panel}",
            "@here look",
            "https://example.com",
            "[!NOTE] shaped",
            "*bold* _em_ `code`",
        ] {
            let body = comment_adf(text).unwrap();
            // Every char survives as plain text: no node is dropped or made.
            assert_eq!(texts_of(&body), vec![text.to_owned()], "{text:?}");
            let mut types = Vec::new();
            node_types(&body, &mut types);
            assert!(
                types.iter().all(|kind| matches!(
                    kind.as_str(),
                    "doc" | "paragraph" | "text" | "hardBreak"
                )),
                "{text:?}: {types:?}"
            );
        }
    }

    #[test]
    fn line_endings_controls_and_limits() {
        let body = comment_adf("a\r\nb\rc").unwrap();
        assert_eq!(texts_of(&body), vec!["a", "b", "c"]);
        let body = comment_adf("a\x00b\x07c\td").unwrap();
        assert_eq!(texts_of(&body).join(""), "abc\td");
        assert_eq!(comment_adf("   \n\t\n  "), Err(TextError::Empty));
        assert_eq!(comment_adf(""), Err(TextError::Empty));
        assert_eq!(
            comment_adf(&"x".repeat(MAX_COMMENT_CHARS + 1)),
            Err(TextError::TooLong)
        );
        assert!(comment_adf(&"x".repeat(MAX_COMMENT_CHARS)).is_ok());
    }
}
