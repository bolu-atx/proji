//! One frame: only the rows around the viewport, the bars at each zoom, the headings, the grid,
//! the weekend bands, today's line and the no-dates filter.

use crate::timeline::test_data::{dated, day, family, frame_query, issue, timeline, with_dates};
use crate::timeline::{DatePosition, ROW_MARGIN, RowFilter, Shape, Timeline, Zoom};

fn close(left: f64, right: f64) -> bool {
    (left - right).abs() < 1e-9
}

fn x_of(timeline: &Timeline, text: &str, zoom: Zoom) -> f64 {
    (f64::from(day(text).days()) - f64::from(timeline.range().first.days())) * zoom.points_per_day()
}

#[test]
fn a_one_day_bar_covers_exactly_one_day_at_every_zoom() {
    let issues = vec![dated("1", Some("2026-03-10"), Some("2026-03-10"))];
    let timeline = timeline(issues, vec![Vec::new()]);
    for zoom in Zoom::ALL {
        let mut query = frame_query(&timeline);
        query.zoom = zoom;
        let frame = timeline.frame(&query);
        let row = &frame.rows[0];
        assert_eq!(row.shape, Shape::Bar, "{}", zoom.name());
        assert!(
            close(row.width, zoom.points_per_day()),
            "{} {}",
            zoom.name(),
            row.width
        );
        assert!(
            close(row.x, x_of(&timeline, "2026-03-10", zoom)),
            "{}",
            zoom.name()
        );
    }
}

#[test]
fn a_bar_ends_at_the_end_of_its_due_day() {
    let issues = vec![dated("1", Some("2026-03-10"), Some("2026-03-12"))];
    let timeline = timeline(issues, vec![Vec::new()]);
    let frame = timeline.frame(&frame_query(&timeline));
    let row = &frame.rows[0];
    assert!(close(row.x, x_of(&timeline, "2026-03-10", Zoom::Month)));
    assert!(close(row.width, 3.0 * 8.0));
    // Nothing is drawn past the end of 12 March.
    assert!(close(
        row.x + row.width,
        x_of(&timeline, "2026-03-13", Zoom::Month)
    ));
}

#[test]
fn each_shape_gets_its_own_drawing() {
    let issues = vec![
        dated("1", Some("2026-03-01"), Some("2026-03-05")),
        dated("2", None, Some("2026-03-10")),
        dated("3", Some("2026-03-15"), None),
        issue("4"),
        with_dates(issue("5"), Some("2026-03-20"), Some("2026-03-19")),
    ];
    let timeline = timeline(issues, vec![Vec::new(); 5]);
    let frame = timeline.frame(&frame_query(&timeline));
    let shapes: Vec<Shape> = frame.rows.iter().map(|row| row.shape).collect();
    assert_eq!(
        shapes,
        [
            Shape::Bar,
            Shape::DueOnly,
            Shape::StartOnly,
            Shape::NoDates,
            Shape::Invalid
        ]
    );
    // A diamond sits in the middle of its day; a start marker on its first point.
    assert!(close(
        frame.rows[1].x,
        x_of(&timeline, "2026-03-10", Zoom::Month) + 4.0
    ));
    assert!(close(
        frame.rows[2].x,
        x_of(&timeline, "2026-03-15", Zoom::Month)
    ));
    assert_eq!(frame.rows[3].x, 0.0);
    assert_eq!(frame.rows[4].width, 0.0);
    assert_eq!(
        frame.rows[4].warning.as_deref(),
        Some("Start after due: Mar 20 is after Mar 19")
    );
}

#[test]
fn only_the_rows_in_and_around_the_viewport_are_returned() {
    let issues: Vec<_> = (0..1_000)
        .map(|at| dated(&at.to_string(), Some("2026-01-05"), Some("2026-01-06")))
        .collect();
    let timeline = timeline(issues, vec![Vec::new(); 1_000]);
    let mut query = frame_query(&timeline);
    query.first_row = 500;
    query.row_count = 30;
    let frame = timeline.frame(&query);
    assert_eq!(frame.total_rows, 1_000);
    assert_eq!(frame.first_row, 500 - ROW_MARGIN);
    assert_eq!(frame.row_count, 30 + 2 * ROW_MARGIN);
    assert_eq!(frame.rows.first().map(|row| row.row), Some(498));
    assert_eq!(frame.rows.last().map(|row| row.row), Some(531));
}

