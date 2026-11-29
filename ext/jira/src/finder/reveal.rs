//! The words about what "show it in the tree" changed (story 6.1). TSX decides what to change and
//! says it as plain facts. Rust writes the sentence, so that no wording is in TSX.

use nsh_core::prelude::*;

/// What opening a found issue changed. Every field is a plain fact.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct RevealChange {
    /// The issue key.
    pub key: String,
    /// The name of the view that now shows it, if the view changed (`All Issues`).
    pub went_to: Option<String>,
    /// True if the layout went from the status list to the tree.
    pub tree_layout: bool,
    /// How many closed parents were opened. They stay open only for this view and its filters.
    pub parents_opened: u32,
    /// True if the filters of the view were cleared.
    pub filters_cleared: bool,
}

/// The sentence, or `None` when nothing changed.
pub fn text(change: &RevealChange) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    if let Some(view) = &change.went_to {
        parts.push(format!("Went to {view}."));
    }
    if change.tree_layout {
        parts.push("Switched to the tree layout.".to_owned());
    }
    if change.filters_cleared {
        parts.push("Cleared the filters of this view.".to_owned());
    }
    match change.parents_opened {
        0 => {}
        1 => parts.push("Opened 1 closed parent.".to_owned()),
        n => parts.push(format!("Opened {n} closed parents.")),
    }
    if parts.is_empty() {
        None
    } else {
        Some(format!("Showing {}. {}", change.key, parts.join(" ")))
    }
}

/// The sentence for an issue that no list can show: only the details pane has it.
pub fn pane_only_text(key: &str) -> String {
    format!("{key} is not in any list. Showing it in the details pane only.")
}

/// Words for the find window.
#[module]
pub struct Find;

#[module]
impl Find {
    /// What changed when a found issue was shown in the tree, or `None` when nothing changed.
    pub fn reveal_text(change: RevealChange) -> Option<String> {
        text(&change)
    }

    /// The sentence for an issue that only the details pane can show.
    pub fn pane_only_text(key: String) -> String {
        pane_only_text(&key)
    }
}
