//! Tests for adf: ADF JSON to markdown.
//!
//! Adapted from ghit's reference tests. The `md` helper now reads the
//! `.text` of the struct the story asks for; cases whose result a new rule
//! changes are noted below. No test has been run.

use super::*;
use serde_json::json;

fn md(doc: serde_json::Value) -> String {
    adf_to_markdown(&doc).text
}

fn render(doc: serde_json::Value) -> AdfMarkdown {
    adf_to_markdown(&doc)
}

fn para(nodes: serde_json::Value) -> serde_json::Value {
    json!({"type": "paragraph", "content": nodes})
}

fn text(value: &str) -> serde_json::Value {
    json!({"type": "text", "text": value})
}

fn item(nodes: serde_json::Value) -> serde_json::Value {
    json!({"type": "listItem", "content": nodes})
}

fn task_item(state: &str, label: &str) -> serde_json::Value {
    json!({"type": "taskItem", "attrs": {"state": state}, "content": [para(json!([text(label)]))]})
}

fn marked(value: &str, mark: serde_json::Value) -> serde_json::Value {
    json!({"type": "text", "text": value, "marks": [mark]})
}

#[test]
fn realistic_description_renders_full_markdown() {
    let doc = json!({
        "type": "doc",
        "version": 1,
        "content": [
            {"type": "heading", "attrs": {"level": 2}, "content": [text("Release checklist")]},
            {"type": "paragraph", "content": [
                text("Ping "),
                {"type": "mention", "attrs": {"id": "557058:abc", "text": "@Dana"}},
                text(" on "),
                marked("slash", json!({"type": "strong"})),
                text(" and read the "),
                marked(
                    "runbook",
                    json!({"type": "link", "attrs": {"href": "https://example.com/runbook"}}),
                ),
                text(".")
            ]},
            {"type": "bulletList", "content": [
                item(json!([para(json!([text("Bump the version")]))])),
                item(json!([
                    para(json!([text("Tag the release")])),
                    {"type": "bulletList", "content": [
                        item(json!([para(json!([text("signed tag")]))]))
                    ]}
                ]))
            ]},
            {"type": "codeBlock", "attrs": {"language": "bash"},
             "content": [text("git tag -s v1\n")]},
            {"type": "table", "content": [
                {"type": "tableRow", "content": [
                    {"type": "tableHeader", "content": [para(json!([text("Item")]))]},
                    {"type": "tableHeader", "content": [para(json!([text("State")]))]}
                ]},
                {"type": "tableRow", "content": [
                    {"type": "tableCell", "content": [para(json!([text("docs | site")]))]},
                    {"type": "tableCell", "content": [para(json!([text("done")]))]}
                ]}
            ]}
        ]
    });
    let expected = concat!(
        "## Release checklist\n",
        "\n",
        "Ping &#64;Dana on **slash** and read the [runbook](https://example.com/runbook)&#46;\n",
        "\n",
        "- Bump the version\n",
        "- Tag the release\n",
        "  - signed tag\n",
        "\n",
        "```bash\n",
        "git tag -s v1\n",
        "```\n",
        "\n",
        "| Item | State |\n",
        "| --- | --- |\n",
        "| docs &#124; site | done |",
    );
    assert_eq!(md(doc), expected);
}

#[test]
fn headings_carry_their_level_and_clamp_to_six() {
    let heading = |level: serde_json::Value| json!({"type": "heading", "attrs": {"level": level}, "content": [text("T")]});
    assert_eq!(md(heading(json!(1))), "# T");
    assert_eq!(md(heading(json!(4))), "#### T");
    assert_eq!(md(heading(json!(9))), "###### T");
    assert_eq!(
        md(json!({"type": "heading", "content": [text("T")]})),
        "# T",
        "missing level falls back to 1"
    );
}

#[test]
fn ordered_lists_count_from_their_order_attr() {
    let doc = json!({
        "type": "orderedList",
        "attrs": {"order": 3},
        "content": [
            item(json!([para(json!([text("third")]))])),
            item(json!([para(json!([text("fourth")]))]))
        ]
    });
    assert_eq!(md(doc), "3. third\n4. fourth");
}

