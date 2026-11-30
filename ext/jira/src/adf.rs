//! Jira rich text (Atlassian Document Format) as Markdown.
//!
//! Jira Cloud sends issue bodies and comments as ADF JSON. The details view
//! shows them through NSH's `TextView` (CommonMark with GitHub extensions,
//! math, alerts and raw HTML). Every Jira string is untrusted, and adjacent
//! text nodes join, so each node is escaped without looking at its
//! neighbors: risky ASCII punctuation becomes decimal character references
//! (`&#91;`), which read back as the same text after parsing. Links are
//! only made for absolute `http` and `https` addresses, and code keeps its
//! text exactly. Anything that cannot be shown sets
//! [`AdfMarkdown::unsupported`]. Bad input never panics.
//!
//! The screen that shows this Markdown must turn these `TextView`
//! `MarkdownOptions` off (names from
//! `nsh-base-0.7.2/src/text_view/extension.rs`): `html`, `math`, `alerts`
//! and `images` (all default on), and must leave `frontmatter`, `mdx` and
//! `streaming` at their defaults (off); `links` stays on for link marks
//! and cards. `math` off skips the TeX rewrite (`latex.rs`) and the math
//! syntax; `html` off shows stray markup as text; `alerts` off keeps
//! `[!NOTE]`-shaped text from becoming an alert; `images` off keeps
//! everything text (this converter never emits image syntax); `frontmatter`
//! off keeps a leading `---` rule from reading as YAML; `mdx` and
//! `streaming` do not fit static text. The output stays safe with
//! everything left on except `alerts`: NSH checks quotes for alerts after
//! decoding references (`markdown/mod.rs::alert`), so no escaping can stop
//! `[!NOTE]`-shaped text from matching there.

use serde_json::Value;

mod escape;
use escape::{code_block, code_span, escape_text, safe_url};

#[cfg(test)]
#[path = "adf_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "adf_fix_tests.rs"]
mod fix_tests;

/// The nesting limit. Past it, nodes become the marker instead of
/// recursing, so hostile input cannot overflow the stack. Each level only
/// formats its own markers, so the work stays linear.
const MAX_DEPTH: usize = 64;

/// What attachments and other media become. Media is never a link or image.
const ATTACHMENT: &str = "[Attachment: not shown in proji]";

/// What unsupported content becomes. Always paired with the flag.
const UNSUPPORTED: &str = "[Content not supported]";

/// One ADF value rendered as Markdown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdfMarkdown {
    /// The Markdown text. Empty when the input held nothing readable.
    pub text: String,
    /// True when any content was unsupported or left out: an attachment or
    /// other media, an unknown node, an invalid date, a rejected link or
    /// card address, or content past the nesting limit.
    pub unsupported: bool,
}

/// Render one ADF value as Markdown: a `doc` as blocks, anything else as
/// one block. Never panics.
pub fn adf_to_markdown(doc: &Value) -> AdfMarkdown {
    let mut state = State {
        unsupported: false,
        in_cell: false,
    };
    let blocks = if kind(doc) == "doc" {
        child_blocks(doc, 0, &mut state)
    } else {
        block(doc, 0, &mut state).into_iter().collect()
    };
    AdfMarkdown {
        text: strip_final_break(&finish(blocks)),
        unsupported: state.unsupported,
    }
}

/// The document without a hard break at its very end: the `\` would stay
/// visible, as there is no next line to break onto. Only a hard break
/// leaves a raw trailing backslash, so a trailing one is always that.
fn strip_final_break(text: &str) -> String {
    text.strip_suffix('\\').unwrap_or(text).to_string()
}

struct State {
    unsupported: bool,
    /// Inside a table cell, where a raw `|` ends the cell, also in a code span.
    in_cell: bool,
}

fn kind(node: &Value) -> &str {
    node.get("type").and_then(Value::as_str).unwrap_or("")
}

fn scalar_text(node: &Value) -> &str {
    node.get("text").and_then(Value::as_str).unwrap_or("")
}

/// The `attrs.text` of a node, when it is a non-empty string.
fn attr_text(node: &Value) -> Option<&str> {
    node.get("attrs")
        .and_then(|attrs| attrs.get("text"))
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
}

