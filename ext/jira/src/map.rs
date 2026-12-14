//! The relation map (stories 10.1 and 10.3): how saved issues connect through parents, blockers and other
//! links, as epic lanes in blocker order that Rust lays out and TSX draws on a `Canvas`. See docs/map.md.
//!
//! - `graph` (the nodes, edges, scope and filters), `rank` (the rank strip) and `camera` (the view, the
//!   cards at each zoom, curves and hit tests) are pure; `graph` and `rank` were ported from ghit with
//!   their tests. `tree` (the three hierarchies), `lanes` (the epic lanes) and `layered` (columns of
//!   blocker depth, the order in each column and the critical path) are pure too.
//! - `build` reads one snapshot of the store and makes a [`build::Prepared`] map; `text` writes every
//!   word; `answers` gives the quick answers from memory; `wire` is what crosses to TSX.
//! - [`RelationMap`] is the class TSX holds (from `Session.relationMap()`). It keeps ONE prepared map.
//!   Every call names the prepared number; an old number is `stale` (or `null`), and TSX prepares again.
//!
//! Preparing reads SQLite and lays out the map, so it is `async` and runs in `blocking`. The other
//! members answer from memory in the same turn. The same data always gives the same layout.

mod answers;
pub mod build;
pub mod camera;
pub mod graph;
pub mod lanes;
pub mod layered;
pub mod rank;
mod shown;
mod text;
pub mod tree;
pub mod wire;

use std::sync::Weak;

use nsh_core::prelude::*;

use crate::sync::engine::Engine;
use crate::sync::problem as sync_problem;
use crate::views::load::Loaded;

use build::{Data, Prepared, assemble};
use wire::{
    FitRequest, FocusRequest, HitRequest, LabelsRequest, MapCamera, MapFocus, MapLabels, MapQuery,
    MapRead, MapStep, MapStepRequest, ZoomRequest,
};

/// Holds the one prepared map and answers from it.
#[derive(Default)]
pub struct Service {
    current: Option<Prepared>,
    next: u32,
}

impl Service {
    /// The number of a new prepare.
    pub fn start(&mut self) -> u32 {
        self.next = self.next.wrapping_add(1).max(1);
        self.next
    }

    /// Keeps a prepared map, unless a newer prepare started since. Gives what to tell TSX.
    pub fn install(&mut self, prepared: Prepared) -> MapRead {
        let read = prepared.read.clone();
        if prepared.id == self.next {
            self.current = Some(prepared);
        }
        read
    }

    /// The prepared map with this number, if it is the current one.
    pub fn current(&self, number: u32) -> Option<&Prepared> {
        self.current.as_ref().filter(|p| p.id == number)
    }

    /// The titles at a zoom.
    pub fn labels(&self, request: &LabelsRequest) -> MapLabels {
        match self.current(request.prepared) {
            Some(prepared) => answers::labels(prepared, request),
            None => MapLabels {
                stale: true,
                level: String::new(),
                texts: Vec::new(),
                scale: camera::UNIT,
                lane_header: 0.0,
                column_header: camera::COLUMN_HEADER,
            },
        }
    }

    /// The lane whose header is at a canvas point.
    pub fn lane_at(&self, request: &HitRequest) -> Option<String> {
        answers::lane_at(self.current(request.prepared)?, request)
    }

    /// The node at a canvas point.
    pub fn node_at(&self, request: &HitRequest) -> Option<String> {
        answers::node_at(self.current(request.prepared)?, request)
    }

    /// The edge at a canvas point.
    pub fn edge_at(&self, request: &HitRequest) -> Option<u32> {
        answers::edge_at(self.current(request.prepared)?, request)
    }

    /// The selection in words.
    pub fn focus(&self, request: &FocusRequest) -> MapFocus {
        match self.current(request.prepared) {
            Some(prepared) => answers::focus(prepared, request),
            None => MapFocus {
                stale: true,
                chain: Vec::new(),
                card: None,
                edge_words: None,
            },
        }
    }

    /// A step through the nodes or edges.
    pub fn step(&self, request: &MapStepRequest) -> MapStep {
        match self.current(request.prepared) {
            Some(prepared) => answers::step(prepared, request),
            None => MapStep {
                stale: true,
                select: None,
                edge: None,
                note: None,
            },
        }
    }

    /// A camera that shows the whole map (the default camera for an old number).
    pub fn fit(&self, request: &FitRequest) -> MapCamera {
        match self.current(request.prepared) {
            Some(prepared) => answers::fit(prepared, request),
            None => answers::wire_camera(camera::Camera::default()),
        }
    }
}

/// The relation map of one session. `Session.relationMap()` makes it; TSX keeps one per window.
#[class]
pub struct RelationMap {
    engine: Weak<Engine>,
    service: Service,
}

impl RelationMap {
    /// A map over the session's engine (none for a store that did not open).
    pub fn new(engine: Weak<Engine>) -> RelationMap {
        RelationMap {
            engine,
            service: Service::default(),
        }
    }
}

#[class]
impl RelationMap {
    /// Reads the saved issues and lays out the map off the engine thread: the scope, the filters, the
    /// hierarchy, the lanes, the node limit, the columns, the rank strip and every word. A store
    /// problem rejects with a sentence. With no open store the map is empty (`empty.kind` is
    /// `noIssues`).
    pub async fn prepare(this: Instance<Self>, query: MapQuery) -> Result<MapRead, String> {
        let (engine, number) = this.with_mut(|map| (map.engine.upgrade(), map.service.start()));
        let Some(engine) = engine else {
            let data = Data {
                loaded: Loaded::default(),
                links: Vec::new(),
            };
            let prepared = assemble(&data, &query, number);
            return Ok(this.with_mut(|map| map.service.install(prepared)));
        };
        let store = engine.store().clone();
        drop(engine);
        let built = blocking(move || build::build(&store, &query, number))
            .await
            .map_err(crate::library::stopped)?;
        match built {
            Ok(prepared) => Ok(this.with_mut(|map| map.service.install(prepared))),
            Err(error) => {
                let problem = sync_problem::store(&error);
                Err(format!("{}. {}", problem.title, problem.fix))
            }
        }
    }

    /// The title of every card cut to fit at a zoom (Rust decides the level of detail), and the size of
    /// the headers.
    pub fn labels(&self, request: LabelsRequest) -> MapLabels {
        self.service.labels(&request)
    }

    /// The ID of the lane whose header is at a canvas point, or `null`.
    pub fn lane_at(&self, request: HitRequest) -> Option<String> {
        self.service.lane_at(&request)
    }

    /// The issue ID of the card at a canvas point, or `null`.
    pub fn node_at(&self, request: HitRequest) -> Option<String> {
        self.service.node_at(&request)
    }

    /// The edge at a canvas point, as a place in `edges`, or `null`.
    pub fn edge_at(&self, request: HitRequest) -> Option<u32> {
        self.service.edge_at(&request)
    }

    /// The selected node's blocker chain (up and down) and card, and the chosen edge in words.
    pub fn focus(&self, request: FocusRequest) -> MapFocus {
        self.service.focus(&request)
    }

    /// The next or previous node, or edge of the selected node.
    pub fn step(&self, request: MapStepRequest) -> MapStep {
        self.service.step(&request)
    }

    /// A camera that shows the whole map in a canvas of this size, clear of the headers.
    pub fn fit(&self, request: FitRequest) -> MapCamera {
        self.service.fit(&request)
    }

    /// The camera after a zoom about a canvas point, kept in the limits.
    pub fn zoom(&self, request: ZoomRequest) -> MapCamera {
        answers::zoom(&request)
    }
}
