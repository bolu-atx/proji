//! The status layout: one flat list, grouped by status name AND category.
//!
//! Groups go to do, in progress, done, unknown, then by name. Two statuses with the same name and
//! another category are two groups. Context issues are not shown and not counted. Inside a group
//! the issues follow the list's sort (oldest first by default). Each issue row shows its parent's key.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::views::load::Loaded;
use crate::views::text::{self, Ctx, Parts};
use crate::views::{Layouted, RowKind, StatusKind, ViewRow};

/// The ID of a group.
pub fn group_id(category: Option<&str>, name: Option<&str>) -> String {
    format!(
        "status:{}:{}",
        category.unwrap_or("unknown"),
        name.unwrap_or("No status")
    )
}

pub(crate) fn rank(kind: StatusKind) -> u8 {
    match kind {
        StatusKind::Todo => 0,
        StatusKind::Progress => 1,
        StatusKind::Done => 2,
        StatusKind::Unknown => 3,
    }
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
) -> Layouted {
    let nodes = &loaded.nodes;
    let mut by_rank: Vec<usize> = (0..nodes.len()).filter(|&i| in_view[i]).collect();
    by_rank.sort_by_key(|&i| order[i]);
    let keys: HashMap<&str, &str> = nodes
        .iter()
        .map(|n| (n.id.as_str(), n.key.as_str()))
        .collect();

    // (icon order, lower-case name, name, category) puts the groups in order.
    let mut groups: BTreeMap<(u8, String, String, String), Vec<usize>> = BTreeMap::new();
    for i in by_rank {
        let n = &nodes[i];
        let kind = text::status_kind(n.status_category.as_deref());
        let name = text::status_name(n);
        let category = n
            .status_category
            .clone()
            .unwrap_or_else(|| "unknown".to_owned());
        groups
            .entry((rank(kind), name.to_lowercase(), name, category))
            .or_default()
            .push(i);
    }

    let mut rows = Vec::new();
    let mut closeable = Vec::new();
    let mut anchor = None;
    for ((_, _, name, category), members) in groups {
        let id = group_id(Some(&category), Some(&name));
        let kind = text::status_kind(Some(&category));
        let open = !closed.contains(id.as_str());
        let count = members.len();
        rows.push(ViewRow {
            id: id.clone(),
            kind: RowKind::Group,
            level: 1,
            indent: 0,
            level_text: None,
            can_open: true,
            open,
            parent_row: None,
            first_child: if open {
                members.first().map(|&i| nodes[i].id.clone())
            } else {
                None
            },
            key: String::new(),
            title: name.clone(),
            status_kind: kind,
            status_name: name.clone(),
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
            name: format!(
                "{name}, {}, {}",
                text::issues(count),
                if open { "expanded" } else { "collapsed" }
            ),
        });
        closeable.push(id.clone());
        for &i in &members {
            let node = &nodes[i];
            if !open && selected == Some(node.id.as_str()) {
                anchor = Some(id.clone());
            }
            if !open {
                continue;
            }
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
            row.parent_row = Some(id.clone());
            row.list_parent = (!parent_key.is_empty()).then(|| parent_key.to_owned());
            rows.push(row);
        }
    }
    Layouted {
        rows,
        closeable,
        anchor,
    }
}
