//! Which groups the grouped list has and which of them an issue is in (story 7.5). Pure.
//!
//! - **Status:** by status name AND category: to do, in progress, done, unknown, then by name.
//! - **Assignee and reporter:** the signed-in person first, then A to Z, then nobody.
//! - **Epic:** A to Z, then "No epic", with the epic rules of story 5.2 (`epic.rs`): an epic is in
//!   its own group, and an issue under two epics is in the nearest one.
//! - **Due date:** overdue, today, the next 7 days, later, then the done issues whose day is past
//!   (a done issue is never overdue), then no date.
//! - **Label:** A to Z, then "No label". An issue is in the group of each of its labels.
//!
//! A person, epic, date or label that is not known has its own group, after all others. It is never
//! nobody, no epic, no date or no label.

use nsh_core::prelude::*;

use crate::day::Day;
use crate::issue::unknown;
use crate::views::epic::{EpicIndex, Mode};
use crate::views::load::{Loaded, Node};
use crate::views::{StatusKind, status, text};

/// What the grouped list groups by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum GroupBy {
    /// The status.
    Status,
    /// The assignee.
    Assignee,
    /// The reporter.
    Reporter,
    /// The epic.
    Epic,
    /// The due date.
    Due,
    /// Each label.
    Label,
}

/// Every grouping, in the order the menu shows them.
pub const KINDS: [GroupBy; 6] = [
    GroupBy::Status,
    GroupBy::Assignee,
    GroupBy::Reporter,
    GroupBy::Epic,
    GroupBy::Due,
    GroupBy::Label,
];

/// The name of a grouping.
pub fn name(by: GroupBy) -> &'static str {
    match by {
        GroupBy::Status => "Status",
        GroupBy::Assignee => "Assignee",
        GroupBy::Reporter => "Reporter",
        GroupBy::Epic => "Epic",
        GroupBy::Due => "Due date",
        GroupBy::Label => "Label",
    }
}

/// One grouping the menu offers.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct GroupOption {
    /// The grouping.
    pub by: GroupBy,
    /// Its name, such as `Assignee`.
    pub text: String,
}

/// The grouping that the grouped list has now, and the ones it offers.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct GroupInfo {
    /// The grouping of the rows on screen (in the tree: the one the grouped list will have).
    pub by: GroupBy,
    /// `Grouped by assignee`.
    pub text: String,
    /// Every grouping.
    pub options: Vec<GroupOption>,
}

/// The grouping information for a read.
pub fn info(by: GroupBy) -> GroupInfo {
    GroupInfo {
        by,
        text: format!("Grouped by {}", name(by).to_lowercase()),
        options: KINDS
            .iter()
            .map(|&by| GroupOption {
                by,
                text: name(by).to_owned(),
            })
            .collect(),
    }
}

/// One group.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Group {
    /// Its place: the rank, then the title in lower case, the title and the ID.
    pub order: (u8, String),
    /// The header.
    pub title: String,
    /// It never changes: closed groups are remembered by it.
    pub id: String,
}

impl Group {
    fn new(rank: u8, id: String, title: impl Into<String>) -> Group {
        let title = title.into();
        Group {
            order: (rank, title.to_lowercase()),
            title,
            id,
        }
    }
}

/// What grouping needs besides the issues.
pub struct Context<'a> {
    /// The saved issues.
    pub loaded: &'a Loaded,
    /// The epics, if the grouping is by epic.
    pub epics: Option<EpicIndex>,
    /// Today in this Mac's time zone.
    pub today: Day,
}

/// The icon of a group header: only a status group has one.
pub fn icon(by: GroupBy, node: &Node) -> Option<StatusKind> {
    (by == GroupBy::Status).then(|| text::status_kind(node.status_category.as_deref()))
}

/// The groups of the issue at `at`: one, or one for each label.
pub fn of(by: GroupBy, context: &Context<'_>, at: usize) -> Vec<Group> {
    let node = &context.loaded.nodes[at];
    match by {
        GroupBy::Status => vec![by_status(node)],
        GroupBy::Assignee => vec![assignee(
            context.loaded.account_id.as_deref(),
            node.assignee_id.as_deref(),
            node.assignee_name.as_deref(),
            node.unknown & unknown::ASSIGNEE != 0,
        )],
        GroupBy::Reporter => vec![by_person(
            context.loaded.account_id.as_deref(),
            &Person {
                kind: "reporter",
                id: node.reporter_id.as_deref(),
                name: node.reporter_name.as_deref(),
                unknown: node.unknown & unknown::REPORTER != 0,
                nobody: "No reporter",
                not_known: "Reporter unknown",
            },
        )],
        GroupBy::Epic => vec![by_epic(context, at)],
        GroupBy::Due => vec![by_due(node, context.today)],
        GroupBy::Label => by_label(node),
    }
}

