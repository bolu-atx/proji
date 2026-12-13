//! The relation map (stories 10.1 and 10.2): how saved issues connect through parents, blockers and other links,
//! as a graph that Rust lays out and TSX draws on a `Canvas`. See docs/map.md.
//!
//! - `graph` (the nodes, edges, scope and filters), `physics` (the force layout), `rank` (the rank
//!   strip) and `camera` (the view, labels and hit tests) are pure, and were ported from ghit with their
//!   tests. `tuning` holds the values of the layout that a person can tune (story 10.2).
//! - `build` reads one snapshot of the store and makes a [`build::Prepared`] map; `text` writes every
//!   word; `answers` gives the quick answers from memory; `wire` is what crosses to TSX.
//! - [`RelationMap`] is the class TSX holds (from `Session.relationMap()`). It keeps ONE prepared map,
//!   the last layout (so nodes that stay keep their places) and the pins of this session. Every call
//!   names the prepared number; an old number is `stale` (or `null`), and TSX prepares again.
//!
//! Preparing reads SQLite and settles the layout, so it is `async` and runs in `blocking`. The other
//! members answer from memory in the same turn.

mod answers;
pub mod build;
pub mod camera;
pub mod graph;
pub mod physics;
pub mod rank;
mod text;
pub mod tuning;
pub mod wire;

use std::collections::{HashMap, HashSet};
use std::sync::Weak;

use nsh_core::prelude::*;

use crate::sync::engine::Engine;
use crate::sync::problem as sync_problem;
use crate::views::load::Loaded;

use build::{Data, Prepared, assemble};
use physics::{Layout, MAX_STEPS, Physics, SEED};
use wire::{
    FitRequest, FocusRequest, HitRequest, LabelsRequest, MapCamera, MapFocus, MapLabels, MapQuery,
    MapRead, MapStep, MapStepRequest, MapTuning, PinRequest, TuneRequest, UnpinRequest,
    ZoomRequest,
};

/// Holds the one prepared map, the last layout, the pins and the tuned values, and answers from them.
pub struct Service {
    current: Option<Prepared>,
    next: u32,
    layout: Layout,
    pins: HashMap<u64, (f64, f64)>,
    physics: Physics,
    /// The values changed since the last installed prepare: the next one settles every free node.
    retune: bool,
    /// The number of the newest settle after an unpin. An older one that ends later is stale.
    resettles: u32,
}

impl Default for Service {
    fn default() -> Self {
        Service {
            current: None,
            next: 0,
            layout: Layout::new(SEED, Physics::default()),
            pins: HashMap::new(),
            physics: Physics::default(),
            retune: false,
            resettles: 0,
        }
    }
}

impl Service {
    /// What a new prepare needs: its number, the last layout (with the tuned values) and the pins.
    /// After a change of the values, the layout settles every node that is not pinned.
    pub fn start(&mut self) -> (u32, Layout, HashMap<u64, (f64, f64)>) {
        self.next = self.next.wrapping_add(1).max(1);
        let mut layout = self.layout.clone();
        layout.physics = self.physics.clone();
        layout.settle_all = self.retune;
        (self.next, layout, self.pins.clone())
    }

    /// The layout dialog for the values now.
    pub fn tuning(&self) -> MapTuning {
        tuning::tuning(&self.physics)
    }

    /// Takes the saved values (`null`, bad or out of range values give defaults) for the next
    /// prepare.
    pub fn load_tuning(&mut self, saved: Option<&str>) -> MapTuning {
        self.set_physics(tuning::from_saved(saved));
        self.tuning()
    }

    /// Steps one value, or resets them all, and gives the dialog. A change makes the next prepare
    /// settle every free node with the new values, and a prepare that is running counts as old: TSX
    /// prepares again.
    pub fn tune(&mut self, request: &TuneRequest) -> MapTuning {
        let mut physics = self.physics.clone();
        match request.param {
            Some(param) => {
                tuning::nudge(&mut physics, param, request.steps);
            }
            None => physics = Physics::default(),
        }
        self.set_physics(physics);
        self.tuning()
    }

