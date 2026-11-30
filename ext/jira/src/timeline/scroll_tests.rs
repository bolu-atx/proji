//! Scroll positions saved as dates: zooming, today, going to dates, panning and clamping.

use crate::timeline::scroll::{
    DatePosition, PAN_FRACTION, Viewport, clamp, go_to_dates, go_to_today, offset_of, pan, state,
    zoom_step,
};
use crate::timeline::test_data::{day, year_2026};
use crate::timeline::{Range, Zoom};

fn close(left: f64, right: f64) -> bool {
    (left - right).abs() < 1e-3
}

fn viewport(zoom: Zoom, position: DatePosition, width: f64) -> Viewport {
    Viewport {
        zoom,
        position,
        width,
    }
}

/// The day at the middle of the viewport.
fn middle(state: &crate::timeline::ScrollState) -> f64 {
    state.position.days() + viewport_days(state.zoom) / 2.0
}

fn viewport_days(zoom: Zoom) -> f64 {
    1_000.0 / zoom.points_per_day()
}

#[test]
fn a_position_is_a_day_number_with_a_fraction() {
    assert_eq!(DatePosition::new(20_600.25).days(), 20_600.25);
    let number = f64::from(day("2026-06-15").days());
    assert_eq!(DatePosition::from_day(day("2026-06-15")).days(), number);
    assert_eq!(DatePosition::midday(day("2026-06-15")).days(), number + 0.5);
    assert_eq!(
        DatePosition::midday(day("2026-06-15")).day(),
        day("2026-06-15")
    );
    // The fraction is kept to a second of a day, so it cannot drift.
    let third = DatePosition::new(1.0 / 3.0);
    let seconds = (third.days() * 86_400.0).round();
    assert!(close(third.days() * 86_400.0, seconds));
}

#[test]
fn a_position_outside_the_range_is_clamped() {
    let range = year_2026();
    let first = clamp(DatePosition::new(-5_000.0), range, Zoom::Month, 1_000.0);
    assert_eq!(first, DatePosition::from_day(range.first));
    let last = clamp(DatePosition::new(99_999.0), range, Zoom::Month, 1_000.0);
    // The last day ends at the right edge.
    let offset = offset_of(last, range, Zoom::Month);
    assert!(close(offset + 1_000.0, f64::from(range.days()) * 8.0));
}

#[test]
fn the_offset_follows_the_position_and_the_zoom() {
    let range = year_2026();
    let position = DatePosition::from_day(day("2026-01-11"));
    let month = state(position, range, Zoom::Month, 1_000.0);
    assert!(close(month.offset, 80.0));
    let week = state(position, range, Zoom::Week, 1_000.0);
    assert!(close(week.offset, 240.0));
    let quarter = state(position, range, Zoom::Quarter, 1_000.0);
    assert!(close(quarter.offset, 30.0));
    assert_eq!(month.zoom, Zoom::Month);
}

#[test]
fn zoom_keeps_the_middle_date_in_the_middle() {
    let range = year_2026();
    let start = state(
        DatePosition::from_day(day("2026-03-01")),
        range,
        Zoom::Month,
        1_000.0,
    );
    let before = middle(&start);
    let inward = zoom_step(
        viewport(start.zoom, start.position, 1_000.0),
        range,
        true,
        None,
    );
    assert_eq!(inward.zoom, Zoom::Week);
    assert!(close(middle(&inward), before));
    // And back again: the same date at the left edge.
    let outward = zoom_step(
        viewport(inward.zoom, inward.position, 1_000.0),
        range,
        false,
        None,
    );
    assert_eq!(outward.zoom, Zoom::Month);
    assert!(close(outward.position.days(), start.position.days()));
    assert!(close(outward.offset, start.offset));
}

#[test]
fn zoom_keeps_the_selected_dates_where_they_are() {
    let range = year_2026();
    let selected = (day("2026-04-02"), day("2026-04-04"));
    let center = (f64::from(selected.0.days()) + f64::from(selected.1.days()) + 1.0) / 2.0;
    let start = state(
        DatePosition::new(center - viewport_days(Zoom::Month) / 2.0),
        range,
        Zoom::Month,
        1_000.0,
    );
    let inward = zoom_step(
        viewport(Zoom::Month, start.position, 1_000.0),
        range,
        true,
        Some(selected),
    );
    assert_eq!(inward.zoom, Zoom::Week);
    assert!(close(
        (center - inward.position.days()) / viewport_days(inward.zoom),
        0.5
    ));
    // And out again from a week view with the same dates in the middle.
    let week = state(
        DatePosition::new(center - viewport_days(Zoom::Week) / 2.0),
        range,
        Zoom::Week,
        1_000.0,
    );
    let outward = zoom_step(
        viewport(Zoom::Week, week.position, 1_000.0),
        range,
        false,
        Some(selected),
    );
    assert_eq!(outward.zoom, Zoom::Month);
    assert!(close(
        (center - outward.position.days()) / viewport_days(outward.zoom),
        0.5
    ));
}

