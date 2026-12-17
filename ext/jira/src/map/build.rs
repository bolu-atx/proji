//! Reads the saved issues and builds one relation map (story 10.1): the graph, the node limit, the
//! settled layout, the rank strip and every word. It blocks: the caller runs it in `blocking`.
//!
//! **Data.** One read transaction gives the issues (normal and context issues), every saved link and
//! the revision. Edges come from saved data only: the parent (`parent_id`, unless Jira said the parent
//! is not available), blocker links (`blockers::is_blocker_type`, the source blocks the target) and every
//! other link type (no direction). Both ends must be saved issues. The state of a node is the list's:
//! done by Jira's status category, blocked by the list's blocked marker (`views::blocks`).
//!
//! **The limit.** At most `MAX_NODES` nodes. Past it, the nodes nearest to the centre stay: the fewest
//! hops from the selected issue (or, with none on the map, from the node with the most edges), then by
//! key. The rest are counted in `more_text`.
//!
//! **Positions.** A node that was on the last map keeps its place, and a pinned node stays where it was
//! dropped: both are held while the new nodes settle. A map with no new node runs no step.

use std::collections::{HashMap, HashSet};

use crate::blockers::is_blocker_type;
use crate::store::{Store, StoreError};
use crate::timeline_view::epics_of;
use crate::views::blocks::Flags;
use crate::views::choices;
use crate::views::epic::{self, EpicIndex};
use crate::views::filter::{self, Facts, Filters, MAP_KINDS};
use crate::views::load::{self, Loaded};

use super::graph::{
    LinkKind, MapFilter, MapGraph, MapItem, MapLink, MapScope, NodeState, build_map, hops_from,
    keep_nodes,
};
use super::physics::{Layout, MAX_STEPS, body_id};
use super::rank::rank;
use super::text;
use super::wire::{MapEmpty, MapEmptyKind, MapQuery, MapRead};

/// The most nodes one map shows.
pub const MAX_NODES: usize = 300;

/// One saved link, as the map needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedLink {
    /// The link type name, such as `Blocks`.
    pub type_name: String,
    /// The words from the source's side, such as `relates to`.
    pub outward: String,
    /// The issue the link starts at.
    pub source: String,
    /// The issue it points to.
    pub target: String,
}

/// Everything one read gives.
pub struct Data {
    /// The issues, projects, markers and revision.
    pub loaded: Loaded,
    /// Every saved link.
    pub links: Vec<SavedLink>,
}

/// What the card says about one node, besides its key and title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardFacts {
    /// `In Progress`.
    pub status: String,
    /// `APP-100 Faster sync`, `No epic` or `Epic not known`.
    pub epic: String,
    /// `Bo`, or `Unassigned`.
    pub assignee: String,
    /// The pull request marker (story 6.11).
    pub pulls: Option<crate::pull_mark::PullMark>,
}

/// A built map: plain data, made on a worker thread and read from memory afterwards.
#[derive(Debug, Clone)]
pub struct Prepared {
    /// The number every call names.
    pub id: u32,
    /// The graph.
    pub graph: MapGraph,
    /// The issue ID of each node.
    pub ids: Vec<String>,
    /// The key of each node.
    pub keys: Vec<String>,
    /// The title of each node.
    pub titles: Vec<String>,
    /// The card facts of each node.
    pub facts: Vec<CardFacts>,
    /// The layout, with one body per node in node order.
    pub layout: Layout,
    /// What `prepare` answers.
    pub read: MapRead,
    /// The number of the settle after an unpin that this copy is for (0 for a prepare).
    pub resettle: u32,
}

impl Prepared {
    /// The node of an issue ID.
    pub fn index_of(&self, id: &str) -> Option<usize> {
        self.ids.iter().position(|other| other == id)
    }
}

