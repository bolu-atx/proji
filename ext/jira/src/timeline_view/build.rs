//! Prepares one project's timeline from the saved issues (story 5.1 and 5.2).
//!
//! One read transaction gives the issues, the links and the link targets, so they always belong to one
//! revision. The rows come from the list's own tree code (`views::tree`), run for one project:
//! first with nothing closed and no filter, to get EVERY saved issue of the project in tree order (the
//! whole saved tree, so a calculated range includes closed and filtered-out descendants), then with the
//! person's closed rows and filters, to get the rows that show. Nothing is copied from the list.
//!
//! **Context parents.** A parent that the tree shows only to hold its children (a context issue, maybe
//! of another project) is a row like any other: its own saved dates draw as they are, and with none it
//! shows the range calculated from its saved children, with the usual "calculated" words. Its dates are
//! never invented, and a date it does have counts in the drawn range, like any saved date. Every other
//! issue of another project goes to `others`, and only fills in the far end of a blocker link.

use std::collections::{HashMap, HashSet};

use rusqlite::Transaction;

use crate::blockers::{IssueInput, LinkInput};
use crate::day::Day;
use crate::store::{Store, StoreError};
use crate::timeline::{
    RowFilter, Timeline, TimelineInput, TimelineIssue, closed_notice, date_text,
};
use crate::timeline_view::wire::{EmptyKind, TimelineEmpty, TimelineQuery, TimelineRead};
use crate::timeline_view::{Now, epics_of};
use crate::views::choices::timeline_info;
use crate::views::filter;
use crate::views::load::{self, Loaded};
use crate::views::sort::{self, SortKey};
use crate::views::tree;
use crate::views::{self, ViewRow, text};

/// One saved link, as the timeline needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkRecord {
    /// Jira's link ID.
    pub id: String,
    /// The link type name.
    pub type_name: String,
    /// The issue the link starts at.
    pub source: String,
    /// The issue the link points to.
    pub target: String,
}

/// What a link says about an issue that is not saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetRecord {
    /// The issue ID.
    pub id: String,
    /// The key, if known.
    pub key: Option<String>,
    /// The status category, if known.
    pub status_category: Option<String>,
}

/// Everything one read returns.
pub struct Data {
    /// The issues, the projects and the revision.
    pub loaded: Loaded,
    /// The links.
    pub links: Vec<LinkRecord>,
    /// What links say about unsaved issues.
    pub targets: Vec<TargetRecord>,
}

/// A prepared timeline: the rules' answer, and what the screen needs around it. Plain data: it is
/// built on a worker thread and read from memory afterwards.
pub struct Prepared {
    /// The number the caller gave. Every call names it.
    pub id: u32,
    /// The day this was prepared for.
    pub today: Day,
    /// The timeline: every saved issue of the project, with the rows that show marked open.
    pub timeline: Timeline,
    /// The tree's row of every issue, by the timeline's issue index (all open, no filter).
    pub tree: Vec<ViewRow>,
    /// The tree's row of the issues that show now, in order.
    pub visible: Vec<ViewRow>,
    /// For each issue, its place in `visible`.
    pub visible_at: Vec<Option<u32>>,
    /// What `prepareTimeline` answers.
    pub read: TimelineRead,
}

