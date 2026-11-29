//! The project timeline's data rules (stories 5.1 to 5.3, docs/timeline.md).
//!
//! Pure data logic: no SQL, no I/O, no network and no clock. "Today" is a [`Day`] the caller
//! passes, so a test never depends on the machine. TSX draws what this returns and handles input,
//! focus and scrolling; it makes no date, tree or blocker decisions.
//!
//! [`Timeline::build`] takes the saved issues once, in tree order, and the whole saved tree as
//! child index lists. It works out what every row shows ([`Display`]), the drawn range
//! ([`Range`]), the rows of both filters ([`RowFilter`]) and the blocker links, all in linear
//! time and without recursion. [`Timeline::frame`] then answers one scroll position with only the
//! rows in and around the viewport, the date headings, the grid and weekend bands, today's line
//! and the blocker lines.
//!
//! The parts: `display` (what each row shows), `range` (the drawn dates), `zoom` (week, month,
//! quarter), `scroll` (positions saved as dates), `rows` (the no-dates filter), `text` (row text,
//! the accessible name and the notice), `lines` (blockers) and `frame` (one answer).

use std::collections::HashMap;

use crate::blockers::{self, LinkInput};
use crate::day::Day;

mod display;
mod frame;
mod lines;
mod range;
mod rows;
mod scroll;
mod text;
mod zoom;

pub use display::{Display, Shape};
pub use frame::{
    Band, Context, DAY_MARGIN, Frame, FrameQuery, FrameRow, Heading, ROW_MARGIN, covered_x,
};
pub use lines::{BlockerLine, BlockerMarker, LinkPair, MAX_LINES, MAX_MARKERS, MarkerReason};
pub use range::{
    MARGIN_DAYS, MAX_RANGE_DAYS, MAX_YEARS, MIN_RANGE_DAYS, Range, RangeMarker, RangeSide,
};
pub use rows::{RowFilter, RowRef};
pub use scroll::{
    DatePosition, PAN_FRACTION, ScrollState, Viewport, clamp, go_to_dates, go_to_today, offset_of,
    pan, state, zoom_step,
};
pub use text::{
    CALCULATED_LABEL, CALCULATED_TIP, NO_DATES, RowText, closed_notice, date_text, row_text,
};
pub use zoom::{POINTS_PER_DAY, Zoom};

/// One saved issue, as the timeline needs it. The caller saves the data; this is a plain copy,
/// so the timeline never reads SQLite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimelineIssue {
    /// Jira's issue ID. It identifies the row and never changes.
    pub id: String,
    /// The issue key, such as `APP-120`.
    pub key: String,
    /// The title.
    pub title: String,
    /// The level in the tree, from 1. It is the level a screen reader says.
    pub level: u32,
    /// The status category key: `new`, `indeterminate`, `done`, or none.
    pub status_category: Option<String>,
    /// The status name.
    pub status_name: String,
    /// The start day, if the issue has one.
    pub start: Option<Day>,
    /// The due day, if the issue has one.
    pub due: Option<Day>,
    /// The parent's index in [`TimelineInput::issues`], if it is saved.
    pub parent: Option<usize>,
    /// True if the issue is done. It must agree with `status_category`.
    pub done: bool,
    /// True if the row is kept only as a parent by the current filter.
    pub dimmed: bool,
    /// True if the row is open, so the timeline draws it. Closed rows only feed calculated ranges
    /// and the outside marker.
    pub open: bool,
}

/// Everything the timeline needs from the store, as plain data.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TimelineInput {
    /// Every saved issue, in tree order: the open rows, and the closed or filtered-out issues
    /// that calculated ranges need. `open` marks the rows that are drawn.
    pub issues: Vec<TimelineIssue>,
    /// The whole saved tree: `children[i]` lists the saved children of issue `i`. Closed issues
    /// are here too, so a calculated range covers them. An index that is not an issue, or an
    /// issue that points to itself, is ignored.
    pub children: Vec<Vec<usize>>,
    /// The blocker links. A link is a blocker only if its type name is `Blocks`, as in
    /// [`crate::blockers`].
    pub links: Vec<LinkInput>,
    /// Issues outside this timeline, such as another project's, or one known only from a link.
    /// They are never rows and never change the range, the calculated ranges or the outside
    /// checks. They only fill in the key, project, status and dates of a link's other end. When
    /// an ID is in both this list and [`TimelineInput::issues`], the saved issue wins.
    pub others: Vec<blockers::IssueInput>,
}

