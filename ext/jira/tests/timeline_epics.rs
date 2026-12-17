//! The epic filter of the timeline (story 5.2), built from a real store that the real save code
//! filled. NONE OF THESE TESTS HAS BEEN RUN.

mod common;

use jira::views::choices::ChoicesQuery;
use jira::views::filter::{FilterKind, Filters};
use jira::views::read_choices;

use common::timeline::*;

// ---- the epic filter -----------------------------------------------------------------------------

fn epic_tree() -> Vec<B> {
    vec![
        mk("10", "APP-10", 1).level(1, "Bundle"), // an epic with a renamed type
        mk("11", "APP-11", 2).parent("10", "APP-10"),
        mk("12", "APP-12", 3).parent("11", "APP-11"),
        mk("13", "APP-13", 4).parent("12", "APP-12"), // four levels deep
        mk("14", "APP-14", 5),                        // no epic above it
        mk("15", "APP-15", 6).level(0, "Epic"),       // named Epic, but level 0: not an epic
    ]
}

#[test]
fn an_epic_choice_includes_the_epic_and_everything_below_it_at_any_depth() {
    let (_d, store) = new_store();
    save(&store, &epic_tree(), &[], &[]);
    let q = with_filters("1", |f| f.epics = vec!["epic:10".to_owned()]);
    let prepared = prepare(&store, &q);
    assert_eq!(matched(&prepared), ["10", "11", "12", "13"]);
    assert!(prepared.visible.iter().all(|row| row.id != "14"));
}

#[test]
fn no_epic_matches_issues_with_no_epic_above_them_and_a_type_named_epic_is_not_one() {
    let (_d, store) = new_store();
    save(&store, &epic_tree(), &[], &[]);
    let q = with_filters("1", |f| f.epics = vec!["none".to_owned()]);
    assert_eq!(matched(&prepare(&store, &q)), ["14", "15"]);
}

#[test]
fn an_issue_whose_parent_is_not_available_is_not_known_to_have_no_epic() {
    let (_d, store) = new_store();
    save(
        &store,
        &[
            mk("10", "APP-10", 1).level(1, "Epic"),
            mk("20", "APP-20", 2).parent("99", "APP-99"), // parent 99 is not available
            mk("21", "APP-21", 3).parent("20", "APP-20"),
            mk("22", "APP-22", 4),
        ],
        &[],
        &["99"],
    );
    let none = with_filters("1", |f| f.epics = vec!["none".to_owned()]);
    assert_eq!(
        matched(&prepare(&store, &none)),
        ["22"],
        "20 and 21 are unknown, not no epic"
    );
    let epic = with_filters("1", |f| f.epics = vec!["epic:10".to_owned()]);
    assert_eq!(matched(&prepare(&store, &epic)), ["10"]);
}

#[test]
fn a_loop_of_parents_stops_and_is_not_known_to_have_no_epic() {
    let (_d, store) = new_store();
    save(
        &store,
        &[
            mk("10", "APP-10", 1).level(1, "Epic"),
            mk("30", "APP-30", 2).parent("31", "APP-31"),
            mk("31", "APP-31", 3).parent("30", "APP-30"),
            mk("32", "APP-32", 4),
        ],
        &[],
        &[],
    );
    let none = with_filters("1", |f| f.epics = vec!["none".to_owned()]);
    assert_eq!(matched(&prepare(&store, &none)), ["32"]);
}

#[test]
fn an_epic_and_a_label_are_both_needed() {
    let (_d, store) = new_store();
    save(
        &store,
        &[
            mk("10", "APP-10", 1).level(1, "Epic"),
            mk("11", "APP-11", 2).parent("10", "APP-10").labels(&["x"]),
            mk("12", "APP-12", 3).parent("10", "APP-10").labels(&["y"]),
            mk("13", "APP-13", 4).labels(&["x"]),
        ],
        &[],
        &[],
    );
    let q = with_filters("1", |f| {
        f.epics = vec!["epic:10".to_owned()];
        f.labels = vec!["label:x".to_owned()];
    });
    assert_eq!(matched(&prepare(&store, &q)), ["11"]);
    // Two labels are an OR; a second epic choice is an OR too.
    let or = with_filters("1", |f| {
        f.epics = vec!["epic:10".to_owned(), "epic:999".to_owned()];
        f.labels = vec!["label:x".to_owned(), "label:y".to_owned()];
    });
    assert_eq!(matched(&prepare(&store, &or)), ["11", "12"]);
}

