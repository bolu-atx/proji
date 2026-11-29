//! What to draw for one frame: the visible rows and their bars, the date headings, the grid, the
//! weekend bands, today's line, and the blocker lines and markers of the visible rows.
//!
//! Every x is in content points from the first day of the range. TSX subtracts the horizontal
//! offset (or translates the lane by it) and gives each blocker row a y from its row index, so
//! nothing here needs to know the row height. The work is linear in the visible rows; the full
//! tree is never walked per frame.

use std::collections::HashSet;

use nsh_core::prelude::JsObject;
use proji_fixture::{Issue, StatusCategory};

use crate::dates::Display;
use crate::day::Day;
use crate::links::Links;
use crate::zoom::Zoom;

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// One visible row's date lane.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct DrawRow {
    /// The row's index among the open rows. TSX finds its y by this.
    pub index: u32,
    /// The issue's ID: the row's identity, and how TSX finds the drawing again.
    pub id: String,
    /// The status category: `todo`, `progress` or `done`. TSX colors the bar from it.
    pub status_category: String,
    /// `bar`, `due`, `start`, `none`, `invalid` or `calculated`.
    pub kind: String,
    /// The left edge of a bar or bracket, the middle of a diamond, or the start marker's x.
    pub x: f32,
    /// A bar's or bracket's width. Zero for a diamond or a start marker.
    pub width: f32,
    /// The text beside a row that has no bar: `No dates`, or a warning with both dates.
    pub text: String,
    /// The row has a warning: a start after its due date.
    pub warning: bool,
    /// The issue is not done and its due date is before today.
    pub overdue: bool,
    /// The range is calculated from the saved descendants, not the issue's own dates.
    pub calculated: bool,
    /// A saved descendant has a date outside the issue's own dates.
    pub outside: bool,
}

/// One date heading cell.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct Heading {
    /// The cell's left edge, in content points.
    pub x: f32,
    /// The cell's width, in points.
    pub width: f32,
    /// What it says, such as `Nov`, `16 Jun` or `Q4 2026`.
    pub label: String,
}

/// A weekend band, drawn behind the bars.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct Band {
    /// Its left edge, in content points.
    pub x: f32,
    /// Its width: one day per weekend day.
    pub width: f32,
}

/// A blocker line whose two ends are both visible.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct Block {
    /// The blocker's row index among the open rows.
    pub from_row: u32,
    /// The blocked issue's row index.
    pub to_row: u32,
    /// The blocker's end, in content points.
    pub from_x: f32,
    /// The blocked issue's start, in content points.
    pub to_x: f32,
    /// The blocker's key, for the tooltip.
    pub from_key: String,
    /// The blocked issue's key, for the tooltip.
    pub to_key: String,
}

/// A blocker whose other end is not visible: a marker at the visible end, with the other key.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct Marker {
    /// The visible row's index among the open rows.
    pub row: u32,
    /// Its x, in content points.
    pub x: f32,
    /// The key of the issue at the end that is not visible.
    pub key: String,
}

/// One frame of the timeline, ready to draw.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct Frame {
    /// The drawings of the visible rows, in row order.
    pub rows: Vec<DrawRow>,
    /// The date headings that touch the viewport.
    pub headings: Vec<Heading>,
    /// The grid lines' x, in content points.
    pub grid: Vec<f32>,
    /// The weekend bands. Only the week zoom has any.
    pub weekends: Vec<Band>,
    /// Today's line, when today is in the range.
    pub today_x: Option<f32>,
    /// Blocker lines whose two ends are visible.
    pub blocks: Vec<Block>,
    /// Blocker markers whose other end is not visible.
    pub markers: Vec<Marker>,
    /// How wide the whole date lane is, in points. TSX clamps its scroll offset with it.
    pub content_width: f32,
    /// The first row this frame draws.
    pub first_row: u32,
    /// How many rows it draws.
    pub row_count: u32,
    /// The selected row, when it is visible: the lane marks it.
    pub selected_row: Option<u32>,
    /// The zoom this frame was drawn at.
    pub zoom: String,
    /// One line for the probe's status text, built from the data.
    pub summary: String,
}

/// Everything a frame needs. The open rows are the ones the last `rows` call flattened.
pub struct View<'a> {
    /// The zoom.
    pub zoom: Zoom,
    /// The first open row near the viewport.
    pub first_row: usize,
    /// How many rows to draw from there.
    pub row_count: usize,
    /// The horizontal scroll offset, in points.
    pub offset: f32,
    /// The date lane's width, in points.
    pub width: f32,
    /// Whether every visible row's blocker lines show, not only the selected issue's.
    pub show_all_blockers: bool,
    /// The selected issue's index, if one is selected.
    pub selected: Option<usize>,
    /// The fixed today.
    pub today: Day,
    /// The first day of the range.
    pub first_day: Day,
    /// How many days the range holds.
    pub days: i32,
    /// What each issue shows.
    pub displays: &'a [Display],
    /// The saved issues.
    pub issues: &'a [Issue],
    /// The blocker links.
    pub links: &'a Links,
    /// The open rows, as issue indexes.
    pub open_rows: &'a [usize],
    /// Where each issue is among the open rows, or `u32::MAX` when it is closed.
    pub open_pos: &'a [u32],
}

