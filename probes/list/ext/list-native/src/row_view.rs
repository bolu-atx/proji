//! Recycled Rust row drawing. All item reads are bindings; no per-row state is stored.
use crate::{model::Row, rust_list::Controller};
use nsh_core::element::ImageSrc;
use nsh_core::prelude::*;
fn color(name: &str) -> AdaptiveColor {
    tokens().color(name).expect("probe theme token")
}
fn small(value: impl IntoReactive<SharedString>) -> nsh_core::element::Text {
    text(value)
        .text_xs()
        .text_color(move || color("muted-foreground"))
        .tabular_nums()
}
pub(crate) fn row(c: Controller, at: Position) -> impl IntoElement {
    let id = computed(move || {
        c.state.with(|s| {
            s.rows
                .get(at.index())
                .map(|r| s.model.id(r))
                .unwrap_or_default()
        })
    });
    let current = computed(move || c.state.with(|s| s.rows.get(at.index()).cloned()));
    let selected = move || {
        c.state.with(|s| {
            s.rows
                .get(at.index())
                .is_some_and(|r| s.selected.as_ref() == Some(&s.model.id(r)))
        })
    };
    let shown = move || {
        c.state.with(|s| {
            s.rows
                .get(at.index())
                .is_some_and(|r| s.parent(&s.model.id(r)))
        })
    };
    let opened = move || {
        c.state.with(|s| {
            s.rows
                .get(at.index())
                .is_some_and(|r| s.is_open(&s.model.id(r)))
        })
    };
    let header = move || matches!(current.get(), Some(Row::Header(..)));
    let tree = move || c.state.with(|s| s.layout == "tree");
    view()
        .test_id("rust-row")
        .flex_row()
        .items_center()
        .px_4()
        .gap_2()
        .h(move || px(if header() { 32.0 } else { 36.0 }))
        .bg(move || {
            color(if selected() {
                "accent"
            } else if header() {
                "muted"
            } else {
                "background"
            })
        })
        .hover(|s| {
            s.bg(move || {
                if selected() {
                    color("accent")
                } else if header() {
                    color("muted")
                } else {
                    color("accent").opacity(0.5)
                }
            })
        })
        .app_class(move || header().then(|| SharedString::from("border-b border-border")))
        .role(AccessibilityRole::TreeItem)
        .label(move || {
            c.state.with(|s| match s.rows.get(at.index()) {
                Some(Row::Issue(i)) => format!(
                    "{} {}",
                    s.model.nodes[*i].issue.key, s.model.nodes[*i].issue.title
                ),
                Some(Row::Header(name, count)) => format!("{name}, {count} issues"),
                None => String::new(),
            })
        })
        .accessibility_level(move || {
            c.state.with(|s| match s.rows.get(at.index()) {
                Some(Row::Issue(i)) if s.layout == "tree" => s.model.nodes[*i].depth + 1,
                _ => 1,
            })
        })
        .accessibility_state(move || AccessibilityState {
            selected: selected(),
            expanded: shown().then(opened),
            ..Default::default()
        })
        .on_press(move || c.act("select", &id.get_untracked()))
        .child(when(
            move || !header(),
            move || {
                view().w(move || {
                    px(c.state.with(|s| match s.rows.get(at.index()) {
                        Some(Row::Issue(i)) if s.layout == "tree" => {
                            s.model.nodes[*i].depth.min(4) as f32 * 20.0
                        }
                        _ => 0.0,
                    }))
                })
            },
        ))
        .child(
            view()
                .test_id("rust-arrow")
                .h(px(20.0))
                .w(move || px(if tree() || header() { 20.0 } else { 0.0 }))
                .items_center()
                .justify_center()
                .role(move || {
                    if shown() {
                        AccessibilityRole::Button
                    } else {
                        AccessibilityRole::None
                    }
                })
                .optional_label(move || {
                    shown().then(|| SharedString::from(if opened() { "Close" } else { "Open" }))
                })
                .on_press(move || {
                    if shown() {
                        c.act("toggle", &id.get_untracked());
                    }
                })
                .child(when(shown, move || {
                    image(ImageSrc::svg_markup(include_str!(
                        "../../../src/icons/chevron.svg"
                    )))
                    .w(px(14.0))
                    .h(px(14.0))
                    .tint_color(move || color("muted-foreground"))
                    .rotate(move || {
                        radians(if opened() {
                            std::f32::consts::FRAC_PI_2
                        } else {
                            0.0
                        })
                    })
                })),
        )
        .child(when(
            move || !header(),
            move || {
                image(move || {
                    c.state.with(|s| {
                        let category = match s.rows.get(at.index()) {
                            Some(Row::Issue(i)) => s.model.nodes[*i].issue.status_category.name(),
                            _ => "todo",
                        };
                        ImageSrc::svg_markup(match category {
                            "done" => include_str!("../../../src/icons/status-done.svg"),
                            "progress" => include_str!("../../../src/icons/status-progress.svg"),
                            _ => include_str!("../../../src/icons/status-todo.svg"),
                        })
                    })
                })
                .w(px(14.0))
                .h(px(14.0))
                .tint_color(move || {
                    c.state.with(|s| {
                        color(match s.rows.get(at.index()) {
                            Some(Row::Issue(i)) => {
                                match s.model.nodes[*i].issue.status_category.name() {
                                    "done" => "status-done",
                                    "progress" => "status-progress",
                                    _ => "status-todo",
                                }
                            }
                            _ => "status-todo",
                        })
                    })
                })
            },
        ))
        .child(when(
            move || !header(),
            move || {
                small(move || {
                    c.state.with(|s| match s.rows.get(at.index()) {
                        Some(Row::Issue(i)) => s.model.nodes[*i].issue.key.clone().into(),
                        _ => SharedString::default(),
                    })
                })
                .w(px(80.0))
                .flex_shrink_0()
            },
        ))
        .child(when(header, move || {
            text(move || {
                c.state.with(|s| match s.rows.get(at.index()) {
                    Some(Row::Header(name, _)) => name.clone(),
                    _ => String::new(),
                })
            })
            .app_class("text-sm font-medium text-foreground")
        }))
        .child(when(
            move || !header(),
            move || {
                text(move || {
                    c.state.with(|s| match s.rows.get(at.index()) {
                        Some(Row::Issue(i)) => s.model.nodes[*i].issue.title.clone(),
                        _ => String::new(),
                    })
                })
                .flex_1()
                .truncate()
                .text_sm()
                .text_color(move || color("foreground"))
            },
        ))
        .child(when(
            move || {
                header()
                    || c.state.with(|s| match s.rows.get(at.index()) {
                        Some(Row::Issue(i)) => {
                            if s.layout == "tree" {
                                !s.model.nodes[*i].children.is_empty()
                            } else {
                                s.model.nodes[*i].parent.is_some()
                            }
                        }
                        _ => false,
                    })
            },
            move || {
                small(move || {
                    c.state.with(|s| match s.rows.get(at.index()) {
                        Some(Row::Header(_, count)) => count.to_string().into(),
                        Some(Row::Issue(i)) => {
                            let n = &s.model.nodes[*i];
                            if s.layout == "tree" && !n.children.is_empty() {
                                format!("{}/{}", n.done, n.children.len()).into()
                            } else if s.layout == "status" {
                                n.parent
                                    .map(|p| s.model.nodes[p].issue.key.clone())
                                    .unwrap_or_default()
                                    .into()
                            } else {
                                SharedString::default()
                            }
                        }
                        None => SharedString::default(),
                    })
                })
            },
        ))
}
