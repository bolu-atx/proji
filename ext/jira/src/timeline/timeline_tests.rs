//! The whole timeline: plain input to prepared data, the range, the row text, and the 5,000-issue
//! data with 2,000 links.

use std::collections::HashSet;

use crate::timeline::test_data::{dated, day, frame_query, issue, other, timeline, today};
use crate::timeline::{
    MARGIN_DAYS, MAX_LINES, MAX_RANGE_DAYS, RowFilter, Timeline, TimelineInput, Zoom,
};

#[test]
fn the_plain_input_is_kept_and_found_by_id() {
    let issues = vec![
        dated("1", Some("2026-01-01"), Some("2026-01-05")),
        issue("2"),
    ];
    let built = Timeline::build(
        TimelineInput {
            issues: issues.clone(),
            children: vec![vec![1], Vec::new()],
            links: Vec::new(),
            others: Vec::new(),
        },
        today(),
    );
    assert_eq!(built.issues(), issues.as_slice());
    assert_eq!(built.index_of("2"), Some(1));
    assert_eq!(built.index_of("nope"), None);
    assert_eq!(built.today(), today());
    assert_eq!(built.row_count(RowFilter::All), 2);
    assert_eq!(
        built.display(0).map(|display| display.has_own()),
        Some(true)
    );
    assert!(built.display(99).is_none());
}

#[test]
fn the_range_of_a_frame_is_the_timelines_range() {
    let built = timeline(vec![issue("1")], vec![Vec::new()]);
    let frame = built.frame(&frame_query(&built));
    assert_eq!(frame.range, built.range());
    assert_eq!(frame.zoom, Zoom::Month);
}

#[test]
fn a_closed_issue_still_stretches_the_range_but_is_not_drawn() {
    let mut closed = dated("2", None, Some("2026-11-01"));
    closed.open = false;
    let built = timeline(vec![dated("1", None, None), closed], vec![Vec::new(); 2]);
    assert_eq!(built.range().last, day("2026-11-01").add_days(MARGIN_DAYS));
    let frame = built.frame(&frame_query(&built));
    assert_eq!(frame.total_rows, 1);
    assert_eq!(frame.rows.len(), 1);
    assert_eq!(frame.rows[0].key, "APP-1");
}

#[test]
fn an_other_issue_never_changes_the_range() {
    let issues = vec![dated("1", Some("2026-03-01"), Some("2026-03-02"))];
    let plain = timeline(issues.clone(), vec![Vec::new()]);
    let mut built = crate::timeline::test_data::input(issues, vec![Vec::new()]);
    built.others = vec![other(
        "999",
        Some("APP-999"),
        Some("2999-01-01"),
        Some("2999-01-02"),
    )];
    let with_others = Timeline::build(built, today());
    assert_eq!(with_others.range(), plain.range());
    assert_eq!(with_others.displays(), plain.displays());
}

#[test]
fn an_issue_in_year_2999_does_not_make_the_range_huge() {
    let built = timeline(
        vec![
            dated("1", Some("2026-01-01"), Some("2026-02-01")),
            dated("2", Some("2999-01-01"), Some("2999-01-02")),
        ],
        vec![Vec::new(); 2],
    );
    assert!(built.range().days() <= MAX_RANGE_DAYS + 2 * MARGIN_DAYS);
    let frame = built.frame(&frame_query(&built));
    assert!(frame.rows[0].out_of_range.is_none());
    assert!(frame.rows[1].out_of_range.is_some());
}

#[test]
fn every_row_has_text_and_a_name() {
    let built = timeline(
        vec![
            issue("1"),
            dated("2", Some("2026-01-01"), Some("2026-01-05")),
        ],
        vec![vec![1], Vec::new()],
    );
    for at in 0..2 {
        let text = built.row_text(at).expect("a row");
        assert!(text.name.contains("APP-"));
    }
    // The parent names its calculated range beside the row; a bar shows its dates in the lane,
    // so its beside-row text stays empty by design.
    assert!(!built.row_text(0).expect("a row").text.is_empty());
    assert!(built.row_text(1).expect("a row").text.is_empty());
    assert!(built.row_text(99).is_none());
    // The parent's name says its range is calculated.
    assert!(built.row_text(0).expect("a row").calculated);
}