#[test]
fn nested_lists_indent_under_their_parent_marker() {
    let doc = json!({
        "type": "orderedList",
        "attrs": {"order": 9},
        "content": [
            item(json!([
                para(json!([text("nine")])),
                {"type": "orderedList", "attrs": {"order": 1}, "content": [
                    item(json!([para(json!([text("one")]))]))
                ]}
            ])),
            item(json!([para(json!([text("ten")]))]))
        ]
    });
    assert_eq!(md(doc), "9. nine\n   1. one\n10. ten");
}

#[test]
fn code_block_fences_with_its_language() {
    let doc = json!({
        "type": "codeBlock",
        "attrs": {"language": "rust"},
        "content": [text("fn main() {}\n")]
    });
    assert_eq!(md(doc), "```rust\nfn main() {}\n```");
    let bare = json!({"type": "codeBlock", "content": [text("plain\n\n")]});
    assert_eq!(md(bare), "```\nplain\n```");
}

// Changed: panels now name their type as text, so `info` is visible and the
// quote does not look like a plain one.
#[test]
fn quotes_and_panels_render_as_blockquotes() {
    let quoted = json!({
        "type": "blockquote",
        "content": [para(json!([text("quoted")]))]
    });
    assert_eq!(md(quoted), "> quoted");
    let panel = json!({
        "type": "panel",
        "attrs": {"panelType": "info"},
        "content": [para(json!([text("note")]))]
    });
    assert_eq!(md(panel), "> &#91;info&#93; note");
}

#[test]
fn rule_becomes_a_horizontal_rule() {
    assert_eq!(md(json!({"type": "rule"})), "---");
}

#[test]
fn table_escapes_pipes_and_pads_short_rows() {
    let doc = json!({
        "type": "table",
        "content": [
            {"type": "tableRow", "content": [
                {"type": "tableHeader", "content": [para(json!([text("Key | value")]))]},
                {"type": "tableHeader", "content": [para(json!([text("Note")]))]}
            ]},
            {"type": "tableRow", "content": [
                {"type": "tableCell", "content": [
                    para(json!([text("a | b")])),
                    para(json!([text("continued")]))
                ]}
            ]}
        ]
    });
    assert_eq!(
        md(doc),
        "| Key &#124; value | Note |\n| --- | --- |\n| a &#124; b continued |  |"
    );
}

#[test]
fn inline_marks_wrap_text() {
    let doc = para(json!([
        marked("bold", json!({"type": "strong"})),
        text(" "),
        marked("italic", json!({"type": "em"})),
        text(" "),
        marked("code", json!({"type": "code"})),
        text(" "),
        marked("gone", json!({"type": "strike"})),
        text(" "),
        marked(
            "site",
            json!({"type": "link", "attrs": {"href": "https://x.test"}})
        ),
        text(" plain")
    ]));
    assert_eq!(
        md(doc),
        "**bold** _italic_ `code` ~~gone~~ [site](https://x.test) plain"
    );
}

#[test]
fn unrendered_marks_keep_their_text() {
    let doc = para(json!([
        marked("under", json!({"type": "underline"})),
        text(" "),
        marked(
            "colored",
            json!({"type": "textColor", "attrs": {"color": "#fff"}})
        ),
        text(" "),
        marked("super", json!({"type": "subsup", "attrs": {"type": "sup"}}))
    ]));
    assert_eq!(md(doc), "under colored super");
}

#[test]
fn mentions_statuses_and_emojis_render_their_text() {
    let doc = para(json!([
        {"type": "mention", "attrs": {"id": "acc-1"}},
        text(" "),
        {"type": "status", "attrs": {"text": "In progress"}},
        text(" "),
        {"type": "emoji", "attrs": {"shortName": ":rocket:", "text": "🚀"}},
        text(" "),
        {"type": "emoji", "attrs": {"shortName": ":rocket:"}}
    ]));
    assert_eq!(md(doc), "&#64;acc&#45;1 In progress 🚀 &#58;rocket&#58;");
}

