//! The `Library` module that TSX calls: the saved issues and the sync.
//!
//! All logic and all text are in Rust. TSX opens the library, listens for events, starts a sync
//! and reads issues. Reading needs no network, no token. The sync worker belongs
//! to the app: a `Session` stops and joins it when it is freed, and a listener's `Stop` only
//! removes the listener.
//!
//! Events: `onChange` fires once after a commit, with a revision and no issue data (read the
//! issues again). `onStatus` fires for progress, a failure or the end of a sync. Events that wait
//! for the engine thread are combined into one. A failed sync fires no change event.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use nsh_core::prelude::*;

use crate::boards_view::{
    BoardRefresh, BoardRefreshOutcome, WantedOutcome, WantedResult, refresh_text, wanted_text,
};
use crate::detail_view::{self, DetailsRead, DetailsRefresh, RefreshOutcome};
use crate::report::Problem;
use crate::store::boards::read::{BoardRaw, BoardsRead, ListState};
use crate::store::read::{self, IssueRow, LinkRow};
use crate::sync::clock::{self, Shown};
use crate::sync::engine::details::Mode;
use crate::sync::engine::{Engine, Start, Wake};
use crate::sync::problem as sync_problem;
use crate::sync::status::{self, SyncStatus};
use crate::views::choices::{ChoiceList, ChoicesQuery};
use crate::views::{self, ViewQuery, ViewRead};

/// A saved change. Read the issues again.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct ChangeEvent {
    /// The revision of the saved data.
    pub revision: u32,
}

/// What a request to start a sync did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum StartOutcome {
    /// A sync runs now.
    Started,
    /// A sync already runs, here or in another process. Nothing started.
    AlreadyRunning,
    /// No sync is due: the last one finished and the start field has not changed.
    NotNeeded,
    /// The sync could not start. See `problem`.
    Failed,
    /// A delta runs, or Jira asked proji to wait: one full sync is queued and starts by itself.
    Queued,
    /// `startSyncing` was called before: the schedule is on, and nothing changed.
    Scheduled,
}

/// The answer to a request to start a sync.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct StartResult {
    /// What happened.
    pub outcome: StartOutcome,
    /// Why it did not start, if it did not.
    pub problem: Option<Problem>,
    /// The status after the request.
    pub status: SyncStatus,
}

/// The saved issues, ready to draw.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct IssuesRead {
    /// The revision these rows belong to.
    pub revision: u32,
    /// Every saved issue, oldest first. Context issues have `isContext` set.
    pub issues: Vec<IssueRow>,
    /// Every saved link, once.
    pub links: Vec<LinkRow>,
    /// Why nothing could be read, if so.
    pub problem: Option<Problem>,
}

/// The saved issues of one site, and the sync that fills them.
#[class]
pub struct Session {
    engine: Option<Arc<Engine>>,
    problem: Option<Problem>,
    on_change: Rc<RefCell<Option<Callback<ChangeEvent>>>>,
    on_status: Rc<RefCell<Option<Callback<SyncStatus>>>>,
}

fn stopped<E>(_: E) -> String {
    "the task stopped before it finished".to_owned()
}

#[class]
impl Session {
    /// Calls `listener` once after each committed sync. The event holds a revision and no issue
    /// data: read the issues again. A failed sync sends none.
    pub fn on_change(&mut self, listener: Callback<ChangeEvent>) -> Stop {
        *self.on_change.borrow_mut() = Some(listener);
        let slot = self.on_change.clone();
        Stop::new(move || {
            slot.borrow_mut().take();
        })
    }

    /// Calls `listener` when the status changes: progress, a failure, the end of a sync.
    pub fn on_status(&mut self, listener: Callback<SyncStatus>) -> Stop {
        *self.on_status.borrow_mut() = Some(listener);
        let slot = self.on_status.clone();
        Stop::new(move || {
            slot.borrow_mut().take();
        })
    }

    /// The status of the store and the sync. It reads no file and makes no request.
    pub async fn status(this: Instance<Self>) -> SyncStatus {
        this.with(|session| session.current_status())
    }

