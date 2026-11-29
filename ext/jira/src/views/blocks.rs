//! The blocked, blocking and unknown markers of the rows (story 4.5), and the counts for a closed
//! parent. Every rule is in `blockers.rs`: this file only reads the saved links, asks the index and
//! turns the answer into the markers that a row and a filter share. The row and the filter both
//! read the same [`Block`], so they cannot disagree.
//!
//! - A done issue has no blocked and no unknown marker, even with open blockers (its details can
//!   still list them). `blockers.rs` already gives a done issue no unfinished blocks.
//! - Blocked: at least one blocker is open (the marker counts the open ones). Unknown: no open
//!   blocker but at least one of unknown state. Blocking: the issue blocks unfinished work.
//! - The index is built once for each read, from the saved issues (normal and context, which win)
//!   and the link targets. An end that is in neither is unknown. A link whose ends are not in the
//!   view still counts: the view only decides which rows show.

use std::collections::HashSet;

use nsh_core::prelude::*;

use crate::blockers::{
    BelowCounts, BlockedState, BlockerIndex, EndState, IssueInput, IssueReport, LinkInput,
    end_state_of,
};
use crate::views::load::Node;

/// One marker of a row: the short text that shows and the words of its tooltip and of the
/// accessible name. Rust writes both.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct Marker {
    /// What shows next to the icon: a count, or nothing for "unknown".
    pub label: String,
    /// The tooltip, and the words that a screen reader says. No final full stop.
    pub tip: String,
}

/// What the filters need to know about one issue. It comes from the markers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Flags {
    /// The row shows the blocked marker.
    pub blocked: bool,
    /// The row shows the blocking marker.
    pub blocking: bool,
    /// The row shows the unknown marker.
    pub unknown: bool,
}

/// The markers of one issue.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Block {
    /// At least one blocker is open (the issue is not done).
    pub blocked: Option<Marker>,
    /// No blocker is open, but one is unknown (the issue is not done).
    pub unknown: Option<Marker>,
    /// The issue blocks unfinished work.
    pub blocking: Option<Marker>,
}

/// An issue with no marker. A read of a view that has no links uses it for every row.
pub static CLEAR: Block = Block {
    blocked: None,
    unknown: None,
    blocking: None,
};

impl Block {
    /// The markers for one issue, from the report of the index. `own` is the issue's own state.
    pub fn of(report: &IssueReport, own: EndState) -> Block {
        let mut block = Block::default();
        if own != EndState::Done {
            match report.state {
                BlockedState::Blocked => {
                    block.blocked = Some(Marker {
                        label: report.open.len().to_string(),
                        tip: format!("{}. {}", report.open_count_text(), report.blocked_by_text()),
                    });
                }
                BlockedState::Unknown => {
                    block.unknown = Some(Marker {
                        label: String::new(),
                        tip: report.unknown_text().trim_end_matches('.').to_owned(),
                    });
                }
                BlockedState::Clear => {}
            }
        }
        if !report.blocks_open.is_empty() {
            block.blocking = Some(Marker {
                label: report.blocks_open.len().to_string(),
                tip: report.blocks_text(),
            });
        }
        block
    }

    /// The flags for the filters.
    pub fn flags(&self) -> Flags {
        Flags {
            blocked: self.blocked.is_some(),
            blocking: self.blocking.is_some(),
            unknown: self.unknown.is_some(),
        }
    }

    /// The state that counts for a closed parent above this issue.
    pub fn state(&self) -> BlockedState {
        if self.blocked.is_some() {
            BlockedState::Blocked
        } else if self.unknown.is_some() {
            BlockedState::Unknown
        } else {
            BlockedState::Clear
        }
    }

    /// The words that a screen reader says after the issue's other words. Empty with no marker.
    pub fn name_text(&self) -> String {
        [&self.blocked, &self.unknown, &self.blocking]
            .into_iter()
            .flatten()
            .map(|marker| format!(" {}.", marker.tip))
            .collect()
    }
}

