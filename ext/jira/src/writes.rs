//! Jira writes for the LOCAL TEST SERVER ONLY (stories 8.1 to 8.4).
//!
//! A live Jira write has NOT been approved. It must stay IMPOSSIBLE for this
//! code to send a write to a real site:
//!
//! - The only way to make a [`WriteClient`] is
//!   [`WriteClient::for_test_server`], which gives one only if
//!   `client.endpoint().local` is true (the endpoint came from `JIRA_API_BASE`
//!   pointing at a loopback address). Its fields are private, with no other
//!   constructor, no `Default`, and no way to change the endpoint later.
//! - Every write method is on `WriteClient`, and checks `endpoint().local`
//!   AGAIN just before it sends. There is no flag, setting, environment
//!   variable or feature that changes this. Allowing live writes needs a
//!   separate change that the user approves.
//! - Writes go through `Client::send_once` (which refuses a non-local
//!   endpoint itself, never retries, and never follows a redirect through its
//!   own `Policy::none` client), so a write is sent at most once.
//!
//! Reads (allowed changes, assignable people, one comment page) are methods on
//! [`crate::api::Client`] in [`reads`]: they may run against any endpoint and
//! may retry. Every write is a method on [`WriteClient`] in [`apply`].
//!
//! The result of each write is a [`WriteResult`]: `Done` (with the new comment
//! ID for a comment), `Rejected` (Jira clearly said no before changing
//! anything), `NotSent` (the gate was closed, the input was bad, or the
//! endpoint is not a test server), or `Unclear` (it might have been done). If
//! in doubt, it is `Unclear`. Never retried. Any `Retry-After` wait is
//! returned for the caller to use.

pub mod apply;
pub mod batches;
pub mod ids;
pub mod labels;
pub mod outcome;
pub mod reads;
pub mod text;

pub use apply::{BatchMoveResult, RankTo};
pub use batches::{RankStep, rank_plan, split_groups};
pub use ids::{is_account_id, is_change_id, is_issue_id, is_numeric_id};
pub use outcome::{WriteOutcome, WriteResult};
pub use reads::{AllowedChange, AssignablePerson, CommentPage, CurrentValues};
pub use text::{MAX_COMMENT_CHARS, comment_adf};

use crate::api::Client;

/// A write client for the local test server. See the module text.
#[derive(Clone, Debug)]
pub struct WriteClient {
    client: Client,
}

impl WriteClient {
    /// Gives a write client only if `client` points at a local test server
    /// (`endpoint().local`). A client for a real site gives `None`, and
    /// nothing is sent. This is the ONLY constructor.
    pub fn for_test_server(client: &Client) -> Option<Self> {
        if client.endpoint().local {
            Some(Self {
                client: client.clone(),
            })
        } else {
            None
        }
    }

    /// True if the endpoint is still a local test server. Every write method
    /// checks this again just before it sends.
    fn is_local(&self) -> bool {
        self.client.endpoint().local
    }

    /// The inner client, for the write methods in [`apply`].
    pub(crate) fn inner(&self) -> &Client {
        &self.client
    }
}
