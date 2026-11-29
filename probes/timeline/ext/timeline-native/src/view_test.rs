//! The zoom anchor, the clamped offsets, today's place and the flattening kept for an open state.

use crate::dates;
use crate::day::Day;
use crate::view::{build, today, zoom_to};
use crate::zoom::Zoom;

fn day(year: i32, month: u32, day_of_month: u32) -> Day {
    Day::from_ymd(year, month, day_of_month).expect("a real day")
}

#[test]
fn zooming_out_keeps_the_center_day() {
    let first = day(2026, 1, 1);
    let before = (2_000.0 + 400.0) / Zoom::Month.points_per_day();
    let result = zoom_to(Zoom::Month, false, 2_000.0, 800.0, None, first, 3_650);
    assert_eq!(result.zoom, "quarter");
    let after = (result.offset + 400.0) / Zoom::Quarter.points_per_day();
    assert!((before - after).abs() < 0.01, "{before} vs {after}");
}

#[test]
fn zooming_in_keeps_the_selected_date_at_its_screen_x() {
    let first = day(2026, 1, 1);
    let anchor = first.add(275);
    let screen = 275.0 * Zoom::Month.points_per_day() - 2_000.0;
    assert!((screen - 200.0).abs() < 0.01);
    let result = zoom_to(
        Zoom::Month,
        true,
        2_000.0,
        800.0,
        Some(anchor),
        first,
        3_650,
    );
    assert_eq!(result.zoom, "week");
    let moved = 275.0 * Zoom::Week.points_per_day() - result.offset;
    assert!((moved - screen).abs() < 0.01, "{moved} vs {screen}");
}

#[test]
fn a_selected_date_off_screen_keeps_the_center() {
    let first = day(2026, 1, 1);
    // The first date is far to the left of the viewport.
    let anchor = first;
    let before = (2_000.0 + 400.0) / Zoom::Month.points_per_day();
    let result = zoom_to(
        Zoom::Month,
        true,
        2_000.0,
        800.0,
        Some(anchor),
        first,
        3_650,
    );
    let after = (result.offset + 400.0) / Zoom::Week.points_per_day();
    assert!((before - after).abs() < 0.01);
}

#[test]
fn the_ends_of_the_zoom_range_do_not_move() {
    let first = day(2026, 1, 1);
    let inward = zoom_to(Zoom::Week, true, 123.0, 800.0, None, first, 3_650);
    assert_eq!(inward.zoom, "week");
    assert!((inward.offset - 123.0).abs() < 0.01);
    let outward = zoom_to(Zoom::Quarter, false, 123.0, 800.0, None, first, 3_650);
    assert_eq!(outward.zoom, "quarter");
    assert!((outward.offset - 123.0).abs() < 0.01);
}

#[test]
fn zooming_keeps_the_offset_inside_the_content() {
    let first = day(2026, 1, 1);
    // The new offset would be negative.
    let start = zoom_to(Zoom::Month, false, 0.0, 800.0, None, first, 3_650);
    assert_eq!(start.offset, 0.0);
    // The new offset would be past the end.
    let days = 3_650;
    let end = zoom_to(Zoom::Month, true, 1_000_000.0, 800.0, None, first, days);
    let most = days as f32 * Zoom::Week.points_per_day() - 800.0;
    assert!((end.offset - most).abs() < 0.01);
}

#[test]
fn today_is_centered_and_the_offset_is_clamped() {
    let timeline = build();
    let first = dates::range_start(today());
    let offset = timeline.today_offset("month".to_owned(), 800.0);
    let center = (offset + 400.0) / Zoom::Month.points_per_day();
    // The line is in the middle of today's day, so the center is half a day past its start.
    assert!((center - (today().days() - first.days()) as f32 - 0.5).abs() < 0.01);
    // Scrolling earlier than the start does not go past it.
    assert_eq!(
        timeline.scroll_by("month".to_owned(), 0.0, 800.0, -50.0),
        0.0
    );
    // A scroll inside the range moves by exactly the asked points.
    assert!((timeline.scroll_by("month".to_owned(), 0.0, 800.0, 640.0) - 640.0).abs() < 0.01);
}

#[test]
fn an_open_state_is_flattened_once() {
    let mut timeline = build();
    let open = timeline.parent_ids();
    let rows = timeline.rows(open.clone());
    let again = timeline.rows(open.clone());
    assert_eq!(rows, again);
    assert!(rows.len() > 1_000);
    // Closing the first row takes its children out of the list.
    let first = rows[0].id.clone();
    let child = rows[1].id.clone();
    let closed: Vec<String> = open.into_iter().filter(|id| *id != first).collect();
    let fewer = timeline.rows(closed);
    assert!(fewer.len() < rows.len());
    assert!(fewer.iter().all(|row| row.id != child));
}