#[test]
fn the_epic_choices_are_epics_by_level_with_counts_and_a_chosen_missing_one_stays() {
    let (_d, store) = new_store();
    save(&store, &epic_tree(), &[], &[]);
    let list = read_choices(
        &store,
        &ChoicesQuery {
            view: "project:1".to_owned(),
            kind: FilterKind::Epic,
            selected: vec!["epic:999".to_owned()],
            text: String::new(),
        },
    )
    .unwrap();
    assert_eq!(list.title, "Epic");
    assert!(list.note.is_none());
    let ids: Vec<&str> = list.choices.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, ["none", "epic:10", "epic:999"]);
    let epic = &list.choices[1];
    assert_eq!(epic.text, "APP-10 Summary of APP-10");
    assert_eq!(epic.count, 4, "the epic and the three below it");
    assert_eq!(list.choices[0].count, 2, "APP-14 and APP-15 have no epic");
    let missing = &list.choices[2];
    assert!(missing.missing && missing.name.contains("no longer available"));
    // The search narrows the list but keeps the chosen one.
    let found = read_choices(
        &store,
        &ChoicesQuery {
            view: "project:1".to_owned(),
            kind: FilterKind::Epic,
            selected: vec![],
            text: "app-1".to_owned(),
        },
    )
    .unwrap();
    assert!(found.choices.iter().any(|c| c.id == "epic:10"));
}

#[test]
fn with_no_level_saved_the_top_level_parents_stand_in_and_rust_says_so() {
    let (_d, store) = new_store();
    save(
        &store,
        &[
            mk("40", "APP-40", 1).no_level(),
            mk("41", "APP-41", 2).no_level().parent("40", "APP-40"),
            mk("42", "APP-42", 3).no_level(),
        ],
        &[],
        &[],
    );
    let list = read_choices(
        &store,
        &ChoicesQuery {
            view: "project:1".to_owned(),
            kind: FilterKind::Epic,
            selected: vec![],
            text: String::new(),
        },
    )
    .unwrap();
    assert_eq!(list.title, "Top-level parent");
    assert!(
        list.note
            .as_deref()
            .unwrap()
            .contains("top-level parents are listed instead")
    );
    let ids: Vec<&str> = list.choices.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, ["none", "epic:40"]);
    let q = with_filters("1", |f| f.epics = vec!["epic:40".to_owned()]);
    assert_eq!(matched(&prepare(&store, &q)), ["40", "41"]);
    let alone = with_filters("1", |f| f.epics = vec!["none".to_owned()]);
    assert_eq!(matched(&prepare(&store, &alone)), ["42"]);
}

#[test]
fn an_ancestor_or_issue_with_no_saved_level_could_be_an_epic_so_nothing_below_is_known_to_have_none()
 {
    let (_d, store) = new_store();
    save(
        &store,
        &[
            mk("10", "APP-10", 1).level(1, "Epic"),
            mk("20", "APP-20", 2).no_level(), // Jira sent no level: it could be an epic
            mk("21", "APP-21", 3).parent("20", "APP-20"),
            mk("22", "APP-22", 4), // a known level and a root: known to have no epic
            mk("23", "APP-23", 5).no_level().parent("10", "APP-10"), // no level, but an epic is found above it
        ],
        &[],
        &[],
    );
    let none = with_filters("1", |f| f.epics = vec!["none".to_owned()]);
    assert_eq!(
        matched(&prepare(&store, &none)),
        ["22"],
        "APP-20 (its own level is missing) and APP-21 (an ancestor's) are unknown, not no epic"
    );
    let epic = with_filters("1", |f| f.epics = vec!["epic:10".to_owned()]);
    assert_eq!(
        matched(&prepare(&store, &epic)),
        ["10", "23"],
        "an epic that was found still matches"
    );
}

