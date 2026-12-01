//! How long a queued change may wait (story 8.10). Pure: the caller gives both clocks.
//!
//! No clock is enough alone:
//!
//! - the monotonic clock does not count the time that the Mac sleeps;
//! - the wall clock counts it, but it can be set back, and a change then looks newer than it is.
//!
//! So a change is in time only if BOTH clocks say so. The wall clock must also have moved at least as
//! far as the monotonic one, except for [`SLACK_MS`]. If it did not, it was set back, and it
//! cannot say how long the Mac slept. Then nothing is sent.
//!
//! A clock that is set forward can only end the wait early, which is safe.

/// The longest wait: 10 minutes, with the time behind other changes, offline, on hold and asleep.
pub const MAX_WAIT_MS: i64 = 10 * 60 * 1000;

/// How far the wall clock may fall behind the monotonic one: small corrections of the system.
pub const SLACK_MS: i64 = 2_000;

/// One moment on both clocks, in milliseconds. Monotonic times of two processes cannot be compared:
/// only the session that queued a change checks its time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Moment {
    /// The wall clock, since 1970.
    pub wall: i64,
    /// The monotonic clock, since any fixed start.
    pub mono: i64,
}

/// Whether a queued change may still be sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InTime {
    /// It may. `left` milliseconds are left, always more than 0.
    Yes {
        /// What is left of the wait.
        left: i64,
    },
    /// It waited too long.
    TooOld,
    /// The clocks cannot prove how long it waited.
    NotKnown,
}

/// Whether a change that was queued at `queued` may be sent at `now`.
pub fn in_time(queued: Moment, now: Moment) -> InTime {
    let (Some(wall), Some(mono)) = (
        now.wall.checked_sub(queued.wall),
        now.mono.checked_sub(queued.mono),
    ) else {
        return InTime::NotKnown;
    };
    // Too long on the monotonic clock is proof, whatever the wall clock says.
    if mono >= MAX_WAIT_MS {
        return InTime::TooOld;
    }
    if mono < 0 || wall < mono.saturating_sub(SLACK_MS) {
        return InTime::NotKnown;
    }
    let left = MAX_WAIT_MS - wall.max(mono);
    if left > 0 {
        InTime::Yes { left }
    } else {
        InTime::TooOld
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: i64 = 60_000;
    const QUEUED: Moment = Moment {
        wall: 1_700_000_000_000,
        mono: 50_000,
    };

    /// After this much time on each clock.
    fn after(wall: i64, mono: i64) -> InTime {
        in_time(
            QUEUED,
            Moment {
                wall: QUEUED.wall + wall,
                mono: QUEUED.mono + mono,
            },
        )
    }

    #[test]
    fn it_is_in_time_until_exactly_ten_minutes() {
        assert_eq!(after(0, 0), InTime::Yes { left: MAX_WAIT_MS });
        assert_eq!(
            after(MAX_WAIT_MS - 1, MAX_WAIT_MS - 1),
            InTime::Yes { left: 1 }
        );
        assert_eq!(after(MAX_WAIT_MS, MAX_WAIT_MS), InTime::TooOld);
    }

    #[test]
    fn the_time_asleep_counts() {
        // Asleep for 3 hours: the monotonic clock moved by one second.
        assert_eq!(after(180 * MINUTE, 1_000), InTime::TooOld);
        // Asleep for 4 of 5 minutes: 5 are left, not 9.
        assert_eq!(after(5 * MINUTE, MINUTE), InTime::Yes { left: 5 * MINUTE });
    }

    #[test]
    fn a_wall_clock_that_was_set_back_proves_nothing() {
        // 9 minutes passed, and the clock shows 4.
        assert_eq!(after(4 * MINUTE, 9 * MINUTE), InTime::NotKnown);
        // Before the change was queued.
        assert_eq!(after(-60 * MINUTE, MINUTE), InTime::NotKnown);
        // 11 minutes passed: too old, whatever the wall clock shows.
        assert_eq!(after(-60 * MINUTE, 11 * MINUTE), InTime::TooOld);
    }

    #[test]
    fn a_small_correction_is_fine_and_never_gives_more_time() {
        assert_eq!(
            after(MINUTE - SLACK_MS, MINUTE),
            InTime::Yes { left: 9 * MINUTE }
        );
        assert_eq!(after(MINUTE - SLACK_MS - 1, MINUTE), InTime::NotKnown);
        assert_eq!(after(MAX_WAIT_MS - SLACK_MS, MAX_WAIT_MS), InTime::TooOld);
    }

    #[test]
    fn impossible_times_prove_nothing_and_never_panic() {
        assert_eq!(after(MINUTE, -1), InTime::NotKnown);
        let far = |wall, mono| Moment { wall, mono };
        assert_eq!(
            in_time(far(i64::MIN, 0), far(i64::MAX, 0)),
            InTime::NotKnown
        );
        assert_eq!(
            in_time(far(0, i64::MIN), far(0, i64::MAX)),
            InTime::NotKnown
        );
    }
}
