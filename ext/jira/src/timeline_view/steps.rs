//! What a person does with the timeline that needs a rule: moving the dates, zooming, the keys of
//! the tree, and the words about one issue. All of it answers from the prepared data in memory, so a
//! key or a wheel event never waits.

use nsh_core::prelude::*;

use crate::blockers::DateConflictState;
use crate::day::Day;
use crate::timeline::{
    DatePosition, PAN_FRACTION, ScrollState, Viewport, Zoom, date_text, go_to_dates, go_to_today,
    pan, state, zoom_step,
};
use crate::timeline_view::wire::{OUTSIDE_TIP, overdue_sentence};
use crate::timeline_view::{Service, filter_of};
use crate::views::ViewRow;

/// A move of the dates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum MoveKind {
    /// By a part of the lane's width, to later dates (`amount` 1) or earlier ones (`amount` -1).
    Pan,
    /// By `amount` points (a trackpad or a wheel). Negative goes to earlier dates.
    Points,
    /// One zoom level in. The date in the middle (or the selected issue's dates) stay.
    ZoomIn,
    /// One zoom level out.
    ZoomOut,
    /// Today, in the middle.
    Today,
    /// The selected issue's dates, in the middle.
    ToSelected,
    /// Only keep the position inside the range (the lane changed width).
    Clamp,
    /// The first position of a project that has none saved: today.
    Start,
}

/// What TSX asks `timelineMove` for.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct MoveRequest {
    /// The prepared data this is for.
    pub prepared: u32,
    /// What to do.
    pub kind: MoveKind,
    /// The zoom now.
    pub zoom: String,
    /// The position now, a day number with a fraction.
    pub position: f64,
    /// The width of the date lane, in points.
    pub width: f64,
    /// The selected issue's ID.
    pub selected: Option<String>,
    /// The amount: see `MoveKind`.
    pub amount: f64,
}

/// Where the dates are after a move.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct Moved {
    /// True if the request was for old data: nothing moved.
    pub stale: bool,
    /// The zoom after the move.
    pub zoom: String,
    /// The position after the move. This is what gets saved.
    pub position: f64,
    /// The offset in points of that position.
    pub offset: f64,
    /// False if the move found nothing to move to (for example no selected issue has dates).
    pub moved: bool,
}

/// A key of the tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum StepKind {
    /// The next row.
    Next,
    /// The previous row.
    Previous,
    /// Open the row, or go to its first child.
    Right,
    /// Close the row, or go to its parent.
    Left,
    /// Open or close the row.
    Toggle,
    /// Where is the row? Nothing changes.
    Locate,
}

/// What TSX asks `timelineStep` for.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct StepRequest {
    /// The prepared data this is for.
    pub prepared: u32,
    /// The key.
    pub kind: StepKind,
    /// The selected issue's ID.
    pub selected: Option<String>,
    /// True if the rows are only the issues without dates.
    pub no_dates_only: bool,
}

/// A row to open or close.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct StepToggle {
    /// The row.
    pub id: String,
    /// True to open it, false to close it.
    pub open: bool,
}

/// What a key of the tree does.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct StepResult {
    /// True if the request was for old data.
    pub stale: bool,
    /// The row to select, if the selection moves.
    pub select: Option<String>,
    /// The row to open or close, if one changes.
    pub toggle: Option<StepToggle>,
    /// The position of the row that is selected after this, among the rows.
    pub row: Option<u32>,
}

/// What TSX asks `timelineDetails` for.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct DetailsRequest {
    /// The prepared data this is for.
    pub prepared: u32,
    /// The issue.
    pub id: String,
}

/// What the timeline says about one issue, as words: also when nothing of it is drawn.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct TimelineDetails {
    /// The issue as the list shows it, for the pane's header.
    pub row: ViewRow,
    /// The dates in words, such as `Start Jun 1, due Jun 12`, or `No dates`.
    pub dates: String,
    /// Problems with the dates, as sentences.
    pub warnings: Vec<String>,
    /// Date conflicts with blockers, as sentences.
    pub conflicts: Vec<String>,
}

fn state_to_moved(state: ScrollState, moved: bool) -> Moved {
    Moved {
        stale: false,
        zoom: state.zoom.name().to_owned(),
        position: state.position.days(),
        offset: state.offset,
        moved,
    }
}

impl Service {
    /// Moves the dates. The rules are `crate::timeline::scroll`: this only picks the one to call.
    pub fn mv(&self, request: &MoveRequest) -> Moved {
        let stale = Moved {
            stale: true,
            zoom: request.zoom.clone(),
            position: request.position,
            offset: 0.0,
            moved: false,
        };
        let Some(prepared) = self.current(request.prepared) else {
            return stale;
        };
        let timeline = &prepared.timeline;
        let range = timeline.range();
        let zoom = Zoom::parse(&request.zoom).unwrap_or(Zoom::Month);
        let width = request.width.max(0.0);
        let view = Viewport {
            zoom,
            position: DatePosition::new(request.position),
            width,
        };
        let selected: Option<(Day, Day)> = request
            .selected
            .as_deref()
            .and_then(|id| timeline.index_of(id))
            .and_then(|index| timeline.display(index))
            .and_then(|display| display.span());
        let today = timeline.today();
        match request.kind {
            MoveKind::Pan => state_to_moved(
                pan(view, range, request.amount.signum() * PAN_FRACTION),
                true,
            ),
            MoveKind::Points => state_to_moved(
                pan(view, range, request.amount / width.max(1.0)),
                request.amount != 0.0,
            ),
            MoveKind::ZoomIn => state_to_moved(zoom_step(view, range, true, selected), true),
            MoveKind::ZoomOut => state_to_moved(zoom_step(view, range, false, selected), true),
            MoveKind::Today | MoveKind::Start => {
                state_to_moved(go_to_today(view, range, today), true)
            }
            MoveKind::ToSelected => match selected {
                Some(dates) => state_to_moved(go_to_dates(view, range, dates), true),
                None => state_to_moved(state(view.position, range, zoom, width), false),
            },
            MoveKind::Clamp => state_to_moved(state(view.position, range, zoom, width), true),
        }
    }

