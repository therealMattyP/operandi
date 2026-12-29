//! Scale by Value on liquid (flip_step_values.rs, PHYS-Q42): a force that
//! scales by a value pushes only the part of one liquid that has it, so
//! blue water can be driven through red water in the same tank.

use crate::flip_tests::{block_fill, liquid, run, scene, tank};
use crate::rules::{RuleDesc, RuleTarget};
use crate::*;

const FRAMES: i32 = 8;
/// Where the blue blob starts: everything past this X.
const SPLIT_X: f32 = 0.5;

/// Two blobs of one liquid in a weightless tank; a rule marks the one
/// past `SPLIT_X` blue, and an upward force scales by `by_value`.
fn blobs(by_value: Option<&str>) -> SimSetup {
    let mut desc = tank();
    desc.fills
        .push(block_fill([0.1, 0.1, 0.05], [0.3, 0.3, 0.2]));
    desc.fills
        .push(block_fill([0.6, 0.1, 0.05], [0.8, 0.3, 0.2]));
    let id = desc.id;
    let mut setup = scene(desc, FRAMES);
    setup.settings.gravity = [0.0; 3];
    setup.rules = vec![RuleDesc {
        every_substep: false,
        name: "blue".into(),
        target: RuleTarget::Liquid(id),
        when: format!("@blue > 0.5 || @x > {SPLIT_X}"),
        set: "blue".into(),
        to: "1".into(),
        points: Vec::new(),
        fields: Vec::new(),
    }];
    setup.forces.push(ForceDesc {
        id: ForceId(1),
        kind: ForceKind::Directional,
        frame: Pose::at([0.0; 3]),
        strength: 2.0,
        per_mass: true,
        falloff: None,
        bodies: None,
        track: None,
        surface: None,
        by_value: by_value.map(String::from),
    });
    setup
}

/// Mean upward speed of the blue particles and of the others.
fn rise(sim: &Simulation) -> (f32, f32) {
    let l = liquid(sim, FRAMES);
    let blue = l.values.get("blue").expect("the rule set blue");
    let (mut b, mut r) = ((0.0, 0), (0.0, 0));
    for (v, &is) in l.velocities.iter().zip(blue) {
        let side = if is > 0.5 { &mut b } else { &mut r };
        side.0 += v[1];
        side.1 += 1;
    }
    assert!(b.1 > 0 && r.1 > 0, "both blobs have particles");
    (b.0 / b.1 as f32, r.0 / r.1 as f32)
}

#[test]
fn a_force_by_value_pushes_only_the_marked_liquid() {
    let (blue, red) = rise(&run(blobs(Some("blue")), FRAMES));
    assert!(blue > 0.4, "blue rises: {blue}");
    assert!(red.abs() < 0.02, "red stays: {red}");
}

#[test]
fn without_scale_by_value_the_force_pushes_all_of_it() {
    let (blue, red) = rise(&run(blobs(None), FRAMES));
    assert!(blue > 0.4 && red > 0.4, "both rise: {blue}, {red}");
}

#[test]
fn a_value_no_particle_has_pushes_nothing() {
    let (blue, red) = rise(&run(blobs(Some("green")), FRAMES));
    assert!(blue.abs() < 0.02 && red.abs() < 0.02, "{blue}, {red}");
}
