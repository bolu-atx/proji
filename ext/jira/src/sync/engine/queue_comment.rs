//! The checks of a queued comment before its claim (story 8.10, step 3). They take the place of
//! `queue_ask` for a comment:
//!
//! 1. The saved draft must still be the one that was queued: the same edit number and the same
//!    text. If not, nothing is sent, and the newer draft stays.
//! 2. The complete list of the issue's comment IDs, so that a lost answer can be checked later.
//!    No connection or a rate limit lets the comment wait for the rest of its time. Any other
//!    failure sends nothing: the change ends as not sent, with "Needs your answer". Posting the
//!    same draft again asks the question, and a yes skips only this read, only for that post
//!    (`Pass::unchecked`, in memory: a restart never uses it).

use super::Engine;
use super::queue::Pass;
use super::queue_ask::{Asked, passes};
use super::writes::{Ready, on_outbox};
use crate::pending::{ChangeKind, CommentChange, PendingChange};
use crate::writes_view::say;

impl Engine {
    /// The new body of the queued comment, with the comment IDs that were read, or why it may not
    /// be claimed now.
    pub(super) async fn comment_ask(
        &self,
        ready: &Ready,
        change: &PendingChange,
        draft_edit: Option<i64>,
        pass: &Pass,
    ) -> Result<ChangeKind, Asked> {
        let ChangeKind::Comment(comment) = change.kind() else {
            return Err(Asked::No(crate::pending::words::bad_input()));
        };
        let (site, account, issue) = (
            change.site().to_owned(),
            change.account().to_owned(),
            comment.issue_id.clone(),
        );
        let draft = on_outbox(&ready.scope.outbox, move |outbox| {
            outbox.read_draft(&site, &account, &issue)
        })
        .await
        .map_err(|_| Asked::Later)?;
        let same = draft.is_some_and(|draft| {
            Some(draft.edit_no) == draft_edit
                && CommentChange::from_text(&comment.issue_id, &comment.draft_id, &draft.text, None)
                    .is_ok_and(|now| now.body == comment.body)
        });
        if !same {
            return Err(Asked::No(say::draft_changed()));
        }
        if pass.unchecked {
            return Ok(change.kind().clone());
        }
        match ready.client.all_comments(&comment.issue_id).await {
            Ok(list) => {
                let mut checked = comment.clone();
                checked.known_ids = Some(list.into_iter().map(|one| one.id).collect());
                Ok(ChangeKind::Comment(checked))
            }
            Err(error) => {
                self.read_failed_at(error, pass.mine.generation());
                if passes(error) {
                    Err(Asked::Later)
                } else {
                    Err(Asked::No(say::comment_needs_answer()))
                }
            }
        }
    }
}