#[test]
fn a_row_list_shorter_than_the_viewport_is_drawn_once() {
    let issues = vec![issue("1"), issue("2")];
    let timeline = timeline(issues, vec![Vec::new(); 2]);
    let mut query = frame_query(&timeline);
    query.row_count = 500;
    let frame = timeline.frame(&query);
    assert_eq!(frame.rows.len(), 2);
    assert_eq!(frame.first_row, 0);
    assert_eq!(frame.row_count, 2);
    // Asking past the end returns nothing, not a panic.
    query.first_row = 99;
    let frame = timeline.frame(&query);
    assert!(frame.rows.is_empty());
}

#[test]
fn the_headings_and_the_grid_lines_follow_the_zoom() {
    for (zoom, label) in [
        (Zoom::Week, "13 Apr"),
        (Zoom::Month, "Apr"),
        (Zoom::Quarter, "Q2 2026"),
    ] {
        let timeline = timeline(
            vec![dated("1", Some("2026-05-01"), Some("2026-07-01"))],
            vec![Vec::new()],
        );
        let mut query = frame_query(&timeline);
        query.zoom = zoom;
        let frame = timeline.frame(&query);
        assert!(!frame.headings.is_empty(), "{}", zoom.name());
        assert_eq!(frame.headings.len(), frame.grid.len());
        for (heading, grid) in frame.headings.iter().zip(&frame.grid) {
            assert!(close(heading.x, *grid));
            assert!(heading.width > 0.0);
        }
        assert_eq!(frame.headings[0].label, label);
        // The first heading cell starts at or before the range's first day.
        assert!(frame.grid[0] <= 1e-9);
    }
}

#[test]
fn the_visible_days_cover_the_viewport_with_a_margin() {
    let timeline = timeline(
        vec![dated("1", Some("2026-01-01"), Some("2026-12-31"))],
        vec![Vec::new()],
    );
    let mut query = frame_query(&timeline);
    query.zoom = Zoom::Week;
    query.position = DatePosition::from_day(day("2026-06-01"));
    let frame = timeline.frame(&query);
    let points_per_day = query.zoom.points_per_day();
    // The left edge of the lane, in days from the range's first day.
    let left = query.position.days() - f64::from(timeline.range().first.days());
    let last = left + query.width / points_per_day;
    // A heading cell covers the first visible day, and one covers the last.
    let first_x = left * points_per_day;
    assert!(frame.headings[0].x <= first_x);
    assert!(
        frame
            .headings
            .iter()
            .any(|cell| cell.x <= first_x && cell.x + cell.width > first_x),
        "a heading covers the first visible day"
    );
    let last_heading = frame.headings.last().expect("a heading");
    assert!(last_heading.x + last_heading.width >= last * points_per_day);
    // The margin means the grid starts before the viewport.
    assert!(frame.grid[0] < left * points_per_day);
}

#[test]
fn weekends_show_only_in_the_week_view() {
    let timeline = timeline(
        vec![dated("1", Some("2026-06-01"), Some("2026-06-30"))],
        vec![Vec::new()],
    );
    let mut query = frame_query(&timeline);
    query.zoom = Zoom::Week;
    query.position = DatePosition::from_day(day("2026-06-01"));
    let frame = timeline.frame(&query);
    assert!(!frame.weekends.is_empty());
    assert!(frame.weekends.iter().all(|band| band.width > 0.0));
    for zoom in [Zoom::Month, Zoom::Quarter] {
        let mut query = frame_query(&timeline);
        query.zoom = zoom;
        let frame = timeline.frame(&query);
        assert!(frame.weekends.is_empty(), "{}", zoom.name());
    }
}

