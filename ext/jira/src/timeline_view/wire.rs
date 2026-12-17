//! What TSX sends to the timeline and what it gets back (story 5.1). Plain data, ready to draw.
//!
//! The rules live in `crate::timeline`. These types only carry choices in and answers out: no rule
//! is decided here, and the answers hold only the rows near the viewport, never every issue.

use nsh_core::prelude::*;

use crate::blockers::DateConflictState;
use crate::timeline::{
    BlockerLine, BlockerMarker, Frame, FrameRow, MarkerReason, Shape, Zoom, covered_x,
};
use crate::views::choices::FilterInfo;
use crate::views::filter::Filters;
use crate::views::{StatusKind, ViewRow};

/// What TSX asks `prepareTimeline` for. It sends choices, never data.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct TimelineQuery {
    /// The project ID (not the key, not `project:<ID>`).
    pub project: String,
    /// The IDs of the rows that are closed. Rust uses this list only while no filter is on.
    pub closed: Vec<String>,
    /// The IDs closed while a filter is on. Rust uses this list, and not `closed`, while one is on.
    pub filter_closed: Vec<String>,
    /// The chosen filters. The timeline uses `labels` and `epics`.
    pub filters: Filters,
    /// The selected issue's ID, if any. Rust says which row to select if it is not a row any more.
    pub selected: Option<String>,
}

/// Why the timeline has nothing to draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum EmptyKind {
    /// The project is not saved.
    NoProject,
    /// The project has no saved issue.
    NoIssues,
    /// Filters leave no issue.
    NoMatches,
}

/// The one sentence of an empty timeline.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct TimelineEmpty {
    /// Why.
    pub kind: EmptyKind,
    /// The sentence.
    pub text: String,
}

/// What `prepareTimeline` answers: what the timeline holds, in words. The rows come from `timelineFrame`.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct TimelineRead {
    /// The number of this prepared data. Every other call names it. A new revision, project, filter
    /// or set of closed rows makes a new one, and the old one is dropped.
    pub prepared: u32,
    /// The revision of the saved data.
    pub revision: u32,
    /// True if the project is saved.
    pub found: bool,
    /// The project's name, or its key.
    pub title: String,
    /// The number of issues, ready to show. With a filter on: `3 of 12 issues`.
    pub count_text: String,
    /// True if a filter is on.
    pub filtered: bool,
    /// The filters that are on, and the types the timeline offers (label and epic).
    pub filters: FilterInfo,
    /// How many rows show with every row.
    pub total_rows: u32,
    /// How many rows show with only the issues without dates.
    pub no_dates_rows: u32,
    /// The IDs of every row that can open, also the hidden ones, for "close all".
    pub closeable: Vec<String>,
    /// The notice about old closed issues. It always shows.
    pub notice: String,
    /// Set when there is nothing to draw.
    pub empty: Option<TimelineEmpty>,
    /// Set when no issue has a date: there are rows, but nothing to draw.
    pub no_dates_hint: Option<String>,
    /// What to say when the "without dates" filter leaves no row.
    pub none_without_dates: String,
    /// The row to select: the selected one if it shows, else its nearest parent that shows, else
    /// the first row.
    pub selected_id: Option<String>,
    /// Today, ready to show (`Mon, Jun 15`).
    pub today_text: String,
    /// How many milliseconds are left of today on this Mac. TSX asks again when they pass.
    pub day_ends_in_ms: f64,
}

/// What TSX asks `timelineFrame` for.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct FrameRequest {
    /// The prepared data this is for.
    pub prepared: u32,
    /// `week`, `month` or `quarter`. Anything else reads as `month`.
    pub zoom: String,
    /// The date at the left edge, as a day number with a fraction.
    pub position: f64,
    /// The width of the date lane, in points.
    pub width: f64,
    /// How many points to cover on each side of the lane too, so that sideways scrolling needs no
    /// new frame for a while. The frame's `offset` and `position` are still the lane's.
    pub pad: f64,
    /// The first row to cover, as a position in the rows.
    pub first_row: u32,
    /// How many rows to cover.
    pub row_count: u32,
    /// The selected issue's ID.
    pub selected: Option<String>,
    /// True to draw the blocker lines of every covered row, not only the selected issue's.
    pub show_all_blockers: bool,
    /// True to show only the issues without dates, with their parents.
    pub no_dates_only: bool,
}

