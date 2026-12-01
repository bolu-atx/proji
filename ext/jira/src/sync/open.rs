//! Opens the store and builds the engine from the settings. Blocking.
//!
//! Only the site is needed to find the file: opening reads the settings file, never the token,
//! and makes no request. The file name comes from the site (and from the test
//! server while `JIRA_API_BASE` is set), see `store/name.rs`. The data folder is the one
//! `folders.rs` chooses: there is no fallback to another folder.

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;

use tokio::sync::mpsc::UnboundedReceiver;

use crate::api::Timeouts;
use crate::check::{self, Inputs};
use crate::config;
use crate::credentials::CredentialsFailure;
use crate::endpoint::{self, API_BASE_VAR, EndpointError};
use crate::folders::{self, Kind};
use crate::permission::{Permission, file, stamp};
use crate::problem;
use crate::report::Problem;
use crate::store::{Store, name};
use crate::sync::engine::real::PermissionSource;
use crate::sync::engine::{Engine, Options, Prepare, SettingsSource, Wake};
use crate::sync::kind::Settings;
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

/// The one place where the sync calls `check::prepare` (settings, token, client).
pub fn prepare_with(env: SharedEnv, home: Option<PathBuf>) -> Prepare {
    Arc::new(move || {
        check::prepare(&Inputs {
            env: &*env,
            home: home.as_deref(),
            limits: Limits::default(),
            timeouts: Timeouts::from_env(&*env),
        })
    })
}

/// The saved permission for changes on a real site, as it is now.
fn permission_now(
    env: &SharedEnv,
    home: Option<&std::path::Path>,
) -> Result<Option<Permission>, file::Failure> {
    let folder = folders::locate(folders::Kind::Config, &**env, home)
        .map_err(|_| file::Failure::File(CredentialsFailure::Unreadable))?;
    file::read(&folder.path)
}

/// The settings of the file that the sync needs, as they are now. No token, no network.
fn settings_now(env: &SharedEnv, home: Option<&std::path::Path>) -> Result<Settings, Problem> {
    let allow_http = env(API_BASE_VAR).is_some();
    let dir =
        folders::locate(Kind::Config, &**env, home).map_err(|error| problem::folder(&error))?;
    let config = config::load(&dir.path, allow_http).map_err(|error| problem::config(&error))?;
    Ok(Settings::of(&config))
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
    let dir = folders::prepare_private(&located).map_err(|error| sync_problem::folder(&error))?;
    let db_name = name::file_name(&config.site, endpoint.local.then(|| endpoint.base()));
    let store = Store::open(&dir, &db_name).map_err(|error| sync_problem::store(&error))?;
    let settings_source: SettingsSource = {
        let env = env.clone();
        let home = home.clone();
        Arc::new(move || settings_now(&env, home.as_deref()))
    };
    // The permission for changes on a real site is the file in the config folder, read each time.
    let mut options = options;
    if options.permission.is_none() {
        let (env, home) = (env.clone(), home.clone());
        let read = move || permission_now(&env, home.as_deref());
        options.permission = Some(PermissionSource(Arc::new(read)));
    }
    if options.stamp.is_none() {
        let (env, home) = (env.clone(), home.clone());
        options.stamp = Some(Arc::new(move || {
            let folder = folders::locate(Kind::Config, &*env, home.as_deref()).ok()?;
            stamp::of(&folder.path)
        }));
    }
    let (engine, wakes) = Engine::new(
        Arc::new(store),
        prepare,
        db_name,
        settings_source,
        Settings::of(&config),
        options,
    )
    .map_err(|error| sync_problem::store(&error))?;
    // The outbox (changes to Jira and drafts) opens now, so that open changes show from the first
    // read. A problem with it never blocks the issues: the changes say that they are not available.
    let _ = engine.init_changes();
    engine.refresh_permission();
    Ok(Opened { engine, wakes })
}
