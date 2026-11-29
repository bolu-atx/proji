//! The display types, calculated parent ranges, descendants outside a parent, and the probe data.

use proji_fixture::{Issue, StatusCategory};

use crate::dates::{self, Dates, Display, displays};
use crate::day::Day;
use crate::links::LINK_COUNT;
use crate::rows::accessible_name;
use crate::tree::Tree;
use crate::view::{build, today};

fn issue(id: &str, parent: Option<&str>, level: u8, category: StatusCategory) -> Issue {
    Issue {
        id: id.to_owned(),
        key: format!("APP-{id}"),
        project: "APP".to_owned(),
        parent_id: parent.map(str::to_owned),
        level,
        issue_type: "Issue".to_owned(),
        status: match category {
            StatusCategory::ToDo => "To Do",
            StatusCategory::InProgress => "In Progress",
            StatusCategory::Done => "Done",
        }
        .to_owned(),
        status_category: category,
        title: format!("Issue {id}"),
    }
}

fn day(year: i32, month: u32, day_of_month: u32) -> Day {
    Day::from_ymd(year, month, day_of_month).expect("a real day")
}

fn dates(start: Option<Day>, due: Option<Day>) -> Dates {
    Dates { start, due }
}

/// A root, two children and a grandchild. The dates are the arguments.
fn family(dates: [Dates; 4]) -> (Vec<Issue>, Vec<Display>) {
    let issues = vec![
        issue("1", None, 0, StatusCategory::ToDo),
        issue("2", Some("1"), 1, StatusCategory::ToDo),
        issue("3", Some("1"), 1, StatusCategory::InProgress),
        issue("4", Some("2"), 2, StatusCategory::Done),
    ];
    let children = Tree::build(&issues).children;
    let displays = displays(&issues, &children, &dates);
    (issues, displays)
}

#[test]
fn a_parent_with_no_dates_gets_the_range_of_its_descendants() {
    let calendar = [
        dates(None, None),
        dates(Some(day(2026, 1, 10)), Some(day(2026, 1, 20))),
        dates(Some(day(2026, 1, 5)), Some(day(2026, 2, 2))),
        dates(Some(day(2026, 3, 1)), Some(day(2026, 3, 2))),
    ];
    let (_, displays) = family(calendar);
    assert_eq!(
        displays[0].calculated,
        Some((day(2026, 1, 5), day(2026, 3, 2)))
    );
}

#[test]
fn an_invalid_descendant_is_ignored_in_the_calculated_range() {
    let calendar = [
        dates(None, None),
        dates(Some(day(2026, 1, 10)), Some(day(2026, 1, 20))),
        dates(Some(day(2026, 1, 5)), Some(day(2026, 2, 2))),
        // Start after due: invalid, so it must not stretch the parent's range.
        dates(Some(day(2026, 9, 1)), Some(day(2026, 8, 1))),
    ];
    let (_, displays) = family(calendar);
    assert_eq!(
        displays[0].calculated,
        Some((day(2026, 1, 5), day(2026, 2, 2)))
    );
}

#[test]
fn a_parent_with_its_own_dates_has_no_calculated_range() {
    let calendar = [
        dates(Some(day(2026, 6, 1)), Some(day(2026, 6, 30))),
        dates(Some(day(2026, 7, 1)), Some(day(2026, 7, 2))),
        dates(None, None),
        dates(None, None),
    ];
    let (_, displays) = family(calendar);
    assert_eq!(displays[0].calculated, None);
    assert!(displays[0].children_outside);
}

#[test]
fn a_descendant_outside_the_parent_dates_is_marked_and_dates_do_not_change() {
    let calendar = [
        dates(Some(day(2026, 6, 1)), Some(day(2026, 6, 30))),
        dates(Some(day(2026, 7, 1)), Some(day(2026, 7, 2))),
        dates(Some(day(2026, 6, 10)), Some(day(2026, 6, 12))),
        dates(None, None),
    ];
    let (issues, displays) = family(calendar);
    assert!(displays[0].children_outside);
    // The grandchild is outside its parent's dates too; the parent keeps its own dates.
    assert_eq!(displays[1].start, Some(day(2026, 7, 1)));
    let name = accessible_name(&issues[0], &displays[0], today());
    assert!(name.contains("a descendant is outside its dates"), "{name}");
    assert_eq!(
        name,
        "APP-1 Issue 1, level 1, To Do, start 2026-06-01, due 2026-06-30, a descendant is outside its dates"
    );
}