// Changed: an invalid date is unsupported, so it shows the marker and raises
// the flag instead of silently dropping the paragraph.
#[test]
fn dates_render_as_iso_days() {
    let doc = para(json!([{"type": "date", "attrs": {"timestamp": 1735689600000_i64}}]));
    assert_eq!(md(doc), "2025-01-01");
    let bogus = para(json!([{"type": "date", "attrs": {"timestamp": "soon"}}]));
    let out = render(bogus);
    assert_eq!(out.text, "[Content not supported]");
    assert!(out.unsupported);
}

// Changed: card labels are entity-encoded like any untrusted text (the `:`
// and `.` inside a label cannot stay literal), and media shows the longer marker.
#[test]
fn cards_become_links_and_media_becomes_a_placeholder() {
    let card = para(json!([
        {"type": "inlineCard", "attrs": {"url": "https://jira.example/browse/ABC-1"}}
    ]));
    assert_eq!(
        md(card),
        "[https&#58;//jira&#46;example/browse/ABC&#45;1](https://jira.example/browse/ABC-1)"
    );
    let block_card = json!({"type": "blockCard", "attrs": {"data": {"url": "https://x.test"}}});
    assert_eq!(md(block_card), "[https&#58;//x&#46;test](https://x.test)");
    let media = json!({
        "type": "mediaSingle",
        "attrs": {"layout": "center"},
        "content": [{"type": "media", "attrs": {"id": "asset-1"}}]
    });
    assert_eq!(md(media), "[Attachment: not shown in proji]");
    assert_eq!(
        md(para(json!([{"type": "mediaInline", "attrs": {}}]))),
        "[Attachment: not shown in proji]"
    );
}

#[test]
fn hard_break_starts_a_new_line() {
    let doc = para(json!([text("one"), {"type": "hardBreak"}, text("two")]));
    assert_eq!(md(doc), "one\\\ntwo");
}

// Changed: unknown nodes keep their readable text but also show the marker,
// and raise the flag.
#[test]
fn unknown_nodes_degrade_to_their_text() {
    let doc = json!({
        "type": "doc",
        "content": [
            {"type": "mystery", "content": [text("kept")]},
            {"type": "mystery", "content": [para(json!([text("block")]))]},
            {"type": "mystery", "text": "scalar"}
        ]
    });
    assert_eq!(
        md(doc.clone()),
        "kept [Content not supported]\n\nblock\n\n[Content not supported]\n\nscalar [Content not supported]"
    );
    assert!(render(doc).unsupported);
    let inline_unknown = para(json!([{"type": "mystery", "content": [text("x")]}]));
    assert_eq!(md(inline_unknown), "x [Content not supported]");
}

#[test]
fn blocks_are_separated_by_one_blank_line() {
    let doc = json!({
        "type": "doc",
        "content": [
            para(json!([text("a")])),
            para(json!([])),
            para(json!([text("b")]))
        ]
    });
    assert_eq!(md(doc), "a\n\nb");
    assert_eq!(md(json!("bare string")), "bare string");
}

#[test]
fn malformed_input_never_panics() {
    let inputs = vec![
        json!(null),
        json!(42),
        json!([1, 2, {"type": "doc"}]),
        json!({"type": "doc", "content": "not an array"}),
        json!({"type": "doc", "content": [null, 1, "text", {"type": 7}]}),
        para(json!([{"type": "text", "text": 9}])),
        json!({"type": "heading", "attrs": {"level": "deep"}, "content": []}),
        json!({"type": "bulletList", "content": [{"type": "listItem"}]}),
        json!({"type": "table", "content": [{"type": "tableRow", "content": "x"}]}),
        json!({"type": "table", "content": []}),
        json!({"type": "mention", "attrs": {"id": 5, "text": null}}),
        json!({"type": "date", "attrs": {"timestamp": "soon"}}),
        json!({"type": "text", "text": "x", "marks": [{"type": "link", "attrs": {"href": 3}}]}),
        json!({"type": "codeBlock", "attrs": {"language": 3}, "content": [null]}),
        json!({"type": "unknown"}),
    ];
    for input in inputs {
        let out = adf_to_markdown(&input);
        for line in out.text.lines() {
            assert_eq!(
                line,
                line.trim_end(),
                "trailing whitespace for {input}: {:?}",
                out.text
            );
        }
        assert_eq!(
            out.text,
            out.text.trim_end(),
            "trailing blank line for {input}: {:?}",
            out.text
        );
    }
    assert_eq!(
        md(json!({"type": "doc", "content": [null, 1, "text"]})),
        "text"
    );
    assert_eq!(
        md(json!({"type": "heading", "attrs": {"level": "deep"}, "content": []})),
        "#"
    );
}

