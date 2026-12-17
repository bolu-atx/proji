//! The choices of each filter type, and the words about active filters (story 4.3).
//!
//! The choices come from the SAVED issues of the current view, and they ignore every filter, so a
//! person can add a second choice to a type and see what else exists. Each has a count of the
//! issues in the view. A chosen ID that is no longer a choice is still listed, marked "no longer
//! available", so that it can be removed. It matches nothing. All words here are Rust's.

use std::collections::HashMap;

use nsh_core::prelude::*;

use crate::views::epic::{self, EpicIndex};
use crate::views::filter::{
    BLOCKED, BLOCKING, DONE, FilterKind, Filters, KINDS, MAP_KINDS, NONE, OPEN, TIMELINE_KINDS,
    UNKNOWN,
};
use crate::views::load::{Loaded, Node};
use crate::views::{status, text};

/// The most choices one answer holds. A longer list says so and the search narrows it.
pub const MAX_CHOICES: usize = 300;

/// What TSX asks for when a person opens one type.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct ChoicesQuery {
    /// The view: `mine`, `all` or `project:<ID>`. An unknown view reads as `mine`.
    pub view: String,
    /// The type.
    pub kind: FilterKind,
    /// The IDs chosen for this type now.
    pub selected: Vec<String>,
    /// The search text. Empty lists everything.
    pub text: String,
}

/// One value that a person can choose.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct Choice {
    /// The ID that the filter saves.
    pub id: String,
    /// What the row shows.
    pub text: String,
    /// A second line: the project of a version, the category of a status.
    pub detail: Option<String>,
    /// How many issues of the view have it.
    pub count: u32,
    /// The count, ready to show.
    pub count_text: String,
    /// True for "Unassigned", "No label" and "No version".
    pub none: bool,
    /// True if it is chosen now.
    pub selected: bool,
    /// True if it is chosen and no issue of the view has it any more.
    pub missing: bool,
    /// The name a screen reader says. It does not say whether the row is checked.
    pub name: String,
}

/// The choices of one type.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct ChoiceList {
    /// The revision of the saved data these choices come from.
    pub revision: u32,
    /// The type.
    pub kind: FilterKind,
    /// The title of the type, such as `Status`.
    pub title: String,
    /// The placeholder of the search field.
    pub placeholder: String,
    /// The choices, sorted. At most [`MAX_CHOICES`], and every chosen one.
    pub choices: Vec<Choice>,
    /// How many choices match the search, before the cut.
    pub total: u32,
    /// Set if the list was cut: how to see the rest.
    pub cut_text: Option<String>,
    /// What to say when no choice shows.
    pub empty_text: String,
    /// A note about the list, such as why it holds top-level parents and not epics.
    pub note: Option<String>,
}

/// One chosen value, for the row of active filters above the list.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct ActiveFilter {
    /// The type.
    pub kind: FilterKind,
    /// The ID to remove.
    pub id: String,
    /// What the chip shows, such as `Status: In Progress`.
    pub text: String,
    /// True if no issue of the view has this value any more.
    pub missing: bool,
    /// The name a screen reader says for the remove button.
    pub name: String,
}

/// One type in the first step of the filter menu.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct KindInfo {
    /// The type.
    pub kind: FilterKind,
    /// Its title.
    pub title: String,
    /// How many values are chosen.
    pub chosen: u32,
    /// What the row shows after the title, such as `2 chosen`. Empty if none.
    pub chosen_text: String,
    /// The name a screen reader says.
    pub name: String,
}

/// The filter state of a read: what is on, and the words for it.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct FilterInfo {
    /// True if at least one value is chosen.
    pub active: bool,
    /// The chosen values, by type.
    pub chips: Vec<ActiveFilter>,
    /// The types.
    pub kinds: Vec<KindInfo>,
    /// The words of the clear action.
    pub clear_text: String,
}

/// The title of a type. `epic` says what the epic type is in this view.
pub fn title(kind: FilterKind, epic: epic::Mode) -> &'static str {
    match kind {
        FilterKind::Status => "Status",
        FilterKind::Assignee => "Assignee",
        FilterKind::Label => "Label",
        FilterKind::Version => "Version",
        FilterKind::Epic => epic::kind_title(epic),
        FilterKind::Blocked => "Blocked",
        FilterKind::Progress => "Progress",
        FilterKind::Level => "Level",
    }
}

