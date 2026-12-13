//! The words and dates of the rows. Rust writes every text that depends on data.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::issue::unknown;
use crate::views::blocks::Block;
use crate::views::load::Node;
use crate::views::{RowKind, StatusKind, ViewRow};

/// What dates need: the current year. A date in another year shows its year.
pub struct Ctx {
    /// The current year.
    pub year: i32,
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// The current year in UTC.
pub fn this_year() -> i32 {
    let days = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs() / 86_400).unwrap_or(0));
    year_of_days(days)
}

/// The year of a day counted from 1970-01-01 (Howard Hinnant's civil-date algorithm).
pub fn year_of_days(days: i64) -> i32 {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    i32::try_from(yoe + era * 400 + i64::from(month <= 2)).unwrap_or(2000)
}

/// `2026-11-28...` as `Nov 28`, or `Nov 28, 2025` in another year. Empty if it cannot be read.
pub fn date(stamp: Option<&str>, ctx: &Ctx) -> String {
    let Some(s) = stamp.filter(|s| s.len() >= 10) else {
        return String::new();
    };
    let field = |range: std::ops::Range<usize>| -> Option<u32> {
        let part = s.get(range)?;
        part.bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| part.parse().ok())?
    };
    let (Some(year), Some(month), Some(day)) = (field(0..4), field(5..7), field(8..10)) else {
        return String::new();
    };
    let Some(name) = usize::try_from(month)
        .ok()
        .and_then(|m| MONTHS.get(m.wrapping_sub(1)))
    else {
        return String::new();
    };
    if i64::from(year) == i64::from(ctx.year) {
        format!("{name} {day}")
    } else {
        format!("{name} {day}, {year}")
    }
}

/// `1 issue`, `5 issues`.
pub fn issues(count: usize) -> String {
    if count == 1 {
        "1 issue".to_owned()
    } else {
        format!("{count} issues")
    }
}

/// The icon of a status category.
pub fn status_kind(category: Option<&str>) -> StatusKind {
    match category {
        Some("new") => StatusKind::Todo,
        Some("indeterminate") => StatusKind::Progress,
        Some("done") => StatusKind::Done,
        _ => StatusKind::Unknown,
    }
}

/// The status name, or a word for none.
pub fn status_name(node: &Node) -> String {
    node.status_name
        .clone()
        .unwrap_or_else(|| "No status".to_owned())
}

/// The words after the title that a screen reader says.
pub struct Parts<'a> {
    pub dimmed: bool,
    pub warning: Option<&'a str>,
    pub count_tip: Option<&'a str>,
    pub parent_key: &'a str,
    /// The blocked, blocking and unknown markers of the issue.
    pub block: &'a Block,
}

/// One issue row. The caller sets the position fields.
pub fn issue_row(node: &Node, ctx: &Ctx, parts: &Parts<'_>, count_text: Option<String>) -> ViewRow {
    let status = status_name(node);
    let mut name = format!("{}, {}. Status: {status}.", node.key, node.summary);
    if !parts.parent_key.is_empty() {
        name.push_str(&format!(" Parent: {}.", parts.parent_key));
    }
    if let (Some(count), Some(tip)) = (&count_text, parts.count_tip) {
        name.push_str(&format!(" {count} done. {tip}"));
    }
    let labels_unknown = node.unknown & unknown::LABELS != 0;
    // A list that is not known is empty, or holds only what an open change adds.
    let list = node.labels.join(", ");
    let (labels_text, labels_note, spoken) = match (list.is_empty(), labels_unknown) {
        (true, false) => (String::new(), "", String::new()),
        (false, false) => (list.clone(), "", format!(" Labels: {list}.")),
        (true, true) => (
            "Unknown".to_owned(),
            "Labels unknown",
            " Labels not known.".to_owned(),
        ),
        (false, true) => (
            format!("{list}, others unknown"),
            "Other labels unknown",
            format!(" Labels: {list}. Other labels not known."),
        ),
    };
    name.push_str(&spoken);
    name.push_str(&parts.block.name_text());
    if parts.dimmed {
        name.push_str(" Shown only as a parent.");
    }
    if let Some(warning) = parts.warning {
        name.push_str(&format!(" {warning}."));
    }
    if let Some(pending) = &node.pending {
        name.push_str(&format!(" {pending}"));
    }
    let warning = match (parts.warning, &node.pending) {
        (Some(warning), Some(pending)) => Some(format!("{warning}. {pending}")),
        (Some(warning), None) => Some(warning.to_owned()),
        (None, pending) => pending.clone(),
    };
    let shown = fields(node, ctx);
    ViewRow {
        id: node.id.clone(),
        issue_id: node.id.clone(),
        kind: RowKind::Issue,
        level: 1,
        indent: 0,
        level_text: None,
        can_open: false,
        open: false,
        parent_row: None,
        first_child: None,
        key: node.key.clone(),
        title: node.summary.clone(),
        icon: true,
        status_kind: status_kind(node.status_category.as_deref()),
        status_name: status,
        labels: node.labels.iter().take(2).cloned().collect(),
        labels_text,
        labels_note: labels_note.to_owned(),
        assignee_text: shown.assignee,
        assignee_spoken: shown.assignee_spoken,
        due_column: shown.due_column,
        due_spoken: shown.due_spoken,
        date_text: date(node.created.as_deref(), ctx),
        updated_text: date(node.updated.as_deref(), ctx),
        due_text: shown.due,
        parent_key: parts.parent_key.to_owned(),
        list_parent: None,
        count_text,
        count_tip: parts.count_tip.map(str::to_owned),
        dimmed: parts.dimmed,
        warning,
        blocked: parts.block.blocked.clone(),
        blocked_unknown: parts.block.unknown.clone(),
        blocking: parts.block.blocking.clone(),
        below_blocked: None,
        pulls: crate::pull_mark::mark(node.pulls),
        name,
    }
}

