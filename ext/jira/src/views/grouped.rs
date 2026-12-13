//! The grouped layout: one flat list under group headers (stories 2.5 and 7.5).
//!
//! `groups.rs` says which groups an issue is in and their order. Context issues are not shown and not
//! counted. Inside a group the issues follow the list's sort (oldest first by default). Each issue row
//! shows its parent's key. Grouped by label an issue can show in several groups: each of those rows
//! has its own ID (`select::LABEL_ROW`), and the issue still counts once in the view.
//!
//! A group is its ID: two issues that name one account differently (a rename that only one of them
//! was read with) are in one group, with the name of the copy that changed last.

use std::collections::{HashMap, HashSet};

use crate::day::Day;
use crate::views::groups::{self, GroupBy};
use crate::views::load::Loaded;
use crate::views::text::{self, Ctx, Parts};
use crate::views::{Layouted, RowKind, StatusKind, ViewRow, epic, select};

/// What the grouped layout needs besides the issues that show.
pub struct Grouping<'a> {
    /// What to group by.
    pub by: GroupBy,
    /// The issues of the view, before any filter: they decide what an epic is.
    pub members: &'a [bool],
    /// Today in this Mac's time zone.
    pub today: Day,
}

/// Builds the rows. `order` is each issue's place in the list's sort (`sort::ranks`): the issues
/// of a group follow it. The groups keep their own order.
pub fn layout(
    loaded: &Loaded,
    in_view: &[bool],
    closed: &HashSet<&str>,
    selected: Option<&str>,
    ctx: &Ctx,
    order: &[usize],
    grouping: &Grouping<'_>,
) -> Layouted {
    let by = grouping.by;
    let nodes = &loaded.nodes;
    let mut by_rank: Vec<usize> = (0..nodes.len()).filter(|&i| in_view[i]).collect();
    by_rank.sort_by_key(|&i| order[i]);
    let keys: HashMap<&str, &str> = nodes
        .iter()
        .map(|n| (n.id.as_str(), n.key.as_str()))
        .collect();
    let context = groups::Context {
        loaded,
        epics: (by == GroupBy::Epic).then(|| epic::index(loaded, grouping.members)),
        today: grouping.today,
    };

    // By ID: the group, the change time of the issue that named it, and its issues in order.
    let mut by_id: HashMap<String, (groups::Group, Option<&str>, Vec<usize>)> = HashMap::new();
    for i in by_rank {
        let updated = nodes[i].updated.as_deref();
        for group in groups::of(by, &context, i) {
            let (named, newest, members) = by_id
                .entry(group.id.clone())
                .or_insert_with(|| (group.clone(), updated, Vec::new()));
            if updated > *newest {
                (*named, *newest) = (group, updated);
            }
            members.push(i);
        }
    }
    let mut found: Vec<(groups::Group, Vec<usize>)> = by_id
        .into_values()
        .map(|(group, _, members)| (group, members))
        .collect();
    found.sort_by(|(a, _), (b, _)| a.cmp(b));

    let mut rows = Vec::new();
    let mut closeable = Vec::new();
    // The closed group that holds the selected row itself, and the first closed group that holds a
    // row of its issue.
    let mut own = None;
    let mut hiding = None;
    // True once a row of the selected issue shows.
    let mut visible = false;
    let issue = selected.map(select::issue_of);
    for (group, members) in found {
        let id = group.id;
        let open = !closed.contains(id.as_str());
        let row_id = |i: usize| {
            if by == GroupBy::Label {
                format!("{}{}:{id}", select::LABEL_ROW, nodes[i].id)
            } else {
                nodes[i].id.clone()
            }
        };
        let count = members.len();
        // Only a status group has a status icon.
        let kind = members.first().and_then(|&i| groups::icon(by, &nodes[i]));
        rows.push(ViewRow {
            id: id.clone(),
            issue_id: String::new(),
            kind: RowKind::Group,
            level: 1,
            indent: 0,
            level_text: None,
            can_open: true,
            open,
            parent_row: None,
            first_child: if open {
                members.first().map(|&i| row_id(i))
            } else {
                None
            },
            key: String::new(),
            title: group.title.clone(),
            icon: kind.is_some(),
            status_kind: kind.unwrap_or(StatusKind::Unknown),
            status_name: if kind.is_some() {
                group.title.clone()
            } else {
                String::new()
            },
            labels: Vec::new(),
            labels_note: String::new(),
            assignee_text: String::new(),
            assignee_spoken: String::new(),
            due_column: String::new(),
            due_spoken: String::new(),
            labels_text: String::new(),
            date_text: String::new(),
            updated_text: String::new(),
            due_text: String::new(),
            parent_key: String::new(),
            list_parent: None,
            count_text: Some(count.to_string()),
            count_tip: None,
            dimmed: false,
            warning: None,
            blocked: None,
            blocked_unknown: None,
            blocking: None,
            below_blocked: None,
            pulls: None,
            name: format!(
                "{}, {}, {}",
                group.title,
                text::issues(count),
                if open { "expanded" } else { "collapsed" }
            ),
        });
        closeable.push(id.clone());
        for &i in &members {
            let node = &nodes[i];
            let this = row_id(i);
            if !open {
                if selected == Some(this.as_str()) {
                    own = Some(id.clone());
                }
                if issue == Some(node.id.as_str()) {
                    hiding.get_or_insert_with(|| id.clone());
                }
                continue;
            }
            visible |= issue == Some(node.id.as_str());
            let parent_key = node
                .parent_id
                .as_deref()
                .and_then(|p| keys.get(p).copied())
                .unwrap_or_default();
            let parts = Parts {
                dimmed: false,
                warning: None,
                count_tip: None,
                parent_key,
                block: loaded.block(i),
            };
            let mut row = text::issue_row(node, ctx, &parts, None);
            row.id = this;
            row.parent_row = Some(id.clone());
            row.list_parent = (!parent_key.is_empty()).then(|| parent_key.to_owned());
            rows.push(row);
        }
    }
    Layouted {
        rows,
        closeable,
        // A row of the label grouping that is now closed goes to its own group, also when the
        // issue shows elsewhere. Else a closed group matters only if no row of the issue shows.
        anchor: match own {
            Some(group) if selected != issue => Some(group),
            _ if !visible => hiding,
            _ => None,
        },
    }
}
