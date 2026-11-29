//! One frame of the timeline: only what is on screen, ready to draw.
//!
//! The rows in and around the viewport, their bars and markers, the date headings and grid lines
//! of the visible days, the weekend bands (week view only), today's line, and the blocker lines
//! and markers of the visible rows. Positions are `f64` content points from the range's first
//! day; TSX subtracts the frame's offset.
//!
//! The work is linear in the drawn rows and the visible days. The whole saved tree is never
//! walked here: it is walked once, when the timeline is built.

use std::collections::HashMap;

use crate::day::Day;
use crate::timeline::TimelineIssue;
use crate::timeline::display::{self, Display, Shape};
use crate::timeline::lines::{self, BlockerLine, BlockerMarker, LinesQuery, LinkPair};
use crate::timeline::range::{self, Range, RangeMarker};
use crate::timeline::rows::{RowFilter, RowRef};
use crate::timeline::scroll::{self, DatePosition};
use crate::timeline::text;
use crate::timeline::zoom::Zoom;
use crate::views::StatusKind;

/// How many rows above and below the viewport a frame draws, so a fast scroll does not show a
/// gap.
pub const ROW_MARGIN: u32 = 2;

/// How many days on each side of the viewport a frame covers, so a heading or a bar at the edge
/// is not cut in half.
pub const DAY_MARGIN: i32 = 1;

/// What TSX asks a frame for: a scroll position saved as a date, the lanes, the selection, and
/// which rows to show. It sends choices, never data.
#[derive(Debug, Clone, PartialEq)]
pub struct FrameQuery {
    /// The zoom level.
    pub zoom: Zoom,
    /// The date at the left edge of the lane. A value outside the range is clamped.
    pub position: DatePosition,
    /// The width of the date lane, in points.
    pub width: f64,
    /// The first row of the viewport, as a position in the filtered rows.
    pub first_row: u32,
    /// How many rows the viewport holds.
    pub row_count: u32,
    /// The selected issue's ID, if one is selected.
    pub selected: Option<String>,
    /// True to draw every visible row's blocker lines, not only the selected issue's.
    pub show_all_blockers: bool,
    /// Which rows to show.
    pub filter: RowFilter,
}

/// One date heading cell.
#[derive(Debug, Clone, PartialEq)]
pub struct Heading {
    /// The cell's left edge, in content points.
    pub x: f64,
    /// The cell's width, in points.
    pub width: f64,
    /// What it says, such as `Nov`, `16 Jun` or `Q4 2026`.
    pub label: String,
}

/// A weekend band, drawn behind the bars. Only the week view has any.
#[derive(Debug, Clone, PartialEq)]
pub struct Band {
    /// The band's left edge, in content points.
    pub x: f64,
    /// The band's width: one day per weekend day.
    pub width: f64,
}

/// One row of the frame.
#[derive(Debug, Clone, PartialEq)]
pub struct FrameRow {
    /// The row's position in the filtered rows.
    pub row: u32,
    /// The issue ID.
    pub id: String,
    /// The issue key.
    pub key: String,
    /// The title.
    pub title: String,
    /// The level, from 1.
    pub level: u32,
    /// The status name.
    pub status_name: String,
    /// The status category, for the bar's color token.
    pub status_kind: StatusKind,
    /// What the row draws.
    pub shape: Shape,
    /// The left edge of a bar or bracket, the middle of a diamond, or the start marker's x.
    pub x: f64,
    /// A bar's or bracket's width. Zero for a diamond or a start marker.
    pub width: f64,
    /// The text beside a row without a bar: `No dates`, the warning, or the calculated label.
    pub text: String,
    /// A problem with the dates, such as a start after its due day.
    pub warning: Option<String>,
    /// True when the issue is known to be open and its due day is before today.
    pub overdue: bool,
    /// True when the row shows a range calculated from its saved descendants.
    pub calculated: bool,
    /// What a calculated range may miss, for the tooltip.
    pub calculated_tip: Option<String>,
    /// True when a saved descendant has a date outside the issue's own dates.
    pub outside: bool,
    /// Why the row's dates are not in the drawn range, when they are not.
    pub out_of_range: Option<RangeMarker>,
    /// True when the row is kept only as a parent.
    pub dimmed: bool,
    /// True for the selected row.
    pub selected: bool,
    /// The one name a screen reader says for this row.
    pub name: String,
}