/// A `date` node as a UTC calendar day, from an integer (or integer-string)
/// millisecond timestamp. Anything else is `None`, and counts as unsupported.
fn date_text(node: &Value) -> Option<String> {
    let stamp = &node["attrs"]["timestamp"];
    let millis = stamp
        .as_i64()
        .or_else(|| stamp.as_u64().and_then(|n| i64::try_from(n).ok()))
        .or_else(|| stamp.as_str().and_then(|text| text.parse::<i64>().ok()))?;
    days_to_date(millis.div_euclid(86_400_000))
}

/// Days since 1970-01-01 as a date (Hinnant's `civil_from_days`).
fn days_to_date(days: i64) -> Option<String> {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let doe = shifted - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let month0 = (5 * doy + 2) / 153;
    let day = doy - (153 * month0 + 2) / 5 + 1;
    let month = if month0 < 10 { month0 + 3 } else { month0 - 9 };
    if month <= 2 {
        year += 1;
    }
    if !(1..=9999).contains(&year) {
        return None;
    }
    Some(format!("{year:04}-{month:02}-{day:02}"))
}

/// Inline text with its marks. A `code` mark keeps the raw text in a span;
/// the others wrap escaped text, with spaces moved outside the markers. A
/// rejected link drops the address but keeps the label; an empty label
/// shows the address.
fn marked_text(node: &Value, state: &mut State) -> String {
    let raw = scalar_text(node);
    let mut link = None;
    let mut strong = false;
    let mut em = false;
    let mut code = false;
    let mut strike = false;
    for mark in node
        .get("marks")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        match kind(mark) {
            "strong" => strong = true,
            "em" => em = true,
            "code" => code = true,
            "strike" => strike = true,
            "link" => {
                link = mark
                    .get("attrs")
                    .and_then(|attrs| attrs.get("href"))
                    .and_then(Value::as_str)
                    .filter(|href| !href.is_empty());
            }
            _ => {}
        }
    }
    // In a cell, code with a pipe is plain escaped text: `\|` inside code fails after a backslash
    // (`\\|` ends the cell, and the rest of the code becomes live Markdown).
    let code = code && !(state.in_cell && raw.contains('|'));
    let mut text = if code {
        code_span(raw)
    } else {
        escape_text(raw)
    };
    if code {
        if strike {
            text = format!("~~{text}~~");
        }
        if em {
            text = format!("_{text}_");
        }
        if strong {
            text = format!("**{text}**");
        }
    } else {
        text = wrap_marks(&text, strong, em, strike);
    }
    if let Some(href) = link {
        match safe_url(href) {
            Some(url) => {
                if text.is_empty() {
                    text = escape_text(href.trim());
                }
                text = format!("[{text}]({url})");
            }
            None => {
                state.unsupported = true;
            }
        }
    }
    text
}

/// Escaped text with its marks. Leading and trailing spaces move outside
/// the markers, or Markdown would show the markers instead of wrapping.
/// Text of only spaces, or an empty string, gets no markers.
fn wrap_marks(text: &str, strong: bool, em: bool, strike: bool) -> String {
    let leading = text.len() - text.trim_start_matches(' ').len();
    let trailing = text.len() - text.trim_end_matches(' ').len();
    let core = text
        .get(leading..text.len().saturating_sub(trailing))
        .unwrap_or("");
    if core.is_empty() {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len() + 8);
    out.push_str(&text[..leading]);
    if strong {
        out.push_str("**");
    }
    if em {
        out.push('_');
    }
    if strike {
        out.push_str("~~");
    }
    out.push_str(core);
    if strike {
        out.push_str("~~");
    }
    if em {
        out.push('_');
    }
    if strong {
        out.push_str("**");
    }
    out.push_str(&text[text.len() - trailing..]);
    out
}

/// A task or decision item holds its text directly, with no paragraph around it. All of it is one
/// line of text. `None` for any other node, or if the item holds blocks.
fn inline_item(node: &Value, depth: usize, state: &mut State) -> Option<Option<String>> {
    let kids = node.get("content").and_then(Value::as_array)?;
    let inline_only = matches!(kind(node), "taskItem" | "decisionItem")
        && !kids.iter().any(|kid| is_block(kind(kid)));
    inline_only.then(|| non_empty(&inline_children(node, depth, state)))
}

/// The blocks inside `node`, one per child block.
fn child_blocks(node: &Value, depth: usize, state: &mut State) -> Vec<String> {
    if let Some(line) = inline_item(node, depth, state) {
        return line.into_iter().collect();
    }
    node.get("content")
        .and_then(Value::as_array)
        .map(|kids| {
            kids.iter()
                .filter_map(|kid| block(kid, depth + 1, state))
                .collect()
        })
        .unwrap_or_default()
}

