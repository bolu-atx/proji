//! Rust-owned list component and its small command/event boundary.
use crate::{list_state::State, model::Row, row_view};
use nsh_core::prelude::*;

/// The Rust list's toolbar snapshot. It contains no issue array or expansion set.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct Snapshot {
    /// Selected issue or group ID.
    pub selected_id: Option<String>,
    /// Selected key, or group ID.
    pub selected_key: String,
    /// Selected row, starting at one.
    pub row_number: u32,
    /// Visible model row count, including offscreen rows.
    pub row_count: u32,
    /// Total issue count.
    pub issue_count: u32,
    /// Rust-owned layout.
    pub layout: String,
    /// Rust-owned sibling order.
    pub order: String,
}
/// Events emitted by the Rust list.
#[derive(Clone, PartialEq, Event)]
pub enum RustListEvent {
    /// Read-only toolbar state after a command or a mouse action.
    Change(Snapshot),
}
#[derive(Clone, Copy)]
pub(crate) struct Controller {
    pub state: Signal<State>,
    pub list: ElementRef,
    pub viewport: Signal<f32>,
    pub structure: Signal<u32>,
    pub ticket: Signal<u32>,
    pub cx: Scope<RustListEvent>,
}
impl Controller {
    pub fn act(self, command: &str, arg: &str) {
        let before = self.state.with_untracked(|s| s.revision);
        let selected = self.state.with_untracked(|s| s.selected.clone());
        self.state.update(|s| s.command(command, arg));
        let changed = self.state.with_untracked(|s| s.revision != before);
        if !changed
            && matches!(command, "move" | "select" | "toggle" | "left" | "right")
            && self.state.with_untracked(|s| s.selected == selected)
        {
            return;
        }
        if changed {
            self.structure.update(|r| *r += 1);
        }
        self.publish();
        self.reveal();
    }
    fn publish(self) {
        let snapshot = self.state.with_untracked(|s| Snapshot {
            selected_id: s.selected.clone(),
            selected_key: s
                .selected
                .as_ref()
                .and_then(|id| s.model.by_id.get(id))
                .map_or_else(
                    || s.selected.clone().unwrap_or_else(|| "none".into()),
                    |i| s.model.nodes[*i].issue.key.clone(),
                ),
            row_number: s.position().map_or(0, |i| i as u32 + 1),
            row_count: s.rows.len() as u32,
            issue_count: s.model.nodes.len() as u32,
            layout: s.layout.clone(),
            order: s.order.clone(),
        });
        self.cx.emit(RustListEvent::Change(snapshot));
    }
    fn reveal(self) {
        self.ticket.update(|t| *t += 1);
        let ticket = self.ticket.get_untracked();
        let Some(index) = self.state.with_untracked(State::position) else {
            return;
        };
        spawn(async move {
            let Some(at) = self.list.measure_scroll_position().await else {
                return;
            };
            // Before the first layout, `initial_scroll_index` shows the selected row.
            if self.ticket.get_untracked() != ticket || self.viewport.get_untracked() == 0.0 {
                return;
            }
            let (top, height, stuck) = self.state.with_untracked(|s| {
                let height = |r: &Row| {
                    if matches!(r, Row::Header(..)) {
                        32.0
                    } else {
                        36.0
                    }
                };
                let top = if index < at.index as usize {
                    -1.0
                } else {
                    s.rows
                        .iter()
                        .skip(at.index as usize)
                        .take(index - at.index as usize)
                        .map(height)
                        .sum::<f32>()
                        - at.offset.0
                };
                (
                    top,
                    height(&s.rows[index]),
                    if s.layout == "status" && matches!(s.rows[index], Row::Issue(_)) {
                        32.0
                    } else {
                        0.0
                    },
                )
            });
            if top < stuck {
                self.list
                    .scroll_to_index(index as u32, percentage(0.0), px(stuck), false);
            } else if top + height > self.viewport.get_untracked() {
                self.list
                    .scroll_to_index(index as u32, percentage(1.0), px(0.0), false);
            }
        });
    }
}
/// Commands to a Rust list. Calls are queued by NSH and run inside a commit.
pub struct RustListApi {
    controller: Controller,
}
#[methods]
impl RustListApi {
    /// Sends one command; Rust alone changes its state.
    pub fn command(&self, command: String, argument: String) {
        self.controller.act(&command, &argument);
    }
    /// Scrolls without changing selection.
    pub fn scroll(&self, offset: f32) {
        self.controller.list.scroll_to_offset(px(offset), false);
    }
}
/// Scalar settings for the probe's named datasets.
#[derive(Clone, PartialEq, Props)]
pub struct RustListProps {
    /// A named fake dataset: full, tiny, empty or error. Never an issue array.
    #[prop(default = "full".to_owned())]
    pub dataset: Prop<String>,
}
/// A virtualized issue tree or status list, with all data and view state owned in Rust.
#[component(methods = RustListApi)]
pub fn RustList(props: RustListProps, cx: Scope<RustListEvent>) -> impl IntoElement {
    let dataset = props.dataset.get_untracked();
    let state = signal_with(State::new(&dataset), SignalEquals::Never);
    let controller = Controller {
        state,
        list: element_ref(),
        viewport: signal(0.0),
        structure: signal(0),
        ticket: signal(0),
        cx,
    };
    cx.methods(RustListApi { controller });
    controller.publish();
    // NSH 0.7.2's sticky indices are static. Recreate the list only when those indices
    // change, keeping selection as initial position; movement never recreates it.
    let headers = computed(move || {
        controller.structure.get();
        state.with_untracked(|s| {
            s.rows
                .iter()
                .enumerate()
                .filter_map(|(i, r)| matches!(r, Row::Header(..)).then_some(i))
                .collect::<Vec<_>>()
        })
    });
    dynamic(move || {
        let headers = headers.get();
        virtual_list(
            move || {
                controller.structure.get();
                state.with_untracked(|s| s.rows.len())
            },
            move |at| row_view::row(controller, at),
        )
        .keys(move || {
            controller.structure.get();
            state.with_untracked(|s| s.rows.iter().map(|r| s.model.id(r)).collect::<Vec<_>>())
        })
        .sticky_header_indices(headers)
        .estimated_item_size(px(36.0))
        .empty(
            view()
                .test_id(if dataset == "error" { "error" } else { "empty" })
                .h(move || px(controller.viewport.get()))
                .items_center()
                .justify_center()
                .gap_3()
                .child(
                    text(if dataset == "error" {
                        "Could not load the issues: probe error dataset"
                    } else {
                        "No issues to show."
                    })
                    .app_class("text-sm text-foreground"),
                )
                .child(
                    view()
                        .test_id(if dataset == "error" {
                            "error-action"
                        } else {
                            "empty-action"
                        })
                        .role(AccessibilityRole::Button)
                        .app_class("h-7 justify-center rounded-md border border-input px-3")
                        .on_press(move || controller.act("reload", ""))
                        .child(
                            text(if dataset == "error" {
                                "Try again"
                            } else {
                                "Load fake issues"
                            })
                            .app_class("text-xs font-medium text-foreground"),
                        ),
                ),
        )
        .initial_scroll_index(state.with_untracked(|s| s.position().unwrap_or(0)))
        .test_id("list")
        .role(AccessibilityRole::Tree)
        .label("Issues")
        .flex_1()
        .element_ref(&controller.list)
        .on_layout(move |bounds: &Bounds<Points>| controller.viewport.set(bounds.size.height.0))
    })
}
