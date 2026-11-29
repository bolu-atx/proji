//! The dates of the 5,000 saved issues, from a fixed seed, and what each row shows.

use proji_fixture::{Issue, StatusCategory};

use crate::day::Day;
use crate::rng::Rng;

/// The days the probe's dates span: 5 years, leap days included.
pub const RANGE_DAYS: i32 = 1_826;

/// How many days of the range come before the fixed today.
const DAYS_BEFORE_TODAY: i32 = 730;

/// The first day the probe shows dates on.
pub fn range_start(today: Day) -> Day {
    today.add(-DAYS_BEFORE_TODAY)
}

/// The two dates of one issue. Both are calendar days; a bar includes its due date.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dates {
    /// The start date, when the issue has one.
    pub start: Option<Day>,
    /// The due date, when the issue has one.
    pub due: Option<Day>,
}

/// What one issue shows in the timeline: its own dates, the range calculated from its saved
/// descendants when it has no dates of its own, and whether a descendant lies outside its dates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Display {
    /// The issue's own start date.
    pub start: Option<Day>,
    /// The issue's own due date.
    pub due: Option<Day>,
    /// The range of its saved descendants, when it has no dates of its own.
    pub calculated: Option<(Day, Day)>,
    /// Whether a saved descendant has a date outside the issue's own dates.
    pub children_outside: bool,
}

impl Display {
    /// Whether the issue has any date of its own.
    pub fn has_own(self) -> bool {
        self.start.is_some() || self.due.is_some()
    }

    /// A start after its due date. The row shows a warning and no bar.
    pub fn invalid(self) -> Option<(Day, Day)> {
        match (self.start, self.due) {
            (Some(start), Some(due)) if start > due => Some((start, due)),
            _ => None,
        }
    }

    /// The first day the row covers: its start date, else its due date, else the calculated range.
    pub fn begin(self) -> Option<Day> {
        self.start
            .or(self.due)
            .or(self.calculated.map(|(begin, _)| begin))
    }

    /// The last day the row covers: its due date, else its start date, else the calculated range.
    pub fn end(self) -> Option<Day> {
        self.due
            .or(self.start)
            .or(self.calculated.map(|(_, end)| end))
    }

    /// Whether the issue is late: it is not done and its due date is before today.
    pub fn overdue(self, today: Day, done: bool) -> bool {
        !done && self.due.is_some_and(|due| due < today)
    }
}

/// Makes the probe's dates for issues whose parents come first, then fixes a few cases so that
/// every display type is in the data. The same seed and the same today always give the same dates.
pub fn generate(issues: &[Issue], children: &[Vec<usize>], today: Day, seed: u64) -> Vec<Display> {
    let first = range_start(today);
    let mut dates = raw_dates(issues.len(), first, today, seed);
    force_every_kind(&mut dates, issues, children, first, today);
    displays(issues, children, &dates)
}

/// The dates the seed gives, before the forced cases.
fn raw_dates(count: usize, first: Day, today: Day, seed: u64) -> Vec<Dates> {
    let mut rng = Rng::new(seed);
    let mut dates = Vec::with_capacity(count);
    for index in 0..count {
        let begin = first.add(rng.below((RANGE_DAYS - 200) as usize) as i32);
        let length = rng.between(1, 120) as i32;
        let row = match index % 20 {
            // A bar of 1 to 120 days; its due date is included.
            0..=10 => Dates {
                start: Some(begin),
                due: Some(begin.add(length - 1)),
            },
            // A bar of exactly one day: its due date is its start date.
            18 => Dates {
                start: Some(begin),
                due: Some(begin),
            },
            // Due only: a diamond.
            11 | 12 => Dates {
                start: None,
                due: Some(begin),
            },
            // Start only: a marker with a fading line.
            13 | 14 => Dates {
                start: Some(begin),
                due: None,
            },
            // No dates.
            15 | 16 => Dates {
                start: None,
                due: None,
            },
            // Start after due: a warning and no bar.
            17 => Dates {
                start: Some(begin.add(100)),
                due: Some(begin.add(100 - rng.between(2, 20) as i32)),
            },
            // A bar that ended before today, to make some rows late.
            _ => {
                let due = today.add(-(rng.between(1, 90) as i32));
                Dates {
                    start: Some(due.add(-(rng.between(1, 120) as i32))),
                    due: Some(due),
                }
            }
        };
        dates.push(row);
    }
    dates
}

