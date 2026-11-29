//! What each row of the timeline shows (docs/timeline.md, "What each row shows").
//!
//! A row shows its own dates when it has any. A parent with no dates of its own shows the range
//! of all its saved descendants (closed and filtered-out ones included), and only then. A start
//! after its due date is a warning and no bar. A descendant outside a parent's own dates sets a
//! marker and never changes anyone's dates.
//!
//! Everything here is linear in the issues and their child links. The walk is iterative, so a
//! deep tree cannot overflow the stack, and a loop of parents stops at the first issue that was
//! already reached.

use crate::day::Day;
use crate::timeline::TimelineIssue;
use crate::views::StatusKind;

/// What a row draws in the date lane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// A solid bar from the start to the end of the due day.
    Bar,
    /// A diamond on the due day: the issue has a due date and no start date.
    DueOnly,
    /// A marker on the start day: the issue has a start date and no due date.
    StartOnly,
    /// A bracket over the range of the saved descendants: the issue has no dates of its own.
    Calculated,
    /// `No dates`.
    NoDates,
    /// A start after its due date: a warning with both dates, and no bar.
    Invalid,
}

/// The dates one row shows, and whether anything is wrong with them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Display {
    /// The issue's own start day, if it has one.
    pub start: Option<Day>,
    /// The issue's own due day, if it has one.
    pub due: Option<Day>,
    /// The range of the saved descendants, only when the issue has no dates of its own.
    pub calculated: Option<(Day, Day)>,
    /// True if a saved descendant has a date outside this issue's own dates.
    pub outside: bool,
    /// What the row draws.
    pub shape: Shape,
}

impl Display {
    /// True if the issue has a start or a due date of its own. A calculated range is not one.
    pub fn has_own(self) -> bool {
        self.start.is_some() || self.due.is_some()
    }

    /// The start and due day when the start is after the due day.
    pub fn invalid(self) -> Option<(Day, Day)> {
        match (self.start, self.due) {
            (Some(start), Some(due)) if start > due => Some((start, due)),
            _ => None,
        }
    }

    /// The issue's own dates as one range, or a single day for one date. A start after its due
    /// date is invalid and covers no days at all.
    pub fn own_span(self) -> Option<(Day, Day)> {
        match (self.start, self.due) {
            (Some(start), Some(due)) if start <= due => Some((start, due)),
            (Some(day), None) | (None, Some(day)) => Some((day, day)),
            _ => None,
        }
    }

    /// The days the row covers: its own dates, or else its calculated range.
    pub fn span(self) -> Option<(Day, Day)> {
        self.own_span().or(self.calculated)
    }

    /// The first day the row covers.
    pub fn begin(self) -> Option<Day> {
        self.span().map(|(begin, _)| begin)
    }

    /// The last day the row covers. A bar includes this whole day.
    pub fn end(self) -> Option<Day> {
        self.span().map(|(_, end)| end)
    }

    /// True if the issue is late: it is known to be open, and its due day is before `today`. An
    /// unknown status is not known to be open, so it is never late.
    pub fn overdue(self, today: Day, known_open: bool) -> bool {
        known_open && self.due.is_some_and(|due| due < today)
    }
}

/// The color of a bar, which follows Jira's status category.
pub fn status_kind(category: Option<&str>) -> StatusKind {
    crate::views::text::status_kind(category)
}

/// True if the issue is known to be open: it is not marked done, and its status category is a
/// known open one. The rule is [`crate::blockers::end_state_of`], which is not copied here.
pub fn known_open(issue: &TimelineIssue) -> bool {
    !issue.done
        && crate::blockers::end_state_of(issue.status_category.as_deref())
            == crate::blockers::EndState::Open
}

/// The smallest range that covers both.
fn union(current: Option<(Day, Day)>, other: (Day, Day)) -> (Day, Day) {
    match current {
        Some((begin, end)) => (begin.min(other.0), end.max(other.1)),
        None => other,
    }
}