fn placeholder(kind: FilterKind, epic: epic::Mode) -> &'static str {
    match kind {
        FilterKind::Status => "Search statuses",
        FilterKind::Assignee => "Search people",
        FilterKind::Label => "Search labels",
        FilterKind::Version => "Search versions",
        FilterKind::Epic => match epic {
            epic::Mode::Levels => "Search epics",
            epic::Mode::TopLevel => "Search top-level parents",
        },
        FilterKind::Blocked => "Search blocked states",
        FilterKind::Progress => "Search progress",
        FilterKind::Level => "Search levels",
    }
}

/// One value with its count, before the answer is made.
struct Entry {
    id: String,
    text: String,
    detail: Option<String>,
    count: usize,
    none: bool,
    /// The place in the list: none first, then the type's own order.
    order: (u8, u8, String, String, String),
}

fn category_text(category: Option<&str>) -> Option<String> {
    match category {
        Some("new") => Some("To do".to_owned()),
        Some("indeterminate") => Some("In progress".to_owned()),
        Some("done") => Some("Done".to_owned()),
        _ => None,
    }
}

/// Counts one issue for an entry of the table, making the entry if it is new. A version that shows
/// in issues of two projects keeps the first project key in sort order, so the answer does not
/// depend on the order of the issues.
fn bump(
    table: &mut HashMap<String, Entry>,
    id: String,
    make: impl FnOnce() -> Entry,
    detail: Option<&str>,
) {
    let entry = table.entry(id).or_insert_with(make);
    entry.count += 1;
    // A version that shows in two projects' issues keeps the first project key (sorted).
    if let (Some(new), Some(old)) = (detail, entry.detail.as_deref())
        && new < old
    {
        entry.detail = Some(new.to_owned());
    }
}

/// The three choices of the Blocked type: ID, text, detail. Their order is the menu's order.
const BLOCKED_CHOICES: [(&str, &str, &str); 3] = [
    (BLOCKED, "Blocked", "Has an open blocker"),
    (BLOCKING, "Blocking", "Blocks unfinished work"),
    (UNKNOWN, "Unknown", "Blocked state is not known"),
];

/// One choice of the Blocked type, with a count of 0. They always show, also with no issue.
fn blocked_entry(place: usize) -> Entry {
    let (id, text, detail) = BLOCKED_CHOICES[place];
    Entry {
        id: id.to_owned(),
        text: text.to_owned(),
        detail: Some(detail.to_owned()),
        count: 0,
        none: false,
        order: (
            1,
            u8::try_from(place).unwrap_or(u8::MAX),
            String::new(),
            String::new(),
            String::new(),
        ),
    }
}

/// The two choices of the progress type: ID and text. Their order is the menu's order.
const PROGRESS_CHOICES: [(&str, &str); 2] = [(OPEN, "Not done"), (DONE, "Done")];

/// One choice of the progress type, with a count of 0. Both always show.
fn progress_entry(place: usize) -> Entry {
    let (id, text) = PROGRESS_CHOICES[place];
    Entry {
        id: id.to_owned(),
        text: text.to_owned(),
        detail: None,
        count: 0,
        none: false,
        order: (
            1,
            u8::try_from(place).unwrap_or(u8::MAX),
            String::new(),
            String::new(),
            String::new(),
        ),
    }
}

/// The words for a hierarchy level: Jira's standard levels by name, any other by number.
fn level_text(level: i64) -> String {
    match level {
        1 => "Epics".to_owned(),
        0 => "Stories and tasks".to_owned(),
        -1 => "Subtasks".to_owned(),
        other => format!("Level {other}"),
    }
}

/// One choice of the level type. The highest level comes first.
fn level_entry(level: i64) -> Entry {
    let rank = u8::try_from((100 - level).clamp(0, 255)).unwrap_or(u8::MAX);
    Entry {
        id: format!("level:{level}"),
        text: level_text(level),
        detail: None,
        count: 0,
        none: false,
        order: (1, rank, String::new(), String::new(), String::new()),
    }
}

fn none_entry(text: &str) -> Entry {
    Entry {
        id: NONE.to_owned(),
        text: text.to_owned(),
        detail: None,
        count: 0,
        none: true,
        order: (0, 0, String::new(), String::new(), String::new()),
    }
}

