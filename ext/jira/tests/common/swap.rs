//! A world whose token can be swapped while an engine runs (story 6.3): the environment reads the
//! token from a slot that a test changes, and a server that calls a closure of the test before it
//! answers a request. The closure can then save the settings at the exact moment a request is in
//! flight. Written, not run.
#![allow(dead_code)]

use std::sync::{Arc, Mutex};

use jira::sync::engine::{Engine, Options};
use jira::sync::open::{Opened, SharedEnv, open_with, prepare_with};

use super::fake_jira::FakeJira;
use super::world::{SITE, World};
use super::{EMAIL, Recorded, Server, base64};

/// The token before the save, and the one after it.
pub const OLD: &str = "FAKE-old-sign-in-5d21";
pub const NEW: &str = "FAKE-new-sign-in-8e47";

/// The token that the environment gives now.
pub type Slot = Arc<Mutex<String>>;

/// The engine, once a test has opened it. A closure that runs inside a request needs it.
pub type EngineSlot = Arc<Mutex<Option<Arc<Engine>>>>;

pub fn slot(token: &str) -> Slot {
    Arc::new(Mutex::new(token.to_owned()))
}

pub fn engine_slot() -> EngineSlot {
    Arc::default()
}

/// The environment of a run: the folders and the server of `w`, and the token in `token`.
pub fn env(w: &World, token: &Slot) -> SharedEnv {
    let config = w.config_dir().to_str().unwrap().to_owned();
    let data = w.data_dir().to_str().unwrap().to_owned();
    let base = w.server.base();
    let token = token.clone();
    Arc::new(move |name| match name {
        "PROJI_CONFIG_DIR" => Some(config.clone().into()),
        "PROJI_DATA_DIR" => Some(data.clone().into()),
        "JIRA_API_BASE" => Some(base.clone().into()),
        "PROJI_HTTP_TIMEOUT_MS" => Some("4000".into()),
        "JIRA_API_TOKEN" => Some(token.lock().unwrap().clone().into()),
        _ => None,
    })
}

/// Opens the engine of `w` with the token from `token`. It fills `slot` too, so that a closure of
/// the test can reach the engine.
pub fn open(w: &World, token: &Slot, options: Options, slot: &EngineSlot) -> Opened {
    let env = env(w, token);
    let prepare = prepare_with(env.clone(), None);
    let opened = open_with(env, None, prepare, options)
        .unwrap_or_else(|problem| panic!("open failed: {problem:?}"));
    *slot.lock().unwrap() = Some(opened.engine.clone());
    opened
}

/// Changes the token and tells the engine, as Settings does after a save.
pub fn save_token(token: &Slot, slot: &EngineSlot) {
    *token.lock().unwrap() = NEW.to_owned();
    let engine = slot.lock().unwrap().clone().expect("the engine is open");
    engine.settings_saved().unwrap();
}

/// The `Authorization` header that a request with `token` has.
pub fn auth(token: &str) -> String {
    format!(
        "Basic {}",
        base64(format!("{EMAIL}:{token}").as_bytes(), false, true)
    )
}

/// The `Authorization` header of a recorded request.
pub fn auth_of(request: &Recorded) -> String {
    request.header("authorization").unwrap_or("").to_owned()
}

/// A closure that runs before the server answers each request.
pub type Tap = Arc<Mutex<Box<dyn FnMut(&Recorded) + Send>>>;

/// A world for the project APP whose server calls the tap before it answers.
pub fn tapped_world() -> (World, Tap) {
    let fake = FakeJira::new(&[("1", "APP")]);
    let inner = fake.handler();
    let tap: Tap = Arc::new(Mutex::new(Box::new(|_| {})));
    let run = tap.clone();
    let server = Arc::new(Server::start(move |request: &Recorded| {
        (run.lock().unwrap())(request);
        inner(request)
    }));
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join("config")).unwrap();
    let w = World { root, fake, server };
    w.config(SITE, &["APP"], None);
    (w, tap)
}

/// Replaces the tap.
pub fn set_tap(tap: &Tap, next: impl FnMut(&Recorded) + Send + 'static) {
    *tap.lock().unwrap() = Box::new(next);
}

/// The requests that reached the server after the first `skip`, in order.
pub fn since(w: &World, skip: usize) -> Vec<Recorded> {
    w.server.requests().into_iter().skip(skip).collect()
}
