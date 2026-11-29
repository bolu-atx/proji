//! Turns what the sync worker sent into callbacks on the engine thread.

use std::cell::RefCell;
use std::rc::Rc;

use nsh_core::prelude::*;

use crate::sync::engine::{Engine, Wake};
use crate::sync::status::SyncStatus;
use crate::writes_view::ChangesEvent;

use super::ChangeEvent;

/// The task on the engine thread. It turns what the worker sent into callbacks, one delivery for
/// everything that waits. Only plain data comes through the channel.
pub(super) fn deliver(
    engine: std::sync::Weak<Engine>,
    mut wakes: tokio::sync::mpsc::UnboundedReceiver<Wake>,
    on_change: Rc<RefCell<Option<Callback<ChangeEvent>>>>,
    on_status: Rc<RefCell<Option<Callback<SyncStatus>>>>,
    on_changes: Rc<RefCell<Option<Callback<ChangesEvent>>>>,
) {
    spawn(async move {
        while let Some(first) = wakes.recv().await {
            let mut committed = None;
            let mut changes = None;
            let mut note = |wake: Wake| match wake {
                Wake::Committed(revision) => committed = Some(revision),
                Wake::Changes(revision) => changes = Some(revision),
                Wake::Status => {}
            };
            note(first);
            while let Ok(next) = wakes.try_recv() {
                note(next);
            }
            let Some(engine) = engine.upgrade() else {
                break;
            };
            if let Some(revision) = committed
                && let Some(listener) = on_change.borrow().as_ref()
            {
                listener.post(ChangeEvent {
                    revision: u32::try_from(revision).unwrap_or(u32::MAX),
                });
            }
            if let Some(revision) = changes
                && let Some(listener) = on_changes.borrow().as_ref()
            {
                listener.post(ChangesEvent { revision });
            }
            if let Some(listener) = on_status.borrow().as_ref() {
                listener.post(engine.status());
            }
        }
    });
}
