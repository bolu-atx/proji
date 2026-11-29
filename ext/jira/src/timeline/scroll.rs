//! Scroll positions, saved as a date with a fraction instead of points.
//!
//! A point offset depends on the zoom and on the range, so it cannot be remembered. A date (a day
//! number with a fraction of a day) can: it works across sessions, zoom levels and a changed
//! range. The offset TSX scrolls to is derived from it.
//!
//! Every position is kept inside the range: from its first day to the last point where the lane
//! still covers the viewport.

use crate::day::Day;
use crate::timeline::range::Range;
use crate::timeline::zoom::Zoom;

/// How much of the viewport a pan moves: a part of its width, both ways.
pub const PAN_FRACTION: f64 = 0.8;

/// A date with a fraction of a day. The fraction is the part of that day at the left edge of the
/// viewport: `DatePosition::from_day(day).days()` is the day's number.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct DatePosition(f64);

impl DatePosition {
    /// A position from a day number with a fraction. It is rounded to the nearest second of a day,
    /// so that tiny floating-point errors do not make it wander.
    pub fn new(days: f64) -> DatePosition {
        if days.is_finite() {
            let rounded = (days * 86_400.0).round() / 86_400.0;
            DatePosition(rounded)
        } else {
            DatePosition(0.0)
        }
    }

    /// A position at the first point of a day.
    pub fn from_day(day: Day) -> DatePosition {
        DatePosition(f64::from(day.days()))
    }

    /// A position at the middle of a day, where today's line and a point date sit.
    pub fn midday(day: Day) -> DatePosition {
        DatePosition(f64::from(day.days()) + 0.5)
    }

    /// The day number with its fraction, as it is saved.
    pub fn days(self) -> f64 {
        self.0
    }

    /// The day the position is in.
    pub fn day(self) -> Day {
        Day::from_days(
            self.0
                .floor()
                .clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32,
        )
    }
}

/// The zoom, the position and the width of the date lane that TSX draws.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Viewport {
    /// The zoom level.
    pub zoom: Zoom,
    /// The date at the left edge of the lane.
    pub position: DatePosition,
    /// The width of the lane, in points.
    pub width: f64,
}

/// A scroll position that TSX can use: the saved date, and the offset in points that follows from
/// it at this zoom and width.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollState {
    /// The date at the left edge. This is what gets saved.
    pub position: DatePosition,
    /// The horizontal offset to scroll to, in points.
    pub offset: f64,
    /// The zoom level this state was made for.
    pub zoom: Zoom,
}

/// The points one day takes.
fn points_per_day(zoom: Zoom) -> f64 {
    zoom.points_per_day()
}

/// The number of days the viewport covers, at least a tiny part of a day so that positions stay
/// finite.
fn width_days(zoom: Zoom, width: f64) -> f64 {
    (width.max(0.0) / points_per_day(zoom)).max(1.0 / 86_400.0)
}

/// The last position that still fills the viewport: the range's last day ends at the right edge.
/// When the range is narrower than the viewport, the only position is its first day.
fn max_position(range: Range, zoom: Zoom, width: f64) -> f64 {
    let last = f64::from(range.last.days()) + 1.0;
    let first = f64::from(range.first.days());
    (last - width_days(zoom, width)).max(first)
}

/// Keeps a position inside the range at this zoom and width.
pub fn clamp(position: DatePosition, range: Range, zoom: Zoom, width: f64) -> DatePosition {
    let first = f64::from(range.first.days());
    DatePosition::new(
        position
            .days()
            .clamp(first, max_position(range, zoom, width)),
    )
}

/// The offset in points of a position inside the range: 0 at the range's first day.
pub fn offset_of(position: DatePosition, range: Range, zoom: Zoom) -> f64 {
    (position.days() - f64::from(range.first.days())) * points_per_day(zoom)
}

/// The state TSX scrolls to for a position.
pub fn state(position: DatePosition, range: Range, zoom: Zoom, width: f64) -> ScrollState {
    let position = clamp(position, range, zoom, width);
    ScrollState {
        position,
        offset: offset_of(position, range, zoom),
        zoom,
    }
}

/// The zoom one step in or out. The date that was in the middle of the viewport stays there.
/// When the selected issue's dates are on screen, they stay where they are instead, so a zoom
/// never loses the selected row.
pub fn zoom_step(
    view: Viewport,
    range: Range,
    inward: bool,
    selected: Option<(Day, Day)>,
) -> ScrollState {
    let next = if inward {
        view.zoom.inward()
    } else {
        view.zoom.outward()
    };
    if next == view.zoom {
        return state(view.position, range, view.zoom, view.width);
    }
    let old_days = width_days(view.zoom, view.width);
    let left = view.position.days();
    let right = left + old_days;
    let selected_on_screen = selected.and_then(|(begin, end)| {
        let begin = f64::from(begin.days());
        let end = f64::from(end.days()) + 1.0;
        (begin >= left && end <= right).then_some((begin, end))
    });
    let (anchor, fraction) = match selected_on_screen {
        Some((begin, end)) if end > begin => {
            ((begin + end) / 2.0, ((begin + end) / 2.0 - left) / old_days)
        }
        _ => (left + old_days / 2.0, 0.5),
    };
    let new_days = width_days(next, view.width);
    let position = DatePosition::new(anchor - fraction * new_days);
    state(position, range, next, view.width)
}

/// The position that puts today in the middle of the viewport.
pub fn go_to_today(view: Viewport, range: Range, today: Day) -> ScrollState {
    let middle = DatePosition::midday(today).days();
    let half = width_days(view.zoom, view.width) / 2.0;
    state(
        DatePosition::new(middle - half),
        range,
        view.zoom,
        view.width,
    )
}

/// The position that shows these dates: in the middle when they fit, and from their first day
/// when they are wider than the viewport.
pub fn go_to_dates(view: Viewport, range: Range, dates: (Day, Day)) -> ScrollState {
    let first = dates.0.min(dates.1);
    let last = dates.0.max(dates.1);
    let begin = f64::from(first.days());
    let end = f64::from(last.days()) + 1.0;
    let wide = end - begin;
    let days = width_days(view.zoom, view.width);
    let position = if wide <= days {
        DatePosition::new((begin + end) / 2.0 - days / 2.0)
    } else {
        DatePosition::from_day(first)
    };
    state(position, range, view.zoom, view.width)
}

/// The position after moving by `fraction` of the viewport's width. A negative fraction goes to
/// earlier dates.
pub fn pan(view: Viewport, range: Range, fraction: f64) -> ScrollState {
    let days = width_days(view.zoom, view.width) * fraction;
    let position = DatePosition::new(view.position.days() + days);
    state(position, range, view.zoom, view.width)
}

#[cfg(test)]
#[path = "scroll_tests.rs"]
mod tests;
