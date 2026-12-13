//! The pull request marker of a row, a card and a map node (story 6.11). Rust decides the state to
//! color, the count to show and the words; TSX only draws the glyph.

use nsh_core::prelude::*;

use crate::pull_summary::{Overall, PullField, words};

/// What the marker's color says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum PullTone {
    /// Jira's overall state is open.
    Open,
    /// Merged.
    Merged,
    /// Declined.
    Declined,
    /// Another state, or not known.
    Other,
}

/// The marker. `None` when an issue has no pull requests or no saved summary.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct PullMark {
    /// The color.
    pub tone: PullTone,
    /// The count when it is above 1, else empty.
    pub label: String,
    /// The tooltip, and the words a screen reader says: `1 pull request, declined`.
    pub tip: String,
}

/// The marker of a saved summary.
pub fn mark(field: PullField) -> Option<PullMark> {
    let tip = words(field)?;
    let (tone, label) = match field {
        PullField::Some(summary) => (
            match summary.state {
                Overall::Open => PullTone::Open,
                Overall::Merged => PullTone::Merged,
                Overall::Declined => PullTone::Declined,
                Overall::Other => PullTone::Other,
            },
            if summary.count > 1 {
                summary.count.to_string()
            } else {
                String::new()
            },
        ),
        _ => (PullTone::Other, String::new()),
    };
    Some(PullMark { tone, label, tip })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pull_summary::Summary;

    #[test]
    fn the_count_shows_only_above_one() {
        let some = |count| {
            PullField::Some(Summary {
                count,
                state: Overall::Merged,
                open: false,
                updated: None,
            })
        };
        let one = mark(some(1)).unwrap();
        assert_eq!((one.tone, one.label.as_str()), (PullTone::Merged, ""));
        assert_eq!(one.tip, "1 pull request, merged");
        assert_eq!(mark(some(5)).unwrap().label, "5");
        let unknown = mark(PullField::Unknown).unwrap();
        assert_eq!(
            (unknown.tone, unknown.tip.as_str()),
            (PullTone::Other, "Pull requests not known")
        );
        assert_eq!(mark(PullField::None), None);
        assert_eq!(mark(PullField::Absent), None);
    }
}
