//! The reads of a move (story 8.4). Two kinds, both READ-ONLY (a `GET` through the gated client):
//!
//! - **Before sending** ([`Engine::read_before_move`]): fresh, never from the cache. The account,
//!   the board, the open sprints of the board and one complete list for each place that the issues
//!   came from (and the target, if an anchor must be found in it). `pending::moves::
//!   check_before_send` then decides. A list that is not complete (a page failed, the list kept
//!   moving) is an error: nothing is sent.
//! - **After an unclear move** ([`Engine::read_to_check_move`]): the complete lists of the target
//!   and of the old places that the check needs, started AFTER the request ended.
//!
//! **Requests of a move that is sent:** `/myself` twice, or once when `Engine::ready` reuses its
//! kept check (younger than five minutes): `ready` checks the account and then
//! `read_before_move` checks it again, fresh. Then the board configuration (1), the open sprints
//! (1, plus one for each extra page), one issue list for each distinct place that an issue came
//! from, plus the target's list when an anchor is given and no issue came from it (1 or more pages
//! each). The minimum for one sprint to another sprint with no anchor is 5 reads plus one move
//! request for each group: the account twice (`ready`, then the fresh check), the configuration,
//! the open sprints, and the old place's list. With a kept check younger than five minutes it is 4
//! reads. The account must be the one that saved the issues, the configuration says that the board
//! exists and gives its ranking field, the open sprints say that the target sprint is open on this
//! board, and each old place's list says that the issues are still where the person saw them.

use std::sync::Arc;

use super::Engine;
use super::queue_ask::passes;
use super::writes::Ready;
use crate::api::{ApiError, Client};
use crate::boards::Availability;
use crate::boards::issues::IssueList;
use crate::pending::moves::{PlaceList, places_before_send, places_to_check};
use crate::pending::{ChangeKind, MoveChange, PendingChange, Place, Words, move_words};
use crate::sync::SyncError;
use crate::sync::boards::{ReadFail, reread};
use crate::writes_view::say;

/// What the reads before a move found.
pub(super) struct Fresh {
    /// The board's ranking field, if it names one. Sent with each request.
    pub rank_field: Option<String>,
    /// The IDs of the open sprints that the board shows.
    pub open_sprints: Vec<u64>,
    /// The complete lists, one for each place that was read.
    pub lists: Vec<PlaceList>,
}

/// Why the reads before a move found nothing to send with.
pub(super) struct NotRead {
    pub words: Words,
    /// True for a problem that can pass without a person (no connection, Jira asks to wait): a
    /// queued move may wait for the rest of its time.
    pub later: bool,
}

impl From<Words> for NotRead {
    fn from(words: Words) -> Self {
        Self {
            words,
            later: false,
        }
    }
}

fn ids_of(list: IssueList) -> Vec<String> {
    list.issues
        .into_iter()
        .map(|entry| entry.issue.id)
        .collect()
}

impl Engine {
    /// What a failed read does to the shared state (a 401 pauses, a 429 sets the hold), and the
    /// words for a person. Nothing is sent in any of these cases.
    /// It counts only for `generation`, the settings that the read began with.
    fn read_fail_words(&self, fail: ReadFail, missing: Words, generation: u64) -> NotRead {
        match fail {
            ReadFail::Api(error) => {
                if matches!(error, ApiError::Unauthorized | ApiError::RateLimited { .. }) {
                    self.read_failed_at(error, generation);
                }
                NotRead {
                    words: move_words::not_read(),
                    later: passes(error),
                }
            }
            ReadFail::NotAvailable | ReadFail::NotPermitted => missing.into(),
            ReadFail::Stopped => say::gate_closed().into(),
            _ => move_words::not_read().into(),
        }
    }