/// The issues in the order a walk down the tree reaches them: a root, then its children, and so
/// on. A loop of parents is cut where the walk first meets an issue again, so every issue appears
/// exactly once. Iterative: a deep tree cannot overflow the stack.
fn walk_order(issues: &[TimelineIssue], children: &[Vec<usize>]) -> Vec<usize> {
    let total = issues.len();
    let kids = |at: usize| children.get(at).map_or(&[][..], Vec::as_slice);
    let mut is_child = vec![false; total];
    for at in 0..total {
        for &kid in kids(at) {
            if kid < total && kid != at {
                is_child[kid] = true;
            }
        }
    }
    // Roots first; what is left after them is only reachable through a loop.
    let roots = (0..total).filter(|&at| !is_child[at]);
    let rest = (0..total).filter(|&at| is_child[at]);
    let mut seen = vec![false; total];
    let mut order = Vec::with_capacity(total);
    let mut stack: Vec<usize> = Vec::new();
    for start in roots.chain(rest) {
        stack.push(start);
        while let Some(at) = stack.pop() {
            if at >= total || seen[at] {
                continue;
            }
            seen[at] = true;
            order.push(at);
            stack.extend(kids(at).iter().rev().copied());
        }
    }
    order
}

/// Works out what every issue shows, from its own dates and its saved descendants.
///
/// `children[i]` lists the saved children of issue `i`; an index that is not an issue, or an
/// issue that points to itself, is ignored. Children that lie in a loop are kept once, and no
/// issue is counted twice.
pub fn build_displays(issues: &[TimelineIssue], children: &[Vec<usize>]) -> Vec<Display> {
    let total = issues.len();
    let kids = |at: usize| children.get(at).map_or(&[][..], Vec::as_slice);
    let own: Vec<Option<(Day, Day)>> = issues
        .iter()
        .map(|issue| match (issue.start, issue.due) {
            (Some(start), Some(due)) if start <= due => Some((start, due)),
            (Some(day), None) | (None, Some(day)) => Some((day, day)),
            _ => None,
        })
        .collect();
    let order = walk_order(issues, children);
    // `subtree` covers the own dates of an issue and all its saved descendants, with an invalid
    // pair ignored. A parent with no dates of its own gets the union of its children's subtrees,
    // so a child with dates of its own cannot hide the dates below it. It is made from the
    // children up, in the same pass and from the same totals as the outside check.
    let mut subtree = own.clone();
    let mut resolved = vec![false; total];
    let mut outside = vec![false; total];
    for &at in order.iter().rev() {
        let mut child_dates: Option<(Day, Day)> = None;
        for &kid in kids(at) {
            if kid >= total || kid == at || !resolved[kid] {
                continue;
            }
            if let Some(range) = subtree[kid] {
                child_dates = Some(union(child_dates, range));
            }
        }
        subtree[at] = match (own[at], child_dates) {
            (Some(mine), Some(below)) => Some(union(Some(mine), below)),
            (mine, below) => mine.or(below),
        };
        if let (Some((begin, end)), Some((low, high))) = (own[at], child_dates) {
            outside[at] = low < begin || high > end;
        }
        resolved[at] = true;
    }
    (0..total)
        .map(|at| {
            // A row that has any date of its own never shows a calculated range, not even an
            // invalid pair: its own dates come first. An invalid pair is ignored as a
            // descendant, but its own children still count.
            let has_own = issues[at].start.is_some() || issues[at].due.is_some();
            let calculated = if has_own { None } else { subtree[at] };
            let shape = match (issues[at].start, issues[at].due, calculated) {
                (Some(start), Some(due), _) if start > due => Shape::Invalid,
                (Some(_), Some(_), _) => Shape::Bar,
                (Some(_), None, _) => Shape::StartOnly,
                (None, Some(_), _) => Shape::DueOnly,
                (None, None, Some(_)) => Shape::Calculated,
                (None, None, None) => Shape::NoDates,
            };
            Display {
                start: issues[at].start,
                due: issues[at].due,
                calculated,
                outside: outside[at],
                shape,
            }
        })
        .collect()
}

#[cfg(test)]
#[path = "display_tests.rs"]
mod tests;
