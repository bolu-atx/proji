//! The three zoom levels and the day cells their headings and grid lines use.

use crate::day::Day;

/// How much of the 5 years fits on screen: a week, a month or a quarter per cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zoom {
    /// One week per heading cell, the most detailed level.
    Week,
    /// One month per heading cell. The probe starts here.
    Month,
    /// One quarter per heading cell, the least detailed level.
    Quarter,
}

impl Zoom {
    /// The name TSX and the toolbar use: `week`, `month` or `quarter`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Week => "week",
            Self::Month => "month",
            Self::Quarter => "quarter",
        }
    }

    /// The zoom with that name, or nothing.
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "week" => Some(Self::Week),
            "month" => Some(Self::Month),
            "quarter" => Some(Self::Quarter),
            _ => None,
        }
    }

    /// How many points one day takes at this zoom.
    pub fn points_per_day(self) -> f32 {
        match self {
            Self::Week => 24.0,
            Self::Month => 8.0,
            Self::Quarter => 3.0,
        }
    }

    /// The next level in, or this one at the most detailed level.
    pub fn inward(self) -> Self {
        match self {
            Self::Quarter => Self::Month,
            Self::Week | Self::Month => Self::Week,
        }
    }

    /// The next level out, or this one at the least detailed level.
    pub fn outward(self) -> Self {
        match self {
            Self::Week => Self::Month,
            Self::Month | Self::Quarter => Self::Quarter,
        }
    }

    /// The first day of the heading cell that `day` is in: Monday, the first of the month or the
    /// first day of the quarter.
    pub fn cell_start(self, day: Day) -> Day {
        match self {
            Self::Week => day.add(-(day.weekday() as i32)),
            Self::Month => day.month_start(),
            Self::Quarter => day.quarter_start(),
        }
    }

    /// The first day of the cell after the one `day` is in.
    pub fn next_cell(self, day: Day) -> Day {
        let start = self.cell_start(day);
        match self {
            Self::Week => start.add(7),
            Self::Month => {
                let (year, month, _) = start.ymd();
                if month == 12 {
                    Day::from_ymd(year + 1, 1, 1).unwrap_or(start.add(31))
                } else {
                    Day::from_ymd(year, month + 1, 1).unwrap_or(start.add(31))
                }
            }
            Self::Quarter => {
                let (year, month, _) = start.ymd();
                Day::from_ymd(year, month + 3, 1).unwrap_or(start.add(92))
            }
        }
    }
}
