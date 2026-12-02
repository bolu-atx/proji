//! The actions of the change flows (stories 8.1 to 8.3): the allowed status changes, the choice of
//! one, the search of people, the assignment, the drafts of comments and the posting. A status and
//! an assignee change go in the queue (`queue.rs`). A comment still ends in [`Engine::run_change`]
//! (see `writes.rs` for the order and the layers). All of them are `async`, return ready words, and never panic.

use std::sync::Arc;

use super::Engine;
use super::details::Mode;
use super::writes::{Need, Plan, Scope, answer, on_outbox};
use super::writes_state::{KeptList, LIST_FOR, SeenPerson};
use crate::pending::{AssigneeChange, ChangeKind, CommentChange, StatusChange, Words};
use crate::permission::Action;
use crate::store::outbox::{DraftSave, Extra};
use crate::store::seen::{self, Seen};
use crate::writes::reads::ASSIGNABLE_PAGE;
use crate::writes_view::{
    AllowedChangeRow, AllowedChanges, AnswerKind, DraftRead, DraftSaved, PeoplePage, PersonRow,
    QuestionKind, WriteAnswer, say,
};

/// Who an assignment is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// The checked account.
    Me,
    /// A person found by a search, by account ID.
    Person(String),
    /// Nobody: unassign.
    Nobody,
}

fn sentence(words: Words) -> String {
    format!(
        "{}. {}",
        words.title.trim_end_matches('.'),
        words.what_to_do
    )
}

/// Labels for the people of one page. Two people with the same display name get a short mark from
/// the end of their account IDs (as short as makes the marks differ), never an email.
pub fn labels(people: &[(String, Option<String>, bool)]) -> Vec<(String, bool)> {
    let name_of = |name: &Option<String>| {
        name.as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .unwrap_or("Person with no name")
            .to_owned()
    };
    people
        .iter()
        .map(|(account, name, active)| {
            let base = name_of(name);
            let same: Vec<&String> = people
                .iter()
                .filter(|(other, other_name, _)| {
                    other != account && name_of(other_name).to_lowercase() == base.to_lowercase()
                })
                .map(|(other, _, _)| other)
                .collect();
            let mut label = base;
            if !same.is_empty() {
                let mut length = 4.min(account.len());
                while length < account.len()
                    && same
                        .iter()
                        .any(|other| tail(other, length) == tail(account, length))
                {
                    length += 1;
                }
                label = format!("{label} (account ending {})", tail(account, length));
            }
            if !active {
                label.push_str(" (not active)");
            }
            (label, !same.is_empty())
        })
        .collect()
}

fn tail(text: &str, length: usize) -> &str {
    let start = text.len().saturating_sub(length);
    text.get(start..).unwrap_or(text)
}

