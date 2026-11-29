//! The three zoom levels: names, points per day, cells and heading labels.

use crate::timeline::test_data::day;
use crate::timeline::zoom::{POINTS_PER_DAY, Zoom};

#[test]
fn the_names_round_trip_and_the_ends_stay_there() {
    for zoom in Zoom::ALL {
        assert_eq!(Zoom::parse(zoom.name()), Some(zoom));
    }
    assert_eq!(Zoom::parse("year"), None);
    assert_eq!(Zoom::parse(""), None);
    assert_eq!(Zoom::Week.inward(), Zoom::Week);
    assert_eq!(Zoom::Month.inward(), Zoom::Week);
    assert_eq!(Zoom::Quarter.inward(), Zoom::Month);
    assert_eq!(Zoom::Week.outward(), Zoom::Month);
    assert_eq!(Zoom::Month.outward(), Zoom::Quarter);
    assert_eq!(Zoom::Quarter.outward(), Zoom::Quarter);
}

#[test]
fn the_points_per_day_are_fixed_and_grow_inward() {
    assert_eq!(Zoom::Week.points_per_day(), 24.0);
    assert_eq!(Zoom::Month.points_per_day(), 8.0);
    assert_eq!(Zoom::Quarter.points_per_day(), 3.0);
    assert_eq!(POINTS_PER_DAY, [24.0, 8.0, 3.0]);
    assert!(Zoom::Week.points_per_day() > Zoom::Month.points_per_day());
    assert!(Zoom::Month.points_per_day() > Zoom::Quarter.points_per_day());
}

#[test]
fn week_cells_start_on_monday() {
    // 2026-06-15 is a Monday, so a week cell starts on it.
    let monday = day("2026-06-15");
    assert_eq!(Zoom::Week.cell_start(monday), monday);
    assert_eq!(Zoom::Week.cell_start(day("2026-06-17")), monday);
    assert_eq!(Zoom::Week.cell_start(day("2026-06-21")), monday);
    assert_eq!(Zoom::Week.next_cell(monday), day("2026-06-22"));
    assert_eq!(Zoom::Week.next_cell(day("2026-06-17")), day("2026-06-22"));
}

#[test]
fn month_cells_start_on_the_first_and_cross_years() {
    assert_eq!(Zoom::Month.cell_start(day("2026-06-15")), day("2026-06-01"));
    assert_eq!(Zoom::Month.next_cell(day("2026-06-15")), day("2026-07-01"));
    assert_eq!(Zoom::Month.next_cell(day("2026-12-10")), day("2027-01-01"));
    assert_eq!(Zoom::Month.next_cell(day("2024-01-31")), day("2024-02-01"));
}

#[test]
fn quarter_cells_start_in_january_april_july_and_october() {
    for (date, first) in [
        ("2026-01-01", "2026-01-01"),
        ("2026-02-15", "2026-01-01"),
        ("2026-04-01", "2026-04-01"),
        ("2026-06-15", "2026-04-01"),
        ("2026-09-30", "2026-07-01"),
        ("2026-10-01", "2026-10-01"),
        ("2026-12-31", "2026-10-01"),
    ] {
        assert_eq!(Zoom::Quarter.cell_start(day(date)), day(first), "{date}");
    }
    assert_eq!(
        Zoom::Quarter.next_cell(day("2026-11-10")),
        day("2027-01-01")
    );
    assert_eq!(
        Zoom::Quarter.next_cell(day("2026-02-01")),
        day("2026-04-01")
    );
}

#[test]
fn heading_labels_say_the_year_only_when_it_is_not_this_year() {
    assert_eq!(Zoom::Week.label(day("2026-06-16"), 2026), "16 Jun");
    assert_eq!(Zoom::Week.label(day("2025-06-16"), 2026), "16 Jun 2025");
    assert_eq!(Zoom::Month.label(day("2026-06-01"), 2026), "Jun");
    assert_eq!(Zoom::Month.label(day("2026-01-01"), 2026), "Jan 2026");
    assert_eq!(Zoom::Month.label(day("2027-01-01"), 2026), "Jan 2027");
    assert_eq!(Zoom::Month.label(day("2025-07-01"), 2026), "Jul 2025");
    assert_eq!(Zoom::Quarter.label(day("2026-04-01"), 2026), "Q2 2026");
}

#[test]
fn every_cell_is_later_than_the_one_before_it() {
    for zoom in Zoom::ALL {
        let mut cell = zoom.cell_start(day("2025-11-01"));
        for _ in 0..60 {
            let next = zoom.next_cell(cell);
            assert!(next > cell, "{} {} {}", zoom.name(), cell, next);
            // The next cell starts on its own first day, so a heading never repeats a cell.
            assert_eq!(zoom.cell_start(next), next);
            cell = next;
        }
    }
}
