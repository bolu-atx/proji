//! The bodies of the Session methods that move and rank issues (story 8.4). A `#[class]` can have
//! only one `impl` block, so the methods themselves are in `library.rs`. The rules, the checks and
//! the words are in `sync/engine/moves*.rs` and `pending/moves.rs`. Written, not run.

use nsh_core::prelude::*;

use crate::library::Session;
use crate::moves_view::{IssueMoveRequest, MoveAnswer};
use crate::writes_view::{AllowedChanges, say};

impl Session {
    /// The body of `move_issues` in `library.rs`. With no open library the answer is "changes are
    /// not available", and nothing was sent.
    pub(super) async fn move_issues_now(
        this: Instance<Self>,
        request: IssueMoveRequest,
    ) -> Result<MoveAnswer, String> {
        let closed = MoveAnswer::refused(say::outbox_unavailable(), &request.issues, true);
        Self::with_engine(this, closed, move |engine| async move {
            engine.move_issues(request).await
        })
        .await
    }

    /// The body of `column_moves` in `library.rs`.
    pub(super) async fn column_moves_now(
        this: Instance<Self>,
        issue_id: String,
        status_ids: Vec<String>,
    ) -> Result<AllowedChanges, String> {
        let closed = Self::closed_allowed(issue_id.clone());
        Self::with_engine(this, closed, move |engine| async move {
            engine.column_moves(issue_id, status_ids).await
        })
        .await
    }
}
