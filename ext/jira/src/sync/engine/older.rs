//! A part of the board step (story 7.9), before the boards: the older done work of the wanted
//! boards, only after a FULL sync. The board that was tried the longest ago comes first, so that one
//! that always fails does not stop the others. It follows every rule of the board step (`boards.rs`): the same gate, hold, pause,
//! stop, settings generation and way to give way to a sync. It never touches the result of the
//! issue sync or the state of a board. One transaction for each board, after every page worked. Any
//! failure keeps the whole old set, and Planning says so when that set no longer meets the sync.

use std::sync::Arc;

use super::{Engine, lock_live};
use crate::api::{ApiError, Client};
use crate::store::StoreError;
use crate::store::boards::older::{OlderSave, save_older, wanted_roots};
use crate::sync::boards::ReadFail;
use crate::sync::clock::parse_stamp;
use crate::sync::older::{Scope, read_older};
use crate::sync::{SyncError, Where};

impl Engine {
    pub(super) async fn older_run(
        self: &Arc<Self>,
        client: &Client,
        projects: &[String],
        account: &str,
        days: u32,
        generation: u64,
    ) {
        let synced = lock_live(&self.live).stored.last_started_at.clone();
        let Some(synced) = synced.as_deref().and_then(parse_stamp) else {
            return;
        };
        let scope = Scope {
            projects,
            synced,
            days,
        };
        let Ok(mut boards) = wanted_roots(&self.store) else {
            return;
        };
        // A board that was not tried yet comes first. The order of the store decides between those.
        let tried = self.asks().older_tried.clone();
        boards.sort_by_key(|(board, _)| tried.iter().position(|one| one == board));
        for (board, roots) in boards {
            if self.cancel.is_set() || self.generation() != generation {
                return;
            }
            {
                // Before the read: a try that fails counts too.
                let mut asks = self.asks();
                asks.older_tried.retain(|one| *one != board);
                asks.older_tried.push(board);
            }
            let read = read_older(client, &self.cancel, &self.clock, &scope, &roots).await;
            let older = match read {
                Ok(older) => older,
                Err(ReadFail::Api(
                    error @ (ApiError::Unauthorized | ApiError::RateLimited { .. }),
                )) => {
                    self.board_halt(&SyncError::Api(error, Where::Lookup), generation);
                    return;
                }
                Err(
                    ReadFail::Stopped
                    | ReadFail::Api(ApiError::Held | ApiError::Timeout | ApiError::Network),
                ) => return,
                // This board keeps its old set. The next one may work.
                Err(_) => continue,
            };
            let input = OlderSave {
                account_id: account.to_owned(),
                board,
                epics: roots.epics,
                parents: older.parents,
                issues: older.issues,
            };
            match save_older(&self.store, &input, &mut |step| {
                self.save_hook(step, generation)
            }) {
                Ok(Some(saved)) => self.committed(saved),
                Err(StoreError::Cancelled | StoreError::AccountMismatch) => return,
                Ok(None) | Err(_) => {}
            }
        }
    }
}
