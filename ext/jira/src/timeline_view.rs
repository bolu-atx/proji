//! The project timeline for TSX (stories 5.1 to 5.3): a small service over `crate::timeline`.
//!
//! **Prepared data.** `build` reads one project in one SQLite read transaction, on a worker thread
//! (`blocking`), and makes a [`Prepared`]: the rows, ranges, filters and blocker links, all worked out
//! once by the rules in `crate::timeline`. The [`Service`] keeps ONE prepared answer, for one revision,
//! project, set of closed rows and filters. A new one replaces it, and the old one is dropped, so
//! nothing old can be used: every call names the prepared number, and an old number is `stale`.
//!
//! **Frames.** `Service::frame` answers from that memory only. It never reads SQLite and takes no
//! lock (the sync holds the store's locks, never these). It is a SYNC member of the session: it runs
//! on the engine thread inside the TSX call, for the rows near the viewport, the visible days and at
//! most 200 lines, so it is fast, and its answer arrives in the same turn as the scroll that asked
//! for it (an `async` call would add a task turn, and the rows would draw empty until it answered).
//! Preparing is the slow work, and it is `async` and runs in `blocking`: the engine thread never waits
//! for it.
//!
//! **Today** is this Mac's calendar day, from a clock the service is given. A frame asked for another
//! day is `stale`, and `day_ends_in_ms` tells TSX when to ask again, so a change of day (midnight, or
//! after sleep) updates the view without a restart.
//!
//! Files: `build` (read and prepare), `wire` (what crosses to TSX) and `steps` (moves, keys, details).

mod build;
mod steps;
pub mod wire;

use std::sync::Arc;

use crate::day::Day;
use crate::timeline::{DatePosition, FrameQuery, RowFilter, Zoom, clamp, offset_of};
use crate::views::epic::EpicIndex;
use crate::views::load::Loaded;

pub use build::{Data, Prepared, assemble, build, read};
pub use steps::{
    DetailsRequest, MoveKind, MoveRequest, Moved, StepKind, StepRequest, StepResult, StepToggle,
    TimelineDetails,
};
pub use wire::{
    BarShape, EmptyKind, FrameRequest, MarkerKind, TimelineEmpty, TimelineFrame, TimelineQuery,
    TimelineRead, TreePart, WireBand, WireHeading, WireLine, WireMarker, WireRow, wire_frame,
};

/// Now on this Mac: the calendar day, and how long it still lasts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Now {
    /// The calendar day in the local time zone.
    pub day: Day,
    /// The milliseconds until the day ends.
    pub ms_left: f64,
}

/// Tells what time it is on this Mac. A test gives its own.
pub type Clock = Arc<dyn Fn() -> Now + Send + Sync>;

/// The clock of this Mac: the local calendar day, from the system clock and zone.
pub fn system_clock() -> Clock {
    use chrono::{Datelike, Local, TimeZone, Timelike};
    Arc::new(|| {
        let local = Local::now();
        let date = local.date_naive();
        let day = Day::parse(&format!(
            "{:04}-{:02}-{:02}",
            date.year(),
            date.month(),
            date.day()
        ))
        .unwrap_or_else(|| Day::from_days(0));
        // To the next local midnight. If the zone cannot say (a gap), count from the clock time.
        let next = date
            .succ_opt()
            .and_then(|next| next.and_hms_opt(0, 0, 0))
            .and_then(|midnight| Local.from_local_datetime(&midnight).earliest());
        let ms_left = match next {
            Some(next) => (next - local).num_milliseconds() as f64,
            None => {
                let used = f64::from(local.num_seconds_from_midnight()) * 1000.0;
                (86_400_000.0 - used).max(1000.0)
            }
        };
        Now {
            day,
            ms_left: ms_left.max(1000.0),
        }
    })
}

/// The ids of the epics that an issue is in or below: what `Facts::epics` needs.
pub fn epics_of<'a>(index: &EpicIndex, loaded: &'a Loaded, at: usize) -> Option<Vec<&'a str>> {
    index.epics[at].as_ref().map(|list| {
        list.iter()
            .map(|&epic| loaded.nodes[epic].id.as_str())
            .collect()
    })
}

/// Holds the one prepared timeline, and answers from it.
pub struct Service {
    current: Option<Arc<Prepared>>,
    next: u32,
    clock: Clock,
}

impl Service {
    /// A service with this clock.
    pub fn new(clock: Clock) -> Service {
        Service {
            current: None,
            next: 0,
            clock,
        }
    }

    /// A service with the clock of this Mac.
    pub fn system() -> Service {
        Service::new(system_clock())
    }

    /// Now, from the clock.
    pub fn now(&self) -> Now {
        (self.clock)()
    }

    /// The number for the next prepared answer. Numbers only grow and are never 0.
    pub fn next_id(&mut self) -> u32 {
        self.next = self.next.wrapping_add(1).max(1);
        self.next
    }

    /// Keeps a prepared answer and drops the old one. Gives back what to tell TSX.
    pub fn install(&mut self, prepared: Prepared) -> TimelineRead {
        let read = prepared.read.clone();
        self.current = Some(Arc::new(prepared));
        read
    }

    /// Drops the prepared answer (the session closed).
    pub fn clear(&mut self) {
        self.current = None;
    }

    /// The prepared answer with this number, if it is the current one and its day is still today.
    fn current(&self, number: u32) -> Option<&Arc<Prepared>> {
        let prepared = self.current.as_ref().filter(|p| p.id == number)?;
        ((self.clock)().day == prepared.today).then_some(prepared)
    }

    /// One frame. Nothing is drawn (`stale`) for an old number or after a change of day.
    pub fn frame(&self, request: &FrameRequest) -> TimelineFrame {
        let Some(prepared) = self.current(request.prepared) else {
            return TimelineFrame::stale(request.prepared);
        };
        let zoom = Zoom::parse(&request.zoom).unwrap_or(Zoom::Month);
        let width = request.width.max(0.0);
        let pad = request.pad.max(0.0);
        let range = prepared.timeline.range();
        // The lane's own place, clamped. The frame covers `pad` more points on each side.
        let place = clamp(DatePosition::new(request.position), range, zoom, width);
        let query = FrameQuery {
            zoom,
            position: DatePosition::new(place.days() - pad / zoom.points_per_day()),
            width: width + 2.0 * pad,
            first_row: request.first_row,
            row_count: request.row_count,
            selected: request.selected.clone(),
            show_all_blockers: request.show_all_blockers,
            filter: filter_of(request.no_dates_only),
        };
        let frame = prepared.timeline.frame(&query);
        let tree = |id: &str| -> TreePart<'_> {
            let Some(at) = prepared.timeline.index_of(id) else {
                return TreePart {
                    tree: None,
                    due_text: String::new(),
                    progress: None,
                };
            };
            let due = prepared
                .timeline
                .row_text(at)
                .map(|text| text.due_text)
                .unwrap_or_default();
            let row = prepared
                .visible_at
                .get(at)
                .copied()
                .flatten()
                .and_then(|place| usize::try_from(place).ok())
                .and_then(|place| prepared.visible.get(place));
            TreePart {
                tree: row,
                due_text: due,
                progress: prepared.progress.get(at).copied().flatten(),
            }
        };
        let mut wire = wire_frame(frame, prepared.id, query.width, tree);
        wire.position = place.days();
        wire.offset = offset_of(place, range, zoom);
        wire
    }
}

/// The row filter of a request.
fn filter_of(no_dates_only: bool) -> RowFilter {
    if no_dates_only {
        RowFilter::WithoutDates
    } else {
        RowFilter::All
    }
}
