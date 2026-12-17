//! Reads the saved issues and builds one relation map (stories 10.1 and 10.3): the graph, the hierarchy,
//! the epic lanes, the node limit, the layered layout, the rank strip and every word. It blocks: the
//! caller runs it in `blocking`.
//!
//! **Data.** One read transaction gives the issues (normal and context issues), every saved link and
//! the revision. Edges come from saved data only: the parent (`parent_id`, unless Jira said the parent
//! is not available), blocker links (`blockers::is_blocker_type`, the source blocks the target) and every
//! other link type (no direction). Both ends must be saved issues. The state of a node is the list's:
//! done by Jira's status category, blocked by the list's blocked marker (`views::blocks`).
//!
//! **The limit.** At most `MAX_NODES` nodes in open lanes. Past it, the nodes nearest to the centre
//! stay: the fewest hops from the selected issue (or, with none on the map, from the node with the
//! most edges), then by key. The rest are counted in `more_text`. A folded lane's issues are not on the
//! map and do not count; its epic stays, as the lane header. The epics that head open lanes count.
//! A subtask whose story the limit cut goes too.
//!
//! **Positions.** `layered` places every node from the data alone: the same data gives the same map.
//! Columns, broken loops, the critical path, the pills and the rank strip come from every node in scope,
//! before folding and the limit (`shown.rs`), so folding a lane never moves another lane's issues.

use std::collections::{HashMap, HashSet};

