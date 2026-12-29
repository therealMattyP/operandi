//! Viscosity for the FLIP liquid (`flip_viscosity.rs`): the solve against
//! the exact decay of a shear wave, rigid motion untouched, the compact
//! operator matching the whole grid's, thick liquid slowing a dam break
//! and sticking to the floor, a free blob keeping its spin, determinism
//! and the setting's range.

use crate::flip_grid::Faces;
use crate::flip_tests::{block_fill, liquid, run, scene, tank};
use crate::flip_viscosity::{ViscousGrid, apply_viscosity};
use crate::flip_world::FlipWorld;
use crate::shape_cache::ShapeCache;
use crate::smoke_advect::Dims;
use crate::smoke_world::Solids;
use crate::*;

fn faces(d: &Dims, f: impl Fn(usize, [f32; 3]) -> f32) -> Faces {
    [0, 1, 2].map(|a| {
        let size = d.face_size(a);
        (0..size.iter().product())
            .map(|i| {
                let ijk = [
                    i % size[0],
                    (i / size[0]) % size[1],
                    i / (size[0] * size[1]),
                ];
                // The face's position, in voxels from the corner.
                let mut at = ijk.map(|v| v as f32 + 0.5);
                at[a] -= 0.5;
                f(a, at)
            })
            .collect()
    })
}

fn open_grid(n: [usize; 3]) -> Dims {
    Dims {
        n,
        dx: 0.01,
        origin: [0.0; 3],
    }
}

fn no_solids(d: &Dims) -> Solids {
    Solids {
        solid: vec![false; d.cells()],
        velocity: vec![[0.0; 3]; d.cells()],
        matter: Vec::new(),
    }
}

/// A shear wave `u_x = sin(π (j + 1) / (n + 1))` across a slab of liquid
/// between two sticky walls in y is an eigenvector of the discrete
/// operator: one implicit step scales it by exactly `1 / (1 + h ν λ)`.
/// The slab is long in x and open at its ends, where the shear has nothing
/// to pull against; the middle is checked.
#[test]
fn a_shear_wave_decays_at_the_implicit_rate() {
    let d = open_grid([40, 16, 4]);
    let n = d.n[1] as f64;
    let liquid = vec![true; d.cells()];
    let solids = no_solids(&d);
    let grid = ViscousGrid {
        d: &d,
        liquid: &liquid,
        solids: &solids,
        closed: [false, false, true, true, false, false],
        no_slip: true,
        scale: None,
    };
    let wave = |j: f32| (std::f64::consts::PI * f64::from(j + 0.5) / (n + 1.0)).sin() as f32;
    let mut vel = faces(&d, |a, at| if a == 0 { wave(at[1]) } else { 0.0 });
    let before = vel[0].clone();
    let (nu, h) = (0.5, 1.0 / 2400.0);
    let report = apply_viscosity(&grid, &mut vel, nu, h);
    assert!(report.residual <= 1.0e-5, "{report:?}");
    let dx = f64::from(d.dx);
    let lambda = (2.0 - 2.0 * (std::f64::consts::PI / (n + 1.0)).cos()) / (dx * dx);
    let expected = 1.0 / (1.0 + f64::from(h) * f64::from(nu) * lambda);
    let size = d.face_size(0);
    let mut checked = 0;
    for (i, (&b, &v)) in before.iter().zip(&vel[0]).enumerate() {
        let x = i % size[0];
        if x.abs_diff(d.n[0] / 2) > 3 || b.abs() < 0.1 {
            continue;
        }
        let ratio = f64::from(v) / f64::from(b);
        assert!((ratio - expected).abs() < 1.0e-4, "{ratio} vs {expected}");
        checked += 1;
    }
    assert!(checked > 50, "{checked}");
}

/// A blob moving and spinning as a rigid body has no strain: any
/// viscosity leaves it as it is, though particle to grid left the air
/// around it at zero. Per-component diffusion would slow the spin at the
/// free surface.
#[test]
fn rigid_motion_is_untouched() {
    let d = open_grid([12, 12, 12]);
    let liquid: Vec<bool> = (0..d.cells())
        .map(|c| {
            let ijk = d.ijk(c);
            ijk.iter().all(|&v| (3..9).contains(&v))
        })
        .collect();
    let solids = no_solids(&d);
    let grid = ViscousGrid {
        d: &d,
        liquid: &liquid,
        solids: &solids,
        closed: [true; 6],
        no_slip: true,
        scale: None,
    };
    // Spinning about y through the middle, and drifting in x.
    let (w, drift) = (3.0, 0.4);
    let mut vel = faces(&d, |a, at| {
        let (x, z) = ((at[0] - 6.0) * d.dx, (at[2] - 6.0) * d.dx);
        match a {
            0 => drift - w * z,
            2 => w * x,
            _ => 0.0,
        }
    });
    // As particle to grid leaves it: nothing on the faces in the air.
    let wet = crate::flip_grid::liquid_faces(&d, &liquid);
    for a in 0..3 {
        for (v, &w) in vel[a].iter_mut().zip(&wet[a]) {
            if !w {
                *v = 0.0;
            }
        }
    }
    let before = vel.clone();
    apply_viscosity(&grid, &mut vel, 10.0, 1.0 / 24.0);
    for a in 0..3 {
        for ((&b, &v), &w) in before[a].iter().zip(&vel[a]).zip(&wet[a]) {
            if w {
                assert!((b - v).abs() < 1.0e-3, "axis {a}: {b} became {v}");
            }
        }
    }
}

