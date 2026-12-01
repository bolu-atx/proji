//! Planning and Sprint for TSX (stories 7.2 and 7.3): the service behind the `Session` calls.
//!
//! **Prepare, then ask.** `prepare_planning` and `prepare_sprint` read ONE board in one SQLite read
//! transaction on a worker thread (`blocking`), then work everything out with the rules in `crate::agile`
//! and keep the answer in memory, one for each view. TSX gets a small read: states, groups, lanes and the
//! IDs of the items. The items themselves, the keyboard steps, the issue facts and the filter choices
//! are answered from that memory by SYNC calls on the engine thread. Each of those calls is a map
//! lookup or a short walk, never SQLite and never the network. Scrolling asks nothing.
//!
//! **Today** is this Mac's calendar day, from a clock the service is given. An item asked for on
//! another day is `stale`, and `dayEndsInMs` tells TSX when to prepare again, so a change of day
//! (midnight, or after sleep) updates the header without a restart.
//!
//! **Reads only.** Nothing here writes a table, and no other view reads what a board read holds
//! (`docs/architecture.md`, "Boards and sprints").
//!
//! Files: `wire` (what crosses), `screen` (the state of a board, the board choice), `planning`,
//! `sprint` (the two views) and `facts` (what the details pane knows about an issue of a board).

pub mod facts;
mod people;
pub mod planning;
pub mod planning_move;
pub mod screen;
pub mod sprint;
pub mod wire;

#[cfg(test)]
mod tests;

use std::sync::Arc;

use crate::agile::days::{Times, local_day};
use crate::day::Day;
use crate::sync::clock::{Shown, local_zone};

use planning::PreparedPlanning;
use sprint::PreparedSprint;

/// What time it is on this Mac, and the zone. A test gives its own.
pub type Moment = Arc<dyn Fn() -> Times + Send + Sync>;

/// The moment of this Mac.
pub fn system_moment() -> Moment {
    let zone = local_zone();
    Arc::new(move || Times {
        now: std::time::SystemTime::now(),
        zone: zone.clone(),
    })
}

/// Holds the prepared Planning and the prepared Sprint, and answers from them.
pub struct Service {
    moment: Moment,
    next: u32,
    planning: Option<Arc<PreparedPlanning>>,
    sprint: Option<Arc<PreparedSprint>>,
}

impl Service {
    /// A service with this clock.
    pub fn new(moment: Moment) -> Service {
        Service {
            moment,
            next: 0,
            planning: None,
            sprint: None,
        }
    }

    /// A service with the clock of this Mac.
    pub fn system() -> Service {
        Service::new(system_moment())
    }

    /// Now.
    pub fn times(&self) -> Times {
        (self.moment)()
    }

    /// The words about time need these.
    pub fn shown(&self) -> Shown {
        let times = self.times();
        Shown {
            now: times.now,
            mono: std::time::Duration::ZERO,
            zone: times.zone,
        }
    }

    /// Today, in this Mac's zone.
    pub fn today(&self) -> Day {
        let times = self.times();
        local_day(times.now, &times.zone)
    }

    /// The number for the next prepared answer. Numbers only grow and are never 0.
    pub fn next_id(&mut self) -> u32 {
        self.next = self.next.wrapping_add(1).max(1);
        self.next
    }

    /// The number of the next prepared answer, now, and the words about time.
    pub fn begin(&mut self) -> (u32, Times, Shown) {
        (self.next_id(), self.times(), self.shown())
    }

    /// Keeps prepared Planning and drops the old one.
    pub fn install_planning(&mut self, prepared: PreparedPlanning) -> wire::PlanningRead {
        let read = prepared.read.clone();
        self.planning = Some(Arc::new(prepared));
        read
    }

    /// Keeps prepared Sprint and drops the old one.
    pub fn install_sprint(&mut self, prepared: PreparedSprint) -> wire::SprintRead {
        let read = prepared.read.clone();
        self.sprint = Some(Arc::new(prepared));
        read
    }

    /// The prepared Planning, if any.
    pub fn planning(&self) -> Option<&Arc<PreparedPlanning>> {
        self.planning.as_ref()
    }

    /// The prepared Sprint, if any.
    pub fn sprint(&self) -> Option<&Arc<PreparedSprint>> {
        self.sprint.as_ref()
    }

    /// Drops everything (the session closed).
    pub fn clear(&mut self) {
        self.planning = None;
        self.sprint = None;
    }
}

/// Runs one read on a worker thread with a clone of the store. `None` when the store is not open. A
/// failed read is a sentence.
pub async fn build_with<T: Send + 'static>(
    engine: Option<Arc<crate::sync::engine::Engine>>,
    make: impl FnOnce(Arc<crate::store::Store>) -> Result<T, crate::store::StoreError> + Send + 'static,
) -> Result<Option<T>, String> {
    use nsh_core::prelude::blocking;
    let Some(engine) = engine else {
        return Ok(None);
    };
    let store = engine.store().clone();
    let done = blocking(move || make(store))
        .await
        .map_err(|_| "the task stopped before it finished".to_owned())?;
    match done {
        Ok(value) => Ok(Some(value)),
        Err(error) => {
            let problem = crate::sync::problem::store(&error);
            Err(format!("{}. {}", problem.title, problem.fix))
        }
    }
}

/// The answer of a step for prepared data that is not the one asked for.
pub fn stale_step() -> wire::BoardStepResult {
    wire::BoardStepResult {
        stale: true,
        select: None,
        issue_id: None,
        index: None,
        lane: None,
        toggle: None,
    }
}

/// No choices: nothing is prepared.
pub fn no_choices(query: wire::BoardChoicesQuery) -> crate::views::choices::ChoiceList {
    crate::agile::filters::choices(
        0,
        query.kind,
        &query.selected,
        &query.text,
        &[],
        &[],
        &Default::default(),
    )
}
