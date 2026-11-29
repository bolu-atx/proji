//! The task on the engine thread that turns what the sync worker sent into UI callbacks.

use std::cell::RefCell;
use std::rc::Rc;

use nsh_core::prelude::*;

use super::ChangeEvent;
use crate::sync::engine::{Engine, Wake};
use crate::sync::status::SyncStatus;

/// The task on the engine thread. It turns what the worker sent into callbacks, one delivery for
/// everything that waits. Only plain data comes through the channel.
pub(super) fn deliver(
    engine: std::sync::Weak<Engine>,
    mut wakes: tokio::sync::mpsc::UnboundedReceiver<Wake>,
    on_change: Rc<RefCell<Option<Callback<ChangeEvent>>>>,
    on_status: Rc<RefCell<Option<Callback<SyncStatus>>>>,
) {
    spawn(async move {
        while let Some(first) = wakes.recv().await {
            let mut committed = None;
            let mut note = |wake: Wake| {
                if let Wake::Committed(revision) = wake {
                    committed = Some(revision);
                }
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
            if let Some(listener) = on_status.borrow().as_ref() {
                listener.post(engine.status());
            }
        }
    });
}
