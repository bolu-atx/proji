//! Untrusted Jira strings as Markdown: escaping, code spans, code fences,
//! safe link addresses.
//!
//! Every Jira string is untrusted, and text nodes join: `http` + `://x`
//! must be as safe as one node. So no backslash escapes: NSH rewrites
//! `\[…\]` and `\(…\)` as math before parsing (`latex.rs`), and a
//! backslash only stops a construct in some context. Risky ASCII
//! punctuation becomes decimal character references (`&#91;`), which the
//! parser decodes back to the same characters after the syntax runs.
//! Only `"'%,/?` stay raw: none of them can start or join a construct in
//! `markdown-rs` (`configuration.rs`: attention, autolinks, code, tables,
//! footnotes, math, HTML, hard breaks, lists, headings, quotes, thematic
//! breaks, definitions, labels, front matter, MDX). When in doubt a
//! character is encoded.

use serde_json::Value;

/// Escape untrusted text for `TextView`. Controls, `\n`, `\r`, `\t` and
/// Unicode line separators become spaces; the encoded punctuation above
/// becomes `&#…;`; everything else stays raw. The decoded text is the
/// input back, except controls and line breaks, which become spaces.
pub(super) fn escape_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    for c in text.chars() {
        match c {
            '\n' | '\r' | '\t' | '\u{85}' | '\u{2028}' | '\u{2029}' => out.push(' '),
            c if c.is_control() => out.push(' '),
            '&' | '\\' | '`' | '*' | '_' | '~' | '[' | ']' | '(' | ')' | '<' | '>' | '|' | '$'
            | '#' | '-' | '+' | '=' | '.' | ':' | '@' | '!' | ';' | '^' | '{' | '}' => {
                use std::fmt::Write as _;
                let _ = write!(out, "&#{};", c as u32);
            }
            _ => out.push(c),
        }
    }
    out
}

/// Inline code that keeps `text` exactly: a longer fence than any run
/// inside it, padded when the text touches an edge. `\r\n`, `\r` and `\n`
/// each become one space: CommonMark spans cannot hold a line break, and
/// a bare `\r` is a line ending to the parser
/// (`markdown/mod.rs::prepare`) but not to `str::lines`, so it would
/// break out of a quote or list. Latex (`latex.rs::spans`) leaves spans
/// alone. The one-space strip (`to_mdast.rs::on_exit_raw_text`) takes back
/// the padding, so the parsed text is `text` with line breaks as spaces.
pub(super) fn code_span(text: &str) -> String {
    let flat = text.replace("\r\n", " ").replace(['\r', '\n'], " ");
    let mut run = 0usize;
    let mut best = 0usize;
    for c in flat.chars() {
        if c == '`' {
            run += 1;
            best = best.max(run);
        } else {
            run = 0;
        }
    }
    let fence = "`".repeat(best + 1);
    let padded =
        flat.is_empty() || flat.starts_with(['`', ' ', '\t']) || flat.ends_with(['`', ' ', '\t']);
    if padded {
        format!("{fence} {flat} {fence}")
    } else {
        format!("{fence}{flat}{fence}")
    }
}

/// A fenced code block that keeps its body exactly (but trailing newlines).
/// The fence beats any backtick run inside; a bad language is dropped.
/// `\r\n` and bare `\r` become `\n` first, for the same reason as above.
pub(super) fn code_block(node: &Value) -> String {
    let language = language(node);
    let body: String = node
        .get("content")
        .and_then(Value::as_array)
        .map(|kids| kids.iter().map(scalar_text).collect())
        .unwrap_or_default();
    let body = body.replace("\r\n", "\n").replace('\r', "\n");
    let body = body.trim_end_matches('\n');
    let mut run = 0usize;
    let mut best = 0usize;
    for c in body.chars() {
        if c == '`' {
            run += 1;
            best = best.max(run);
        } else {
            run = 0;
        }
    }
    let fence = "`".repeat(best.max(2) + 1);
    if body.is_empty() {
        format!("{fence}{language}\n{fence}")
    } else {
        format!("{fence}{language}\n{body}\n{fence}")
    }
}

/// A code block language, or empty when it holds unsafe characters.
fn language(node: &Value) -> &str {
    let language = node
        .get("attrs")
        .and_then(|attrs| attrs.get("language"))
        .and_then(Value::as_str)
        .unwrap_or("");
    if language.is_empty()
        || !language
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'+' | b'#'))
    {
        ""
    } else {
        language
    }
}

fn scalar_text(node: &Value) -> &str {
    node.get("text").and_then(Value::as_str).unwrap_or("")
}

/// Keep an `href` only for absolute `http`/`https` addresses, encoding every
/// byte that could end the link early. Anything else gives `None`.
pub(super) fn safe_url(href: &str) -> Option<String> {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let href = href.trim();
    if href.is_empty() {
        return None;
    }
    let (scheme, rest) = href.split_once(':')?;
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return None;
    }
    let rest = rest.strip_prefix("//")?;
    if rest.is_empty() {
        return None;
    }
    let mut url = String::with_capacity(href.len());
    url.push_str(scheme);
    url.push_str("://");
    for byte in rest.bytes() {
        if byte == b'&' {
            // A raw `&` could start a character reference, such as `&copy;`.
            url.push_str("&amp;");
        } else if byte.is_ascii_alphanumeric() || b"-._~/?#[]@!$'*+,;=%:".contains(&byte) {
            url.push(byte as char);
        } else {
            url.push('%');
            url.push(HEX[(byte >> 4) as usize] as char);
            url.push(HEX[(byte & 0xF) as usize] as char);
        }
    }
    Some(url)
}
