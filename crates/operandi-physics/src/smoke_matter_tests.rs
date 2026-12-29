//! Cloth, particles, material points and liquid move the smoke's air
//! (`smoke_matter.rs`): which voxels they wall off or stir, and a burst of
//! particles shot through a column of smoke carries it along.

use crate::results::FrameState;
use crate::smoke_advect::Dims;
use crate::smoke_matter::{Matter, closest_on_triangle, stir};
use crate::smoke_tests::{centroid, domain, hot_source, run, scene, smoke};
use crate::smoke_world::Solids;
use crate::*;

const CLOTH: u64 = 300;
const SYSTEM: u64 = 400;
const MPM: u64 = 500;

/// A 10³ grid of 0.1 m voxels from the origin.
fn grid() -> Dims {
    Dims {
        n: [10; 3],
        dx: 0.1,
        origin: [0.0; 3],
    }
}

fn empty(d: &Dims) -> Solids {
    Solids {
        solid: vec![false; d.cells()],
        velocity: vec![[0.0; 3]; d.cells()],
        matter: Vec::new(),
    }
}

fn state() -> FrameState {
    FrameState {
        frame: 2,
        bodies: Vec::new(),
        broken: Vec::new(),
        flips: Vec::new(),
        particles: Vec::new(),
        cloths: Vec::new(),
        mpms: Vec::new(),
        smokes: Vec::new(),
        whitewaters: Vec::new(),
        worlds: Vec::new(),
        shapes: Vec::new(),
        body_values: Default::default(),
        constraint_values: Default::default(),
    }
}

/// A smoke scene with nothing but `add` in it.
fn setup_with(add: impl FnOnce(&mut SimSetup)) -> SimSetup {
    let mut setup = scene(domain(hot_source()), 4);
    add(&mut setup);
    setup
}

fn matter_of(setup: SimSetup) -> Matter {
    Matter::new(&setup, &setup.smokes[0])
}

/// A square sheet of two triangles across the grid at height `y`.
fn sheet(y: f32) -> ClothDesc {
    let points = vec![[0.0, y, 0.0], [1.0, y, 0.0], [1.0, y, 1.0], [0.0, y, 1.0]];
    let mut c = ClothDesc::new(ClothId(CLOTH), points, vec![[0, 1, 2], [0, 2, 3]]);
    c.thickness = 0.01;
    c
}

#[test]
fn the_closest_point_of_a_triangle_has_its_weights() {
    let t = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
    let (q, w) = closest_on_triangle([0.25, 0.25, 0.3], t);
    assert!((q[0] - 0.25).abs() < 1e-6 && (q[1] - 0.25).abs() < 1e-6 && q[2] == 0.0);
    assert!((w[0] - 0.5).abs() < 1e-6 && (w[1] - 0.25).abs() < 1e-6);
    let (q, w) = closest_on_triangle([2.0, -1.0, 0.0], t);
    assert_eq!((q, w), ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]));
}

#[test]
fn a_sheet_walls_off_the_voxels_next_to_it_with_its_velocity() {
    let d = grid();
    let cloth = sheet(0.5);
    let matter = matter_of(setup_with(|s| s.cloths.push(cloth.clone())));
    let mut now = state();
    now.cloths.push(ClothFrame {
        cloth: ClothId(CLOTH),
        positions: cloth.points.clone(),
        velocities: vec![[0.0, 2.0, 0.0]; 4],
        ..ClothFrame::default()
    });
    let mut solids = empty(&d);
    // Half a frame of 1/24 s back: the sheet was 0.04 m lower.
    let stirs = matter.mark(&d, &now, 0.02, &mut solids);
    assert!(stirs.is_empty());
    for k in 0..10 {
        for j in 0..10 {
            for i in 0..10 {
                let c = d.cell(i, j, k);
                // Voxel centres at 0.45 and 0.55 lie 0.01 and 0.09 from
                // the sheet at 0.46: only the lower row is within
                // 0.005 + 0.051.
                assert_eq!(solids.solid[c], j == 4, "voxel {i} {j} {k}");
                if j == 4 {
                    let v = solids.velocity[c];
                    assert!(v[0] == 0.0 && (v[1] - 2.0).abs() < 1e-5 && v[2] == 0.0);
                }
            }
        }
    }
}

#[test]
fn torn_and_burnt_cloth_lets_the_air_through() {
    let d = grid();
    let cloth = sheet(0.5);
    let matter = matter_of(setup_with(|s| s.cloths.push(cloth.clone())));
    let mut now = state();
    let mut frame = ClothFrame {
        cloth: ClothId(CLOTH),
        positions: cloth.points.clone(),
        velocities: vec![[0.0; 3]; 4],
        ..ClothFrame::default()
    };
    frame.torn = vec![[0, 2]];
    now.cloths.push(frame);
    let mut solids = empty(&d);
    matter.mark(&d, &now, 0.0, &mut solids);
    assert!(
        !solids.solid.contains(&true),
        "both triangles share the torn edge"
    );
}

#[test]
fn a_cloth_that_doesnt_collide_isnt_seen() {
    let mut cloth = sheet(0.5);
    cloth.collide = false;
    let matter = matter_of(setup_with(|s| s.cloths.push(cloth)));
    assert!(matter.is_empty());
}

#[test]
fn what_a_source_follows_is_left_out() {
    let mut setup = setup_with(|s| s.cloths.push(sheet(0.5)));
    let mut source = hot_source();
    source.from = Some(SmokeFrom::Cloth {
        cloth: ClothId(CLOTH),
        thickness: 0.05,
    });
    setup.smokes[0].sources.push(source);
    assert!(matter_of(setup).is_empty());
}