/// One frame of the timeline.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    /// The drawn rows, in order.
    pub rows: Vec<FrameRow>,
    /// The first drawn row, as a position in the filtered rows.
    pub first_row: u32,
    /// How many rows are drawn.
    pub row_count: u32,
    /// How many rows the filter shows in all.
    pub total_rows: u32,
    /// The date headings that touch the viewport.
    pub headings: Vec<Heading>,
    /// The grid lines' x, in content points.
    pub grid: Vec<f64>,
    /// The weekend bands. Only the week zoom has any.
    pub weekends: Vec<Band>,
    /// Today's line, when today is in the range.
    pub today_x: Option<f64>,
    /// How wide the whole date lane is, in points.
    pub content_width: f64,
    /// The horizontal offset TSX scrolls to, in points.
    pub offset: f64,
    /// The date at the left edge after clamping. This is what gets saved.
    pub position: DatePosition,
    /// The zoom the frame was made for.
    pub zoom: Zoom,
    /// The drawn range.
    pub range: Range,
    /// The selected row's position in the filtered rows, when it is drawn.
    pub selected_row: Option<u32>,
    /// The blocker lines of the drawn rows.
    pub lines: Vec<BlockerLine>,
    /// The blocker markers of the drawn rows.
    pub markers: Vec<BlockerMarker>,
    /// How many lines and markers the caps left out.
    pub left_out: u32,
}

/// Everything a frame reads. Built once per timeline.
pub struct Context<'a> {
    /// The input issues.
    pub issues: &'a [TimelineIssue],
    /// What each issue shows.
    pub displays: &'a [Display],
    /// The rows when everything is shown.
    pub all_rows: &'a [RowRef],
    /// The rows of the no-dates filter.
    pub no_dates_rows: &'a [RowRef],
    /// For each issue, its position in `all_rows`, or `u32::MAX` when it is not a row.
    pub all_positions: &'a [u32],
    /// For each issue, its position in `no_dates_rows`, or `u32::MAX` when it is not a row.
    pub no_dates_positions: &'a [u32],
    /// The blocker links, resolved once.
    pub pairs: &'a [LinkPair],
    /// For each issue, the links that touch it.
    pub touching: &'a [Vec<u32>],
    /// The issue index of each ID.
    pub by_id: &'a HashMap<String, usize>,
    /// The drawn range.
    pub range: Range,
    /// The current day.
    pub today: Day,
}

/// The points one day takes at a zoom.
fn day_width(zoom: Zoom) -> f64 {
    zoom.points_per_day()
}

/// The x of the first point of a day, in content points.
fn day_x(day: Day, range: Range, points_per_day: f64) -> f64 {
    (f64::from(day.days()) - f64::from(range.first.days())) * points_per_day
}

/// The visible days, with a day of margin on each side.
fn visible_days(offset: f64, width: f64, points_per_day: f64, range: Range) -> (i32, i32) {
    let days = range.days();
    let first = (offset / points_per_day).floor() as i32 - DAY_MARGIN;
    let last = ((offset + width.max(1.0)) / points_per_day).ceil() as i32 + DAY_MARGIN;
    (first.clamp(0, days - 1), last.clamp(0, days - 1))
}

/// The content x where a frame for this offset and width draws: from the first covered day to the end of
/// the last one. A viewport inside it needs no new frame.
pub fn covered_x(range: Range, zoom: Zoom, offset: f64, width: f64) -> (f64, f64) {
    let points_per_day = day_width(zoom);
    let (first, last) = visible_days(offset, width, points_per_day, range);
    (
        f64::from(first) * points_per_day,
        (f64::from(last) + 1.0) * points_per_day,
    )
}

