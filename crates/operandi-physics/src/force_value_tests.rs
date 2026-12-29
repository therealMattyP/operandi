//! Scale by Value (forces.rs, PHYS-Q42): a force pushes each point by
//! its value held to 0 to 1, nothing where the value is missing, and
//! nothing on bodies, which have no values in the solver.

use crate::forces::{ForceField, Probe};
use crate::values::Values;
use crate::*;

const H: f32 = 0.01;

/// No smoke for Flow forces to read.
fn still() -> crate::rule_fields::Fields<'static> {
    Default::default()
}

fn up(by_value: Option<&str>) -> ForceField {
    let force = ForceDesc {
        id: ForceId(1),
        kind: ForceKind::Directional,
        frame: Pose::IDENTITY,
        strength: 10.0,
        per_mass: true,
        falloff: None,
        bodies: None,
        track: None,
        surface: None,
        by_value: by_value.map(String::from),
    };
    let clock = crate::clock::Clock::new(&crate::test_scenes::settings(24));
    ForceField::new(&[force], &[], &clock)
}

fn probes(n: usize) -> Vec<Probe> {
    (0..n)
        .map(|i| Probe {
            id: BodyId(7),
            com: [i as f32, 0.0, 0.0],
            origin: [i as f32, 0.0, 0.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            linear: [0.0; 3],
            angular: [0.0; 3],
            mass: 1.0,
        })
        .collect()
}

#[test]
fn a_force_pushes_each_point_by_its_value() {
    let mut values = Values::default();
    *values.channel_mut("windy", 4) = vec![1.0, 0.5, 0.0, 3.0];
    let pushes =
        up(Some("windy")).pushes_on_points(&probes(4), (Some(&values), &still()), 2, 1.0, H);
    let ys: Vec<f32> = pushes.iter().map(|p| p.linear[1]).collect();
    let full = 10.0 * H;
    for (y, want) in ys.iter().zip([full, 0.5 * full, 0.0, full]) {
        assert!((y - want).abs() < 1e-6, "{ys:?}");
    }
}

#[test]
fn without_the_value_or_values_nothing_is_pushed() {
    let field = up(Some("windy"));
    let none = Values::default();
    let pushes = field.pushes_on_points(&probes(2), (Some(&none), &still()), 2, 1.0, H);
    assert!(pushes.iter().all(|p| p.is_zero()), "no such value");
    let pushes = field.pushes_on_points(&probes(2), (None, &still()), 2, 1.0, H);
    assert!(pushes.iter().all(|p| p.is_zero()), "no values at all");
    assert!(field.pushes(&probes(1), 2, 1.0, H)[0].is_zero(), "a body");
    assert!(field.by_value());
}

#[test]
fn a_force_without_scale_by_value_pushes_all() {
    let field = up(None);
    let pushes = field.pushes_on_points(&probes(2), (None, &still()), 2, 1.0, H);
    assert!(pushes.iter().all(|p| (p.linear[1] - 10.0 * H).abs() < 1e-6));
    assert!(!field.by_value());
}