/// The operator is symmetric: the solve's conjugate gradients rely on it.
#[test]
fn the_operator_is_symmetric_with_bodies_and_air() {
    let d = open_grid([7, 6, 5]);
    let liquid: Vec<bool> = (0..d.cells()).map(|c| (c * 7919) % 5 != 0).collect();
    let mut solids = no_solids(&d);
    for c in (0..d.cells()).filter(|c| c % 11 == 3) {
        solids.solid[c] = true;
        solids.velocity[c] = [0.3, -0.2, 0.1];
    }
    let liquid: Vec<bool> = liquid
        .iter()
        .zip(&solids.solid)
        .map(|(&l, &s)| l && !s)
        .collect();
    for no_slip in [false, true] {
        let grid = ViscousGrid {
            d: &d,
            liquid: &liquid,
            solids: &solids,
            closed: [true, false, true, true, false, true],
            no_slip,
            scale: None,
        };
        let p = faces(&d, |a, at| {
            (at[0] * 1.3 + at[1] * 0.7 - at[2] + a as f32).sin()
        });
        let q = faces(&d, |a, at| {
            (at[0] * 0.4 - at[1] * 1.9 + at[2] * 0.3 * a as f32).cos()
        });
        let (pq, qp) = crate::flip_viscosity::symmetry_check(&grid, &p, &q, 2.5);
        assert!(
            (pq - qp).abs() <= 1.0e-9 * pq.abs().max(1.0),
            "{pq} vs {qp}"
        );
    }
}

/// The solve's operator over the liquid's own faces and samples gives the
/// same numbers as the operator over the whole grid, with bodies, closed
/// walls and air, sliding or sticking; and the whole grid's is zero off
/// the faces the solve moves.
#[test]
fn the_compact_operator_matches_the_whole_grid() {
    let d = open_grid([9, 7, 6]);
    let mut solids = no_solids(&d);
    for c in (0..d.cells()).filter(|c| c % 13 == 5) {
        solids.solid[c] = true;
        solids.velocity[c] = [0.2, 0.1, -0.3];
    }
    // A lumpy blob in the middle, so most of the grid is air.
    let liquid: Vec<bool> = (0..d.cells())
        .map(|c| {
            let [i, j, k] = d.ijk(c);
            let r = [i as f32 - 4.0, j as f32 - 2.5, k as f32 - 2.5];
            r[0] * r[0] + r[1] * r[1] * 1.5 + r[2] * r[2] < 7.0 + (c % 3) as f32
        })
        .zip(&solids.solid)
        .map(|(l, &s)| l && !s)
        .collect();
    for no_slip in [false, true] {
        let grid = ViscousGrid {
            d: &d,
            liquid: &liquid,
            solids: &solids,
            closed: [true, false, true, false, false, true],
            no_slip,
            scale: None,
        };
        let p = faces(&d, |a, at| {
            (at[0] * 0.9 - at[1] * 1.4 + at[2] * 0.6 + a as f32).sin()
        });
        let (diff, size) = crate::flip_viscosity::compact_check(&grid, &p, 3.0);
        assert!(size > 0.1, "the test reads something: {size}");
        assert!(diff <= 1.0e-12 * size, "{diff} off, of {size}");
    }
}

/// Honey's dam break hardly moves in the time water's has crossed the
/// tank, and keeps its particles.
#[test]
fn thick_liquid_flows_slowly() {
    let front = |viscosity: f32| {
        let mut desc = tank();
        desc.fills.push(block_fill([0.0; 3], [0.25, 0.375, 0.25]));
        desc.viscosity = viscosity;
        desc.no_slip = true;
        let sim = run(scene(desc, 13), 13);
        let f = liquid(&sim, 13);
        let x = f.positions.iter().map(|p| p[0]).fold(0.0, f32::max);
        (x, f.len(), liquid(&sim, 1).len())
    };
    let (water, _, _) = front(0.0);
    let (honey, count, start) = front(500.0);
    assert!(water > 0.7, "water's front at {water}");
    assert!(honey < 0.45, "honey's front at {honey}");
    assert_eq!(count, start);
}