/// The part of a span that is inside the range, as a left x and a width, or `None` when none of
/// it is drawn.
fn bar_x(span: (Day, Day), range: Range, points_per_day: f64) -> Option<(f64, f64)> {
    let begin = span.0.days().max(range.first.days());
    let end = span.1.days().min(range.last.days());
    if begin > end {
        return None;
    }
    Some((
        day_x(Day::from_days(begin), range, points_per_day),
        (f64::from(end) + 1.0 - f64::from(begin)) * points_per_day,
    ))
}

/// One row's drawing.
fn frame_row(
    at: usize,
    row: &RowRef,
    context: &Context<'_>,
    points_per_day: f64,
    selected: Option<usize>,
) -> FrameRow {
    let issue = &context.issues[row.index];
    let display = context.displays[row.index];
    let text = text::row_text(issue, &display, context.today);
    let (mut x, mut width) = (0.0, 0.0);
    match display.shape {
        Shape::Bar | Shape::Calculated => {
            if let Some(span) = display.span()
                && span.0 <= context.range.last
                && span.1 >= context.range.first
                && let Some((left, wide)) = bar_x(span, context.range, points_per_day)
            {
                x = left;
                width = wide;
            }
        }
        Shape::DueOnly => {
            if let Some(due) = display.due
                && context.range.contains(due)
            {
                x = day_x(due, context.range, points_per_day) + points_per_day / 2.0;
            }
        }
        Shape::StartOnly => {
            if let Some(start) = display.start
                && context.range.contains(start)
            {
                x = day_x(start, context.range, points_per_day);
            }
        }
        Shape::NoDates | Shape::Invalid => {}
    }
    FrameRow {
        row: u32::try_from(at).unwrap_or(0),
        id: issue.id.clone(),
        key: text.key,
        title: text.title,
        level: text.level,
        status_name: text.status,
        status_kind: display::status_kind(issue.status_category.as_deref()),
        shape: display.shape,
        x,
        width,
        text: text.text,
        warning: text.warning,
        overdue: text.overdue,
        calculated: text.calculated,
        calculated_tip: text.calculated_tip,
        outside: text.outside,
        out_of_range: range::marker(display, context.range, context.today.year),
        dimmed: issue.dimmed || row.dimmed,
        selected: selected == Some(row.index),
        name: text.name,
    }
}

/// The date headings and the grid lines of the visible days.
fn headings(
    range: Range,
    zoom: Zoom,
    first_day: i32,
    last_day: i32,
    today: i32,
) -> (Vec<Heading>, Vec<f64>) {
    let points_per_day = day_width(zoom);
    let mut cells = Vec::new();
    let mut grid = Vec::new();
    if last_day < first_day {
        return (cells, grid);
    }
    let mut cell = zoom.cell_start(Day::from_days(range.first.days().saturating_add(first_day)));
    let limit = Day::from_days(range.first.days().saturating_add(last_day));
    while cell <= limit {
        let next = zoom.next_cell(cell);
        if next <= cell {
            break;
        }
        let x = day_x(cell, range, points_per_day);
        grid.push(x);
        cells.push(Heading {
            x,
            width: (f64::from(next.days()) - f64::from(cell.days())) * points_per_day,
            label: zoom.label(cell, today),
        });
        cell = next;
    }
    (cells, grid)
}

/// One band per run of weekend days, over the visible days. Only the week zoom shows them.
fn weekends(range: Range, first_day: i32, last_day: i32) -> Vec<Band> {
    let points_per_day = Zoom::Week.points_per_day();
    let mut bands = Vec::new();
    let mut run: Option<(i32, i32)> = None;
    for offset in first_day..=last_day {
        let day = Day::from_days(range.first.days().saturating_add(offset));
        if day.is_weekend() {
            run = Some(match run {
                Some((start, end)) => (start, end + 1),
                None => (offset, offset + 1),
            });
        } else if let Some((start, end)) = run.take() {
            bands.push(Band {
                x: f64::from(start) * points_per_day,
                width: f64::from(end - start) * points_per_day,
            });
        }
    }
    if let Some((start, end)) = run {
        bands.push(Band {
            x: f64::from(start) * points_per_day,
            width: f64::from(end - start) * points_per_day,
        });
    }
    bands
}

