//! The blocker lines and their markers (docs/timeline.md, "Blockers").
//!
//! Only the links over the visible rows are read, and only the selected issue's are drawn unless
//! every visible row's are asked for. A line goes from the end of the blocker's own dates to the
//! start of the blocked issue's.
//!
//! The rules come from [`crate::blockers`]: a link is a blocker only if
//! [`crate::blockers::is_blocker_type`] says so, the source blocks the target, and a date conflict
//! is [`crate::blockers::date_conflict`]. They are not copied here.
//!
//! When an end has no place, no position is made up: the marker names the other issue and says
//! why. The number of lines is capped, and the count that was left out is returned.

use std::collections::{HashMap, HashSet};

use crate::blockers::{self, DateConflict, LinkInput};
use crate::day::Day;
use crate::timeline::TimelineIssue;
use crate::timeline::display::Display;
use crate::timeline::range::Range;
use crate::timeline::rows::RowRef;

/// How many blocker lines one frame draws at most.
pub const MAX_LINES: usize = 200;

/// How many blocker markers one frame draws at most.
pub const MAX_MARKERS: usize = 200;

/// One blocker link, with both ends resolved to issues where they are known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkPair {
    /// Jira's link ID.
    pub id: String,
    /// The issue that blocks, as an index into the input issues.
    pub blocker: Option<usize>,
    /// The issue that is blocked, as an index into the input issues.
    pub blocked: Option<usize>,
    /// The blocker's key, or empty when the issue is not saved.
    pub blocker_key: String,
    /// The blocked issue's key, or empty when the issue is not saved.
    pub blocked_key: String,
    /// The blocker's data when it is not a saved issue: one from
    /// [`crate::timeline::TimelineInput::others`].
    pub blocker_other: Option<blockers::IssueInput>,
    /// The blocked issue's data when it is not a saved issue.
    pub blocked_other: Option<blockers::IssueInput>,
    /// The date conflict of the link, from [`blockers::date_conflict`]. `None` when an end is not
    /// known.
    pub conflict: Option<DateConflict>,
}

impl LinkPair {
    /// The blocker's key, or empty when it is not known.
    fn blocker_key(&self) -> &str {
        &self.blocker_key
    }

    /// The blocked issue's key, or empty when it is not known.
    fn blocked_key(&self) -> &str {
        &self.blocked_key
    }
}

/// A line between two visible rows.
#[derive(Debug, Clone, PartialEq)]
pub struct BlockerLine {
    /// The blocker's row, as a position in the drawn rows.
    pub from_row: u32,
    /// The blocked issue's row.
    pub to_row: u32,
    /// The end of the blocker's dates, in content points.
    pub from_x: f64,
    /// The start of the blocked issue's dates, in content points.
    pub to_x: f64,
    /// The blocker's key, for the tooltip.
    pub from_key: String,
    /// The blocked issue's key, for the tooltip.
    pub to_key: String,
    /// The link's date conflict, if any end is unknown.
    pub conflict: Option<DateConflict>,
}

/// Why a link has no line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkerReason {
    /// The other issue is closed, filtered out, or not saved.
    NotInRows,
    /// The other issue is in another project, so this timeline does not draw it.
    AnotherProject,
    /// The other issue has no dates, so the line has no end.
    NoDates,
    /// The other issue's dates are outside the dates the timeline draws.
    OutsideRange,
}

/// A marker on a visible row, for a link whose other end has no place.
#[derive(Debug, Clone, PartialEq)]
pub struct BlockerMarker {
    /// The visible row the marker sits on, as a position in the drawn rows.
    pub row: u32,
    /// Where to put it: the visible row's own date, or `None` when the row has no drawable date.
    pub x: Option<f64>,
    /// The key of the issue at the other end, or empty when it is not saved.
    pub key: String,
    /// Why there is no line.
    pub reason: MarkerReason,
    /// The sentence for the tooltip.
    pub text: String,
    /// The link's date conflict, from [`blockers::date_conflict`].
    pub conflict: Option<DateConflict>,
}

impl BlockerMarker {
    /// The sentence for a marker: `APP-9 is not in these rows`.
    fn sentence(key: &str, reason: MarkerReason) -> String {
        let other = if key.is_empty() {
            blockers::UNSAVED_ISSUE
        } else {
            key
        };
        match reason {
            MarkerReason::NotInRows => format!("{other} is not in these rows"),
            MarkerReason::AnotherProject => format!("{other} is in another project"),
            MarkerReason::NoDates => format!("No line to {other}: a date is missing"),
            MarkerReason::OutsideRange => {
                format!("No line to {other}: a date is outside the dates shown")
            }
        }
    }
}