#[test]
fn a_parent_that_is_not_available_is_not_a_known_top_level_parent() {
    let (_d, store) = new_store();
    save(
        &store,
        &[
            mk("40", "APP-40", 1).no_level().parent("99", "APP-99"), // its parent is not available
            mk("41", "APP-41", 2).no_level().parent("40", "APP-40"),
            mk("42", "APP-42", 3).no_level(),
            mk("43", "APP-43", 4).no_level().parent("42", "APP-42"),
            mk("44", "APP-44", 5).no_level(),
        ],
        &[],
        &["99"],
    );
    let list = read_choices(
        &store,
        &ChoicesQuery {
            view: "project:1".to_owned(),
            kind: FilterKind::Epic,
            selected: vec![],
            text: String::new(),
        },
    )
    .unwrap();
    let ids: Vec<&str> = list.choices.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, ["none", "epic:42"], "APP-40 is not a choice");
    let none = with_filters("1", |f| f.epics = vec!["none".to_owned()]);
    assert_eq!(
        matched(&prepare(&store, &none)),
        ["44"],
        "APP-40 and APP-41 are unknown, not no epic"
    );
    let top = with_filters("1", |f| f.epics = vec!["epic:42".to_owned()]);
    assert_eq!(matched(&prepare(&store, &top)), ["42", "43"]);
}

#[test]
fn a_filter_type_that_a_view_does_not_offer_never_filters_there() {
    let (_d, store) = new_store();
    save(&store, &epic_tree(), &[], &[]);
    // The timeline offers label and epic only: a saved status or blocked choice does nothing.
    let timeline = with_filters("1", |f| {
        f.statuses = vec!["status:done:Done".to_owned()];
        f.blocked = vec!["blocked:blocked".to_owned()];
    });
    let prepared = prepare(&store, &timeline);
    assert!(!prepared.read.filtered);
    assert_eq!(visible_ids(&prepared).len(), 6);
    // The list offers no epic type: a saved epic choice does nothing there.
    let filters = Filters {
        epics: vec!["epic:10".to_owned()],
        ..Filters::default()
    };
    let read = jira::views::read_view(
        &store,
        &jira::views::ViewQuery {
            view: "project:1".to_owned(),
            layout: jira::views::Layout::Tree,
            group: jira::views::groups::GroupBy::Status,
            closed: Vec::new(),
            sort: jira::views::sort::SortKey::Created,
            reverse: false,
            filters,
            filter_closed: Vec::new(),
            selected: None,
            selected_index: None,
        },
        2027,
        &jira::sync::clock::Shown {
            now: std::time::SystemTime::UNIX_EPOCH,
            mono: std::time::Duration::ZERO,
            zone: jira::sync::clock::fixed_zone(0),
        },
    )
    .unwrap();
    assert!(!read.filtered);
    assert_eq!(read.rows.len(), 6);
    assert!(read.filters.chips.is_empty());
}

// ---- progress, level and the epic's percent ----------------------------------------------------

fn progress_tree() -> Vec<B> {
    vec![
        mk("10", "APP-10", 1).level(1, "Epic"),
        mk("11", "APP-11", 2)
            .parent("10", "APP-10")
            .level(0, "Story")
            .done(),
        mk("12", "APP-12", 3)
            .parent("10", "APP-10")
            .level(0, "Story"),
        mk("13", "APP-13", 4)
            .parent("12", "APP-12")
            .level(-1, "Subtask")
            .done(),
        mk("20", "APP-20", 5).level(1, "Epic").done(),
        mk("21", "APP-21", 6)
            .parent("20", "APP-20")
            .level(0, "Story")
            .done(),
        mk("30", "APP-30", 7).level(0, "Story"),
    ]
}

