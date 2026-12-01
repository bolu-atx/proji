//! Jira writes (stories 8.1 to 8.6).
//!
//! A write goes to one of two places, and nowhere else:
//!
//! - **A local test server.** [`WriteClient::for_test_server`] gives a client only if
//!   `client.endpoint().local` is true (the endpoint came from `JIRA_API_BASE` pointing at a
//!   loopback address).
//! - **A real site, for one permitted request** (story 8.6). [`WriteClient::with_permit`] takes the
//!   [`Permit`] that `Engine::real_permit` got for one method and address, after every check. Sending
//!   uses it up. A move's permit also covers the body (story 8.9). There is no permit for a rank, for
//!   several issues or for a kanban board: those ask for a test server themselves.
//!
//! Its fields are private, there is no `Default`, and the endpoint never changes. Every write method
//! checks again just before it sends, and writes go through `Client::send_once`, which refuses any
//! other address itself, never retries, and never follows a redirect through its own `Policy::none`
//! client. So a write is sent at most once.
//!
//! Reads (allowed changes, assignable people, one comment page) are methods on
//! [`crate::api::Client`] in [`reads`]: they may run against any endpoint and
//! may retry. Every write is a method on [`WriteClient`] in [`apply`].
//!
//! The result of each write is a [`WriteResult`]: `Done` (with the new comment
//! ID for a comment), `Rejected` (Jira clearly said no before changing
//! anything), `NotSent` (the gate was closed, the input was bad, or this request
//! is not allowed), or `Unclear` (it might have been done). If in doubt, it is
//! `Unclear`. Never retried. Any `Retry-After` wait is returned for the caller to use.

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

use std::sync::{Arc, Mutex};

use crate::api::Client;
use crate::sync::engine::real::permit::Permit;

/// A client that may send changes: to a local test server, or one permitted request to a real site.
/// See the module text.
#[derive(Clone, Debug)]
pub struct WriteClient {
    client: Client,
    /// The permit that is not used yet. A copy of this client shares it.
    permit: Arc<Mutex<Option<Permit>>>,
}

impl WriteClient {
    /// Gives a write client only if `client` points at a local test server
    /// (`endpoint().local`). A client for a real site gives `None`, and
    /// nothing is sent.
    pub fn for_test_server(client: &Client) -> Option<Self> {
        client.endpoint().local.then(|| Self {
            client: client.clone(),
            permit: Arc::default(),
        })
    }

    /// A write client for the ONE request that `permit` allows on a real site. A local test server
    /// gives `None`: it needs no permit, and a permit counts for nothing there.
    pub(crate) fn with_permit(client: &Client, permit: Permit) -> Option<Self> {
        (!client.endpoint().local).then(|| Self {
            client: client.clone(),
            permit: Arc::new(Mutex::new(Some(permit))),
        })
    }

    /// True while a permit is waiting to be used.
    fn holds_permit(&self) -> bool {
        self.permit.lock().is_ok_and(|permit| permit.is_some())
    }

    /// The same for a permit that is for a move.
    fn holds_move_permit(&self) -> bool {
        self.permit
            .lock()
            .is_ok_and(|permit| permit.as_ref().is_some_and(Permit::is_move))
    }

    /// Takes the permit: it can be used once.
    pub(crate) fn take_permit(&self) -> Option<Permit> {
        self.permit.lock().ok().and_then(|mut permit| permit.take())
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