/// What a row draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum BarShape {
    /// A solid bar.
    Bar,
    /// A diamond on the due day.
    DueOnly,
    /// A marker on the start day with a fading line.
    StartOnly,
    /// A bracket over the range of the children.
    Calculated,
    /// `No dates`.
    NoDates,
    /// A start after its due day: a warning and no bar.
    Invalid,
}

impl From<Shape> for BarShape {
    fn from(shape: Shape) -> Self {
        match shape {
            Shape::Bar => BarShape::Bar,
            Shape::DueOnly => BarShape::DueOnly,
            Shape::StartOnly => BarShape::StartOnly,
            Shape::Calculated => BarShape::Calculated,
            Shape::NoDates => BarShape::NoDates,
            Shape::Invalid => BarShape::Invalid,
        }
    }
}

/// One row of a frame.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct WireRow {
    /// The row's position in the rows.
    pub row: u32,
    /// The issue ID.
    pub id: String,
    /// The issue key.
    pub key: String,
    /// The title.
    pub title: String,
    /// The level, from 1.
    pub level: u32,
    /// The indent of the tree, in points.
    pub indent: u32,
    /// The level number to show when the row is deeper than the indent goes.
    pub level_text: Option<String>,
    /// The status name.
    pub status_name: String,
    /// The status category, for the bar's color token.
    pub status_kind: StatusKind,
    /// What the row draws.
    pub shape: BarShape,
    /// The left edge of a bar, the middle of a diamond, or the start marker's x, in content points.
    pub x: f64,
    /// A bar's width. Zero for a diamond or a start marker.
    pub width: f64,
    /// The text beside a row without a bar.
    pub text: String,
    /// A problem with the dates.
    pub warning: Option<String>,
    /// A problem with the place of the row in the tree, such as `Parent not available`.
    pub tree_warning: Option<String>,
    /// True when the issue is late.
    pub overdue: bool,
    /// True when the row shows a range calculated from its children.
    pub calculated: bool,
    /// What a calculated range may miss.
    pub calculated_tip: Option<String>,
    /// True when a child has a date outside the issue's own dates.
    pub outside: bool,
    /// The sentence for `outside`, for its tooltip.
    pub outside_tip: Option<String>,
    /// The sentence for `overdue`, for its tooltip.
    pub overdue_tip: Option<String>,
    /// Why the row's dates are not in the drawn range, when they are not.
    pub out_of_range: Option<String>,
    /// True when the row is kept only as a parent.
    pub dimmed: bool,
    /// True for the selected row.
    pub selected: bool,
    /// True if the row has children.
    pub can_open: bool,
    /// True if its children show.
    pub open: bool,
    /// The done count of a parent, such as `2/4`.
    pub count_text: Option<String>,
    /// What the count means.
    pub count_tip: Option<String>,
    /// The share of an epic's saved issues below it that are done, from 0 to 1. Only epics have one.
    pub progress: Option<f64>,
    /// The share as text, such as `60%`.
    pub progress_text: Option<String>,
    /// What the share means, for its tooltip.
    pub progress_tip: Option<String>,
    /// The one name a screen reader says for this row.
    pub name: String,
}

/// One date heading cell.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct WireHeading {
    /// The left edge, in content points.
    pub x: f64,
    /// The width, in points.
    pub width: f64,
    /// What it says.
    pub label: String,
}

/// A weekend band.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct WireBand {
    /// The left edge, in content points.
    pub x: f64,
    /// The width, in points.
    pub width: f64,
}

/// A blocker line.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct WireLine {
    /// The blocker's row.
    pub from_row: u32,
    /// The blocked issue's row.
    pub to_row: u32,
    /// The end of the blocker's dates, in content points.
    pub from_x: f64,
    /// The start of the blocked issue's dates, in content points.
    pub to_x: f64,
    /// The blocker's key.
    pub from_key: String,
    /// The blocked issue's key.
    pub to_key: String,
    /// `KEY blocks KEY`, for the tooltip and a screen reader.
    pub text: String,
    /// Why the dates conflict, when they do.
    pub conflict: Option<String>,
}

/// Why a link has a marker and no line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum MarkerKind {
    /// The other issue is closed, filtered out, or not saved.
    NotInRows,
    /// The other issue is in another project.
    AnotherProject,
    /// An issue has no dates.
    NoDates,
    /// A date is outside the dates shown.
    OutsideRange,
}

/// A marker for a blocker whose other end has no place.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct WireMarker {
    /// The row the marker sits on.
    pub row: u32,
    /// Its x, in content points, or `None` if the row has no drawable date.
    pub x: Option<f64>,
    /// The other issue's key. Empty if it is not saved.
    pub key: String,
    /// Why there is no line.
    pub reason: MarkerKind,
    /// The sentence for the tooltip.
    pub text: String,
    /// Why the dates conflict, when they do.
    pub conflict: Option<String>,
}