/// The lines and the markers of one frame.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Lines {
    /// The lines between two visible rows.
    pub lines: Vec<BlockerLine>,
    /// The markers for links whose other end has no place.
    pub markers: Vec<BlockerMarker>,
    /// How many lines and markers were left out by the caps.
    pub left_out: u32,
}

/// What the lines need to know.
pub struct LinesQuery<'a> {
    /// The input issues.
    pub issues: &'a [TimelineIssue],
    /// What each issue shows.
    pub displays: &'a [Display],
    /// The blocker links, resolved once.
    pub pairs: &'a [LinkPair],
    /// For each issue, the links that touch it: the indexes into `pairs`.
    pub touching: &'a [Vec<u32>],
    /// The rows the timeline shows, in order.
    pub rows: &'a [RowRef],
    /// For each issue, its position in `rows`, or `u32::MAX` when it is not a row.
    pub positions: &'a [u32],
    /// The first drawn row, as a position in `rows`.
    pub first: usize,
    /// One past the last drawn row.
    pub last: usize,
    /// The selected issue, if any.
    pub selected: Option<usize>,
    /// True to draw every visible row's links, not only the selected issue's.
    pub show_all: bool,
    /// The drawn range.
    pub range: Range,
    /// The fixed number of points one day takes.
    pub points_per_day: f64,
}

/// The project part of a key: `APP-10` has `APP`. A key without a dash has none.
fn project_of(key: &str) -> Option<&str> {
    match key.rsplit_once('-') {
        Some((project, number)) if !project.is_empty() && !number.is_empty() => Some(project),
        _ => None,
    }
}

/// The issue as [`crate::blockers`] takes it.
fn blocker_issue(issue: &TimelineIssue) -> blockers::IssueInput {
    blockers::IssueInput {
        id: issue.id.clone(),
        key: Some(issue.key.clone()),
        status_category: issue.status_category.clone(),
        start: issue.start,
        due: issue.due,
    }
}

/// The dates an issue from `others` covers, with an invalid pair ignored.
fn other_span(info: &blockers::IssueInput) -> Option<(Day, Day)> {
    match (info.start, info.due) {
        (Some(start), Some(due)) if start <= due => Some((start, due)),
        (Some(day), None) | (None, Some(day)) => Some((day, day)),
        _ => None,
    }
}

/// Resolves the links to issues: only blocker links, each link once, each pair once, never a link
/// to itself. Also returns, for each issue, the links that touch it, so a frame reads only the
/// visible rows' links. Linear in the links.
pub fn prepare(
    issues: &[TimelineIssue],
    links: &[LinkInput],
    by_id: &HashMap<String, usize>,
    others: &[blockers::IssueInput],
) -> (Vec<LinkPair>, Vec<Vec<u32>>) {
    let mut pairs: Vec<LinkPair> = Vec::new();
    let mut touching: Vec<Vec<u32>> = vec![Vec::new(); issues.len()];
    let mut seen_ids: HashSet<&str> = HashSet::new();
    let mut seen_pairs: HashSet<(&str, &str)> = HashSet::new();
    let mut other_at: HashMap<&str, usize> = HashMap::new();
    for (at, other) in others.iter().enumerate() {
        // A saved issue always wins over an entry in `others`.
        if !by_id.contains_key(&other.id) {
            other_at.entry(other.id.as_str()).or_insert(at);
        }
    }
    for link in links {
        if link.id.is_empty() || !seen_ids.insert(link.id.as_str()) {
            continue;
        }
        if !blockers::is_blocker_type(&link.type_name) {
            continue;
        }
        if link.source == link.target || !seen_pairs.insert((&link.source, &link.target)) {
            continue;
        }
        let blocker = by_id.get(&link.source).copied();
        let blocked = by_id.get(&link.target).copied();
        if blocker.is_some() && blocker == blocked {
            continue;
        }
        let other_of = |id: &str| -> Option<blockers::IssueInput> {
            if by_id.contains_key(id) {
                return None;
            }
            other_at.get(id).map(|&at| others[at].clone())
        };
        let blocker_other = other_of(&link.source);
        let blocked_other = other_of(&link.target);
        let blocker_input = blocker
            .map(|at| blocker_issue(&issues[at]))
            .or_else(|| blocker_other.clone());
        let blocked_input = blocked
            .map(|at| blocker_issue(&issues[at]))
            .or_else(|| blocked_other.clone());
        let conflict = match (blocked_input, blocker_input) {
            (Some(blocked), Some(blocker)) => Some(blockers::date_conflict(&blocked, &blocker)),
            _ => None,
        };
        let blocker_key = blocker
            .map(|at| issues[at].key.clone())
            .or_else(|| blocker_other.as_ref().and_then(|other| other.key.clone()))
            .unwrap_or_default();
        let blocked_key = blocked
            .map(|at| issues[at].key.clone())
            .or_else(|| blocked_other.as_ref().and_then(|other| other.key.clone()))
            .unwrap_or_default();
        let at = pairs.len();
        pairs.push(LinkPair {
            id: link.id.clone(),
            blocker,
            blocked,
            blocker_key,
            blocked_key,
            blocker_other,
            blocked_other,
            conflict,
        });
        for end in [blocker, blocked].into_iter().flatten() {
            touching[end].push(u32::try_from(at).unwrap_or(u32::MAX));
        }
    }
    (pairs, touching)
}

