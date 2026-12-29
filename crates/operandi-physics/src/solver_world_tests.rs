//! The common solver interface (solver_world.rs, solver_registry.rs),
//! proven with two kinds that exist only in tests: points that fall onto
//! the floor and may lift the bodies ("test_rain"), and a kind that steps
//! last and reads them as a water surface ("test_gauge"). A setup without
//! worlds keeps its hash and its frames, a world steps after the bodies
//! frame by frame, one that steps last reads this frame of the others, a
//! push moves the bodies, a run that stopped and a file carry on to the
//! same frames, and a setup the registry can't make is refused.

use std::ops::RangeInclusive;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

use crate::abort::Abort;
use crate::error::Result;
use crate::mpm_world::Pushed;
use crate::opsim_tests::scratch;
use crate::setup::SimSetup;
use crate::shape_cache::ShapeCache;
use crate::solver_world::*;
use crate::test_scenes::*;
use crate::values::Values;
use crate::*;

pub(crate) const TEST_KIND: &str = "test_rain";
pub(crate) const READER_KIND: &str = "test_gauge";

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Rain {
    count: u32,
    height: f32,
    /// How much speed each step gives every dynamic body, upwards.
    #[serde(default)]
    lift: f32,
    /// How hard it holds every dynamic body up in each substep, m/s².
    #[serde(default)]
    float: f32,
}

/// Holds every body up by `0` m/s² (`Rain::float`).
struct Float(f32);

impl crate::hooks::StepHook for Float {
    fn key(&self) -> u64 {
        u64::from(self.0.to_bits())
    }
    fn pushes(&self, step: &crate::hooks::HookStep<'_>) -> Vec<crate::hooks::HookPush> {
        (step.bodies.iter())
            .map(|b| crate::hooks::HookPush {
                body: b.id,
                linear: [0.0, self.0 * step.h, 0.0],
                angular: [0.0; 3],
                torque: [0.0; 3],
            })
            .collect()
    }
}

struct RainWorld {
    id: u64,
    desc: Rain,
    gravity: f32,
    points: Points,
    /// Steps since the start: in the frame's `state` and the snapshot.
    steps: u64,
}

pub(crate) fn make(
    desc: &WorldDesc,
    setup: &SimSetup,
    _: &mut ShapeCache,
) -> Result<Box<dyn SolverWorld>> {
    Ok(Box::new(RainWorld {
        id: desc.id,
        desc: desc.read()?,
        gravity: setup.settings.gravity[1],
        points: Points::default(),
        steps: 0,
    }))
}

impl RainWorld {
    fn frame(&self) -> WorldFrame {
        WorldFrame {
            points: Some(self.points.clone()),
            state: self.steps.to_le_bytes().to_vec(),
            ..WorldFrame::of(self)
        }
    }
}

impl SolverWorld for RainWorld {
    fn kind(&self) -> &'static str {
        TEST_KIND
    }
    fn id(&self) -> u64 {
        self.id
    }
    fn pushes_bodies(&self) -> bool {
        self.desc.lift != 0.0
    }
    fn body_hook(&mut self, _: i32, _: f32) -> Option<std::sync::Arc<dyn crate::hooks::StepHook>> {
        (self.desc.float != 0.0).then(|| std::sync::Arc::new(Float(self.desc.float)) as _)
    }
    fn start(&mut self, _: &Coupling) -> Result<WorldFrame> {
        let n = self.desc.count as usize;
        self.points = Points {
            ids: (0..n as u64).collect(),
            positions: (0..n).map(|i| [i as f32, self.desc.height, 0.0]).collect(),
            velocities: vec![[0.0; 3]; n],
            values: Values::default(),
        };
        self.steps = 0;
        Ok(self.frame())
    }
    fn step(&mut self, at: &Coupling, abort: &Abort) -> Result<WorldStep> {
        for (p, v) in self
            .points
            .positions
            .iter_mut()
            .zip(&mut self.points.velocities)
        {
            if abort.asked() {
                break;
            }
            fall(p, v, self.gravity, at.seconds);
        }
        self.steps += 1;
        let pushes = (at.movers.iter())
            .map(|m| Pushed {
                body: m.members[0],
                shift: Default::default(),
                turn: Default::default(),
                linear: rapier3d::math::Vector::new(0.0, self.desc.lift, 0.0),
                angular: Default::default(),
            })
            .collect();
        Ok(WorldStep {
            frame: self.frame(),
            pushes,
        })
    }
    fn resume(&mut self, from: &WorldFrame) -> Result<()> {
        self.points = from.points.clone().unwrap_or_default();
        Ok(())
    }
    fn snapshot(&self) -> Result<Vec<u8>> {
        Ok(self.steps.to_le_bytes().to_vec())
    }
    fn restore(&mut self, snapshot: &[u8]) -> Result<()> {
        self.steps = u64::from_le_bytes(snapshot.try_into().map_err(|_| {
            crate::error::PhysicsError::Solver("a rain snapshot of the wrong size".into())
        })?);
        Ok(())
    }
}

