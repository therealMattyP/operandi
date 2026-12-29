//! Simulation values a Particle Emitter or a Material Body gives every
//! particle or point it makes (the physics crate's `values.rs`): `stick`,
//! `sleep`, `remove`, `scale` and `member` (only the look:
//! `physics_point_values.rs`), or any name of the user's own. Native
//! version 162.
//! The names and the rows are Operandi's own and *provisional*
//! (PHYS-Q29).
use std::collections::BTreeMap;

use serde_json::{Map, Value};

use crate::Result;

/// Name and value, sorted by name.
pub type GivenValues = BTreeMap<String, f64>;

/// Above 0.5 an element holds still (particles, material points; a
/// liquid sleeps until a moving body touches it).
pub const SLEEP: &str = "sleep";

/// The names the solvers and the shown points read, with what they do
/// (the Values rows' hover text).
pub const KNOWN: [(&str, &str); 9] = [
    (
        "stick",
        "0 to 1: at 1 a particle stays where it touches a body and rides it; less cuts its sliding and bouncing",
    ),
    (
        "sleep",
        "Above 0.5 it doesn't move; other material still lands on it",
    ),
    ("remove", "Above 0.5 a particle is taken out"),
    (
        "radius",
        "Above 0: a particle's radius in metres, its size, mass and collisions",
    ),
    (
        "cohesion",
        "Pascals that hold together: sand and soil grains on top of the material's own; particles stick to the bodies they touch and, with Keep Apart, to other particles",
    ),
    (
        "temperature",
        "Kelvin above the air: a melting body's start temperature; fire and smoke heat it, the air cools it",
    ),
    (
        "swell",
        "Sand, snow and soil: times its size as made the point grows to over a frame (1 as made, 0.2 to 5); its mass stays. Swollen grains push apart; below 1 they don't pull together",
    ),
    (
        "scale",
        "Times the size the point is shown at, and its Replicator copy's size; 0 hides it. Only the look changes",
    ),
    (
        "member",
        "Which of a Replicator's meshes the point shows: 0 the first, 1 the second. Only the look changes",
    ),
];

/// The names a liquid's solver reads (PHYS-Q41, PHYS-Q66).
pub const LIQUID_KNOWN: [(&str, &str); 4] = [
    (
        "density",
        "Kilograms per cubic metre of the particle; 0 or less is the liquid's own Density. Lighter liquid rises through heavier liquid of the same body",
    ),
    ("remove", "Above 0.5 a particle is taken out"),
    (
        "sleep",
        "Above 0.5 on every particle the liquid holds still in its shape until a moving body touches it or a rule wakes a particle; then all of it flows",
    ),
    (
        "viscosity",
        "Pascal-seconds of the particle; 0 or less is the liquid's own Viscosity. Honey stays thick inside water",
    ),
];

/// The names a cloth's solver reads, with what they do (PHYS-Q31,
/// PHYS-Q37, PHYS-Q65).
pub const CLOTH_KNOWN: [(&str, &str); 7] = [
    (
        "breakStretch",
        "Above 0: how far a spring on the point may stretch past its length (0.5: half as long again) before it tears",
    ),
    (
        "goal",
        "0 to 1: the share of the way to goalX/Y/Z (or the start shape) the point is pulled each frame",
    ),
    (
        "inflate",
        "Pascals pushing the point along the cloth's normal; below 0 it sucks in",
    ),
    (
        "pin",
        "Above 0.5 the point is held, and moves to pinX/Y/Z on each axis that has one",
    ),
    (
        "remove",
        "Above 0.5 the point burns away with its triangles",
    ),
    (
        "restScale",
        "Times the length of the springs at the point: 1 as modelled, below 1 it pulls in like stretched rubber, above 1 it grows",
    ),
    (
        "stiffness",
        "Times the cloth's stiffness on the springs at the point: 1 as set, below 1 softer, 0 none",
    ),
];

/// What a value added from the Add Value list starts at: its default in
/// the solver (1 for restScale, stiffness and swell, else 0).
pub fn start_of(name: &str) -> f64 {
    match name {
        "restScale" | "stiffness" | "swell" => 1.0,
        _ => 0.0,
    }
}

/// Names the solver writes itself.
const WRITTEN: [&str; 18] = [
    "cohesionLoad",
    "hit",
    "hitNX",
    "hitNY",
    "hitNZ",
    "hitSpeed",
    "hitX",
    "hitY",
    "hitZ",
    "pushedX",
    "pushedY",
    "pushedZ",
    "stuck",
    "stuckX",
    "stuckY",
    "stuckZ",
    "swollen",
    "torn",
];

/// Refuses a name the solver can't take or a value that isn't finite.
pub fn check(name: &str, value: Option<f64>) -> Result<()> {
    if name.is_empty()
        || WRITTEN.contains(&name)
        || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err(format!(
            "A value's name is letters, digits and _ (not one the solver writes: stuck, torn, hit and the like): {name:?}"
        ));
    }
    match value {
        Some(v) if !v.is_finite() || v.abs() > 1.0e9 => {
            Err(format!("Value {name} must be a finite number"))
        }
        _ => Ok(()),
    }
}

/// Sets `name` to `value`, or takes it away with `None`.
pub fn set(values: &mut GivenValues, name: &str, value: Option<f64>) {
    match value {
        Some(v) => {
            values.insert(name.to_string(), v);
        }
        None => {
            values.remove(name);
        }
    }
}

/// `name:<value name> value:<number or none>` of a `set attr:value` line.
pub fn args(a: &Map<String, Value>) -> Result<(String, Option<f64>)> {
    let name = a
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .ok_or("name names the value")?
        .to_string();
    let value = match a.get("value") {
        Some(Value::String(s)) if s.trim().eq_ignore_ascii_case("none") => None,
        Some(Value::Null) => None,
        _ => Some(crate::physics_commands::number(a)?),
    };
    check(&name, value)?;
    Ok((name, value))
}

/// The values as the physics crate takes them.
#[cfg(feature = "physics")]
pub(crate) fn to_physics(values: &GivenValues) -> Vec<(String, f32)> {
    (values.iter())
        .map(|(name, v)| (name.clone(), *v as f32))
        .collect()
}
