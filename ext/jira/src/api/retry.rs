//! Retries and `Retry-After` for the requests of a sync (story 3.2).
//!
//! A [`Retry`] is a policy that a [`crate::api::Client`] may hold. The default client holds none, so
//! the setup check and onboarding never retry. Only the sync turns it on. Every request of a sync
//! only reads data (a search and a bulk fetch are POSTs, but they read), so a retry is safe.
//!
//! - Retried: a timeout, a network error, and the statuses 429, 502, 503 and 504. At most
//!   [`Retry::tries`] tries in all, with the waits in [`Retry::waits`] and a little jitter.
//! - Never retried: 400, 401, 403, 404, any other status, and a reply that is not JSON.
//! - `Retry-After` (seconds or an HTTP date) counts on 429 and 503 only. A value that cannot be read
//!   counts as absent. A wait of at most [`Retry::longest_wait`] is waited for. A longer wait is not:
//!   the request fails with `ApiError::RateLimited`, which carries the wait (at most
//!   [`HOLD_LIMIT`]), and the engine sends no request before that time. A shorter wait of the LAST
//!   try's 429 is told apart (`Client::with_wait_report`), and the engine holds every request until
//!   it ends too. The request fails as usual, so a sync still backs off.
//! - The wait is part of the request's future. The sync races each request against its stop
//!   signal, so a stop ends a wait at once.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use chrono::{DateTime, NaiveDateTime};

use crate::sync::clock::Clock;

/// The longest hold that a `Retry-After` can ask for. A longer one counts as this.
pub const HOLD_LIMIT: Duration = Duration::from_secs(3600);

/// Waits for a time. The real one sleeps. Tests give one that returns at once.
pub type Sleeper = Arc<dyn Fn(Duration) -> Pin<Box<dyn Future<Output = ()> + Send>> + Send + Sync>;

/// The retry policy of a client.
#[derive(Clone)]
pub struct Retry {
    /// The most tries in all, the first one included.
    pub tries: u32,
    /// The wait after the first failed try, then after the second, and so on.
    pub waits: Vec<Duration>,
    /// The most jitter, as a percent of a wait. A wait grows by 0 up to this much.
    pub jitter_percent: u32,
    /// A `Retry-After` up to this is waited for. A longer one fails the request.
    pub longest_wait: Duration,
    /// Waits.
    pub sleep: Sleeper,
    /// The clock, to turn an HTTP date into a wait.
    pub clock: Clock,
    /// A number from 0 up to 1 (excluded) for the jitter.
    pub random: Arc<dyn Fn() -> f64 + Send + Sync>,
}

impl Retry {
    /// The policy of the sync: 3 tries, waits of about 1 s and 2 s, and a `Retry-After` of up to 30 s
    /// is waited for.
    pub fn standard(clock: Clock) -> Self {
        Self {
            tries: 3,
            waits: vec![Duration::from_secs(1), Duration::from_secs(2)],
            jitter_percent: 20,
            longest_wait: Duration::from_secs(30),
            sleep: Arc::new(|wait| Box::pin(tokio::time::sleep(wait))),
            clock,
            random: Arc::new(|| {
                let nanos = SystemTime::now()
                    .duration_since(SystemTime::UNIX_EPOCH)
                    .map_or(0, |d| d.subsec_nanos());
                f64::from(nanos % 1000) / 1000.0
            }),
        }
    }

    /// The wait after try number `tried` (counting from 1), with jitter.
    pub(crate) fn pause(&self, tried: u32) -> Duration {
        let index = usize::try_from(tried.saturating_sub(1)).unwrap_or(0);
        let base = self
            .waits
            .get(index)
            .or_else(|| self.waits.last())
            .copied()
            .unwrap_or_default();
        let share = (self.random)().clamp(0.0, 1.0) * f64::from(self.jitter_percent) / 100.0;
        base + base.mul_f64(share)
    }
}

impl std::fmt::Debug for Retry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Retry")
            .field("tries", &self.tries)
            .field("waits", &self.waits)
            .finish_non_exhaustive()
    }
}

/// True for a failure that a retry may fix.
pub(crate) fn retryable(error: crate::api::ApiError) -> bool {
    use crate::api::ApiError;
    matches!(
        error,
        ApiError::Timeout | ApiError::Network | ApiError::Status(429 | 502 | 503 | 504)
    )
}

/// The wait that a `Retry-After` header asks for. `None` if the value cannot be read. Seconds are
/// plain digits (a huge number is kept as a huge wait). An HTTP date in the past is no wait.
pub fn retry_after(value: &str, now: SystemTime) -> Option<Duration> {
    let text = value.trim();
    if !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()) {
        return Some(Duration::from_secs(text.parse::<u64>().unwrap_or(u64::MAX)));
    }
    let at: SystemTime = if let Ok(date) = DateTime::parse_from_rfc2822(text) {
        date.into()
    } else {
        let naive = NaiveDateTime::parse_from_str(text, "%A, %d-%b-%y %H:%M:%S GMT")
            .or_else(|_| NaiveDateTime::parse_from_str(text, "%a %b %e %H:%M:%S %Y"))
            .ok()?;
        naive.and_utc().into()
    };
    Some(at.duration_since(now).unwrap_or(Duration::ZERO))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> SystemTime {
        // Sun, 06 Nov 1994 08:49:37 GMT
        SystemTime::UNIX_EPOCH + Duration::from_secs(784_111_777)
    }

    #[test]
    fn seconds_are_read_and_a_bad_value_is_absent() {
        assert_eq!(retry_after("0", now()), Some(Duration::ZERO));
        assert_eq!(retry_after(" 120 ", now()), Some(Duration::from_secs(120)));
        for bad in ["", "-5", "1.5", "abc", "5 s", "+5", "0x10", "Retry"] {
            assert_eq!(retry_after(bad, now()), None, "{bad:?}");
        }
        assert_eq!(
            retry_after("99999999999999999999999", now()),
            Some(Duration::from_secs(u64::MAX))
        );
    }

    #[test]
    fn the_three_http_date_forms_are_read() {
        let later = Some(Duration::from_secs(90));
        assert_eq!(
            retry_after("Sun, 06 Nov 1994 08:51:07 GMT", now()),
            later,
            "IMF-fixdate"
        );
        assert_eq!(
            retry_after("Sunday, 06-Nov-94 08:51:07 GMT", now()),
            later,
            "RFC 850"
        );
        assert_eq!(
            retry_after("Sun Nov  6 08:51:07 1994", now()),
            later,
            "asctime"
        );
        assert_eq!(
            retry_after("Sun, 06 Nov 1994 08:00:00 GMT", now()),
            Some(Duration::ZERO),
            "a date in the past is no wait"
        );
        assert_eq!(retry_after("Sun, 99 Nov 1994 08:00:00 GMT", now()), None);
    }

    #[test]
    fn the_pause_grows_with_the_try_and_jitter_stays_inside_its_limit() {
        let mut policy = Retry::standard(Arc::new(now));
        policy.random = Arc::new(|| 0.0);
        assert_eq!(policy.pause(1), Duration::from_secs(1));
        assert_eq!(policy.pause(2), Duration::from_secs(2));
        policy.random = Arc::new(|| 0.999);
        let longest = policy.pause(1);
        assert!(longest > Duration::from_secs(1) && longest <= Duration::from_millis(1200));
    }
}