/// One step of a point: gravity, then the floor at 0.
fn fall(p: &mut [f32; 3], v: &mut [f32; 3], gravity: f32, seconds: f32) {
    v[1] += gravity * seconds;
    p[1] += v[1] * seconds;
    if p[1] < 0.0 {
        p[1] = 0.0;
        v[1] = 0.0;
    }
}

struct Gauge {
    id: u64,
}

pub(crate) fn make_reader(
    desc: &WorldDesc,
    _: &SimSetup,
    _: &mut ShapeCache,
) -> Result<Box<dyn SolverWorld>> {
    Ok(Box::new(Gauge { id: desc.id }))
}

impl Gauge {
    /// The rain's mean height in `now`, as a one-cell water surface.
    fn read(&self, now: &FrameState) -> WorldFrame {
        let rain = (now.worlds.iter()).find(|w| w.kind == TEST_KIND);
        let heights: Vec<f32> = (rain.and_then(|r| r.points.as_ref()))
            .map_or_else(Vec::new, |p| p.positions.iter().map(|p| p[1]).collect());
        let mean = heights.iter().sum::<f32>() / heights.len().max(1) as f32;
        let mut values = Values::default();
        values.channels.push(crate::values::Channel {
            name: WATER_HEIGHT.into(),
            data: vec![mean],
        });
        values.channels.push(crate::values::Channel {
            name: "frame".into(),
            data: vec![now.frame as f32],
        });
        WorldFrame {
            grids: vec![Grid {
                origin: [-100.0, 0.0, -100.0],
                cell: 200.0,
                dims: [1, 1, 1],
                values,
            }],
            ..WorldFrame::of(self)
        }
    }
}

impl SolverWorld for Gauge {
    fn kind(&self) -> &'static str {
        READER_KIND
    }
    fn id(&self) -> u64 {
        self.id
    }
    fn can_give_up(&self) -> bool {
        false
    }
    fn start(&mut self, at: &Coupling) -> Result<WorldFrame> {
        Ok(self.read(at.now))
    }
    fn step(&mut self, at: &Coupling, _: &Abort) -> Result<WorldStep> {
        Ok(WorldStep {
            frame: self.read(at.now),
            pushes: Vec::new(),
        })
    }
    fn resume(&mut self, _: &WorldFrame) -> Result<()> {
        Ok(())
    }
}

const END: i32 = 24;

fn rain(count: u32, lift: f32) -> WorldDesc {
    rain_with(Rain {
        count,
        height: 2.0,
        lift,
        float: 0.0,
    })
}

fn rain_with(desc: Rain) -> WorldDesc {
    WorldDesc::new(TEST_KIND, 3, &desc).unwrap()
}

fn gauge() -> WorldDesc {
    WorldDesc::new(READER_KIND, 1, &()).unwrap()
}

