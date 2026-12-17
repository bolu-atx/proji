//! The filters of Planning and Sprint (stories 7.2 and 7.3): epic, label and assignee, with the SAME
//! matching code as the list (`views::filter`) and the same choice and chip types, so the filter menu
//! is the one the list uses.
//!
//! ONE epic rule for the filter and for the row: an issue has the epic that `epics::find` gives it,
//! which is also what its row shows. The choice `epic:<ID>` matches the issues whose row shows that
//! epic (the epic itself is not one of them: its own epic is the one above it). `none` matches an
//! issue whose chain is KNOWN to have no epic. An issue whose epic is unknown matches no epic choice,
//! and is not "No epic".
//!
//! A type that the view does not offer never filters (`Filters::only`), so a saved choice of another
//! type cannot hide issues with no chip to remove.
//!
//! The choices come from the issues that are in a group of the view and ignore every filter, with a
//! count of those issues, each issue counted once (an issue in two groups is one issue).

use std::collections::{HashMap, HashSet};

use crate::agile::epics::{self, Epic};
use crate::agile::{AgileIssue, Assignee};
use crate::views::blocks::Flags;
use crate::views::choices::{ActiveFilter, Choice, ChoiceList, FilterInfo, KindInfo, MAX_CHOICES};
use crate::views::epic::Mode;
use crate::views::filter::{Facts, FilterKind, Filters, NONE, matches};
use crate::views::text::issues as issues_text;

/// The types that Planning and Sprint offer, in the order of the menu.
pub const KINDS: [FilterKind; 3] = [FilterKind::Epic, FilterKind::Label, FilterKind::Assignee];

/// The filters that count here: only the types that the view offers.
pub fn effective(filters: &Filters) -> Filters {
    filters.only(&KINDS)
}

/// The IDs of the members that match. `None` when no filter is on.
pub fn matching(
    members: &[String],
    issues: &[AgileIssue],
    assignee_ids: &HashMap<String, String>,
    filters: &Filters,
) -> Option<Vec<String>> {
    let filters = effective(filters);
    if !filters.is_active() {
        return None;
    }
    let found = epics::find(issues);
    let by_id: HashMap<&str, usize> = issues
        .iter()
        .enumerate()
        .map(|(at, issue)| (issue.id.as_str(), at))
        .collect();
    let mut seen: HashSet<&str> = HashSet::new();
    let mut out = Vec::new();
    for id in members {
        if !seen.insert(id.as_str()) {
            continue;
        }
        // An issue that is not saved matches nothing: nothing about it is known.
        let Some(&at) = by_id.get(id.as_str()) else {
            continue;
        };
        let issue = &issues[at];
        let epic_ids = match &found[at] {
            Epic::Named(epic) => Some(vec![epic.as_str()]),
            Epic::None => Some(Vec::new()),
            Epic::Unknown => None,
        };
        let facts = Facts {
            status: String::new(),
            assignee: assignee_ids.get(id).map(String::as_str),
            labels: &issue.labels,
            versions: None,
            blocks: Flags::default(),
            epics: epic_ids,
            done: None,
            level: None,
        };
        // An assignee that is not known matches no assignee choice and is not "Unassigned".
        let assignee_unknown =
            matches!(issue.assignee, Assignee::Unknown) && !facts.assignee.is_some();
        if assignee_unknown && !filters.assignees.is_empty() {
            continue;
        }
        if matches(&filters, &facts) {
            out.push(id.clone());
        }
    }
    Some(out)
}

struct Entry {
    id: String,
    text: String,
    count: usize,
    none: bool,
    order: (u8, String, String),
}

fn key_order(key: &str) -> String {
    match key.rsplit_once('-') {
        Some((project, number)) if number.bytes().all(|c| c.is_ascii_digit()) => {
            format!("{}\u{0}{number:0>12}", project.to_lowercase())
        }
        _ => key.to_lowercase(),
    }
}