#[test]
fn a_start_after_its_due_date_shows_both_dates_and_no_bar() {
    let calendar = [
        dates(Some(day(2026, 1, 10)), Some(day(2026, 1, 5))),
        dates(None, None),
        dates(None, None),
        dates(None, None),
    ];
    let (issues, displays) = family(calendar);
    assert_eq!(
        displays[0].invalid(),
        Some((day(2026, 1, 10), day(2026, 1, 5)))
    );
    assert_eq!(displays[0].begin(), Some(day(2026, 1, 10)));
    let name = accessible_name(&issues[0], &displays[0], today());
    assert!(name.contains("start after due"), "{name}");
    assert!(name.contains("2026-01-10"), "{name}");
    assert!(name.contains("2026-01-05"), "{name}");
}

#[test]
fn an_issue_without_dates_says_so() {
    let calendar = [
        dates(None, None),
        dates(None, None),
        dates(None, None),
        dates(None, None),
    ];
    let (issues, displays) = family(calendar);
    assert_eq!(displays[0].calculated, None);
    let name = accessible_name(&issues[0], &displays[0], today());
    assert!(name.contains("no dates"), "{name}");
}

#[test]
fn a_calculated_range_is_in_the_accessible_name() {
    let calendar = [
        dates(None, None),
        dates(Some(day(2026, 1, 10)), Some(day(2026, 1, 20))),
        dates(None, None),
        dates(None, None),
    ];
    let (issues, displays) = family(calendar);
    let name = accessible_name(&issues[0], &displays[0], today());
    assert!(name.contains("calculated from children"), "{name}");
    assert!(name.contains("2026-01-10 to 2026-01-20"), "{name}");
}

#[test]
fn overdue_means_not_done_and_due_before_today() {
    let calendar = [
        dates(Some(day(2026, 1, 1)), Some(day(2026, 1, 2))),
        dates(None, None),
        dates(None, None),
        dates(None, None),
    ];
    let (_, displays) = family(calendar);
    let fixed = day(2026, 6, 15);
    assert!(displays[0].overdue(fixed, false));
    assert!(!displays[0].overdue(fixed, true));
    // A due date of today is not before today.
    let calendar = [
        dates(Some(fixed), Some(fixed)),
        dates(None, None),
        dates(None, None),
        dates(None, None),
    ];
    let (_, displays) = family(calendar);
    assert!(!displays[0].overdue(fixed, false));
}

#[test]
fn the_probe_data_has_every_display_type() {
    let timeline = build();
    let mut kinds = std::collections::HashSet::new();
    let mut one_day = 0;
    let mut overdue = 0;
    let mut outside = 0;
    for display in timeline.displays_for_test() {
        match (display.start, display.due) {
            (Some(start), Some(due)) if start > due => {
                kinds.insert("invalid");
            }
            (Some(start), Some(due)) => {
                kinds.insert("bar");
                if start == due {
                    one_day += 1;
                }
            }
            (Some(_), None) => {
                kinds.insert("start");
            }
            (None, Some(_)) => {
                kinds.insert("due");
            }
            (None, None) if display.calculated.is_some() => {
                kinds.insert("calculated");
            }
            (None, None) => {
                kinds.insert("none");
            }
        }
        if display.overdue(today(), false) {
            overdue += 1;
        }
        if display.children_outside {
            outside += 1;
        }
    }
    for kind in ["bar", "due", "start", "none", "invalid", "calculated"] {
        assert!(kinds.contains(kind), "no {kind} row");
    }
    assert!(one_day > 0, "no one-day bar");
    assert!(overdue > 0, "no overdue issue");
    assert!(outside > 0, "no descendant outside its parent");
}

#[test]
fn the_dates_stay_inside_five_years() {
    let timeline = build();
    let first = dates::range_start(today());
    let last = first.add(dates::RANGE_DAYS - 1);
    for display in timeline.displays_for_test() {
        for day in [display.start, display.due].into_iter().flatten() {
            assert!(day >= first, "{} is before the range", day.format());
            assert!(day <= last, "{} is after the range", day.format());
        }
    }
}

#[test]
fn the_probe_has_two_thousand_distinct_blocker_links() {
    let timeline = build();
    let pairs = &timeline.links_for_test().pairs;
    assert_eq!(pairs.len(), LINK_COUNT);
    let mut unique = std::collections::HashSet::new();
    for (blocker, blocked) in pairs {
        assert_ne!(blocker, blocked, "a link to itself");
        assert!(unique.insert((*blocker, *blocked)), "a repeated link");
    }
}
