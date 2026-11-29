//! Which epic each saved issue is in (story 5.2). Pure: plain nodes in, indexes out.
//!
//! An epic is an issue whose type has hierarchy level 1 (`type_level`, never the name "Epic"). An issue
//! is in an epic when the epic is the issue itself or any saved parent above it, at any depth. The walk
//! follows the same parent links as the tree (`views/tree.rs`): a parent that Jira says is not available,
//! and a parent that is not saved, end the chain.
//!
//! What the chain says:
//!
//! | Chain | Result |
//! | --- | --- |
//! | reaches a root (no parent) | the epics found, maybe none: `Some(list)` |
//! | ends at a parent that is not available or not saved | the epics found so far. With none found, unknown (`None`): the issue is not known to have no epic |
//! | loops | the epics found before the loop. With none found, unknown |
//! | passes an issue whose type level is not saved (`Levels` mode) | that issue could be an epic. With no epic found on the chain, unknown. Epics found still match |
//!
//! **A missing level.** In `Levels` mode an issue with `type_level` `None` (Jira sent none) is not a known epic and
//! not a known non-epic. It is never a choice. For the issue itself and for every issue below it, "No epic" needs a
//! known level on the whole chain: the issue's own missing level counts too, because the issue could be an epic.
//!
//! **No level saved.** If no issue of the view has a level, nothing can be an epic. The index then uses
//! the top-level parents instead (`Mode::TopLevel`): a root of the tree that has saved children AND no parent
//! at all. An issue whose parent is not available or not saved is not a known top-level parent: it is not a
//! choice, and its chain is unknown, not "No epic". A root that is alone (no parent, no children) is "no epic".
//!
//! Linear in the issues times the depth of the tree. The walk is iterative.

use crate::views::load::Loaded;

/// What an "epic" is for this view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Issues of a type with hierarchy level 1.
    Levels,
    /// No issue of the view has a level: the top-level parents stand in for epics.
    TopLevel,
}

/// The epics of every node.
#[derive(Debug, Clone)]
pub struct EpicIndex {
    /// What an epic is.
    pub mode: Mode,
    /// For each node (by the position in `Loaded::nodes`): the nodes of its epics, outermost last, or
    /// `None` if it is not known whether it has one.
    pub epics: Vec<Option<Vec<usize>>>,
    /// True for a node that is an epic (or a top-level parent in `Mode::TopLevel`).
    pub is_epic: Vec<bool>,
}

/// The words for what the filter lists, so that every text says the same thing.
pub fn kind_title(mode: Mode) -> &'static str {
    match mode {
        Mode::Levels => "Epic",
        Mode::TopLevel => "Top-level parent",
    }
}

/// A sentence for the case that the epic type is not available, or `None` when it is.
pub fn note(mode: Mode) -> Option<&'static str> {
    match mode {
        Mode::Levels => None,
        Mode::TopLevel => Some(
            "No issue type level is saved yet, so top-level parents are listed instead of epics.",
        ),
    }
}

/// What an epic is in this view: `Levels` if any issue of the view has a level. One pass, no tree.
pub fn mode_of(loaded: &Loaded, in_view: &[bool]) -> Mode {
    if loaded
        .nodes
        .iter()
        .zip(in_view)
        .any(|(node, &yes)| yes && node.type_level.is_some())
    {
        Mode::Levels
    } else {
        Mode::TopLevel
    }
}

/// Makes the index. `in_view` says which issues the view holds: only they decide the mode.
pub fn index(loaded: &Loaded, in_view: &[bool]) -> EpicIndex {
    let nodes = &loaded.nodes;
    let by_id: std::collections::HashMap<&str, usize> = nodes
        .iter()
        .enumerate()
        .map(|(at, node)| (node.id.as_str(), at))
        .collect();
    let link: Vec<Option<usize>> = nodes
        .iter()
        .map(|node| {
            if node.parent_unavailable {
                None
            } else {
                node.parent_id
                    .as_deref()
                    .and_then(|parent| by_id.get(parent).copied())
            }
        })
        .collect();
    let mode = mode_of(loaded, in_view);
    let mut has_children = vec![false; nodes.len()];
    for parent in link.iter().flatten() {
        has_children[*parent] = true;
    }
    let is_epic: Vec<bool> = (0..nodes.len())
        .map(|at| match mode {
            Mode::Levels => nodes[at].type_level == Some(1),
            Mode::TopLevel => {
                link[at].is_none() && nodes[at].parent_id.is_none() && has_children[at]
            }
        })
        .collect();

    // `done[at]` holds the answer of a node once it is worked out.
    let mut done: Vec<Option<(Vec<usize>, bool)>> = vec![None; nodes.len()];
    let mut on_path = vec![false; nodes.len()];
    for start in 0..nodes.len() {
        if done[start].is_some() {
            continue;
        }
        let mut path = Vec::new();
        let mut current = start;
        let base: (Vec<usize>, bool) = loop {
            if let Some(answer) = &done[current] {
                break answer.clone();
            }
            if on_path[current] {
                break (Vec::new(), false); // a loop: nothing is known above it
            }
            on_path[current] = true;
            path.push(current);
            match link[current] {
                Some(parent) => current = parent,
                None => {
                    // The chain ends at a parent that is not available or not saved: nothing is known above it.
                    let broken = nodes[current].parent_id.is_some();
                    break (Vec::new(), !broken);
                }
            }
        };
        // From the top of the chain down: each node keeps what is above it, and adds itself.
        let mut answer = base;
        for &node in path.iter().rev() {
            if is_epic[node] {
                answer.0.insert(0, node);
            }
            // A level that is not saved could be an epic: with none found, nothing is known.
            if mode == Mode::Levels && nodes[node].type_level.is_none() {
                answer.1 = false;
            }
            on_path[node] = false;
            done[node] = Some(answer.clone());
        }
    }
    EpicIndex {
        mode,
        epics: done
            .into_iter()
            .map(|answer| {
                let (list, known) = answer.unwrap_or_default();
                (known || !list.is_empty()).then_some(list)
            })
            .collect(),
        is_epic,
    }
}