    fn set_physics(&mut self, physics: Physics) {
        if physics == self.physics {
            return;
        }
        self.physics = physics;
        self.layout.physics = self.physics.clone();
        self.retune = true;
        // A prepare that started before the change settles with the old values: it is not kept.
        self.next = self.next.wrapping_add(1).max(1);
    }

    /// Keeps a prepared map, unless a newer prepare started since. Gives what to tell TSX. A pin or
    /// an unpin made while it was prepared applies to it.
    pub fn install(&mut self, mut prepared: Prepared) -> MapRead {
        if prepared.id == self.next {
            prepared.layout.physics = self.physics.clone();
            prepared.layout.settle_all = false;
            self.retune = false;
            self.apply_pins(&mut prepared);
            self.layout = prepared.layout.clone();
            let read = prepared.read.clone();
            self.current = Some(prepared);
            return read;
        }
        prepared.read
    }

    /// Puts the pins of this session on a map: a pinned node goes to its place and is pinned, and a
    /// node whose pin was taken off is free. Then the read gives the new places.
    fn apply_pins(&self, prepared: &mut Prepared) {
        let ids: Vec<u64> = prepared.layout.bodies().iter().map(|b| b.id).collect();
        for (at, id) in ids.iter().enumerate() {
            match self.pins.get(id) {
                Some(&(x, y)) => {
                    prepared.layout.set_position(at, x, y);
                    prepared.layout.pin(at);
                }
                None => prepared.layout.unpin(at),
            }
        }
        text::refresh_positions(prepared);
    }

    /// The prepared map with this number, if it is the current one.
    pub fn current(&self, number: u32) -> Option<&Prepared> {
        self.current.as_ref().filter(|p| p.id == number)
    }

