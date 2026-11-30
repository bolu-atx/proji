//! The frame: only the visible rows, the headings, the grid, the weekends, today's line, and the
//! blocker lines and markers for the visible rows.

use proji_fixture::{Issue, StatusCategory};

use crate::dates::{self, Dates, Display};
use crate::day::Day;
use crate::draw::{Frame, View, frame};
use crate::links::{self, Links};
use crate::tree::Tree;
use crate::view::{FrameQuery, build};
use crate::zoom::Zoom;

/// A month frame of the visible rows `first_row .. first_row + row_count`, nothing selected.
fn query(first_row: u32, row_count: u32) -> FrameQuery {
    FrameQuery {
        zoom: "month".to_owned(),
        first_row,
        row_count,
        offset: 0.0,
        width: 800.0,
        selected: None,
        show_all_blockers: false,
    }
}

fn day(year: i32, month: u32, day_of_month: u32) -> Day {
    Day::from_ymd(year, month, day_of_month).expect("a real day")
}

fn issue(id: &str) -> Issue {
    Issue {
        id: id.to_owned(),
        key: format!("APP-{id}"),
        project: "APP".to_owned(),
        parent_id: None,
        level: 0,
        issue_type: "Issue".to_owned(),
        status: "To Do".to_owned(),
        status_category: StatusCategory::ToDo,
        title: format!("Issue {id}"),
    }
}

struct Fixture {
    issues: Vec<Issue>,
    displays: Vec<Display>,
    links: Links,
    open_rows: Vec<usize>,
    open_pos: Vec<u32>,
}

/// Four independent rows, a known date each, and three blocker links: 0 blocks 1, 1 blocks 2, and
/// 2 blocks 3 (which has no dates).
fn fixture() -> Fixture {
    let issues: Vec<Issue> = (0..4).map(|index| issue(&index.to_string())).collect();
    let children = Tree::build(&issues).children;
    let calendar = [
        Dates {
            start: Some(day(2026, 1, 1)),
            due: Some(day(2026, 1, 5)),
        },
        Dates {
            start: Some(day(2026, 1, 10)),
            due: Some(day(2026, 1, 15)),
        },
        Dates {
            start: Some(day(2026, 1, 20)),
            due: Some(day(2026, 1, 25)),
        },
        Dates {
            start: None,
            due: None,
        },
    ];
    let displays = dates::displays(&issues, &children, &calendar);
    Fixture {
        issues,
        displays,
        links: links::from_pairs(vec![(0, 1), (1, 2), (2, 3)], 4),
        open_rows: vec![0, 1, 2, 3],
        open_pos: vec![0, 1, 2, 3],
    }
}

impl Fixture {
    fn view(
        &self,
        zoom: Zoom,
        first_row: usize,
        row_count: usize,
        selected: Option<usize>,
        show_all_blockers: bool,
    ) -> View<'_> {
        View {
            zoom,
            first_row,
            row_count,
            offset: 0.0,
            width: 800.0,
            show_all_blockers,
            selected,
            today: day(2026, 1, 10),
            first_day: day(2026, 1, 1),
            days: 365,
            displays: &self.displays,
            issues: &self.issues,
            links: &self.links,
            open_rows: &self.open_rows,
            open_pos: &self.open_pos,
        }
    }

    fn frame(
        &self,
        zoom: Zoom,
        first_row: usize,
        row_count: usize,
        selected: Option<usize>,
        show_all_blockers: bool,
    ) -> Frame {
        frame(&self.view(zoom, first_row, row_count, selected, show_all_blockers))
    }
}

#[test]
fn a_frame_draws_only_the_rows_the_list_asks_for() {
    let mut timeline = build();
    let open = timeline.parent_ids();
    let rows = timeline.rows(open.clone());
    assert!(rows.len() > 5_000 - 20, "most rows start open");
    let first = timeline.frame(query(0, 20));
    assert_eq!(first.rows.len(), 20);
    assert_eq!(first.rows[0].id, rows[0].id);
    assert_eq!(first.rows[19].id, rows[19].id);
    let later = timeline.frame(query(100, 20));
    assert_eq!(later.first_row, 100);
    assert_eq!(later.rows[0].id, rows[100].id);
    assert_ne!(first.rows[0].id, later.rows[0].id);
    // The whole tree is never in one frame.
    assert!(first.rows.len() < rows.len());
    assert!(
        first
            .summary
            .starts_with(&format!("{} rows, 20 visible", rows.len()))
    );
}

