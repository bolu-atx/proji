//! Helpers for the Session methods of changes to Jira (stories 8.1 to 8.3). A `#[class]` can have
//! only one `impl` block, so the methods themselves are in `library.rs`; this plain `impl` holds
//! what they share. The rules, the words and the checks that keep every write to a local test
//! server are in `sync/engine/writes*.rs`.

use std::future::Future;
use std::sync::Arc;

use nsh_core::prelude::*;

use crate::library::{Session, stopped};
use crate::sync::engine::Engine;
use crate::sync::engine::writes_actions::Target;
use crate::writes_view::{
    AllowedChanges, AnswerKind, ChangesAvailable, ChangesRead, DraftRead, DraftSaved, LabelChoices,
    ParentChoices, PeoplePage, WriteAnswer, say,
};

fn sentence(words: crate::pending::Words) -> String {
    format!(
        "{}. {}",
        words.title.trim_end_matches('.'),
        words.what_to_do
    )
}

impl Session {
    /// The body of `read_changes` in `library.rs`.
    pub(super) async fn read_changes_now(
        this: Instance<Self>,
        issue_id: String,
    ) -> Result<ChangesRead, String> {
        let closed = Self::closed_changes(&issue_id);
        Self::with_engine(this, closed, move |e| async move {
            e.read_changes((!issue_id.is_empty()).then_some(issue_id))
                .await
        })
        .await
    }

    /// The body of `change_status` in `library.rs`.
    pub(super) async fn change_status_now(
        this: Instance<Self>,
        issue_id: String,
        list: u32,
        change_id: String,
    ) -> Result<WriteAnswer, String> {
        let closed = Self::closed_answer(issue_id.clone());
        Self::with_engine(this, closed, move |e| async move {
            e.change_status(issue_id, list, change_id).await
        })
        .await
    }

    /// The body of `changes_available` in `library.rs`. Read only: no request, no file. The words
    /// about a real site come from the permission as it was last read or saved.
    pub(crate) fn changes_available_now(engine: Option<&Arc<Engine>>) -> ChangesAvailable {
        let words = match engine {
            None => say::outbox_unavailable(),
            Some(engine) if engine.changes_here() => {
                let real = engine.real_note();
                return ChangesAvailable {
                    available: true,
                    text: None,
                    note: real.as_ref().map(|real| real.note.clone()),
                    badge: real.map(|real| real.badge),
                };
            }
            Some(_) => say::live_unavailable(),
        };
        ChangesAvailable {
            available: false,
            text: Some(sentence(words)),
            note: None,
            badge: None,
        }
    }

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

    pub(crate) async fn search_people_now(
        this: Instance<Self>,
        issue_id: String,
        query: String,
        start_at: u32,
    ) -> Result<PeoplePage, String> {
        let closed = Self::closed_people(issue_id.clone(), query.clone(), start_at);
        Self::with_engine(this, closed, move |e| async move {
            e.search_people(issue_id, query, start_at).await
        })
        .await
    }

    pub(crate) async fn assign_now(
        this: Instance<Self>,
        issue_id: String,
        target: Target,
    ) -> Result<WriteAnswer, String> {
        let closed = Self::closed_answer(issue_id.clone());
        Self::with_engine(this, closed, move |e| async move {
            e.assign(issue_id, target).await
        })
        .await
    }

    pub(crate) async fn label_choices_now(
        this: Instance<Self>,
        issue_id: String,
        query: String,
    ) -> Result<LabelChoices, String> {
        let closed = LabelChoices {
            issue_id: issue_id.clone(),
            query: query.clone(),
            rows: Vec::new(),
            more: false,
            new_problem: None,
            text: Some(sentence(say::outbox_unavailable())),
        };
        Self::with_engine(this, closed, move |e| async move {
            e.label_choices(issue_id, query).await
        })
        .await
    }

    pub(crate) async fn change_label_now(
        this: Instance<Self>,
        issue_id: String,
        label: String,
        add: bool,
    ) -> Result<WriteAnswer, String> {
        let closed = Self::closed_answer(issue_id.clone());
        Self::with_engine(this, closed, move |e| async move {
            e.change_label(issue_id, label, add).await
        })
        .await
    }

    pub(crate) async fn parent_choices_now(
        this: Instance<Self>,
        issue_id: String,
        query: String,
    ) -> Result<ParentChoices, String> {
        let closed = ParentChoices {
            issue_id: issue_id.clone(),
            query: query.clone(),
            rows: Vec::new(),
            more: false,
            blocked: None,
            text: Some(sentence(say::outbox_unavailable())),
        };
        Self::with_engine(this, closed, move |e| async move {
            e.parent_choices(issue_id, query).await
        })
        .await
    }

    pub(crate) async fn change_parent_now(
        this: Instance<Self>,
        issue_id: String,
        parent_id: Option<String>,
    ) -> Result<WriteAnswer, String> {
        let closed = Self::closed_answer(issue_id.clone());
        Self::with_engine(this, closed, move |e| async move {
            e.change_parent(issue_id, parent_id).await
        })
        .await
    }

    /// The body of `check_change` in `library.rs`.
    pub(crate) async fn check_change_now(
        this: Instance<Self>,
        local_id: String,
    ) -> Result<WriteAnswer, String> {
        let closed = Self::closed_answer(String::new());
        Self::with_engine(this, closed, move |e| async move {
            e.check_change(local_id, true).await
        })
        .await
    }

    /// The body of `assignee_menu_opened` in `library.rs`.
    pub(crate) async fn assignee_menu_opened_now(
        this: Instance<Self>,
        issue_id: String,
    ) -> Result<(), String> {
        Self::with_engine(this, (), move |e| async move {
            e.assignee_menu_opened(issue_id).await
        })
        .await
    }

    /// The body of `cancel_change` in `library.rs`.
    pub(crate) async fn cancel_change_now(
        this: Instance<Self>,
        local_id: String,
    ) -> Result<WriteAnswer, String> {
        let closed = Self::closed_answer(String::new());
        Self::with_engine(this, closed, move |e| async move {
            e.cancel_change(local_id).await
        })
        .await
    }

    /// The body of `close_unclear_change` in `library.rs`.
    pub(crate) async fn close_unclear_change_now(
        this: Instance<Self>,
        local_id: String,
        warning_accepted: bool,
    ) -> Result<WriteAnswer, String> {
        let closed = Self::closed_answer(String::new());
        Self::with_engine(this, closed, move |e| async move {
            e.close_unclear_change(local_id, warning_accepted).await
        })
        .await
    }

    pub(crate) fn closed_answer(issue_id: String) -> WriteAnswer {
        let words = say::outbox_unavailable();
        WriteAnswer {
            kind: AnswerKind::NotSent,
            question: None,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_closed_session_says_changes_are_not_available() {
        let said = Session::changes_available_now(None);
        assert!(!said.available);
        assert!(said.text.is_some_and(|t| t.contains("not available")));
    }

    #[test]
    fn the_words_for_a_real_site_say_that_changes_are_not_available_yet() {
        let text = sentence(say::live_unavailable());
        assert!(text.contains("not available yet"), "{text}");
        assert!(text.contains("Open the issue in Jira"));
    }
}