/// Thick liquid sliding along the floor: sticking (no-slip) it stops,
/// slipping it slides on as a whole.
#[test]
fn thick_liquid_sticks_to_the_floor_only_with_no_slip() {
    let slide = |no_slip: bool| {
        let mut desc = tank();
        let mut fill = block_fill([0.3, 0.0, 0.0], [0.5, 0.125, 0.25]);
        fill.velocity = [1.0, 0.0, 0.0];
        desc.fills.push(fill);
        desc.viscosity = 200.0;
        desc.no_slip = no_slip;
        desc.closed_walls = [false, false, true, true, true, true];
        let sim = run(scene(desc, 7), 7);
        let f = liquid(&sim, 7);
        f.velocities.iter().map(|v| v[0]).sum::<f32>() / f.len() as f32
    };
    let stuck = slide(true);
    let slipping = slide(false);
    assert!(stuck < 0.1, "sticking liquid still moves at {stuck}");
    assert!(slipping > 0.6, "slipping liquid slowed to {slipping}");
}

/// The liquid's angular momentum about the vertical through `c`, per unit
/// mass.
fn spin(f: &FlipFrame, c: f32) -> f64 {
    f.positions
        .iter()
        .zip(&f.velocities)
        .map(|(p, v)| {
            let (x, z) = (f64::from(p[0] - c), f64::from(p[2] - c));
            x * f64::from(v[2]) - z * f64::from(v[0])
        })
        .sum::<f64>()
        / f.len().max(1) as f64
}

/// A free blob spinning in zero gravity keeps its spin however thick it
/// is: viscosity only takes out shear, and a rigid spin has none. (The
/// air beside it keeps the spin the solve gave it; extrapolated as a
/// constant, honey lost 40% of it in six frames.)
#[test]
fn a_thick_free_blob_keeps_spinning() {
    let water = blob_spin(0.0);
    let honey = blob_spin(1000.0);
    assert!(honey > 0.85, "kept {honey} of the spin");
    assert!(
        (honey - water).abs() < 0.03,
        "honey kept {honey}, water {water}"
    );
}

/// A floating cube spun at 2 rad/s about the vertical, stepped six
/// frames: the spin kept, as a share.
fn blob_spin(mu: f32) -> f64 {
    let mut desc = FlipDesc::new(FlipId(700), [0.0; 3], [0.5; 3], 1.0 / 32.0);
    desc.transfer = FlipTransfer::Apic;
    desc.gravity_scale = 0.0;
    desc.viscosity = mu;
    desc.fills.push(block_fill([0.15; 3], [0.35; 3]));
    let setup = scene(desc, 7).normalized();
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
    let rate = 2.0;
    let f = &mut particles[0];
    for (p, v) in f.positions.iter().zip(f.velocities.iter_mut()) {
        let (x, z) = (p[0] - 0.25, p[2] - 0.25);
        *v = [-rate * z, 0.0, rate * x];
    }
    let before = spin(&particles[0], 0.25);
    let air = crate::rule_fields::Fields::default();
    for frame in 2..=7 {
        world.step(
            &mut particles,
            (&state, &state),
            Vec::new(),
            (frame, &air),
            &crate::abort::Abort::never(),
        );
    }
    spin(&particles[0], 0.25) / before
}

#[test]
fn viscous_reruns_are_bit_for_bit_the_same() {
    let make = || {
        let mut desc = tank();
        desc.fills.push(block_fill([0.0; 3], [0.25, 0.375, 0.25]));
        desc.viscosity = 20.0;
        desc.no_slip = true;
        scene(desc, 6)
    };
    let (a, b) = (run(make(), 6), run(make(), 6));
    assert_eq!(
        crate::flip_tests::bytes(&a, 1..=6),
        crate::flip_tests::bytes(&b, 1..=6)
    );
}

#[test]
fn viscosity_out_of_range_is_refused_and_none_is_not_saved() {
    for bad in [-1.0, f32::NAN, f32::INFINITY, MAX_FLIP_VISCOSITY * 2.0] {
        let mut desc = tank();
        desc.viscosity = bad;
        assert!(Simulation::new(scene(desc, 2)).is_err(), "{bad} was taken");
    }
    let json = serde_json::to_string(&tank()).unwrap();
    assert!(!json.contains("viscosity"));
    let mut desc = tank();
    desc.viscosity = 2.0;
    assert!(
        serde_json::to_string(&desc)
            .unwrap()
            .contains("\"viscosity\":2.0")
    );
}
