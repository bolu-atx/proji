//! Tests for `map::camera`: the mapping, zoom, fit, the level of detail, titles cut to fit, curves and
//! hit tests.

use super::*;

#[test]
fn points_and_world_points_round_trip() {
    let camera = Camera::new(3.0, -2.0, 1.5);
    assert_eq!(
        camera.point(3.0, -2.0, 800.0, 600.0),
        (400.0, 300.0),
        "the camera point is the centre"
    );
    let (x, y) = camera.world(123.0, 456.0, 800.0, 600.0);
    let (px, py) = camera.point(x, y, 800.0, 600.0);
    assert!((px - 123.0).abs() < 1e-9 && (py - 456.0).abs() < 1e-9);
}

#[test]
fn zoom_stays_in_its_limits_and_keeps_the_point_under_the_pointer() {
    assert_eq!(Camera::new(0.0, 0.0, 100.0).zoom, MAX_ZOOM);
    assert_eq!(Camera::new(0.0, 0.0, 0.0).zoom, MIN_ZOOM);
    assert_eq!(Camera::new(f64::NAN, 0.0, f64::NAN), Camera::default());
    let camera = Camera::new(1.0, 2.0, 1.0);
    let before = camera.world(100.0, 80.0, 800.0, 600.0);
    let zoomed = camera.zoom_at(1.25, 100.0, 80.0, 800.0, 600.0);
    let after = zoomed.world(100.0, 80.0, 800.0, 600.0);
    assert!((before.0 - after.0).abs() < 1e-9 && (before.1 - after.1).abs() < 1e-9);
    assert_eq!(zoomed.zoom, 1.25);
}

#[test]
fn fit_keeps_the_bounds_clear_of_the_headers() {
    let bounds = Bounds {
        x0: 0.0,
        y0: 0.0,
        x1: 3000.0,
        y1: 900.0,
    };
    let camera = Camera::fit(Some(bounds), 1000.0, 600.0, LANE_HEADER, COLUMN_HEADER);
    let (left, top) = camera.point(bounds.x0, bounds.y0, 1000.0, 600.0);
    let (right, bottom) = camera.point(bounds.x1, bounds.y1, 1000.0, 600.0);
    assert!(
        left >= LANE_HEADER && top >= COLUMN_HEADER,
        "({left}, {top})"
    );
    assert!(right <= 1000.0 && bottom <= 600.0, "({right}, {bottom})");
    let small = Bounds {
        x0: 0.0,
        y0: 0.0,
        x1: 10.0,
        y1: 10.0,
    };
    let camera = Camera::fit(Some(small), 1000.0, 600.0, 0.0, 0.0);
    assert_eq!(camera.zoom, 1.0, "a small map is not blown up");
    assert_eq!(
        camera.point(0.0, 0.0, 1000.0, 600.0),
        (24.0, 24.0),
        "at the top left"
    );
    assert_eq!(
        Camera::fit(None, 1000.0, 600.0, 0.0, 0.0),
        Camera::default()
    );
}

#[test]
fn cards_show_less_as_the_view_zooms_out() {
    let at = |zoom: f64| Camera::new(0.0, 0.0, zoom);
    assert_eq!(at(1.0).detail(), Detail::Title);
    assert_eq!(at(0.5).detail(), Detail::Key);
    assert_eq!(at(0.2).detail(), Detail::Dot);
    assert_eq!(cut("Fix the login page", 8), "Fix the…");
    assert_eq!(cut("Short", 8), "Short");
    let long = "A very long title that never fits on one card of the map";
    let title = card_title("APP-1", long, 216.0, false, &at(1.0));
    assert!(title.ends_with('…') && title.chars().count() < long.chars().count());
    let sub = card_title("APP-1", long, 196.0, true, &at(1.0));
    assert!(
        sub.chars().count() < title.chars().count(),
        "the key shares a subtask's line"
    );
    assert_eq!(card_title("APP-1", long, 216.0, false, &at(0.5)), "");
}

#[test]
fn curves_run_from_side_to_side() {
    let path = curve((0.0, 0.0, 200.0), (300.0, 50.0, 200.0));
    assert_eq!(
        (path[0], path[1]),
        (100.0, 0.0),
        "the right side of the blocker"
    );
    assert_eq!(
        (path[6], path[7]),
        (200.0, 50.0),
        "the left side of the blocked card"
    );
    let back = curve((300.0, 0.0, 200.0), (0.0, 0.0, 200.0));
    assert_eq!((back[0], back[6]), (200.0, 100.0), "right to left mirrors");
    let same = curve((0.0, 0.0, 200.0), (0.0, 80.0, 180.0));
    assert_eq!(
        (same[0], same[6]),
        (100.0, 90.0),
        "one column: both on the right"
    );
    assert!(same[2] > same[0] && same[4] > same[6]);
}

#[test]
fn hits_land_on_cards_and_curves() {
    assert!(on_card(110.0, 105.0, 100.0, 100.0, 40.0, 24.0));
    assert!(!on_card(130.0, 100.0, 100.0, 100.0, 40.0, 24.0));
    assert!(!on_card(100.0, 100.0, 100.0, 100.0, 0.0, 0.0), "no card");
    let camera = Camera::new(0.0, 0.0, 1.0);
    let path = [0.0, 0.0, 50.0, 0.0, 50.0, 0.0, 100.0, 0.0];
    assert!(on_curve((450.0, 303.0), &path, &camera, 800.0, 600.0));
    assert!(!on_curve((450.0, 312.0), &path, &camera, 800.0, 600.0));
    assert!(
        !on_curve((450.0, 300.0), &[], &camera, 800.0, 600.0),
        "no curve"
    );
    assert!(segment_distance((50.0, 3.0), (0.0, 0.0), (100.0, 0.0)) <= 3.0 + 1e-9);
}