/// One frame: only what is on screen and a margin around it.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct TimelineFrame {
    /// True if the request was for old data (or the day changed): nothing is drawn, ask again.
    pub stale: bool,
    /// The prepared data this frame is from.
    pub prepared: u32,
    /// The drawn rows, in order.
    pub rows: Vec<WireRow>,
    /// The first row the frame covers.
    pub first_row: u32,
    /// How many rows it covers.
    pub row_count: u32,
    /// How many rows there are in all.
    pub total_rows: u32,
    /// The date headings.
    pub headings: Vec<WireHeading>,
    /// The grid lines' x, in content points.
    pub grid: Vec<f64>,
    /// The weekend bands. Only the week zoom has any.
    pub weekends: Vec<WireBand>,
    /// Today's line, in content points, if today is in the range.
    pub today_x: Option<f64>,
    /// How wide the whole date lane is, in points.
    pub content_width: f64,
    /// The offset in points of the position, after clamping.
    pub offset: f64,
    /// The position after clamping, as a day number with a fraction. This is what gets saved.
    pub position: f64,
    /// The zoom of the frame.
    pub zoom: String,
    /// The content x where what the frame draws starts. A viewport inside `covers_from..covers_to`
    /// needs no new frame.
    pub covers_from: f64,
    /// The content x where what the frame draws ends.
    pub covers_to: f64,
    /// The selected row, when it is covered.
    pub selected_row: Option<u32>,
    /// The blocker lines.
    pub lines: Vec<WireLine>,
    /// The blocker markers.
    pub markers: Vec<WireMarker>,
    /// How many lines and markers the caps left out.
    pub left_out: u32,
    /// The words for `left_out`, if any were left out.
    pub left_out_text: Option<String>,
}

impl TimelineFrame {
    /// A frame with nothing in it, for data that is gone.
    pub fn stale(prepared: u32) -> TimelineFrame {
        TimelineFrame {
            stale: true,
            prepared,
            rows: Vec::new(),
            first_row: 0,
            row_count: 0,
            total_rows: 0,
            headings: Vec::new(),
            grid: Vec::new(),
            weekends: Vec::new(),
            today_x: None,
            content_width: 0.0,
            offset: 0.0,
            position: 0.0,
            zoom: Zoom::Month.name().to_owned(),
            covers_from: 0.0,
            covers_to: 0.0,
            selected_row: None,
            lines: Vec::new(),
            markers: Vec::new(),
            left_out: 0,
            left_out_text: None,
        }
    }
}

fn marker_kind(reason: MarkerReason) -> MarkerKind {
    match reason {
        MarkerReason::NotInRows => MarkerKind::NotInRows,
        MarkerReason::AnotherProject => MarkerKind::AnotherProject,
        MarkerReason::NoDates => MarkerKind::NoDates,
        MarkerReason::OutsideRange => MarkerKind::OutsideRange,
    }
}

/// The explanation of a date conflict, only when there is one.
fn conflict_text(conflict: &Option<crate::blockers::DateConflict>) -> Option<String> {
    conflict
        .as_ref()
        .filter(|conflict| conflict.state == DateConflictState::Conflict)
        .and_then(|conflict| conflict.text.clone())
}

/// The words for a child with a date outside its parent's own dates.
pub const OUTSIDE_TIP: &str = "A saved child has a date outside this issue's dates.";

/// The words for a late issue, from its due day as text.
pub fn overdue_sentence(due_text: &str) -> String {
    format!("Overdue: it was due on {due_text} and is not done.")
}

/// What a row says about its place in the tree, from the row the tree made for it.
pub struct TreePart<'a> {
    /// The tree's row, if the issue shows now.
    pub tree: Option<&'a ViewRow>,
    /// The due day as text, for the late tooltip.
    pub due_text: String,
    /// For an epic: how many saved issues below it are done, and how many there are.
    pub progress: Option<(u32, u32)>,
}

/// The whole percent of `done` out of `total`, rounded down, so that 99.6% never reads as 100%.
pub fn percent(done: u32, total: u32) -> u32 {
    if total == 0 {
        0
    } else {
        u32::try_from(u64::from(done) * 100 / u64::from(total)).unwrap_or(100)
    }
}