#[test]
fn zoom_uses_the_middle_when_the_selected_dates_are_off_screen() {
    let range = year_2026();
    let start = state(
        DatePosition::from_day(range.first),
        range,
        Zoom::Month,
        1_000.0,
    );
    let before = middle(&start);
    let moved = zoom_step(
        viewport(start.zoom, start.position, 1_000.0),
        range,
        true,
        Some((day("2026-11-01"), day("2026-11-10"))),
    );
    assert!(close(middle(&moved), before));
}

#[test]
fn zooming_at_the_ends_stays_inside_the_range() {
    let range = year_2026();
    let left = state(
        DatePosition::from_day(range.first),
        range,
        Zoom::Week,
        1_000.0,
    );
    let moved = zoom_step(
        viewport(left.zoom, left.position, 1_000.0),
        range,
        false,
        None,
    );
    assert!(moved.position.days() >= f64::from(range.first.days()));
    let right = state(DatePosition::new(99_999.0), range, Zoom::Month, 1_000.0);
    let moved = zoom_step(
        viewport(right.zoom, right.position, 1_000.0),
        range,
        true,
        None,
    );
    assert!(moved.position.days() <= 99_999.0);
    let offset = offset_of(moved.position, range, moved.zoom);
    assert!(offset <= f64::from(range.days()) * moved.zoom.points_per_day());
}

#[test]
fn go_to_today_puts_today_in_the_middle() {
    // Wide enough that today can be centered at every zoom, even the least detailed one.
    let range = Range {
        first: day("2025-01-01"),
        last: day("2027-12-31"),
    };
    for zoom in Zoom::ALL {
        let today = day("2026-06-15");
        let moved = go_to_today(
            viewport(zoom, DatePosition::from_day(range.first), 1_000.0),
            range,
            today,
        );
        assert_eq!(moved.zoom, zoom);
        assert!(close(middle(&moved), DatePosition::midday(today).days()));
    }
}

#[test]
fn go_to_dates_centers_them_and_starts_at_ones_too_wide_for_the_lane() {
    let range = year_2026();
    let view = viewport(Zoom::Month, DatePosition::from_day(range.first), 1_000.0);
    let small = go_to_dates(view, range, (day("2026-05-01"), day("2026-05-10")));
    let center =
        (f64::from(day("2026-05-01").days()) + f64::from(day("2026-05-10").days()) + 1.0) / 2.0;
    assert!(close(
        small.position.days() + viewport_days(Zoom::Month) / 2.0,
        center
    ));
    // Wider than the lane at the week zoom: it starts at their first day.
    let wide = viewport(Zoom::Week, DatePosition::from_day(range.first), 1_000.0);
    let moved = go_to_dates(wide, range, (day("2026-04-01"), day("2026-12-01")));
    assert_eq!(moved.position, DatePosition::from_day(day("2026-04-01")));
}

#[test]
fn panning_moves_by_a_part_of_the_width_both_ways() {
    let range = year_2026();
    let middle_position = DatePosition::from_day(day("2026-05-01"));
    let view = viewport(Zoom::Month, middle_position, 1_000.0);
    let later = pan(view, range, PAN_FRACTION);
    assert!(close(
        later.position.days() - middle_position.days(),
        0.8 * viewport_days(Zoom::Month)
    ));
    let earlier = pan(view, range, -PAN_FRACTION);
    assert!(close(
        middle_position.days() - earlier.position.days(),
        0.8 * viewport_days(Zoom::Month)
    ));
}

#[test]
fn panning_stops_at_each_end() {
    let range = year_2026();
    let left = viewport(Zoom::Month, DatePosition::from_day(range.first), 1_000.0);
    let earlier = pan(left, range, -PAN_FRACTION);
    assert_eq!(earlier.position, DatePosition::from_day(range.first));
    let right = clamp(DatePosition::new(99_999.0), range, Zoom::Month, 1_000.0);
    let later = pan(viewport(Zoom::Month, right, 1_000.0), range, PAN_FRACTION);
    assert_eq!(later.position, right);
}

#[test]
fn a_range_narrower_than_the_viewport_stays_at_its_first_day() {
    let range = Range {
        first: day("2026-01-01"),
        last: day("2026-01-10"),
    };
    for zoom in Zoom::ALL {
        let moved = state(DatePosition::new(20_000.0), range, zoom, 1_000.0);
        assert_eq!(moved.position, DatePosition::from_day(range.first));
        assert_eq!(moved.offset, 0.0);
    }
}

#[test]
fn a_negative_width_is_safe() {
    let range = year_2026();
    let moved = state(
        DatePosition::from_day(day("2026-06-01")),
        range,
        Zoom::Month,
        -10.0,
    );
    assert!(moved.offset >= 0.0);
    let moved = clamp(DatePosition::new(f64::NAN), range, Zoom::Month, 1_000.0);
    assert!(close(moved.days(), f64::from(range.first.days())));
}
