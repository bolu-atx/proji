//! The `Library` module that TSX calls: the saved issues and the sync. All logic and all text are in Rust. TSX
//! opens the library, listens for events, starts a sync and reads issues; reading needs no network and no token. The
//! sync worker belongs to the app: a `Session` stops and joins it when it is freed, and a listener's `Stop` only
//! removes the listener. Changes to Jira (stories 8.1 to 8.3) are in `library/changes.rs`, moves in `library/moves.rs`.
//!
//! Events: `onChange` fires once after a commit, with a revision and no issue data (read the issues again).
//! `onStatus` fires for progress, a failure or the end of a sync. Events that wait for the engine thread are
//! combined into one. A failed sync fires no change event.

mod boards;
mod changes;
mod deliver;
mod moves;
mod reads;
mod start;
mod types;

pub use types::{ChangeEvent, IssuesRead, StartOutcome, StartResult};

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use nsh_core::prelude::*;

use crate::agile_view;
use crate::agile_view::wire::{
    BoardCard, BoardChoicesQuery, BoardPicker, BoardStepRequest, BoardStepResult, IssueFacts,
    PlanItem, PlanningMove, PlanningMoveRequest, PlanningQuery, PlanningRead, SprintQuery,
    SprintRead,
};
use crate::boards_view::{BoardRefresh, WantedResult};
use crate::detail_view::{DetailsRead, DetailsRefresh};
use crate::finder::{FindQuery, FindRead};
use crate::moves_view::{IssueMoveRequest, MoveAnswer};
use crate::relations::RelationsRead;
use crate::remote_view::{self, JiraOutcome, JiraRead};
use crate::report::Problem;
use crate::settings::real::{RealRequest, RealView};
use crate::settings::view::{
    ChangeReview, DisconnectOutcome, DisconnectPlan, JiraChoices, SaveOutcome, SettingsChange,
    SettingsCopy, SettingsView, TokenCheck,
};
use crate::settings::{self, Ctx as SettingsCtx, hold::Hold as SettingsHold};
use crate::store::boards::read::{BoardRaw, BoardsRead};
use crate::sync::engine::Engine;
use crate::sync::engine::writes_actions::Target;
use crate::sync::problem as sync_problem;
use crate::sync::status::{self, SyncStatus};
use crate::timeline_view::{
    self, DetailsRequest, FrameRequest, MoveRequest, Moved, StepRequest, StepResult,
    TimelineDetails, TimelineFrame, TimelineQuery, TimelineRead,
};
use crate::views::choices::{ChoiceList, ChoicesQuery};
use crate::views::{ViewQuery, ViewRead};
use crate::writes_view::{
    AllowedChanges, ChangesAvailable, ChangesEvent, ChangesRead, DraftRead, DraftSaved,
    LabelChoices, PeoplePage, WriteAnswer,
};

/// The saved issues of one site, and the sync that fills them.
#[class]
pub struct Session {
    pub(crate) engine: Option<Arc<Engine>>,
    problem: Option<Problem>,
    on_change: Rc<RefCell<Option<Callback<ChangeEvent>>>>,
    on_status: Rc<RefCell<Option<Callback<SyncStatus>>>>,
    pub(crate) on_changes: Rc<RefCell<Option<Callback<ChangesEvent>>>>,
    /// The prepared timeline of the project that shows (story 5.1). It lives on the engine thread.
    timeline: timeline_view::Service,
    /// What Settings holds between calls: a checked token, a reviewed change (`settings.rs`).
    settings: Arc<SettingsHold>,
    /// The prepared Planning and Sprint (stories 7.2 and 7.3). They live on the engine thread.
    agile: agile_view::Service,
}