/// The position of an issue in the filtered rows, or `None` when it is not a row.
fn row_position(positions: &[u32], issue: Option<usize>) -> Option<u32> {
    let issue = issue?;
    positions.get(issue).copied().filter(|&at| at != u32::MAX)
}

/// The left point of a day, in content points.
fn start_x(day: Day, range: Range, points_per_day: f64) -> f64 {
    (f64::from(day.days()) - f64::from(range.first.days())) * points_per_day
}

/// The first point after a day, in content points.
fn end_x(day: Day, range: Range, points_per_day: f64) -> f64 {
    (f64::from(day.days()) + 1.0 - f64::from(range.first.days())) * points_per_day
}

/// A real place on a row's dates, or `None` when no edge of them is inside the range. It never
/// clamps a date to the edge of the range: that would be a made-up position.
fn marker_x(display: Display, range: Range, points_per_day: f64) -> Option<f64> {
    let (begin, end) = display.span()?;
    if range.contains(begin) {
        Some(start_x(begin, range, points_per_day))
    } else if range.contains(end) {
        Some(start_x(end, range, points_per_day))
    } else {
        None
    }
}

/// True when the dates overlap the drawn range at all.
fn overlaps(span: (Day, Day), range: Range) -> bool {
    span.0 <= range.last && span.1 >= range.first
}

/// Why a saved issue or an issue from `others` that is not a row has no line.
fn reason_for(
    query: &LinesQuery<'_>,
    visible: usize,
    other: Option<usize>,
    other_other: Option<&blockers::IssueInput>,
    other_key: &str,
) -> MarkerReason {
    let here = project_of(&query.issues[visible].key);
    let there = project_of(other_key);
    if let (Some(here), Some(there)) = (here, there)
        && here != there
    {
        return MarkerReason::AnotherProject;
    }
    let span = match (other, other_other) {
        (Some(other), _) => query.displays.get(other).and_then(|display| display.span()),
        (None, Some(other)) => other_span(other),
        // Neither saved nor in `others`: an issue that is not saved.
        (None, None) => return MarkerReason::NotInRows,
    };
    let Some(span) = span else {
        return MarkerReason::NoDates;
    };
    if overlaps(span, query.range) {
        MarkerReason::NotInRows
    } else {
        MarkerReason::OutsideRange
    }
}

/// Adds a marker, counting it when the cap is already full.
fn push_marker(
    out: &mut Lines,
    row: u32,
    x: Option<f64>,
    key: &str,
    reason: MarkerReason,
    conflict: &Option<DateConflict>,
) {
    if out.markers.len() >= MAX_MARKERS {
        out.left_out = out.left_out.saturating_add(1);
        return;
    }
    out.markers.push(BlockerMarker {
        row,
        x,
        key: key.to_owned(),
        reason,
        text: BlockerMarker::sentence(key, reason),
        conflict: conflict.clone(),
    });
}