/// The assignee column of a row whose assignee is not known.
const ASSIGNEE_UNKNOWN: &str = "Assignee unknown";

/// The assignee and due date of a row, as the columns draw them and as they are said.
struct Fields {
    assignee: String,
    assignee_spoken: String,
    due: String,
    due_column: String,
    due_spoken: String,
}

fn fields(node: &Node, ctx: &Ctx) -> Fields {
    let (assignee, assignee_spoken) = match (&node.assignee_name, &node.assignee_id) {
        _ if node.unknown & unknown::ASSIGNEE != 0 => (
            ASSIGNEE_UNKNOWN.to_owned(),
            "Assignee not known.".to_owned(),
        ),
        (Some(name), _) => (name.clone(), format!("Assignee: {name}.")),
        (None, Some(_)) => (
            ASSIGNEE_UNKNOWN.to_owned(),
            "Assignee not known.".to_owned(),
        ),
        (None, None) => ("Unassigned".to_owned(), "Unassigned.".to_owned()),
    };
    let day = date(node.due.as_deref(), ctx);
    let (due, due_column, due_spoken) = if !day.is_empty() {
        let column = format!("Due {day}");
        (day, column.clone(), format!("{column}."))
    } else if node.due.is_some() || node.unknown & unknown::DUE != 0 {
        (
            "Unknown".to_owned(),
            "Due unknown".to_owned(),
            "Due date not known.".to_owned(),
        )
    } else {
        (String::new(), String::new(), "No due date.".to_owned())
    };
    Fields {
        assignee,
        assignee_spoken,
        due,
        due_column,
        due_spoken,
    }
}

/// The tooltip of a done count.
pub const COUNT_TIP: &str =
    "Counts only the child issues that are saved. Old closed children may not be.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_year_of_a_day_counts_from_1970() {
        assert_eq!(year_of_days(0), 1970);
        assert_eq!(year_of_days(365), 1971);
        assert_eq!(year_of_days(20_453), 2025); // 2025-12-31
        assert_eq!(year_of_days(20_454), 2026); // 2026-01-01
        assert_eq!(year_of_days(20_818), 2026); // 2026-12-31
        assert_eq!(year_of_days(20_819), 2027); // 2027-01-01
    }

    #[test]
    fn dates_show_the_month_and_day_and_the_year_only_when_it_is_not_this_year() {
        let ctx = Ctx { year: 2026 };
        assert_eq!(date(Some("2026-11-28T10:00:00Z"), &ctx), "Nov 28");
        assert_eq!(date(Some("2025-01-05T10:00:00Z"), &ctx), "Jan 5, 2025");
        for bad in [
            None,
            Some(""),
            Some("2026-13-01"),
            Some("garbage-text"),
            Some("2026-00-10"),
        ] {
            assert_eq!(date(bad, &ctx), "");
        }
    }
}