/// The large data of the speed test in docs/timeline.md: 5,000 issues at four or more levels and
/// dates over about five years, and 2,000 distinct blocker links. Nothing is timed here.
fn large() -> Timeline {
    const COUNT: usize = 5_000;
    const LINKS: usize = 2_000;
    let fixed = today();
    let mut issues = Vec::with_capacity(COUNT);
    let mut levels = vec![1usize; COUNT];
    for at in 0..COUNT {
        let mut issue = issue(&at.to_string());
        let parent = if at == 0 { None } else { Some((at - 1) / 4) };
        issue.parent = parent;
        if let Some(parent) = parent {
            issue.level = u32::try_from(levels[parent] + 1).unwrap_or(1);
        }
        levels[at] = usize::try_from(issue.level).unwrap_or(1);
        if at % 7 != 0 {
            let start = fixed.add_days(-900 + i32::try_from(at * 37 % 1_800).unwrap_or(0));
            issue.start = Some(start);
            issue.due = Some(start.add_days(i32::try_from(at % 120).unwrap_or(0)));
        }
        if at % 11 == 0 {
            issue.status_category = Some("done".to_owned());
            issue.done = true;
        }
        issues.push(issue);
    }
    let mut children = vec![Vec::new(); COUNT];
    for (at, issue) in issues.iter().enumerate() {
        if let Some(parent) = issue.parent {
            children[parent].push(at);
        }
    }
    let mut links = Vec::with_capacity(LINKS);
    let mut seen = HashSet::new();
    let mut step = 0usize;
    while links.len() < LINKS && step < LINKS * 10 {
        let blocker = (step * 13) % COUNT;
        let blocked = (step * 37 + 1) % COUNT;
        step += 1;
        if blocker == blocked || !seen.insert((blocker, blocked)) {
            continue;
        }
        links.push(crate::blockers::LinkInput {
            id: format!("L{}", links.len()),
            type_name: "Blocks".to_owned(),
            source: blocker.to_string(),
            target: blocked.to_string(),
        });
    }
    assert_eq!(links.len(), LINKS);
    let mut built = TimelineInput {
        issues,
        children,
        links,
        others: Vec::new(),
    };
    built.links.shrink_to_fit();
    Timeline::build(built, fixed)
}

#[test]
fn five_thousand_issues_and_two_thousand_links_build_and_draw_a_frame() {
    let built = large();
    assert_eq!(built.issues().len(), 5_000);
    assert_eq!(built.rows(RowFilter::All).len(), 5_000);
    assert!(
        built.issues().iter().any(|issue| issue.level >= 4),
        "no four levels"
    );
    assert!(
        built
            .displays()
            .iter()
            .any(|display| display.calculated.is_some()),
        "no calculated range"
    );
    assert!(built.range().days() <= MAX_RANGE_DAYS + 2 * MARGIN_DAYS);
    let mut query = frame_query(&built);
    query.row_count = 40;
    query.show_all_blockers = true;
    let frame = built.frame(&query);
    assert_eq!(frame.rows.len(), 42);
    assert!(frame.lines.len() <= MAX_LINES);
    assert!(!frame.headings.is_empty());
    assert!(frame.today_x.is_some());
    // A selected issue gets its own links without the cap being hit by every row.
    let selected = built.issues()[10].id.clone();
    let mut query = frame_query(&built);
    query.selected = Some(selected);
    let frame = built.frame(&query);
    assert!(frame.lines.len() + frame.markers.len() <= MAX_LINES);
}

#[test]
fn the_no_dates_filter_on_the_large_data_is_one_list() {
    let built = large();
    let rows = built.rows(RowFilter::WithoutDates);
    assert!(!rows.is_empty());
    assert!(rows.iter().all(|row| {
        let issue = &built.issues()[row.index];
        issue.start.is_none() && issue.due.is_none() || row.dimmed
    }));
}