/// A prepared timeline: the displayed rows, the drawn range, the filters and the blocker links,
/// all worked out once.
#[derive(Debug, Clone)]
pub struct Timeline {
    /// The input issues, unchanged.
    issues: Vec<TimelineIssue>,
    /// What each issue shows.
    displays: Vec<Display>,
    /// The drawn range.
    range: Range,
    /// The current day.
    today: Day,
    /// The issue index of each ID.
    by_id: HashMap<String, usize>,
    /// The rows when everything is shown.
    all_rows: Vec<RowRef>,
    /// The rows of the no-dates filter.
    no_dates_rows: Vec<RowRef>,
    /// For each issue, its position in `all_rows`, or `u32::MAX` when it is not a row.
    all_positions: Vec<u32>,
    /// For each issue, its position in `no_dates_rows`, or `u32::MAX` when it is not a row.
    no_dates_positions: Vec<u32>,
    /// The blocker links, resolved once.
    pairs: Vec<LinkPair>,
    /// For each issue, the links that touch it.
    touching: Vec<Vec<u32>>,
}

impl Timeline {
    /// Builds the timeline. Linear in the issues and their links; the tree is walked once,
    /// iteratively, so a deep tree or a loop of parents stops safely. The position of every row
    /// in each filter is worked out here, so a frame never walks every issue to place a link.
    pub fn build(input: TimelineInput, today: Day) -> Timeline {
        let TimelineInput {
            issues,
            children,
            links,
            others,
        } = input;
        let displays = display::build_displays(&issues, &children);
        let range = range::of(&displays, today);
        let by_id: HashMap<String, usize> = issues
            .iter()
            .enumerate()
            .map(|(at, issue)| (issue.id.clone(), at))
            .collect();
        let all_rows = rows::build(&issues, RowFilter::All);
        let no_dates_rows = rows::build(&issues, RowFilter::WithoutDates);
        let all_positions = rows::positions(&all_rows, issues.len());
        let no_dates_positions = rows::positions(&no_dates_rows, issues.len());
        let (pairs, touching) = lines::prepare(&issues, &links, &by_id, &others);
        Timeline {
            issues,
            displays,
            range,
            today,
            by_id,
            all_rows,
            no_dates_rows,
            all_positions,
            no_dates_positions,
            pairs,
            touching,
        }
    }

    /// The saved issues, in the input's order.
    pub fn issues(&self) -> &[TimelineIssue] {
        &self.issues
    }

    /// What one issue shows, or `None` if its index is not an issue.
    pub fn display(&self, index: usize) -> Option<&Display> {
        self.displays.get(index)
    }

    /// What every issue shows, by the input's index.
    pub fn displays(&self) -> &[Display] {
        &self.displays
    }

    /// The drawn range: every dated issue and today, with a margin and a minimum length.
    pub fn range(&self) -> Range {
        self.range
    }

    /// The current day the timeline was built for.
    pub fn today(&self) -> Day {
        self.today
    }

    /// The rows a filter shows, in tree order, as positions. The indexes are the input's.
    pub fn rows(&self, filter: RowFilter) -> &[RowRef] {
        match filter {
            RowFilter::All => &self.all_rows,
            RowFilter::WithoutDates => &self.no_dates_rows,
        }
    }

    /// The text of one row, for the row, its tooltips and its screen-reader name.
    pub fn row_text(&self, index: usize) -> Option<RowText> {
        let issue = self.issues.get(index)?;
        let display = self.displays.get(index)?;
        Some(text::row_text(issue, display, self.today))
    }

    /// The blocker links that touch one issue, for the details pane's date conflicts.
    pub fn links_of(&self, index: usize) -> Vec<&LinkPair> {
        self.touching.get(index).map_or_else(Vec::new, |list| {
            list.iter()
                .filter_map(|&at| self.pairs.get(usize::try_from(at).ok()?))
                .collect()
        })
    }

    /// Why one issue's dates are not in the drawn range, if they are not.
    pub fn range_marker(&self, index: usize) -> Option<RangeMarker> {
        let display = *self.displays.get(index)?;
        range::marker(display, self.range, self.today.year)
    }

    /// The issue index of an ID, for the selection.
    pub fn index_of(&self, id: &str) -> Option<usize> {
        self.by_id.get(id).copied()
    }

    /// One frame: only the rows in and around the viewport, the visible dates, today's line and
    /// the blocker lines of the drawn rows.
    pub fn frame(&self, query: &FrameQuery) -> Frame {
        let context = Context {
            issues: &self.issues,
            displays: &self.displays,
            all_rows: &self.all_rows,
            no_dates_rows: &self.no_dates_rows,
            all_positions: &self.all_positions,
            no_dates_positions: &self.no_dates_positions,
            pairs: &self.pairs,
            touching: &self.touching,
            by_id: &self.by_id,
            range: self.range,
            today: self.today,
        };
        frame::frame(&context, query)
    }

    /// The number of rows a filter shows, to clamp a scroll position.
    pub fn row_count(&self, filter: RowFilter) -> usize {
        self.rows(filter).len()
    }
}

#[cfg(test)]
#[path = "timeline/test_data.rs"]
mod test_data;

#[cfg(test)]
#[path = "timeline/timeline_tests.rs"]
mod tests;