pub(crate) fn stopped<E>(_: E) -> String {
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
        Self::read_issues_now(this).await
    }

    /// Reads one view of the saved issues: the rows are ready to draw (see `views.rs`). It needs
    /// no network and no token. A store that could not open comes back as data, with no rows. A
    /// failed read rejects with a sentence, so the rows on screen stay. A failed sync is
    /// `attention` next to the rows: it never hides them.
    pub async fn read_view(this: Instance<Self>, query: ViewQuery) -> Result<ViewRead, String> {
        Self::read_view_now(this, query).await
    }

    /// Reads the saved details of one issue (properties, description, comments), ready to draw. It
    /// needs no network and no token, and converts the saved documents off the engine thread. With
    /// nothing saved, `details` is empty and `text` says so. A failed read rejects with a sentence.
    pub async fn read_details(
        this: Instance<Self>,
        issue_id: String,
    ) -> Result<DetailsRead, String> {
        Self::read_details_now(this, issue_id).await
    }

    /// Reads the saved relationships of one issue (story 4.2): the parents, children, blockers and other
    /// links, ready to draw, in one read transaction. It needs no network and no token, and it does
    /// not wait for the details: it works for an issue whose details were never fetched, and for an
    /// issue that is not saved (it then shows what a link says). `relations.revision` is the revision
    /// it was read at: read again after a change. A failed read rejects with a sentence.
    pub async fn read_relations(
        this: Instance<Self>,
        issue_id: String,
    ) -> Result<RelationsRead, String> {
        Self::read_relations_now(this, issue_id).await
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
        Self::refresh_details_now(this, issue_id, explicit).await
    }

    /// Cancels the refresh that runs, if any: the pane shows something that is not an issue.
    pub async fn cancel_details(this: Instance<Self>) {
        if let Some(engine) = this.with(|s| s.engine.clone()) {
            engine.cancel_details();
        }
    }

    /// Quick find (story 6.1): the saved issues by key or title, ready to draw (see `finder.rs`). It
    /// needs no network and no token. The index of the revision is built once, off the engine thread,
    /// and shared. A failed read rejects with a sentence, so the window can offer to try again.
    pub async fn find(this: Instance<Self>, query: FindQuery) -> Result<FindRead, String> {
        Self::find_now(this, query).await
    }

    /// Searches Jira for `text`, only because a person asked (story 6.2). It saves nothing. Every end is
    /// an outcome with a ready sentence. See `sync/engine/search.rs` for the rules.
    pub async fn start_jira_search(this: Instance<Self>, text: String) -> JiraRead {
        let engine = this.with(|s| s.engine.clone());
        let Some(engine) = engine else {
            return remote_view::bare(
                0,
                JiraOutcome::Stopped,
                Some("The saved issues are not open.".to_owned()),
            );
        };
        background(async move { engine.search_start(text).await })
            .await
            .unwrap_or_else(|_| remote_view::bare(0, JiraOutcome::Stopped, None))
    }

    /// Loads the next page of search `number`, only because a person asked.
    pub async fn more_jira_search(this: Instance<Self>, number: u32) -> JiraRead {
        let engine = this.with(|s| s.engine.clone());
        let Some(engine) = engine else {
            return remote_view::bare(number, JiraOutcome::Stopped, None);
        };
        background(async move { engine.search_more(number).await })
            .await
            .unwrap_or_else(|_| remote_view::bare(number, JiraOutcome::Stopped, None))
    }

    /// The saved flags of the loaded Jira results again, by ID, for the current revision. It asks
    /// Jira for nothing.
    pub async fn recheck_jira_search(this: Instance<Self>, number: u32) -> JiraRead {
        let engine = this.with(|s| s.engine.clone());
        let Some(engine) = engine else {
            return remote_view::bare(number, JiraOutcome::Stopped, None);
        };
        background(async move { engine.search_recheck(number).await })
            .await
            .unwrap_or_else(|_| remote_view::bare(number, JiraOutcome::Stopped, None))
    }

    /// Cancels the running Jira search and forgets it: the window closed or the text changed.
    pub async fn cancel_jira_search(this: Instance<Self>) {
        if let Some(engine) = this.with(|s| s.engine.clone()) {
            engine.cancel_search();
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
        Self::read_choices_now(this, query).await
    }

    /// The boards that Jira listed for one project, as saved, with the availability of the list and
    /// of each board and a ready sentence for each. It needs no network and no token. A store that
    /// could not open gives an empty list. A failed read rejects with a sentence.
    pub async fn list_boards(this: Instance<Self>, project: String) -> Result<BoardsRead, String> {
        Self::list_boards_now(this, project).await
    }

    /// Says that a person wants a board synced (or no longer does). Only wanted, scrum boards are
    /// ever read, at most five at once. It needs no network. The answer says why a request was
    /// refused.
    pub async fn set_board_wanted(
        this: Instance<Self>,
        board: u32,
        wanted: bool,
    ) -> Result<WantedResult, String> {
        Self::set_board_wanted_now(this, board, wanted).await
    }

    /// Reads one wanted board from Jira now, without the five minute wait. The answer comes at once
    /// (`started`, or `queued` behind a running sync or a wait that Jira asked for). The result is
    /// saved, and a change event follows if something changed. Read the board again then.
    pub async fn refresh_board(this: Instance<Self>, board: u32) -> Result<BoardRefresh, String> {
        Self::refresh_board_now(this, board).await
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

    /// Prepares one project's timeline from the saved issues, off the engine thread (story 5.1), and
    /// keeps it in memory for `timelineFrame`, `timelineMove`, `timelineStep` and `timelineDetails`. The
    /// answer holds the counts, the filters and the words, never every issue. It replaces the data
    /// that was prepared before: ask again after a new revision or when the project, the closed rows or
    /// the filters change. It needs no network and no token. A failed read rejects with a sentence.
    pub async fn prepare_timeline(
        this: Instance<Self>,
        query: TimelineQuery,
    ) -> Result<TimelineRead, String> {
        Self::prepare_timeline_now(this, query).await
    }

    /// One frame of the prepared timeline: the rows near the viewport, the visible dates, today's
    /// line and the blocker lines. It answers from memory, at once, in the same turn (it is not
    /// `async`: it does bounded work for the rows and days in view, and never reads SQLite). With
    /// old data or after a change of day it is `stale` and draws nothing.
    pub fn timeline_frame(&self, request: FrameRequest) -> TimelineFrame {
        self.timeline.frame(&request)
    }

    /// Moves the dates, zooms, or goes to today or to the selected issue, from the prepared timeline
    /// (the rules are in `timeline/scroll.rs`). It answers from memory.
    pub fn timeline_move(&self, request: MoveRequest) -> Moved {
        self.timeline.mv(&request)
    }

    /// A key of the tree in the timeline: the next row, the previous one, open, close, and where a row is.
    /// It answers from memory.
    pub fn timeline_step(&self, request: StepRequest) -> StepResult {
        self.timeline.step(&request)
    }

    /// The words about one issue of the timeline: its dates, the problems with them and its date
    /// conflicts, also when nothing of it is drawn. It answers from memory. `None` for old data or an
    /// issue that is not in the timeline.
    pub fn timeline_details(&self, request: DetailsRequest) -> Option<TimelineDetails> {
        self.timeline.details(&request)
    }

    /// The projects, the boards of one project and every board that is synced, as saved, with Rust's sentences (story 7.2).
    pub async fn read_board_picker(
        this: Instance<Self>,
        project: Option<String>,
    ) -> Result<BoardPicker, String> {
        Self::read_board_picker_now(this, project).await
    }

    /// Prepares Planning for one board off the engine thread (story 7.2): the groups, the epics and the IDs of the items that show.
    pub async fn prepare_planning(
        this: Instance<Self>,
        query: PlanningQuery,
    ) -> Result<PlanningRead, String> {
        Self::prepare_planning_now(this, query).await
    }

    /// One item of the prepared Planning, from memory (it is not `async`: a lookup in a map).
    pub fn planning_item(&self, id: String) -> Option<PlanItem> {
        self.agile.planning()?.item(&id, self.agile.today())
    }

    /// What a key does in the prepared Planning. `stale` if the prepared answer is another one.
    pub fn planning_step(&self, request: BoardStepRequest) -> BoardStepResult {
        match self.agile.planning() {
            Some(prepared) if prepared.id == request.prepared => prepared.step(&request),
            _ => agile_view::stale_step(),
        }
    }

    /// Builds the request that `moveIssues` sends for the selected Planning rows of one group
    /// (story 8.4), or the ready words that say why not. From memory, at once, so it is not
    /// `async`. `stale` if the prepared answer is another one.
    pub fn planning_move(&self, request: PlanningMoveRequest) -> PlanningMove {
        match self.agile.planning() {
            Some(prepared) if prepared.id == request.prepared => prepared.move_request(&request),
            _ => agile_view::planning_move::stale(),
        }
    }

    /// The facts of one issue for the details pane, from the prepared Planning.
    pub fn planning_facts(&self, issue: String) -> Option<IssueFacts> {
        self.agile.planning()?.facts(&issue)
    }

    /// The values of one filter type in the prepared Planning.
    pub fn planning_choices(&self, query: BoardChoicesQuery) -> crate::views::choices::ChoiceList {
        match self.agile.planning() {
            Some(prepared) => prepared.choices(query.kind, &query.selected, &query.text),
            None => agile_view::no_choices(query),
        }
    }

    /// Prepares Sprint for one board off the engine thread (story 7.3). The cards come from `sprintCard`.
    pub async fn prepare_sprint(
        this: Instance<Self>,
        query: SprintQuery,
    ) -> Result<SprintRead, String> {
        Self::prepare_sprint_now(this, query).await
    }

    /// One card of the prepared Sprint, from memory.
    pub fn sprint_card(&self, id: String) -> Option<BoardCard> {
        self.agile.sprint()?.card(&id, self.agile.today())
    }

    /// What a key does in the prepared Sprint: Rust's targets.
    pub fn sprint_step(&self, request: BoardStepRequest) -> BoardStepResult {
        match self.agile.sprint() {
            Some(prepared) if prepared.id == request.prepared => prepared.step(&request),
            _ => agile_view::stale_step(),
        }
    }

    /// The facts of one issue for the details pane, from the prepared Sprint.
    pub fn sprint_facts(&self, issue: String) -> Option<IssueFacts> {
        self.agile.sprint()?.facts(&issue)
    }

    /// The values of one filter type in the prepared Sprint.
    pub fn sprint_choices(&self, query: BoardChoicesQuery) -> crate::views::choices::ChoiceList {
        match self.agile.sprint() {
            Some(prepared) => prepared.choices(query.kind, &query.selected, &query.text),
            None => agile_view::no_choices(query),
        }
    }

    /// Starts a full sync if none has finished yet, or if the start date field in the CURRENT
    /// settings differs from the one the saved dates come from. It reads the settings file (off
    /// the engine thread), never a token. A problem with the settings is returned as `failed`
    /// with the problem, never as `notNeeded`.
    pub async fn start_sync_if_needed(this: Instance<Self>) -> Result<StartResult, String> {
        Self::start_sync_if_needed_now(this).await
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
        Self::start_sync_now(this).await
    }

    /// Calls `listener` after the changes to Jira were updated (saved, sent, checked, closed or
    /// dismissed) or another permission was read. The event holds a number, no data: read the changes again.
    pub fn on_changes(&mut self, listener: Callback<ChangesEvent>) -> Stop {
        *self.on_changes.borrow_mut() = Some(listener);
        let slot = self.on_changes.clone();
        Stop::new(move || {
            slot.borrow_mut().take();
        })
    }

    /// How many requests proji made, and how near Jira's rate limit is (story 6.5). From memory, at once.
    /// It sends nothing.
    pub fn request_use(&self) -> crate::usage::RequestUse {
        crate::usage::shared().read()
    }

    /// Whether changes to Jira can be made here (a test server, or a permitted real site). Read only: it sends
    /// nothing and decides nothing about sending, because the checks in the write engine stay as they are.
    pub fn changes_available(&self) -> ChangesAvailable {
        Self::changes_available_now(self.engine.as_ref())
    }

    /// The changes of one issue, or (`issue_id` empty) every open change, ready to draw. No network.
    pub async fn read_changes(
        this: Instance<Self>,
        issue_id: String,
    ) -> Result<ChangesRead, String> {
        Self::read_changes_now(this, issue_id).await
    }

    /// Reads the status changes that Jira allows now. See `writes.rs` for where changes can go.
    pub async fn allowed_status_changes(
        this: Instance<Self>,
        issue_id: String,
    ) -> Result<AllowedChanges, String> {
        let closed = Self::closed_allowed(issue_id.clone());
        Self::with_engine(this, closed, move |e| async move {
            e.allowed_status_changes(issue_id).await
        })
        .await
    }

    /// Changes the status with one change of the list that `allowedStatusChanges` returned.
    pub async fn change_status(
        this: Instance<Self>,
        issue_id: String,
        list: u32,
        change_id: String,
    ) -> Result<WriteAnswer, String> {
        Self::change_status_now(this, issue_id, list, change_id).await
    }

    /// Moves or ranks issues on a board (stories 8.4 and 8.9, `sync/engine/moves.rs`). One answer with a
    /// result for each issue. Nothing is sent again by itself: ask `checkChange` for an unclear move.
    pub async fn move_issues(
        this: Instance<Self>,
        request: IssueMoveRequest,
    ) -> Result<MoveAnswer, String> {
        Self::move_issues_now(this, request).await
    }

    /// The status changes that lead one issue into a board column (`status_ids` are the column's
    /// status IDs). Read-only. Send the chosen one with `changeStatus` and the same list number.
    pub async fn column_moves(
        this: Instance<Self>,
        issue_id: String,
        status_ids: Vec<String>,
    ) -> Result<AllowedChanges, String> {
        Self::column_moves_now(this, issue_id, status_ids).await
    }

    /// Searches the people who can be assigned to an issue, one page. A late answer is `stale`.
    pub async fn search_people(
        this: Instance<Self>,
        issue_id: String,
        query: String,
        start_at: u32,
    ) -> Result<PeoplePage, String> {
        Self::search_people_now(this, issue_id, query, start_at).await
    }

    /// Assigns an issue to an active person that `searchPeople` showed.
    pub async fn assign_issue(
        this: Instance<Self>,
        issue_id: String,
        account_id: String,
    ) -> Result<WriteAnswer, String> {
        Self::assign_now(this, issue_id, Target::Person(account_id)).await
    }

    /// Assigns an issue to the account that proji checked.
    pub async fn assign_to_me(
        this: Instance<Self>,
        issue_id: String,
    ) -> Result<WriteAnswer, String> {
        Self::assign_now(this, issue_id, Target::Me).await
    }

    /// Unassigns an issue (sends `null`).
    pub async fn unassign_issue(
        this: Instance<Self>,
        issue_id: String,
    ) -> Result<WriteAnswer, String> {
        Self::assign_now(this, issue_id, Target::Nobody).await
    }

    /// The labels that can be chosen for an issue, from the saved issues. No network.
    pub async fn label_choices(
        this: Instance<Self>,
        issue_id: String,
        query: String,
    ) -> Result<LabelChoices, String> {
        Self::label_choices_now(this, issue_id, query).await
    }

    /// Adds (`add`) or removes ONE label. The issue's other labels are not sent.
    pub async fn change_label(
        this: Instance<Self>,
        issue_id: String,
        label: String,
        add: bool,
    ) -> Result<WriteAnswer, String> {
        Self::change_label_now(this, issue_id, label, add).await
    }

    /// Saves the draft of a comment after an edit. A lower `edit_no` never replaces a higher one.
    pub async fn save_draft(
        this: Instance<Self>,
        issue_id: String,
        text: String,
        edit_no: u32,
    ) -> Result<DraftSaved, String> {
        let closed = Self::closed_saved(issue_id.clone(), edit_no);
        Self::with_engine(this, closed, move |e| async move {
            e.save_draft(issue_id, text, edit_no).await
        })
        .await
    }

    /// Reads the saved draft of an issue's comment.
    pub async fn read_draft(this: Instance<Self>, issue_id: String) -> Result<DraftRead, String> {
        let closed = Self::closed_draft(issue_id.clone());
        Self::with_engine(this, closed, move |e| async move {
            e.read_draft(issue_id).await
        })
        .await
    }

    /// Posts the saved draft. If the comments cannot be read first, nothing is sent and the answer
    /// is `needsConfirmation`: ask again with `accept_unchecked`. `accept_repost` accepts the warning about an earlier unclear post.
    pub async fn post_comment(
        this: Instance<Self>,
        issue_id: String,
        accept_unchecked: bool,
        accept_repost: bool,
    ) -> Result<WriteAnswer, String> {
        let closed = Self::closed_answer(issue_id.clone());
        Self::with_engine(this, closed, move |e| async move {
            e.post_comment(issue_id, accept_unchecked, accept_repost)
                .await
        })
        .await
    }

    /// Checks an unclear change again, when a person asks.
    pub async fn check_change(
        this: Instance<Self>,
        local_id: String,
    ) -> Result<WriteAnswer, String> {
        let closed = Self::closed_answer(String::new());
        Self::with_engine(this, closed, move |e| async move {
            e.check_change(local_id, true).await
        })
        .await
    }

    /// Cancels a queued change, if its turn has not come. `title` and `whatToDo` say what happened.
    pub async fn cancel_change(
        this: Instance<Self>,
        local_id: String,
    ) -> Result<WriteAnswer, String> {
        let closed = Self::closed_answer(String::new());
        Self::with_engine(this, closed, move |e| async move {
            e.cancel_change(local_id).await
        })
        .await
    }

    /// Closes an unclear change without a check, after the person accepted the warning.
    pub async fn close_unclear_change(
        this: Instance<Self>,
        local_id: String,
        warning_accepted: bool,
    ) -> Result<WriteAnswer, String> {
        let closed = Self::closed_answer(String::new());
        Self::with_engine(this, closed, move |e| async move {
            e.close_unclear_change(local_id, warning_accepted).await
        })
        .await
    }

    /// Dismisses the message of a change that did not work. True if it was dismissed.
    pub async fn dismiss_change_message(
        this: Instance<Self>,
        local_id: String,
    ) -> Result<bool, String> {
        Self::with_engine(this, false, move |e| async move {
            e.dismiss_message(local_id).await
        })
        .await
    }

    /// The fixed texts of the Settings view.
    pub fn settings_copy(&self) -> SettingsCopy {
        settings::text::copy()
    }

    /// What is set now. Files only: no request, no command, no token.
    pub async fn read_settings(this: Instance<Self>) -> Result<SettingsView, String> {
        settings::session::read(this.with(|s| s.engine.clone())).await
    }

    /// The projects and date fields of the site, only because a person pressed the button.
    pub async fn load_settings_choices(this: Instance<Self>) -> Result<JiraChoices, String> {
        settings::choices::load(&SettingsCtx::system(), &this.with(|s| s.settings.clone())).await
    }

    /// Checks a change with Jira and says what it will change. Nothing is written.
    pub async fn check_settings(
        this: Instance<Self>,
        change: SettingsChange,
    ) -> Result<ChangeReview, String> {
        let (hold, engine) = this.with(|s| (s.settings.clone(), s.engine.clone()));
        let store = engine.map(|e| e.store().clone());
        settings::review::check_change(&SettingsCtx::system(), &hold, store, change).await
    }

    /// Writes the settings that `check_settings` accepted, and tells the engine.
    pub async fn save_settings(
        this: Instance<Self>,
        review_id: u32,
    ) -> Result<SaveOutcome, String> {
        let (hold, engine) = this.with(|s| (s.settings.clone(), s.engine.clone()));
        settings::save::save_change_async(SettingsCtx::system(), hold, engine, review_id).await
    }

    /// Checks a typed token (passed in once, held in Rust, never sent back).
    pub async fn check_token(this: Instance<Self>, token: String) -> Result<TokenCheck, String> {
        let (hold, engine) = this.with(|s| (s.settings.clone(), s.engine.clone()));
        settings::session::check_token(hold, engine, token).await
    }

    /// Saves the token that `check_token` accepted. `confirmed` is the yes to "plain text".
    pub async fn save_token(this: Instance<Self>, confirmed: bool) -> Result<SaveOutcome, String> {
        let (hold, engine) = this.with(|s| (s.settings.clone(), s.engine.clone()));
        settings::token::save_token_async(SettingsCtx::system(), hold, engine, confirmed).await
    }

    /// Settings: the permission for changes on a real site (`settings/real.rs`). Files only.
    pub async fn real_changes(
        this: Instance<Self>,
        request: RealRequest,
    ) -> Result<RealView, String> {
        settings::real::run(this.with(|s| s.engine.clone()), request).await
    }

    /// Forgets a checked token and a reviewed change; stops the request that runs.
    pub fn forget_settings(&self) {
        self.settings.reset();
    }

    /// What Disconnect would remove (real paths) and what stays. Changes nothing.
    pub async fn disconnect_plan(this: Instance<Self>) -> Result<DisconnectPlan, String> {
        settings::session::plan(this.with(|s| s.engine.clone())).await
    }

    /// Disconnects: stops the schedule and every request, waits, then removes the token, the settings
    /// and the saved issues of this site, in that order. The session is closed after it. `shown` is
    /// the person's yes: the `fingerprint` of the plan that the panel showed (empty is no yes).
    pub async fn disconnect(
        this: Instance<Self>,
        shown: String,
    ) -> Result<DisconnectOutcome, String> {
        let engine = this.with(|s| s.engine.clone());
        settings::session::disconnect(shown, engine, move || {
            this.with_mut(|s| {
                s.timeline.clear();
                s.agile.clear();
                s.settings.reset();
                s.engine.take()
            })
        })
        .await
    }

    /// Stops a running sync (it saves nothing) and waits for the worker, without blocking the
    /// UI. Call it when the app quits.
    pub async fn close(this: Instance<Self>) -> Result<(), String> {
        let engine = this.with_mut(|s| {
            s.timeline.clear();
            s.settings.reset();
            s.agile.clear();
            s.engine.clone()
        });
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
