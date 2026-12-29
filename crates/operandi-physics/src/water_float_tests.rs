//! Floating (water_float.rs, a registered world): bodies float at the
//! depth their density gives, sink when heavier than the water, right
//! themselves, drift with a current, ride the ocean's waves and float on
//! another world's water surface, on both solvers.

use std::sync::atomic::AtomicBool;

use crate::ocean::OceanDesc;
use crate::solver_world::{
    Coupling, Grid, SolverWorld, WATER_HEIGHT, WorldDesc, WorldFrame, WorldStep,
};
use crate::test_scenes::*;
use crate::water_float::{FLOAT_KIND, FloatBody, FloatDesc, FloatField, WaterRef};
use crate::water_surface::{FlatWater, WaterSpan};
use crate::*;

const BOX: u64 = 100;

fn floating(density: f32, at: Vec3, rotation: Quat, water: WaterRef, frames: i32) -> SimSetup {
    let mut setup = falling_cubes(0, frames);
    // No ground: only water.
    setup.bodies.clear();
    setup.colliders.clear();
    let mut b = body(BOX, BodyKind::Dynamic, at);
    b.mass = MassSpec::Density(density);
    b.start_pose.rotation = rotation;
    b.may_sleep = false;
    setup.bodies.push(b);
    let half_extents = [1.0, 0.2, 0.5];
    setup
        .colliders
        .push(collider(BodyId(BOX), ColliderShape::Box { half_extents }));
    let float = FloatDesc {
        water,
        ..FloatDesc::default()
    };
    setup
        .worlds
        .push(WorldDesc::new(FLOAT_KIND, 1, &float).unwrap());
    setup
}

fn still_water() -> WaterRef {
    WaterRef::Flat {
        height: 0.0,
        velocity: [0.0; 3],
    }
}

fn sea(resolution: u32, size: f32) -> OceanDesc {
    OceanDesc {
        size,
        resolution,
        cascades: 1,
        wind_speed: 8.0,
        ..OceanDesc::default()
    }
}

fn run(setup: SimSetup) -> Simulation {
    let end = setup.settings.frame_end;
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(end, &AtomicBool::new(false), |_| {})
        .unwrap();
    sim
}

fn pose(sim: &Simulation, frame: i32) -> Pose {
    sim.frame(frame)
        .unwrap()
        .state
        .body(BodyId(BOX))
        .unwrap()
        .pose
}

/// The Y of the body's own up axis in the world.
fn up(q: Quat) -> f32 {
    crate::forces::rotate(q, [0.0, 1.0, 0.0])[1]
}