    /// Reads the saved issues and links in one snapshot, off the engine thread. It needs no
    /// network and no token.
    pub async fn read_issues(this: Instance<Self>) -> Result<IssuesRead, String> {
        let (engine, problem) = this.with(|s| (s.engine.clone(), s.problem.clone()));
        let Some(engine) = engine else {
            return Ok(IssuesRead {
                revision: 0,
                issues: Vec::new(),
                links: Vec::new(),
                problem,
            });
        };
        let store = engine.store().clone();
        let snapshot = blocking(move || read::snapshot(&store))
            .await
            .map_err(stopped)?;
        Ok(match snapshot {
            Ok(snapshot) => IssuesRead {
                revision: u32::try_from(snapshot.revision).unwrap_or(u32::MAX),
                issues: snapshot.issues,
                links: snapshot.links,
                problem: None,
            },
            Err(error) => IssuesRead {
                revision: 0,
                issues: Vec::new(),
                links: Vec::new(),
                problem: Some(sync_problem::store(&error)),
            },
        })
    }

    /// Reads one view of the saved issues: the rows are ready to draw (see `views.rs`). It needs
    /// no network and no token. A store that could not open comes back as data, with no rows. A
    /// failed read rejects with a sentence, so the rows on screen stay. A failed sync is
    /// `attention` next to the rows: it never hides them.
    pub async fn read_view(this: Instance<Self>, query: ViewQuery) -> Result<ViewRead, String> {
        let (engine, problem) = this.with(|s| (s.engine.clone(), s.problem.clone()));
        let Some(engine) = engine else {
            let problem = problem.unwrap_or_else(|| {
                sync_problem::store(&crate::store::StoreError::Io {
                    what: "closed".to_owned(),
                })
            });
            return Ok(views::failed(&query, problem));
        };
        let store = engine.store().clone();
        let asked = query.clone();
        let result = blocking(move || {
            let shown = Shown {
                now: std::time::SystemTime::now(),
                mono: std::time::Duration::ZERO,
                zone: clock::local_zone(),
            };
            views::read_view(&store, &asked, views::text::this_year(), &shown)
        })
        .await
        .map_err(stopped)?;
        Ok(match result {
            Ok(mut read) => {
                read.attention = engine
                    .status()
                    .last_failure
                    .map(|failure| views::attention::of(failure.problem));
                read
            }
            // A rejection keeps the rows on screen. An answer with no rows would replace them.
            Err(error) => {
                let problem = sync_problem::store(&error);
                return Err(format!("{}. {}", problem.title, problem.fix));
            }
        })
    }

    /// Reads the saved details of one issue (properties, description, comments), ready to draw. It
    /// needs no network and no token, and converts the saved documents off the engine thread. With
    /// nothing saved, `details` is empty and `text` says so. A failed read rejects with a sentence.
    pub async fn read_details(
        this: Instance<Self>,
        issue_id: String,
    ) -> Result<DetailsRead, String> {
        let engine = this.with(|s| s.engine.clone());
        let Some(engine) = engine else {
            return Ok(DetailsRead {
                issue_id,
                details: None,
                text: Some(detail_view::not_saved_text()),
            });
        };
        let wanted = issue_id.clone();
        let result = blocking(move || engine.read_details(&wanted))
            .await
            .map_err(stopped)?;
        result.map_err(|error| {
            let problem = sync_problem::store(&error);
            format!("{}. {}", problem.title, problem.fix)
        })
    }

    /// Refreshes the details of one issue from Jira and saves them (story 4.1). With `explicit`
    /// false (the pane opened the issue) it waits 300 ms first and asks only if the saved details
    /// are missing or old. With `explicit` true (Cmd+R) it asks at once. At most one refresh runs:
    /// a new one cancels the old. Every end is an outcome with a ready sentence (never a rejection
    /// for a failed request), and it says which issue it is for. A request never goes out during a
    /// `Retry-After` wait, and an automatic refresh sends none while automatic syncs are paused.
    pub async fn refresh_details(
        this: Instance<Self>,
        issue_id: String,
        explicit: bool,
    ) -> Result<DetailsRefresh, String> {
        let engine = this.with(|s| s.engine.clone());
        let Some(engine) = engine else {
            return Ok(DetailsRefresh {
                issue_id,
                outcome: RefreshOutcome::Failed,
                text: Some("The saved issues are not open.".to_owned()),
                details: None,
            });
        };
        let mode = if explicit { Mode::Explicit } else { Mode::Auto };
        background(async move { engine.refresh_details(issue_id, mode).await })
            .await
            .map_err(stopped)
    }

    /// Cancels the refresh that runs, if any: the pane shows something that is not an issue.
    pub async fn cancel_details(this: Instance<Self>) {
        if let Some(engine) = this.with(|s| s.engine.clone()) {
            engine.cancel_details();
        }
    }

