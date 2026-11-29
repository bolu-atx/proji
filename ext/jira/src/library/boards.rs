//! The bodies of the Session methods of boards, Planning and Sprint.
//! A `#[class]` can have only one `impl` block, so the methods themselves, with their docs, are in `library.rs`.

use nsh_core::prelude::*;

use super::{Session, stopped};
use crate::agile_view::wire::{BoardPicker, PlanningQuery, PlanningRead, SprintQuery, SprintRead};
use crate::agile_view::{self, planning as agile_planning, sprint as agile_sprint};
use crate::boards_view::{
    BoardRefresh, BoardRefreshOutcome, WantedOutcome, WantedResult, refresh_text, wanted_text,
};
use crate::store::boards::read::{BoardsRead, ListState};
use crate::sync::problem as sync_problem;

impl Session {
    /// The body of `list_boards` in `library.rs`.
    pub(super) async fn list_boards_now(
        this: Instance<Self>,
        project: String,
    ) -> Result<BoardsRead, String> {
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

    /// The body of `set_board_wanted` in `library.rs`.
    pub(super) async fn set_board_wanted_now(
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

    /// The body of `refresh_board` in `library.rs`.
    pub(super) async fn refresh_board_now(
        this: Instance<Self>,
        board: u32,
    ) -> Result<BoardRefresh, String> {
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

    /// The body of `read_board_picker` in `library.rs`.
    pub(super) async fn read_board_picker_now(
        this: Instance<Self>,
        project: Option<String>,
    ) -> Result<BoardPicker, String> {
        let (engine, shown) = this.with(|s| (s.engine.clone(), s.agile.shown()));
        let key = project.clone();
        let data = agile_view::build_with(engine, move |store| {
            crate::store::boards::view::read_picker(
                &store,
                key.as_deref(),
                crate::sync::boards::MAX_WANTED,
            )
        })
        .await?
        .unwrap_or_else(crate::store::boards::view::PickerData::empty);
        Ok(agile_view::screen::picker(data, &shown, project.as_deref()))
    }

    /// The body of `prepare_planning` in `library.rs`.
    pub(super) async fn prepare_planning_now(
        this: Instance<Self>,
        query: PlanningQuery,
    ) -> Result<PlanningRead, String> {
        let (engine, (number, times, shown)) =
            this.with_mut(|s| (s.engine.clone(), s.agile.begin()));
        let made = agile_view::build_with(engine, {
            let (times, shown, query) = (times.clone(), shown.clone(), query.clone());
            move |store| agile_planning::prepare(&store, &query, &times, &shown, number)
        })
        .await?;
        let prepared = made.unwrap_or_else(|| {
            agile_planning::closed(&times, &shown, query.board, &query.filters, number)
        });
        Ok(this.with_mut(|s| s.agile.install_planning(prepared)))
    }

    /// The body of `prepare_sprint` in `library.rs`.
    pub(super) async fn prepare_sprint_now(
        this: Instance<Self>,
        query: SprintQuery,
    ) -> Result<SprintRead, String> {
        let (engine, (number, times, shown)) =
            this.with_mut(|s| (s.engine.clone(), s.agile.begin()));
        let made = agile_view::build_with(engine, {
            let (times, shown, query) = (times.clone(), shown.clone(), query.clone());
            move |store| agile_sprint::prepare(&store, &query, &times, &shown, number)
        })
        .await?;
        let prepared = made.unwrap_or_else(|| {
            agile_sprint::closed(&times, &shown, query.board, &query.filters, number)
        });
        Ok(this.with_mut(|s| s.agile.install_sprint(prepared)))
    }
}