/// The markers of every node, in the order of `nodes`. `links` are the links that are blockers
/// (the caller keeps only those, with `blockers::is_blocker_type`). `targets` are what the link
/// targets know. A saved issue wins over a target: nodes go first, and the index keeps the first
/// entry of an ID.
pub fn compute(nodes: &[Node], links: &[LinkInput], targets: Vec<IssueInput>) -> Vec<Block> {
    if links.is_empty() {
        return vec![Block::default(); nodes.len()];
    }
    let mut known: Vec<IssueInput> = Vec::with_capacity(nodes.len() + targets.len());
    known.extend(nodes.iter().map(|node| IssueInput {
        id: node.id.clone(),
        key: Some(node.key.clone()),
        status_category: node.status_category.clone(),
        start: None,
        due: None,
    }));
    let saved: HashSet<&str> = nodes.iter().map(|node| node.id.as_str()).collect();
    known.extend(
        targets
            .into_iter()
            .filter(|t| !saved.contains(t.id.as_str())),
    );
    let index = BlockerIndex::build(&known, links);
    nodes
        .iter()
        .map(|node| {
            index
                .report(&node.id)
                .map_or_else(Block::default, |report| {
                    Block::of(&report, end_state_of(node.status_category.as_deref()))
                })
        })
        .collect()
}

/// The marker of a closed parent: how many issues below it are blocked or unknown. `None` when
/// none are.
pub fn below_marker(counts: BelowCounts) -> Option<Marker> {
    let tip = counts.text();
    (!tip.is_empty()).then(|| Marker {
        label: format!("{} below", counts.blocked_below + counts.unknown_below),
        tip,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn issue(id: &str, key: &str, category: Option<&str>) -> IssueInput {
        IssueInput {
            id: id.to_owned(),
            key: Some(key.to_owned()),
            status_category: category.map(str::to_owned),
            start: None,
            due: None,
        }
    }

    fn blocks(source: &str, target: &str) -> LinkInput {
        LinkInput {
            id: format!("{source}>{target}"),
            type_name: "Blocks".to_owned(),
            source: source.to_owned(),
            target: target.to_owned(),
        }
    }

    fn block_of(index: &BlockerIndex, id: &str, own: Option<&str>) -> Block {
        Block::of(&index.report(id).unwrap(), end_state_of(own))
    }

    #[test]
    fn a_done_issue_has_no_blocked_or_unknown_marker_but_an_open_one_has() {
        let index = BlockerIndex::build(
            &[
                issue("1", "APP-1", Some("new")),
                issue("2", "APP-2", Some("new")),
                issue("3", "APP-3", Some("done")),
            ],
            &[blocks("1", "2"), blocks("1", "3"), blocks("9", "2")],
        );
        let open = block_of(&index, "2", Some("new"));
        assert_eq!(open.blocked.as_ref().unwrap().label, "1");
        assert!(open.unknown.is_none(), "blocked wins over unknown");
        assert!(open.flags().blocked);
        let done = block_of(&index, "3", Some("done"));
        assert_eq!(done, Block::default());
        let one = block_of(&index, "1", Some("new"));
        assert_eq!(one.blocking.as_ref().unwrap().tip, "Blocks APP-2");
        assert_eq!(one.state(), BlockedState::Clear);
    }

    #[test]
    fn unknown_has_its_own_marker_and_never_reads_as_clear() {
        let index = BlockerIndex::build(&[issue("2", "APP-2", Some("new"))], &[blocks("9", "2")]);
        let block = block_of(&index, "2", Some("new"));
        assert!(block.blocked.is_none());
        assert_eq!(block.unknown.as_ref().unwrap().label, "");
        assert_eq!(block.state(), BlockedState::Unknown);
        assert!(block.name_text().contains("It is not known whether"));
    }

    #[test]
    fn the_closed_parent_marker_names_the_counts_and_is_absent_for_zero() {
        assert_eq!(below_marker(BelowCounts::default()), None);
        let marker = below_marker(BelowCounts {
            blocked_below: 2,
            unknown_below: 1,
        })
        .unwrap();
        assert_eq!(marker.label, "3 below");
        assert_eq!(
            marker.tip,
            "2 issues below are blocked, 1 issue below is unknown"
        );
    }
}