impl Engine {
    /// Reads the allowed status changes of one issue, and what Jira shows for its status, just
    /// now. The list is kept for [`LIST_FOR`]: a choice must come from it.
    pub async fn allowed_status_changes(self: &Arc<Self>, issue_id: String) -> AllowedChanges {
        let none = |text: String| AllowedChanges {
            issue_id: issue_id.clone(),
            list: 0,
            current_status_id: None,
            changes: Vec::new(),
            text: Some(text),
        };
        let ready = match self
            .ready(&issue_id, Mode::Explicit, Need::Read(Action::Status))
            .await
        {
            Ok(ready) => ready,
            Err(no) => return none(format!("{}. {}", no.title, no.what_to_do)),
        };
        let changes = match ready.client.allowed_transitions(&issue_id).await {
            Ok(changes) => changes,
            Err(error) => {
                self.read_failed_at(error, ready.mine.generation());
                return none(sentence(say::read_failed()));
            }
        };
        let current = match ready.client.issue_current(&issue_id).await {
            Ok(current) => Some(current),
            Err(error) => {
                self.read_failed_at(error, ready.mine.generation());
                None
            }
        };
        let serial = {
            let mut state = self.writes();
            state.list_serial = state.list_serial.wrapping_add(1);
            let serial = state.list_serial;
            state.lists.insert(
                issue_id.clone(),
                KeptList {
                    serial,
                    at: (self.mono)(),
                    current: current.clone(),
                    changes: changes.clone(),
                },
            );
            serial
        };
        let known = current.as_ref().map(|c| c.status_id.clone());
        let rows = changes
            .iter()
            .map(|change| {
                let same = known.as_deref() == Some(change.to_id.as_str());
                let reason = if !change.available {
                    Some("Not available now. Open the issue in Jira.")
                } else if change.needs_fields {
                    Some("Needs more fields or is not clear. Open the issue in Jira.")
                } else if known.is_none() {
                    Some("The current status is not known. Try again.")
                } else if same {
                    Some("The issue is in this status already.")
                } else {
                    None
                };
                AllowedChangeRow {
                    id: change.id.clone(),
                    name: change.name.clone(),
                    to_id: change.to_id.clone(),
                    to_name: change.to_name.clone(),
                    to_category: change.to_category.clone(),
                    can_choose: reason.is_none(),
                    open_in_jira: !change.available || change.needs_fields,
                    reason: reason.map(str::to_owned),
                }
            })
            .collect();
        AllowedChanges {
            issue_id,
            list: serial,
            current_status_id: known.clone(),
            changes: rows,
            text: known.is_none().then(|| sentence(say::old_unknown())),
        }
    }

    /// The allowed status changes of one issue that lead into one board column (story 8.4):
    /// `status_ids` are the status IDs of that column. It is `allowed_status_changes` (a fresh read,
    /// the same list number, the same kept list), with only the changes whose new status is one of
    /// them. Read-only. A column move is then sent with `change_status` and the same `list`, so it
    /// has the same checks: the list must be recent, the change must be in it, available and need no
    /// fields, and the old status must be known and differ from the new one.
    pub async fn column_moves(
        self: &Arc<Self>,
        issue_id: String,
        status_ids: Vec<String>,
    ) -> AllowedChanges {
        let mut found = self.allowed_status_changes(issue_id).await;
        // `list` is 0 when the list could not be read: its `text` says why.
        if found.list == 0 {
            return found;
        }
        found
            .changes
            .retain(|change| status_ids.contains(&change.to_id));
        if found.changes.is_empty() && found.text.is_none() {
            found.text = Some(sentence(crate::pending::move_words::no_column_change()));
        }
        found
    }

    /// Changes the status with a change from the list that `allowed_status_changes` returned
    /// (`list` is its number). The list must be recent, the change must be in it, available and
    /// need no fields, and the old status must be known and differ from the new one.
    pub async fn change_status(
        self: &Arc<Self>,
        issue_id: String,
        list: u32,
        change_id: String,
    ) -> WriteAnswer {
        let begun = match self.queue_begin(&issue_id, Action::Status).await {
            Ok(begun) => begun,
            Err(no) => return *no,
        };
        let no = |words: Words| answer(AnswerKind::NotSent, None, &issue_id, words, false);
        let chosen = {
            let state = self.writes();
            let Some(kept) = state.lists.get(&issue_id) else {
                return no(say::list_old());
            };
            if kept.serial != list || (self.mono)().saturating_sub(kept.at) > LIST_FOR {
                return no(say::list_old());
            }
            let Some(change) = kept.changes.iter().find(|c| c.id == change_id) else {
                return no(say::open_in_jira());
            };
            (change.clone(), kept.current.clone())
        };
        let (change, current) = chosen;
        if !change.available || change.needs_fields || change.to_id.is_empty() {
            return no(say::open_in_jira());
        }
        let Some(current) = current else {
            return no(say::old_unknown());
        };
        if current.status_id == change.to_id {
            return no(say::nothing_to_change());
        }
        let plan = Plan {
            kind: ChangeKind::Status(StatusChange {
                issue_id: issue_id.clone(),
                transition_id: change.id,
                from_status: current.status_id,
                to_status: change.to_id,
            }),
            extra: Extra {
                to_name: Some(change.to_name),
                to_category: change.to_category,
            },
            draft_edit: None,
            warning: false,
        };
        self.queue_add(begun, plan).await
    }