/// The values of one type among the issues of the view (the filters are not applied).
fn entries(loaded: &Loaded, in_view: &[bool], kind: FilterKind) -> Vec<Entry> {
    let mut table: HashMap<String, Entry> = HashMap::new();
    let epics = (kind == FilterKind::Epic).then(|| epic::index(loaded, in_view));
    let nodes = loaded
        .nodes
        .iter()
        .zip(in_view)
        .enumerate()
        .filter(|(_, (_, yes))| **yes);
    for (at, (node, _)) in nodes {
        match kind {
            FilterKind::Epic => {
                if let Some(index) = &epics {
                    epic_entry(&mut table, loaded, index, at);
                }
            }
            FilterKind::Blocked => {
                let flags = loaded.block(at).flags();
                for (place, has) in [flags.blocked, flags.blocking, flags.unknown]
                    .into_iter()
                    .enumerate()
                {
                    if has {
                        bump(
                            &mut table,
                            BLOCKED_CHOICES[place].0.to_owned(),
                            || blocked_entry(place),
                            None,
                        );
                    }
                }
            }
            FilterKind::Progress => {
                if let Some(category) = node.status_category.as_deref() {
                    let place = usize::from(category == crate::blockers::DONE_CATEGORY);
                    bump(
                        &mut table,
                        PROGRESS_CHOICES[place].0.to_owned(),
                        || progress_entry(place),
                        None,
                    );
                }
            }
            FilterKind::Level => {
                if let Some(level) = node.type_level {
                    bump(
                        &mut table,
                        format!("level:{level}"),
                        || level_entry(level),
                        None,
                    );
                }
            }
            FilterKind::Status => status_entry(&mut table, node),
            FilterKind::Assignee => match node.assignee_id.as_deref() {
                Some(id) => {
                    let name = node
                        .assignee_name
                        .clone()
                        .unwrap_or_else(|| "Unnamed person".to_owned());
                    bump(
                        &mut table,
                        format!("user:{id}"),
                        || Entry {
                            id: format!("user:{id}"),
                            order: (1, 0, name.to_lowercase(), name.clone(), id.to_owned()),
                            text: name.clone(),
                            detail: None,
                            count: 0,
                            none: false,
                        },
                        None,
                    );
                }
                None => bump(
                    &mut table,
                    NONE.to_owned(),
                    || none_entry("Unassigned"),
                    None,
                ),
            },
            FilterKind::Label => {
                if node.labels.is_empty() {
                    bump(&mut table, NONE.to_owned(), || none_entry("No label"), None);
                }
                let mut seen: Vec<&str> = Vec::new();
                for label in &node.labels {
                    if seen.contains(&label.as_str()) {
                        continue; // one issue counts once for a label
                    }
                    seen.push(label);
                    bump(
                        &mut table,
                        format!("label:{label}"),
                        || Entry {
                            id: format!("label:{label}"),
                            text: label.clone(),
                            detail: None,
                            count: 0,
                            none: false,
                            order: (1, 0, label.to_lowercase(), label.clone(), String::new()),
                        },
                        None,
                    );
                }
            }
            FilterKind::Version => match &node.versions {
                // Never synced: it is not "No version" and it has no version.
                None => {}
                Some(list) if list.is_empty() => {
                    bump(
                        &mut table,
                        NONE.to_owned(),
                        || none_entry("No version"),
                        None,
                    );
                }
                Some(list) => {
                    for version in list {
                        let name = version
                            .name
                            .clone()
                            .unwrap_or_else(|| format!("Version {}", version.id));
                        let project = node.project_key.as_deref();
                        bump(
                            &mut table,
                            format!("version:{}", version.id),
                            || Entry {
                                id: format!("version:{}", version.id),
                                order: (
                                    1,
                                    0,
                                    format!(
                                        "{}\u{0}{}",
                                        project.unwrap_or_default().to_lowercase(),
                                        name.to_lowercase()
                                    ),
                                    name.clone(),
                                    version.id.clone(),
                                ),
                                text: name.clone(),
                                detail: project.map(str::to_owned),
                                count: 0,
                                none: false,
                            },
                            project,
                        );
                    }
                }
            },
        }
    }
    // "No assignee", "No label" and "No version" are always choices, also with a count of 0.
    let none_text = match kind {
        FilterKind::Assignee => Some("Unassigned"),
        FilterKind::Label => Some("No label"),
        FilterKind::Version => Some("No version"),
        FilterKind::Epic => Some(match epics.as_ref().map(|index| index.mode) {
            Some(epic::Mode::TopLevel) => "No top-level parent",
            _ => "No epic",
        }),
        FilterKind::Status | FilterKind::Blocked | FilterKind::Progress | FilterKind::Level => None,
    };
    if kind == FilterKind::Progress {
        for (place, (id, _)) in PROGRESS_CHOICES.iter().enumerate() {
            table
                .entry((*id).to_owned())
                .or_insert_with(|| progress_entry(place));
        }
    }
    if kind == FilterKind::Blocked {
        for (place, (id, _, _)) in BLOCKED_CHOICES.iter().enumerate() {
            table
                .entry((*id).to_owned())
                .or_insert_with(|| blocked_entry(place));
        }
    }
    if let Some(none_text) = none_text {
        table
            .entry(NONE.to_owned())
            .or_insert_with(|| none_entry(none_text));
    }
    let mut out: Vec<Entry> = table.into_values().collect();
    out.sort_by(|a, b| a.order.cmp(&b.order));
    out
}

