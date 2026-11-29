//! The date range the timeline draws.
//!
//! The range covers every dated issue and today, with a margin, and is at least a few months
//! long. A single odd date, such as year 2999, must not stretch it: dates are limited to a sensible
//! number of years around today, and a row whose dates are outside the range gets a marker with
//! text instead of a made-up place.

use crate::day::Day;
use crate::timeline::display::Display;
use crate::timeline::text::date_text;

/// The days added on each side of the dated issues, so that bars do not touch the edge.
pub const MARGIN_DAYS: i32 = 14;

/// The shortest range, in days: about four months, so the view never looks empty.
pub const MIN_RANGE_DAYS: i32 = 120;

/// How many years on each side of today a date may stretch the range.
pub const MAX_YEARS: i32 = 10;

/// The whole range in days, with room for leap years.
pub const MAX_RANGE_DAYS: i32 = 366 * MAX_YEARS * 2 + 1;

/// A first and a last day, both drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range {
    /// The first day the date lane draws.
    pub first: Day,
    /// The last day it draws, included.
    pub last: Day,
}

impl Range {
    /// How many days the range holds, at least one.
    pub fn days(self) -> i32 {
        self.last
            .days()
            .saturating_sub(self.first.days())
            .saturating_add(1)
            .max(1)
    }

    /// True if the day is drawn.
    pub fn contains(self, day: Day) -> bool {
        day >= self.first && day <= self.last
    }
}

/// Which end of the drawn range a row's dates are past.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangeSide {
    /// The dates are after the drawn range.
    After,
    /// The dates are before the drawn range.
    Before,
    /// There are dates on both sides of it.
    Both,
}

/// Why a row has no place in the date lane, with the text to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RangeMarker {
    /// Which end the dates are past.
    pub side: RangeSide,
    /// The sentence for the tooltip and the row.
    pub text: String,
}

/// The range that covers every dated issue and today, with the margin and the minimum length.
///
/// Each issue's first and last day is clamped to `MAX_YEARS` around today, so one issue in year
/// 2999 adds at most the limit. Calculated ranges count too, because they are drawn.
pub fn of(displays: &[Display], today: Day) -> Range {
    let low_limit = today.add_days(-(MAX_RANGE_DAYS / 2));
    let high_limit = today.add_days(MAX_RANGE_DAYS / 2);
    let mut low = today.days();
    let mut high = today.days();
    for display in displays {
        for day in [display.begin(), display.end()].into_iter().flatten() {
            let day = day.days().clamp(low_limit.days(), high_limit.days());
            low = low.min(day);
            high = high.max(day);
        }
    }
    low = low.saturating_sub(MARGIN_DAYS);
    high = high.saturating_add(MARGIN_DAYS);
    if high.saturating_sub(low).saturating_add(1) < MIN_RANGE_DAYS {
        // Too little data: keep today in the middle of a few months.
        low = today.days() - MIN_RANGE_DAYS / 2;
        high = low + MIN_RANGE_DAYS - 1;
    }
    Range {
        first: Day::from_days(low),
        last: Day::from_days(high),
    }
}

/// The marker for a row with dates outside the range, or `None` when all its dates are drawn.
///
/// Only the first and last day of the row are compared: a bar that starts before the range is
/// marked even when it also ends inside it.
pub fn marker(display: Display, range: Range, this_year: i32) -> Option<RangeMarker> {
    let (begin, end) = display.span()?;
    let before = begin < range.first;
    let after = end > range.last;
    let side = match (before, after) {
        (true, true) => RangeSide::Both,
        (true, false) => RangeSide::Before,
        (false, true) => RangeSide::After,
        (false, false) => return None,
    };
    let text = match side {
        RangeSide::Before => format!(
            "Dates before the dates shown: starts on {}",
            date_text(begin, this_year)
        ),
        RangeSide::After => format!(
            "Dates after the dates shown: ends on {}",
            date_text(end, this_year)
        ),
        RangeSide::Both => format!(
            "Dates outside the dates shown: {} to {}",
            date_text(begin, this_year),
            date_text(end, this_year)
        ),
    };
    Some(RangeMarker { side, text })
}

#[cfg(test)]
#[path = "range_tests.rs"]
mod tests;
