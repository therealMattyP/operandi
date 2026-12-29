//! What acts on whitewater from outside (whitewater.rs): forces push
//! spray and bubbles (a force's list decides which whitewater), new
//! whitewater takes the values of the liquid it is made from, a moving
//! body pushes whitewater ahead instead of swallowing it, and a smoke
//! source on a liquid emits by a value.

use std::sync::atomic::AtomicBool;

use crate::flip_tests::{dam, scene};
use crate::rules::{RuleDesc, RuleTarget};
use crate::*;

const LIQUID: FlipId = FlipId(700);
const WHITE: WhitewaterId = WhitewaterId(900);
const END: i32 = 14;
/// A frame with spray in the air, before it reaches the domain's wall.
const AIRBORNE: i32 = 8;
/// Turns a force's +Y axis to +X.
const ALONG_X: Quat = [
    0.0,
    0.0,
    -std::f32::consts::FRAC_1_SQRT_2,
    std::f32::consts::FRAC_1_SQRT_2,
];

fn lively() -> WhitewaterDesc {
    WhitewaterDesc {
        id: WHITE,
        liquid: LIQUID,
        trapped_air_rate: 2000.0,
        wave_crest_rate: 2000.0,
        speed_range: [0.2, 1.5],
        ..WhitewaterDesc::default()
    }
}

fn splash(frames: i32) -> SimSetup {
    let mut setup = scene(dam(), frames);
    setup.whitewaters.push(lively());
    setup
}

fn run(setup: SimSetup, to: i32) -> Simulation {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(to, &AtomicBool::new(false), |_| {}).unwrap();
    sim
}

fn white(sim: &Simulation, frame: i32) -> WhitewaterFrame {
    sim.frame(frame).unwrap().state.whitewaters[0].clone()
}

/// A push of `strength` m/s² along +X on everything it reaches.
fn wind(strength: f32, bodies: Option<Vec<BodyId>>) -> ForceDesc {
    ForceDesc {
        by_value: None,
        id: ForceId(1),
        kind: ForceKind::Directional,
        frame: Pose {
            position: [0.0; 3],
            rotation: ALONG_X,
        },
        strength,
        per_mass: true,
        falloff: None,
        bodies,
        track: None,
        surface: None,
    }
}

/// The mean X velocity of the frame's spray.
fn spray_vx(w: &WhitewaterFrame) -> f32 {
    let vx: Vec<f32> = (w.kinds.iter().zip(&w.velocities))
        .filter(|(k, _)| **k == WhitewaterKind::Spray)
        .map(|(_, v)| v[0])
        .collect();
    assert!(!vx.is_empty(), "there is spray");
    vx.iter().sum::<f32>() / vx.len() as f32
}

#[test]
fn a_force_pushes_spray_and_its_list_decides_which_whitewater() {
    let plain = run(splash(END), END);
    // Only the whitewater is on the list: the liquid stays as it was.
    let mut blown = splash(END);
    blown.forces.push(wind(300.0, Some(vec![BodyId(WHITE.0)])));
    let blown = run(blown, END);
    // Before the spray reaches the domain's wall, where it stops.
    let (calm, windy) = (
        spray_vx(&white(&plain, AIRBORNE)),
        spray_vx(&white(&blown, AIRBORNE)),
    );
    assert!(windy > calm + 0.1, "{calm} -> {windy}");
    assert_eq!(
        crate::flip_tests::bytes(&plain, 1..=END),
        crate::flip_tests::bytes(&blown, 1..=END),
        "the liquid isn't on the list"
    );
    // A force whose list leaves the whitewater out doesn't push it.
    let mut other = splash(END);
    other.forces.push(wind(300.0, Some(vec![BodyId(LIQUID.0)])));
    let other = run(other, END);
    let mut aside = white(&other, AIRBORNE);
    aside.values = Default::default();
    assert!(spray_vx(&aside) < windy - 0.1);
}

