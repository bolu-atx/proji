//! Turns the events that wait for the engine thread into the one update TSX gets.
use crate::{feed::RevisionEvent, worker::Event};

/// Combines `events`, oldest first, which must not be empty. The newest decides the revision and the
/// current error, so a later save clears it. `failures` and `last_error` still count every failed
/// save in the group, so a failure followed by a success before delivery is not lost.
pub fn combine(events: &[Event]) -> RevisionEvent {
    let newest = events.last().expect("at least one event");
    let failed: Vec<&str> = events.iter().filter_map(|e| e.error.as_deref()).collect();
    RevisionEvent {
        revision: newest.revision,
        combined: events.len() as u32,
        milliseconds: newest.committed.elapsed().as_secs_f64() * 1000.0,
        save_ms: newest.save_ms,
        prepare_ms: newest.prepare_ms,
        error: newest.error.clone(),
        failures: failed.len() as u32,
        last_error: failed.last().map(|e| (*e).to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn event(revision: u32, error: Option<&str>) -> Event {
        Event {
            revision,
            committed: Instant::now(),
            save_ms: 1.0,
            prepare_ms: 2.0,
            error: error.map(str::to_owned),
        }
    }

    #[test]
    fn a_failure_followed_by_a_success_in_one_delivery_is_not_lost() {
        let combined = combine(&[event(1, None), event(1, Some("disk full")), event(2, None)]);
        assert_eq!(combined.revision, 2);
        assert_eq!(combined.combined, 3);
        assert_eq!(combined.error, None, "the newest save succeeded");
        assert_eq!(combined.failures, 1);
        assert_eq!(combined.last_error.as_deref(), Some("disk full"));
    }

    #[test]
    fn the_newest_error_and_every_failure_are_kept() {
        let combined = combine(&[event(1, Some("a")), event(1, Some("b"))]);
        assert_eq!(combined.error.as_deref(), Some("b"));
        assert_eq!(
            (combined.failures, combined.last_error.as_deref()),
            (2, Some("b"))
        );
    }
}
