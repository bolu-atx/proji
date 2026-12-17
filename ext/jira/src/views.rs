//! The issue list for TSX: one read gives rows that are ready to draw.
//!
//! All data logic is here: which issues a view holds, the tree and the status layout, the order,
//! the counts, the dates, the texts, and what to select when the selected issue is gone. TSX draws
//! the rows and handles input. One read is one SQLite read transaction (`store.read`), so the
//! revision and the rows always match. It needs no network and no token.
//!
//! Files: `load` (SQL to plain nodes), `tree` and `grouped` (the two layouts), `groups` (the
//! groupings), `status` (status groups), `text` (dates and
//! words), `select` (the selection rule), `url` ("Open in Jira"), `attention` (problems), `sort`
//! (the four sorts), `blocks` (the blocker markers, from the rules in `blockers.rs`), `filter` (the pure filter rules) and `choices` (the values to choose from, and
//! the words about active filters).

pub mod attention;
pub mod blocks;
pub mod choices;
pub mod epic;
pub mod filter;
pub mod grouped;
pub mod groups;
pub mod load;
pub mod select;
pub mod sort;
pub mod status;
pub mod text;
pub mod tree;
pub mod url;

use std::collections::{HashMap, HashSet};

use nsh_core::prelude::*;

use crate::agile::days::Times;
use crate::agile_view::planning::ms_left;
use crate::day::Day;
use crate::report::Problem;
use crate::store::{Store, StoreError};
use blocks::Marker;
use choices::{ChoiceList, ChoicesQuery, FilterInfo};
use filter::{Facts, Filters};
use groups::{GroupBy, GroupInfo};
use load::{Loaded, Node};
use sort::{SortInfo, SortKey};

/// Points of indent for each level of the tree.
pub const INDENT: u32 = 20;
/// Levels that indent. Deeper rows keep the last indent and show their level number.
pub const MAX_LEVELS: u32 = 5;

/// How the list is laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum Layout {
    /// Parents and children, with indentation.
    Tree,
    /// One flat list under group headers (story 7.5). The name is from the time when it grouped by
    /// status only.
    Status,
}

/// What TSX asks for. It sends choices, never data.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct ViewQuery {
    /// `mine`, `all` or `project:<project ID>`. Anything else reads as `mine`.
    pub view: String,
    /// The layout.
    pub layout: Layout,
    /// What the grouped list groups by.
    pub group: GroupBy,
    /// The IDs of the parents and groups that are closed. Others are open. Rust uses this list
    /// only while no filter is on.
    pub closed: Vec<String>,
    /// What to sort by.
    pub sort: SortKey,
    /// True to reverse the direction of the sort.
    pub reverse: bool,
    /// The chosen filters. See `filter.rs`.
    pub filters: Filters,
    /// The IDs closed while a filter is on. Rust uses this list, and NOT `closed`, while a filter is
    /// on: every match shows under a closed parent, and a row closed during a filter lasts only until
    /// TSX clears this list. TSX never saves it. Clearing the filter brings back `closed`, as it was.
    pub filter_closed: Vec<String>,
    /// The selected row's ID, if any.
    pub selected: Option<String>,
    /// The selected row's place in the rows that show now. Used only if the selected row is gone.
    pub selected_index: Option<u32>,
}

/// What a row is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum RowKind {
    /// An issue.
    Issue,
    /// A group header.
    Group,
}

/// Which status icon a row has. It follows Jira's status category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum StatusKind {
    /// To do.
    Todo,
    /// In progress.
    Progress,
    /// Done.
    Done,
    /// No category, or one that proji does not know.
    Unknown,
}

