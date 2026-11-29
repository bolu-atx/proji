//! The words of the timeline. Rust writes every text that depends on data: the row texts, the
//! tooltips, the one accessible name of each row, and the notice about old closed issues.
//!
//! The accessible name is built from the data, never from the drawing, so a screen reader says
//! the same thing whatever the date lane shows.

use crate::day::Day;
use crate::timeline::TimelineIssue;
use crate::timeline::display::{self, Display};

/// The label of a range calculated from the saved descendants.
pub const CALCULATED_LABEL: &str = "Calculated from children";

/// What the label of a calculated range means. Old closed issues may be missing, so the range can
/// be too small.
pub const CALCULATED_TIP: &str = "Calculated from the saved children. Old closed issues may not be saved, so it can be incomplete.";

/// A row with no dates at all.
pub const NO_DATES: &str = "No dates";

/// The months of a date, in order.
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// A day as people read it: `Nov 30`, or `Nov 30, 2025` when it is not in `this_year`.
pub fn date_text(day: Day, this_year: i32) -> String {
    let name = MONTHS
        .get(usize::from(day.month).saturating_sub(1))
        .copied()
        .unwrap_or("");
    if day.year == this_year {
        format!("{name} {}", day.day)
    } else {
        format!("{name} {}, {}", day.day, day.year)
    }
}

/// `Closed issues older than 90 days are not included`, with the setting's number of days.
pub fn closed_notice(days: u32) -> String {
    if days == 1 {
        "Closed issues older than 1 day are not included".to_owned()
    } else {
        format!("Closed issues older than {days} days are not included")
    }
}

/// Everything one row says, for the row, its tooltips and its screen-reader name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowText {
    /// The issue key.
    pub key: String,
    /// The title.
    pub title: String,
    /// The level, from 1.
    pub level: u32,
    /// The status name.
    pub status: String,
    /// The start day as text, or empty.
    pub start_text: String,
    /// The due day as text, or empty.
    pub due_text: String,
    /// What to show beside a row that has no bar: `No dates`, the warning, or the calculated
    /// label. Empty for a bar, a diamond or a start marker.
    pub text: String,
    /// A problem with the dates, such as a start after its due day.
    pub warning: Option<String>,
    /// True when the row shows a range calculated from its saved descendants.
    pub calculated: bool,
    /// The calculated range as text, with its label.
    pub calculated_text: Option<String>,
    /// What a calculated range may miss.
    pub calculated_tip: Option<String>,
    /// True when the issue is known to be open and its due day is before today.
    pub overdue: bool,
    /// True when a saved descendant has a date outside the issue's own dates.
    pub outside: bool,
    /// The one name a screen reader says for this row.
    pub name: String,
}

/// The warning of a start after its due day, with both dates.
fn invalid_warning(start: Day, due: Day, this_year: i32) -> String {
    format!(
        "Start after due: {} is after {}",
        date_text(start, this_year),
        date_text(due, this_year)
    )
}

/// Makes the text of one row. `today` is the current day, for the overdue rule; the year of
/// `today` decides whether a date says its year.
pub fn row_text(issue: &TimelineIssue, display: &Display, today: Day) -> RowText {
    let this_year = today.year;
    let warning = display
        .invalid()
        .map(|(start, due)| invalid_warning(start, due, this_year));
    let calculated_text = display.calculated.map(|(begin, end)| {
        format!(
            "{CALCULATED_LABEL}: {} to {}",
            date_text(begin, this_year),
            date_text(end, this_year)
        )
    });
    let text = match display.shape {
        display::Shape::Bar
        | display::Shape::DueOnly
        | display::Shape::StartOnly
        | display::Shape::Calculated => calculated_text.clone().unwrap_or_default(),
        display::Shape::NoDates => NO_DATES.to_owned(),
        display::Shape::Invalid => warning.clone().unwrap_or_default(),
    };
    let overdue = display.overdue(today, display::known_open(issue));
    let mut name = format!(
        "{} {}, level {}, {}",
        issue.key, issue.title, issue.level, issue.status_name
    );
    match display.invalid() {
        Some((start, due)) => {
            name.push_str(&format!(
                ", start after due: {} is after {}",
                date_text(start, this_year),
                date_text(due, this_year)
            ));
        }
        None => {
            if let Some(start) = display.start {
                name.push_str(&format!(", start {}", date_text(start, this_year)));
            }
            if let Some(due) = display.due {
                name.push_str(&format!(", due {}", date_text(due, this_year)));
            }
            if !display.has_own() {
                match display.calculated {
                    Some((begin, end)) => name.push_str(&format!(
                        ", calculated from children, {} to {}",
                        date_text(begin, this_year),
                        date_text(end, this_year)
                    )),
                    None => name.push_str(", no dates"),
                }
            }
        }
    }
    if display.calculated.is_some() {
        name.push_str(&format!(", {CALCULATED_TIP}"));
    }
    if display.outside {
        name.push_str(", a child is outside its dates");
    }
    if overdue {
        name.push_str(", overdue");
    }
    RowText {
        key: issue.key.clone(),
        title: issue.title.clone(),
        level: issue.level,
        status: issue.status_name.clone(),
        start_text: display
            .start
            .map(|day| date_text(day, this_year))
            .unwrap_or_default(),
        due_text: display
            .due
            .map(|day| date_text(day, this_year))
            .unwrap_or_default(),
        text,
        warning,
        calculated: display.calculated.is_some(),
        calculated_text,
        calculated_tip: display.calculated.map(|_| CALCULATED_TIP.to_owned()),
        overdue,
        outside: display.outside,
        name,
    }
}

#[cfg(test)]
#[path = "text_tests.rs"]
mod tests;