    /// One complete list of a place. A sprint that is gone is `missing`.
    async fn read_place(
        &self,
        client: &Client,
        board: u64,
        place: Place,
        missing: Words,
        generation: u64,
    ) -> Result<PlaceList, NotRead> {
        let list = match place {
            Place::Sprint(sprint) => {
                reread(
                    &self.cancel,
                    || client.sprint_issues(board, sprint, None),
                    |list| list.moved,
                )
                .await
            }
            Place::Backlog => {
                reread(
                    &self.cancel,
                    || client.backlog_issues(board, None),
                    |list| list.moved,
                )
                .await
            }
        };
        match list {
            Ok(list) => Ok(PlaceList {
                place,
                issues: ids_of(list),
            }),
            Err(fail) => Err(self.read_fail_words(fail, missing, generation)),
        }
    }

    /// The fresh reads before a move is sent. `Err` holds the words, and nothing is sent.
    pub(super) async fn read_before_move(
        self: &Arc<Self>,
        ready: &Ready,
        moved: &MoveChange,
    ) -> Result<Fresh, NotRead> {
        let board: u64 = moved.board.parse().map_err(|_| move_words::bad_move())?;
        let client = &ready.client;
        // The account: read now, not the kept check.
        match client.myself().await {
            Ok(who) if who.account_id == ready.scope.account => {}
            Ok(_) => {
                let _ = self.account_flow(SyncError::AccountChanged, &ready.mine);
                return Err(move_words::account_changed().into());
            }
            Err(error) => {
                self.read_failed_at(error, ready.mine.generation());
                let later = passes(error);
                let words = move_words::not_read();
                return Err(NotRead { words, later });
            }
        }
        // The board, and its ranking field.
        let rank_field = match client.board_configuration(board).await {
            Availability::Available(config) => config.ranking_field_id.map(|id| id.to_string()),
            Availability::NotAvailable | Availability::NotPermitted => {
                return Err(move_words::board_missing().into());
            }
            Availability::Failed(error) => {
                self.read_failed_at(error, ready.mine.generation());
                let later = passes(error);
                let words = move_words::not_read();
                return Err(NotRead { words, later });
            }
        };
        // The sprints that the board shows and that can take issues: active and future.
        let open = reread(
            &self.cancel,
            || client.open_sprints(board),
            |list| list.moved,
        )
        .await
        .map_err(|fail| {
            self.read_fail_words(fail, move_words::board_missing(), ready.mine.generation())
        })?;
        let open_sprints: Vec<u64> = open
            .sprints
            .iter()
            .filter(|sprint| {
                matches!(
                    sprint.state,
                    crate::boards::SprintState::Active | crate::boards::SprintState::Future
                )
            })
            .map(|sprint| sprint.id)
            .collect();
        let mut lists = Vec::new();
        for place in places_before_send(moved) {
            // A list of a sprint that is gone: the board is not as it was seen.
            lists.push(
                self.read_place(
                    client,
                    board,
                    place,
                    move_words::board_changed(),
                    ready.mine.generation(),
                )
                .await?,
            );
        }
        Ok(Fresh {
            rank_field,
            open_sprints,
            lists,
        })
    }

    /// The complete lists that a check of an unclear move needs. A list that cannot be read is left
    /// out, and what needs it stays unclear. Read-only. Nothing about the board is assumed.
    pub(super) async fn read_to_check_move(
        self: &Arc<Self>,
        client: &Client,
        change: &PendingChange,
        generation: u64,
    ) -> Vec<PlaceList> {
        let ChangeKind::Move(moved) = change.kind() else {
            return Vec::new();
        };
        let Ok(board) = moved.board.parse::<u64>() else {
            return Vec::new();
        };
        let mut lists = Vec::new();
        for place in places_to_check(change) {
            match self
                .read_place(client, board, place, move_words::not_read(), generation)
                .await
            {
                Ok(list) => lists.push(list),
                // A gate that closed or a stop: no later read either.
                Err(_) if self.cancel.is_set() || self.hold().is_some() => break,
                Err(_) => {}
            }
        }
        lists
    }
}