/// One row, ready to draw. TSX calculates none of this.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct ViewRow {
    /// The row's own ID: the issue ID, `label-row:<issue ID>:<group>` when grouped by label, or the group's ID
    /// (`status:<category>:<name>`, `group:<kind>:...`). It never changes.
    pub id: String,
    /// The issue of the row. Empty for a group.
    pub issue_id: String,
    /// An issue or a group header.
    pub kind: RowKind,
    /// The level for screen readers, from 1.
    pub level: u32,
    /// The indent in points.
    pub indent: u32,
    /// The level number to show when the row is deeper than the indent goes.
    pub level_text: Option<String>,
    /// True if the row has children (a parent) or issues (a group).
    pub can_open: bool,
    /// True if its children show.
    pub open: bool,
    /// The row of the parent (or the group). Left goes there.
    pub parent_row: Option<String>,
    /// The first child's ID, if the row is open. Right goes there.
    pub first_child: Option<String>,
    /// The issue key. Empty for a group.
    pub key: String,
    /// The title, or the status name of a group.
    pub title: String,
    /// Whether the row has a status icon: every issue, and a status group.
    pub icon: bool,
    /// The icon.
    pub status_kind: StatusKind,
    /// The status name.
    pub status_name: String,
    /// The labels to show in the row. At most two.
    pub labels: Vec<String>,
    /// Said in place of the labels, or after them, when they are not all known, else empty.
    pub labels_note: String,
    /// The assignee column: a name, `Unassigned` or `Assignee unknown`. Empty for a group.
    pub assignee_text: String,
    /// The assignee for screen readers. The screen adds it to `name` when the column is chosen.
    pub assignee_spoken: String,
    /// The due date column: `Due Nov 28` or `Due unknown`. Empty if there is none, and for a group.
    pub due_column: String,
    /// The due date for screen readers. Added to `name` when the column is chosen.
    pub due_spoken: String,
    /// All labels as one text, for the details.
    pub labels_text: String,
    /// The creation date, ready to show. Empty if unknown.
    pub date_text: String,
    /// The last change, ready to show. Empty if unknown.
    pub updated_text: String,
    /// The due date, ready to show. Empty if none, `Unknown` if not known.
    pub due_text: String,
    /// The parent's key, for the details. Empty if none.
    pub parent_key: String,
    /// The parent's key to show in the row (status layout only).
    pub list_parent: Option<String>,
    /// The done count of a parent (`2/4`), or the number of issues of a group.
    pub count_text: Option<String>,
    /// What the count means.
    pub count_tip: Option<String>,
    /// True for a parent that is only there to hold its children.
    pub dimmed: bool,
    /// A warning for the row, such as `Parent not available`.
    pub warning: Option<String>,
    /// The issue has at least one open blocker: the count of open blockers and the keys (story
    /// 4.5). Never set for a done issue.
    pub blocked: Option<Marker>,
    /// The blocked state is not known: no open blocker, but one of unknown state. It is never
    /// shown as unblocked. Never set for a done issue.
    pub blocked_unknown: Option<Marker>,
    /// The issue blocks unfinished work: the count and the keys.
    pub blocking: Option<Marker>,
    /// A CLOSED parent in the tree: how many issues below it are blocked or unknown. It says
    /// nothing about the parent itself.
    pub below_blocked: Option<Marker>,
    /// The pull request marker (story 6.11). The screen adds its words to `name` when the column is
    /// chosen. `None` for a group and for an issue with none.
    pub pulls: Option<crate::pull_mark::PullMark>,
    /// The name a screen reader says.
    pub name: String,
}

/// One entry of the sidebar.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct SidebarItem {
    /// `mine`, `all` or `project:<ID>`.
    pub view: String,
    /// The title.
    pub title: String,
    /// The number of issues, ready to show.
    pub count_text: String,
    /// The name a screen reader says.
    pub name: String,
}

/// What an empty list offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum EmptyAction {
    /// Start a sync.
    Sync,
    /// Open All Issues.
    AllIssues,
    /// Clear the filters.
    ClearFilters,
}

/// The one sentence of an empty list and its one action.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct EmptyState {
    /// The sentence.
    pub text: String,
    /// The action.
    pub action: EmptyAction,
}

/// A problem that a person should see, and whether the setup check can help.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct Attention {
    /// The problem, with Rust's text.
    pub problem: Problem,
    /// True if the settings or the token are missing or wrong: run the setup check.
    pub setup: bool,
}

/// One read of a view. The rows belong to the revision.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct ViewRead {
    /// The revision of the saved data.
    pub revision: u32,
    /// The view that was read. A view that does not exist reads as `mine`.
    pub view: String,
    /// The layout that was read.
    pub layout: Layout,
    /// The view's title.
    pub title: String,
    /// The number of issues in the view, ready to show. With a filter on: `3 of 12 issues` (the
    /// matches out of the issues of the view).
    pub count_text: String,
    /// True if a filter is on.
    pub filtered: bool,
    /// The sort of these rows, and the sorts to offer.
    pub sort: SortInfo,
    /// The grouping, and the groupings to offer.
    pub group: GroupInfo,
    /// With the due date grouping: the time until the day ends, when the groups can change.
    pub day_ends_in_ms: Option<f64>,
    /// The filters that are on, and the types to offer.
    pub filters: FilterInfo,
    /// The rows that show, in order.
    pub rows: Vec<ViewRow>,
    /// The row to select: the selected one if it shows, else a nearby one.
    pub selected_id: Option<String>,
    /// The IDs of every row that can open, also the hidden ones.
    pub closeable: Vec<String>,
    /// My Issues and All Issues.
    pub views: Vec<SidebarItem>,
    /// The saved projects.
    pub projects: Vec<SidebarItem>,
    /// True if any issue is saved, also if this view has none. Then a problem never replaces the view.
    pub has_saved: bool,
    /// What to say when there are no rows.
    pub empty: Option<EmptyState>,
    /// A problem, if one should show. It never hides rows.
    pub attention: Option<Attention>,
    /// When the shown issues were saved, if a problem makes that worth saying.
    pub stale_text: Option<String>,
}

