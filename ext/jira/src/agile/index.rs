//! One board read, prepared once: the issues by ID, the board's columns, the
//! epic of every issue and the points unit.
//!
//! Planning and Sprint both read this, so a lookup, a status place and an epic
//! answer are worked out the same way in both views.

use std::collections::HashMap;

use crate::agile::columns::Columns;
use crate::agile::days::Times;
use crate::agile::epics::{self, Epic, UNKNOWN};
use crate::agile::points::PointsUnit;
use crate::agile::{AgileIssue, BoardSettings};

/// The plain input of one board, looked up by issue ID.
pub(crate) struct Index<'a> {
    issues: &'a [AgileIssue],
    by_id: HashMap<&'a str, usize>,
    columns: Columns,
    epics: Vec<Epic>,
    unit: PointsUnit,
    times: &'a Times,
}

impl<'a> Index<'a> {
    /// The year that a date of this year leaves out of its words.
    pub fn this_year(&self) -> i32 {
        self.times.this_year()
    }

    /// Prepares one read. An issue ID that appears twice is found at its first
    /// entry.
    pub(crate) fn new(
        board: &BoardSettings,
        issues: &'a [AgileIssue],
        times: &'a Times,
    ) -> Index<'a> {
        let mut by_id = HashMap::with_capacity(issues.len());
        for (at, issue) in issues.iter().enumerate() {
            by_id.entry(issue.id.as_str()).or_insert(at);
        }
        Index {
            issues,
            by_id,
            columns: Columns::new(&board.columns),
            epics: epics::find(issues),
            unit: PointsUnit::of(&board.estimation),
            times,
        }
    }

    /// One issue by ID, with its place in the input.
    pub(crate) fn find(&self, id: &str) -> Option<(usize, &'a AgileIssue)> {
        let at = *self.by_id.get(id)?;
        Some((at, self.issues.get(at)?))
    }

    /// One issue by its place in the input.
    pub(crate) fn issue_at(&self, at: usize) -> Option<&'a AgileIssue> {
        self.issues.get(at)
    }

    /// The epic of the issue at one place. The answer for a place that is not an
    /// issue is unknown.
    pub(crate) fn epic_of(&self, at: usize) -> &Epic {
        self.epics.get(at).unwrap_or(&UNKNOWN)
    }

    /// The board's columns.
    pub(crate) fn columns(&self) -> &Columns {
        &self.columns
    }

    /// The board's points unit.
    pub(crate) fn unit(&self) -> &PointsUnit {
        &self.unit
    }

    /// The current moment and the time zone.
    pub(crate) fn times(&self) -> &Times {
        self.times
    }
}
