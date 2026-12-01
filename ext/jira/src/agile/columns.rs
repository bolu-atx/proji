//! The columns of one board (`docs/views.md`, "Rules for both views").
//!
//! - A column's statuses are matched by status ID. The status category is never
//!   used to place an issue.
//! - No column says what is done: that is Jira's status category (`board`, `planning`).
//! - A status that is in no column is [`Place::Unmapped`]; a status that is not
//!   known at all is [`Place::Unknown`]. Neither is in a column.
//! - A status ID that a board lists in two columns stays in the first one.

use std::collections::HashMap;

use crate::boards::BoardColumn;

/// Where one issue's status puts it on the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// The column's index in the board's order.
    Column(usize),
    /// The status is known, but the board maps it to no column.
    Unmapped,
    /// The status ID is not known. It is not known to be unmapped either.
    Unknown,
}

/// One board's columns, looked up by status ID.
#[derive(Debug, Clone, Default)]
pub struct Columns {
    columns: Vec<BoardColumn>,
    by_status: HashMap<String, usize>,
}

impl Columns {
    /// Reads the columns, in the board's order.
    pub fn new(columns: &[BoardColumn]) -> Columns {
        let mut by_status = HashMap::new();
        for (at, column) in columns.iter().enumerate() {
            for status in &column.status_ids {
                by_status.entry(status.clone()).or_insert(at);
            }
        }
        Columns {
            columns: columns.to_vec(),
            by_status,
        }
    }

    /// The columns, in the board's order.
    pub fn all(&self) -> &[BoardColumn] {
        &self.columns
    }

    /// True when the board has no columns.
    pub fn is_empty(&self) -> bool {
        self.columns.is_empty()
    }

    /// Where one status puts an issue.
    pub fn place(&self, status_id: Option<&str>) -> Place {
        match status_id {
            None => Place::Unknown,
            Some(status) => self
                .by_status
                .get(status)
                .map_or(Place::Unmapped, |&at| Place::Column(at)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn column(name: &str, statuses: &[&str]) -> BoardColumn {
        BoardColumn {
            name: name.to_owned(),
            status_ids: statuses.iter().map(|id| (*id).to_owned()).collect(),
            min: None,
            max: None,
        }
    }

    #[test]
    fn a_board_with_no_status_anywhere_places_nothing() {
        for empty in [Vec::new(), vec![column("A", &[]), column("B", &[])]] {
            let columns = Columns::new(&empty);
            assert_eq!(columns.place(Some("1")), Place::Unmapped);
        }
        assert!(Columns::default().is_empty());
    }

    #[test]
    fn statuses_are_matched_by_id_and_never_by_category() {
        let columns = Columns::new(&[column("To do", &["1"]), column("Done", &["4"])]);
        assert_eq!(columns.place(Some("4")), Place::Column(1));
        assert_eq!(columns.place(Some("2")), Place::Unmapped);
        assert_eq!(columns.place(None), Place::Unknown);
    }

    #[test]
    fn a_status_listed_twice_stays_in_its_first_column() {
        let columns = Columns::new(&[column("A", &["1"]), column("B", &["1", "2"])]);
        assert_eq!(columns.place(Some("1")), Place::Column(0));
    }
}
