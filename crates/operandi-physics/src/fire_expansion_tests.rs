//! Burning gas swells (smoke.rs `FireSettings::expansion`): the pressure
//! projection leaves the velocity spreading out where fuel burns, by the
//! gas the burning makes; nothing changes without an expansion, a closed
//! box stays finite, and a bad expansion is refused.

use crate::smoke_advect::Dims;
use crate::smoke_pressure::{Boundary, outflow, project_expanding};
use crate::smoke_tests::{domain, run, scene, smoke};
use crate::*;

/// A burning sphere of fuel in still, weightless air: only the swelling
/// moves anything.
fn burning(expansion: f32) -> SmokeDesc {
    let mut source = SmokeSource::new(
        SmokeShape::Sphere { radius: 0.12 },
        Pose::at([0.0, 0.5, 0.0]),
    );
    source.density = 0.0;
    source.fuel = 4.0;
    source.temperature = 300.0;
    let mut desc = domain(source);
    desc.heat_lift = 0.0;
    desc.density_weight = 0.0;
    desc.vorticity = 0.0;
    desc.output_velocity = true;
    desc.fire = Some(FireSettings {
        expansion,
        ..FireSettings::default()
    });
    desc
}

/// The mean speed away from the source's centre over the voxels between
/// `from` and `to` metres from it.
fn outward(f: &SmokeFrame, (from, to): (f32, f32)) -> f32 {
    let centre = [0.0, 0.5, 0.0];
    let d = f.active_dims();
    let (mut sum, mut count) = (0.0, 0);
    for (i, v) in f.velocity.iter().enumerate() {
        let i = i as u32;
        let voxel = [
            f.active_min[0] + i % d[0],
            f.active_min[1] + (i / d[0]) % d[1],
            f.active_min[2] + i / (d[0] * d[1]),
        ];
        let at = f.voxel_centre(voxel);
        let off = [0, 1, 2].map(|a| at[a] - centre[a]);
        let r = off.iter().map(|x| x * x).sum::<f32>().sqrt();
        if (from..to).contains(&r) {
            sum += (0..3).map(|a| v[a] * off[a] / r).sum::<f32>();
            count += 1;
        }
    }
    sum / count.max(1) as f32
}

#[test]
fn burning_gas_swells_and_pushes_the_air_around_it_away() {
    let still = smoke(&run(scene(burning(0.0), 3), 3), 3);
    let swelling = smoke(&run(scene(burning(2.0), 3), 3), 3);
    assert!(still.total(SmokeChannel::Flame) > 0.0, "it burns");
    let shell = (0.15, 0.3);
    assert!(
        outward(&still, shell).abs() < 1.0e-3,
        "no expansion, no push: {}",
        outward(&still, shell)
    );
    assert!(
        outward(&swelling, shell) > 0.02,
        "the air around the fire moves away: {}",
        outward(&swelling, shell)
    );
}

#[test]
fn the_projection_leaves_the_gas_made_as_outflow() {
    // Still air in an open 12³ box; the middle 2³ voxels make gas.
    let n = 12;
    let d = Dims {
        n: [n; 3],
        dx: 1.0 / n as f32,
        origin: [0.0; 3],
    };
    let faces = |a: usize| d.face_size(a).iter().product::<usize>();
    let (mut u, mut v, mut w) = (
        vec![0.0; faces(0)],
        vec![0.0; faces(1)],
        vec![0.0; faces(2)],
    );
    let made: Vec<f32> = (0..d.cells())
        .map(|c| {
            let middle = d.ijk(c).iter().all(|&i| i == n / 2 || i + 1 == n / 2);
            if middle { 3.0 } else { 0.0 }
        })
        .collect();
    let solid = vec![false; d.cells()];
    let still = vec![[0.0f32; 3]; d.cells()];
    let boundary = Boundary {
        solid: &solid,
        solid_velocity: &still,
        closed: [false; 6],
        liquid: None,
    };
    project_expanding(
        &d,
        [&mut u, &mut v, &mut w],
        &boundary,
        Some(&made),
        (500, 1.0e-6),
        None,
    );
    let flow = outflow(&d, [&u, &v, &w], &solid);
    for (c, (&f, &e)) in flow.iter().zip(&made).enumerate() {
        assert!(
            (f - e * d.dx).abs() < 1.0e-4,
            "voxel {c}: outflow {f}, made {}",
            e * d.dx
        );
    }
}

#[test]
fn a_closed_box_of_fire_stays_finite() {
    let mut desc = burning(10.0);
    desc.closed_walls = [true; 6];
    let f = smoke(&run(scene(desc, 6), 6), 6);
    assert!(f.velocity.iter().flatten().all(|v| v.is_finite()));
    let fastest = f
        .velocity
        .iter()
        .flatten()
        .fold(0.0f32, |m, v| m.max(v.abs()));
    assert!(fastest < 10.0, "fastest {fastest} m/s");
}

#[test]
fn an_expansion_out_of_range_is_refused() {
    for bad in [-1.0, MAX_SMOKE_EXPANSION * 2.0, f32::NAN] {
        let setup = scene(burning(bad), 2);
        assert!(Simulation::new(setup).is_err(), "{bad} was taken");
    }
}