#[test]
fn not_done_hides_done_issues_and_keeps_a_done_parent_of_an_open_one_dimmed() {
    let (_d, store) = new_store();
    let mut issues = progress_tree();
    issues.push(
        mk("22", "APP-22", 8)
            .parent("20", "APP-20")
            .level(0, "Story"),
    );
    save(&store, &issues, &[], &[]);
    let q = with_filters("1", |f| f.progress = vec!["progress:open".to_owned()]);
    let prepared = prepare(&store, &q);
    assert!(prepared.read.filtered);
    assert_eq!(matched(&prepared), ["10", "12", "22", "30"]);
    let parent = prepared.visible.iter().find(|row| row.id == "20").unwrap();
    assert!(
        parent.dimmed,
        "a done epic stays only as the parent of an open issue"
    );
    assert!(
        visible_ids(&prepared)
            .iter()
            .all(|id| *id != "11" && *id != "21")
    );
}

#[test]
fn the_level_type_shows_only_the_chosen_tiers() {
    let (_d, store) = new_store();
    save(&store, &progress_tree(), &[], &[]);
    let epics = with_filters("1", |f| f.levels = vec!["level:1".to_owned()]);
    assert_eq!(visible_ids(&prepare(&store, &epics)), ["10", "20"]);
    let two = with_filters("1", |f| {
        f.levels = vec!["level:1".to_owned(), "level:0".to_owned()]
    });
    assert!(
        visible_ids(&prepare(&store, &two))
            .iter()
            .all(|id| *id != "13")
    );
    let both = with_filters("1", |f| {
        f.levels = vec!["level:1".to_owned()];
        f.progress = vec!["progress:open".to_owned()];
    });
    assert_eq!(visible_ids(&prepare(&store, &both)), ["10"]);
}

#[test]
fn the_progress_and_level_choices_have_counts_and_names() {
    let (_d, store) = new_store();
    save(&store, &progress_tree(), &[], &[]);
    let list = |kind| {
        read_choices(
            &store,
            &ChoicesQuery {
                view: "project:1".to_owned(),
                kind,
                selected: Vec::new(),
                text: String::new(),
            },
        )
        .unwrap()
    };
    let progress = list(FilterKind::Progress);
    let texts: Vec<(&str, u32)> = progress
        .choices
        .iter()
        .map(|c| (c.text.as_str(), c.count))
        .collect();
    assert_eq!(texts, [("Not done", 3), ("Done", 4)]);
    let levels = list(FilterKind::Level);
    let texts: Vec<(&str, u32)> = levels
        .choices
        .iter()
        .map(|c| (c.text.as_str(), c.count))
        .collect();
    assert_eq!(
        texts,
        [("Epics", 2), ("Stories and tasks", 4), ("Subtasks", 1)]
    );
}

#[test]
fn an_epic_has_the_share_of_its_saved_descendants_that_are_done_and_filters_do_not_change_it() {
    let (_d, store) = new_store();
    save(&store, &progress_tree(), &[], &[]);
    let (timeline, id) = service(prepare(&store, &query("1")));
    let frame = timeline.frame(&request(id, 0, 50));
    let row = |id: &str| frame.rows.iter().find(|row| row.id == id).unwrap().clone();
    // 10 has 11 (done), 12 and 13 (done) below it: 2 of 3.
    assert_eq!(row("10").progress_text.as_deref(), Some("66%"));
    assert!((row("10").progress.unwrap() - 2.0 / 3.0).abs() < 1e-9);
    assert!(row("10").name.contains("66% done"));
    assert!(row("10").progress_tip.unwrap().contains("2 of 3"));
    assert_eq!(row("20").progress_text.as_deref(), Some("100%"));
    // Not an epic, or nothing below it: no share.
    assert_eq!(row("12").progress, None);
    assert_eq!(row("30").progress, None);
    let filtered = with_filters("1", |f| f.progress = vec!["progress:open".to_owned()]);
    let (timeline, id) = service(prepare(&store, &filtered));
    let frame = timeline.frame(&request(id, 0, 50));
    let epic = frame.rows.iter().find(|row| row.id == "10").unwrap();
    assert_eq!(epic.progress_text.as_deref(), Some("66%"));
}