fn bump(table: &mut HashMap<String, Entry>, id: String, make: impl FnOnce() -> Entry) {
    table.entry(id).or_insert_with(make).count += 1;
}

fn none_entry(text: &str) -> Entry {
    Entry {
        id: NONE.to_owned(),
        text: text.to_owned(),
        count: 0,
        none: true,
        order: (0, String::new(), String::new()),
    }
}

/// The values of one type among the distinct members.
fn entries(
    kind: FilterKind,
    members: &[String],
    issues: &[AgileIssue],
    assignee_ids: &HashMap<String, String>,
) -> Vec<Entry> {
    let found = epics::find(issues);
    let by_id: HashMap<&str, usize> = issues
        .iter()
        .enumerate()
        .map(|(at, issue)| (issue.id.as_str(), at))
        .collect();
    let mut table: HashMap<String, Entry> = HashMap::new();
    let mut seen: HashSet<&str> = HashSet::new();
    for id in members {
        if !seen.insert(id.as_str()) {
            continue;
        }
        let Some(&at) = by_id.get(id.as_str()) else {
            continue;
        };
        let issue = &issues[at];
        match kind {
            FilterKind::Epic => match &found[at] {
                Epic::Named(epic) => {
                    let (key, title) = by_id
                        .get(epic.as_str())
                        .map(|&e| (issues[e].key.as_str(), issues[e].title.as_str()))
                        .unwrap_or(("", ""));
                    let text = if title.is_empty() {
                        key.to_owned()
                    } else {
                        format!("{key} {title}")
                    };
                    bump(&mut table, format!("epic:{epic}"), || Entry {
                        id: format!("epic:{epic}"),
                        order: (1, key_order(key), epic.clone()),
                        text,
                        count: 0,
                        none: false,
                    });
                }
                Epic::None => bump(&mut table, NONE.to_owned(), || none_entry("No epic")),
                Epic::Unknown => {}
            },
            FilterKind::Label => {
                if issue.labels.is_empty() {
                    bump(&mut table, NONE.to_owned(), || none_entry("No label"));
                }
                for label in &issue.labels {
                    bump(&mut table, format!("label:{label}"), || Entry {
                        id: format!("label:{label}"),
                        text: label.clone(),
                        count: 0,
                        none: false,
                        order: (1, label.to_lowercase(), label.clone()),
                    });
                }
            }
            FilterKind::Assignee => match (&issue.assignee, assignee_ids.get(id)) {
                (_, Some(account)) => {
                    let name = match &issue.assignee {
                        Assignee::Named(name) => name.clone(),
                        _ => "Unnamed person".to_owned(),
                    };
                    bump(&mut table, format!("user:{account}"), || Entry {
                        id: format!("user:{account}"),
                        order: (1, name.to_lowercase(), account.clone()),
                        text: name,
                        count: 0,
                        none: false,
                    });
                }
                (Assignee::Unassigned, None) => {
                    bump(&mut table, NONE.to_owned(), || none_entry("Unassigned"));
                }
                _ => {}
            },
            _ => {}
        }
    }
    // The "none" choice is always there, also with a count of 0.
    let none = match kind {
        FilterKind::Epic => Some("No epic"),
        FilterKind::Label => Some("No label"),
        FilterKind::Assignee => Some("Unassigned"),
        _ => None,
    };
    if let Some(none) = none {
        table
            .entry(NONE.to_owned())
            .or_insert_with(|| none_entry(none));
    }
    let mut out: Vec<Entry> = table.into_values().collect();
    out.sort_by(|a, b| a.order.cmp(&b.order));
    out
}

fn missing_text(kind: FilterKind, id: &str) -> String {
    match kind {
        FilterKind::Epic => "Unknown epic".to_owned(),
        FilterKind::Assignee => "Unknown person".to_owned(),
        FilterKind::Label => id.strip_prefix("label:").unwrap_or(id).to_owned(),
        _ => "Unknown choice".to_owned(),
    }
}

