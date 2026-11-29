//! Helpers for the Session methods of changes to Jira (stories 8.1 to 8.3). A `#[class]` can have
//! only one `impl` block, so the methods themselves are in `library.rs`; this plain `impl` holds
//! what they share. The rules, the words and the checks that keep every write to a local test
//! server are in `sync/engine/writes*.rs`. Written, not run.

use std::future::Future;
use std::sync::Arc;

use nsh_core::prelude::*;

use crate::library::{Session, stopped};
use crate::sync::engine::Engine;
use crate::writes_view::{
    AllowedChanges, AnswerKind, ChangesRead, DraftRead, DraftSaved, PeoplePage, WriteAnswer, say,
};

fn sentence(words: crate::pending::Words) -> String {
    format!(
        "{}. {}",
        words.title.trim_end_matches('.'),
        words.what_to_do
    )
}

impl Session {
    /// Runs `work` on the engine, or gives `closed` when the saved issues are not open. A closed
    /// window or a stopped task is an `Err` with a sentence, never a panic.
    pub(crate) async fn with_engine<T, F, Fut>(
        this: Instance<Self>,
        closed: T,
        work: F,
    ) -> Result<T, String>
    where
        T: Send + 'static,
        F: FnOnce(Arc<Engine>) -> Fut + Send + 'static,
        Fut: Future<Output = T> + Send + 'static,
    {
        match this.with(|s| s.engine.clone()) {
            None => Ok(closed),
            Some(engine) => background(async move { work(engine).await })
                .await
                .map_err(stopped),
        }
    }

    pub(crate) fn closed_answer(issue_id: String) -> WriteAnswer {
        let words = say::outbox_unavailable();
        WriteAnswer {
            kind: AnswerKind::NotSent,
            local_id: None,
            issue_id,
            title: words.title.to_owned(),
            what_to_do: words.what_to_do.to_owned(),
            screen_name: words.screen_name.to_owned(),
            unavailable: true,
        }
    }

    pub(crate) fn closed_allowed(issue_id: String) -> AllowedChanges {
        AllowedChanges {
            issue_id,
            list: 0,
            current_status_id: None,
            changes: Vec::new(),
            text: Some(sentence(say::outbox_unavailable())),
        }
    }

    pub(crate) fn closed_changes(issue_id: &str) -> ChangesRead {
        ChangesRead {
            issue_id: (!issue_id.is_empty()).then(|| issue_id.to_owned()),
            changes: Vec::new(),
            problem: Some(sentence(say::outbox_unavailable())),
        }
    }

    pub(crate) fn closed_people(issue_id: String, query: String, start_at: u32) -> PeoplePage {
        PeoplePage {
            issue_id,
            query,
            start_at,
            people: Vec::new(),
            has_more: false,
            next_start: start_at,
            stale: false,
            text: Some(sentence(say::outbox_unavailable())),
        }
    }

    pub(crate) fn closed_saved(issue_id: String, edit_no: u32) -> DraftSaved {
        DraftSaved {
            issue_id,
            saved: false,
            edit_no,
            stale: false,
            too_long: false,
            text: Some(sentence(say::outbox_unavailable())),
        }
    }

    pub(crate) fn closed_draft(issue_id: String) -> DraftRead {
        DraftRead {
            issue_id,
            text: String::new(),
            edit_no: 0,
            problem: Some(sentence(say::outbox_unavailable())),
        }
    }
}
