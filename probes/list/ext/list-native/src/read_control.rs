//! Deterministic read barriers for the probe's race checks. No timed sleeps.
use std::sync::{Condvar, Mutex};
use tokio::sync::oneshot;

#[derive(Default)]
struct State {
    held: bool,
    entered: bool,
    fail: bool,
    waiters: Vec<oneshot::Sender<()>>,
}

#[derive(Default)]
pub struct ReadControl {
    state: Mutex<State>,
    wake: Condvar,
}

impl ReadControl {
    pub fn hold(&self) {
        let mut s = self.state.lock().unwrap();
        s.held = true;
        s.entered = false;
    }
    pub fn release(&self) {
        self.state.lock().unwrap().held = false;
        self.wake.notify_all();
    }
    pub fn fail(&self) {
        self.state.lock().unwrap().fail = true;
    }
    pub async fn entered(&self) {
        let rx = {
            let mut s = self.state.lock().unwrap();
            if s.entered {
                return;
            }
            let (tx, rx) = oneshot::channel();
            s.waiters.push(tx);
            rx
        };
        let _ = rx.await;
    }
    pub fn before_read(&self) -> Result<(), String> {
        let mut s = self.state.lock().map_err(|e| e.to_string())?;
        s.entered = true;
        for waiter in s.waiters.drain(..) {
            let _ = waiter.send(());
        }
        while s.held {
            s = self.wake.wait(s).map_err(|e| e.to_string())?;
        }
        if std::mem::take(&mut s.fail) {
            return Err("injected read failure".into());
        }
        Ok(())
    }
}
