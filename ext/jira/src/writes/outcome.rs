//! The result of one write: done, rejected, not sent, or unclear.
//!
//! - `Done`: the write clearly worked (a comment also carries its new ID).
//! - `Rejected`: Jira clearly said no before changing anything. The per-write
//!   tables in [`apply`] say which statuses are clear for each endpoint.
//! - `NotSent`: nothing was sent. The gate was closed, the input was bad, or
//!   the endpoint is not a test server. A refused connection counts only if
//!   reqwest proved it (`is_connect()`), else it is `Unclear`.
//! - `Unclear`: it might have been done. A timeout, a broken connection after
//!   sending, any 5xx, a reply that cannot be read after a success status,
//!   3xx, 409, 429, and everything not listed as clear. If in doubt, unclear.
//!
//! Ready error texts (a title and what to do) never hold Jira's reply text,
//! the comment, a name, the token or an email. An unclear result always says
//! that it is not known whether the change was made. `Debug` output never
//! shows comment text or the token.

use std::time::Duration;

/// What one write came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteOutcome {
    /// The write clearly worked.
    Done,
    /// Jira clearly said no before changing anything.
    Rejected,
    /// Nothing was sent: the gate was closed, the input was bad, or the
    /// endpoint is not a test server.
    NotSent,
    /// It might have been done. It is not known whether the change was made.
    Unclear,
}

/// The result of one write request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WriteResult {
    /// What the write came to.
    pub outcome: WriteOutcome,
    /// The new comment's ID, for a comment that clearly worked. Otherwise
    /// `None`: an ID is never guessed from an unclear reply.
    pub comment_id: Option<String>,
    /// The `Retry-After` wait Jira asked for, if one could be read. The
    /// caller decides what to do with it; the write is never retried here.
    pub wait: Option<Duration>,
    /// The HTTP status of a clear rejection, and 401 also for an unclear result, so that the engine
    /// can pause on it. It never decides what the change came to. `None` for every other result.
    pub status: Option<u16>,
    /// A short title for the screen. Holds no data from Jira or the request.
    pub title: &'static str,
    /// What to do next. Holds no data from Jira or the request.
    pub what_to_do: &'static str,
}

impl WriteResult {
    /// A clear success.
    pub fn done(title: &'static str, what_to_do: &'static str) -> Self {
        Self {
            outcome: WriteOutcome::Done,
            comment_id: None,
            wait: None,
            status: None,
            title,
            what_to_do,
        }
    }

    /// A clear success that made a comment.
    pub fn done_comment(id: String) -> Self {
        Self {
            outcome: WriteOutcome::Done,
            comment_id: Some(id),
            wait: None,
            status: None,
            title: "Comment added",
            what_to_do: "The comment is on the issue.",
        }
    }

    /// Jira clearly said no before changing anything.
    pub fn rejected(title: &'static str, what_to_do: &'static str) -> Self {
        Self {
            outcome: WriteOutcome::Rejected,
            comment_id: None,
            wait: None,
            status: None,
            title,
            what_to_do,
        }
    }

    /// Jira clearly said no with this HTTP status.
    pub fn rejected_by(status: u16, title: &'static str, what_to_do: &'static str) -> Self {
        Self {
            status: Some(status),
            ..Self::rejected(title, what_to_do)
        }
    }

    /// Nothing was sent.
    pub fn not_sent(title: &'static str, what_to_do: &'static str) -> Self {
        Self {
            outcome: WriteOutcome::NotSent,
            comment_id: None,
            wait: None,
            status: None,
            title,
            what_to_do,
        }
    }

    /// It might have been done.
    pub fn unclear(title: &'static str, what_to_do: &'static str, wait: Option<Duration>) -> Self {
        Self {
            outcome: WriteOutcome::Unclear,
            comment_id: None,
            wait,
            status: None,
            title,
            what_to_do,
        }
    }
}

/// The ready texts for a transport failure that sent nothing provable.
pub fn not_sent_transport(is_held: bool) -> WriteResult {
    if is_held {
        WriteResult::not_sent(
            "Sync is holding requests",
            "Wait until the hold ends, then try again.",
        )
    } else {
        WriteResult::not_sent(
            "Could not reach the server",
            "Check the connection, then try again.",
        )
    }
}

/// The ready texts for an unclear transport failure.
pub fn unclear_transport(wait: Option<Duration>) -> WriteResult {
    WriteResult::unclear(
        "Not known whether the change was made",
        "The request may have reached the server. Check the issue in Jira before trying again.",
        wait,
    )
}

/// The ready texts for an unclear HTTP status.
pub fn unclear_status(wait: Option<Duration>) -> WriteResult {
    WriteResult::unclear(
        "Not known whether the change was made",
        "The server gave an answer that is not a clear yes or no. Check the issue in Jira before trying again.",
        wait,
    )
}

/// The ready texts for a redirect that was not followed.
pub fn unclear_redirect() -> WriteResult {
    WriteResult::unclear(
        "Not known whether the change was made",
        "The server asked to go elsewhere, and the request was not followed. Check the issue in Jira before trying again.",
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_output_holds_no_request_data() {
        let result = WriteResult::done_comment("10000".to_owned());
        let shown = format!("{result:?}");
        assert!(
            shown.contains("10000"),
            "the ID is the only data it may hold"
        );
        assert!(!shown.contains("FAKE"), "no test-only marker");
        let unclear = unclear_transport(None);
        assert!(unclear.title.contains("Not known"));
        assert!(unclear.what_to_do.contains("before trying again"));
    }

    #[test]
    fn unclear_always_says_the_change_is_unknown() {
        for result in [
            unclear_transport(None),
            unclear_status(None),
            unclear_redirect(),
        ] {
            assert_eq!(result.outcome, WriteOutcome::Unclear);
            assert!(
                result.title.contains("Not known")
                    || result.what_to_do.contains("Not known")
                    || result.what_to_do.contains("not a clear yes or no")
                    || result.what_to_do.contains("not followed"),
                "unclear must say the change is unknown: {result:?}"
            );
        }
    }
}