fn read_links(tx: &Transaction<'_>) -> Result<Vec<LinkRecord>, StoreError> {
    let mut statement =
        tx.prepare_cached("SELECT id, type_name, source_id, target_id FROM links ORDER BY id")?;
    let rows = statement
        .query_map([], |row| {
            Ok(LinkRecord {
                id: row.get(0)?,
                type_name: row.get(1)?,
                source: row.get(2)?,
                target: row.get(3)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

fn read_targets(tx: &Transaction<'_>) -> Result<Vec<TargetRecord>, StoreError> {
    let mut statement =
        tx.prepare_cached("SELECT id, key, status_category FROM link_targets ORDER BY id")?;
    let rows = statement
        .query_map([], |row| {
            Ok(TargetRecord {
                id: row.get(0)?,
                key: row.get(1)?,
                status_category: row.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// Reads the saved issues, links and link targets in one read transaction.
pub fn read(store: &Store) -> Result<Data, StoreError> {
    store.read(|tx| {
        Ok(Data {
            loaded: load::load_in(tx)?,
            links: read_links(tx)?,
            targets: read_targets(tx)?,
        })
    })
}

/// Reads and prepares. It blocks: call it in `blocking`.
pub fn build(
    store: &Store,
    query: &TimelineQuery,
    now: Now,
    id: u32,
) -> Result<Prepared, StoreError> {
    Ok(assemble(&read(store)?, query, now, id))
}

/// The day in a saved text, or `None` for anything that is not a plain day.
fn day_of(text: &Option<String>) -> Option<Day> {
    text.as_deref().and_then(Day::parse)
}

/// The issue ends of the blocker links that are not saved issues of this timeline: only the ones a
/// link names, so a project of 5,000 issues does not copy the others.
fn others_of(
    data: &Data,
    in_timeline: &HashMap<&str, usize>,
    wanted: &HashSet<&str>,
) -> Vec<IssueInput> {
    let mut out = Vec::new();
    let mut seen: HashSet<&str> = HashSet::new();
    for node in &data.loaded.nodes {
        let id = node.id.as_str();
        if wanted.contains(id) && !in_timeline.contains_key(id) && seen.insert(id) {
            out.push(IssueInput {
                id: node.id.clone(),
                key: Some(node.key.clone()),
                status_category: node.status_category.clone(),
                start: day_of(&node.start),
                due: day_of(&node.due),
            });
        }
    }
    for target in &data.targets {
        let id = target.id.as_str();
        if wanted.contains(id) && !in_timeline.contains_key(id) && seen.insert(id) {
            out.push(IssueInput {
                id: target.id.clone(),
                key: target.key.clone(),
                status_category: target.status_category.clone(),
                start: None,
                due: None,
            });
        }
    }
    out
}

/// Which row to select: the selected one if it shows, else its nearest parent that shows, else the
/// first row.
fn pick(
    wanted: Option<&str>,
    issues: &[TimelineIssue],
    by_id: &HashMap<&str, usize>,
    visible_at: &[Option<u32>],
    first: Option<&str>,
) -> Option<String> {
    let mut at = wanted.and_then(|id| by_id.get(id).copied());
    let mut steps = 0usize;
    while let Some(index) = at {
        if visible_at[index].is_some() {
            return Some(issues[index].id.clone());
        }
        steps += 1;
        if steps > issues.len() {
            break;
        }
        at = issues[index].parent;
    }
    first.map(str::to_owned)
}

/// Prepares from data that was read. Pure: the same data and query give the same answer.
pub fn assemble(data: &Data, query: &TimelineQuery, now: Now, id: u32) -> Prepared {
    let loaded = &data.loaded;
    let today = now.day;
    let view = format!("project:{}", query.project);
    let project = loaded.projects.iter().find(|p| p.id == query.project);
    let members: Vec<bool> = loaded
        .nodes
        .iter()
        .map(|node| project.is_some() && views::matches(loaded, node, &view))
        .collect();
    let member_count = members.iter().filter(|&&yes| yes).count();
    let filters = &query.filters;
    let filtered = filters.is_active();
    let epics = (!filters.epics.is_empty()).then(|| crate::views::epic::index(loaded, &members));
    let in_view: Vec<bool> = if filtered {
        loaded
            .nodes
            .iter()
            .enumerate()
            .zip(&members)
            .map(|((at, node), &member)| {
                if !member {
                    return false;
                }
                let mut facts = views::facts(node);
                facts.epics = epics.as_ref().and_then(|index| epics_of(index, loaded, at));
                filter::matches(filters, &facts)
            })
            .collect()
    } else {
        members.clone()
    };
    let matched = in_view.iter().filter(|&&yes| yes).count();
    // While a filter is on, only the rows closed during the filter count (as in the list).
    let closed: HashSet<&str> = if filtered {
        query.filter_closed.iter().map(String::as_str).collect()
    } else {
        query.closed.iter().map(String::as_str).collect()
    };
    let ctx = text::Ctx { year: today.year };
    let order = sort::ranks(&loaded.nodes, SortKey::Created, false);
    // Every saved issue of the project, in tree order, with every row open.
    let everything = tree::layout(loaded, &members, &HashSet::new(), None, &ctx, &order);
    // The rows that show.
    let shown = tree::layout(loaded, &in_view, &closed, None, &ctx, &order);

    let by_row_id: HashMap<&str, usize> = everything
        .rows
        .iter()
        .enumerate()
        .map(|(at, row)| (row.id.as_str(), at))
        .collect();
    let node_of: HashMap<&str, usize> = loaded
        .nodes
        .iter()
        .enumerate()
        .map(|(at, node)| (node.id.as_str(), at))
        .collect();
    let shown_ids: HashMap<&str, usize> = shown
        .rows
        .iter()
        .enumerate()
        .map(|(at, row)| (row.id.as_str(), at))
        .collect();

    let mut issues: Vec<TimelineIssue> = Vec::with_capacity(everything.rows.len());
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); everything.rows.len()];
    let mut visible_at: Vec<Option<u32>> = Vec::with_capacity(everything.rows.len());
    for (at, row) in everything.rows.iter().enumerate() {
        let node = node_of.get(row.id.as_str()).map(|&n| &loaded.nodes[n]);
        let shown_row = shown_ids.get(row.id.as_str()).map(|&s| &shown.rows[s]);
        let parent = row
            .parent_row
            .as_deref()
            .and_then(|parent| by_row_id.get(parent).copied());
        if let Some(parent) = parent {
            children[parent].push(at);
        }
        let category = node.and_then(|node| node.status_category.clone());
        issues.push(TimelineIssue {
            id: row.id.clone(),
            key: row.key.clone(),
            title: row.title.clone(),
            level: row.level,
            done: category.as_deref() == Some(crate::blockers::DONE_CATEGORY),
            status_category: category,
            status_name: row.status_name.clone(),
            start: node.and_then(|node| day_of(&node.start)),
            due: node.and_then(|node| day_of(&node.due)),
            parent,
            dimmed: shown_row.is_some_and(|row| row.dimmed),
            open: shown_row.is_some(),
        });
        visible_at.push(shown_ids.get(row.id.as_str()).map(|&s| s as u32));
    }
    let by_issue: HashMap<&str, usize> = issues
        .iter()
        .enumerate()
        .map(|(at, issue)| (issue.id.as_str(), at))
        .collect();
    let wanted: HashSet<&str> = data
        .links
        .iter()
        .flat_map(|link| [link.source.as_str(), link.target.as_str()])
        .collect();
    let others = others_of(data, &by_issue, &wanted);
    let links: Vec<LinkInput> = data
        .links
        .iter()
        .map(|link| LinkInput {
            id: link.id.clone(),
            type_name: link.type_name.clone(),
            source: link.source.clone(),
            target: link.target.clone(),
        })
        .collect();
    let first = shown.rows.first().map(|row| row.id.clone());
    let selected_id = pick(
        query.selected.as_deref(),
        &issues,
        &by_issue,
        &visible_at,
        first.as_deref(),
    );
    let timeline = Timeline::build(
        TimelineInput {
            issues,
            children,
            links,
            others,
        },
        today,
    );
    let total_rows = timeline.row_count(RowFilter::All);
    let no_dates_rows = timeline.row_count(RowFilter::WithoutDates);
    let nothing_to_draw = total_rows > 0
        && timeline
            .displays()
            .iter()
            .all(|display| display.span().is_none() && display.invalid().is_none());
    let empty = if project.is_none() {
        Some(TimelineEmpty {
            kind: EmptyKind::NoProject,
            text: "This project is not saved.".to_owned(),
        })
    } else if member_count == 0 {
        Some(TimelineEmpty {
            kind: EmptyKind::NoIssues,
            text: "No issues are saved for this project yet.".to_owned(),
        })
    } else if total_rows == 0 {
        Some(TimelineEmpty {
            kind: EmptyKind::NoMatches,
            text: "No issues match these filters".to_owned(),
        })
    } else {
        None
    };
    let title = project
        .map(|p| p.name.clone().unwrap_or_else(|| p.key.clone()))
        .unwrap_or_default();
    let read = TimelineRead {
        prepared: id,
        revision: u32::try_from(loaded.revision).unwrap_or(u32::MAX),
        found: project.is_some(),
        title,
        count_text: if filtered {
            format!("{matched} of {}", text::issues(member_count))
        } else {
            text::issues(member_count)
        },
        filtered,
        filters: timeline_info(loaded, &members, filters),
        total_rows: u32::try_from(total_rows).unwrap_or(u32::MAX),
        no_dates_rows: u32::try_from(no_dates_rows).unwrap_or(u32::MAX),
        closeable: shown.closeable,
        notice: closed_notice(u32::try_from(crate::sync::jql::WINDOW_DAYS).unwrap_or(u32::MAX)),
        empty,
        no_dates_hint: nothing_to_draw.then(|| {
            "No issue in this project has a start or due date, so there is nothing to draw."
                .to_owned()
        }),
        none_without_dates: "Every issue here has dates.".to_owned(),
        selected_id,
        today_text: date_text(today, today.year),
        day_ends_in_ms: now.ms_left,
    };
    Prepared {
        id,
        today,
        timeline,
        tree: everything.rows,
        visible: shown.rows,
        visible_at,
        read,
    }
}