use crate::blockers::is_blocker_type;
use crate::detail_view::marks::Mark;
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
use super::lanes::{self, ALL, Lane};
use super::layered::{self, Input};
use super::rank::rank;
use super::shown;
use super::text::{self, LaneParts, NodeParts};
use super::tree::{self, Hierarchy};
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
    /// The assignee's initials, or empty.
    pub initials: String,
    /// The color of the initials' circle (1 to 6), or 0 for nobody.
    pub avatar: u32,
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
    /// What `prepare` answers: the positions and sizes too.
    pub read: MapRead,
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
pub fn key_order(key: &str) -> (String, u64, String) {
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
pub fn build(store: &Store, query: &MapQuery, id: u32) -> Result<Prepared, StoreError> {
    Ok(assemble(&read(store)?, query, id))
}

/// Builds the map from read data.
pub fn assemble(data: &Data, query: &MapQuery, id: u32) -> Prepared {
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
    let hierarchy = Hierarchy::parse(&query.hierarchy);
    let shaped = shape(loaded, &epics, &order, &place, &items, &full, hierarchy);
    // A subtask folded into its story shows as the story.
    let center_shown = center.map(|c| shaped.shown_as.get(&c).copied().unwrap_or(c));
    let lane_epic = |item: usize| {
        if hierarchy.banded() {
            lanes::epic_of(&epics, order[item])
        } else {
            None
        }
    };
    // The lanes, with their counts over every issue in scope, done ones too.
    let all_closed = build_map(
        &items,
        &links,
        center,
        &MapFilter {
            closed: true,
            ..map_filter.clone()
        },
    );
    let members: Vec<(Option<usize>, bool, bool)> = all_closed
        .nodes
        .iter()
        .filter(|node| !(hierarchy.banded() && epics.is_epic[order[node.item]]))
        .map(|node| {
            (
                lane_epic(node.item),
                node.state == NodeState::Blocked,
                node.state == NodeState::Done,
            )
        })
        .collect();
    let mut lane_epics: Vec<Option<usize>> = shaped
        .graph
        .nodes
        .iter()
        .map(|n| lane_epic(n.item))
        .collect();
    lane_epics.sort_by_cached_key(|e| e.map(|at| key_order(&loaded.nodes[at].key)));
    lane_epics.dedup();
    let center_lane =
        center_shown.map(|c| lanes::lane_id(lane_epic(c).map(|e| loaded.nodes[e].id.as_str())));
    let group = scope == MapScope::Group;
    let lane_list: Vec<Lane> = if hierarchy.banded() {
        lanes::lanes(
            &lane_epics,
            |at| loaded.nodes[at].id.clone(),
            &members,
            |lane| {
                lanes::is_open(
                    lane,
                    &query.opened,
                    &query.folded,
                    group,
                    center_lane.as_deref(),
                )
            },
        )
    } else {
        vec![Lane {
            id: ALL.to_owned(),
            epic: None,
            open: true,
            issues: 0,
            blocked: 0,
            done: 0,
        }]
    };
    let lane_of_item = |item: usize| {
        let epic = lane_epic(item);
        lane_list.iter().position(|l| l.epic == epic).unwrap_or(0)
    };
    let is_head = |item: usize| {
        hierarchy.banded() && epics.is_epic[order[item]] && lane_epic(item) == Some(order[item])
    };
    // The rules run on the whole shaped graph, so a folded lane or the limit never changes a column, a
    // broken loop, the critical path, a pill or the rank strip.
    let full = &shaped.graph;
    let full_index: HashMap<usize, usize> = full
        .nodes
        .iter()
        .enumerate()
        .map(|(n, node)| (node.item, n))
        .collect();
    let mut full_parts: Vec<NodeParts> = full
        .nodes
        .iter()
        .map(|node| NodeParts {
            lane: lane_of_item(node.item),
            head: is_head(node.item),
            sub: false,
            subtasks: shaped.subtasks.get(&node.item).copied().unwrap_or(0),
        })
        .collect();
    let anchor: Vec<Option<usize>> = full
        .nodes
        .iter()
        .enumerate()
        .map(|(n, node)| {
            let a = *full_index.get(shaped.anchor.get(&node.item)?)?;
            (full_parts[a].lane == full_parts[n].lane && !full_parts[a].head).then_some(a)
        })
        .collect();
    for (n, a) in anchor.iter().enumerate() {
        full_parts[n].sub = a.is_some();
    }
    let (full_blocks, _) = shown::blocker_links(full);
    let full_epics: Vec<Option<String>> = full
        .nodes
        .iter()
        .map(|n| nearest_epic(&epics, loaded, order[n.item]))
        .collect();
    let full_ranking = rank(full, &full_epics);

    // What shows: a folded lane keeps only its epic, as the header. The limit counts the nodes in open
    // lanes, their epics too. A subtask shows only under its story.
    let visible: Vec<usize> = (0..full.nodes.len())
        .filter(|&n| full_parts[n].head || lane_list[full_parts[n].lane].open)
        .collect();
    let open_graph = keep_nodes(full, &visible);
    let counted: Vec<bool> = open_graph
        .nodes
        .iter()
        .map(|n| lane_list[lane_of_item(n.item)].open)
        .collect();
    let cut = limit(&open_graph, center_shown, &counted);
    let in_cut: HashSet<usize> = cut.nodes.iter().map(|n| full_index[&n.item]).collect();
    let whole: Vec<usize> = (0..cut.nodes.len())
        .filter(|&n| {
            let f = full_index[&cut.nodes[n].item];
            anchor[f].is_none_or(|a| in_cut.contains(&a))
        })
        .collect();
    let graph = keep_nodes(&cut, &whole);
    let counted_after = graph
        .nodes
        .iter()
        .filter(|n| lane_list[lane_of_item(n.item)].open)
        .count();
    let more = counted.iter().filter(|&&c| c).count() - counted_after;
    let in_graph: HashSet<usize> = graph.nodes.iter().map(|n| n.item).collect();

    // The layout of the whole graph; only the nodes that show get a place.
    let full_placed = layered::layout(&Input {
        open: full
            .nodes
            .iter()
            .map(|n| n.state != NodeState::Done)
            .collect(),
        lane: full_parts.iter().map(|p| p.lane).collect(),
        anchor,
        head: full_parts.iter().map(|p| p.head).collect(),
        blocks: full_blocks.clone(),
        lanes: lane_list.iter().map(|l| l.open).collect(),
        banded: hierarchy.banded(),
        shown: full
            .nodes
            .iter()
            .map(|n| in_graph.contains(&n.item))
            .collect(),
    });
    // The note names the first loop whose broken link is drawn, so it always matches the red link.
    let loop_text = full_placed
        .loops
        .iter()
        .find(|(link, _)| {
            let (a, b) = full_blocks[*link];
            in_graph.contains(&full.nodes[a].item) && in_graph.contains(&full.nodes[b].item)
        })
        .map(|(_, cycle)| {
            let keys: Vec<&str> = cycle
                .iter()
                .map(|&u| items[full.nodes[u].item].key.as_str())
                .collect();
            text::loop_words(&keys)
        });
    let shown::Shown {
        nodes: node_parts,
        placed,
        block_edge,
        ranking,
    } = shown::project(
        full,
        &graph,
        &full_parts,
        &full_placed,
        &full_blocks,
        &full_ranking,
    );
    let ids: Vec<String> = graph
        .nodes
        .iter()
        .map(|n| items[n.item].id.clone())
        .collect();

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
            let mark = node
                .assignee_id
                .as_deref()
                .map(|account| Mark::person(Some(account), node.assignee_name.as_deref()))
                .filter(|m| !m.initials.is_empty());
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
                initials: mark
                    .as_ref()
                    .map_or_else(String::new, |m| m.initials.clone()),
                avatar: mark.map_or(0, |m| m.tone),
            }
        })
        .collect();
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
    let center_id = center_shown
        .map(|c| items[c].id.clone())
        .filter(|c| ids.contains(c));
    let in_view: Vec<bool> = in_project.clone();
    let lane_parts: Vec<LaneParts> = lane_list
        .into_iter()
        .map(|lane| {
            let epic = lane.epic.map(|at| &loaded.nodes[at]);
            LaneParts {
                key: epic.map_or_else(String::new, |e| e.key.clone()),
                name: epic.map_or_else(|| "No epic".to_owned(), |e| e.summary.clone()),
                head: epic.map(|e| e.id.clone()).filter(|id| ids.contains(id)),
                lane,
            }
        })
        .collect();
    let empty = if loaded.nodes.is_empty() {
        Some(MapEmpty {
            kind: MapEmptyKind::NoIssues,
            text: "No issues are saved yet. Run a sync to load them from Jira.".to_owned(),
        })
    } else if shaped.graph.nodes.is_empty() {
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
        nodes: &node_parts,
        lanes: &lane_parts,
        placed: &placed,
        block_edge: &block_edge,
        hierarchy,
        ranking: &ranking,
        loop_text,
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
        read,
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
/// with the most edges), then by key. Only the nodes that `counted` marks count; the others stay.
pub fn limit(graph: &MapGraph, center: Option<usize>, counted: &[bool]) -> MapGraph {
    if counted.iter().filter(|&&c| c).count() <= MAX_NODES {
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
    let mut taken = 0;
    nodes.retain(|&n| {
        if !counted[n] {
            return true;
        }
        taken += 1;
        taken <= MAX_NODES
    });
    keep_nodes(graph, &nodes)
}

/// The graph in the shape of a hierarchy, by item.
struct Shaped {
    /// The graph: with subtasks folded into their story in the epic → story hierarchy.
    graph: MapGraph,
    /// The item of the story each subtask item sits under (epic → story → subtask).
    anchor: HashMap<usize, usize>,
    /// The number of subtasks folded into each story item (epic → story).
    subtasks: HashMap<usize, usize>,
    /// The story item that each folded subtask item shows as (epic → story).
    shown_as: HashMap<usize, usize>,
}

/// Shapes the full graph for a hierarchy: finds the story of each subtask (a node whose parent is
/// on the map and is not an epic), and folds the subtasks for epic → story.
fn shape(
    loaded: &Loaded,
    epics: &EpicIndex,
    order: &[usize],
    place: &HashMap<&str, usize>,
    items: &[MapItem],
    full: &MapGraph,
    hierarchy: Hierarchy,
) -> Shaped {
    let mut shaped = Shaped {
        graph: full.clone(),
        anchor: HashMap::new(),
        subtasks: HashMap::new(),
        shown_as: HashMap::new(),
    };
    if hierarchy == Hierarchy::Blockers {
        return shaped;
    }
    let node_of: HashMap<usize, usize> = full
        .nodes
        .iter()
        .enumerate()
        .map(|(n, node)| (node.item, n))
        .collect();
    let parent: Vec<Option<usize>> = full
        .nodes
        .iter()
        .map(|node| {
            let issue = &loaded.nodes[order[node.item]];
            if issue.parent_unavailable {
                return None;
            }
            let item = place.get(issue.parent_id.as_deref()?)?;
            node_of.get(item).copied()
        })
        .collect();
    let epic: Vec<bool> = full
        .nodes
        .iter()
        .map(|node| epics.is_epic[order[node.item]])
        .collect();
    let anchors = tree::anchors(&parent, &epic);
    let by_item = |n: usize| full.nodes[n].item;
    if hierarchy == Hierarchy::Stories {
        let (graph, counts) = tree::fold(full, items, &anchors);
        for (n, a) in anchors.iter().enumerate() {
            if let Some(a) = a {
                shaped.shown_as.insert(by_item(n), by_item(*a));
            }
        }
        shaped.subtasks = graph
            .nodes
            .iter()
            .zip(&counts)
            .filter(|&(_, &count)| count > 0)
            .map(|(node, &count)| (node.item, count))
            .collect();
        shaped.graph = graph;
    } else {
        shaped.anchor = anchors
            .iter()
            .enumerate()
            .filter_map(|(n, a)| Some((by_item(n), by_item((*a)?))))
            .collect();
    }
    shaped
}
