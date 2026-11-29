//! The three zoom levels: week, month and quarter.
//!
//! Each level has a fixed number of points per day, so the same date is at the same place
//! whatever the width of the lane. The date headings and the grid lines use the first day of the
//! week (Monday), the month or the quarter.

use crate::day::Day;

/// The months of a heading, in order.
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// What a heading cell holds at each zoom level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Zoom {
    /// One week per cell: the most detailed level.
    Week,
    /// One month per cell. The timeline starts here.
    Month,
    /// One quarter per cell: the least detailed level.
    Quarter,
}

/// How many points one day takes, from the most detailed level to the least (f64, so that a wide
/// range keeps exact positions).
pub const POINTS_PER_DAY: [f64; 3] = [24.0, 8.0, 3.0];

impl Zoom {
    /// The three levels, from the most detailed to the least.
    pub const ALL: [Zoom; 3] = [Zoom::Week, Zoom::Month, Zoom::Quarter];

    /// The name that TSX and the saved view use.
    pub fn name(self) -> &'static str {
        match self {
            Zoom::Week => "week",
            Zoom::Month => "month",
            Zoom::Quarter => "quarter",
        }
    }

    /// The level with that name, if any.
    pub fn parse(name: &str) -> Option<Zoom> {
        match name {
            "week" => Some(Zoom::Week),
            "month" => Some(Zoom::Month),
            "quarter" => Some(Zoom::Quarter),
            _ => None,
        }
    }

    /// The fixed number of points one day takes at this level.
    pub fn points_per_day(self) -> f64 {
        match self {
            Zoom::Week => POINTS_PER_DAY[0],
            Zoom::Month => POINTS_PER_DAY[1],
            Zoom::Quarter => POINTS_PER_DAY[2],
        }
    }

    /// The next level in, or this level at the most detailed one.
    pub fn inward(self) -> Zoom {
        match self {
            Zoom::Quarter => Zoom::Month,
            Zoom::Week | Zoom::Month => Zoom::Week,
        }
    }

    /// The next level out, or this level at the least detailed one.
    pub fn outward(self) -> Zoom {
        match self {
            Zoom::Week => Zoom::Month,
            Zoom::Month | Zoom::Quarter => Zoom::Quarter,
        }
    }

    /// The first day of the heading cell that `day` is in: a Monday, the first of the month or
    /// the first day of the quarter.
    pub fn cell_start(self, day: Day) -> Day {
        match self {
            Zoom::Week => day.add_days(-i32::from(day.weekday())),
            Zoom::Month => day.month_start(),
            Zoom::Quarter => day.quarter_start(),
        }
    }

    /// The first day of the cell after the one `day` is in. It is always later than the cell's
    /// own first day, so a walk over cells always ends.
    pub fn next_cell(self, day: Day) -> Day {
        let start = self.cell_start(day);
        match self {
            Zoom::Week => start.add_days(7),
            Zoom::Month => start.month_start_after(1),
            Zoom::Quarter => start.month_start_after(3),
        }
    }

    /// The heading text of the cell that starts on `day`. `this_year` is the current year: a date
    /// in another year says its year.
    pub fn label(self, day: Day, this_year: i32) -> String {
        let name = MONTHS
            .get(usize::from(day.month).saturating_sub(1))
            .copied()
            .unwrap_or("");
        let other_year = day.year != this_year;
        match self {
            Zoom::Week => {
                if other_year {
                    format!("{} {name} {}", day.day, day.year)
                } else {
                    format!("{} {name}", day.day)
                }
            }
            Zoom::Month => {
                if day.month == 1 || other_year {
                    format!("{name} {}", day.year)
                } else {
                    name.to_owned()
                }
            }
            Zoom::Quarter => format!("Q{} {}", day.quarter(), day.year),
        }
    }
}

#[cfg(test)]
#[path = "zoom_tests.rs"]
mod tests;