/// What `build` makes of one layout.
pub struct Layouted {
    /// The rows that show.
    pub rows: Vec<ViewRow>,
    /// Every ID that can open.
    pub closeable: Vec<String>,
    /// Where the selected issue went if its row is hidden by a closed parent or group.
    pub anchor: Option<String>,
}

/// The issues of a view are the ones that match it. Context issues never match.
pub(crate) fn matches(loaded: &Loaded, node: &Node, view: &str) -> bool {
    if node.is_context {
        return false;
    }
    match view {
        "mine" => {
            loaded.account_id.is_some()
                && node.assignee_id.as_deref() == loaded.account_id.as_deref()
        }
        "all" => true,
        other => other
            .strip_prefix("project:")
            .is_some_and(|id| node.project_id.as_deref() == Some(id)),
    }
}

fn sidebar(view: String, title: String, count: usize) -> SidebarItem {
    let count_text = count.to_string();
    SidebarItem {
        name: format!("{title}, {}", text::issues(count)),
        view,
        title,
        count_text,
    }
}

/// The view that a request reads: an unknown one reads as `mine`.
fn resolve_view(loaded: &Loaded, requested: &str) -> String {
    let known = requested == "mine"
        || requested == "all"
        || requested
            .strip_prefix("project:")
            .is_some_and(|id| loaded.projects.iter().any(|p| p.id == id));
    if known {
        requested.to_owned()
    } else {
        "mine".to_owned()
    }
}

/// Which issues the view holds, before any filter.
fn view_members(loaded: &Loaded, view: &str) -> Vec<bool> {
    loaded
        .nodes
        .iter()
        .map(|n| matches(loaded, n, view))
        .collect()
}

/// What the filters need to know about one issue.
pub(crate) fn facts<'a>(node: &'a Node, block: &blocks::Block) -> Facts<'a> {
    Facts {
        blocks: block.flags(),
        status: status::group_id(
            node.status_category.as_deref(),
            Some(&text::status_name(node)),
        ),
        assignee: node.assignee_id.as_deref(),
        labels: &node.labels,
        versions: node
            .versions
            .as_ref()
            .map(|list| list.iter().map(|v| v.id.as_str()).collect()),
        epics: None,
        done: node
            .status_category
            .as_deref()
            .map(|category| category == crate::blockers::DONE_CATEGORY),
        level: node.type_level,
    }
}

