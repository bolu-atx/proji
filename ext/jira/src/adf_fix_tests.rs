//! Tests for the review fixes: entity escaping, code spans and blocks,
//! task and panel layout, marks, hard breaks and list numbers.
//!
//! Each test pins output the old backslash escaping could not make, so it
//! fails on the old code. None of these tests have been run.

use super::*;
use serde_json::json;

fn md(doc: serde_json::Value) -> String {
    adf_to_markdown(&doc).text
}

fn para(nodes: serde_json::Value) -> serde_json::Value {
    json!({"type": "paragraph", "content": nodes})
}

fn text(value: &str) -> serde_json::Value {
    json!({"type": "text", "text": value})
}

fn marked(value: &str, mark: serde_json::Value) -> serde_json::Value {
    json!({"type": "text", "text": value, "marks": [mark]})
}

fn code_mark() -> serde_json::Value {
    json!({"type": "code"})
}

fn task_item(state: &str, label: &str) -> serde_json::Value {
    json!({"type": "taskItem", "attrs": {"state": state}, "content": [para(json!([text(label)]))]})
}

fn hard_break() -> serde_json::Value {
    json!({"type": "hardBreak"})
}

/// Every ASCII punctuation character `escape_text` encodes.
const RISKY: &str = "&\\`*_~[]()<>|$#-+=.:@!;^{}";

/// The output with every decimal character reference removed.
fn strip_refs(out: &str) -> String {
    let mut result = String::new();
    let mut rest = out;
    while let Some(start) = rest.find("&#") {
        result.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        let end = &after[digits..];
        if digits > 0 && end.starts_with(';') {
            rest = &end[1..];
        } else {
            result.push_str("&#");
            rest = after;
        }
    }
    result.push_str(rest);
    result
}

/// The output with every decimal character reference decoded.
fn decode_refs(out: &str) -> String {
    let mut result = String::new();
    let mut rest = out;
    while let Some(start) = rest.find("&#") {
        result.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        let end = &after[digits..];
        if digits > 0 && end.starts_with(';') {
            let n: u32 = after[..digits].parse().expect("digits");
            result.push(char::from_u32(n).expect("scalar"));
            rest = &end[1..];
        } else {
            result.push_str("&#");
            rest = after;
        }
    }
    result.push_str(rest);
    result
}

#[test]
fn adjacent_text_nodes_cannot_join_constructs() {
    let joined = |a: &str, b: &str| md(para(json!([text(a), text(b)])));
    assert_eq!(joined("http", "://x.test"), "http&#58;//x&#46;test");
    assert_eq!(joined("www", ".x.test"), "www&#46;x&#46;test");
    assert_eq!(joined("a", "@x.test"), "a&#64;x&#46;test");
    assert_eq!(joined("1", ". x"), "1&#46; x");
    assert_eq!(joined("\\", "[x+y\\]"), "&#92;&#91;x&#43;y&#92;&#93;");
    assert_eq!(joined("", "\\("), "&#92;&#40;");
}

#[test]
fn bracket_text_cannot_become_math() {
    // The old `\[x\]` starts a line with `\[`, which the latex rewrite
    // reads as a display formula. References carry no such meaning.
    assert_eq!(md(para(json!([text("[x]")]))), "&#91;x&#93;");
    assert_eq!(
        md(para(json!([text("\\[x+y\\]")]))),
        "&#92;&#91;x&#43;y&#92;&#93;"
    );
}

#[test]
fn tricky_strings_stay_text_whole_and_split() {
    let tricky = [
        "http://x.test",
        "https://x.test/a",
        "www.x.test",
        "a@x.test",
        "@Dana",
        "1. x",
        "12) x",
        "1.5",
        "# h",
        "> q",
        "- i",
        "+ i",
        "= t",
        "---",
        "***",
        "[a](b)",
        "![a](b)",
        "[!NOTE]",
        "[^1]",
        "[ref]: /url",
        "*e*",
        "**b**",
        "_e_",
        "~~s~~",
        "`c`",
        "$x$",
        "\\(x\\)",
        "\\[x\\]",
        "<t>",
        "a|b",
        "C:\\p",
        "a#b",
        "foo_bar",
        "a=b",
        "a+b",
        "a.b",
        "a:b",
        "a;b",
        "{x}",
        "a^b",
    ];
    for s in tricky {
        for i in 0..=s.len() {
            if !s.is_char_boundary(i) {
                continue;
            }
            let (a, b) = s.split_at(i);
            let out = md(para(json!([text(a), text(b)])));
            let stripped = strip_refs(&out);
            for c in stripped.chars() {
                assert!(
                    !RISKY.contains(c),
                    "raw {c:?} from {s:?} split at {i}: {out:?}"
                );
            }
            assert_eq!(decode_refs(&out), s, "split at {i} of {s:?}");
        }
    }
}