both_solvers! {
    fn half_as_dense_floats_half_under() {
        let sim = run(floating(500.0, [0.0, 0.5, 0.0], IDENTITY_QUAT, still_water(), 144));
        let y = pose(&sim, 144).position[1];
        // 0.4 m tall, half under: the centre sits at the water line.
        assert!(y.abs() < 0.05, "centre at {y}");
    }

    fn a_quarter_as_dense_floats_higher() {
        let sim = run(floating(250.0, [0.0, 0.5, 0.0], IDENTITY_QUAT, still_water(), 144));
        let y = pose(&sim, 144).position[1];
        // A quarter of 0.4 m under: the centre 0.1 m above the water.
        assert!((y - 0.1).abs() < 0.05, "centre at {y}");
    }

    fn denser_than_water_sinks() {
        let sim = run(floating(2000.0, [0.0, 0.0, 0.0], IDENTITY_QUAT, still_water(), 48));
        let y = pose(&sim, 48).position[1];
        assert!(y < -1.0, "centre at {y}");
    }

    fn a_tipped_plank_rights_itself() {
        let tipped = [0.0, 0.0, 0.5f32.sin(), 0.5f32.cos()]; // 60° about Z
        let sim = run(floating(500.0, [0.0, 0.0, 0.0], tipped, still_water(), 240));
        let q = pose(&sim, 240).rotation;
        assert!(up(q).abs() > 0.97, "up axis {}", up(q));
    }

    fn a_current_carries_it() {
        let river = WaterRef::Flat { height: 0.0, velocity: [1.0, 0.0, 0.0] };
        let sim = run(floating(500.0, [0.0, 0.0, 0.0], IDENTITY_QUAT, river, 96));
        let v = sim.frame(96).unwrap().state.body(BodyId(BOX)).unwrap().velocity.linear;
        assert!((v[0] - 1.0).abs() < 0.15, "speed {v:?}");
    }

    fn it_rides_the_ocean() {
        let ocean = sea(64, 60.0);
        let water = WaterRef::Ocean(Box::new(ocean.clone()));
        let sim = run(floating(500.0, [3.0, 0.0, 2.0], IDENTITY_QUAT, water, 96));
        let waves = crate::ocean::Ocean::new(&ocean).unwrap();
        let mut heights = Vec::new();
        for frame in 48..=96 {
            let p = pose(&sim, frame).position;
            let water = waves.tile_at(frame as f32 / 24.0).water_at(p[0], p[2]).height;
            assert!((p[1] - water).abs() < 0.4, "frame {frame}: body {} water {water}", p[1]);
            heights.push(p[1]);
        }
        let (lo, hi) = heights.iter().fold((f32::MAX, f32::MIN), |(a, b), &h| (a.min(h), b.max(h)));
        assert!(hi - lo > 0.05, "it bobs: {lo}..{hi}");
    }

    // Slow motion: the sea keeps the scene's time (what the Ocean op
    // shows), so the body still rides the waves drawn at each frame.
    fn in_slow_motion_it_rides_the_shown_sea() {
        let ocean = sea(64, 60.0);
        let water = WaterRef::Ocean(Box::new(ocean.clone()));
        let mut setup = floating(500.0, [3.0, 0.0, 2.0], IDENTITY_QUAT, water, 96);
        setup.settings.time_scale = vec![0.5];
        let sim = run(setup);
        let waves = crate::ocean::Ocean::new(&ocean).unwrap();
        // Off by how much, on average, from the sea at `seconds(frame)`.
        let off = |seconds: &dyn Fn(i32) -> f32| {
            let total: f32 = (48..=96)
                .map(|frame| {
                    let p = pose(&sim, frame).position;
                    let tile = waves.tile_at(seconds(frame));
                    (p[1] - tile.water_at(p[0], p[2]).height).abs()
                })
                .sum();
            total / 49.0
        };
        let shown = off(&|frame| frame as f32 / 24.0);
        let slowed = off(&|frame| frame as f32 / 48.0);
        assert!(shown < 0.25, "it rides the shown sea: off by {shown} m");
        assert!(shown < slowed, "shown {shown} m, slowed sea {slowed} m");
    }

    fn the_same_run_twice_matches() {
        let make = || floating(500.0, [0.0, 0.3, 0.0], IDENTITY_QUAT, WaterRef::Ocean(Box::new(sea(32, 40.0))), 30);
        assert_eq!(pose(&run(make()), 30), pose(&run(make()), 30));
    }

    // A float reads the water surface another world gives (the frame
    // before's): here a test world's flat grid at 0.5 m.
    fn it_floats_on_another_worlds_surface() {
        let water = WaterRef::Surface { kind: SURFACE_KIND.into(), id: 3 };
        let mut setup = floating(500.0, [0.0, 0.7, 0.0], IDENTITY_QUAT, water, 120);
        setup.worlds.push(WorldDesc::new(SURFACE_KIND, 3, &0.5f32).unwrap());
        let sim = run(setup);
        let y = pose(&sim, 120).position[1];
        assert!((y - 0.5).abs() < 0.06, "centre at {y}");
    }
}