impl View<'_> {
    fn points_per_day(&self) -> f32 {
        self.zoom.points_per_day()
    }

    /// The x of a day's first point, in content points.
    fn day_x(&self, day: Day) -> f32 {
        (day.days() - self.first_day.days()) as f32 * self.points_per_day()
    }

    /// The x just past a day's last point.
    fn day_end_x(&self, day: Day) -> f32 {
        self.day_x(day.next())
    }

    /// The visible day numbers, with one day of margin on each side.
    fn visible_days(&self) -> (i32, i32) {
        let ppd = self.points_per_day();
        let first = (self.offset / ppd).floor() as i32 - 1;
        let last = ((self.offset + self.width.max(1.0)) / ppd).ceil() as i32 + 1;
        let last_day = self.days - 1;
        (first.clamp(0, last_day), last.clamp(0, last_day))
    }

    /// The open row a visible issue is on, or nothing when it is closed or off screen.
    fn visible_row(&self, issue: usize, first: usize, last: usize) -> Option<u32> {
        let at = self.open_pos.get(issue).copied().unwrap_or(u32::MAX);
        let at = at as usize;
        (at != u32::MAX as usize && at >= first && at < last).then_some(at as u32)
    }

    /// The first day an issue covers, in content points.
    fn begin_x(&self, issue: usize) -> Option<f32> {
        self.displays[issue].begin().map(|day| self.day_x(day))
    }

    /// The point just past the last day an issue covers.
    fn end_x(&self, issue: usize) -> Option<f32> {
        self.displays[issue].end().map(|day| self.day_end_x(day))
    }
}

/// Builds the frame.
pub fn frame(view: &View) -> Frame {
    let ppd = view.points_per_day();
    let content_width = view.days as f32 * ppd;
    let (first_day, last_day) = view.visible_days();
    let total = view.open_rows.len();
    let first = view.first_row.min(total);
    let last = (first + view.row_count).min(total);
    let selected_row = view
        .selected
        .and_then(|issue| view.visible_row(issue, first, last));

    let rows = (first..last)
        .map(|row| draw_row(row, view))
        .collect::<Vec<_>>();

    let mut headings = Vec::new();
    let mut grid = Vec::new();
    let mut cell = view.zoom.cell_start(view.first_day.add(first_day));
    let limit = view.first_day.add(last_day);
    while cell <= limit {
        let next = view.zoom.next_cell(cell);
        if next <= cell {
            break;
        }
        let x = view.day_x(cell);
        grid.push(x);
        headings.push(Heading {
            x,
            width: (next.days() - cell.days()) as f32 * ppd,
            label: label(view.zoom, cell),
        });
        cell = next;
    }

    let weekends = if view.zoom == Zoom::Week {
        weekend_bands(view, first_day, last_day)
    } else {
        Vec::new()
    };

    let today_x = (view.today >= view.first_day
        && view.today.days() < view.first_day.days() + view.days)
        .then(|| view.day_x(view.today) + ppd * 0.5);

    let (blocks, markers) = blockers(view, first, last);

    let selected_key = view
        .selected
        .and_then(|issue| view.issues.get(issue))
        .map_or("none", |issue| issue.key.as_str());
    let summary = format!(
        "{} rows, {} visible, {} zoom, offset {}, selected {}",
        total,
        last - first,
        view.zoom.name(),
        view.offset.round() as i64,
        selected_key
    );

    Frame {
        rows,
        headings,
        grid,
        weekends,
        today_x,
        blocks,
        markers,
        content_width,
        first_row: first as u32,
        row_count: (last - first) as u32,
        selected_row,
        zoom: view.zoom.name().to_owned(),
        summary,
    }
}