    /// The key of the tree. The rows are the ones the request names, so the keys follow the rows
    /// that show.
    pub fn step(&self, request: &StepRequest) -> StepResult {
        let none = |stale: bool| StepResult {
            stale,
            select: None,
            toggle: None,
            row: None,
        };
        let Some(prepared) = self.current(request.prepared) else {
            return none(true);
        };
        let timeline = &prepared.timeline;
        let filter = filter_of(request.no_dates_only);
        let rows = timeline.rows(filter);
        let place = |index: usize| rows.binary_search_by_key(&index, |row| row.index).ok();
        let id_at = |at: usize| {
            rows.get(at)
                .map(|row| timeline.issues()[row.index].id.clone())
        };
        let tree_row = |index: usize| {
            let at = prepared.visible_at.get(index).copied().flatten()?;
            prepared.visible.get(usize::try_from(at).ok()?)
        };
        let at = request
            .selected
            .as_deref()
            .and_then(|id| timeline.index_of(id))
            .and_then(place);
        let row_of = |at: Option<usize>| at.and_then(|at| u32::try_from(at).ok());
        let go = |to: Option<usize>| match to.and_then(id_at) {
            Some(id) => StepResult {
                stale: false,
                select: Some(id),
                toggle: None,
                row: row_of(to),
            },
            None => StepResult {
                row: row_of(at),
                ..none(false)
            },
        };
        let selected_tree = request
            .selected
            .as_deref()
            .and_then(|id| timeline.index_of(id))
            .and_then(tree_row);
        match request.kind {
            StepKind::Locate => StepResult {
                row: row_of(at),
                ..none(false)
            },
            StepKind::Next | StepKind::Previous => {
                if rows.is_empty() {
                    return none(false);
                }
                let next = match (at, request.kind) {
                    (None, _) => 0,
                    (Some(at), StepKind::Next) => (at + 1).min(rows.len() - 1),
                    (Some(at), _) => at.saturating_sub(1),
                };
                go(Some(next))
            }
            StepKind::Toggle => match selected_tree {
                Some(row) if row.can_open => StepResult {
                    toggle: Some(StepToggle {
                        id: row.id.clone(),
                        open: !row.open,
                    }),
                    row: row_of(at),
                    ..none(false)
                },
                _ => none(false),
            },
            StepKind::Right => match selected_tree {
                Some(row) if row.can_open && !row.open => StepResult {
                    toggle: Some(StepToggle {
                        id: row.id.clone(),
                        open: true,
                    }),
                    row: row_of(at),
                    ..none(false)
                },
                Some(row) if row.can_open => {
                    let child = row
                        .first_child
                        .as_deref()
                        .and_then(|id| timeline.index_of(id))
                        .and_then(place);
                    go(child)
                }
                _ => none(false),
            },
            StepKind::Left => match selected_tree {
                Some(row) if row.can_open && row.open => StepResult {
                    toggle: Some(StepToggle {
                        id: row.id.clone(),
                        open: false,
                    }),
                    row: row_of(at),
                    ..none(false)
                },
                Some(row) => {
                    let parent = row
                        .parent_row
                        .as_deref()
                        .and_then(|id| timeline.index_of(id))
                        .and_then(place);
                    go(parent)
                }
                None => none(false),
            },
        }
    }

    /// The words about one issue: its dates, the problems with them and its date conflicts.
    pub fn details(&self, request: &DetailsRequest) -> Option<TimelineDetails> {
        let prepared = self.current(request.prepared)?;
        let timeline = &prepared.timeline;
        let index = timeline.index_of(&request.id)?;
        let row = prepared.tree.get(index)?.clone();
        let text = timeline.row_text(index)?;
        let year = timeline.today().year;
        let dates = match (text.start_text.as_str(), text.due_text.as_str()) {
            _ if text.warning.is_some() => text.warning.clone().unwrap_or_default(),
            ("", "") => text
                .calculated_text
                .clone()
                .unwrap_or_else(|| crate::timeline::NO_DATES.to_owned()),
            (start, "") => format!("Start {start}"),
            ("", due) => format!("Due {due}"),
            (start, due) => format!("Start {start}, due {due}"),
        };
        let mut warnings = Vec::new();
        if let Some(warning) = &text.warning {
            warnings.push(warning.clone());
        }
        if let Some(marker) = timeline.range_marker(index) {
            warnings.push(marker.text);
        }
        if text.outside {
            warnings.push(OUTSIDE_TIP.to_owned());
        }
        if text.overdue {
            let due = timeline
                .display(index)
                .and_then(|display| display.due)
                .map(|day| date_text(day, year))
                .unwrap_or_default();
            warnings.push(overdue_sentence(&due));
        }
        let conflicts = timeline
            .links_of(index)
            .into_iter()
            .filter_map(|pair| pair.conflict.as_ref())
            .filter(|conflict| conflict.state == DateConflictState::Conflict)
            .filter_map(|conflict| conflict.text.clone())
            .collect();
        Some(TimelineDetails {
            row,
            dates,
            warnings,
            conflicts,
        })
    }
}
