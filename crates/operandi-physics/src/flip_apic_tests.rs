//! APIC transfers for the FLIP liquid: linear velocity survives the round
//! trip, a spinning ball keeps its spin where PIC loses it, the dam break
//! still keeps its volume, and APIC runs are deterministic, resume exactly
//! and save their gradients (with format 1 files still read).

use std::sync::atomic::AtomicBool;

use crate::flip_apic::{affine_at, to_grid_affine};
use crate::flip_grid::{grid_point, velocity_at};
use crate::flip_tests::{busy, bytes, dam, liquid, run, scene, tank};
use crate::flip_world::{FlipWorld, Moment};
use crate::opsim::{FLIPS_FORMAT_NO_AFFINE, flip_frames};
use crate::opsim_tests::scratch;
use crate::shape_cache::ShapeCache;
use crate::smoke_advect::Dims;
use crate::smoke_world::Solids;
use crate::*;

/// A velocity gradient with rotation, shear and stretch in it, 1/s.
const GRADIENT: [f32; 9] = [0.3, -1.0, 0.2, 1.0, -0.1, 0.4, -0.5, 0.25, -0.2];
const OFFSET: [f32; 3] = [0.5, -0.25, 0.1];

fn linear(p: [f32; 3]) -> [f32; 3] {
    [0, 1, 2].map(|a| OFFSET[a] + (0..3).map(|b| GRADIENT[3 * a + b] * p[b]).sum::<f32>())
}

fn grid() -> Dims {
    Dims {
        n: [8, 8, 8],
        dx: 0.125,
        origin: [0.0; 3],
    }
}

/// Particles on a jittered lattice through the whole grid.
fn lattice(d: &Dims) -> Vec<[f32; 3]> {
    let per = 2 * d.n[0];
    let mut out = Vec::new();
    for k in 0..per {
        for j in 0..per {
            for i in 0..per {
                let jitter = ((i * 7 + j * 13 + k * 29) % 11) as f32 / 11.0 - 0.5;
                let at = |n: usize| (n as f32 + 0.5 + 0.3 * jitter) * d.dx / 2.0;
                out.push([at(i), at(j), at(k)]);
            }
        }
    }
    out
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1.0e-4 * (1.0 + b.abs())
}

#[test]
fn a_linear_velocity_goes_to_the_grid_and_back_unchanged() {
    let d = grid();
    let positions = lattice(&d);
    let velocities: Vec<_> = positions.iter().map(|&p| linear(p)).collect();
    let affine = vec![GRADIENT; positions.len()];
    let transfer = to_grid_affine(&d, &positions, &velocities, &affine);
    for (axis, known) in transfer.known.iter().enumerate() {
        assert!(
            known.iter().all(|&k| k),
            "axis {axis}: every face is reached"
        );
    }
    // Away from the grid's edge (where a sample has fewer than eight
    // faces) the particle gets back its velocity and its gradient.
    for p in [[0.4, 0.5, 0.6], [0.27, 0.71, 0.33], [0.5, 0.5, 0.5]] {
        let g = grid_point(&d, p);
        let v = velocity_at(&d, &transfer.vel, g);
        let c = affine_at(&d, &transfer.vel, g);
        let want = linear(p);
        for a in 0..3 {
            assert!(
                close(v[a], want[a]),
                "velocity {a}: {} vs {}",
                v[a],
                want[a]
            );
        }
        for e in 0..9 {
            assert!(
                close(c[e], GRADIENT[e]),
                "gradient {e}: {} vs {}",
                c[e],
                GRADIENT[e]
            );
        }
    }
}

/// Angular momentum about the ball's centre, about z, per particle.
fn spin(f: &FlipFrame, centre: [f32; 3]) -> f32 {
    let total: f32 = f
        .positions
        .iter()
        .zip(&f.velocities)
        .map(|(p, v)| (p[0] - centre[0]) * v[1] - (p[1] - centre[1]) * v[0])
        .sum();
    total / f.len() as f32
}