#[test]
fn bad_settings_are_refused() {
    let bad_sea = OceanDesc {
        resolution: 100,
        ..OceanDesc::default()
    };
    let setup = floating(
        500.0,
        [0.0; 3],
        IDENTITY_QUAT,
        WaterRef::Ocean(Box::new(bad_sea)),
        10,
    );
    assert!(Simulation::new(setup).is_err());
    let mut setup = floating(500.0, [0.0; 3], IDENTITY_QUAT, still_water(), 10);
    let few = FloatDesc {
        samples: 0,
        ..FloatDesc::default()
    };
    setup.worlds[0] = WorldDesc::new(FLOAT_KIND, 1, &few).unwrap();
    assert!(Simulation::new(setup).is_err());
}

/// Under water, the lift is the weight of the water the body displaces,
/// and the pushes one by one add up to it.
#[test]
fn lift_is_the_weight_of_the_displaced_water() {
    let setup = floating(500.0, [0.0; 3], IDENTITY_QUAT, still_water(), 10);
    let desc: FloatDesc = setup.worlds[0].read().unwrap();
    let mut field = FloatField::new(&desc, &[BodyId(BOX)], &setup.colliders, [0.0, -9.81, 0.0]);
    let at = |h: f32| {
        Some(WaterSpan::still(std::sync::Arc::new(FlatWater {
            height: h,
            velocity: [0.0; 3],
        })))
    };
    field.set_water(at(10.0), 1.0 / 24.0);
    let body = FloatBody {
        id: BodyId(BOX),
        origin: [0.0; 3],
        rotation: IDENTITY_QUAT,
        com: [0.0; 3],
        linear: [0.0; 3],
        angular: [0.0; 3],
        mass: 400.0,
    };
    let forces = field.forces(&[body], 0.5);
    let volume = 2.0 * 0.4 * 1.0;
    let lift = forces[0].1[1];
    assert!((lift - 1000.0 * volume * 9.81).abs() < 1.0, "lift {lift}");
    assert!(
        forces[0].2.iter().all(|t| t.abs() < 1e-2),
        "no turn when level"
    );
    let sum: f32 = field
        .sample_pushes(&[body], 0.5)
        .iter()
        .map(|p| p.force[1])
        .sum();
    assert!((sum - lift).abs() < 1e-2);
    // Out of the water: nothing.
    field.set_water(at(-10.0), 1.0 / 24.0);
    assert!(field.forces(&[body], 0.5).is_empty());
}

/// A test world that gives a flat water surface grid at the height its
/// description holds (registered for tests in solver_registry.rs).
pub(crate) const SURFACE_KIND: &str = "test_water_surface";

struct SurfaceWorld {
    id: u64,
    height: f32,
}

pub(crate) fn make_surface(
    desc: &WorldDesc,
    _: &SimSetup,
    _: &mut crate::shape_cache::ShapeCache,
) -> Result<Box<dyn SolverWorld>> {
    Ok(Box::new(SurfaceWorld {
        id: desc.id,
        height: desc.read()?,
    }))
}

impl SurfaceWorld {
    fn frame(&self) -> WorldFrame {
        let mut values = crate::values::Values::default();
        *values.channel_mut(WATER_HEIGHT, 100) = vec![self.height; 100];
        let grid = Grid {
            origin: [-5.0, 0.0, -5.0],
            cell: 1.0,
            dims: [10, 1, 10],
            values,
        };
        WorldFrame {
            grids: vec![grid],
            ..WorldFrame::of(self)
        }
    }
}

impl SolverWorld for SurfaceWorld {
    fn kind(&self) -> &'static str {
        SURFACE_KIND
    }
    fn id(&self) -> u64 {
        self.id
    }
    fn start(&mut self, _: &Coupling) -> Result<WorldFrame> {
        Ok(self.frame())
    }
    fn step(&mut self, _: &Coupling, _: &crate::abort::Abort) -> Result<WorldStep> {
        Ok(WorldStep {
            frame: self.frame(),
            pushes: Vec::new(),
        })
    }
    fn resume(&mut self, _: &WorldFrame) -> Result<()> {
        Ok(())
    }
}
