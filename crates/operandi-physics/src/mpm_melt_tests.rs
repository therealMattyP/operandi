//! Melting (`mpm_melt.rs`): a hot solid slumps like a thick liquid where
//! the same solid cold keeps its shape, a molten lump that cools sets in
//! the shape it flowed into, smoke heats the points it touches and the
//! ambient air cools them, heat spreads to neighbours, and melting is
//! refused where it can't work.

use crate::mpm_tests::*;
use crate::smoke::{SmokeDesc, SmokeId, SmokeShape, SmokeSource};
use crate::values::TEMPERATURE;
use crate::*;

/// A jelly cube 40 cm a side on the ground that melts at 100 K above the
/// air, starting at `temperature`, exchanging heat at `exchange` a second.
fn cube(temperature: f32, exchange: f32) -> MpmDesc {
    let mut d = slab(
        MpmMaterial::elastic(),
        block([-0.2, 0.0, -0.05], [0.2, 0.4, 0.05]),
    );
    d.youngs_modulus = 2.0e5;
    d.melting = Some(MpmMelting {
        melting_point: 100.0,
        softening: 20.0,
        viscosity: 5.0,
        heat_exchange: exchange,
        conduction: 0.0,
    });
    d.values = vec![(TEMPERATURE.into(), temperature)];
    d
}

fn width(p: &MpmFrame) -> f32 {
    let (l, r) = spread(p);
    r - l
}

fn temperatures(p: &MpmFrame) -> Vec<f32> {
    p.values.get(TEMPERATURE).unwrap().to_vec()
}

#[test]
fn a_hot_solid_flows_and_a_cold_one_keeps_its_shape() {
    let end = 2 * SECOND;
    let cold = run(scene(cube(0.0, 0.0), end), end);
    let hot = run(scene(cube(200.0, 0.0), end), end);
    let (cold, hot) = (points(&cold, end), points(&hot, end));
    assert!(top(&cold) > 0.3, "the cold cube stands ({})", top(&cold));
    assert!(width(&cold) < 0.5, "and keeps its width ({})", width(&cold));
    assert!(top(&hot) < 0.2, "the hot one slumps ({})", top(&hot));
    assert!(width(&hot) > 0.7, "and spreads ({})", width(&hot));
}

/// Molten at the start and cooled by the air within the first half
/// second: it sets part-way, in the shape it flowed into, and stays so.
#[test]
fn a_cooling_melt_sets_in_its_new_shape() {
    let end = 3 * SECOND;
    let sim = run(scene(cube(200.0, 6.0), end), end);
    let set = points(&sim, SECOND);
    let later = points(&sim, end);
    assert!(
        temperatures(&later).iter().all(|t| *t < 10.0),
        "the air cooled it"
    );
    assert!(top(&set) < 0.38, "it sagged before it set ({})", top(&set));
    assert!(top(&set) > 0.05, "but not flat ({})", top(&set));
    // Set, it neither flows on nor springs back to the cube.
    assert!(
        (top(&later) - top(&set)).abs() < 0.03,
        "it holds its shape ({} then {})",
        top(&set),
        top(&later)
    );
    assert!((width(&later) - width(&set)).abs() < 0.03);
}

/// A hot smoke source on the left half of a cold cube heats the points
/// there, not the ones out of its reach.
#[test]
fn smoke_heats_the_points_it_reaches() {
    let end = SECOND;
    let mut d = cube(0.0, 2.0);
    d.melting.as_mut().unwrap().melting_point = 1.0e4;
    let mut s = scene(d, end);
    let mut air = SmokeDesc::new(SmokeId(30), [-0.6, -0.1, -0.3], [0.6, 0.8, 0.3], 0.05);
    let shape = SmokeShape::Box {
        half_extents: [0.1, 0.25, 0.1],
    };
    let mut torch = SmokeSource::new(shape, Pose::at([-0.2, 0.2, 0.0]));
    torch.temperature = 500.0;
    torch.velocity = [0.0; 3];
    air.sources.push(torch);
    s.smokes.push(air);
    let p = points(&run(s, end), end);
    let t = temperatures(&p);
    // The hottest point on each side.
    let hottest = |left: bool| {
        (0..t.len())
            .filter(|&i| (p.positions[i][0] < -0.1) == left && (p.positions[i][0] > 0.1 || left))
            .map(|i| t[i])
            .fold(0.0, f32::max)
    };
    let (near, far) = (hottest(true), hottest(false));
    assert!(near > 20.0, "near the torch it warms ({near})");
    assert!(far < 1.0, "out of its reach it doesn't ({far})");
}