/// Builds the answer from loaded data. Pure: `year` is the current year, for dates, and `today`
/// places the due dates.
pub fn build(loaded: &Loaded, query: &ViewQuery, year: i32, today: Day) -> ViewRead {
    let view = resolve_view(loaded, &query.view);
    let members = view_members(loaded, &view);
    let count = members.iter().filter(|&&yes| yes).count();
    // The issues that show: the view's, and among them the ones that pass every filter. The tree
    // keeps the parents of a match (dimmed), and counts only matches.
    // The list offers only the types of `KINDS`: a saved type that it does not offer (the timeline's epic) never filters here.
    let list_filters = query.filters.only(&filter::KINDS);
    let filtered = list_filters.is_active();
    let in_view: Vec<bool> = if filtered {
        loaded
            .nodes
            .iter()
            .zip(&members)
            .enumerate()
            .map(|(at, (node, &member))| {
                member && filter::matches(&list_filters, &facts(node, loaded.block(at)))
            })
            .collect()
    } else {
        members.clone()
    };
    let matched = in_view.iter().filter(|&&yes| yes).count();
    // While a filter is on, the saved closed rows are ignored (every match shows) and only the
    // rows closed during the filter count. See `ViewQuery::filter_closed`.
    let closed: HashSet<&str> = if filtered {
        query.filter_closed.iter().map(String::as_str).collect()
    } else {
        query.closed.iter().map(String::as_str).collect()
    };
    let ctx = text::Ctx { year };
    let order = sort::ranks(&loaded.nodes, query.sort, query.reverse);
    let layouted = match query.layout {
        Layout::Tree => tree::layout(
            loaded,
            &in_view,
            &closed,
            query.selected.as_deref().map(select::issue_of),
            &ctx,
            &order,
        ),
        Layout::Status => grouped::layout(
            loaded,
            &in_view,
            &closed,
            query.selected.as_deref(),
            &ctx,
            &order,
            &grouped::Grouping {
                by: query.group,
                members: &members,
                today,
            },
        ),
    };
    let selected_id = select::pick(
        &layouted.rows,
        query.selected.as_deref(),
        layouted.anchor.as_deref(),
        query.selected_index,
    );
    // Counts for the sidebar, in one pass.
    let mut per_project: HashMap<&str, usize> = HashMap::new();
    let (mut mine, mut all) = (0, 0);
    for node in loaded.nodes.iter().filter(|n| !n.is_context) {
        all += 1;
        if matches(loaded, node, "mine") {
            mine += 1;
        }
        if let Some(id) = node.project_id.as_deref() {
            *per_project.entry(id).or_default() += 1;
        }
    }
    let title = match view.as_str() {
        "mine" => "My Issues".to_owned(),
        "all" => "All Issues".to_owned(),
        other => loaded
            .projects
            .iter()
            .find(|p| Some(p.id.as_str()) == other.strip_prefix("project:"))
            .map(|p| p.name.clone().unwrap_or_else(|| p.key.clone()))
            .unwrap_or_default(),
    };
    let empty = if layouted.rows.is_empty() {
        Some(if filtered && count > 0 {
            EmptyState {
                text: "No issues match these filters".to_owned(),
                action: EmptyAction::ClearFilters,
            }
        } else if view == "mine" && loaded.account_id.is_none() {
            EmptyState {
                text: "No account is saved yet. Run a sync to find your issues.".to_owned(),
                action: EmptyAction::Sync,
            }
        } else if all == 0 {
            EmptyState {
                text: "No issues are saved yet. Run a sync to load them from Jira.".to_owned(),
                action: EmptyAction::Sync,
            }
        } else {
            EmptyState {
                text: "No issues in this view.".to_owned(),
                action: EmptyAction::AllIssues,
            }
        })
    } else {
        None
    };
    ViewRead {
        revision: u32::try_from(loaded.revision).unwrap_or(u32::MAX),
        count_text: if filtered {
            format!("{matched} of {}", text::issues(count))
        } else {
            text::issues(count)
        },
        filtered,
        sort: sort::info(query.sort, query.reverse),
        group: groups::info(query.group),
        day_ends_in_ms: None,
        filters: choices::info(loaded, &members, &list_filters),
        view,
        layout: query.layout,
        title,
        rows: layouted.rows,
        selected_id,
        closeable: layouted.closeable,
        views: vec![
            sidebar("mine".to_owned(), "My Issues".to_owned(), mine),
            sidebar("all".to_owned(), "All Issues".to_owned(), all),
        ],
        projects: loaded
            .projects
            .iter()
            .map(|p| {
                let n = per_project.get(p.id.as_str()).copied().unwrap_or(0);
                sidebar(
                    format!("project:{}", p.id),
                    p.name.clone().unwrap_or_else(|| p.key.clone()),
                    n,
                )
            })
            .collect(),
        has_saved: all > 0,
        empty,
        attention: None,
        stale_text: None,
    }
}

/// The choices of one filter type, from the saved issues of the view (no filter applied).
pub fn build_choices(loaded: &Loaded, query: &ChoicesQuery) -> ChoiceList {
    let view = resolve_view(loaded, &query.view);
    choices::list(loaded, &view_members(loaded, &view), query)
}

/// Reads the saved issues and builds the choices, in one read transaction.
pub fn read_choices(store: &Store, query: &ChoicesQuery) -> Result<ChoiceList, StoreError> {
    let loaded = load::load(store)?;
    Ok(build_choices(&loaded, query))
}

/// Reads the saved issues and builds the view, in one read transaction.
///
/// `shown` gives the time and the zone for `stale_text`, which says when the issues were saved in
/// local time that people can read (the saved time stays in UTC).
pub fn read_view(
    store: &Store,
    query: &ViewQuery,
    year: i32,
    shown: &crate::sync::clock::Shown,
) -> Result<ViewRead, StoreError> {
    let loaded = load::load(store)?;
    let times = Times {
        now: shown.now,
        zone: shown.zone.clone(),
    };
    let mut read = build(&loaded, query, year, times.today());
    if query.layout == Layout::Status && query.group == GroupBy::Due {
        read.day_ends_in_ms = Some(ms_left(&times));
    }
    read.stale_text = loaded.last_started_at.as_deref().map(|at| {
        format!(
            "Showing the issues saved at {}.",
            crate::sync::clock::readable_stamp(at, shown)
        )
    });
    Ok(read)
}

/// What a read says when the store cannot be used: no rows, and the problem.
pub fn failed(query: &ViewQuery, problem: Problem) -> ViewRead {
    let loaded = Loaded::default();
    let first = Day {
        year: 2000,
        month: 1,
        day: 1,
    };
    let mut read = build(&loaded, query, 2000, first);
    read.attention = Some(attention::of(problem));
    read
}