#[test]
fn ampersand_text_comes_back_exactly() {
    assert_eq!(md(para(json!([text("&lt;")]))), "&#38;lt&#59;");
    assert_eq!(md(para(json!([text("&#91;")]))), "&#38;&#35;91&#59;");
}

#[test]
fn code_spans_lose_line_breaks() {
    let code = |value: &str| md(para(json!([marked(value, code_mark())])));
    assert_eq!(code("x\n# Title"), "`x # Title`");
    assert_eq!(code("a\r\nb"), "`a b`");
    assert_eq!(code("a\rb"), "`a b`");
}

#[test]
fn code_span_pipes_do_not_split_table_cells() {
    let doc = json!({
        "type": "table",
        "content": [
            {"type": "tableRow", "content": [
                {"type": "tableCell", "content": [
                    para(json!([marked("a|b", code_mark())]))
                ]}
            ]}
        ]
    });
    assert_eq!(md(doc), "| a&#124;b |\n| --- |");
}

#[test]
fn code_blocks_normalize_line_endings() {
    let doc = json!({
        "type": "codeBlock",
        "content": [text("a\r\nb\rc\n")]
    });
    assert_eq!(md(doc), "```\na\nb\nc\n```");
}

#[test]
fn panel_type_leaves_fence_on_its_own_line() {
    let panel = json!({
        "type": "panel",
        "attrs": {"panelType": "info"},
        "content": [{"type": "codeBlock", "content": [text("x\n")]}]
    });
    assert_eq!(md(panel), "> &#91;info&#93;\n>\n> ```\n> x\n> ```");
}

#[test]
fn task_marker_leaves_fence_on_its_own_line() {
    let doc = json!({
        "type": "taskList",
        "content": [
            {"type": "taskItem", "attrs": {"state": "TODO"}, "content": [
                {"type": "codeBlock", "content": [text("x\n")]}
            ]}
        ]
    });
    assert_eq!(md(doc), "- [ ]\n  ```\n  x\n  ```");
}

#[test]
fn task_continuations_use_marker_width() {
    let doc = json!({
        "type": "taskList",
        "content": [
            {"type": "taskItem", "attrs": {"state": "TODO"}, "content": [
                para(json!([text("a")])),
                para(json!([text("b")]))
            ]}
        ]
    });
    assert_eq!(md(doc), "- [ ] a\n  b");
}

#[test]
fn nested_task_list_has_no_marker_of_its_own() {
    let doc = json!({
        "type": "taskList",
        "content": [
            task_item("TODO", "a"),
            {"type": "taskList", "content": [task_item("DONE", "b")]}
        ]
    });
    assert_eq!(md(doc), "- [ ] a\n  - [x] b");
}

#[test]
fn empty_tasks_stay() {
    let doc = json!({
        "type": "taskList",
        "content": [task_item("DONE", "a"), task_item("TODO", "")]
    });
    assert_eq!(md(doc), "- [x] a\n- [ ]");
}

#[test]
fn wide_ordered_markers_clamp_and_line_up() {
    let doc = json!({
        "type": "orderedList",
        "attrs": {"order": 999_999_999},
        "content": [
            json!({"type": "listItem", "content": [
                para(json!([text("a")])),
                {"type": "bulletList", "content": [
                    json!({"type": "listItem", "content": [para(json!([text("n")]))]})
                ]}
            ]}),
            json!({"type": "listItem", "content": [para(json!([text("b")]))]})
        ]
    });
    let pad = " ".repeat("999999999. ".len());
    assert_eq!(md(doc), format!("999999999. a\n{pad}- n\n999999999. b"));
}