    /// The values that a person can choose for one filter type: from the saved issues of the view,
    /// ignoring every filter, sorted, with counts and ready-made text, and a search over long lists
    /// (see `views/choices.rs`). It needs no network and no token. A store that could not open gives
    /// an empty list. A failed read rejects with a sentence.
    pub async fn read_choices(
        this: Instance<Self>,
        query: ChoicesQuery,
    ) -> Result<ChoiceList, String> {
        let engine = this.with(|s| s.engine.clone());
        let Some(engine) = engine else {
            return Ok(views::build_choices(
                &views::load::Loaded::default(),
                &query,
            ));
        };
        let store = engine.store().clone();
        let result = blocking(move || views::read_choices(&store, &query))
            .await
            .map_err(stopped)?;
        result.map_err(|error| {
            let problem = sync_problem::store(&error);
            format!("{}. {}", problem.title, problem.fix)
        })
    }

    /// The boards that Jira listed for one project, as saved, with the availability of the list and
    /// of each board and a ready sentence for each. It needs no network and no token. A store that
    /// could not open gives an empty list. A failed read rejects with a sentence.
    pub async fn list_boards(this: Instance<Self>, project: String) -> Result<BoardsRead, String> {
        let engine = this.with(|s| s.engine.clone());
        let Some(engine) = engine else {
            return Ok(BoardsRead {
                revision: 0,
                project,
                list_state: ListState::Unknown,
                listed_at: None,
                list_text: None,
                boards: Vec::new(),
                wanted_limit: 0,
            });
        };
        let result = blocking(move || engine.list_boards(&project))
            .await
            .map_err(stopped)?;
        result.map_err(|error| {
            let problem = sync_problem::store(&error);
            format!("{}. {}", problem.title, problem.fix)
        })
    }

    /// Says that a person wants a board synced (or no longer does). Only wanted, scrum boards are
    /// ever read, at most five at once. It needs no network. The answer says why a request was
    /// refused.
    pub async fn set_board_wanted(
        this: Instance<Self>,
        board: u32,
        wanted: bool,
    ) -> Result<WantedResult, String> {
        let engine = this.with(|s| s.engine.clone());
        let Some(engine) = engine else {
            return Ok(WantedResult {
                board,
                outcome: WantedOutcome::NoSuchBoard,
                text: wanted_text(WantedOutcome::NoSuchBoard),
            });
        };
        let result = blocking(move || engine.set_board_wanted(board, wanted))
            .await
            .map_err(stopped)?;
        result.map_err(|error| {
            let problem = sync_problem::store(&error);
            format!("{}. {}", problem.title, problem.fix)
        })
    }

    /// Reads one wanted board from Jira now, without the five minute wait. The answer comes at once
    /// (`started`, or `queued` behind a running sync or a wait that Jira asked for). The result is
    /// saved, and a change event follows if something changed. Read the board again then.
    pub async fn refresh_board(this: Instance<Self>, board: u32) -> Result<BoardRefresh, String> {
        let engine = this.with(|s| s.engine.clone());
        let Some(engine) = engine else {
            return Ok(BoardRefresh {
                board,
                outcome: BoardRefreshOutcome::NotWanted,
                text: refresh_text(BoardRefreshOutcome::NotWanted),
            });
        };
        let result = blocking(move || engine.refresh_board(board))
            .await
            .map_err(stopped)?;
        result.map_err(|error| {
            let problem = sync_problem::store(&error);
            format!("{}. {}", problem.title, problem.fix)
        })
    }

    /// Reads the raw saved structure of one board in one transaction: settings, columns, sprints,
    /// the ordered lists with estimates, the issues, their ages and ready sentences. It needs no
    /// network and no token. Rows that are ready to draw come with Planning and Sprint.
    pub async fn read_board(this: Instance<Self>, board: u32) -> Result<BoardRaw, String> {
        let engine = this.with(|s| s.engine.clone());
        let Some(engine) = engine else {
            return Ok(crate::store::boards::read::BoardRaw::not_found(0));
        };
        let result = blocking(move || engine.read_board(board))
            .await
            .map_err(stopped)?;
        result.map_err(|error| {
            let problem = sync_problem::store(&error);
            format!("{}. {}", problem.title, problem.fix)
        })
    }

