//! Tests for `map::physics`, ported from ghit's `physics_tests.rs`. The settings-dialog tests are in
//! `tuning_tests.rs`.

use std::collections::HashSet;

use super::{Body, EdgeStyle, Growth, Layout, MAX_STEPS, Physics, SEED, body_id};

fn run(l: &mut Layout, steps: usize) {
    for _ in 0..steps {
        l.step();
    }
}

fn chain(growth: Growth) -> Layout {
    let physics = Physics {
        growth,
        ..Physics::default()
    };
    let mut l = Layout::new(7, physics);
    l.rebuild(
        &[1, 2, 3],
        &[(0, 1, EdgeStyle::Directed), (1, 2, EdgeStyle::Directed)],
    );
    run(&mut l, 1500);
    l
}

#[test]
fn small_graph_settles() {
    let mut l = Layout::new(1, Physics::default());
    let ids: Vec<u64> = (0..12).collect();
    let mut edges: Vec<_> = (1..12).map(|i| (i - 1, i, EdgeStyle::Link)).collect();
    edges.push((0, 11, EdgeStyle::Relates));
    l.rebuild(&ids, &edges);
    // A fresh layout is at rest; the first step sets it moving.
    l.step();
    assert!(!l.settled());
    let mut steps = 1;
    while !l.settled() && steps < 400 {
        l.step();
        steps += 1;
    }
    assert!(l.settled(), "not settled after {steps} steps");
}

#[test]
fn growth_orders_a_chain_along_each_axis() {
    for (growth, key) in [
        (Growth::Right, (|b: &Body| b.x) as fn(&Body) -> f64),
        (Growth::Left, |b| -b.x),
        (Growth::Down, |b| b.y),
        (Growth::Up, |b| -b.y),
    ] {
        let l = chain(growth);
        let k: Vec<f64> = l.bodies().iter().map(key).collect();
        assert!(k[0] < k[1] && k[1] < k[2], "{growth:?}: {k:?}");
    }
}

#[test]
fn growth_off_applies_no_bias() {
    let off = chain(Growth::Off);
    let right = chain(Growth::Right);
    let span = |l: &Layout| l.bodies()[2].x - l.bodies()[0].x;
    assert!(span(&right) > 4.0 && span(&right) > span(&off));
}

#[test]
fn pinned_nodes_do_not_move() {
    let mut l = Layout::new(3, Physics::default());
    l.rebuild(
        &[1, 2, 3],
        &[(0, 1, EdgeStyle::Link), (1, 2, EdgeStyle::Link)],
    );
    l.set_position(0, 5.0, -4.0);
    l.pin(0);
    run(&mut l, 200);
    let b = &l.bodies()[0];
    assert_eq!((b.x, b.y, b.vx, b.vy), (5.0, -4.0, 0.0, 0.0));
    l.unpin(0);
    run(&mut l, 50);
    assert_ne!((l.bodies()[0].x, l.bodies()[0].y), (5.0, -4.0));
}

#[test]
fn same_seed_same_layout() {
    let build = |seed| {
        let mut l = Layout::new(seed, Physics::default());
        l.rebuild(
            &[10, 20, 30, 40],
            &[(0, 1, EdgeStyle::Directed), (2, 3, EdgeStyle::Link)],
        );
        run(&mut l, 100);
        l.bodies().to_vec()
    };
    assert_eq!(build(9), build(9));
    assert_ne!(build(9), build(10));
}

#[test]
fn rebuild_keeps_surviving_positions() {
    let mut l = Layout::new(5, Physics::default());
    l.rebuild(&[1, 2, 3], &[(0, 1, EdgeStyle::Link)]);
    run(&mut l, 50);
    let before: Vec<_> = l.bodies().to_vec();
    l.rebuild(&[3, 4, 1], &[(0, 2, EdgeStyle::Link)]);
    let after = l.bodies();
    assert_eq!(after[0], before[2]);
    assert_eq!(after[2], before[0]);
    assert_eq!(after[1].id, 4);
}

