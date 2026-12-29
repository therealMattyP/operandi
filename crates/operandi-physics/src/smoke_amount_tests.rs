//! A puff of smoke keeps its amount as it rolls up into a ring
//! (smoke_advect.rs `corrected`): the MacCormack correction falls back to
//! the plain semi-Lagrangian value where it would leave the range the
//! forward step read, instead of being clamped to that range, which lifted
//! every undershoot at the puff's edge and made the smoke grow by itself.
//! In swirling air the correction still adds a little each step, so a move
//! never adds to a channel's amount (`keep_amount`).

use crate::smoke_advect::{corrected, keep_amount};
use crate::smoke_tests::{run, scene, smoke};
use crate::*;

/// A puff blown up out of a 4 cm ball (1.25 cm voxels) for three frames, without heat,
/// weight, fading or gravity: nothing but the moving air changes its
/// amount.
fn puff() -> SimSetup {
    let mut source = SmokeSource::new(
        SmokeShape::Sphere { radius: 0.04 },
        Pose::at([0.0, 0.1, 0.0]),
    );
    source.density = 30.0;
    source.temperature = 0.0;
    source.velocity = [0.0, 1.5, 0.0];
    source.end = 3;
    let mut desc = SmokeDesc::new(SmokeId(1), [-0.15, 0.0, -0.15], [0.15, 0.9, 0.15], 0.0125);
    desc.sources.push(source);
    desc.heat_lift = 0.0;
    desc.density_weight = 0.0;
    let mut setup = scene(desc, 30);
    setup.settings.gravity = [0.0; 3];
    setup
}

#[test]
fn a_puff_keeps_its_amount_as_it_rolls_into_a_ring() {
    let sim = run(puff(), 30);
    let after_source = smoke(&sim, 4).total(SmokeChannel::Density);
    let later = smoke(&sim, 30).total(SmokeChannel::Density);
    assert!(after_source > 0.0);
    // Semi-Lagrangian advection isn't conservative: the thin ring blurs a
    // little away (about 13 % here). But it must not grow: clamping grew
    // this puff by 10 %, and a finer one by over 20 %.
    let change = later / after_source - 1.0;
    assert!(
        (-0.2..0.01).contains(&change),
        "changed by {:+.1} %",
        100.0 * change
    );
}

#[test]
fn the_correction_falls_back_where_it_leaves_the_range() {
    // Inside the range: sharpened by half the round trip's error.
    assert_eq!(corrected(1.0, 2.0, 1.5, (0.5, 2.0)), 1.25);
    // Below or above it: the forward value, not the range's edge.
    assert_eq!(corrected(0.2, 0.0, 1.0, (0.0, 1.0)), 0.2);
    assert_eq!(corrected(0.9, 2.0, 0.0, (0.0, 1.0)), 0.9);
}

/// A puff blown up along z out of a 6 cm ball (1.5 cm voxels) for two
/// frames into still, swirling air (vorticity confinement 0.3), as in the
/// smoke ring showcase.
fn swirling_ring(frames: i32) -> SimSetup {
    let mut desc = SmokeDesc::new(SmokeId(1), [-0.25, -0.25, 0.0], [0.25, 0.25, 1.0], 0.015);
    desc.heat_lift = 0.0;
    desc.density_weight = 0.0;
    desc.vorticity = 0.3;
    let mut source = SmokeSource::new(
        SmokeShape::Sphere { radius: 0.06 },
        Pose::at([0.0, 0.0, 0.1]),
    );
    source.density = 60.0;
    source.temperature = 0.0;
    source.velocity = [0.0, 0.0, 1.5];
    source.start = 2;
    source.end = 4;
    desc.sources.push(source);
    let mut setup = scene(desc, frames);
    setup.settings.gravity = [0.0; 3];
    setup
}

#[test]
fn a_swirling_ring_keeps_its_amount_too() {
    // Vorticity confinement keeps the ring's swirl sharp, and there the
    // correction added smoke even where it stayed in range: this ring grew
    // by 9 % in 1.5 seconds, a 1 cm one by 16 % in two.
    let sim = run(swirling_ring(36), 36);
    let after_source = smoke(&sim, 5).total(SmokeChannel::Density);
    let later = smoke(&sim, 36).total(SmokeChannel::Density);
    let change = later / after_source - 1.0;
    assert!(
        (-0.2..0.001).contains(&change),
        "changed by {:+.1} %",
        100.0 * change
    );
}

#[test]
fn a_move_never_adds_to_the_amount() {
    // Grown: every value scaled back to the amount before, shapes kept.
    let mut grown = vec![1.0, 3.0, 4.0];
    keep_amount(&[1.0, 2.0, 1.0], &mut grown);
    assert_eq!(grown, vec![0.5, 1.5, 2.0]);
    // Shrunk (some left through an open side): left alone.
    let mut shrunk = vec![0.5, 1.0, 0.0];
    keep_amount(&[1.0, 2.0, 1.0], &mut shrunk);
    assert_eq!(shrunk, vec![0.5, 1.0, 0.0]);
    // Nothing there before: nothing to keep.
    let mut empty = vec![0.0, 0.0];
    keep_amount(&[0.0, 0.0], &mut empty);
    assert_eq!(empty, vec![0.0, 0.0]);
}