    /// The labels at a zoom.
    pub fn labels(&self, request: &LabelsRequest) -> MapLabels {
        match self.current(request.prepared) {
            Some(prepared) => answers::labels(prepared, request),
            None => MapLabels {
                stale: true,
                level: String::new(),
                texts: Vec::new(),
                widths: Vec::new(),
                height: camera::BOX_H,
                scale: camera::UNIT,
            },
        }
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

    /// Pins a dropped node. Gives the new read, or `None` for an old number or an unknown node.
    pub fn pin(&mut self, request: &PinRequest) -> Option<MapRead> {
        let number = request.at.prepared;
        let prepared = self.current.as_mut().filter(|p| p.id == number)?;
        answers::pin(prepared, &mut self.pins, request)?;
        self.layout = prepared.layout.clone();
        Some(prepared.read.clone())
    }

    /// Takes the pin off a node, and gives a copy of the map to settle again and the node's body ID,
    /// or `None`.
    pub fn unpin(&mut self, request: &UnpinRequest) -> Option<(Prepared, u64)> {
        let prepared = self.current.as_mut().filter(|p| p.id == request.prepared)?;
        let at = prepared.index_of(&request.id)?;
        let body = prepared.layout.bodies()[at].id;
        self.pins.remove(&body);
        prepared.layout.unpin(at);
        self.resettles = self.resettles.wrapping_add(1);
        let mut copy = prepared.clone();
        copy.resettle = self.resettles;
        Some((copy, body))
    }

    /// Keeps a map that settled again after an unpin, if it is still the current one and no newer
    /// unpin started meanwhile (its result would be undone). Pins made meanwhile stay, and so do
    /// values tuned meanwhile.
    pub fn resettled(&mut self, mut prepared: Prepared) -> Option<MapRead> {
        if self.current.as_ref().map(|p| p.id) != Some(prepared.id)
            || prepared.resettle != self.resettles
        {
            return None;
        }
        prepared.layout.physics = self.physics.clone();
        self.apply_pins(&mut prepared);
        let read = prepared.read.clone();
        self.layout = prepared.layout.clone();
        self.current = Some(prepared);
        Some(read)
    }
}

/// Settles a map again after the pin of body `free` came off: only that node moves, so one unpin
/// does not move the whole map. It blocks: call it in `blocking`.
pub fn resettle(mut prepared: Prepared, free: u64) -> Prepared {
    let hold: HashSet<u64> = prepared
        .layout
        .bodies()
        .iter()
        .map(|b| b.id)
        .filter(|&id| id != free)
        .collect();
    prepared.layout.settle(&hold, MAX_STEPS);
    prepared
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
    /// node limit, positions that settled, the rank strip and every word. A store problem rejects with
    /// a sentence. With no open store the map is empty (`empty.kind` is `noIssues`).
    pub async fn prepare(this: Instance<Self>, query: MapQuery) -> Result<MapRead, String> {
        let (engine, (number, layout, pins)) =
            this.with_mut(|map| (map.engine.upgrade(), map.service.start()));
        let Some(engine) = engine else {
            let data = Data {
                loaded: Loaded::default(),
                links: Vec::new(),
            };
            let prepared = assemble(&data, &query, layout, &pins, number);
            return Ok(this.with_mut(|map| map.service.install(prepared)));
        };
        let store = engine.store().clone();
        drop(engine);
        let built = blocking(move || build::build(&store, &query, layout, &pins, number))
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

    /// The label and box width of every node at a zoom (Rust decides the level of detail).
    pub fn labels(&self, request: LabelsRequest) -> MapLabels {
        self.service.labels(&request)
    }

    /// The issue ID of the node at a canvas point, or `null`.
    pub fn node_at(&self, request: HitRequest) -> Option<String> {
        self.service.node_at(&request)
    }

    /// The edge at a canvas point, as a place in `edges`, or `null`.
    pub fn edge_at(&self, request: HitRequest) -> Option<u32> {
        self.service.edge_at(&request)
    }

    /// The selected node's chain of blockers and card, and the chosen edge in words.
    pub fn focus(&self, request: FocusRequest) -> MapFocus {
        self.service.focus(&request)
    }

    /// The next or previous node, or edge of the selected node.
    pub fn step(&self, request: MapStepRequest) -> MapStep {
        self.service.step(&request)
    }

    /// A camera that shows the whole map in a canvas of this size.
    pub fn fit(&self, request: FitRequest) -> MapCamera {
        self.service.fit(&request)
    }

    /// The camera after a zoom about a canvas point, kept in the limits.
    pub fn zoom(&self, request: ZoomRequest) -> MapCamera {
        answers::zoom(&request)
    }

    /// Moves a node to where it was dropped and pins it there for this session. Nothing else moves.
    /// Gives the new read, or `null` for an old prepared number.
    pub fn pin(&mut self, request: PinRequest) -> Option<MapRead> {
        self.service.pin(&request)
    }

    /// Takes the pin off a node, and settles the layout again off the engine thread. Gives the new
    /// read, or `null` when the map changed meanwhile.
    pub async fn unpin(
        this: Instance<Self>,
        request: UnpinRequest,
    ) -> Result<Option<MapRead>, String> {
        let Some((copy, free)) = this.with_mut(|map| map.service.unpin(&request)) else {
            return Ok(None);
        };
        let settled = blocking(move || resettle(copy, free))
            .await
            .map_err(crate::library::stopped)?;
        Ok(this.with_mut(|map| map.service.resettled(settled)))
    }

    /// The layout dialog (story 10.2): every value with its range, and the text to save.
    pub fn layout_settings(&self) -> MapTuning {
        self.service.tuning()
    }

    /// Takes the values saved in `map.layout` for the maps to come. Missing, bad or out of range
    /// values give their defaults. Gives the dialog.
    pub fn load_layout(&mut self, saved: Option<String>) -> MapTuning {
        self.service.load_tuning(saved.as_deref())
    }

    /// Steps one value of the layout (or resets them all, with `param` `null`). Gives the dialog.
    /// After a change, TSX prepares again: that prepare settles every node that is not pinned with
    /// the new values, and a prepare that was running is not kept.
    pub fn tune(&mut self, request: TuneRequest) -> MapTuning {
        self.service.tune(&request)
    }
}
