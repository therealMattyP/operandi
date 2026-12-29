//! Shallow liquid on a floor that cuts through its voxels: it must not
//! pack together into a few voxels and lose its depth.

use std::collections::HashMap;

use rapier3d::geometry::SharedShape;
use rapier3d::math::{Pose as RPose, Vector};

use crate::flip::FlipFrame;
use crate::flip_level::{LiquidLevel, node_distances, room_in};
use crate::flip_pressure::{particle_counts, volume_targets};
use crate::flip_reseed::{ReseedTime, reseed};
use crate::flip_seed::PlacedCollider;
use crate::flip_tests::{BLOCK, DX, block_fill, liquid, run, scene, tank};
use crate::setup::{BodyId, BodyKind, ColliderShape};
use crate::smoke_advect::Dims;
use crate::smoke_world::{SmokeCollider, vector};
use crate::test_scenes::{body, collider};

/// A block of water dropped onto a thick floor whose top covers `part` of
/// the voxels it lies in, with or without Even Particles.
struct Splash {
    /// How many voxels deep it lies after 120 frames (twice its particles'
    /// mean height).
    deep: f32,
    /// The most particles in one voxel then.
    most: u32,
    /// Its particles in the first frame and then.
    count: [usize; 2],
}

fn splash(part: f32, even: bool) -> Splash {
    const END: i32 = 120;
    let top = (3.0 + part) * DX;
    let mut desc = tank();
    desc.reseed = even;
    desc.keep_sheets = even;
    desc.fills
        .push(block_fill([0.3, 0.2, 0.0], [0.7, 0.45, 0.25]));
    let mut setup = scene(desc, END);
    setup
        .bodies
        .push(body(BLOCK, BodyKind::Static, [0.5, top - 0.5, 0.125]));
    setup.colliders.push(collider(
        BodyId(BLOCK),
        ColliderShape::Box {
            half_extents: [2.0, 0.5, 2.0],
        },
    ));
    let sim = run(setup, END);
    let end = liquid(&sim, END);
    let mean = end.positions.iter().map(|p| p[1]).sum::<f32>() / end.len() as f32;
    let mut held = HashMap::<[i32; 3], u32>::new();
    for p in &end.positions {
        *held.entry(p.map(|v| (v / DX) as i32)).or_default() += 1;
    }
    Splash {
        deep: 2.0 * (mean - top) / DX,
        most: held.values().copied().max().unwrap_or(0),
        count: [liquid(&sim, 1).len(), end.len()],
    }
}

/// The water is 2.4 voxels deep once it lies still. It used to run into
/// one corner of the tank, over a thousand particles to a voxel, and end a
/// fifth of a voxel deep.
#[test]
fn a_splash_on_a_floor_through_its_voxels_keeps_its_depth() {
    std::thread::scope(|s| {
        for part in [0.3, 0.4] {
            s.spawn(move || {
                let Splash { deep, most, .. } = splash(part, false);
                assert!(deep > 1.9, "covered {part}: {deep} voxels deep");
                assert!(most < 100, "covered {part}: {most} in a voxel");
            });
        }
    });
}

/// Even Particles used to drop what a crowded voxel held past twice its
/// share: 7 and 14 percent of the water at these two heights.
#[test]
fn a_splash_keeps_its_volume_with_even_particles() {
    std::thread::scope(|s| {
        for part in [0.3, 0.4] {
            s.spawn(move || {
                let Splash { deep, most, count } = splash(part, true);
                assert_eq!(count[0], count[1], "covered {part}");
                assert!(deep > 2.2, "covered {part}: {deep} voxels deep");
                assert!(most <= 24, "covered {part}: {most} in a voxel");
            });
        }
    });
}

/// `held` particles in each voxel of [`small`], evened out once.
fn evened(held: impl Fn(usize) -> usize) -> Vec<u32> {
    let d = small();
    let mut desc = tank();
    desc.particles_per_cell = 8;
    let mut particles = FlipFrame::default();
    for c in 0..d.cells() {
        let ijk = [c % d.n[0], (c / d.n[0]) % d.n[1], c / (d.n[0] * d.n[1])];
        for _ in 0..held(c) {
            particles.push(ijk.map(|v| (v as f32 + 0.5) * d.dx), [0.0; 3], None);
        }
    }
    let vel = [0, 1, 2].map(|a| vec![0.0; d.face_size(a).iter().product()]);
    let time = ReseedTime {
        seed: 7,
        frame: 2,
        step: 0,
    };
    let solid = vec![false; d.cells()];
    reseed(&desc, &d, &time, &mut particles, &vel, &solid, &[]);
    particle_counts(&d, &particles.positions)
}

