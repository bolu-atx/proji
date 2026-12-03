//! How many requests proji makes, and how near Jira's rate limit is (story 6.5).
//!
//! - **What counts:** every try that is sent, so each retry and each change too. `api.rs` records them
//!   in the only two places that send. Redirects that a read follows are not counted.
//! - **The light uses what Jira says, not the count:** Jira's burst limits are for each site and
//!   endpoint, and other tools can use the same limit. No fixed limit is used: Jira sends it.
//! - **What is kept:** numbers and times only, in memory, for at most an hour. No address, ID, name,
//!   query or token. There is one record for the whole app since it started ([`shared`]).
//! - It sends nothing, and nothing here decides when a request goes out.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use nsh_core::prelude::{JsObject, PropEnum};
use reqwest::header::HeaderMap;

use crate::sync::clock::{Mono, monotonic};

const MINUTE: Duration = Duration::from_secs(60);
const HOUR: Duration = Duration::from_secs(3600);

/// What a request is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The search and the lookup of issues.
    Issues,
    /// Boards, sprints and their lists.
    Boards,
    /// One issue: its details, comments, project and choices.
    Details,
    /// A change.
    Changes,
    /// The account, projects, priorities and people.
    Other,
}

const KINDS: [(Kind, &str); 5] = [
    (Kind::Issues, "Issues"),
    (Kind::Boards, "Boards"),
    (Kind::Details, "Details"),
    (Kind::Changes, "Changes"),
    (Kind::Other, "Other"),
];

impl Kind {
    /// The kind of a read, from its path. The path is not kept.
    pub fn of_read(path: &str) -> Kind {
        let path = path.split('?').next().unwrap_or_default();
        if path.starts_with("/rest/agile/") || path.starts_with("/rest/software/") {
            Kind::Boards
        } else if path == "/rest/api/3/search/jql" || path == "/rest/api/3/issue/bulkfetch" {
            Kind::Issues
        } else if path.starts_with("/rest/api/3/issue/") || path.starts_with("/rest/dev-status/") {
            Kind::Details
        } else {
            Kind::Other
        }
    }
}

/// The light.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum UseLevel {
    /// No request yet, or Jira sent no limit information.
    NoData,
    /// Jira sent limit information, and nothing below applies.
    Ok,
    /// In the last minute Jira said that a limit is near, or at most 20% of one was left.
    Near,
    /// Jira limited a request in the last minute, or it asked proji to wait and the wait is not over.
    Limited,
}

/// What the panel shows, ready to draw.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct RequestUse {
    /// The light.
    pub level: UseLevel,
    /// The word below the light.
    pub word: String,
    /// The lines of the tooltip. The first one says what the light means.
    pub lines: Vec<String>,
    /// What a screen reader says.
    pub name: String,
}

/// What was left of a limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Left {
    remaining: u64,
    limit: u64,
}

impl Left {
    /// True if `self` is a smaller part of its limit than `other`.
    fn less_than(self, other: Left) -> bool {
        u128::from(self.remaining) * u128::from(other.limit)
            < u128::from(other.remaining) * u128::from(self.limit)
    }

    fn is_low(self) -> bool {
        u128::from(self.remaining) * 5 <= u128::from(self.limit)
    }
}

#[derive(Debug, Default)]
struct State {
    /// The tries of each second that had one.
    tries: VecDeque<(u64, [u32; KINDS.len()])>,
    /// The least that was left in each second of the last minute.
    left: VecDeque<(u64, Left)>,
    /// True once Jira sent limit information.
    informed: bool,
    /// When Jira last said that a limit is near.
    near_at: Option<Duration>,
    /// When Jira limited a request, in the last hour.
    limited: VecDeque<Duration>,
    /// When the last wait that Jira asked for ends.
    wait_until: Option<Duration>,
}

/// The record.
pub struct Usage {
    clock: Mono,
    state: Mutex<State>,
}

/// The record of this app.
pub fn shared() -> Arc<Usage> {
    static SHARED: OnceLock<Arc<Usage>> = OnceLock::new();
    SHARED
        .get_or_init(|| Arc::new(Usage::new(monotonic())))
        .clone()
}

fn number(headers: &HeaderMap, name: &str) -> Option<u64> {
    headers.get(name)?.to_str().ok()?.trim().parse().ok()
}

fn count(number: u32, one: &str, many: &str) -> String {
    format!("{number} {}", if number == 1 { one } else { many })
}

impl Usage {
    /// An empty record.
    pub fn new(clock: Mono) -> Self {
        Self {
            clock,
            state: Mutex::default(),
        }
    }

    /// The numbers stay usable after a panic elsewhere.
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// One try goes out now. A change is every request that is not a read.
    pub fn sent(&self, kind: Kind) {
        let now = (self.clock)();
        let mut state = self.state();
        let second = now.as_secs();
        if state.tries.back().is_none_or(|(at, _)| *at != second) {
            state.tries.push_back((second, [0; KINDS.len()]));
        }
        if let Some((_, counts)) = state.tries.back_mut()
            && let Some(place) = KINDS.iter().position(|(one, _)| *one == kind)
        {
            counts[place] = counts[place].saturating_add(1);
        }
        state.forget(now);
    }