#[test]
fn clean_documents_leave_the_flag_down() {
    let out = render(json!({
        "type": "doc",
        "content": [para(json!([text("hi")]))]
    }));
    assert_eq!(out.text, "hi");
    assert!(!out.unsupported);
}

#[test]
fn left_out_content_raises_the_flag() {
    let out = render(json!({
        "type": "doc",
        "content": [
            para(json!([{"type": "media", "attrs": {}}])),
            para(json!([{"type": "date", "attrs": {"timestamp": "soon"}}])),
            {"type": "mystery", "content": [text("kept")]}
        ]
    }));
    assert!(out.unsupported);
    assert!(out.text.contains("[Attachment: not shown in proji]"));
    assert!(out.text.contains("[Content not supported]"));
}

#[test]
fn untrusted_text_cannot_become_structure() {
    let out = md(para(json!([text(
        "**bold** [x](y) `c` _e_ ~s~ $m$ <t> a|b #h C:\\win well-known"
    )])));
    assert_eq!(
        out,
        "&#42;&#42;bold&#42;&#42; &#91;x&#93;&#40;y&#41; &#96;c&#96; &#95;e&#95; &#126;s&#126; &#36;m&#36; &#60;t&#62; a&#124;b &#35;h C&#58;&#92;win well&#45;known"
    );
}

#[test]
fn line_starts_cannot_become_blocks() {
    assert_eq!(md(para(json!([text("# head")]))), "&#35; head");
    assert_eq!(md(para(json!([text("> quote")]))), "&#62; quote");
    assert_eq!(md(para(json!([text("- item")]))), "&#45; item");
    assert_eq!(md(para(json!([text("+ item")]))), "&#43; item");
    assert_eq!(md(para(json!([text("= title")]))), "&#61; title");
    assert_eq!(md(para(json!([text("1. one")]))), "1&#46; one");
    assert_eq!(md(para(json!([text("12) twelve")]))), "12&#41; twelve");
    assert_eq!(md(para(json!([text("a#b")]))), "a&#35;b");
    assert_eq!(md(para(json!([text("1.5")]))), "1&#46;5");
}

#[test]
fn indented_text_does_not_become_a_code_block() {
    assert_eq!(md(para(json!([text("    indented")]))), "indented");
}

#[test]
fn bare_addresses_do_not_become_links() {
    let out = md(para(json!([text(
        "see https://evil.test/x and www.evil.test and me@evil.test"
    )])));
    assert!(!out.contains("https://evil"), "{out}");
    assert!(!out.contains("www.evil"), "{out}");
    assert!(!out.contains("me@evil"), "{out}");
    assert!(out.contains("https&#58;//evil&#46;test/x"), "{out}");
    assert!(out.contains("www&#46;evil&#46;test"), "{out}");
    assert!(out.contains("me&#64;evil&#46;test"), "{out}");
    // A mention on its own is encoded like any other text.
    assert_eq!(md(para(json!([text("@Dana")]))), "&#64;Dana");
}

#[test]
fn rejected_addresses_show_as_plain_text() {
    for href in [
        "javascript:alert(1)",
        "file:///etc/passwd",
        "data:text/plain,hi",
        "/relative/path",
        "notaurl",
        "https://",
        "https://exa mple.com",
    ] {
        let doc = para(json!([marked(
            "click",
            json!({"type": "link", "attrs": {"href": href}})
        )]));
        if href == "https://exa mple.com" {
            // Spaces are encoded, so this one stays a link.
            assert_eq!(md(doc), "[click](https://exa%20mple.com)", "{href}");
            continue;
        }
        let out = render(doc);
        assert_eq!(out.text, "click", "{href}");
        assert!(!out.text.contains("]("), "{href}");
        assert!(out.unsupported, "{href}");
    }
    // An empty address is not a link and leaves nothing out.
    let out = render(para(json!([marked(
        "click",
        json!({"type": "link", "attrs": {"href": ""}})
    )])));
    assert_eq!(out.text, "click");
    assert!(!out.unsupported);
    // A bad address keeps the other marks but drops the link.
    let bad_link = json!([{
        "type": "text",
        "text": "b",
        "marks": [
            {"type": "strong"},
            {"type": "link", "attrs": {"href": "javascript:x"}}
        ]
    }]);
    let out = render(para(bad_link));
    assert_eq!(out.text, "**b**");
    assert!(out.unsupported);
}

