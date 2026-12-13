//! The quick answers of the relation map (story 10.1): labels at a zoom, hit tests, the focus of the
//! selection, steps, fit and zoom, and pins. They read the prepared map in memory, never SQLite, so they
//! are sync members that answer in the same turn as the input that asked.

use std::collections::{HashMap, HashSet};

use super::build::Prepared;
use super::camera::{BOX_H, Camera, Detail, box_width, label, on_edge, on_node};
use super::text::{card, refresh_positions};
use super::wire::{
    FitRequest, FocusRequest, HitRequest, LabelsRequest, MapCamera, MapFocus, MapLabels, MapStep,
    MapStepKind, MapStepRequest, PinRequest, ZoomRequest,
};

/// A camera from the wire.
pub fn camera_of(camera: &MapCamera) -> Camera {
    Camera::new(camera.x, camera.y, camera.zoom)
}

/// A camera for the wire.
pub fn wire_camera(camera: Camera) -> MapCamera {
    MapCamera {
        x: camera.x,
        y: camera.y,
        zoom: camera.zoom,
    }
}

/// The label and box of every node at a zoom.
pub fn labels(prepared: &Prepared, request: &LabelsRequest) -> MapLabels {
    let camera = Camera::new(0.0, 0.0, request.zoom);
    let detail = camera.detail();
    let texts: Vec<String> = prepared
        .keys
        .iter()
        .zip(&prepared.titles)
        .map(|(key, title)| label(key, title, detail))
        .collect();
    let widths = texts.iter().map(|t| box_width(t)).collect();
    MapLabels {
        stale: false,
        level: match detail {
            Detail::Title(n) => format!("title{n}"),
            Detail::Key => "key".to_owned(),
            Detail::Dot => "dot".to_owned(),
        },
        texts,
        widths,
        height: BOX_H,
        scale: camera.scale(),
    }
}

/// The nodes drawn in front: the selected one and its chain of blockers.
fn front(prepared: &Prepared, selected: Option<&str>) -> HashSet<usize> {
    let Some(at) = selected.and_then(|id| prepared.index_of(id)) else {
        return HashSet::new();
    };
    let mut set = prepared.graph.blockers_of(at);
    set.insert(at);
    set
}

/// The issue ID of the node at a canvas point. The ones drawn last (in front) are found first.
pub fn node_at(prepared: &Prepared, request: &HitRequest) -> Option<String> {
    let camera = camera_of(&request.camera);
    let detail = camera.detail();
    let in_front = front(prepared, request.selected.as_deref());
    let bodies = prepared.layout.bodies();
    let hit = |n: usize| {
        let body = &bodies[n];
        let (cx, cy) = camera.point(body.x, body.y, request.width, request.height);
        let width = box_width(&label(&prepared.keys[n], &prepared.titles[n], detail));
        on_node(request.x, request.y, cx, cy, width)
    };
    let selected = request
        .selected
        .as_deref()
        .and_then(|id| prepared.index_of(id));
    let mut order = selected
        .into_iter()
        .chain(
            (0..bodies.len())
                .rev()
                .filter(|n| in_front.contains(n) && Some(*n) != selected),
        )
        .chain((0..bodies.len()).rev().filter(|n| !in_front.contains(n)));
    order.find(|&n| hit(n)).map(|n| prepared.ids[n].clone())
}

/// The edge at a canvas point, as a place in `edges`. A node there wins: ask `node_at` first.
pub fn edge_at(prepared: &Prepared, request: &HitRequest) -> Option<u32> {
    let camera = camera_of(&request.camera);
    let bodies = prepared.layout.bodies();
    let point = |n: usize| camera.point(bodies[n].x, bodies[n].y, request.width, request.height);
    prepared
        .graph
        .edges
        .iter()
        .position(|edge| on_edge((request.x, request.y), point(edge.a), point(edge.b)))
        .and_then(|at| u32::try_from(at).ok())
}