/// Counts one issue for each epic it is in, or for "No epic" if it is known to be in none.
fn epic_entry(table: &mut HashMap<String, Entry>, loaded: &Loaded, index: &EpicIndex, at: usize) {
    match &index.epics[at] {
        None => {} // not known to be in no epic: it has no entry
        Some(list) if list.is_empty() => {
            let words = match index.mode {
                epic::Mode::Levels => "No epic",
                epic::Mode::TopLevel => "No top-level parent",
            };
            bump(table, NONE.to_owned(), || none_entry(words), None);
        }
        Some(list) => {
            for &found in list {
                let node = &loaded.nodes[found];
                let text = if node.summary.is_empty() {
                    node.key.clone()
                } else {
                    format!("{} {}", node.key, node.summary)
                };
                bump(
                    table,
                    format!("epic:{}", node.id),
                    || Entry {
                        id: format!("epic:{}", node.id),
                        order: (1, 0, key_order(&node.key), text.clone(), node.id.clone()),
                        text: text.clone(),
                        detail: None,
                        count: 0,
                        none: false,
                    },
                    None,
                );
            }
        }
    }
}

/// A sort key that puts `APP-9` before `APP-10`: the project key, then the number with leading zeros.
fn key_order(key: &str) -> String {
    match key.rsplit_once('-') {
        Some((project, number)) if number.bytes().all(|c| c.is_ascii_digit()) => {
            format!("{}\u{0}{number:0>12}", project.to_lowercase())
        }
        _ => key.to_lowercase(),
    }
}

fn status_entry(table: &mut HashMap<String, Entry>, node: &Node) {
    let name = text::status_name(node);
    let category = node.status_category.clone();
    let id = status::group_id(category.as_deref(), Some(&name));
    let rank = status::rank(text::status_kind(category.as_deref()));
    bump(
        table,
        id.clone(),
        || Entry {
            id,
            order: (
                1,
                rank,
                name.to_lowercase(),
                name.clone(),
                category.clone().unwrap_or_default(),
            ),
            detail: category_text(category.as_deref()),
            text: name,
            count: 0,
            none: false,
        },
        None,
    );
}

/// What a chosen ID says when no issue has it any more. It knows only the ID.
fn missing_text(kind: FilterKind, id: &str, mode: epic::Mode) -> String {
    match kind {
        FilterKind::Epic => match mode {
            epic::Mode::Levels => "Unknown epic".to_owned(),
            epic::Mode::TopLevel => "Unknown top-level parent".to_owned(),
        },
        FilterKind::Status => id.splitn(3, ':').nth(2).unwrap_or(id).to_owned(),
        FilterKind::Assignee => "Unknown person".to_owned(),
        FilterKind::Label => id.strip_prefix("label:").unwrap_or(id).to_owned(),
        FilterKind::Version => "Unknown version".to_owned(),
        FilterKind::Blocked | FilterKind::Progress => "Unknown choice".to_owned(),
        FilterKind::Level => "Unknown level".to_owned(),
    }
}

fn choice(entry: &Entry, selected: bool) -> Choice {
    let count = u32::try_from(entry.count).unwrap_or(u32::MAX);
    let count_text = text::issues(entry.count);
    let detail_part = entry
        .detail
        .as_ref()
        .map(|d| format!(" ({d})"))
        .unwrap_or_default();
    Choice {
        name: format!("{}{detail_part}, {count_text}", entry.text),
        id: entry.id.clone(),
        text: entry.text.clone(),
        detail: entry.detail.clone(),
        count,
        count_text,
        none: entry.none,
        selected,
        missing: false,
    }
}

fn missing_choice(kind: FilterKind, id: &str, mode: epic::Mode) -> Choice {
    let words = missing_text(kind, id, mode);
    Choice {
        name: format!("{words}, no longer available"),
        id: id.to_owned(),
        text: words,
        detail: Some("no longer available".to_owned()),
        count: 0,
        count_text: "no longer available".to_owned(),
        none: false,
        selected: true,
        missing: true,
    }
}

fn matches_search(needle: &str, text: &str, detail: Option<&str>) -> bool {
    needle.is_empty()
        || text.to_lowercase().contains(needle)
        || detail.is_some_and(|d| d.to_lowercase().contains(needle))
}