/// The group of an assignee. Planning uses it too (story 7.6). `me` is the signed-in account.
pub fn assignee(me: Option<&str>, id: Option<&str>, name: Option<&str>, not_known: bool) -> Group {
    by_person(
        me,
        &Person {
            kind: "assignee",
            id,
            name,
            unknown: not_known,
            nobody: "Unassigned",
            not_known: "Assignee unknown",
        },
    )
}

fn by_status(node: &Node) -> Group {
    let name = text::status_name(node);
    let category = node.status_category.as_deref().unwrap_or("unknown");
    let rank = status::rank(text::status_kind(Some(category)));
    Group::new(rank, status::group_id(Some(category), Some(&name)), name)
}

/// The assignee or the reporter of one issue, and the words for it.
struct Person<'a> {
    kind: &'static str,
    id: Option<&'a str>,
    name: Option<&'a str>,
    unknown: bool,
    nobody: &'static str,
    not_known: &'static str,
}

fn by_person(me: Option<&str>, person: &Person<'_>) -> Group {
    let kind = person.kind;
    let unknown = || Group::new(3, format!("group:{kind}:unknown"), person.not_known);
    if person.unknown {
        return unknown();
    }
    match (person.id, person.name) {
        (None, None) => Group::new(2, format!("group:{kind}:none"), person.nobody),
        // An account with no name cannot be placed from A to Z.
        (_, None) => unknown(),
        (id, Some(name)) => {
            let mine = id.is_some() && id == me;
            let key = id.map_or_else(|| format!("name:{name}"), |id| format!("id:{id}"));
            Group::new(u8::from(!mine), format!("group:{kind}:{key}"), name)
        }
    }
}

fn by_epic(context: &Context<'_>, at: usize) -> Group {
    let Some(index) = &context.epics else {
        return Group::new(2, "group:epic:unknown".to_owned(), "Epic unknown");
    };
    let top = index.mode == Mode::TopLevel;
    match index.epics[at].as_deref() {
        None if top => Group::new(
            2,
            "group:epic:unknown".to_owned(),
            "Top-level parent unknown",
        ),
        None => Group::new(2, "group:epic:unknown".to_owned(), "Epic unknown"),
        Some([]) if top => Group::new(1, "group:epic:none".to_owned(), "No top-level parent"),
        Some([]) => Group::new(1, "group:epic:none".to_owned(), "No epic"),
        // The first one is the nearest.
        Some([epic, ..]) => {
            let epic = &context.loaded.nodes[*epic];
            Group::new(
                0,
                format!("group:epic:id:{}", epic.id),
                format!("{} ({})", epic.summary, epic.key),
            )
        }
    }
}

fn by_due(node: &Node, today: Day) -> Group {
    let group = |rank: u8, key: &str, title: &str| {
        // The titles are not in the order of the alphabet: the rank alone places them.
        Group {
            order: (rank, String::new()),
            title: title.to_owned(),
            id: format!("group:due:{key}"),
        }
    };
    let unknown = group(6, "unknown", "Due date unknown");
    if node.unknown & unknown::DUE != 0 {
        return unknown;
    }
    let Some(text) = node.due.as_deref() else {
        return group(5, "none", "No due date");
    };
    let Some(day) = text.get(..10).and_then(Day::parse) else {
        return unknown;
    };
    let done = node.status_category.as_deref() == Some("done");
    match day.days() - today.days() {
        before if before < 0 && done => group(4, "past", "Done, past due date"),
        before if before < 0 => group(0, "overdue", "Overdue"),
        0 => group(1, "today", "Due today"),
        1..=7 => group(2, "week", "Next 7 days"),
        _ => group(3, "later", "Later"),
    }
}

fn by_label(node: &Node) -> Vec<Group> {
    let mut labels: Vec<&str> = node.labels.iter().map(String::as_str).collect();
    labels.sort_unstable();
    labels.dedup();
    let mut groups: Vec<Group> = labels
        .iter()
        .map(|label| Group::new(0, format!("group:label:name:{label}"), *label))
        .collect();
    if node.unknown & unknown::LABELS != 0 {
        groups.push(Group::new(
            2,
            "group:label:unknown".to_owned(),
            "Labels unknown",
        ));
    } else if groups.is_empty() {
        groups.push(Group::new(1, "group:label:none".to_owned(), "No label"));
    }
    groups
}