    /// Starts a full sync if none has finished yet, or if the start date field in the CURRENT
    /// settings differs from the one the saved dates come from. It reads the settings file (off
    /// the engine thread), never a token. A problem with the settings is returned as `failed`
    /// with the problem, never as `notNeeded`.
    pub async fn start_sync_if_needed(this: Instance<Self>) -> Result<StartResult, String> {
        let engine = this.with(|s| s.engine.clone());
        let Some(engine) = engine else {
            return Self::start_sync(this).await;
        };
        let checked = {
            let engine = engine.clone();
            blocking(move || engine.needs_full_sync_now())
                .await
                .map_err(stopped)?
        };
        match checked {
            Ok(true) => Self::start_sync(this).await,
            Ok(false) => Ok(this.with(|s| StartResult {
                outcome: StartOutcome::NotNeeded,
                problem: None,
                status: s.current_status(),
            })),
            Err(problem) => Ok(this.with(|s| StartResult {
                outcome: StartOutcome::Failed,
                problem: Some(problem),
                status: s.current_status(),
            })),
        }
    }

    /// Starts the schedule (story 3.1): the launch sync (a full sync if one is needed, else a delta),
    /// then a delta every 30 seconds (the `sync_interval_seconds` setting) and a full sync every 30
    /// minutes. Rust owns the schedule. Call it once when the app is ready: a second call changes
    /// nothing and returns the status with outcome `scheduled`. It never blocks the engine thread.
    /// Closing the session stops the schedule at once.
    pub async fn start_syncing(this: Instance<Self>) -> StartResult {
        this.with(|s| {
            let (outcome, problem) = match &s.engine {
                None => (StartOutcome::Failed, s.problem.clone()),
                Some(engine) if engine.start_syncing() => (StartOutcome::Started, None),
                Some(_) => (StartOutcome::Scheduled, None),
            };
            StartResult {
                outcome,
                problem,
                status: s.current_status(),
            }
        })
    }

    /// Starts a full sync, unless one runs. While a delta runs, or Jira asked proji to wait, it
    /// queues ONE full sync (outcome `queued`): more calls queue nothing more.
    pub async fn start_sync(this: Instance<Self>) -> Result<StartResult, String> {
        let engine = this.with(|s| s.engine.clone());
        let Some(engine) = engine else {
            return Ok(this.with(|s| StartResult {
                outcome: StartOutcome::Failed,
                problem: s.problem.clone(),
                status: s.current_status(),
            }));
        };
        let started = {
            let engine = engine.clone();
            blocking(move || engine.start_full_sync())
                .await
                .map_err(stopped)?
        };
        let (outcome, problem) = match started {
            Ok(Start::Started) => (StartOutcome::Started, None),
            Ok(Start::AlreadyRunning | Start::Skipped) => (
                StartOutcome::AlreadyRunning,
                Some(sync_problem::already_running()),
            ),
            Ok(Start::Queued) => (StartOutcome::Queued, None),
            Ok(Start::Stopped) => (
                StartOutcome::Failed,
                Some(sync_problem::sync(&crate::sync::SyncError::Stopped)),
            ),
            Err(error) => (StartOutcome::Failed, Some(sync_problem::store(&error))),
        };
        Ok(this.with(|s| StartResult {
            outcome,
            problem,
            status: s.current_status(),
        }))
    }

    /// Stops a running sync (it saves nothing) and waits for the worker, without blocking the
    /// UI. Call it when the app quits.
    pub async fn close(this: Instance<Self>) -> Result<(), String> {
        let engine = this.with(|s| s.engine.clone());
        if let Some(engine) = engine {
            engine.stop();
            blocking(move || engine.join_all()).await.map_err(stopped)?;
        }
        Ok(())
    }
}

impl Session {
    fn current_status(&self) -> SyncStatus {
        match (&self.engine, &self.problem) {
            (Some(engine), _) => engine.status(),
            (None, Some(problem)) => status::closed(problem.clone()),
            (None, None) => status::closed(sync_problem::store(&crate::store::StoreError::Io {
                what: "closed".to_owned(),
            })),
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some(engine) = self.engine.take() {
            engine.stop();
            // Never join on the engine thread.
            std::thread::spawn(move || engine.join_all());
        }
    }
}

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
            },
            Ok(opened) => {
                let session = Session {
                    engine: Some(opened.engine.clone()),
                    problem: None,
                    on_change: Rc::new(RefCell::new(None)),
                    on_status: Rc::new(RefCell::new(None)),
                };
                deliver(
                    Arc::downgrade(&opened.engine),
                    opened.wakes,
                    session.on_change.clone(),
                    session.on_status.clone(),
                );
                session
            }
        };
        Ok(session)
    }
}

/// The task on the engine thread. It turns what the worker sent into callbacks, one delivery for
/// everything that waits. Only plain data comes through the channel.
fn deliver(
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
