//! The values of the map's layout that a person can tune (story 10.2): their order, names, steps,
//! ranges and defaults, a step of one value, the check of saved values, and the saved text. Ported
//! from ghit's `model/physics.rs` (`Param`, `nudge`, `sanitize`, `show`) with its tests. Pure: the
//! class in `map.rs` settles the layout again after a change.

use serde_json::{Map, Value};

use super::physics::{Growth, Physics};
use super::wire::{MapParam, MapTuning, MapTuningRow};

#[cfg(test)]
#[path = "tuning_tests.rs"]
mod tests;

/// The rows of the dialog, in order.
pub const PARAMS: [MapParam; 7] = [
    MapParam::Repulsion,
    MapParam::SpringLength,
    MapParam::SpringStrength,
    MapParam::Gravity,
    MapParam::Growth,
    MapParam::GrowthStrength,
    MapParam::Damping,
];

/// The growth directions, in the order a step goes through them.
const CYCLE: [Growth; 5] = [
    Growth::Off,
    Growth::Left,
    Growth::Up,
    Growth::Right,
    Growth::Down,
];

/// The name of a value, as the dialog shows it.
fn label(param: MapParam) -> &'static str {
    match param {
        MapParam::Repulsion => "Repulsion",
        MapParam::SpringLength => "Spring length",
        MapParam::SpringStrength => "Spring strength",
        MapParam::Gravity => "Gravity",
        MapParam::Growth => "Growth direction",
        MapParam::GrowthStrength => "Growth strength",
        MapParam::Damping => "Damping",
    }
}

/// The name of a value in the saved text.
fn saved_name(param: MapParam) -> &'static str {
    match param {
        MapParam::Repulsion => "repulsion",
        MapParam::SpringLength => "springLength",
        MapParam::SpringStrength => "springStrength",
        MapParam::Gravity => "gravity",
        MapParam::Growth => "growth",
        MapParam::GrowthStrength => "growthStrength",
        MapParam::Damping => "damping",
    }
}

/// The step and the inclusive range of a number. The growth direction is a cycle and has none.
pub fn scale(param: MapParam) -> Option<(f64, f64, f64)> {
    match param {
        MapParam::Repulsion => Some((10.0, 0.0, 300.0)),
        MapParam::SpringLength => Some((1.0, 1.0, 30.0)),
        MapParam::SpringStrength => Some((0.01, 0.0, 0.5)),
        MapParam::Gravity => Some((0.01, 0.0, 0.2)),
        MapParam::Growth => None,
        MapParam::GrowthStrength => Some((0.05, 0.0, 2.0)),
        MapParam::Damping => Some((0.05, 0.1, 0.95)),
    }
}

/// A growth direction in a word.
fn growth_word(growth: Growth) -> &'static str {
    match growth {
        Growth::Off => "Off",
        Growth::Left => "Left",
        Growth::Up => "Up",
        Growth::Right => "Right",
        Growth::Down => "Down",
    }
}

fn slot(physics: &mut Physics, param: MapParam) -> Option<&mut f64> {
    match param {
        MapParam::Repulsion => Some(&mut physics.repulsion),
        MapParam::SpringLength => Some(&mut physics.spring_length),
        MapParam::SpringStrength => Some(&mut physics.spring_strength),
        MapParam::Gravity => Some(&mut physics.gravity),
        MapParam::Growth => None,
        MapParam::GrowthStrength => Some(&mut physics.growth_strength),
        MapParam::Damping => Some(&mut physics.damping),
    }
}

fn number(physics: &Physics, param: MapParam) -> Option<f64> {
    slot(&mut physics.clone(), param).map(|v| *v)
}

/// Moves `param` by `steps` of its step, held in its range (the growth direction goes round
/// instead). True when the value changed.
pub fn nudge(physics: &mut Physics, param: MapParam, steps: i32) -> bool {
    let before = physics.clone();
    match scale(param) {
        Some((step, min, max)) => {
            if let Some(value) = slot(physics, param) {
                let moved = ((*value / step).round() + f64::from(steps)) * step;
                // Snap away the error of the product, so a step up and a step down give the same value.
                *value = ((moved * 1e6).round() / 1e6).clamp(min, max);
            }
        }
        None => {
            let at = CYCLE.iter().position(|g| *g == physics.growth).unwrap_or(0) as i32;
            let len = CYCLE.len() as i32;
            physics.growth = CYCLE[(at + steps).rem_euclid(len) as usize];
        }
    }
    *physics != before
}

