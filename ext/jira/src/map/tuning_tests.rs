//! Tests for `map::tuning`: the steps, ranges and cycle ported from ghit's `physics_tests.rs`, and the
//! check of saved text.

use super::*;

#[test]
fn nudge_steps_and_clamps_every_parameter() {
    let mut p = Physics::default();
    assert!(nudge(&mut p, MapParam::Repulsion, 1));
    assert_eq!(p.repulsion, 70.0);
    assert!(nudge(&mut p, MapParam::Gravity, 1));
    assert_eq!(show(&p, MapParam::Gravity), "0.04");
    assert!(nudge(&mut p, MapParam::Damping, -1));
    assert_eq!(show(&p, MapParam::Damping), "0.55");
    // The ends hold: a step past them changes nothing.
    assert!(nudge(&mut p, MapParam::SpringLength, -100));
    assert_eq!(p.spring_length, 1.0);
    assert!(!nudge(&mut p, MapParam::SpringLength, -1));
    assert!(nudge(&mut p, MapParam::GrowthStrength, 1000));
    assert_eq!(p.growth_strength, 2.0);
    assert!(!nudge(&mut p, MapParam::GrowthStrength, 1));
    assert!(nudge(&mut p, MapParam::SpringStrength, 1000));
    assert_eq!(p.spring_strength, 0.5);
}

#[test]
fn a_step_up_and_a_step_down_give_the_default_back() {
    let mut p = Physics::default();
    for param in PARAMS {
        nudge(&mut p, param, 1);
        nudge(&mut p, param, -1);
    }
    assert!(is_default(&p), "{p:?}");
}

#[test]
fn growth_direction_cycles_through_all_five() {
    let mut p = Physics::default();
    assert_eq!(p.growth, Growth::Right);
    let mut seen = Vec::new();
    for _ in 0..5 {
        nudge(&mut p, MapParam::Growth, 1);
        seen.push(show(&p, MapParam::Growth));
    }
    assert_eq!(seen, ["Down", "Off", "Left", "Up", "Right"]);
    nudge(&mut p, MapParam::Growth, -1);
    assert_eq!(p.growth, Growth::Up);
}

#[test]
fn sanitize_holds_numbers_to_their_range_and_gives_defaults_for_the_rest() {
    let mut p = Physics {
        repulsion: 1e9,
        damping: -3.0,
        gravity: f64::NAN,
        spring_length: f64::INFINITY,
        ..Physics::default()
    };
    sanitize(&mut p);
    assert_eq!((p.repulsion, p.damping), (300.0, 0.1));
    assert_eq!((p.gravity, p.spring_length), (0.03, 6.0));
}

#[test]
fn every_row_has_its_range_and_the_ends_say_so() {
    let mut p = Physics::default();
    nudge(&mut p, MapParam::Repulsion, -100);
    let t = tuning(&p);
    let rows: Vec<(&str, &str, &str)> = t
        .rows
        .iter()
        .map(|r| (r.label.as_str(), r.value.as_str(), r.range.as_str()))
        .collect();
    assert_eq!(
        rows,
        [
            ("Repulsion", "0", "0 to 300"),
            ("Spring length", "6", "1 to 30"),
            ("Spring strength", "0.08", "0.00 to 0.50"),
            ("Gravity", "0.03", "0.00 to 0.20"),
            ("Growth direction", "Right", "Off, Left, Up, Right or Down"),
            ("Growth strength", "0.30", "0.00 to 2.00"),
            ("Damping", "0.60", "0.10 to 0.95"),
        ]
    );
    assert!(t.rows[0].at_min && !t.rows[0].at_max);
    assert!(!t.rows[4].at_min && !t.rows[4].at_max);
    assert!(!t.defaults);
    assert!(tuning(&Physics::default()).defaults);
}

#[test]
fn saved_text_reads_back_the_same_values() {
    let mut p = Physics::default();
    nudge(&mut p, MapParam::Growth, 1);
    nudge(&mut p, MapParam::Damping, 2);
    nudge(&mut p, MapParam::SpringStrength, -3);
    let text = saved_text(&p);
    assert!(text.contains("\"growth\":\"down\""), "{text}");
    assert_eq!(from_saved(Some(&text)), p);
}

#[test]
fn bad_saved_text_gives_defaults() {
    assert_eq!(from_saved(None), Physics::default());
    assert_eq!(from_saved(Some("not json")), Physics::default());
    assert_eq!(from_saved(Some("[1, 2]")), Physics::default());
    let p = from_saved(Some(
        r#"{"repulsion": 9999, "gravity": "much", "growth": "sideways", "damping": 0.0, "extra": 1}"#,
    ));
    assert_eq!(p.repulsion, 300.0);
    assert_eq!(p.gravity, 0.03);
    assert_eq!(p.growth, Growth::Right);
    assert_eq!(p.damping, 0.1);
    assert_eq!(p.spring_length, 6.0);
}

#[test]
fn saved_numbers_go_on_the_step_grid() {
    let p = from_saved(Some(
        r#"{"repulsion": 63, "gravity": 0.0349, "damping": 0.62}"#,
    ));
    assert_eq!((p.repulsion, p.gravity, p.damping), (60.0, 0.03, 0.6));
}