/// Falling cubes with `worlds`, the gauge listed first: the registry
/// still steps it last.
fn scene(worlds: Vec<WorldDesc>) -> SimSetup {
    let mut setup = falling_cubes(2, END);
    setup.worlds = worlds;
    setup
}

fn go(sim: &mut Simulation, to: i32) {
    sim.advance_to(to, &AtomicBool::new(false), |_| {}).unwrap();
}

fn run(setup: SimSetup, to: i32) -> Simulation {
    let mut sim = Simulation::new(setup).unwrap();
    go(&mut sim, to);
    sim
}

fn worlds(sim: &Simulation, frame: i32) -> Vec<WorldFrame> {
    sim.frame(frame).unwrap().state.worlds.clone()
}

/// Every frame's worlds and bodies, for bit-for-bit comparisons.
fn bytes(sim: &Simulation, frames: RangeInclusive<i32>) -> Vec<Vec<u8>> {
    frames
        .map(|f| {
            let state = &sim.frame(f).unwrap().state;
            postcard::to_stdvec(&(&state.worlds, &state.bodies)).unwrap()
        })
        .collect()
}

#[test]
fn a_setup_without_worlds_keeps_its_hash_and_its_frames() {
    let setup = falling_cubes(2, END);
    let json = serde_json::to_string(&setup).unwrap();
    assert!(!json.contains("worlds"), "{json}");
    let sim = run(setup, 4);
    let state = &sim.frame(4).unwrap().state;
    assert!(state.worlds.is_empty());
    assert!(!serde_json::to_string(state).unwrap().contains("worlds"));
    // An old setup's JSON reads as one without worlds.
    let read: SimSetup = serde_json::from_str(&json).unwrap();
    assert_eq!(read.setup_hash(), falling_cubes(2, END).setup_hash());
}

#[test]
fn a_world_steps_after_the_bodies_frame_by_frame() {
    let sim = run(scene(vec![rain(3, 0.0)]), END);
    let start = &worlds(&sim, 1)[0];
    assert_eq!((start.kind.as_str(), start.id), (TEST_KIND, 3));
    let points = start.points.clone().unwrap();
    assert_eq!(points.positions[2], [2.0, 2.0, 0.0]);
    let seconds = settings(END).frame_rate.frame_seconds() as f32;
    let (mut p, mut v) = (points.positions, points.velocities);
    for frame in 2..=END {
        for (p, v) in p.iter_mut().zip(&mut v) {
            fall(p, v, EARTH_GRAVITY[1], seconds);
        }
        let now = worlds(&sim, frame)[0].points.clone().unwrap();
        assert_eq!(now.positions, p, "frame {frame}");
        assert_eq!(
            worlds(&sim, frame)[0].state,
            (frame as u64 - 1).to_le_bytes()
        );
    }
    assert_eq!(p[0][1], 0.0, "on the floor by the end");
}

#[test]
fn a_world_that_steps_last_reads_this_frame_of_the_others() {
    let sim = run(scene(vec![gauge(), rain(4, 0.0)]), 10);
    for frame in 1..=10 {
        let all = worlds(&sim, frame);
        assert_eq!(all[0].kind, TEST_KIND, "the rain steps first");
        let rain = all[0].points.as_ref().unwrap();
        let mean = rain.positions.iter().map(|p| p[1]).sum::<f32>() / 4.0;
        let state = &sim.frame(frame).unwrap().state;
        let (world, surface) = water_surfaces(state).next().unwrap();
        assert_eq!(world.kind, READER_KIND);
        assert_eq!(surface.sample_xz(WATER_HEIGHT, 0.0, 0.0), Some(mean));
        assert_eq!(surface.values.get("frame"), Some(&[frame as f32][..]));
    }
}

both_solvers! {
    fn a_world_pushes_the_bodies_and_the_rest_meet_them_there() {
        let height = |sim: &Simulation| sim.frame(6).unwrap().state.bodies[1].pose.position[1];
        let still = run(scene(vec![rain(1, 0.0)]), 6);
        let lifted = run(scene(vec![rain(1, 0.5)]), 6);
        assert!(
            height(&lifted) > height(&still) + 0.1,
            "{} {}",
            height(&lifted),
            height(&still)
        );
    }
}