#[test]
fn packed_points_wall_off_their_voxel_and_sparse_ones_stir_it() {
    let d = grid();
    let mut mpm = MpmDesc::new(
        MpmId(MPM),
        MpmMaterial::Sand {
            friction_angle: 30.0,
        },
        MpmSource::Points { points: Vec::new() },
        0.05,
        [0.0; 3],
        [1.0; 3],
    );
    mpm.collide = true;
    let matter = matter_of(setup_with(|s| s.mpms.push(mpm)));
    let mut now = state();
    // Eight points of 0.05³ fill a 0.1 m voxel; one fills an eighth.
    let packed: Vec<Vec3> = (0..8)
        .map(|n| [0.12 + 0.01 * n as f32, 0.15, 0.15])
        .collect();
    let mut positions = packed.clone();
    positions.push([0.55, 0.55, 0.55]);
    let mut velocities = vec![[1.0, 0.0, 0.0]; 8];
    velocities[0] = [3.0, 0.0, 0.0];
    velocities.push([0.0, 0.0, -1.0]);
    now.mpms.push(MpmFrame {
        mpm: MpmId(MPM),
        ids: (0..9).collect(),
        positions,
        velocities,
        ..MpmFrame::default()
    });
    let mut solids = empty(&d);
    let stirs = matter.mark(&d, &now, 0.0, &mut solids);
    let full = d.cell(1, 1, 1);
    assert!(solids.solid[full]);
    assert!(
        (solids.velocity[full][0] - 1.25).abs() < 1e-6,
        "the points' mean"
    );
    assert_eq!(solids.solid.iter().filter(|s| **s).count(), 1);
    assert_eq!(stirs.len(), 1);
    assert_eq!(stirs[0].cell, d.cell(5, 5, 5));
    assert!((stirs[0].share - 0.25).abs() < 1e-5);
    assert_eq!(stirs[0].velocity, [0.0, 0.0, -1.0]);
}

#[test]
fn a_big_particle_is_stamped_as_a_ball() {
    let d = grid();
    let mut system = ParticleSystemDesc::new(ParticleSystemId(SYSTEM));
    system.radius = 0.12;
    let matter = matter_of(setup_with(|s| s.particles.push(system)));
    let mut now = state();
    now.particles.push(ParticleFrame {
        system: ParticleSystemId(SYSTEM),
        ids: vec![0],
        positions: vec![[0.5, 0.5, 0.5]],
        velocities: vec![[0.0, -1.0, 0.0]],
        orientations: vec![IDENTITY_QUAT],
        spins: vec![[0.0; 3]],
        scales: vec![1.0],
        ages: vec![0.0],
        lifetimes: vec![0.0],
        prototypes: vec![0],
        ..ParticleFrame::default()
    });
    let mut solids = empty(&d);
    let stirs = matter.mark(&d, &now, 0.0, &mut solids);
    assert!(stirs.is_empty());
    // The eight voxel centres 0.087 from the centre, and none further out.
    assert_eq!(solids.solid.iter().filter(|s| **s).count(), 8);
    assert!(solids.solid[d.cell(4, 4, 4)] && solids.solid[d.cell(5, 5, 5)]);
    assert_eq!(solids.velocity[d.cell(5, 5, 5)], [0.0, -1.0, 0.0]);
}

#[test]
fn stirred_air_takes_on_the_points_velocity() {
    let d = Dims {
        n: [3, 1, 1],
        dx: 0.1,
        origin: [0.0; 3],
    };
    let mut u = vec![0.0; 4];
    let mut v = vec![0.0; 6];
    let mut w = vec![0.0; 6];
    let stirs = [crate::smoke_matter::Stir {
        cell: 1,
        share: 1.0,
        velocity: [2.0, 0.0, 0.0],
    }];
    let solid = vec![false; 3];
    stir(&d, &stirs, &solid, 0.01, [&mut u, &mut v, &mut w]);
    // Its two x faces, 1 - e^-2 of the way there.
    let pulled = 2.0 * (1.0 - (-2.0f32).exp());
    assert!((u[1] - pulled).abs() < 1e-5 && (u[2] - pulled).abs() < 1e-5);
    assert_eq!((u[0], u[3]), (0.0, 0.0));
}

/// A burst of big, weightless particles shot along +x through the middle
/// of the rising smoke from `frame` on.
fn shot(frame: i32) -> ParticleSystemDesc {
    let mut system = ParticleSystemDesc::new(ParticleSystemId(SYSTEM));
    system.radius = 0.06;
    system.gravity_scale = 0.0;
    system.drag = 0.0;
    system.collide = true;
    let half = std::f32::consts::FRAC_1_SQRT_2;
    // Its up (+y) turned onto +x.
    let frame_pose = Pose {
        position: [-0.4, 0.35, 0.0],
        rotation: [0.0, 0.0, -half, half],
    };
    let mut e = EmitterDesc::new(EmitterId(1), frame_pose, frame, frame);
    e.rate = 0.0;
    e.burst = 40;
    e.speed = 3.0;
    e.speed_random = 0.0;
    e.spread = 0.15;
    e.lifetime = 0.0;
    system.emitters.push(e);
    system
}

#[test]
fn particles_shot_through_smoke_carry_it_along() {
    let frames = 18;
    let plain = scene(domain(hot_source()), frames);
    let mut shooting = plain.clone();
    shooting.particles.push(shot(12));
    let still = centroid(&smoke(&run(plain, frames), frames));
    let pushed = centroid(&smoke(&run(shooting, frames), frames));
    assert!(
        pushed[0] > still[0] + 0.01,
        "the smoke moved along: {:?} against {:?}",
        pushed,
        still
    );
}