#[test]
fn a_one_day_bar_is_one_day_wide_at_every_zoom() {
    let mut fixture = fixture();
    fixture.displays[0] = Display {
        start: Some(day(2026, 1, 1)),
        due: Some(day(2026, 1, 1)),
        calculated: None,
        children_outside: false,
    };
    for zoom in [Zoom::Week, Zoom::Month, Zoom::Quarter] {
        let drawn = fixture.frame(zoom, 0, 1, None, false);
        assert_eq!(drawn.rows[0].kind, "bar");
        assert_eq!(drawn.rows[0].x, 0.0);
        assert!((drawn.rows[0].width - zoom.points_per_day()).abs() < 0.001);
        // The bounds are the same days at every zoom: only the points per day change.
        assert_eq!(drawn.content_width, 365.0 * zoom.points_per_day());
    }
}

#[test]
fn month_and_quarter_headings_say_the_cell() {
    let fixture = fixture();
    let month = fixture.frame(Zoom::Month, 0, 1, None, false);
    assert_eq!(month.headings[0].label, "Jan 2026");
    assert_eq!(month.headings[1].label, "Feb");
    assert_eq!(month.grid.len(), month.headings.len());
    // January has 31 days at 8 points a day.
    assert!((month.headings[0].width - 31.0 * 8.0).abs() < 0.01);
    let quarter = fixture.frame(Zoom::Quarter, 0, 1, None, false);
    assert_eq!(quarter.headings[0].label, "Q1 2026");
    let week = fixture.frame(Zoom::Week, 0, 1, None, false);
    // 2026-01-01 is a Thursday, so its week's heading starts on Monday, 29 December.
    assert_eq!(week.headings[0].label, "29 Dec");
}

#[test]
fn weekends_are_banded_only_in_the_week_zoom() {
    let fixture = fixture();
    let week = fixture.frame(Zoom::Week, 0, 1, None, false);
    assert!(!week.weekends.is_empty());
    for band in &week.weekends {
        assert!(band.width > 0.0);
        assert!(band.width <= 2.0 * Zoom::Week.points_per_day() + 0.001);
    }
    for zoom in [Zoom::Month, Zoom::Quarter] {
        assert!(fixture.frame(zoom, 0, 1, None, false).weekends.is_empty());
    }
}

#[test]
fn today_has_a_line_in_the_range() {
    let fixture = fixture();
    let drawn = fixture.frame(Zoom::Month, 0, 1, None, false);
    // 2026-01-10 is the tenth day: 9 days in, and the line is in the middle of the day.
    let x = drawn.today_x.expect("today is in the range");
    assert!((x - (9.0 * 8.0 + 4.0)).abs() < 0.01);
}

#[test]
fn a_blocker_line_needs_both_ends_visible() {
    let fixture = fixture();
    let drawn = fixture.frame(Zoom::Month, 0, 4, None, true);
    assert_eq!(drawn.blocks.len(), 2);
    assert_eq!(drawn.blocks[0].from_row, 0);
    assert_eq!(drawn.blocks[0].to_row, 1);
    assert_eq!(drawn.blocks[1].from_row, 1);
    assert_eq!(drawn.blocks[1].to_row, 2);
    // 2 blocks 3, and 3 has no dates: a marker at 2 with 3's key.
    assert_eq!(drawn.markers.len(), 1);
    assert_eq!(drawn.markers[0].row, 2);
    assert_eq!(drawn.markers[0].key, "APP-3");
}

#[test]
fn one_visible_end_gets_a_marker_and_no_line() {
    let fixture = fixture();
    let drawn = fixture.frame(Zoom::Month, 0, 2, None, true);
    // 0 and 1 are visible: their link is a line. 1 and 2: only 1 is visible, so a marker at 1.
    // 2 and 3: neither is visible, so nothing.
    assert_eq!(drawn.blocks.len(), 1);
    assert_eq!(drawn.markers.len(), 1);
    assert_eq!(drawn.markers[0].row, 1);
    assert_eq!(drawn.markers[0].key, "APP-2");
}

#[test]
fn neither_end_visible_draws_nothing() {
    let known = fixture();
    let drawn = known.frame(Zoom::Month, 0, 1, None, true);
    // 0 blocks 1: only 0 is visible, so a marker with the key of 1. The other two links have no visible end.
    assert_eq!(drawn.blocks.len(), 0);
    assert_eq!(drawn.markers.len(), 1);
    assert_eq!(drawn.markers[0].row, 0);
    assert_eq!(drawn.markers[0].key, "APP-1");
    let none = Fixture {
        links: links::from_pairs(vec![(2, 3)], 4),
        ..known
    };
    let drawn = none.frame(Zoom::Month, 0, 2, None, true);
    assert!(drawn.blocks.is_empty());
    assert!(drawn.markers.is_empty());
}

#[test]
fn blocker_lines_start_hidden_and_the_selection_shows_its_own() {
    let fixture = fixture();
    let hidden = fixture.frame(Zoom::Month, 0, 4, None, false);
    assert!(hidden.blocks.is_empty());
    assert!(hidden.markers.is_empty());
    let selected = fixture.frame(Zoom::Month, 0, 4, Some(1), false);
    assert_eq!(selected.blocks.len(), 2);
    assert!(selected.markers.is_empty());
}
