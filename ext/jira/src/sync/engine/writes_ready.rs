//! The checks before a change, with its client (see the layers in `writes.rs`). The only request
//! that can go out here is `/myself`.

use std::sync::Arc;

use super::Engine;
use super::details::{Flow, Mode, on_blocking};
use super::real::Real;
use super::writes::{Need, Ready, Sender, answer, text_answer};
use crate::detail_view::RefreshOutcome;
use crate::pending::Words;
use crate::permission::{Action, Refusal};
use crate::store::name;
use crate::writes::WriteClient;
use crate::writes_view::{AnswerKind, WriteAnswer, say};

impl Engine {
    /// Everything a write needs, or the answer that says why not. See the layers in the module
    /// text. The only request that can go out here is `/myself`, and only after the first checks.
    pub(super) async fn ready(
        self: &Arc<Self>,
        issue_id: &str,
        mode: Mode,
        need: Need,
    ) -> Result<Ready, Box<WriteAnswer>> {
        self.ready_or_later(issue_id, mode, need, &mut false).await
    }

    /// [`Engine::ready`] that also says if the problem can pass without a person (no connection, or
    /// Jira asks to wait): it sets `later`. Only a queued change uses it.
    pub(super) async fn ready_or_later(
        self: &Arc<Self>,
        issue_id: &str,
        mode: Mode,
        need: Need,
        later: &mut bool,
    ) -> Result<Ready, Box<WriteAnswer>> {
        let no = |words: Words| answer(AnswerKind::NotSent, None, issue_id, words, false);
        let not_here = |words: Words| answer(AnswerKind::NotSent, None, issue_id, words, true);
        if self.cancel.is_set() {
            return Err(Box::new(no(say::gate_closed())));
        }
        let test = name::is_test_name(&self.db_name);
        // A real site, before anything: only with a permission. `move_issues` has already refused each
        // move that no permission can allow. A check of an unclear change only reads.
        // It is read once here, so that a difference from the one kept for the screens is not lost.
        let mut found = None;
        if !test && need != Need::Check {
            match self.permission().await {
                Ok(read) if read.permission.is_some() => found = Some(read),
                Ok(_) => {
                    return Err(Box::new(not_here(say::real_refused(Refusal::NoPermission))));
                }
                Err(words) => return Err(Box::new(not_here(words))),
            }
        }
        let prepare = self.prepare.clone();
        let prepared = on_blocking(move || prepare())
            .await
            .map_err(|_| Box::new(no(say::read_failed())))?;
        let prepared = match prepared {
            Ok(prepared) => prepared,
            Err(failure) => {
                return Err(Box::new(text_answer(
                    AnswerKind::NotSent,
                    issue_id,
                    &failure.problem.title,
                    &failure.problem.fix,
                )));
            }
        };
        // A test data file goes only to a test server, and a real one only to its site.
        if prepared.client.endpoint().local != test {
            return Err(Box::new(not_here(say::live_unavailable())));
        }
        if self.hold().is_some() {
            *later = true;
            return Err(Box::new(no(say::gate_closed())));
        }
        let scope = self.scope().await.map_err(|words| {
            // An outbox that cannot be used makes changes unavailable, not just refused.
            let unavailable = words.title == say::outbox_unavailable().title;
            Box::new(answer(
                AnswerKind::NotSent,
                None,
                issue_id,
                words,
                unavailable,
            ))
        })?;
        // What is allowed on a real site is checked with the saved data, before any request.
        let action = match need {
            Need::Read(action) | Need::Write(action) => Some(action),
            Need::Move => Some(Action::Move),
            Need::Check => None,
        };
        if let (Some(found), Some(action)) = (&found, action) {
            let checked = self
                .real_before(
                    found,
                    prepared.client.endpoint(),
                    &scope.account,
                    issue_id,
                    action,
                )
                .await;
            if let Err(words) = checked {
                return Err(Box::new(not_here(words)));
            }
        }
        let mine = self.new_cancel();
        let client = match self.details_client(&scope.account, None, mode, &mine).await {
            Ok((client, _)) => self.gated(&client, mode),
            Err(Flow::Halt(_)) => return Err(Box::new(no(say::gate_closed()))),
            Err(Flow::Done(parts)) => {
                *later = matches!(
                    parts.outcome,
                    RefreshOutcome::Offline | RefreshOutcome::Waiting
                );
                return Err(Box::new(text_answer(
                    AnswerKind::NotSent,
                    issue_id,
                    "Jira could not be checked",
                    parts.text.as_deref().unwrap_or("Try again."),
                )));
            }
        };
        let sender = if test {
            match WriteClient::for_test_server(&client) {
                Some(writer) => Sender::Test(writer),
                None => return Err(Box::new(not_here(say::live_unavailable()))),
            }
        } else if client.endpoint().local {
            // The kept client must be one for the real site too.
            return Err(Box::new(not_here(say::live_unavailable())));
        } else if let Some(action) = action {
            let Some(permission) = found.and_then(|found| found.permission) else {
                return Err(Box::new(not_here(say::real_refused(Refusal::NoPermission))));
            };
            let source = self.settings_source.clone();
            let Some(settings) = on_blocking(move || source())
                .await
                .ok()
                .and_then(Result::ok)
            else {
                return Err(Box::new(no(say::read_failed())));
            };
            Sender::Real(Real {
                action,
                settings,
                permission,
            })
        } else {
            Sender::ReadOnly
        };
        Ok(Ready {
            scope,
            client,
            sender,
            mine,
        })
    }
}