/// Makes the wire row from the timeline's row and the tree's row.
pub fn wire_row(row: FrameRow, part: &TreePart<'_>) -> WireRow {
    let tree = part.tree;
    let can_open = tree.is_some_and(|row| row.can_open);
    let open = tree.is_some_and(|row| row.open);
    let mut name = row.name;
    let progress = part.progress.map(|(done, total)| {
        let percent = percent(done, total);
        let tip = format!(
            "{percent}% done: {done} of {total} saved issues below this epic are done. Closed issues that are no longer saved are not counted."
        );
        (f64::from(done) / f64::from(total), format!("{percent}%"), tip)
    });
    if let Some((_, text, _)) = &progress {
        name.push_str(&format!(". {text} done"));
    }
    if can_open {
        name.push_str(if open { ". Expanded." } else { ". Collapsed." });
    }
    WireRow {
        row: row.row,
        id: row.id,
        key: row.key,
        title: row.title,
        level: row.level,
        indent: tree.map_or(0, |row| row.indent),
        level_text: tree.and_then(|row| row.level_text.clone()),
        status_name: row.status_name,
        status_kind: row.status_kind,
        shape: row.shape.into(),
        x: row.x,
        width: row.width,
        text: row.text,
        warning: row.warning,
        tree_warning: tree.and_then(|row| row.warning.clone()),
        overdue: row.overdue,
        calculated: row.calculated,
        calculated_tip: row.calculated_tip,
        outside: row.outside,
        outside_tip: row.outside.then(|| OUTSIDE_TIP.to_owned()),
        overdue_tip: row.overdue.then(|| overdue_sentence(&part.due_text)),
        out_of_range: row.out_of_range.map(|marker| marker.text),
        dimmed: row.dimmed,
        selected: row.selected,
        can_open,
        open,
        count_text: tree.and_then(|row| row.count_text.clone()),
        count_tip: tree.and_then(|row| row.count_tip.clone()),
        progress: progress.as_ref().map(|(share, _, _)| *share),
        progress_text: progress.as_ref().map(|(_, text, _)| text.clone()),
        progress_tip: progress.map(|(_, _, tip)| tip),
        name,
    }
}

fn wire_line(line: BlockerLine) -> WireLine {
    WireLine {
        text: format!("{} blocks {}", line.from_key, line.to_key),
        conflict: conflict_text(&line.conflict),
        from_row: line.from_row,
        to_row: line.to_row,
        from_x: line.from_x,
        to_x: line.to_x,
        from_key: line.from_key,
        to_key: line.to_key,
    }
}

fn wire_marker(marker: BlockerMarker) -> WireMarker {
    WireMarker {
        row: marker.row,
        x: marker.x,
        conflict: conflict_text(&marker.conflict),
        key: marker.key,
        reason: marker_kind(marker.reason),
        text: marker.text,
    }
}

/// The words for lines and markers that the caps left out.
fn left_out_text(count: u32) -> Option<String> {
    match count {
        0 => None,
        1 => Some("1 blocker line is not shown.".to_owned()),
        many => Some(format!("{many} blocker lines are not shown.")),
    }
}

/// Makes the wire frame. `tree` gives the tree's row of an issue ID.
pub fn wire_frame<'a>(
    frame: Frame,
    prepared: u32,
    width: f64,
    tree: impl Fn(&str) -> TreePart<'a>,
) -> TimelineFrame {
    let (covers_from, covers_to) = covered_x(frame.range, frame.zoom, frame.offset, width);
    TimelineFrame {
        stale: false,
        prepared,
        rows: frame
            .rows
            .into_iter()
            .map(|row| {
                let part = tree(&row.id);
                wire_row(row, &part)
            })
            .collect(),
        first_row: frame.first_row,
        row_count: frame.row_count,
        total_rows: frame.total_rows,
        headings: frame
            .headings
            .into_iter()
            .map(|heading| WireHeading {
                x: heading.x,
                width: heading.width,
                label: heading.label,
            })
            .collect(),
        grid: frame.grid,
        weekends: frame
            .weekends
            .into_iter()
            .map(|band| WireBand {
                x: band.x,
                width: band.width,
            })
            .collect(),
        today_x: frame.today_x,
        content_width: frame.content_width,
        offset: frame.offset,
        position: frame.position.days(),
        zoom: frame.zoom.name().to_owned(),
        covers_from,
        covers_to,
        selected_row: frame.selected_row,
        lines: frame.lines.into_iter().map(wire_line).collect(),
        markers: frame.markers.into_iter().map(wire_marker).collect(),
        left_out: frame.left_out,
        left_out_text: left_out_text(frame.left_out),
    }
}