#[test]
fn link_addresses_cannot_end_early() {
    let doc = para(json!([marked(
        "go",
        json!({"type": "link", "attrs": {"href": "https://x.test/a)b c\"d"}})
    )]));
    assert_eq!(md(doc), "[go](https://x.test/a%29b%20c%22d)");
}

#[test]
fn empty_link_labels_show_the_address() {
    let doc = para(json!([marked(
        "",
        json!({"type": "link", "attrs": {"href": "https://x.test/a b"}})
    )]));
    assert_eq!(
        md(doc),
        "[https&#58;//x&#46;test/a b](https://x.test/a%20b)"
    );
}

#[test]
fn link_labels_cannot_break_out() {
    let doc = para(json!([marked(
        "a]b[c",
        json!({"type": "link", "attrs": {"href": "https://x.test"}})
    )]));
    assert_eq!(md(doc), "[a&#93;b&#91;c](https://x.test)");
}

#[test]
fn image_syntax_in_text_stays_text() {
    let out = md(para(json!([text("![alt](https://x.test/i.png)")])));
    assert!(!out.contains("!["), "{out}");
    assert_eq!(
        out,
        "&#33;&#91;alt&#93;&#40;https&#58;//x&#46;test/i&#46;png&#41;"
    );
}

#[test]
fn code_marks_keep_their_text_exactly() {
    let code = |value: &str| md(para(json!([marked(value, json!({"type": "code"}))])));
    assert_eq!(code("a`b"), "``a`b``");
    assert_eq!(code("a``b"), "```a``b```");
    assert_eq!(code("`x"), "`` `x ``");
    assert_eq!(code(" b "), "`  b  `");
    assert_eq!(code(""), "`  `");
    // Other marks wrap the exact span.
    let both = para(json!([{
        "type": "text",
        "text": "a*b",
        "marks": [{"type": "code"}, {"type": "strong"}]
    }]));
    assert_eq!(md(both), "**`a*b`**");
}

#[test]
fn code_blocks_grow_their_fence_and_drop_bad_languages() {
    let fenced = json!({
        "type": "codeBlock",
        "attrs": {"language": "rust"},
        "content": [text("a```b\n")]
    });
    assert_eq!(md(fenced), "````rust\na```b\n````");
    let spaced = json!({
        "type": "codeBlock",
        "attrs": {"language": "a b"},
        "content": [text("x\n")]
    });
    assert_eq!(md(spaced), "```\nx\n```");
    let ticked = json!({
        "type": "codeBlock",
        "attrs": {"language": "a`b"},
        "content": [text("x\n")]
    });
    assert_eq!(md(ticked), "```\nx\n```");
    // Leading blank lines are content too.
    let leading = json!({"type": "codeBlock", "content": [text("\n\nx\n")]});
    assert_eq!(md(leading), "```\n\n\nx\n```");
}

#[test]
fn task_and_decision_lists_render() {
    let doc = json!({
        "type": "taskList",
        "content": [
            task_item("DONE", "a"),
            task_item("TODO", "b"),
            {"type": "taskItem", "content": [para(json!([text("c")]))]}
        ]
    });
    assert_eq!(md(doc), "- [x] a\n- [ ] b\n- [ ] c");
    let decisions = json!({
        "type": "decisionList",
        "content": [
            {"type": "decisionItem", "content": [para(json!([text("d")]))]}
        ]
    });
    assert_eq!(md(decisions), "- d");
}

