//! Tests for `map::camera`, ported from ghit's `core/map.rs` tests without the terminal cells.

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
fn fit_keeps_every_point_in_view() {
    let points = [(-30.0, -5.0), (40.0, 12.0), (0.0, 0.0)];
    let camera = Camera::fit(&points, 1000.0, 600.0);
    for (x, y) in points {
        let (px, py) = camera.point(x, y, 1000.0, 600.0);
        assert!(
            (0.0..1000.0).contains(&px) && (0.0..600.0).contains(&py),
            "({x}, {y}) at ({px}, {py})"
        );
    }
    assert_eq!(Camera::fit(&[], 1000.0, 600.0), Camera::default());
    assert!(
        Camera::fit(&[(0.0, 0.0), (1.0, 0.0)], 1000.0, 600.0).zoom <= 1.5,
        "a small map is not blown up"
    );
}

#[test]
fn labels_shrink_as_the_view_zooms_out() {
    let at = |zoom: f64| Camera::new(0.0, 0.0, zoom).detail();
    assert_eq!(at(1.0), Detail::Title(18));
    assert_eq!(at(4.0), Detail::Title(24));
    assert_eq!(at(0.5), Detail::Key);
    assert_eq!(at(0.2), Detail::Dot);
    assert_eq!(
        label("APP-1", "Fix the login page", Detail::Title(8)),
        "APP-1 Fix the…"
    );
    assert_eq!(label("APP-1", "Short", Detail::Title(8)), "APP-1 Short");
    assert_eq!(label("APP-1", "", Detail::Title(8)), "APP-1");
    assert_eq!(label("APP-1", "Short", Detail::Key), "APP-1");
    assert_eq!(label("APP-1", "Short", Detail::Dot), "");
}

#[test]
fn hits_land_on_boxes_dots_and_edges() {
    assert!(on_node(110.0, 105.0, 100.0, 100.0, 40.0));
    assert!(!on_node(130.0, 100.0, 100.0, 100.0, 40.0));
    assert!(on_node(104.0, 104.0, 100.0, 100.0, 0.0), "a dot");
    assert!(on_edge((50.0, 3.0), (0.0, 0.0), (100.0, 0.0)));
    assert!(!on_edge((50.0, 8.0), (0.0, 0.0), (100.0, 0.0)));
    assert!(
        !on_edge((120.0, 0.0), (0.0, 0.0), (100.0, 0.0)),
        "past the end of the segment"
    );
    assert_eq!(box_width(""), 0.0);
}