fn title(kind: FilterKind) -> &'static str {
    crate::views::choices::title(kind, Mode::Levels)
}

fn search_for(kind: FilterKind) -> &'static str {
    match kind {
        FilterKind::Epic => "Search epics",
        FilterKind::Label => "Search labels",
        FilterKind::Assignee => "Search people",
        _ => "Search",
    }
}

/// The choices of one type. `selected` are the IDs chosen now, `needle` the search text.
pub fn choices(
    revision: u32,
    kind: FilterKind,
    selected: &[String],
    text: &str,
    members: &[String],
    issues: &[AgileIssue],
    assignee_ids: &HashMap<String, String>,
) -> ChoiceList {
    let needle = text.trim().to_lowercase();
    let found = entries(kind, members, issues, assignee_ids);
    let hit = |text: &str| needle.is_empty() || text.to_lowercase().contains(&needle);
    let mut choices: Vec<Choice> = found
        .iter()
        .filter(|entry| hit(&entry.text))
        .map(|entry| {
            let count_text = issues_text(entry.count);
            Choice {
                name: format!("{}, {count_text}", entry.text),
                id: entry.id.clone(),
                text: entry.text.clone(),
                detail: None,
                count: u32::try_from(entry.count).unwrap_or(u32::MAX),
                count_text,
                none: entry.none,
                selected: selected.contains(&entry.id),
                missing: false,
            }
        })
        .collect();
    let mut done: Vec<&str> = Vec::new();
    for id in selected {
        if done.contains(&id.as_str()) || found.iter().any(|entry| &entry.id == id) {
            continue;
        }
        done.push(id);
        let words = missing_text(kind, id);
        if hit(&words) {
            choices.push(Choice {
                name: format!("{words}, no longer available"),
                id: id.clone(),
                text: words,
                detail: Some("no longer available".to_owned()),
                count: 0,
                count_text: "no longer available".to_owned(),
                none: false,
                selected: true,
                missing: true,
            });
        }
    }
    let total = choices.len();
    let mut shown = 0;
    choices.retain(|choice| {
        shown += 1;
        shown <= MAX_CHOICES || choice.selected
    });
    let cut_text = (total > choices.len()).then(|| {
        format!(
            "Showing {} of {total}. Type to narrow the list.",
            choices.len()
        )
    });
    ChoiceList {
        revision,
        kind,
        title: title(kind).to_owned(),
        placeholder: search_for(kind).to_owned(),
        total: u32::try_from(total).unwrap_or(u32::MAX),
        choices,
        cut_text,
        empty_text: if needle.is_empty() {
            "No values in this view.".to_owned()
        } else {
            "No value matches the search.".to_owned()
        },
        note: None,
    }
}

/// The chips and the types of the filter menu.
pub fn info(
    filters: &Filters,
    members: &[String],
    issues: &[AgileIssue],
    assignee_ids: &HashMap<String, String>,
) -> FilterInfo {
    let filters = effective(filters);
    let mut chips = Vec::new();
    for kind in KINDS {
        let chosen = filters.chosen(kind);
        if chosen.is_empty() {
            continue;
        }
        let found = entries(kind, members, issues, assignee_ids);
        let mut seen: Vec<&str> = Vec::new();
        for id in chosen {
            if seen.contains(&id.as_str()) {
                continue;
            }
            seen.push(id);
            let (words, missing) = match found.iter().find(|entry| &entry.id == id) {
                Some(entry) => (entry.text.clone(), false),
                None => (
                    format!("{} (no longer available)", missing_text(kind, id)),
                    true,
                ),
            };
            let words = format!("{}: {words}", title(kind));
            chips.push(ActiveFilter {
                kind,
                id: id.clone(),
                name: format!("Remove filter {words}"),
                text: words,
                missing,
            });
        }
    }
    let kinds = KINDS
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
                title: title(kind).to_owned(),
                chosen,
                name: if chosen == 0 {
                    title(kind).to_owned()
                } else {
                    format!("{}, {chosen_text}", title(kind))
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