/// Pins one of each case the timeline must draw, so a test does not depend on luck: a calculated
/// parent (the largest one), a descendant outside its parent's dates, and an overdue issue.
fn force_every_kind(
    dates: &mut [Dates],
    issues: &[Issue],
    children: &[Vec<usize>],
    first: Day,
    today: Day,
) {
    if dates.is_empty() {
        return;
    }
    // Issue 0 is `APP-100`: it has children, and its calculated range covers them.
    dates[0] = Dates {
        start: None,
        due: None,
    };
    // Issue 1 has its own dates; one of its children dates lies outside them.
    if dates.len() > 1 && children.get(1).is_some_and(|kids| !kids.is_empty()) {
        dates[1] = Dates {
            start: Some(first.add(200)),
            due: Some(first.add(230)),
        };
        if let Some(child) = children[1].iter().copied().find(|at| *at != 1) {
            dates[child] = Dates {
                start: Some(first.add(100)),
                due: Some(first.add(105)),
            };
        }
    }
    // A late issue that is not done, if the fixture gives one.
    if let Some(index) = issues
        .iter()
        .enumerate()
        .skip(2)
        .find(|(_, issue)| issue.status_category != StatusCategory::Done)
        .map(|(index, _)| index)
    {
        let due = today.add(-5);
        dates[index] = Dates {
            start: Some(due.add(-30)),
            due: Some(due),
        };
    }
}

/// What each issue shows, from the tree: calculated ranges and descendants outside them are worked
/// out once, bottom up. `proji-fixture` puts a parent before its children.
pub fn displays(issues: &[Issue], children: &[Vec<usize>], dates: &[Dates]) -> Vec<Display> {
    let count = issues.len();
    let own: Vec<Option<(Day, Day)>> = dates.iter().map(own_range).collect();
    let mut calculated = vec![None; count];
    let mut effective = own.clone();
    // `effective` of every child is ready before its parent: children come later in the fixture.
    for index in (0..count).rev() {
        if own[index].is_some() {
            continue;
        }
        let mut range: Option<(Day, Day)> = None;
        for child in &children[index] {
            if let Some((begin, end)) = effective[*child] {
                range = Some(union(range, (begin, end)));
            }
        }
        calculated[index] = range;
        effective[index] = range;
    }
    // Every own date in each issue's subtree, and whether one lies outside the issue's own dates.
    let mut subtree = vec![None; count];
    let mut children_outside = vec![false; count];
    for index in (0..count).rev() {
        let mut descendant: Option<(Day, Day)> = None;
        for child in &children[index] {
            if let Some(range) = subtree[*child] {
                descendant = Some(union(descendant, range));
            }
        }
        subtree[index] = match (own[index], descendant) {
            (Some(range), Some(descendant)) => Some(union(Some(range), descendant)),
            (range, descendant) => range.or(descendant),
        };
        if let (Some((begin, end)), Some((low, high))) = (own[index], descendant) {
            children_outside[index] = low < begin || high > end;
        }
    }
    (0..count)
        .map(|index| Display {
            start: dates[index].start,
            due: dates[index].due,
            calculated: calculated[index],
            children_outside: children_outside[index],
        })
        .collect()
}

/// The days an issue's own dates cover. A start after its due date is invalid and covers none; a
/// single date covers that one day.
fn own_range(dates: &Dates) -> Option<(Day, Day)> {
    match (dates.start, dates.due) {
        (Some(start), Some(due)) if start <= due => Some((start, due)),
        (Some(start), None) => Some((start, start)),
        (None, Some(due)) => Some((due, due)),
        _ => None,
    }
}

/// The smallest range that covers both.
fn union(current: Option<(Day, Day)>, other: (Day, Day)) -> (Day, Day) {
    match current {
        Some((begin, end)) => (begin.min(other.0), end.max(other.1)),
        None => other,
    }
}
