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

/// Everything one read returns.
pub struct Data {
    /// The issues, the projects and the revision.
    pub loaded: Loaded,
    /// The links.
    pub links: Vec<LinkInput>,
    /// What links say about unsaved issues.
    pub targets: Vec<IssueInput>,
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
    /// For each epic with saved issues below it: how many of those are done, and how many there are.
    pub progress: Vec<Option<(u32, u32)>>,
    /// What `prepareTimeline` answers.
    pub read: TimelineRead,
}

/// Reads the saved issues, links and link targets in one read transaction. The markers of the blocker rules
/// are worked out after the transaction ends (`views::load::finish`).
pub fn read(store: &Store) -> Result<Data, StoreError> {
    let raw = store.read(load::read_in)?;
    let (links, targets) = (raw.links.clone(), raw.targets.clone());
    let mut loaded = load::finish(raw);
    if let Some(overlay) = store.overlay() {
        overlay.apply_loaded(&mut loaded);
    }
    Ok(Data {
        loaded,
        links,
        targets,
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
            out.push(target.clone());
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
    // The timeline offers label and epic only: any other saved type never filters here.
    let offered = query.filters.only(&crate::views::filter::TIMELINE_KINDS);
    let filters = &offered;
    let filtered = filters.is_active();
    let epic_index = crate::views::epic::index(loaded, &members);
    let epics = (!filters.epics.is_empty()).then_some(&epic_index);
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
                let mut facts = views::facts(node, loaded.block(at));
                facts.epics = epics.and_then(|index| epics_of(index, loaded, at));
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
    let progress = progress_of(&issues, &children, |id| {
        node_of
            .get(id)
            .is_some_and(|&node| epic_index.is_epic.get(node).copied().unwrap_or(false))
    });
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
    let links: Vec<LinkInput> = data.links.clone();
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
        notice: closed_notice(crate::config::DEFAULT_CLOSED_DAYS),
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
        progress,
        read,
    }
}

/// For each epic: how many saved issues below it (at any depth) are done, and how many there are.
/// `None` for an issue that is not an epic or has nothing saved below it. The rows are in tree order,
/// so every child comes after its parent, and one pass from the end adds up each subtree. Filters do
/// not change it: it counts the whole saved tree.
fn progress_of(
    issues: &[TimelineIssue],
    children: &[Vec<usize>],
    is_epic: impl Fn(&str) -> bool,
) -> Vec<Option<(u32, u32)>> {
    let mut below = vec![(0u32, 0u32); issues.len()];
    for at in (0..issues.len()).rev() {
        let (mut done, mut total) = (0u32, 0u32);
        for &child in &children[at] {
            let (child_done, child_total) = below[child];
            done += child_done + u32::from(issues[child].done);
            total += child_total + 1;
        }
        below[at] = (done, total);
    }
    issues
        .iter()
        .zip(below)
        .map(|(issue, (done, total))| (total > 0 && is_epic(&issue.id)).then_some((done, total)))
        .collect()
}
