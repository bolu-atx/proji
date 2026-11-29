//! Opens the store and builds the engine from the settings. Blocking.
//!
//! Only the site is needed to find the file: opening reads the settings file, never the token
//! or the keychain, and makes no request. The file name comes from the site (and from the test
//! server while `JIRA_API_BASE` is set), see `store/name.rs`. The data folder is the one
//! `folders.rs` chooses: there is no fallback to another folder.

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;

use tokio::sync::mpsc::UnboundedReceiver;

use crate::api::Timeouts;
use crate::check::{self, Inputs};
use crate::config;
use crate::endpoint::{self, API_BASE_VAR, EndpointError};
use crate::folders::{self, Kind};
use crate::keychain::Keychain;
use crate::problem;
use crate::report::Problem;
use crate::store::{Store, name};
use crate::sync::engine::{Engine, Options, Prepare, Wake};
use crate::sync::problem as sync_problem;
use crate::token::command::Limits;

/// Reads an environment variable. Shared with the worker thread.
pub type SharedEnv = Arc<dyn Fn(&str) -> Option<OsString> + Send + Sync>;

/// An open store and its engine.
pub struct Opened {
    /// The engine.
    pub engine: Arc<Engine>,
    /// What the worker tells the engine thread.
    pub wakes: UnboundedReceiver<Wake>,
}

/// The ONE place where the sync calls `check::prepare` (settings, token, client). Every
/// token source goes through `Inputs`: when the token source changes, change only this function
/// (and the caller in `setup.rs`).
pub fn prepare_with(env: SharedEnv, home: Option<PathBuf>, keychain: Arc<dyn Keychain>) -> Prepare {
    Arc::new(move || {
        check::prepare(&Inputs {
            env: &*env,
            home: home.as_deref(),
            keychain: &*keychain,
            limits: Limits::default(),
            timeouts: Timeouts::from_env(&*env),
        })
    })
}

/// Opens the store for the site in the settings. A problem comes back ready to show. `prepare`
/// builds the client at the start of each sync: opening itself never reads a token.
pub fn open_with(
    env: SharedEnv,
    home: Option<PathBuf>,
    prepare: Prepare,
    options: Options,
) -> Result<Opened, Problem> {
    let api_base = match env(API_BASE_VAR) {
        None => None,
        Some(value) => Some(
            value
                .to_str()
                .map(str::to_owned)
                .ok_or_else(|| problem::endpoint(EndpointError::Invalid))?,
        ),
    };
    let config_dir = folders::locate(Kind::Config, &*env, home.as_deref())
        .map_err(|error| problem::folder(&error))?;
    let config = config::load(&config_dir.path, api_base.is_some())
        .map_err(|error| problem::config(&error))?;
    let endpoint =
        endpoint::resolve(&config.site, api_base.as_deref()).map_err(problem::endpoint)?;
    let located = folders::locate(Kind::Data, &*env, home.as_deref())
        .map_err(|error| sync_problem::folder(&error))?;
    let dir = folders::prepare(&located).map_err(|error| sync_problem::folder(&error))?;
    let db_name = name::file_name(&config.site, endpoint.local.then(|| endpoint.base()));
    let store = Store::open(&dir, &db_name).map_err(|error| sync_problem::store(&error))?;
    let (engine, wakes) = Engine::new(
        Arc::new(store),
        prepare,
        db_name,
        config.start_date_field.clone(),
        options,
    )
    .map_err(|error| sync_problem::store(&error))?;
    Ok(Opened { engine, wakes })
}