/// The marker for two ends that are both rows, when their real line ends are not both drawn.
fn between_marker(
    out: &mut Lines,
    query: &LinesQuery<'_>,
    pair: &LinkPair,
    from_row: u32,
    to_row: u32,
    in_view: impl Fn(u32) -> bool,
) {
    let (Some(blocker), Some(blocked)) = (pair.blocker, pair.blocked) else {
        return;
    };
    let missing_dates =
        query.displays[blocker].span().is_none() || query.displays[blocked].span().is_none();
    let reason = if missing_dates {
        MarkerReason::NoDates
    } else {
        MarkerReason::OutsideRange
    };
    let blocker_ok = query.displays[blocker]
        .end()
        .is_some_and(|day| query.range.contains(day));
    let from_in = in_view(from_row);
    let to_in = in_view(to_row);
    let (row, other) = if from_in && blocker_ok {
        (from_row, blocked)
    } else if to_in {
        (to_row, blocker)
    } else {
        (from_row, blocked)
    };
    let key = if other == blocked {
        pair.blocked_key()
    } else {
        pair.blocker_key()
    };
    let marker_issue = query.rows.get(row as usize).map(|row| row.index);
    let x = marker_issue.and_then(|issue| {
        query
            .displays
            .get(issue)
            .and_then(|display| marker_x(*display, query.range, query.points_per_day))
    });
    push_marker(out, row, x, key, reason, &pair.conflict);
}

/// Draws the lines and markers of the visible rows.
pub fn build(query: &LinesQuery<'_>) -> Lines {
    let shown = query.rows.len();
    let first = query.first.min(shown);
    let last = query.last.min(shown);
    let in_view = |row: u32| {
        let at = usize::try_from(row).unwrap_or(usize::MAX);
        at >= first && at < last
    };
    let mut out = Lines::default();
    let mut seen: HashSet<u32> = HashSet::new();
    for at in first..last {
        let issue_index = query.rows[at].index;
        let Some(links) = query.touching.get(issue_index) else {
            continue;
        };
        for &link in links {
            if !seen.insert(link) {
                continue;
            }
            let Some(pair) = query.pairs.get(usize::try_from(link).unwrap_or(usize::MAX)) else {
                continue;
            };
            if !query.show_all {
                let Some(selected) = query.selected else {
                    continue;
                };
                if pair.blocker != Some(selected) && pair.blocked != Some(selected) {
                    continue;
                }
            }
            let blocker_row = row_position(query.positions, pair.blocker);
            let blocked_row = row_position(query.positions, pair.blocked);
            match (blocker_row, blocked_row) {
                (Some(from_row), Some(to_row)) => {
                    let (Some(blocker), Some(blocked)) = (pair.blocker, pair.blocked) else {
                        continue;
                    };
                    let blocker_end = query.displays[blocker].end();
                    let blocked_start = query.displays[blocked].begin();
                    let blocker_ok = blocker_end.is_some_and(|day| query.range.contains(day));
                    let blocked_ok = blocked_start.is_some_and(|day| query.range.contains(day));
                    match (blocker_ok, blocker_end, blocked_ok, blocked_start) {
                        (true, Some(end), true, Some(start)) => {
                            if out.lines.len() >= MAX_LINES {
                                out.left_out = out.left_out.saturating_add(1);
                                continue;
                            }
                            out.lines.push(BlockerLine {
                                from_row,
                                to_row,
                                from_x: end_x(end, query.range, query.points_per_day),
                                to_x: start_x(start, query.range, query.points_per_day),
                                from_key: pair.blocker_key.clone(),
                                to_key: pair.blocked_key.clone(),
                                conflict: pair.conflict.clone(),
                            });
                        }
                        _ => between_marker(&mut out, query, pair, from_row, to_row, in_view),
                    }
                }
                (from_row, to_row) => {
                    let (marker_row, other, other_other, other_key) = match (from_row, to_row) {
                        (Some(from_row), None) => (
                            from_row,
                            pair.blocked,
                            pair.blocked_other.as_ref(),
                            pair.blocked_key(),
                        ),
                        (None, Some(to_row)) => (
                            to_row,
                            pair.blocker,
                            pair.blocker_other.as_ref(),
                            pair.blocker_key(),
                        ),
                        _ => continue,
                    };
                    let reason = reason_for(query, issue_index, other, other_other, other_key);
                    let x = marker_x(
                        query.displays[issue_index],
                        query.range,
                        query.points_per_day,
                    );
                    push_marker(&mut out, marker_row, x, other_key, reason, &pair.conflict);
                }
            }
        }
    }
    out
}

#[cfg(test)]
#[path = "lines_tests.rs"]
mod tests;
