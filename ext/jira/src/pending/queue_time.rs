//! How long a queued change may wait (story 8.10). Pure: the caller gives both clocks.
//!
//! - The STEADY clock decides. Nobody can set it, and it runs while the Mac sleeps
//!   (`clock::steady`). A clock that stops during sleep is not enough, also together with the wall
//!   clock: a wall clock that is set back by the time asleep would then look right.
//! - The wall clock can only end the wait earlier. If it falls more than [`SLACK_MS`] behind the
//!   steady one, it was set back. Then the times of this change cannot be trusted, and nothing is sent.
//!   If it was set forward, the wait ends early, which is safe.

/// The longest wait: 10 minutes, with the time behind other changes, offline, on hold and asleep.
pub const MAX_WAIT_MS: i64 = 10 * 60 * 1000;

/// How far the wall clock may fall behind the steady one: small corrections of the system.
pub const SLACK_MS: i64 = 2_000;

/// One moment on both clocks, in milliseconds. Only the session that queued a change checks its time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Moment {
    /// The wall clock, since 1970.
    pub wall: i64,
    /// The steady clock, since any fixed start.
    pub steady: i64,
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
    let (Some(wall), Some(steady)) = (
        now.wall.checked_sub(queued.wall),
        now.steady.checked_sub(queued.steady),
    ) else {
        return InTime::NotKnown;
    };
    // Too long on the steady clock is proof, whatever the wall clock says.
    if steady >= MAX_WAIT_MS {
        return InTime::TooOld;
    }
    if steady < 0 || wall < steady.saturating_sub(SLACK_MS) {
        return InTime::NotKnown;
    }
    let left = MAX_WAIT_MS - wall.max(steady);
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
        steady: 50_000,
    };

    /// After this much time on each clock.
    fn after(wall: i64, steady: i64) -> InTime {
        in_time(
            QUEUED,
            Moment {
                wall: QUEUED.wall + wall,
                steady: QUEUED.steady + steady,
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
    fn the_time_asleep_counts_also_if_the_wall_clock_was_set_back_by_as_much() {
        // Both clocks run during sleep.
        assert_eq!(after(180 * MINUTE, 180 * MINUTE), InTime::TooOld);
        // 1 minute awake and 20 asleep, and then the wall clock was set back by 20.
        assert_eq!(after(MINUTE, 21 * MINUTE), InTime::TooOld);
        // The same with 1 awake and 5 asleep: in time, but the wall clock was set back.
        assert_eq!(after(MINUTE, 6 * MINUTE), InTime::NotKnown);
    }

    #[test]
    fn a_wall_clock_that_was_set_forward_only_ends_the_wait_early() {
        assert_eq!(after(5 * MINUTE, MINUTE), InTime::Yes { left: 5 * MINUTE });
        assert_eq!(after(11 * MINUTE, MINUTE), InTime::TooOld);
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
        let far = |wall, steady| Moment { wall, steady };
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