/// The chain of blockers and the card of the selection, and the words of the chosen edge.
pub fn focus(prepared: &Prepared, request: &FocusRequest) -> MapFocus {
    let at = request
        .selected
        .as_deref()
        .and_then(|id| prepared.index_of(id));
    let mut chain: Vec<u32> = at
        .map(|n| {
            prepared
                .graph
                .blockers_of(n)
                .into_iter()
                .filter_map(|m| u32::try_from(m).ok())
                .collect()
        })
        .unwrap_or_default();
    chain.sort_unstable();
    MapFocus {
        stale: false,
        chain,
        card: at.map(|n| card(prepared, n)),
        edge_words: request
            .edge
            .and_then(|e| usize::try_from(e).ok())
            .filter(|&e| e < prepared.graph.edges.len())
            .map(|e| prepared.graph.relation(e, |m| prepared.keys[m].clone())),
    }
}

/// A step to the next or previous node (by key, wrapping), or edge of the selected node.
pub fn step(prepared: &Prepared, request: &MapStepRequest) -> MapStep {
    let count = prepared.ids.len();
    let at = request
        .selected
        .as_deref()
        .and_then(|id| prepared.index_of(id));
    let none = |note: Option<String>| MapStep {
        stale: false,
        select: request.selected.clone(),
        edge: request.edge,
        note,
    };
    if count == 0 {
        return none(None);
    }
    match request.kind {
        MapStepKind::Next | MapStepKind::Previous => {
            let next = match (at, request.kind) {
                (None, MapStepKind::Previous) => count - 1,
                (None, _) => 0,
                (Some(n), MapStepKind::Next) => (n + 1) % count,
                (Some(n), _) => (n + count - 1) % count,
            };
            MapStep {
                stale: false,
                select: Some(prepared.ids[next].clone()),
                edge: None,
                note: None,
            }
        }
        MapStepKind::NextEdge | MapStepKind::PreviousEdge => {
            let Some(n) = at else {
                return none(Some("Select an issue on the map first.".to_owned()));
            };
            let edges = prepared.graph.edges_of(n);
            if edges.is_empty() {
                return none(Some(format!(
                    "{} has no links on the map.",
                    prepared.keys[n]
                )));
            }
            let now = request
                .edge
                .and_then(|e| edges.iter().position(|&x| u32::try_from(x).ok() == Some(e)));
            let forward = request.kind == MapStepKind::NextEdge;
            let pick = match now {
                None if forward => 0,
                None => edges.len() - 1,
                Some(i) if forward => (i + 1) % edges.len(),
                Some(i) => (i + edges.len() - 1) % edges.len(),
            };
            MapStep {
                stale: false,
                select: request.selected.clone(),
                edge: u32::try_from(edges[pick]).ok(),
                note: None,
            }
        }
    }
}

/// A camera that shows the whole map.
pub fn fit(prepared: &Prepared, request: &FitRequest) -> MapCamera {
    let points: Vec<(f64, f64)> = prepared
        .layout
        .bodies()
        .iter()
        .map(|b| (b.x, b.y))
        .collect();
    wire_camera(Camera::fit(&points, request.width, request.height))
}

/// A zoom about a canvas point, kept in the zoom limits.
pub fn zoom(request: &ZoomRequest) -> MapCamera {
    wire_camera(camera_of(&request.camera).zoom_at(
        request.factor,
        request.x,
        request.y,
        request.width,
        request.height,
    ))
}

/// Moves a node to a canvas point and pins it there for the session. `None` if it is not on the map.
pub fn pin(
    prepared: &mut Prepared,
    pins: &mut HashMap<u64, (f64, f64)>,
    request: &PinRequest,
) -> Option<()> {
    let at = prepared.index_of(&request.id)?;
    let camera = camera_of(&request.at.camera);
    let (x, y) = camera.world(
        request.at.x,
        request.at.y,
        request.at.width,
        request.at.height,
    );
    if !(x.is_finite() && y.is_finite()) {
        return None;
    }
    prepared.layout.set_position(at, x, y);
    prepared.layout.pin(at);
    let body = prepared.layout.bodies()[at].id;
    pins.insert(body, (x, y));
    refresh_positions(prepared);
    Some(())
}