/// How much of a weightless ball's spin is left after `steps` steps.
fn spin_kept(transfer: FlipTransfer, flip_ratio: f32, steps: u32) -> f32 {
    let centre = [0.5, 0.25, 0.125];
    let mut desc = tank();
    desc.domain_max = [1.0, 0.5, 0.25];
    desc.transfer = transfer;
    desc.flip_ratio = flip_ratio;
    desc.collide = false;
    desc.fills.push(FlipFill {
        shape: FlipShape::Sphere { radius: 0.1 },
        frame: Pose::at(centre),
        velocity: [0.0; 3],
    });
    let mut setup = scene(desc, 2);
    setup.settings.gravity = [0.0; 3];
    let setup = setup.normalized();
    let world = FlipWorld::new(&setup, &mut ShapeCache::default())
        .unwrap()
        .unwrap();
    let state = FrameState {
        frame: 1,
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
    };
    let mut particles = world.start(&state);
    let omega = 4.0;
    let f = &mut particles[0];
    for (p, v) in f.positions.iter().zip(f.velocities.iter_mut()) {
        *v = [-omega * (p[1] - centre[1]), omega * (p[0] - centre[0]), 0.0];
    }
    let start = spin(f, centre);
    let run = &world.runs[0];
    let d = run.d;
    let solids = Solids {
        solid: vec![false; d.cells()],
        velocity: vec![[0.0; 3]; d.cells()],
        matter: Vec::new(),
    };
    let moment = Moment {
        before: &state,
        now: &state,
        frame: 2,
        t: 1.0,
        h: 1.0 / 96.0,
        step: 0,
        air: &Default::default(),
        walls: None,
        values: None,
    };
    for _ in 0..steps {
        world.substep(run, &mut particles[0], &solids, &moment);
    }
    spin(&particles[0], centre) / start
}

#[test]
fn a_spinning_ball_keeps_its_spin_with_apic_where_pic_loses_it() {
    // A quarter second on a ball under three voxels across: about 0.83 of
    // the spin is left with APIC, as with 95% FLIP, and 0.06 with PIC.
    let apic = spin_kept(FlipTransfer::Apic, 0.0, 24);
    let pic = spin_kept(FlipTransfer::Flip, 0.0, 24);
    assert!(apic > 0.75, "APIC keeps most of the spin: {apic}");
    assert!(pic < 0.25 * apic, "PIC loses most of it: {pic} vs {apic}");
}

#[test]
fn an_apic_dam_break_spreads_and_keeps_its_volume() {
    let mut desc = dam();
    desc.transfer = FlipTransfer::Apic;
    let sim = run(scene(desc, 24), 24);
    let start = liquid(&sim, 1);
    let end = liquid(&sim, 24);
    assert_eq!(start.len(), end.len(), "a closed tank keeps every particle");
    assert_eq!(
        end.affine.len(),
        end.len(),
        "every particle has its gradient"
    );
    let reach = end.positions.iter().fold(0.0f32, |m, p| m.max(p[0]));
    assert!(reach > 0.6, "the water runs along the tank: {reach}");
}

#[test]
fn flip_runs_carry_no_gradients_and_hash_as_before() {
    let setup = scene(dam(), 4);
    let json = serde_json::to_string(&setup.flips[0]).unwrap();
    assert!(
        !json.contains("transfer"),
        "the default stays out of the setup"
    );
    let sim = run(setup, 4);
    assert!(liquid(&sim, 4).affine.is_empty());
}

fn busy_apic() -> SimSetup {
    let mut setup = busy();
    setup.flips[0].transfer = FlipTransfer::Apic;
    setup
}

#[test]
fn apic_reruns_and_resumes_are_bit_for_bit_the_same() {
    let straight = run(busy_apic(), 12);
    let again = run(busy_apic(), 12);
    assert_eq!(bytes(&straight, 1..=12), bytes(&again, 1..=12));
    let dir = scratch("flip-apic-resume");
    let path = dir.join("apic.opsim");
    run(busy_apic(), 7).save(&path, 1).unwrap();
    let mut loaded = Simulation::load(&path, 1, busy_apic()).unwrap();
    assert_eq!(bytes(&loaded, 1..=7), bytes(&straight, 1..=7));
    loaded
        .advance_to(12, &AtomicBool::new(false), |_| {})
        .unwrap();
    assert_eq!(bytes(&loaded, 1..=12), bytes(&straight, 1..=12));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn format_1_liquid_chunks_still_read() {
    let frame = FlipFrame {
        flip: FlipId(3),
        ids: vec![0, 1],
        positions: vec![[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]],
        velocities: vec![[0.5; 3], [-0.5; 3]],
        affine: Vec::new(),
        rest: Vec::new(),
        rest_distortion: Vec::new(),
        next_id: 2,
        particle_volume: 0.25,
        voxel_size: 0.5,
        ..FlipFrame::default()
    };
    // Format 1's layout: the same fields, without the gradients.
    let old = (
        frame.flip,
        frame.ids.clone(),
        frame.positions.clone(),
        frame.velocities.clone(),
        frame.next_id,
        frame.particle_volume,
        frame.voxel_size,
    );
    let body = postcard::to_stdvec(&vec![(5i32, vec![old])]).unwrap();
    let read = flip_frames(FLIPS_FORMAT_NO_AFFINE, &body).unwrap().unwrap();
    assert_eq!(read, vec![(5, vec![frame])]);
    assert!(
        flip_frames(9, &body).unwrap().is_none(),
        "later formats are skipped"
    );
}
