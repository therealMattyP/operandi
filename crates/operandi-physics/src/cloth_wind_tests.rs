//! Wind on cloth: a cloth with air drag meets the wind through its
//! triangles (the wind moves the air they push against), so a flag flaps;
//! a cloth without drag is pulled by the wind point by point as before.

use crate::cloth_tests::{SECOND, cloth, grid, run, scene};
use crate::*;

/// A 1 m flag in the XY plane, held along its left edge, in a wind along
/// +x of `speed` m/s; its drag across the triangles is `drag`.
fn flag(speed: f32, drag: f32) -> SimSetup {
    let n = 21;
    let (points, triangles) = grid(n, 1.0, [0.5, 2.0, 0.0], true);
    // A hair off the plane, so the wind across it isn't exactly zero.
    let points = points
        .into_iter()
        .map(|p| [p[0], p[1], 0.001 * p[0]])
        .collect();
    let mut desc = ClothDesc::new(ClothId(crate::cloth_tests::CLOTH), points, triangles);
    desc.pinned = (0..n).map(|k| k * n).collect();
    desc.mass_per_area = 0.15;
    desc.collide = false;
    desc.tethers = true;
    desc.strain_limit = Some(0.05);
    desc.drag_normal = drag;
    let mut setup = scene(desc, 2 * SECOND);
    setup.forces.push(ForceDesc {
        id: ForceId(1),
        kind: ForceKind::Wind { speed },
        // Its axis (+y) turned to +x.
        frame: Pose {
            position: [0.0; 3],
            rotation: [
                0.0,
                0.0,
                -std::f32::consts::FRAC_1_SQRT_2,
                std::f32::consts::FRAC_1_SQRT_2,
            ],
        },
        strength: 2.0,
        per_mass: true,
        falloff: None,
        bodies: None,
        by_value: None,
        track: None,
        surface: None,
    });
    setup
}

/// Over the second second: how far the free edge's middle swings across
/// the wind (rms, m) and how far downwind it gets on average (m).
fn flapping(setup: SimSetup) -> (f32, f32) {
    let sim = run(setup, 2 * SECOND);
    let tip = 10 * 21 + 20;
    let at: Vec<Vec3> = (SECOND..=2 * SECOND)
        .map(|f| cloth(&sim, f).positions[tip])
        .collect();
    let mean = at.iter().map(|p| p[2]).sum::<f32>() / at.len() as f32;
    let swing = (at.iter().map(|p| (p[2] - mean).powi(2)).sum::<f32>() / at.len() as f32).sqrt();
    let downwind = at.iter().map(|p| p[0]).sum::<f32>() / at.len() as f32;
    (swing, downwind)
}

/// A flag in a steady 15 m/s wind flaps: its free edge swings across the
/// wind by centimetres while the wind holds it out. When the wind pulled
/// every point alike and the drag read the cloth's speed against still
/// air, the edge swung under 2 cm.
#[test]
fn a_flag_flaps_in_a_steady_wind() {
    let (swing, downwind) = flapping(flag(15.0, 1.0));
    assert!(swing > 0.05, "the free edge swings {swing} m");
    assert!(downwind > 0.8, "the wind holds it out: {downwind} m");
}

/// Without air drag nothing reads the air, so the wind still pulls each
/// point: the flag streams out downwind.
#[test]
fn a_cloth_without_drag_is_pulled_by_the_wind() {
    let mut setup = flag(15.0, 0.0);
    setup.cloths[0].drag_tangent = 0.0;
    let (_, downwind) = flapping(setup);
    assert!(downwind > 0.8, "{downwind} m");
}

/// In still air the drag only slows the cloth: the flag hangs from its
/// pole and doesn't blow anywhere.
#[test]
fn a_flag_in_still_air_hangs() {
    let (_, downwind) = flapping(flag(0.0, 1.0));
    assert!(downwind < 0.5, "{downwind} m");
}