#[test]
fn coincident_nodes_separate_without_nan() {
    let mut l = Layout::new(1, Physics::default());
    l.rebuild(&[1, 2], &[]);
    l.set_position(0, 2.0, 2.0);
    l.set_position(1, 2.0, 2.0);
    run(&mut l, 20);
    let b = l.bodies();
    assert!(b.iter().all(|b| b.x.is_finite() && b.y.is_finite()));
    assert!((b[0].x - b[1].x).hypot(b[0].y - b[1].y) > 0.1);
}

#[test]
fn three_hundred_nodes_stay_finite() {
    let mut l = Layout::new(2, Physics::default());
    let ids: Vec<u64> = (0..300).collect();
    let edges: Vec<_> = (1..300).map(|i| (i / 2, i, EdgeStyle::Directed)).collect();
    l.rebuild(&ids, &edges);
    run(&mut l, 50);
    assert!(
        l.bodies()
            .iter()
            .all(|b| b.x.is_finite() && b.y.is_finite())
    );
}

// ---- proji's own: settle, held bodies, IDs -------------------------------------------------------

#[test]
fn settle_stops_when_settled_and_held_bodies_stay_put() {
    let mut l = Layout::new(SEED, Physics::default());
    l.rebuild(
        &[1, 2, 3],
        &[(0, 1, EdgeStyle::Link), (1, 2, EdgeStyle::Directed)],
    );
    let start = l.bodies()[1].clone();
    let steps = l.settle(&HashSet::from([2]), MAX_STEPS);
    assert!(steps > 0 && steps < MAX_STEPS, "{steps} steps");
    assert!(l.settled());
    let held = &l.bodies()[1];
    assert_eq!(
        (held.x, held.y),
        (start.x, start.y),
        "a held body never moves"
    );
    assert!(!held.pinned, "holding is not pinning");
}

#[test]
fn settle_respects_the_step_limit() {
    let mut l = Layout::new(SEED, Physics::default());
    l.rebuild(&[1, 2], &[(0, 1, EdgeStyle::Link)]);
    assert_eq!(l.settle(&HashSet::new(), 3), 3);
}

#[test]
fn body_ids_come_from_the_issue_id() {
    assert_eq!(body_id("10042"), 10042);
    assert_eq!(body_id("x-1"), body_id("x-1"));
    assert_ne!(body_id("x-1"), body_id("x-2"));
}

#[test]
fn many_held_bodies_do_not_stop_one_free_body_early() {
    // 200 held bodies and one free body tied to the first: the energy limit counts only the free one,
    // so it settles fully. A second settle then hardly moves it.
    let ids: Vec<u64> = (1..=201).collect();
    let mut l = Layout::new(SEED, Physics::default());
    l.rebuild(&ids, &[(0, 200, EdgeStyle::Link)]);
    l.set_position(200, 400.0, 400.0);
    for at in 0..200 {
        l.pin(at);
    }
    // While the free body still moves more than one body's limit, the layout is not settled, however
    // many pinned bodies there are.
    let mut seen = false;
    for _ in 0..MAX_STEPS {
        l.step();
        let energy = l.kinetic_energy();
        if energy > 2e-3 && energy < 0.2 {
            seen = true;
            assert!(!l.settled(), "settled with energy {energy}");
        }
    }
    assert!(
        seen,
        "the free body never slowed into the range the test checks"
    );
    let hold: HashSet<u64> = (1..=200).collect();
    l.set_position(200, 400.0, 400.0);
    l.settle(&hold, MAX_STEPS);
    let first = (l.bodies()[200].x, l.bodies()[200].y);
    l.settle(&hold, MAX_STEPS);
    let again = (l.bodies()[200].x, l.bodies()[200].y);
    let moved = ((again.0 - first.0).powi(2) + (again.1 - first.1).powi(2)).sqrt();
    assert!(
        moved < 0.5,
        "the free body moved {moved} more after it settled"
    );
}