#[test]
fn a_force_speeds_spray_by_its_strength() {
    let field = crate::forces::ForceField::new(
        &[wind(30.0, None)],
        &[],
        &crate::clock::Clock::new(&splash(END).settings),
    );
    let air = crate::rule_fields::Fields::default();
    let domain = WhitewaterDomain {
        min: [-10.0; 3],
        max: [10.0; 3],
        closed_walls: [false; 6],
    };
    let mut world = WhitewaterWorld::new(domain, [0.0; 3]);
    world.forces = Some(crate::whitewater::WhitewaterForces {
        field: &field,
        air: &air,
        id: WHITE,
    });
    let mut spray = WhitewaterFrame {
        whitewater: WHITE,
        ids: vec![0],
        positions: vec![[0.0; 3]],
        velocities: vec![[0.0; 3]],
        kinds: vec![WhitewaterKind::Spray],
        lifetimes: vec![5.0],
        ages: vec![0.0],
        next_id: 1,
        ..WhitewaterFrame::default()
    };
    let desc = WhitewaterDesc {
        spray_drag: 0.0,
        ..WhitewaterDesc::default()
    };
    whitewater_step(&desc, &FlipFrame::default(), &world, 0.1, 2, &mut spray);
    // 30 m/s² for 0.1 s along +X.
    let v = spray.velocities[0];
    assert!((v[0] - 3.0).abs() < 1e-3 && v[1].abs() < 1e-4, "{v:?}");
}

#[test]
fn new_whitewater_takes_the_values_of_the_liquid_it_comes_from() {
    let mut setup = splash(END);
    // The liquid's left part is blue, from the start on.
    setup.rules.push(RuleDesc {
        every_substep: false,
        name: "blue".into(),
        target: RuleTarget::Liquid(LIQUID),
        when: String::new(),
        set: "blue".into(),
        to: "if(@id % 2 == 0, 1, 0)".into(),
        points: Vec::new(),
        fields: Vec::new(),
    });
    let sim = run(setup, END);
    let w = white(&sim, END);
    let blue = w.values.get("blue").expect("taken from the liquid");
    // A voxel's mean: some of each, and in between where they mix.
    assert!(blue.iter().all(|b| (0.0..=1.0).contains(b)));
    assert!(blue.iter().any(|&b| b > 0.2 && b < 0.8), "a mix");
    // Without values on the liquid it carries none.
    assert!(white(&run(splash(END), END), END).values.is_empty());
}

#[test]
fn a_moving_body_pushes_whitewater_ahead() {
    // A wall at x = 0.5 moving along +X at 1 m/s; left of it is inside.
    let inside = |p: Vec3| p[0] < 0.5;
    let push = |p: Vec3| {
        (p[0] < 0.5).then_some(WhitewaterBodyPush {
            surface: [0.5, p[1], p[2]],
            normal: [1.0, 0.0, 0.0],
            velocity: [1.0, 0.0, 0.0],
        })
    };
    let domain = WhitewaterDomain {
        min: [-1.0; 3],
        max: [2.0; 3],
        closed_walls: [false; 6],
    };
    let mut world = WhitewaterWorld::new(domain, [0.0; 3]);
    world.bodies = Some(&inside);
    let spray = || WhitewaterFrame {
        whitewater: WHITE,
        ids: vec![0],
        positions: vec![[0.52, 1.0, 0.0]],
        velocities: vec![[-1.0, 0.0, 0.0]],
        kinds: vec![WhitewaterKind::Spray],
        lifetimes: vec![1.0],
        ages: vec![0.0],
        next_id: 1,
        ..WhitewaterFrame::default()
    };
    let liquid = FlipFrame::default();
    let desc = WhitewaterDesc::default();
    // A still wall: the spray flies into it and is gone.
    let mut swallowed = spray();
    whitewater_step(&desc, &liquid, &world, 1.0 / 24.0, 2, &mut swallowed);
    assert!(swallowed.is_empty());
    // A moving wall pushes it ahead and takes it along.
    world.push = Some(&push);
    let mut pushed = spray();
    whitewater_step(&desc, &liquid, &world, 1.0 / 24.0, 2, &mut pushed);
    assert_eq!(pushed.len(), 1);
    assert!(pushed.positions[0][0] >= 0.5, "{:?}", pushed.positions[0]);
    // Taken up to the wall's speed; the air's drag takes a little off
    // in the substeps after.
    assert!(pushed.velocities[0][0] > 0.95, "{:?}", pushed.velocities[0]);
}