/// Puts every value in its range. A value that is not a number takes its default.
pub fn sanitize(physics: &mut Physics) {
    let defaults = Physics::default();
    for param in PARAMS {
        let (Some((_, min, max)), Some(fallback)) = (scale(param), number(&defaults, param)) else {
            continue;
        };
        if let Some(value) = slot(physics, param) {
            *value = if value.is_finite() {
                value.clamp(min, max)
            } else {
                fallback
            };
        }
    }
}

/// A value as the dialog shows it.
pub fn show(physics: &Physics, param: MapParam) -> String {
    match param {
        MapParam::Repulsion => format!("{:.0}", physics.repulsion),
        MapParam::SpringLength => format!("{:.0}", physics.spring_length),
        MapParam::SpringStrength => format!("{:.2}", physics.spring_strength),
        MapParam::Gravity => format!("{:.2}", physics.gravity),
        MapParam::Growth => growth_word(physics.growth).to_owned(),
        MapParam::GrowthStrength => format!("{:.2}", physics.growth_strength),
        MapParam::Damping => format!("{:.2}", physics.damping),
    }
}

/// The range of a value in words: `0 to 300`, or the five directions.
fn range_text(param: MapParam) -> String {
    match scale(param) {
        Some((step, min, max)) => {
            let digits = if step < 1.0 { 2 } else { 0 };
            format!("{min:.digits$} to {max:.digits$}")
        }
        None => "Off, Left, Up, Right or Down".to_owned(),
    }
}

/// True when the tunable values are the defaults (the others never change).
pub fn is_default(physics: &Physics) -> bool {
    *physics == Physics::default()
}

/// The values from saved text. Missing, bad or unknown values take their defaults; numbers out of
/// range are held to it.
pub fn from_saved(text: Option<&str>) -> Physics {
    let mut physics = Physics::default();
    let Some(Value::Object(saved)) = text.and_then(|t| serde_json::from_str::<Value>(t).ok())
    else {
        return physics;
    };
    for param in PARAMS {
        let value = saved.get(saved_name(param));
        if param == MapParam::Growth {
            let word = value.and_then(Value::as_str).unwrap_or_default();
            if let Some(growth) = CYCLE
                .iter()
                .find(|g| growth_word(**g).eq_ignore_ascii_case(word))
            {
                physics.growth = *growth;
            }
        } else if let (Some(n), Some(at)) =
            (value.and_then(Value::as_f64), slot(&mut physics, param))
        {
            *at = n;
        }
    }
    sanitize(&mut physics);
    // A step of 0 puts each number on its step grid, as the dialog would.
    for param in PARAMS {
        nudge(&mut physics, param, 0);
    }
    physics
}

/// The values as saved text: a JSON object.
pub fn saved_text(physics: &Physics) -> String {
    let mut out = Map::new();
    for param in PARAMS {
        let value = match number(physics, param) {
            Some(n) => serde_json::Number::from_f64(n).map_or(Value::Null, Value::Number),
            None => Value::String(growth_word(physics.growth).to_ascii_lowercase()),
        };
        out.insert(saved_name(param).to_owned(), value);
    }
    Value::Object(out).to_string()
}

/// What the dialog shows: one row per value, and the text to save.
pub fn tuning(physics: &Physics) -> MapTuning {
    let rows = PARAMS
        .iter()
        .map(|&param| {
            let (at_min, at_max) = match (scale(param), number(physics, param)) {
                (Some((_, min, max)), Some(n)) => (n <= min, n >= max),
                _ => (false, false),
            };
            MapTuningRow {
                param,
                label: label(param).to_owned(),
                value: show(physics, param),
                range: range_text(param),
                at_min,
                at_max,
            }
        })
        .collect();
    MapTuning {
        rows,
        saved: saved_text(physics),
        defaults: is_default(physics),
    }
}