/// The choices of one type. `in_view` says which issues the view holds (no filter applied).
pub fn list(loaded: &Loaded, in_view: &[bool], query: &ChoicesQuery) -> ChoiceList {
    let needle = query.text.trim().to_lowercase();
    let mode = epic::mode_of(loaded, in_view);
    let found = entries(loaded, in_view, query.kind);
    let mut choices: Vec<Choice> = found
        .iter()
        .filter(|e| matches_search(&needle, &e.text, e.detail.as_deref()))
        .map(|e| choice(e, query.selected.contains(&e.id)))
        .collect();
    let mut seen: Vec<&str> = Vec::new();
    for id in &query.selected {
        if seen.contains(&id.as_str()) || found.iter().any(|e| &e.id == id) {
            continue;
        }
        seen.push(id);
        let missing = missing_choice(query.kind, id, mode);
        if matches_search(&needle, &missing.text, None) {
            choices.push(missing);
        }
    }
    let total = choices.len();
    let mut shown = 0;
    // The cut keeps every chosen value, so that it can always be removed.
    choices.retain(|c| {
        shown += 1;
        shown <= MAX_CHOICES || c.selected
    });
    let cut_text = (total > choices.len()).then(|| {
        format!(
            "Showing {} of {total}. Type to narrow the list.",
            choices.len()
        )
    });
    let empty_text = if needle.is_empty() {
        "No values in this view.".to_owned()
    } else {
        "No value matches the search.".to_owned()
    };
    ChoiceList {
        revision: u32::try_from(loaded.revision).unwrap_or(u32::MAX),
        kind: query.kind,
        title: title(query.kind, mode).to_owned(),
        placeholder: placeholder(query.kind, mode).to_owned(),
        note: (query.kind == FilterKind::Epic)
            .then(|| epic::note(mode))
            .flatten()
            .map(str::to_owned),
        total: u32::try_from(total).unwrap_or(u32::MAX),
        choices,
        cut_text,
        empty_text,
    }
}

/// The filter state of a read: the chips for the chosen values and the types for the menu.
pub fn info(loaded: &Loaded, in_view: &[bool], filters: &Filters) -> FilterInfo {
    info_of(loaded, in_view, filters, &KINDS)
}

/// The filter state of the timeline: the types it offers (label, epic, progress and level).
pub fn timeline_info(loaded: &Loaded, in_view: &[bool], filters: &Filters) -> FilterInfo {
    info_of(loaded, in_view, filters, &TIMELINE_KINDS)
}

/// The filter state of the relation map: the types it offers (label and epic).
pub fn map_info(loaded: &Loaded, in_view: &[bool], filters: &Filters) -> FilterInfo {
    info_of(loaded, in_view, filters, &MAP_KINDS)
}

fn info_of(
    loaded: &Loaded,
    in_view: &[bool],
    filters: &Filters,
    offered: &[FilterKind],
) -> FilterInfo {
    let mode = epic::mode_of(loaded, in_view);
    let mut chips = Vec::new();
    for &kind in offered {
        let chosen = filters.chosen(kind);
        if chosen.is_empty() {
            continue;
        }
        let found = entries(loaded, in_view, kind);
        let mut seen: Vec<&str> = Vec::new();
        for id in chosen {
            if seen.contains(&id.as_str()) {
                continue;
            }
            seen.push(id);
            let (words, missing) = match found.iter().find(|e| &e.id == id) {
                Some(entry) => (
                    match &entry.detail {
                        Some(detail) if kind == FilterKind::Version => {
                            format!("{} ({detail})", entry.text)
                        }
                        _ => entry.text.clone(),
                    },
                    false,
                ),
                None => (
                    format!("{} (no longer available)", missing_text(kind, id, mode)),
                    true,
                ),
            };
            let words = format!("{}: {words}", title(kind, mode));
            chips.push(ActiveFilter {
                kind,
                id: id.clone(),
                name: format!("Remove filter {words}"),
                text: words,
                missing,
            });
        }
    }
    let kinds = offered
        .iter()
        .map(|&kind| {
            let chosen = u32::try_from(chips.iter().filter(|chip| chip.kind == kind).count())
                .unwrap_or(u32::MAX);
            let chosen_text = if chosen == 0 {
                String::new()
            } else {
                format!("{chosen} chosen")
            };
            KindInfo {
                kind,
                title: title(kind, mode).to_owned(),
                chosen,
                name: if chosen == 0 {
                    title(kind, mode).to_owned()
                } else {
                    format!("{}, {chosen_text}", title(kind, mode))
                },
                chosen_text,
            }
        })
        .collect();
    FilterInfo {
        active: filters.is_active(),
        chips,
        kinds,
        clear_text: "Clear filters".to_owned(),
    }
}