    /// Searches the people who can be assigned to the issue, one page. A search that began later
    /// makes this answer `stale` (dropped).
    pub async fn search_people(
        self: &Arc<Self>,
        issue_id: String,
        query: String,
        start_at: u32,
    ) -> PeoplePage {
        let serial = {
            let mut state = self.writes();
            state.people_serial += 1;
            state.people_serial
        };
        let page = |people: Vec<PersonRow>, more: bool, stale: bool, text: Option<String>| {
            let next = start_at.saturating_add(u32::try_from(people.len()).unwrap_or(0));
            PeoplePage {
                issue_id: issue_id.clone(),
                query: query.clone(),
                start_at,
                people,
                has_more: more,
                next_start: next,
                stale,
                text,
            }
        };
        let ready = match self
            .ready(&issue_id, Mode::Explicit, Need::Read(Action::Assignee))
            .await
        {
            Ok(ready) => ready,
            Err(no) => return page(Vec::new(), false, false, Some(sentence_of(&no))),
        };
        let found = ready
            .client
            .assignable_people(&issue_id, &query, start_at as usize)
            .await;
        if self.writes().people_serial != serial {
            return page(Vec::new(), false, true, None);
        }
        let people = match found {
            Ok(people) => people,
            Err(error) => {
                self.read_failed_at(error, ready.mine.generation());
                return page(Vec::new(), false, false, Some(sentence(say::read_failed())));
            }
        };
        let raw: Vec<(String, Option<String>, bool)> = people
            .iter()
            .map(|p| (p.account_id.clone(), p.display_name.clone(), p.active))
            .collect();
        let marks = labels(&raw);
        {
            let mut state = self.writes();
            if start_at == 0 {
                state.people.retain(|(issue, _), _| *issue != issue_id);
            }
            for person in &people {
                state.people.insert(
                    (issue_id.clone(), person.account_id.clone()),
                    SeenPerson {
                        name: person.display_name.clone(),
                        active: person.active,
                    },
                );
            }
        }
        let more = people.len() >= ASSIGNABLE_PAGE;
        let rows = people
            .iter()
            .zip(marks)
            .map(|(person, (label, same_name))| PersonRow {
                account_id: person.account_id.clone(),
                screen_name: if person.active {
                    label.clone()
                } else {
                    format!("{label}, cannot be chosen")
                },
                label,
                selectable: person.active,
                same_name,
            })
            .collect();
        page(rows, more, false, None)
    }

    /// Who the person sees as the assignee. Open changes that cannot be read make it not known.
    async fn seen_assignee(self: &Arc<Self>, scope: &Scope, issue_id: &str) -> Seen {
        let (store, id) = (self.store.clone(), issue_id.to_owned());
        let (site, account) = (scope.site.clone(), scope.account.clone());
        on_outbox(&scope.outbox, move |outbox| {
            seen::assignee(&store, &outbox.load(&site, &account)?, &id)
        })
        .await
        .unwrap_or(Seen::NotKnown)
    }

    /// The assignee menu of an issue opened. [`Engine::assign`] then needs the same assignee as
    /// now. No request. On a real site with no permission it does not open the outbox.
    pub async fn assignee_menu_opened(self: &Arc<Self>, issue_id: String) {
        let serial = {
            let mut state = self.writes();
            state.menu_serial += 1;
            let serial = state.menu_serial;
            state.assignee_menu.insert(issue_id.clone(), (serial, None));
            serial
        };
        if !self.changes_here() {
            return;
        }
        if let Ok(scope) = self.scope().await {
            let seen = self.seen_assignee(&scope, &issue_id).await;
            // An older opening that ends late never replaces a newer one, or one that was used.
            if let Some((newest, kept)) = self.writes().assignee_menu.get_mut(&issue_id)
                && *newest == serial
            {
                *kept = Some(seen);
            }
        }
    }