/// A hot plate under the block heats the points that touch it and melts
/// them; the top, out of its reach, stays cold. A plate at the air's
/// temperature (0) heats nothing.
#[test]
fn a_hot_body_heats_the_points_that_touch_it() {
    let end = SECOND;
    let plate = |kelvin: f32| {
        let mut s = scene(cube(0.0, 4.0), end);
        s.bodies[0].temperature = kelvin;
        let p = points(&run(s, end), end);
        let t = temperatures(&p);
        let (low, high): (Vec<f32>, Vec<f32>) = (0..t.len())
            .filter(|&i| p.positions[i][1] < 0.03 || p.positions[i][1] > 0.3)
            .fold((Vec::new(), Vec::new()), |(mut low, mut high), i| {
                if p.positions[i][1] < 0.03 {
                    low.push(t[i]);
                } else {
                    high.push(t[i]);
                }
                (low, high)
            });
        let hottest = |v: &[f32]| v.iter().copied().fold(0.0, f32::max);
        (hottest(&low), hottest(&high))
    };
    let (bottom, top) = plate(400.0);
    assert!(bottom > 100.0, "the bottom melts ({bottom})");
    assert!(top < 1.0, "the top stays cold ({top})");
    assert_eq!(plate(0.0), (0.0, 0.0), "a plate at the air's temperature");
}

/// Without smoke or heat exchange, a hot half of a block of points warms
/// the cold half through conduction, and the total heat stays about the
/// same.
#[test]
fn heat_spreads_to_neighbours() {
    let positions = block([-0.2, 0.0, -0.05], [0.2, 0.4, 0.05]);
    let hot: Vec<bool> = positions.iter().map(|p| p[1] > 0.2).collect();
    let mut t: Vec<f32> = hot.iter().map(|&h| if h { 100.0 } else { 0.0 }).collect();
    let melting = MpmMelting {
        conduction: 3.0,
        heat_exchange: 0.0,
        ..MpmMelting::default()
    };
    let fields = crate::rule_fields::Fields::default();
    let before: f32 = t.iter().sum();
    for _ in 0..SECOND {
        crate::mpm_melt::exchange_heat(&melting, (&positions, &mut t), (&fields, 0.1), 1.0 / 24.0);
    }
    let warmest_cold = (0..t.len())
        .filter(|&i| !hot[i])
        .map(|i| t[i])
        .fold(0.0, f32::max);
    assert!(warmest_cold > 10.0, "the cold half warms ({warmest_cold})");
    let after: f32 = t.iter().sum();
    assert!(
        (after - before).abs() < 0.1 * before,
        "{before} then {after}"
    );
}

#[test]
fn melting_is_refused_where_it_cant_work() {
    let mut liquid = cube(0.0, 0.0);
    liquid.material = MpmMaterial::liquid();
    assert!(Simulation::new(scene(liquid, 2)).is_err(), "a liquid");
    let mut pb = cube(0.0, 0.0);
    pb.solver = MpmSolver::POSITION_BASED;
    assert!(Simulation::new(scene(pb, 2)).is_err(), "position-based");
    let mut bad = cube(0.0, 0.0);
    bad.melting.as_mut().unwrap().viscosity = -1.0;
    assert!(
        Simulation::new(scene(bad, 2)).is_err(),
        "a negative viscosity"
    );
}

/// A melting run is the same again and resumed from a frame part-way.
#[test]
fn melting_runs_are_exact() {
    let end = SECOND;
    let a = run(scene(cube(150.0, 2.0), end), end);
    let b = run(scene(cube(150.0, 2.0), end), end);
    let mut c = run(scene(cube(150.0, 2.0), end), end / 2);
    c.advance_to(end, &std::sync::atomic::AtomicBool::new(false), |_| {})
        .unwrap();
    for f in 1..=end {
        assert_eq!(points(&a, f), points(&b, f), "again, frame {f}");
    }
    assert_eq!(points(&a, end), points(&c, end), "resumed");
}
