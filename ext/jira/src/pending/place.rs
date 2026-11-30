//! Where an issue is on a board: a sprint, or the backlog. The text form is what a saved move
//! holds: `backlog` or `sprint-<digits>`. Nothing else is a place, so a saved move with another
//! text is not restored and is never sent.

use crate::writes::ids::is_numeric_id;

/// A place on one board.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// The backlog of the board.
    Backlog,
    /// One sprint, by ID.
    Sprint(u64),
}

impl Place {
    /// Reads `backlog` or `sprint-<digits>`. Anything else is `None`.
    pub fn parse(text: &str) -> Option<Self> {
        if text == "backlog" {
            return Some(Self::Backlog);
        }
        let digits = text.strip_prefix("sprint-")?;
        if !is_numeric_id(digits) {
            return None;
        }
        digits.parse().ok().map(Self::Sprint)
    }

    /// The text form, for a saved move and for the words.
    pub fn text(self) -> String {
        match self {
            Self::Backlog => "backlog".to_owned(),
            Self::Sprint(id) => format!("sprint-{id}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_backlog_and_a_numbered_sprint_are_places() {
        assert_eq!(Place::parse("backlog"), Some(Place::Backlog));
        assert_eq!(Place::parse("sprint-12"), Some(Place::Sprint(12)));
        for bad in [
            "",
            "Backlog",
            "sprint-",
            "sprint-x",
            "sprint-1 ",
            "sprint--1",
            "sprint",
            "12",
            "board-1",
        ] {
            assert_eq!(Place::parse(bad), None, "{bad:?}");
        }
        assert_eq!(Place::Sprint(7).text(), "sprint-7");
        assert_eq!(Place::parse(&Place::Backlog.text()), Some(Place::Backlog));
    }
}