    /// Assigns the issue to a person, to the checked account, or to nobody.
    pub async fn assign(self: &Arc<Self>, issue_id: String, target: Target) -> WriteAnswer {
        let begun = match self.queue_begin(&issue_id, Action::Assignee).await {
            Ok(begun) => begun,
            Err(no) => return *no,
        };
        let no = |words: Words| answer(AnswerKind::NotSent, None, &issue_id, words, false);
        let (to, to_name) = match target {
            Target::Nobody => (None, None),
            Target::Me => (
                Some(begun.scope.account.clone()),
                begun.scope.account_name.clone(),
            ),
            Target::Person(account) => {
                let seen = self
                    .writes()
                    .people
                    .get(&(issue_id.clone(), account.clone()))
                    .cloned();
                match seen {
                    Some(person) if person.active => (Some(account), person.name),
                    _ => return no(say::person_not_allowed()),
                }
            }
        };
        // What the person sees. It is compared with Jira right before the change is sent. It must
        // also be what the menu opened on: a sync can change it while the menu is open.
        let seen = self.seen_assignee(&begun.scope, &issue_id).await;
        let opened = self.writes().assignee_menu.remove(&issue_id);
        if let Some((_, Some(opened))) = opened
            && opened != seen
        {
            return no(say::assignee_changed());
        }
        let from = match seen {
            Seen::Known(from) => from,
            Seen::Differs => return no(say::two_assignees()),
            Seen::NotKnown => return no(say::old_unknown()),
        };
        if from == to {
            return no(say::nothing_to_change());
        }
        let plan = Plan {
            kind: ChangeKind::Assignee(AssigneeChange {
                issue_id: issue_id.clone(),
                from,
                to,
            }),
            extra: Extra {
                to_name,
                to_category: None,
            },
            draft_edit: None,
            warning: false,
        };
        self.queue_add(begun, plan).await
    }

    /// Saves the draft of an issue's comment, after an edit. An older edit never replaces a newer
    /// one. It needs no network, and it works for a real site too.
    pub async fn save_draft(
        self: &Arc<Self>,
        issue_id: String,
        text: String,
        edit_no: u32,
    ) -> DraftSaved {
        let failed = |words: Words| DraftSaved {
            issue_id: issue_id.clone(),
            saved: false,
            edit_no,
            stale: false,
            too_long: false,
            text: Some(sentence(words)),
        };
        let scope = match self.scope().await {
            Ok(scope) => scope,
            Err(words) => return failed(words),
        };
        let (site, account, issue, now) = (
            scope.site.clone(),
            scope.account.clone(),
            issue_id.clone(),
            self.now_secs(),
        );
        let saved = on_outbox(&scope.outbox, move |outbox| {
            outbox.save_draft(&site, &account, &issue, &text, i64::from(edit_no), now)
        })
        .await;
        match saved {
            Ok(DraftSave::Saved) => DraftSaved {
                issue_id,
                saved: true,
                edit_no,
                stale: false,
                too_long: false,
                text: None,
            },
            Ok(DraftSave::Stale { current }) => DraftSaved {
                issue_id,
                saved: false,
                edit_no: u32::try_from(current).unwrap_or(u32::MAX),
                stale: true,
                too_long: false,
                text: Some(sentence(say::draft_stale())),
            },
            Ok(DraftSave::TooLong) => DraftSaved {
                issue_id,
                saved: false,
                edit_no,
                stale: false,
                too_long: true,
                text: Some(sentence(say::draft_unusable())),
            },
            Err(_) => failed(say::save_failed()),
        }
    }

    /// Reads the saved draft of an issue: empty text and edit number 0 when there is none.
    pub async fn read_draft(self: &Arc<Self>, issue_id: String) -> DraftRead {
        let empty = |problem: Option<String>| DraftRead {
            issue_id: issue_id.clone(),
            text: String::new(),
            edit_no: 0,
            problem,
        };
        let scope = match self.scope().await {
            Ok(scope) => scope,
            Err(words) => return empty(Some(sentence(words))),
        };
        let (site, account, issue) = (scope.site, scope.account, issue_id.clone());
        match on_outbox(&scope.outbox, move |outbox| {
            outbox.read_draft(&site, &account, &issue)
        })
        .await
        {
            Ok(Some(draft)) => DraftRead {
                issue_id,
                text: draft.text,
                edit_no: u32::try_from(draft.edit_no).unwrap_or(u32::MAX),
                problem: None,
            },
            Ok(None) => empty(None),
            Err(_) => empty(Some(sentence(say::read_failed()))),
        }
    }