/// The row list of a filter.
fn filtered<'a>(context: &'a Context<'_>, filter: RowFilter) -> &'a [RowRef] {
    match filter {
        RowFilter::All => context.all_rows,
        RowFilter::WithoutDates => context.no_dates_rows,
    }
}

/// The row positions of a filter: one entry per issue, made when the timeline was built.
fn positions<'a>(context: &'a Context<'_>, filter: RowFilter) -> &'a [u32] {
    match filter {
        RowFilter::All => context.all_positions,
        RowFilter::WithoutDates => context.no_dates_positions,
    }
}

/// Builds one frame.
pub fn frame(context: &Context<'_>, query: &FrameQuery) -> Frame {
    let rows = filtered(context, query.filter);
    let positions = positions(context, query.filter);
    let points_per_day = day_width(query.zoom);
    let content_width = f64::from(context.range.days()) * points_per_day;
    let position = scroll::clamp(query.position, context.range, query.zoom, query.width);
    let offset = scroll::offset_of(position, context.range, query.zoom);
    let (first_day, last_day) = visible_days(offset, query.width, points_per_day, context.range);
    let total = rows.len();
    let first = usize::try_from(query.first_row).unwrap_or(0).min(total);
    let last = first
        .saturating_add(usize::try_from(query.row_count).unwrap_or(0))
        .min(total);
    let margin = usize::try_from(ROW_MARGIN).unwrap_or(0);
    // Past the end there is nothing to draw, not the last rows of the list.
    let (draw_first, draw_last) = if first >= total {
        (total, total)
    } else {
        (
            first.saturating_sub(margin),
            last.saturating_add(margin).min(total),
        )
    };
    let selected = query
        .selected
        .as_deref()
        .and_then(|id| context.by_id.get(id).copied());
    let selected_row = selected.and_then(|issue| {
        (draw_first..draw_last)
            .find(|&at| rows[at].index == issue)
            .and_then(|at| u32::try_from(at).ok())
    });
    let drawn: Vec<FrameRow> = (draw_first..draw_last)
        .map(|at| frame_row(at, &rows[at], context, points_per_day, selected))
        .collect();
    let (headings, grid) = headings(
        context.range,
        query.zoom,
        first_day,
        last_day,
        context.today.year,
    );
    let weekends = if query.zoom == Zoom::Week {
        weekends(context.range, first_day, last_day)
    } else {
        Vec::new()
    };
    let today_x = context
        .range
        .contains(context.today)
        .then(|| day_x(context.today, context.range, points_per_day) + points_per_day / 2.0);
    let lines = lines::build(&LinesQuery {
        issues: context.issues,
        displays: context.displays,
        pairs: context.pairs,
        touching: context.touching,
        rows,
        positions,
        first: draw_first,
        last: draw_last,
        selected,
        show_all: query.show_all_blockers,
        range: context.range,
        points_per_day,
    });
    Frame {
        rows: drawn,
        first_row: u32::try_from(draw_first).unwrap_or(0),
        row_count: u32::try_from(draw_last.saturating_sub(draw_first)).unwrap_or(0),
        total_rows: u32::try_from(total).unwrap_or(u32::MAX),
        headings,
        grid,
        weekends,
        today_x,
        content_width,
        offset,
        position,
        zoom: query.zoom,
        range: context.range,
        selected_row,
        lines: lines.lines,
        markers: lines.markers,
        left_out: lines.left_out,
    }
}

#[cfg(test)]
#[path = "frame_tests.rs"]
mod tests;