    /// Jira answered. `wait` is the `Retry-After` of a 429 or 503, if it could be read.
    pub fn answered(&self, status: u16, headers: &HeaderMap, wait: Option<Duration>) {
        let now = (self.clock)();
        let mut state = self.state();
        let limit = number(headers, "x-ratelimit-limit").filter(|limit| *limit > 0);
        let remaining = number(headers, "x-ratelimit-remaining");
        // More left than the limit makes no sense, so it says nothing.
        if let (Some(limit), Some(remaining)) = (limit, remaining)
            && remaining <= limit
        {
            let left = Left { remaining, limit };
            let second = now.as_secs();
            state.informed = true;
            match state.left.back_mut() {
                Some((at, least)) if *at == second => {
                    if left.less_than(*least) {
                        *least = left;
                    }
                }
                _ => state.left.push_back((second, left)),
            }
        }
        // One `true` is enough if the header comes more than once.
        for value in headers.get_all("x-ratelimit-nearlimit") {
            let near = value.to_str().unwrap_or_default().trim();
            if near.eq_ignore_ascii_case("true") {
                state.near_at = Some(now);
                state.informed = true;
            }
            state.informed |= near.eq_ignore_ascii_case("false");
        }
        if status == 429 {
            state.limited.push_back(now);
        }
        if let Some(wait) = wait.filter(|_| matches!(status, 429 | 503)) {
            // The engine never waits longer than this either.
            let until = now + wait.min(crate::api::HOLD_LIMIT);
            state.wait_until = Some(state.wait_until.map_or(until, |old| old.max(until)));
        }
        state.forget(now);
    }

    /// What the panel shows now.
    pub fn read(&self) -> RequestUse {
        let now = (self.clock)();
        let mut state = self.state();
        state.forget(now);
        state.view(now)
    }
}

impl State {
    /// Drops what is too old.
    fn forget(&mut self, now: Duration) {
        let second = now.as_secs();
        let old = |at: u64, age: Duration| second.saturating_sub(at) >= age.as_secs();
        while self.tries.front().is_some_and(|(at, _)| old(*at, HOUR)) {
            self.tries.pop_front();
        }
        while self.left.front().is_some_and(|(at, _)| old(*at, MINUTE)) {
            self.left.pop_front();
        }
        while self
            .limited
            .front()
            .is_some_and(|at| now.saturating_sub(*at) >= HOUR)
        {
            self.limited.pop_front();
        }
        self.wait_until = self.wait_until.filter(|until| *until > now);
    }

    /// `forget` ran just before.
    fn view(&self, now: Duration) -> RequestUse {
        let recent = |at: &Duration| now.saturating_sub(*at) < MINUTE;
        let mut least: Option<Left> = None;
        for (_, left) in &self.left {
            if least.is_none_or(|old| left.less_than(old)) {
                least = Some(*left);
            }
        }
        let level = if self.wait_until.is_some() || self.limited.back().is_some_and(recent) {
            UseLevel::Limited
        } else if self.near_at.as_ref().is_some_and(recent) || least.is_some_and(Left::is_low) {
            UseLevel::Near
        } else if self.informed {
            UseLevel::Ok
        } else {
            UseLevel::NoData
        };
        let mut hour = [0u32; KINDS.len()];
        let mut minute = 0u32;
        for (at, counts) in &self.tries {
            for (sum, one) in hour.iter_mut().zip(counts) {
                *sum = sum.saturating_add(*one);
            }
            if now.as_secs().saturating_sub(*at) < MINUTE.as_secs() {
                minute = minute.saturating_add(counts.iter().sum());
            }
        }
        let total: u32 = hour.iter().sum();
        let (word, meaning) = match level {
            UseLevel::NoData if total == 0 => ("No data", "No requests to Jira yet"),
            UseLevel::NoData => ("No data", "Jira sent no limit information"),
            UseLevel::Ok => ("OK", "Not near Jira's rate limit"),
            UseLevel::Near => ("Near", "Near Jira's rate limit"),
            // A 503 with a wait can be maintenance: only a 429 is the rate limit.
            UseLevel::Limited if self.limited.is_empty() => ("Limited", "Jira asked proji to wait"),
            UseLevel::Limited => ("Limited", "Jira is limiting requests"),
        };
        let mut lines = vec![meaning.to_owned()];
        if let Some(until) = self.wait_until {
            let seconds = until.saturating_sub(now).as_millis().div_ceil(1000);
            lines.push(match seconds {
                0..=90 => format!("Wait: {seconds} s left"),
                _ => format!("Wait: {} min left", seconds.div_ceil(60)),
            });
        }
        lines.push(format!(
            "Last minute: {}",
            count(minute, "request", "requests")
        ));
        lines.push(format!(
            "Last hour: {}",
            count(total, "request", "requests")
        ));
        if total > 0 {
            let kinds: Vec<String> = KINDS
                .iter()
                .zip(hour)
                .filter(|(_, number)| *number > 0)
                .map(|((_, name), number)| format!("{name} {number}"))
                .collect();
            lines.push(kinds.join(" · "));
        }
        if let Some(Left { remaining, limit }) = least {
            lines.push(format!(
                "Least left in the last minute: {remaining} of {limit}"
            ));
        }
        let limited = u32::try_from(self.limited.len()).unwrap_or(u32::MAX);
        if limited > 0 {
            lines.push(format!(
                "Limited by Jira in the last hour: {}",
                count(limited, "time", "times")
            ));
        }
        RequestUse {
            level,
            word: word.to_owned(),
            name: format!("Jira requests: {word}. {}.", lines.join(". ")),
            lines,
        }
    }
}

#[cfg(test)]
#[path = "usage_tests.rs"]
mod tests;
