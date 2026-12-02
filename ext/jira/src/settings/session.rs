//! The bodies of the `Session` calls of Settings that are more than one line (`library.rs` keeps the
//! wrappers short). Each runs off the engine thread where it reads files.

use std::sync::Arc;

use nsh_core::prelude::blocking;

use crate::store::read;
use crate::sync::engine::Engine;

use super::disconnect;
use super::hold::Hold;
use super::unsent::unsent_work;
use super::view::{DisconnectOutcome, DisconnectPlan, SettingsView, TokenCheck};
use super::{Ctx, stopped, token};

/// What is set now, with the account name of the saved issues if they are open.
pub async fn read(engine: Option<Arc<Engine>>) -> Result<SettingsView, String> {
    blocking(move || {
        let account = engine
            .and_then(|engine| read::state(engine.store()).ok())
            .and_then(|state| state.account_name);
        super::read::read(&Ctx::system(), account)
    })
    .await
    .map_err(stopped)
}

/// Checks a typed token. The account of the saved issues is the one it must belong to; with no open
/// saved issues the account cannot be compared, so the check is refused.
pub async fn check_token(
    hold: Arc<Hold>,
    engine: Option<Arc<Engine>>,
    typed: String,
) -> Result<TokenCheck, String> {
    let Some(engine) = engine else {
        return Ok(token::unverifiable());
    };
    let store = engine.store().clone();
    let saved = blocking(move || read::state(&store).ok().and_then(|state| state.account_id))
        .await
        .map_err(stopped)?;
    token::check_token(&Ctx::system(), &hold, saved, typed).await
}

/// The plan of Disconnect. It reads files only. `own_sync` says that this app's own sync may hold
/// the sync lock (that is not another copy).
pub async fn plan(engine: Option<Arc<Engine>>) -> Result<DisconnectPlan, String> {
    let own_sync = engine.is_some_and(|engine| engine.holds_sync_lock());
    blocking(move || disconnect::plan(&Ctx::system(), own_sync, &unsent_work))
        .await
        .map_err(stopped)
}

/// Disconnects. Refusals come first, before anything is stopped. `shown` is the person's yes: the
/// fingerprint of the warnings that the panel showed. `take_engine` takes the engine out of the
/// session (and clears what the session holds); it is called once, after the refusals. `engine` is
/// the engine before that, to know whether the sync lock is our own.
pub async fn disconnect(
    shown: String,
    engine: Option<Arc<Engine>>,
    take_engine: impl FnOnce() -> Option<Arc<Engine>>,
) -> Result<DisconnectOutcome, String> {
    let own_sync = engine
        .as_ref()
        .is_some_and(|engine| engine.holds_sync_lock());
    let said = shown.clone();
    let refusal =
        blocking(move || disconnect::refusal(&Ctx::system(), &said, own_sync, &unsent_work))
            .await
            .map_err(stopped)?;
    if let Some(answer) = refusal {
        return Ok(answer);
    }
    // The yes says that what waits is not sent: no new request from here on.
    if let Some(engine) = &engine {
        engine.stop_queue();
    }
    if let Some(engine) = take_engine() {
        engine.stop();
        blocking(move || engine.join_all()).await.map_err(stopped)?;
    }
    blocking(move || disconnect::run(&Ctx::system(), &shown, &unsent_work, &|_| Ok(())))
        .await
        .map_err(stopped)
}