/// One row's lane drawing.
fn draw_row(row: usize, view: &View) -> DrawRow {
    let issue_index = view.open_rows[row];
    let display = &view.displays[issue_index];
    let issue = &view.issues[issue_index];
    let done = issue.status_category == StatusCategory::Done;
    let overdue = display.overdue(view.today, done);
    let outside = display.children_outside;
    let mut drawing = DrawRow {
        index: row as u32,
        id: issue.id.clone(),
        status_category: issue.status_category.name().to_owned(),
        kind: "none".to_owned(),
        x: 0.0,
        width: 0.0,
        text: String::new(),
        warning: false,
        overdue,
        calculated: false,
        outside,
    };
    if let Some((start, due)) = display.invalid() {
        drawing.kind = "invalid".to_owned();
        drawing.warning = true;
        drawing.text = format!(
            "Start after due: {} is after {}",
            start.format(),
            due.format()
        );
    } else if let (Some(start), Some(due)) = (display.start, display.due) {
        drawing.kind = "bar".to_owned();
        drawing.x = view.day_x(start);
        drawing.width = (start.until(due) + 1) as f32 * view.points_per_day();
    } else if let Some(due) = display.due {
        drawing.kind = "due".to_owned();
        drawing.x = view.day_x(due) + view.points_per_day() * 0.5;
    } else if let Some(start) = display.start {
        drawing.kind = "start".to_owned();
        drawing.x = view.day_x(start);
    } else if let Some((begin, end)) = display.calculated {
        drawing.kind = "calculated".to_owned();
        drawing.calculated = true;
        drawing.x = view.day_x(begin);
        drawing.width = (begin.until(end) + 1) as f32 * view.points_per_day();
    } else {
        drawing.text = "No dates".to_owned();
    }
    drawing
}

/// One weekend band per run of weekend days. Only the week zoom shows them.
fn weekend_bands(view: &View, first_day: i32, last_day: i32) -> Vec<Band> {
    let mut bands = Vec::new();
    let mut run: Option<(i32, i32)> = None;
    for offset in first_day..=last_day {
        let day = view.first_day.add(offset);
        if day.is_weekend() {
            run = Some(match run {
                Some((start, end)) => (start, end + 1),
                None => (offset, offset + 1),
            });
        } else if let Some((start, end)) = run.take() {
            bands.push(band(view, start, end));
        }
    }
    if let Some((start, end)) = run {
        bands.push(band(view, start, end));
    }
    bands
}

fn band(view: &View, start: i32, end: i32) -> Band {
    Band {
        x: start as f32 * view.points_per_day(),
        width: (end - start) as f32 * view.points_per_day(),
    }
}

/// The heading text of a cell, written from the data.
fn label(zoom: Zoom, day: Day) -> String {
    let (year, month, day_of_month) = day.ymd();
    let name = MONTHS[(month - 1) as usize];
    match zoom {
        Zoom::Week => format!("{day_of_month} {name}"),
        Zoom::Month if month == 1 => format!("{name} {year}"),
        Zoom::Month => name.to_owned(),
        Zoom::Quarter => format!("Q{} {year}", day.quarter()),
    }
}

/// The blocker lines and markers of the visible rows. The lines of the selected issue show by
/// default; `show_all_blockers` adds every visible row's.
fn blockers(view: &View, first: usize, last: usize) -> (Vec<Block>, Vec<Marker>) {
    let mut blocks = Vec::new();
    let mut markers = Vec::new();
    let mut seen: HashSet<u32> = HashSet::new();
    let fallback_x = view.offset + 8.0;
    for row in first..last {
        let issue = view.open_rows[row];
        for &link in view.links.of(issue) {
            if !seen.insert(link) {
                continue;
            }
            let Some(&(blocker, blocked)) = view.links.pairs.get(link as usize) else {
                continue;
            };
            if !view.show_all_blockers
                && view.selected != Some(blocker)
                && view.selected != Some(blocked)
            {
                continue;
            }
            let blocker_row = view.visible_row(blocker, first, last);
            let blocked_row = view.visible_row(blocked, first, last);
            match (blocker_row, blocked_row) {
                (Some(from_row), Some(to_row)) => {
                    match (view.end_x(blocker), view.begin_x(blocked)) {
                        (Some(from_x), Some(to_x)) => blocks.push(Block {
                            from_row,
                            to_row,
                            from_x,
                            to_x,
                            from_key: view.issues[blocker].key.clone(),
                            to_key: view.issues[blocked].key.clone(),
                        }),
                        // One end has no dates: a marker at the end that has them, or at the
                        // visible edge of the lane.
                        (from_x, to_x) => {
                            let (row, other) = match (from_x, to_x) {
                                (Some(_), None) => (from_row, blocked),
                                (None, Some(_)) => (to_row, blocker),
                                (None, None) => (from_row, blocked),
                                (Some(_), Some(_)) => unreachable!("both ends have dates"),
                            };
                            let x = from_x.or(to_x).unwrap_or(fallback_x);
                            markers.push(Marker {
                                row,
                                x,
                                key: view.issues[other].key.clone(),
                            });
                        }
                    }
                }
                (Some(row), None) => markers.push(Marker {
                    row,
                    x: view.end_x(blocker).unwrap_or(fallback_x),
                    key: view.issues[blocked].key.clone(),
                }),
                (None, Some(row)) => markers.push(Marker {
                    row,
                    x: view.begin_x(blocked).unwrap_or(fallback_x),
                    key: view.issues[blocker].key.clone(),
                }),
                (None, None) => {}
            }
        }
    }
    (blocks, markers)
}