#[test]
fn marks_move_spaces_outside() {
    let doc = para(json!([
        text("x"),
        marked(" b ", json!({"type": "strong"})),
        text("y")
    ]));
    assert_eq!(md(doc), "x **b** y");
    let doc = para(json!([
        text("x"),
        marked(" y", json!({"type": "em"})),
        text("z")
    ]));
    assert_eq!(md(doc), "x _y_ z");
    let doc = para(json!([
        text("x"),
        marked("y ", json!({"type": "strike"})),
        text("z")
    ]));
    assert_eq!(md(doc), "x~~y~~ z");
    let doc = para(json!([
        text("x"),
        marked("   ", json!({"type": "strong"})),
        text("y")
    ]));
    assert_eq!(md(doc), "x   y");
    assert_eq!(md(para(json!([marked("", json!({"type": "strong"}))]))), "");
}

#[test]
fn hard_break_at_block_end_leaves_no_backslash() {
    let doc = para(json!([text("one"), hard_break()]));
    assert_eq!(md(doc), "one");
    // Before a following block the break stays: it has a next line.
    let doc = json!({
        "type": "doc",
        "content": [
            para(json!([text("one"), hard_break()])),
            para(json!([text("two")]))
        ]
    });
    assert_eq!(md(doc), "one\\\n\ntwo");
    let heading = json!({
        "type": "heading",
        "attrs": {"level": 1},
        "content": [text("T"), hard_break(), text("U")]
    });
    assert_eq!(md(heading), "# T U");
    let doc = json!({
        "type": "table",
        "content": [
            {"type": "tableRow", "content": [
                {"type": "tableCell", "content": [
                    para(json!([text("a"), hard_break(), text("b")]))
                ]}
            ]}
        ]
    });
    assert_eq!(md(doc), "| a b |\n| --- |");
}

#[test]
fn panel_types_and_titles_use_entity_escaping() {
    let panel = json!({
        "type": "panel",
        "attrs": {"panelType": "a]b(c"},
        "content": [para(json!([text("note")]))]
    });
    assert_eq!(md(panel), "> &#91;a&#93;b&#40;c&#93; note");
    let expand = json!({
        "type": "expand",
        "attrs": {"title": "a|b"},
        "content": [para(json!([text("body")]))]
    });
    assert_eq!(md(expand), "**a&#124;b**\n\nbody");
}

#[test]
fn a_backslash_before_a_pipe_in_cell_code_cannot_end_the_cell() {
    let doc = json!({
        "type": "table",
        "content": [{"type": "tableRow", "content": [{"type": "tableCell", "content": [
            para(json!([marked("\\|[x](http://evil.test)", code_mark())]))
        ]}]}]
    });
    let out = md(doc);
    assert!(!out.contains("[x]") && !out.contains("\\|"), "{out}");
}

#[test]
fn code_spans_side_by_side_never_join_their_fences() {
    let doc = para(json!([
        marked("[x](http://evil.test)", code_mark()),
        marked("``", code_mark())
    ]));
    assert_eq!(
        md(doc),
        "`[x](http://evil.test)`&#8203;``` `` ```",
        "the fences stay apart, so the first span keeps its end"
    );
}

#[test]
fn an_ampersand_in_an_address_cannot_start_a_reference() {
    let link = json!({"type": "link", "attrs": {"href": "https://x.test/?a=1&copy;=2"}});
    assert_eq!(
        md(para(json!([marked("go", link)]))),
        "[go](https://x.test/?a=1&amp;copy;=2)"
    );
}

#[test]
fn a_task_or_decision_item_with_text_and_no_paragraph_is_one_line() {
    let kids = json!([
        text("Fix "),
        marked("this", json!({"type": "strong"})),
        text(" now")
    ]);
    let tasks = json!({"type": "taskList", "content": [
        {"type": "taskItem", "attrs": {"state": "TODO"}, "content": kids.clone()}
    ]});
    assert_eq!(md(tasks), "- [ ] Fix **this** now");
    let decisions = json!({"type": "decisionList", "content": [
        {"type": "decisionItem", "content": kids}
    ]});
    assert_eq!(md(decisions), "- Fix **this** now");
}