/// The blocks inside `node`, each with the kind of the child that made it.
/// Children that render to nothing leave no entry, so the first entry is
/// the first visible block.
fn child_blocks_kinded(node: &Value, depth: usize, state: &mut State) -> Vec<(String, String)> {
    if let Some(line) = inline_item(node, depth, state) {
        return line
            .into_iter()
            .map(|text| ("paragraph".to_owned(), text))
            .collect();
    }
    node.get("content")
        .and_then(Value::as_array)
        .map(|kids| {
            kids.iter()
                .filter_map(|kid| {
                    block(kid, depth + 1, state).map(|text| (kind(kid).to_owned(), text))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// One block: a paragraph, a list, a table, a whole fence.
fn block(node: &Value, depth: usize, state: &mut State) -> Option<String> {
    if depth > MAX_DEPTH {
        state.unsupported = true;
        return Some(UNSUPPORTED.to_string());
    }
    if let Value::String(text) = node {
        return non_empty(&escape_text(text));
    }
    if !node.is_object() {
        return None;
    }
    match kind(node) {
        "doc" => joined(child_blocks(node, depth, state)),
        "paragraph" => {
            let line = inline_children(node, depth, state);
            non_empty(line.trim_start_matches([' ', '\t']))
        }
        "heading" => non_empty(&heading(node, depth, state)),
        "bulletList" => list(node, false, depth, state),
        "orderedList" => list(node, true, depth, state),
        "taskList" => task_list(node, depth, state),
        "decisionList" => decision_list(node, depth, state),
        "codeBlock" => Some(code_block(node)),
        "blockquote" => quote_blocks(&child_blocks(node, depth, state), None),
        "panel" => panel(node, depth, state),
        "expand" => expand(node, depth, state),
        "rule" => Some("---".to_string()),
        "table" => table(node, depth, state),
        "media" | "mediaInline" | "mediaSingle" | "mediaGroup" => {
            state.unsupported = true;
            Some(ATTACHMENT.to_string())
        }
        "text" | "hardBreak" | "mention" | "emoji" | "inlineCard" | "blockCard" | "status"
        | "date" => non_empty(&inline(node, depth, state)),
        "listItem" | "taskItem" | "decisionItem" | "tableRow" | "tableCell" | "tableHeader" => {
            joined(child_blocks(node, depth, state))
        }
        _ => fallback_block(node, depth, state),
    }
}

/// Inline content: text with its marks, and the leaf inline nodes Jira uses.
fn inline(node: &Value, depth: usize, state: &mut State) -> String {
    if depth > MAX_DEPTH {
        state.unsupported = true;
        return UNSUPPORTED.to_string();
    }
    if let Value::String(text) = node {
        return escape_text(text);
    }
    if !node.is_object() {
        return String::new();
    }
    match kind(node) {
        "text" => marked_text(node, state),
        "hardBreak" => "\\\n".to_string(),
        "mention" => mention(node),
        "emoji" => attr_text(node)
            .or_else(|| short_name(node))
            .map_or_else(String::new, escape_text),
        "inlineCard" | "blockCard" => card(node, state),
        "media" | "mediaInline" | "mediaSingle" | "mediaGroup" => {
            state.unsupported = true;
            ATTACHMENT.to_string()
        }
        "status" => attr_text(node).map_or_else(String::new, escape_text),
        "date" => match date_text(node) {
            Some(day) => day,
            None => {
                state.unsupported = true;
                UNSUPPORTED.to_string()
            }
        },
        "rule" => "---".to_string(),
        "paragraph" | "heading" | "blockquote" | "panel" | "expand" | "codeBlock" | "table"
        | "tableRow" | "tableCell" | "tableHeader" | "bulletList" | "orderedList" | "taskList"
        | "decisionList" | "listItem" | "taskItem" | "decisionItem" | "doc" => {
            inline_children(node, depth, state)
        }
        _ => {
            state.unsupported = true;
            with_marker(&inline_children(node, depth, state))
        }
    }
}

fn inline_children(node: &Value, depth: usize, state: &mut State) -> String {
    let Some(kids) = node.get("content").and_then(Value::as_array) else {
        return escape_text(scalar_text(node));
    };
    let mut text = String::new();
    for kid in kids {
        if is_block(kind(kid)) {
            let piece = inline_children(kid, depth + 1, state);
            if piece.is_empty() {
                continue;
            }
            // Block children of a cell or unknown wrapper stay on one line.
            if !text.is_empty() && !text.ends_with(' ') && !text.ends_with('\n') {
                text.push(' ');
            }
            text.push_str(&piece);
        } else {
            let piece = inline(kid, depth + 1, state);
            // Two code spans side by side would join their fences into one run. Then a span can
            // lose its end, and its text becomes live. A zero-width space keeps them apart.
            if text.ends_with('`') && piece.starts_with('`') {
                text.push_str("&#8203;");
            }
            text.push_str(&piece);
        }
    }
    text
}

fn is_block(kind: &str) -> bool {
    matches!(
        kind,
        "paragraph"
            | "heading"
            | "blockquote"
            | "panel"
            | "expand"
            | "codeBlock"
            | "rule"
            | "table"
            | "tableRow"
            | "tableCell"
            | "tableHeader"
            | "bulletList"
            | "orderedList"
            | "taskList"
            | "decisionList"
            | "listItem"
            | "taskItem"
            | "decisionItem"
            | "mediaSingle"
            | "mediaGroup"
    )
}

fn heading(node: &Value, depth: usize, state: &mut State) -> String {
    let level = node
        .get("attrs")
        .and_then(|attrs| attrs.get("level"))
        .and_then(Value::as_u64)
        .unwrap_or(1)
        .clamp(1, 6);
    // A hard break cannot live on one line: it becomes a space.
    let text = inline_children(node, depth, state).replace("\\\n", " ");
    let text = text.trim_start_matches([' ', '\t']);
    format!("{} {text}", "#".repeat(level as usize))
}

/// A bullet or ordered list. `order` saturates instead of overflowing, and
/// clamps to nine digits: CommonMark allows at most nine in a list number,
/// and a wider one would read as a paragraph.
fn list(node: &Value, ordered: bool, depth: usize, state: &mut State) -> Option<String> {
    let items = node.get("content").and_then(Value::as_array)?;
    let mut next = if ordered {
        order(node).min(999_999_999)
    } else {
        0
    };
    let mut markers = Vec::with_capacity(items.len());
    for _ in items {
        if ordered {
            markers.push(format!("{next}. "));
            next = next.saturating_add(1).min(999_999_999);
        } else {
            markers.push("- ".to_string());
        }
    }
    render_items(items, &markers, depth, state)
}

/// A marker or none, the item's blocks with their kinds, and whether the marker stands alone.
type TaskEntry = (Option<String>, Vec<(String, String)>, bool);

/// A task list. `DONE` renders checked; anything else renders unchecked.
/// Empty tasks keep their bare marker. A list nested directly inside the
/// task list (ADF allows it) joins the previous item as a nested block
/// instead of taking an item marker of its own. Continuation lines indent
/// by the `- ` marker's width: six (the whole `- [ ] `) would read as
/// indented code.
fn task_list(node: &Value, depth: usize, state: &mut State) -> Option<String> {
    let kids = node.get("content").and_then(Value::as_array)?;
    // (marker or none, the item's blocks with their kinds, marker alone)
    let mut entries: Vec<TaskEntry> = Vec::new();
    for kid in kids {
        if kind(kid) == "taskItem" {
            let marker = if kid
                .get("attrs")
                .and_then(|attrs| attrs.get("state"))
                .and_then(Value::as_str)
                .is_some_and(|s| s.eq_ignore_ascii_case("done"))
            {
                "- [x] ".to_string()
            } else {
                "- [ ] ".to_string()
            };
            let blocks = child_blocks_kinded(kid, depth, state);
            // A fence or table after the marker on one line would turn
            // live, so the marker then takes its own paragraph.
            let separate = blocks
                .first()
                .is_some_and(|(kind, _)| is_block(kind) && kind != "paragraph");
            entries.push((Some(marker), blocks, separate));
        } else if let Some(text) = block(kid, depth, state) {
            match entries.last_mut() {
                Some((Some(_), blocks, _)) => blocks.push((kind(kid).to_owned(), text)),
                _ => entries.push((None, vec![(kind(kid).to_owned(), text)], false)),
            }
        }
    }
    const PAD: &str = "  ";
    let mut out = Vec::new();
    for (marker, blocks, separate) in entries {
        let Some(marker) = marker else {
            out.extend(blocks.into_iter().map(|(_, text)| text));
            continue;
        };
        if blocks.is_empty() {
            out.push(marker.trim_end().to_string());
        } else if separate {
            let mut parts = vec![marker.trim_end().to_string()];
            for (_, text) in &blocks {
                parts.push(prefix_lines(text, PAD, PAD));
            }
            out.push(parts.join("\n"));
        } else {
            let texts: Vec<String> = blocks.into_iter().map(|(_, text)| text).collect();
            out.push(render_entry(&marker, PAD, &texts));
        }
    }
    if out.is_empty() {
        None
    } else {
        Some(out.join("\n"))
    }
}

/// A decision list. Decisions carry no state, so they render as bullets.
fn decision_list(node: &Value, depth: usize, state: &mut State) -> Option<String> {
    let items = node.get("content").and_then(Value::as_array)?;
    let markers = items.iter().map(|_| "- ".to_string()).collect::<Vec<_>>();
    render_items(items, &markers, depth, state)
}

fn render_items(
    items: &[Value],
    markers: &[String],
    depth: usize,
    state: &mut State,
) -> Option<String> {
    let mut blocks = Vec::new();
    for (item, marker) in items.iter().zip(markers.iter()) {
        let item_blocks = child_blocks(item, depth, state);
        if item_blocks.is_empty() {
            continue;
        }
        // Each marker's own width: it lines nested blocks up under it,
        // however wide the number is.
        let pad = " ".repeat(marker.len());
        blocks.push(render_entry(marker, &pad, &item_blocks));
    }
    if blocks.is_empty() {
        None
    } else {
        Some(blocks.join("\n"))
    }
}

/// One item's blocks with its marker on the first line and `pad` on the
/// rest.
fn render_entry(marker: &str, pad: &str, blocks: &[String]) -> String {
    blocks
        .iter()
        .enumerate()
        .map(|(index, text)| prefix_lines(text, if index == 0 { marker } else { pad }, pad))
        .collect::<Vec<_>>()
        .join("\n")
}

fn order(node: &Value) -> u64 {
    let order = &node["attrs"]["order"];
    order
        .as_u64()
        .or_else(|| order.as_str().and_then(|text| text.parse().ok()))
        .unwrap_or(1)
}

fn prefix_lines(text: &str, first: &str, pad: &str) -> String {
    text.lines()
        .enumerate()
        .map(|(index, line)| {
            if line.is_empty() {
                String::new()
            } else {
                let prefix = if index == 0 { first } else { pad };
                format!("{prefix}{line}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// A blockquote, with an optional `[type]` tag on its first line.
fn quote_blocks(blocks: &[String], tag: Option<&str>) -> Option<String> {
    if blocks.is_empty() {
        return None;
    }
    let mut lines = Vec::new();
    for (index, line) in blocks.join("\n\n").lines().enumerate() {
        if line.is_empty() {
            lines.push(">".to_string());
        } else if index == 0 {
            if let Some(tag) = tag {
                lines.push(format!("> {tag} {line}"));
            } else {
                lines.push(format!("> {line}"));
            }
        } else {
            lines.push(format!("> {line}"));
        }
    }
    Some(lines.join("\n"))
}

/// A panel: a quote that names its type as text. The type shares the first
/// paragraph's line, unless the content starts with another block: a fence,
/// list, table, heading or quote after text on its first line would turn
/// live again, so the type then takes its own paragraph.
fn panel(node: &Value, depth: usize, state: &mut State) -> Option<String> {
    let tag = node
        .get("attrs")
        .and_then(|attrs| attrs.get("panelType"))
        .and_then(Value::as_str)
        .filter(|panel_type| !panel_type.is_empty())
        .map(|panel_type| escape_text(&format!("[{panel_type}]")));
    let kids = child_blocks_kinded(node, depth, state);
    if kids.is_empty() {
        return None;
    }
    let separate = is_block(&kids[0].0) && kids[0].0 != "paragraph";
    let mut texts: Vec<String> = kids.into_iter().map(|(_, text)| text).collect();
    if separate {
        if let Some(tag) = tag {
            texts.insert(0, tag);
        }
        quote_blocks(&texts, None)
    } else {
        quote_blocks(&texts, tag.as_deref())
    }
}

/// An expand: its title as bold text, then its children as normal blocks.
fn expand(node: &Value, depth: usize, state: &mut State) -> Option<String> {
    let mut blocks = Vec::new();
    if let Some(title) = node
        .get("attrs")
        .and_then(|attrs| attrs.get("title"))
        .and_then(Value::as_str)
        .filter(|title| !title.is_empty())
    {
        blocks.push(format!("**{}**", escape_text(title)));
    }
    blocks.extend(child_blocks(node, depth, state));
    joined(blocks)
}

fn table(node: &Value, depth: usize, state: &mut State) -> Option<String> {
    let rows: Vec<Vec<String>> = node
        .get("content")
        .and_then(Value::as_array)?
        .iter()
        .filter(|row| kind(row) == "tableRow")
        .map(|row| {
            row.get("content")
                .and_then(Value::as_array)
                .map(|cells| {
                    cells
                        .iter()
                        .map(|cell| cell_text(cell, depth, state))
                        .collect()
                })
                .unwrap_or_default()
        })
        .filter(|cells: &Vec<String>| !cells.is_empty())
        .collect();
    let width = rows.iter().map(Vec::len).max()?;
    let line = |cells: &[String]| {
        let padded = (0..width)
            .map(|index| cells.get(index).cloned().unwrap_or_default())
            .collect::<Vec<_>>();
        format!("| {} |", padded.join(" | "))
    };
    let mut lines = vec![line(&rows[0]), line(&vec!["---".to_string(); width])];
    lines.extend(rows[1..].iter().map(|row| line(row)));
    Some(lines.join("\n"))
}

/// A table cell as one line: paragraphs joined with spaces. A hard break
/// becomes a space the same way. No raw pipe gets here (see `marked_text`).
fn cell_text(cell: &Value, depth: usize, state: &mut State) -> String {
    let outer = std::mem::replace(&mut state.in_cell, true);
    let text = inline_children(cell, depth, state);
    state.in_cell = outer;
    text.lines()
        .map(|line| line.trim().trim_end_matches('\\').trim_end())
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn mention(node: &Value) -> String {
    if let Some(text) = attr_text(node) {
        return escape_text(text);
    }
    node.get("attrs")
        .and_then(|attrs| attrs.get("id"))
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        // The `@` is encoded too: it shows the same text, and a literal one
        // could join an address across nodes.
        .map_or_else(String::new, |id| format!("&#64;{}", escape_text(id)))
}

/// A link card: the address as both label and target when it is safe, else
/// the address as plain text. Never an image.
fn card(node: &Value, state: &mut State) -> String {
    let url = node
        .get("attrs")
        .and_then(|attrs| attrs.get("url"))
        .and_then(Value::as_str)
        .filter(|url| !url.is_empty())
        .or_else(|| {
            node.get("attrs")
                .and_then(|attrs| attrs.get("data"))
                .and_then(|data| data.get("url"))
                .and_then(Value::as_str)
                .filter(|url| !url.is_empty())
        });
    match url {
        None => String::new(),
        Some(href) => match safe_url(href) {
            Some(safe) => format!("[{}]({safe})", escape_text(href.trim())),
            None => {
                state.unsupported = true;
                escape_text(href.trim())
            }
        },
    }
}

fn short_name(node: &Value) -> Option<&str> {
    node.get("attrs")
        .and_then(|attrs| attrs.get("shortName"))
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
}

/// An unknown node: any readable text inside it, plus the marker.
fn fallback_block(node: &Value, depth: usize, state: &mut State) -> Option<String> {
    state.unsupported = true;
    if let Some(kids) = node.get("content").and_then(Value::as_array) {
        if kids.iter().any(|kid| is_block(kind(kid))) {
            let mut blocks = child_blocks(node, depth, state);
            blocks.push(UNSUPPORTED.to_string());
            return Some(blocks.join("\n\n"));
        }
        return Some(with_marker(&inline_children(node, depth, state)));
    }
    Some(with_marker(&escape_text(scalar_text(node))))
}

fn with_marker(inner: &str) -> String {
    let inner = inner.trim();
    if inner.is_empty() {
        UNSUPPORTED.to_string()
    } else {
        format!("{inner} {UNSUPPORTED}")
    }
}

fn non_empty(text: &str) -> Option<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn joined(blocks: Vec<String>) -> Option<String> {
    let text = finish(blocks);
    if text.is_empty() { None } else { Some(text) }
}

fn finish(blocks: Vec<String>) -> String {
    let text = blocks
        .into_iter()
        .filter(|block| !block.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n\n");
    text.trim_end().to_string()
}