#[test]
fn todays_line_sits_in_the_middle_of_today() {
    let timeline = timeline(vec![issue("1")], vec![Vec::new()]);
    let mut query = frame_query(&timeline);
    query.zoom = Zoom::Month;
    query.position = DatePosition::midday(day("2026-06-15"));
    let frame = timeline.frame(&query);
    let expected = x_of(&timeline, "2026-06-15", Zoom::Month) + 4.0;
    assert!(frame.today_x.is_some_and(|x| close(x, expected)));
}

#[test]
fn the_offset_comes_from_the_saved_date() {
    let timeline = timeline(
        vec![dated("1", Some("2026-01-01"), Some("2026-12-01"))],
        vec![Vec::new()],
    );
    let mut query = frame_query(&timeline);
    query.zoom = Zoom::Month;
    query.position = DatePosition::from_day(day("2026-03-01"));
    let frame = timeline.frame(&query);
    assert_eq!(frame.position, query.position);
    assert!(close(
        frame.offset,
        x_of(&timeline, "2026-03-01", Zoom::Month)
    ));
    // A position past the end is clamped and returned, so it can be saved again.
    query.position = DatePosition::new(99_999.0);
    let frame = timeline.frame(&query);
    assert!(frame.position.days() < 99_999.0);
    assert!(close(frame.offset + query.width, frame.content_width));
}

#[test]
fn the_no_dates_filter_draws_the_parents_dimmed() {
    let mut issues = vec![
        dated("0", Some("2026-01-01"), Some("2026-02-01")),
        issue("1"),
        dated("2", Some("2026-03-01"), Some("2026-03-02")),
    ];
    issues[1].parent = Some(0);
    let timeline = timeline(issues, family(&[None, Some(0), Some(0)]));
    let mut query = frame_query(&timeline);
    query.filter = RowFilter::WithoutDates;
    let frame = timeline.frame(&query);
    assert_eq!(frame.total_rows, 2);
    assert_eq!(frame.rows.len(), 2);
    assert!(frame.rows[0].dimmed);
    assert!(!frame.rows[1].dimmed);
}

#[test]
fn the_selected_row_is_marked() {
    let issues = vec![issue("1"), issue("2"), issue("3")];
    let timeline = timeline(issues, vec![Vec::new(); 3]);
    let mut query = frame_query(&timeline);
    query.selected = Some("2".to_owned());
    let frame = timeline.frame(&query);
    assert_eq!(frame.selected_row, Some(1));
    assert!(frame.rows[1].selected);
    assert!(!frame.rows[0].selected);
}

#[test]
fn an_issue_outside_the_range_has_a_marker_and_no_drawn_bar() {
    let issues = vec![dated("1", Some("2999-01-01"), Some("2999-01-02"))];
    let timeline = timeline(issues, vec![Vec::new()]);
    let frame = timeline.frame(&frame_query(&timeline));
    let row = &frame.rows[0];
    assert_eq!(row.x, 0.0);
    assert_eq!(row.width, 0.0);
    let marker = row.out_of_range.as_ref().expect("a marker");
    assert!(marker.text.contains("Jan 2, 2999"));
}

#[test]
fn a_row_with_dates_in_the_range_has_no_marker() {
    let issues = vec![dated("1", Some("2026-01-01"), Some("2026-01-02"))];
    let timeline = timeline(issues, vec![Vec::new()]);
    let frame = timeline.frame(&frame_query(&timeline));
    assert!(frame.rows[0].out_of_range.is_none());
}

#[test]
fn a_bar_cut_at_the_range_edge_says_so() {
    let issues = vec![dated("1", Some("2000-01-01"), Some("2026-03-10"))];
    let timeline = timeline(issues, vec![Vec::new()]);
    let frame = timeline.frame(&frame_query(&timeline));
    let row = &frame.rows[0];
    assert_eq!(row.x, 0.0);
    assert!(row.width > 0.0);
    let marker = row.out_of_range.as_ref().expect("a range marker");
    assert!(marker.text.contains("Jan 1, 2000"), "{}", marker.text);
}