#[test]
fn a_run_that_stopped_and_a_file_carry_on_to_the_same_frames() {
    let setup = || scene(vec![gauge(), rain(5, 0.0)]);
    let straight = run(setup(), END);
    let stop = 14;
    let cancel = AtomicBool::new(false);
    let mut stopped = Simulation::new(setup()).unwrap();
    stopped
        .advance_to(END, &cancel, |p| {
            if p.done as i32 == stop - 1 {
                cancel.store(true, Ordering::Relaxed);
            }
        })
        .unwrap();
    assert_eq!(stopped.frame_status(stop + 1), FrameStatus::Missing);
    let dir = scratch("solver-world-resume");
    let path = dir.join("worlds.opsim");
    stopped.save(&path, 1).unwrap();
    let mut loaded = Simulation::load(&path, 1, setup()).unwrap();
    assert_eq!(bytes(&loaded, 1..=stop), bytes(&straight, 1..=stop));
    go(&mut loaded, END);
    assert_eq!(bytes(&loaded, 1..=END), bytes(&straight, 1..=END));
    go(&mut stopped, END);
    assert_eq!(bytes(&stopped, 1..=END), bytes(&straight, 1..=END));
    // A file of a run that ended between checkpoints: the step counter
    // comes back from the checkpoint's snapshot, the points from the
    // cached frame.
    let first = run(setup(), stop);
    first.save(&path, 1).unwrap();
    let mut loaded = Simulation::load(&path, 1, setup()).unwrap();
    go(&mut loaded, END);
    assert_eq!(bytes(&loaded, 1..=END), bytes(&straight, 1..=END));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_change_to_a_world_makes_every_frame_stale() {
    let mut sim = run(scene(vec![rain(2, 0.0)]), 8);
    sim.update_setup(scene(vec![rain(3, 0.0)]), 1).unwrap();
    assert_eq!(sim.frame_status(5), FrameStatus::Stale);
    go(&mut sim, 8);
    assert_eq!(
        bytes(&sim, 1..=8),
        bytes(&run(scene(vec![rain(3, 0.0)]), 8), 1..=8)
    );
}

#[test]
fn a_setup_the_registry_cant_make_is_refused() {
    let unknown = WorldDesc::new("no_such_kind", 1, &()).unwrap();
    let e = Simulation::new(scene(vec![unknown])).err().unwrap();
    assert!(e.to_string().contains("no_such_kind"), "{e}");
    let e = Simulation::new(scene(vec![rain(1, 0.0), rain(2, 0.0)]))
        .err()
        .unwrap();
    assert!(e.to_string().contains("twice"), "{e}");
    let mut bad = rain(1, 0.0);
    bad.desc = serde_json::json!({ "count": "many" });
    assert!(Simulation::new(scene(vec![bad])).is_err());
}

#[test]
fn a_flat_grid_samples_between_its_cell_centres() {
    let mut values = Values::default();
    values.channels.push(crate::values::Channel {
        name: WATER_HEIGHT.into(),
        data: vec![0.0, 1.0, 2.0, 3.0],
    });
    let grid = Grid {
        origin: [0.0; 3],
        cell: 1.0,
        dims: [2, 1, 2],
        values,
    };
    assert!(grid.is_water_surface());
    assert_eq!(grid.sample_xz(WATER_HEIGHT, 0.5, 0.5), Some(0.0));
    assert_eq!(grid.sample_xz(WATER_HEIGHT, 1.0, 1.0), Some(1.5));
    assert_eq!(grid.sample_xz(WATER_HEIGHT, 1.5, 1.5), Some(3.0));
    assert_eq!(grid.sample_xz(WATER_HEIGHT, 2.5, 0.5), None);
    assert_eq!(grid.sample_xz("other", 0.5, 0.5), None);
}

#[test]
fn a_checkpoint_of_other_worlds_is_refused() {
    let mut bytes = b"solver".to_vec();
    append_snapshots(&mut bytes, &[vec![1, 2], vec![]]).unwrap();
    let (rest, worlds) = split_snapshots(&bytes, 2).unwrap();
    assert_eq!((rest, worlds), (&b"solver"[..], vec![vec![1, 2], vec![]]));
    assert!(split_snapshots(&bytes, 1).is_err());
    assert!(split_snapshots(b"solver only", 1).is_err());
}

both_solvers! {
    fn a_world_holds_the_bodies_up_in_every_substep() {
        let height = |sim: &Simulation| {
            sim.frame(6)
                .unwrap()
                .state
                .bodies
                .last()
                .unwrap()
                .pose
                .position[1]
        };
        let still = run(scene(vec![rain(1, 0.0)]), 6);
        let float = |g: f32| {
            rain_with(Rain {
                count: 1,
                height: 2.0,
                lift: 0.0,
                float: g,
            })
        };
        // Gravity cancelled: the cube stays where it started.
        let held = run(scene(vec![float(9.81)]), 6);
        let start = held
            .frame(1)
            .unwrap()
            .state
            .bodies
            .last()
            .unwrap()
            .pose
            .position[1];
        assert!(
            (height(&held) - start).abs() < 1e-2,
            "{} {start}",
            height(&held)
        );
        assert!(height(&still) < start - 0.1);
        // With the user's hook too: both push.
        let mut both = Simulation::new(scene(vec![float(4.9)])).unwrap();
        both.set_hook(Some(std::sync::Arc::new(Float(4.91))));
        go(&mut both, 6);
        assert!(
            (height(&both) - start).abs() < 1e-2,
            "{} {start}",
            height(&both)
        );
    }
}

#[test]
fn a_frame_given_up_part_way_is_made_again_the_same() {
    let setup = || scene(vec![gauge(), rain(5, 0.0)]);
    let straight = run(setup(), 12);
    let mut sim = run(setup(), 8);
    let (yes, no) = (AtomicBool::new(true), AtomicBool::new(false));
    let step = sim.begin_frame(12).unwrap().unwrap();
    assert_eq!(step.frame(), 9);
    let given_up = step.run(&no, &yes);
    assert!(given_up.gave_up());
    assert_eq!(sim.end_frame(given_up).unwrap(), FrameEnd::GaveUp);
    assert_eq!(sim.frame_status(9), FrameStatus::Missing);
    go(&mut sim, 12);
    assert_eq!(bytes(&sim, 1..=12), bytes(&straight, 1..=12));
}

/// Turns every body about Y with an angular impulse of `0` N·m a second.
struct Spin(f32);

impl crate::hooks::StepHook for Spin {
    fn key(&self) -> u64 {
        u64::from(self.0.to_bits())
    }
    fn pushes(&self, step: &crate::hooks::HookStep<'_>) -> Vec<crate::hooks::HookPush> {
        (step.bodies.iter())
            .map(|b| crate::hooks::HookPush {
                body: b.id,
                linear: [0.0; 3],
                angular: [0.0; 3],
                torque: [0.0, self.0 * step.h, 0.0],
            })
            .collect()
    }
}

both_solvers! {
    fn a_hooks_torque_turns_a_body_with_its_own_inertia() {
        let spin = |torque: f32| {
            let mut sim = Simulation::new(falling_cubes(1, 4)).unwrap();
            sim.set_hook(Some(std::sync::Arc::new(Spin(torque))));
            go(&mut sim, 4);
            sim.frame(4).unwrap().state.bodies.last().unwrap().velocity.angular[1]
        };
        assert_eq!(spin(0.0), 0.0);
        // A 1 m cube of the setup's mass turns at T t / I about Y.
        let (once, twice) = (spin(1.0), spin(2.0));
        assert!(once > 0.0, "{once}");
        assert!((twice - 2.0 * once).abs() < 1e-3 * twice, "{once} {twice}");
    }
}