#[test]
fn a_smoke_source_on_a_liquid_emits_by_value() {
    let source = |by_value: Option<&str>| {
        let mut s = SmokeSource::new(
            SmokeShape::Sphere { radius: 0.05 },
            Pose::at([0.9, 0.45, 0.2]),
        );
        s.temperature = 0.0;
        s.from = Some(SmokeFrom::Liquid {
            flip: LIQUID,
            radius: 0.03,
        });
        s.by_value = by_value.map(str::to_owned);
        s
    };
    let air = |by_value: Option<&str>| {
        let mut d = SmokeDesc::new(SmokeId(950), [0.0; 3], [1.0, 0.5, 0.25], 0.05);
        d.density_weight = 0.0;
        d.sources.push(source(by_value));
        d
    };
    let density = |setup: SimSetup| {
        let sim = run(setup, 4);
        let f = &sim.frame(4).unwrap().state.smokes[0];
        f.voxels(SmokeChannel::Density).map(|(_, d)| d).sum::<f32>()
    };
    let with = |by_value: Option<&str>, rule: bool| {
        let mut setup = scene(dam(), 4);
        setup.smokes.push(air(by_value));
        if rule {
            setup.rules.push(RuleDesc {
                every_substep: false,
                name: "steam".into(),
                target: RuleTarget::Liquid(LIQUID),
                when: "@y > 0.25".into(),
                set: "steam".into(),
                to: "1".into(),
                points: Vec::new(),
                fields: Vec::new(),
            });
        }
        setup
    };
    let all = density(with(None, false));
    let marked = density(with(Some("steam"), true));
    assert!(marked > 0.0, "the marked top steams");
    assert!(marked < all, "{marked} < {all}");
    assert_eq!(density(with(Some("steam"), false)), 0.0, "nothing marked");
}

/// The mean Z velocity of the frame's spray that has been in the air a
/// while (new spray has the liquid's velocity).
fn spray_vz(w: &WhitewaterFrame) -> f32 {
    let vz: Vec<f32> = (0..w.len())
        .filter(|&i| w.kinds[i] == WhitewaterKind::Spray && w.ages[i] > 0.1)
        .map(|i| w.velocities[i][2])
        .collect();
    assert!(!vz.is_empty(), "there is spray");
    vz.iter().sum::<f32>() / vz.len() as f32
}

#[test]
fn a_smoke_flow_force_carries_spray_with_the_air() {
    // Air around the tank, blown along +Z all through by a source as big
    // as the box; no heat, so nothing rises.
    const AIR: SmokeId = SmokeId(950);
    const BLOW: f32 = 2.0;
    let (lo, hi) = ([-0.2, -0.2, -0.2], [1.2, 0.8, 0.5]);
    let mut air = SmokeDesc::new(AIR, lo, hi, 0.1);
    let half = [0, 1, 2].map(|a| 0.5 * (hi[a] - lo[a]));
    let centre = [0, 1, 2].map(|a| 0.5 * (hi[a] + lo[a]));
    let mut fan = SmokeSource::new(SmokeShape::Box { half_extents: half }, Pose::at(centre));
    fan.temperature = 0.0;
    fan.velocity = [0.0, 0.0, BLOW];
    air.sources.push(fan);
    let flow = ForceDesc {
        id: ForceId(2),
        kind: ForceKind::Flow { domain: AIR },
        frame: Pose::IDENTITY,
        strength: 10.0,
        per_mass: true,
        falloff: None,
        bodies: Some(vec![BodyId(WHITE.0)]),
        track: None,
        surface: None,
        by_value: None,
    };
    let mut calm = splash(END);
    calm.smokes.push(air);
    let mut blown = calm.clone();
    blown.forces.push(flow);
    assert!(blown.whitewater_reaches_out(), "it reads the smoke");
    assert!(!calm.whitewater_reaches_out());
    let (calm, blown) = (run(calm, AIRBORNE), run(blown, AIRBORNE));
    let (still, carried) = (
        spray_vz(&white(&calm, AIRBORNE)),
        spray_vz(&white(&blown, AIRBORNE)),
    );
    assert!(carried > still + 0.2, "{still} -> {carried}");
    assert!(
        carried <= BLOW + 1e-3,
        "never faster than the air: {carried}"
    );
    // The liquid isn't on the list.
    assert_eq!(
        crate::flip_tests::bytes(&calm, 1..=AIRBORNE),
        crate::flip_tests::bytes(&blown, 1..=AIRBORNE)
    );
}