#[test]
fn expands_show_their_title_and_panels_their_type() {
    let expand = json!({
        "type": "expand",
        "attrs": {"title": "More"},
        "content": [para(json!([text("body")]))]
    });
    assert_eq!(md(expand), "**More**\n\nbody");
    let typed = json!({
        "type": "panel",
        "attrs": {"panelType": "warning]"},
        "content": [para(json!([text("careful")]))]
    });
    assert_eq!(md(typed), "> &#91;warning&#93;&#93; careful");
    let plain = json!({
        "type": "panel",
        "content": [para(json!([text("note")]))]
    });
    assert_eq!(md(plain), "> note");
}

#[test]
fn dates_cover_the_epoch_and_reject_garbage() {
    let epoch = para(json!([{"type": "date", "attrs": {"timestamp": 0}}]));
    assert_eq!(md(epoch), "1970-01-01");
    let before = para(json!([{"type": "date", "attrs": {"timestamp": "-86400000"}}]));
    assert_eq!(md(before), "1969-12-31");
    let string_stamp = para(json!([{"type": "date", "attrs": {"timestamp": "1735689600000"}}]));
    assert_eq!(md(string_stamp), "2025-01-01");
    let missing = render(para(json!([{"type": "date", "attrs": {}}])));
    assert_eq!(missing.text, "[Content not supported]");
    assert!(missing.unsupported);
    let far = render(para(
        json!([{"type": "date", "attrs": {"timestamp": 253402300800000_i64}}]),
    ));
    assert_eq!(far.text, "[Content not supported]");
    assert!(far.unsupported);
}

#[test]
fn unknown_inline_nodes_keep_text_and_flag() {
    let inner = json!({
        "type": "mystery",
        "content": [para(json!([text("p")])), text("q")]
    });
    let out = render(para(json!([inner])));
    assert_eq!(out.text, "p q [Content not supported]");
    assert!(out.unsupported);
    let blocks = json!({
        "type": "mystery",
        "content": [para(json!([text("a")])), para(json!([text("b")]))]
    });
    assert_eq!(md(blocks), "a\n\nb\n\n[Content not supported]");
}

#[test]
fn deep_documents_stop_at_the_limit() {
    let mut node = json!({"type": "text", "text": "deep"});
    for _ in 0..200 {
        node = json!({"type": "blockquote", "content": [node]});
    }
    let out = render(node);
    assert!(out.unsupported);
    assert!(out.text.contains("[Content not supported]"));
    assert!(out.text.len() < 10_000);
}

#[test]
// Changed: list numbers clamp to nine digits (CommonMark's limit), so a
// huge order saturates at 999999999 instead of overflowing the marker.
fn order_counts_saturate_and_mentions_tolerate_garbage() {
    let doc = json!({
        "type": "orderedList",
        "attrs": {"order": 18446744073709551615_u64},
        "content": [
            item(json!([para(json!([text("a")]))])),
            item(json!([para(json!([text("b")]))]))
        ]
    });
    assert_eq!(md(doc), "999999999. a\n999999999. b");
    let out = render(para(json!([{"type": "mention", "attrs": {}}])));
    assert_eq!(out.text, "");
    assert!(!out.unsupported);
}

#[test]
fn math_and_tex_syntax_stay_text() {
    assert_eq!(
        md(para(json!([text("$x$ and \\(y\\)")]))),
        "&#36;x&#36; and &#92;&#40;y&#92;&#41;"
    );
}

#[test]
fn status_and_emoji_text_is_escaped() {
    let doc = para(json!([
        {"type": "status", "attrs": {"text": "a|b"}},
        text(" "),
        {"type": "emoji", "attrs": {"shortName": ":x:", "text": "[x]"}}
    ]));
    assert_eq!(md(doc), "a&#124;b &#91;x&#93;");
}

#[test]
fn bad_card_addresses_show_as_plain_text() {
    let doc = para(json!([
        {"type": "inlineCard", "attrs": {"url": "javascript:x"}}
    ]));
    let out = render(doc);
    assert_eq!(out.text, "javascript&#58;x");
    assert!(out.unsupported);
}

#[test]
fn empty_and_scalar_inputs_stay_empty_without_the_flag() {
    assert_eq!(md(json!(null)), "");
    assert!(!render(json!(null)).unsupported);
    assert_eq!(md(json!(42)), "");
    assert_eq!(md(json!({"type": "doc"})), "");
    assert_eq!(md(json!({"type": "doc", "content": []})), "");
}
