//! The `Library` module: it opens the saved issues and makes the `Session` (`library.rs`).

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use nsh_core::prelude::*;

use super::{Session, deliver, stopped};
use crate::settings::hold::Hold as SettingsHold;
use crate::{agile_view, timeline_view};

/// Opens the saved issues.
#[module]
pub struct Library;

#[module]
impl Library {
    /// Opens the database for the site in the settings. It does not reject for a store problem:
    /// the session's status then has state `closed` and the problem, ready to draw. It makes no
    /// request and reads no token.
    pub async fn open() -> Result<Session, String> {
        let opened = blocking(crate::setup::open_system).await.map_err(stopped)?;
        let session = match opened {
            Err(problem) => Session {
                engine: None,
                problem: Some(problem),
                on_change: Rc::new(RefCell::new(None)),
                on_status: Rc::new(RefCell::new(None)),
                on_changes: Rc::new(RefCell::new(None)),
                timeline: timeline_view::Service::system(),
                settings: Arc::new(SettingsHold::default()),
                agile: agile_view::Service::system(),
            },
            Ok(opened) => {
                let session = Session {
                    engine: Some(opened.engine.clone()),
                    problem: None,
                    on_change: Rc::new(RefCell::new(None)),
                    on_status: Rc::new(RefCell::new(None)),
                    on_changes: Rc::new(RefCell::new(None)),
                    timeline: timeline_view::Service::system(),
                    settings: Arc::new(SettingsHold::default()),
                    agile: agile_view::Service::system(),
                };
                deliver::deliver(
                    Arc::downgrade(&opened.engine),
                    opened.wakes,
                    session.on_change.clone(),
                    session.on_status.clone(),
                    session.on_changes.clone(),
                );
                session
            }
        };
        Ok(session)
    }
}