/// Reads the issues and every link in one read transaction.
pub fn read(store: &Store) -> Result<Data, StoreError> {
    let (raw, links) = store.read(|tx| {
        let raw = load::read_in(tx)?;
        let links = tx
            .prepare_cached(
                "SELECT type_name, outward, source_id, target_id FROM links ORDER BY id",
            )?
            .query_map([], |row| {
                Ok(SavedLink {
                    type_name: row.get(0)?,
                    outward: row.get(1)?,
                    source: row.get(2)?,
                    target: row.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok((raw, links))
    })?;
    let mut loaded = load::finish(raw);
    if let Some(overlay) = store.overlay() {
        overlay.apply_loaded(&mut loaded);
    }
    Ok(Data { loaded, links })
}

/// The order of keys: by project prefix, then by number (`APP-9` before `APP-10`).
fn key_order(key: &str) -> (String, u64, String) {
    match key.rsplit_once('-') {
        Some((prefix, number)) => match number.parse::<u64>() {
            Ok(n) => (prefix.to_owned(), n, String::new()),
            Err(_) => (prefix.to_owned(), u64::MAX, number.to_owned()),
        },
        None => (key.to_owned(), u64::MAX, String::new()),
    }
}

/// The map's project: the selected issue's, else the asked one if it is saved, else the first saved
/// project that has issues of its own (context issues do not count).
fn project_of(loaded: &Loaded, query: &MapQuery, center: Option<usize>) -> Option<String> {
    if let Some(at) = center
        && let Some(project) = &loaded.nodes[at].project_id
    {
        return Some(project.clone());
    }
    let saved = |id: &str| loaded.projects.iter().any(|p| p.id == id);
    if let Some(project) = query.project.as_deref().filter(|id| saved(id)) {
        return Some(project.to_owned());
    }
    loaded
        .projects
        .iter()
        .find(|p| {
            loaded
                .nodes
                .iter()
                .any(|n| !n.is_context && n.project_id.as_deref() == Some(p.id.as_str()))
        })
        .map(|p| p.id.clone())
}

/// The state of a saved issue: the list's rules.
fn state_of(loaded: &Loaded, at: usize) -> NodeState {
    let node = &loaded.nodes[at];
    let block = loaded.block(at);
    match node.status_category.as_deref() {
        Some("done") => NodeState::Done,
        _ if block.blocked.is_some() => NodeState::Blocked,
        Some("new" | "indeterminate") if block.unknown.is_none() => NodeState::Ready,
        _ => NodeState::Other,
    }
}

/// Reads and builds. It blocks: call it in `blocking`.
pub fn build(
    store: &Store,
    query: &MapQuery,
    layout: Layout,
    pins: &HashMap<u64, (f64, f64)>,
    id: u32,
) -> Result<Prepared, StoreError> {
    Ok(assemble(&read(store)?, query, layout, pins, id))
}

/// Builds the map from read data. `layout` is the last map's layout (its positions stay) and `pins`
/// the pinned nodes of this session.
pub fn assemble(
    data: &Data,
    query: &MapQuery,
    mut layout: Layout,
    pins: &HashMap<u64, (f64, f64)>,
    id: u32,
) -> Prepared {
    let loaded = &data.loaded;
    // Items in key order: nodes, the node list and the steps follow it.
    let mut order: Vec<usize> = (0..loaded.nodes.len()).collect();
    order.sort_by_cached_key(|&at| key_order(&loaded.nodes[at].key));
    let place: HashMap<&str, usize> = order
        .iter()
        .enumerate()
        .map(|(item, &at)| (loaded.nodes[at].id.as_str(), item))
        .collect();
    let center = query
        .center
        .as_deref()
        .and_then(|id| place.get(id).copied());
    let project = project_of(loaded, query, center.map(|item| order[item]));
    let in_project: Vec<bool> = loaded
        .nodes
        .iter()
        .map(|n| !n.is_context && n.project_id.is_some() && n.project_id == project)
        .collect();
    let epics: EpicIndex = epic::index(loaded, &in_project);
    let filters: Filters = query.filters.only(&MAP_KINDS);
    let kept = |at: usize| {
        let node = &loaded.nodes[at];
        filter::matches(
            &filters,
            &Facts {
                status: String::new(),
                assignee: None,
                labels: &node.labels,
                versions: None,
                blocks: Flags::default(),
                epics: epics_of(&epics, loaded, at),
                done: None,
                level: None,
            },
        )
    };
    let items: Vec<MapItem> = order
        .iter()
        .map(|&at| {
            let node = &loaded.nodes[at];
            MapItem {
                id: node.id.clone(),
                key: node.key.clone(),
                title: node.summary.clone(),
                state: state_of(loaded, at),
                kept: kept(at),
                in_project: in_project[at],
            }
        })
        .collect();
    let links = links_of(loaded, &data.links, &place, &order);
    let scope = if query.scope == "project" || center.is_none() {
        MapScope::Project
    } else {
        MapScope::Group
    };
    let map_filter = MapFilter {
        scope,
        closed: query.closed,
        blocks: query.blocks,
        parents: query.parents,
        others: query.others,
    };
    let full = build_map(&items, &links, center, &map_filter);
    let graph = limit(&full, center);
    let more = full.nodes.len() - graph.nodes.len();

    // The layout: kept positions and pins are held while the new nodes settle.
    let ids: Vec<String> = graph
        .nodes
        .iter()
        .map(|n| items[n.item].id.clone())
        .collect();
    let body_ids: Vec<u64> = ids.iter().map(|id| body_id(id)).collect();
    let before: HashSet<u64> = layout.bodies().iter().map(|b| b.id).collect();
    let springs: Vec<_> = graph.edges.iter().map(|e| e.spring()).collect();
    layout.rebuild(&body_ids, &springs);
    let mut hold: HashSet<u64> = HashSet::new();
    for (at, body) in body_ids.iter().enumerate() {
        if let Some(&(x, y)) = pins.get(body) {
            layout.set_position(at, x, y);
            layout.pin(at);
        } else {
            layout.unpin(at);
        }
        // After a change of the values, every free node settles again.
        if before.contains(body) && !layout.settle_all {
            hold.insert(*body);
        }
    }
    if hold.len() < body_ids.len() {
        layout.settle(&hold, MAX_STEPS);
    }

    let node_items: Vec<usize> = graph.nodes.iter().map(|n| order[n.item]).collect();
    let epic_names: Vec<Option<String>> = node_items
        .iter()
        .map(|&at| nearest_epic(&epics, loaded, at))
        .collect();
    let facts: Vec<CardFacts> = node_items
        .iter()
        .zip(&epic_names)
        .map(|(&at, epic)| {
            let node = &loaded.nodes[at];
            CardFacts {
                status: crate::views::text::status_name(node),
                epic: match epic {
                    Some(name) => name.clone(),
                    None if epics.epics[at].is_some() => "No epic".to_owned(),
                    None => "Epic not known".to_owned(),
                },
                assignee: node
                    .assignee_name
                    .clone()
                    .filter(|n| !n.is_empty())
                    .unwrap_or_else(|| {
                        if node.assignee_id.is_some() {
                            "Someone"
                        } else {
                            "Unassigned"
                        }
                        .to_owned()
                    }),
                pulls: crate::pull_mark::mark(node.pulls),
            }
        })
        .collect();
    let ranking = rank(&graph, &epic_names);
    let keys: Vec<String> = graph
        .nodes
        .iter()
        .map(|n| items[n.item].key.clone())
        .collect();
    let titles: Vec<String> = graph
        .nodes
        .iter()
        .map(|n| items[n.item].title.clone())
        .collect();
    let center_id = center
        .map(|c| items[c].id.clone())
        .filter(|c| ids.contains(c));
    let in_view: Vec<bool> = in_project.clone();
    let empty = if loaded.nodes.is_empty() {
        Some(MapEmpty {
            kind: MapEmptyKind::NoIssues,
            text: "No issues are saved yet. Run a sync to load them from Jira.".to_owned(),
        })
    } else if graph.nodes.is_empty() {
        Some(MapEmpty {
            kind: MapEmptyKind::NoMatches,
            text: if filters.is_active() {
                "No issues on the map match the filters.".to_owned()
            } else {
                "No open issues to show. Show closed issues, or choose another project.".to_owned()
            },
        })
    } else {
        None
    };
    let title = project
        .as_deref()
        .and_then(|p| loaded.projects.iter().find(|x| x.id == p))
        .map(|p| p.name.clone().unwrap_or_else(|| p.key.clone()))
        .unwrap_or_default();
    let read = text::read_of(text::Parts {
        id,
        revision: u32::try_from(loaded.revision.max(0)).unwrap_or(u32::MAX),
        project: project.clone(),
        title,
        scope,
        center_key: center.map(|c| items[c].key.clone()),
        center_id,
        graph: &graph,
        ids: &ids,
        keys: &keys,
        titles: &titles,
        facts: &facts,
        layout: &layout,
        ranking: &ranking,
        more,
        empty,
        filters: choices::map_info(loaded, &in_view, &filters),
    });
    Prepared {
        id,
        graph,
        ids,
        keys,
        titles,
        facts,
        layout,
        read,
        resettle: 0,
    }
}

/// The links between saved items: parents, blockers and the others.
fn links_of(
    loaded: &Loaded,
    saved: &[SavedLink],
    place: &HashMap<&str, usize>,
    order: &[usize],
) -> Vec<MapLink> {
    let mut links = Vec::new();
    for (item, &at) in order.iter().enumerate() {
        let node = &loaded.nodes[at];
        if node.parent_unavailable {
            continue;
        }
        if let Some(parent) = node.parent_id.as_deref().and_then(|p| place.get(p)) {
            links.push(MapLink {
                src: *parent,
                dst: item,
                kind: LinkKind::Parent,
                verb: String::new(),
            });
        }
    }
    for link in saved {
        let (Some(&src), Some(&dst)) = (
            place.get(link.source.as_str()),
            place.get(link.target.as_str()),
        ) else {
            continue;
        };
        let blocks = is_blocker_type(&link.type_name);
        links.push(MapLink {
            src,
            dst,
            kind: if blocks {
                LinkKind::Blocks
            } else {
                LinkKind::Other
            },
            verb: if blocks {
                String::new()
            } else if link.outward.trim().is_empty() {
                format!("is linked ({}) to", link.type_name)
            } else {
                link.outward.trim().to_owned()
            },
        });
    }
    links
}

/// The nearest epic above an issue (or the issue itself), as `APP-100 Faster sync`, or `None`.
fn nearest_epic(index: &EpicIndex, loaded: &Loaded, at: usize) -> Option<String> {
    let epic = *index.epics[at].as_ref()?.first()?;
    let node = &loaded.nodes[epic];
    Some(format!("{} {}", node.key, node.summary).trim().to_owned())
}

/// The graph within the node limit: the nodes nearest to the centre (the selected node, else the one
/// with the most edges), then by key.
pub fn limit(graph: &MapGraph, center: Option<usize>) -> MapGraph {
    if graph.nodes.len() <= MAX_NODES {
        return graph.clone();
    }
    let start = center
        .and_then(|c| graph.nodes.iter().position(|n| n.item == c))
        .unwrap_or_else(|| {
            let mut degree = vec![0usize; graph.nodes.len()];
            for edge in &graph.edges {
                degree[edge.a] += 1;
                degree[edge.b] += 1;
            }
            (0..graph.nodes.len())
                .max_by_key(|&n| (degree[n], std::cmp::Reverse(n)))
                .unwrap_or(0)
        });
    let hops = hops_from(graph, start);
    let mut nodes: Vec<usize> = (0..graph.nodes.len()).collect();
    nodes.sort_by_key(|&n| (hops[n].is_none(), hops[n].unwrap_or(0), n));
    nodes.truncate(MAX_NODES);
    keep_nodes(graph, &nodes)
}
