//! The bodies of the `Session` calls of Settings that are more than one line (`library.rs` keeps the
//! wrappers short). Each runs off the engine thread where it reads files.

use std::sync::Arc;

use nsh_core::prelude::blocking;

use crate::store::read;
use crate::sync::engine::Engine;

use super::disconnect::{self, unsent_work};
use super::hold::Hold;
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

/// The plan of Disconnect. It reads files only.
pub async fn plan() -> Result<DisconnectPlan, String> {
    blocking(|| disconnect::plan(&Ctx::system(), &unsent_work))
        .await
        .map_err(stopped)
}

/// Disconnects. Refusals come first, before anything is stopped. `take_engine` takes the engine out
/// of the session (and clears what the session holds); it is called once, after the refusals.
pub async fn disconnect(
    confirmed: bool,
    take_engine: impl FnOnce() -> Option<Arc<Engine>>,
) -> Result<DisconnectOutcome, String> {
    let refusal = blocking(move || disconnect::refusal(&Ctx::system(), confirmed, &unsent_work))
        .await
        .map_err(stopped)?;
    if let Some(problem) = refusal {
        return Ok(disconnect::refused(problem));
    }
    if let Some(engine) = take_engine() {
        engine.stop();
        blocking(move || engine.join_all()).await.map_err(stopped)?;
    }
    blocking(move || disconnect::run(&Ctx::system(), confirmed, &unsent_work, &|_| Ok(())))
        .await
        .map_err(stopped)
}