#[test]
fn a_crowds_extra_particles_go_where_there_is_room() {
    let d = small();
    let (crowd, beside) = (d.cell(1, 1, 1), d.cell(1, 2, 1));
    // Into the liquid beside it first, up to a share, then into the air.
    let count = evened(|c| match c {
        _ if c == crowd => 22,
        _ if c == beside => 5,
        _ => 0,
    });
    assert_eq!(count.iter().sum::<u32>(), 27);
    assert_eq!((count[crowd], count[beside]), (16, 8));
    // In a full tank there is nowhere to go.
    let count = evened(|c| if c == crowd { 22 } else { 8 });
    assert_eq!(count[crowd], 16);
    assert!(count.iter().enumerate().all(|(c, &n)| c == crowd || n == 8));
}

fn small() -> Dims {
    Dims {
        n: [3, 4, 3],
        dx: 0.1,
        origin: [0.0; 3],
    }
}

#[test]
fn a_full_voxel_is_liquid_wherever_its_particles_lie() {
    let d = small();
    let (full, share, solid) = (d.cell(0, 1, 0), d.cell(2, 1, 0), d.cell(0, 0, 0));
    let mut count = vec![0; d.cells()];
    (count[full], count[share], count[solid]) = (9, 8, 9);
    let mut body = vec![false; d.cells()];
    body[solid] = true;
    let mut level = LiquidLevel {
        phi: vec![0.5 * d.dx; d.cells()],
        liquid: vec![false; d.cells()],
    };
    level.take_in_full(&d, &count, &body, 8);
    let taken: Vec<usize> = (0..d.cells()).filter(|&c| level.liquid[c]).collect();
    assert_eq!(taken, [full]);
    for (c, phi) in level.phi.iter().enumerate() {
        assert_eq!(*phi < 0.0, c == full, "voxel {c}: {phi}");
    }
}

#[test]
fn a_body_leaves_a_voxel_the_room_it_does_not_cover() {
    let d = small();
    for part in [0.0f32, 0.1, 0.25, 0.4] {
        let top = (1.0 + part) * d.dx;
        let floor = SmokeCollider {
            body: BodyId(BLOCK),
            shape: SharedShape::cuboid(1.0, 1.0, 1.0),
            offset: RPose::from_parts(vector([0.15, top - 1.0, 0.15]), Default::default()),
        };
        let placed = PlacedCollider {
            collider: &floor,
            pose: floor.offset,
            aabb: floor.shape.compute_aabb(&floor.offset),
            centre: floor.offset.translation,
            linear: Vector::ZERO,
            angular: Vector::ZERO,
            thin: false,
            votes: None,
        };
        let solid: Vec<bool> = (0..d.cells())
            .map(|c| (((c / d.n[0]) % d.n[1]) as f32 + 0.5) * d.dx < top)
            .collect();
        let nodes = node_distances(&d, &solid, &[placed]);
        let room = |j| room_in(&d, &nodes, d.cell(1, j, 1));
        let open = room(1);
        assert!((open - (1.0 - part)).abs() < 1.0e-3, "{part}: {open}");
        assert!(room(0) < 1.0e-3 && room(2) == 1.0);
    }
}

#[test]
fn only_a_packed_voxel_is_pushed_apart_at_the_surface() {
    let d = small();
    let mut desc = tank();
    desc.particles_per_cell = 8;
    let solid = vec![false; d.cells()];
    let c = d.cell(1, 1, 1);
    let mut wet = solid.clone();
    wet[c] = true;
    let target = |held: usize, room: f32| {
        let count = particle_counts(&d, &vec![[0.15; 3]; held]);
        assert_eq!(count[c] as usize, held);
        volume_targets(&d, &desc, &count, (&wet, &solid), |_| room, 0.01)[c]
    };
    assert_eq!(target(16, 1.0), 0.0);
    assert!(target(24, 1.0) > 0.0);
    // Away from a body a voxel's room isn't asked for.
    assert_eq!(target(16, 0.5), 0.0);
    // Beside one, half a voxel is packed with half as many.
    let mut under = solid.clone();
    under[d.cell(1, 0, 1)] = true;
    let count = particle_counts(&d, &[[0.15; 3]; 12]);
    let beside = |room: f32| volume_targets(&d, &desc, &count, (&wet, &under), |_| room, 0.01)[c];
    assert_eq!(beside(1.0), 0.0);
    assert!(beside(0.5) > 0.0);
}
