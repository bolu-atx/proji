//! The quick answers of the relation map (stories 10.1 and 10.3): the titles at a zoom, hit tests on
//! lane headers, cards and curves, the focus of the selection, steps, fit and zoom. They read the
//! prepared map in memory, never SQLite, so they are sync members that answer in the same turn as the
//! input that asked.

use std::collections::HashSet;

use super::build::Prepared;
use super::camera::{
    Bounds, COLUMN_HEADER, Camera, Detail, LANE_HEADER, card_title, on_card, on_curve,
};
use super::layered::CARD_W;
use super::text::card;
use super::wire::{
    FitRequest, FocusRequest, HitRequest, LabelsRequest, MapCamera, MapFocus, MapLabels, MapStep,
    MapStepKind, MapStepRequest, ZoomRequest,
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

/// The width of the lane headers of a map, in points.
fn lane_header(prepared: &Prepared) -> f64 {
    if prepared.read.banded {
        LANE_HEADER
    } else {
        0.0
    }
}

/// The title of every card at a zoom, cut to fit.
pub fn labels(prepared: &Prepared, request: &LabelsRequest) -> MapLabels {
    let camera = Camera::new(0.0, 0.0, request.zoom);
    let texts = prepared
        .read
        .nodes
        .iter()
        .map(|node| card_title(&node.key, &node.title, node.w, node.sub, &camera))
        .collect();
    MapLabels {
        stale: false,
        level: match camera.detail() {
            Detail::Title => "title",
            Detail::Key => "key",
            Detail::Dot => "dot",
        }
        .to_owned(),
        texts,
        scale: camera.scale(),
        lane_header: lane_header(prepared),
        column_header: COLUMN_HEADER,
    }
}

/// The ID of the lane whose header is at a canvas point: the sticky header at the left edge of an
/// open lane, or the whole row of a folded lane. The column headers at the top are in front.
pub fn lane_at(prepared: &Prepared, request: &HitRequest) -> Option<String> {
    if !prepared.read.banded || request.y < COLUMN_HEADER {
        return None;
    }
    let camera = camera_of(&request.camera);
    let y = |world: f64| camera.point(0.0, world, request.width, request.height).1;
    prepared
        .read
        .lanes
        .iter()
        .find(|lane| {
            let (top, bottom) = (y(lane.top), y(lane.top + lane.height));
            (top..bottom).contains(&request.y) && (!lane.open || request.x < LANE_HEADER)
        })
        .map(|lane| lane.id.clone())
}

/// The selected node and its blocker chain, upstream and downstream.
fn chain(prepared: &Prepared, selected: Option<&str>) -> HashSet<usize> {
    let Some(at) = selected.and_then(|id| prepared.index_of(id)) else {
        return HashSet::new();
    };
    let mut set = prepared.graph.blockers_of(at);
    set.extend(prepared.graph.blocked_of(at));
    set.insert(at);
    set
}

/// True if a canvas point is under a header, which is drawn in front of the cards.
fn under_header(prepared: &Prepared, request: &HitRequest) -> bool {
    request.y < COLUMN_HEADER || request.x < lane_header(prepared)
}

/// The issue ID of the card at a canvas point. The ones drawn last (in front) are found first.
pub fn node_at(prepared: &Prepared, request: &HitRequest) -> Option<String> {
    if under_header(prepared, request) {
        return None;
    }
    let camera = camera_of(&request.camera);
    let scale = camera.scale();
    let nodes = &prepared.read.nodes;
    let in_front = chain(prepared, request.selected.as_deref());
    let hit = |n: usize| {
        let node = &nodes[n];
        let (cx, cy) = camera.point(node.x, node.y, request.width, request.height);
        !node.head && on_card(request.x, request.y, cx, cy, node.w * scale, node.h * scale)
    };
    let selected = request
        .selected
        .as_deref()
        .and_then(|id| prepared.index_of(id));
    let mut order = selected
        .into_iter()
        .chain(
            (0..nodes.len())
                .rev()
                .filter(|n| in_front.contains(n) && Some(*n) != selected),
        )
        .chain((0..nodes.len()).rev().filter(|n| !in_front.contains(n)));
    order.find(|&n| hit(n)).map(|n| prepared.ids[n].clone())
}

/// The edge at a canvas point, as a place in `edges`. A card there wins: ask `node_at` first. Parent
/// and other links count only when they are drawn: on the selected node.
pub fn edge_at(prepared: &Prepared, request: &HitRequest) -> Option<u32> {
    if under_header(prepared, request) {
        return None;
    }
    let camera = camera_of(&request.camera);
    let selected = request
        .selected
        .as_deref()
        .and_then(|id| prepared.index_of(id))
        .and_then(|n| u32::try_from(n).ok());
    prepared
        .read
        .edges
        .iter()
        .position(|edge| {
            let drawn = edge.look == super::wire::EdgeLook::Blocks
                || selected.is_some_and(|s| edge.from == s || edge.to == s);
            drawn
                && on_curve(
                    (request.x, request.y),
                    &edge.path,
                    &camera,
                    request.width,
                    request.height,
                )
        })
        .and_then(|at| u32::try_from(at).ok())
}

/// The blocker chain and the card of the selection, and the words of the chosen edge.
pub fn focus(prepared: &Prepared, request: &FocusRequest) -> MapFocus {
    let at = request
        .selected
        .as_deref()
        .and_then(|id| prepared.index_of(id));
    let mut chain: Vec<u32> = chain(prepared, request.selected.as_deref())
        .into_iter()
        .filter_map(|m| u32::try_from(m).ok())
        .collect();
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

/// What the map covers in world units: the cards and the lanes.
fn bounds(prepared: &Prepared) -> Option<Bounds> {
    let read = &prepared.read;
    let mut b: Option<Bounds> = None;
    let mut add = |x0: f64, y0: f64, x1: f64, y1: f64| {
        b = Some(match b {
            None => Bounds { x0, y0, x1, y1 },
            Some(o) => Bounds {
                x0: o.x0.min(x0),
                y0: o.y0.min(y0),
                x1: o.x1.max(x1),
                y1: o.y1.max(y1),
            },
        });
    };
    for node in read.nodes.iter().filter(|n| !n.head && n.w > 0.0) {
        add(
            node.x - node.w / 2.0,
            node.y - node.h / 2.0,
            node.x + node.w / 2.0,
            node.y + node.h / 2.0,
        );
    }
    for lane in &read.lanes {
        add(0.0, lane.top, CARD_W, lane.top + lane.height);
    }
    b
}

/// A camera that shows the whole map, clear of the headers.
pub fn fit(prepared: &Prepared, request: &FitRequest) -> MapCamera {
    wire_camera(Camera::fit(
        bounds(prepared),
        request.width,
        request.height,
        lane_header(prepared),
        COLUMN_HEADER,
    ))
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
