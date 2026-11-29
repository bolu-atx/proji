//! Reading the saved data: the bodies of the Session methods that show saved issues.
//! A `#[class]` can have only one `impl` block, so the methods themselves, with their docs, are in `library.rs`.

use nsh_core::prelude::*;

use super::{IssuesRead, Session, stopped};
use crate::detail_view::{self, DetailsRead, DetailsRefresh, RefreshOutcome};
use crate::finder::{self, FindQuery, FindRead};
use crate::relations::{self, RelationsRead};
use crate::store::read;
use crate::sync::clock::{self, Shown};
use crate::sync::engine::details::Mode;
use crate::sync::problem as sync_problem;
use crate::timeline_view::{self, TimelineQuery, TimelineRead};
use crate::views::choices::{ChoiceList, ChoicesQuery};
use crate::views::{self, ViewQuery, ViewRead};

impl Session {
    /// The body of `read_issues` in `library.rs`.
    pub(super) async fn read_issues_now(this: Instance<Self>) -> Result<IssuesRead, String> {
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

    /// The body of `read_view` in `library.rs`.
    pub(super) async fn read_view_now(
        this: Instance<Self>,
        query: ViewQuery,
    ) -> Result<ViewRead, String> {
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

    /// The body of `read_details` in `library.rs`.
    pub(super) async fn read_details_now(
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

    /// The body of `read_relations` in `library.rs`.
    pub(super) async fn read_relations_now(
        this: Instance<Self>,
        issue_id: String,
    ) -> Result<RelationsRead, String> {
        let engine = this.with(|s| s.engine.clone());
        let Some(engine) = engine else {
            return Ok(RelationsRead {
                issue_id,
                relations: None,
                text: Some(relations::closed_text()),
            });
        };
        let store = engine.store().clone();
        let wanted = issue_id.clone();
        let result = blocking(move || {
            let shown = Shown {
                now: std::time::SystemTime::now(),
                mono: std::time::Duration::ZERO,
                zone: clock::local_zone(),
            };
            relations::view(&store, &wanted, &shown)
        })
        .await
        .map_err(stopped)?;
        match result {
            Ok(view) => Ok(RelationsRead {
                issue_id,
                relations: Some(view),
                text: None,
            }),
            Err(error) => {
                let problem = sync_problem::store(&error);
                Err(format!("{}. {}", problem.title, problem.fix))
            }
        }
    }

    /// The body of `refresh_details` in `library.rs`.
    pub(super) async fn refresh_details_now(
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

    /// The body of `find` in `library.rs`.
    pub(super) async fn find_now(
        this: Instance<Self>,
        query: FindQuery,
    ) -> Result<FindRead, String> {
        let (engine, problem) = this.with(|s| (s.engine.clone(), s.problem.clone()));
        let Some(engine) = engine else {
            let problem = problem.unwrap_or_else(|| {
                sync_problem::store(&crate::store::StoreError::Io {
                    what: "closed".to_owned(),
                })
            });
            return Err(format!("{}. {}", problem.title, problem.fix));
        };
        let store = engine.store().clone();
        let result = blocking(move || finder::read(engine.find_service(), &store, &query.text))
            .await
            .map_err(stopped)?;
        result.map_err(|error| {
            let problem = sync_problem::store(&error);
            format!("{}. {}", problem.title, problem.fix)
        })
    }

    /// The body of `read_choices` in `library.rs`.
    pub(super) async fn read_choices_now(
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

    /// The body of `prepare_timeline` in `library.rs`.
    pub(super) async fn prepare_timeline_now(
        this: Instance<Self>,
        query: TimelineQuery,
    ) -> Result<TimelineRead, String> {
        let (engine, number, now) =
            this.with_mut(|s| (s.engine.clone(), s.timeline.next_id(), s.timeline.now()));
        let Some(engine) = engine else {
            let none = timeline_view::assemble(
                &timeline_view::Data {
                    loaded: views::load::Loaded::default(),
                    links: Vec::new(),
                    targets: Vec::new(),
                },
                &query,
                now,
                number,
            );
            return Ok(this.with_mut(|s| s.timeline.install(none)));
        };
        let days = engine.closed_days();
        let store = engine.store().clone();
        let built = blocking(move || timeline_view::build(&store, &query, now, number))
            .await
            .map_err(stopped)?;
        match built {
            Ok(mut prepared) => {
                prepared.read.notice = crate::timeline::closed_notice(days);
                Ok(this.with_mut(|s| s.timeline.install(prepared)))
            }
            Err(error) => {
                let problem = sync_problem::store(&error);
                Err(format!("{}. {}", problem.title, problem.fix))
            }
        }
    }
}