    /// Posts the saved draft as a comment: it is queued (story 8.10, step 3), with no request. The
    /// queued comment has the exact text and edit number of the draft at this moment; later edits
    /// never change it. The queue's thread checks that the draft is still the same and reads the
    /// comment IDs first (`queue_comment.rs`). If that read failed, the change ended with "Needs
    /// your answer": posting the same draft again asks the question (`needsConfirmation`), and
    /// `accept_unchecked` answers it for this post only. `accept_repost` accepts the warning about
    /// an earlier unclear post of the same draft. The draft goes only after the change is done, and
    /// only if it was not edited meanwhile.
    pub async fn post_comment(
        self: &Arc<Self>,
        issue_id: String,
        accept_unchecked: bool,
        accept_repost: bool,
    ) -> WriteAnswer {
        let mut begun = match self.queue_begin(&issue_id, Action::Comment).await {
            Ok(begun) => begun,
            Err(no) => return *no,
        };
        let no = |words: Words| answer(AnswerKind::NotSent, None, &issue_id, words, false);
        let (site, account, issue) = (
            begun.scope.site.clone(),
            begun.scope.account.clone(),
            issue_id.clone(),
        );
        let read = on_outbox(&begun.scope.outbox, move |outbox| {
            let draft = outbox.read_draft(&site, &account, &issue)?;
            let loaded = outbox.load(&site, &account)?;
            Ok((draft, loaded))
        })
        .await;
        let (draft, loaded) = match read {
            Ok((Some(draft), loaded)) if !draft.text.trim().is_empty() => (draft, loaded),
            Ok(_) => return no(say::draft_unusable()),
            Err(_) => return no(say::read_failed()),
        };
        // The question of a queued post of this same draft that could not read the comment IDs.
        let needs_answer = say::comment_needs_answer();
        let asked = loaded
            .rows
            .iter()
            .filter(
                |row| matches!(row.change.kind(), ChangeKind::Comment(c) if c.issue_id == issue_id),
            )
            .max_by_key(|row| row.created_at)
            .is_some_and(|row| {
                // The same edit AND the same text: edit numbers start again after a post is done.
                let same_text = matches!(row.change.kind(), ChangeKind::Comment(c)
                    if CommentChange::from_text(&issue_id, &issue_id, &draft.text, None)
                        .is_ok_and(|now| now.body == c.body));
                row.draft_edit == Some(draft.edit_no)
                    && same_text
                    && row
                        .message
                        .as_ref()
                        .is_some_and(|m| m.title == needs_answer.title)
            });
        if asked && !accept_unchecked {
            let mut unchecked = answer(
                AnswerKind::NeedsConfirmation,
                None,
                &issue_id,
                say::comments_unchecked(),
                false,
            );
            unchecked.question = Some(QuestionKind::Unchecked);
            return unchecked;
        }
        // A yes counts only for the question of THIS draft edit: an old answer is ignored, and the
        // read of the comment IDs runs as usual.
        if accept_unchecked && asked {
            begun.accept_unchecked();
        }
        let Ok(comment) = CommentChange::from_text(&issue_id, &issue_id, &draft.text, None) else {
            return no(say::draft_unusable());
        };
        let plan = Plan {
            kind: ChangeKind::Comment(comment),
            extra: Extra::default(),
            draft_edit: Some(draft.edit_no),
            warning: accept_repost,
        };
        self.queue_add(begun, plan).await
    }
}

fn sentence_of(no: &WriteAnswer) -> String {
    format!("{}. {}", no.title.trim_end_matches('.'), no.what_to_do)
}
