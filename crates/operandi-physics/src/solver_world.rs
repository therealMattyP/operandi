//! The common interface every new kind of solver plugs into
//! (`SolverWorld`), and the fixed form a frame of one is kept in
//! (`WorldFrame`).
//!
//! The built-in worlds (particles, cloth, material points, smoke, liquid,
//! whitewater) each have a field in the setup, the frame state, the
//! cache's lists and the `.opsim` file, and a step of their own in the
//! stepper. A world on this interface has none of that: the setup lists it
//! in [`SimSetup::worlds`](crate::setup::SimSetup) by its kind, the
//! registry (`solver_registry.rs`) makes it, the stepper steps it after
//! the built-in worlds, and what it gives back each frame
//! ([`WorldFrame`]) is cached, saved and read back with every other
//! world's in one list ([`FrameState::worlds`]).
//!
//! A world meets the rest of the simulation only through the general
//! ways every solver shares: the frame's bodies and lists
//! ([`Coupling::now`], [`Coupling::before`]), its own forces (it makes
//! its `ForceField` from the setup), the rules and their fields, and the
//! movers and pushes for bodies. It never reaches into another world.
//! That keeps its frame a plain value, the same one a solver in another
//! process could hand over later (a kit, `physics.solver@1`).

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::abort::Abort;
use crate::error::{PhysicsError, Result};
use crate::hooks::{HookPush, HookStep, StepHook};
use crate::mpm_world::{Mover, Pushed};
use crate::results::FrameState;
use crate::rule_fields::Fields;
use crate::rules::Rules;
use crate::setup::{Pose, Vec3};
use crate::solver::ComputePath;
use crate::values::Values;

/// One world of a registered kind in a setup: its kind's name (the
/// registry's), an id of its own among the worlds of that kind, and its
/// kind's own description, whatever that kind reads from it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorldDesc {
    pub kind: String,
    pub id: u64,
    /// The kind's description, in the kind's own serde form. JSON keeps it
    /// in the setup hash like every other field.
    #[serde(default)]
    pub desc: serde_json::Value,
}

impl WorldDesc {
    /// A world of `kind` with `desc`, serialised.
    pub fn new<T: Serialize>(kind: &str, id: u64, desc: &T) -> Result<WorldDesc> {
        let desc = serde_json::to_value(desc).map_err(|e| invalid(kind, id, e))?;
        Ok(WorldDesc {
            kind: kind.to_owned(),
            id,
            desc,
        })
    }

    /// Its description as the kind's type.
    pub fn read<T: serde::de::DeserializeOwned>(&self) -> Result<T> {
        T::deserialize(&self.desc).map_err(|e| invalid(&self.kind, self.id, e))
    }
}

fn invalid(kind: &str, id: u64, e: impl std::fmt::Display) -> PhysicsError {
    PhysicsError::InvalidSetup(format!("the {kind} world {id}: {e}"))
}

/// What a world reads of the frame it steps into.
pub struct Coupling<'a> {
    /// The frame it steps into (or, at the start, the start frame).
    pub frame: i32,
    /// How long the step into `frame` is, slow motion included
    /// (clock.rs); `0.0` at the start.
    pub seconds: f32,
    /// The frame before, when it is cached: its bodies, contacts' bodies
    /// and broken constraints only (`stepper::bodies_of`). `None` at the
    /// start and when the step goes on from a checkpoint.
    pub before: Option<&'a FrameState>,
    /// This frame as far as it is stepped: the bodies, every built-in
    /// world, and the registered worlds stepped before this one.
    pub now: &'a FrameState,
    /// The fields rules read (smoke, the bodies' shapes, the air past the
    /// matter in the smoke), as `now` has them.
    pub fields: &'a Fields<'a>,
    /// The setup's rules.
    pub rules: &'a Rules,
    /// The dynamic bodies as one moving piece each, when the world
    /// [pushes bodies](SolverWorld::pushes_bodies); else empty.
    pub movers: &'a [Mover],
}

/// What a world's step into a frame gives back.
#[derive(Clone, Debug, Default)]
pub struct WorldStep {
    pub frame: WorldFrame,
    /// What it did to the movers it was given, on top of where the solver
    /// left them (a shift, a turn and a change of velocity, as
    /// `mpm_couple.rs` gives them): the solver takes them on and the
    /// worlds after it meet the bodies where they end up.
    pub pushes: Vec<Pushed>,
}

/// A kind of solver the stepper steps after its own worlds. One value per
/// world in the setup; it keeps its state between frames itself.
pub trait SolverWorld: Send {
    /// The registry's name of its kind.
    fn kind(&self) -> &'static str;

    /// Its id among the worlds of its kind.
    fn id(&self) -> u64;

    /// Whether it pushes dynamic bodies, and so needs the movers.
    fn pushes_bodies(&self) -> bool {
        false
    }

    /// What pushes the dynamic bodies in every substep of the rigid
    /// solver's step into `frame`, `seconds` long, before anything else
    /// steps: buoyancy and drag of a water surface, say. Asked once a
    /// frame, before the bodies step; it reads the world as the frame
    /// before left it. `None` (the default) pushes nothing. Like every
    /// step hook (hooks.rs) it must give the same pushes for the same
    /// substep and bodies; its `key` isn't read (the world's description
    /// in the setup names it).
    fn body_hook(&mut self, _frame: i32, _seconds: f32) -> Option<Arc<dyn StepHook>> {
        None
    }

    /// Puts it at its untouched start and returns that frame.
    fn start(&mut self, at: &Coupling) -> Result<WorldFrame>;

    /// Steps it into `at.frame`. When `abort` asks (look at
    /// [`Abort::asked`] between two steps of a long loop) it may stop
    /// part-way and return anything: the frame is thrown away and the
    /// world is restored or resumed before it steps again.
    fn step(&mut self, at: &Coupling, abort: &Abort) -> Result<WorldStep>;

    /// Goes on from a cached frame of its own, made by a world of the same
    /// kind and id (maybe by an older build: check what it holds). Its
    /// whole state must be in that frame, or in its `snapshot`.
    fn resume(&mut self, from: &WorldFrame) -> Result<()>;

    /// What a checkpoint needs of its state beyond what its frame holds;
    /// nothing by default.
    fn snapshot(&self) -> Result<Vec<u8>> {
        Ok(Vec::new())
    }

    /// Goes back to a `snapshot`. Called before `resume` with the cached
    /// frame of the same frame.
    fn restore(&mut self, _snapshot: &[u8]) -> Result<()> {
        Ok(())
    }

    /// Which path makes its frames, when it isn't the CPU.
    fn compute_path(&self) -> Option<ComputePath> {
        None
    }

    /// Whether a frame's step can be given up part-way in it: a loop of
    /// its looks at `abort`.
    fn can_give_up(&self) -> bool {
        true
    }
}

/// One world's frame: what the window draws, what core reads back, what
/// other worlds read, and what the world goes on from. Plain data in one
/// fixed form for every kind. Kept with postcard (cache, spill file,
/// `.opsim`), which needs every field written, so none is skipped.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WorldFrame {
    pub kind: String,
    pub id: u64,
    /// The version of the kind's own layout of what follows, so a newer
    /// build can still read an older file's frames.
    #[serde(default)]
    pub format: u32,
    /// Points (strands, crowds, a mesh's points): ids, where and how fast,
    /// and values per point.
    #[serde(default)]
    pub points: Option<Points>,
    /// Transforms of things it moves, by an id of the kind's.
    #[serde(default)]
    pub poses: Vec<(u64, Pose)>,
    /// Regular grids of values (a water surface, a density).
    #[serde(default)]
    pub grids: Vec<Grid>,
    /// Triangle meshes (a surface it makes).
    #[serde(default)]
    pub meshes: Vec<Mesh>,
    /// The rest of its state, in the kind's own form, for `resume`.
    #[serde(default)]
    pub state: Vec<u8>,
}

impl WorldFrame {
    /// An empty frame of `world`.
    pub fn of(world: &dyn SolverWorld) -> WorldFrame {
        WorldFrame {
            kind: world.kind().to_owned(),
            id: world.id(),
            ..WorldFrame::default()
        }
    }

    /// About how much memory it takes, for the cache.
    pub fn bytes(&self) -> usize {
        let points = self.points.as_ref().map_or(0, |p| {
            p.ids.len() * 8
                + (p.positions.len() + p.velocities.len()) * 12
                + values_bytes(&p.values)
        });
        let grids: usize = self.grids.iter().map(|g| values_bytes(&g.values)).sum();
        let meshes: usize = (self.meshes.iter())
            .map(|m| m.positions.len() * 12 + m.triangles.len() * 12 + values_bytes(&m.values))
            .sum();
        points + self.poses.len() * 36 + grids + meshes + self.state.len()
    }
}

fn values_bytes(values: &Values) -> usize {
    values.channels.iter().map(|c| c.data.len() * 4).sum()
}

/// Points of a world, all lists as long as `ids` (`velocities` may be
/// empty).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Points {
    /// Ids of the kind's own; for points of a mesh, the mesh's point
    /// indices, so core can read their values as a weight map.
    pub ids: Vec<u64>,
    pub positions: Vec<Vec3>,
    #[serde(default)]
    pub velocities: Vec<Vec3>,
    #[serde(default)]
    pub values: Values,
}

/// A regular grid of cells, `dims[0]` fastest, each channel of `values`
/// holding one value per cell at its centre.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Grid {
    /// The corner of the first cell, world space.
    pub origin: Vec3,
    /// Each cell's edge.
    pub cell: f32,
    pub dims: [u32; 3],
    pub values: Values,
}

/// Names that make a grid a water surface (`dims[1] == 1`, Y up): the
/// height of the surface and the depth of water there, per cell. A world
/// that gives one is read by everything that reads water surfaces.
pub const WATER_HEIGHT: &str = "water_height";
pub const WATER_DEPTH: &str = "water_depth";

impl Grid {
    /// The cell count.
    pub fn len(&self) -> usize {
        self.dims.iter().map(|&d| d as usize).product()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Whether every channel holds one value per cell.
    pub fn is_consistent(&self) -> bool {
        let len = self.len();
        self.values.channels.iter().all(|c| c.data.len() == len)
    }

    /// Whether it is a water surface (`WATER_HEIGHT`).
    pub fn is_water_surface(&self) -> bool {
        self.dims[1] == 1 && self.values.get(WATER_HEIGHT).is_some() && self.is_consistent()
    }

    /// The channel `name` at world `(x, z)` of a flat grid, between the
    /// four nearest cell centres; `None` outside it or without the
    /// channel.
    pub fn sample_xz(&self, name: &str, x: f32, z: f32) -> Option<f32> {
        let data = self.values.get(name)?;
        let [nx, _, nz] = self.dims.map(|d| d as usize);
        if nx == 0 || nz == 0 || self.cell <= 0.0 || data.len() < nx * nz {
            return None;
        }
        let fx = (x - self.origin[0]) / self.cell - 0.5;
        let fz = (z - self.origin[2]) / self.cell - 0.5;
        if !(fx > -0.5 && fz > -0.5 && fx < nx as f32 - 0.5 && fz < nz as f32 - 0.5) {
            return None;
        }
        let fx = fx.clamp(0.0, (nx - 1) as f32);
        let fz = fz.clamp(0.0, (nz - 1) as f32);
        let (i, k) = (fx as usize, fz as usize);
        let (i1, k1) = ((i + 1).min(nx - 1), (k + 1).min(nz - 1));
        let (tx, tz) = (fx - i as f32, fz - k as f32);
        let at = |i: usize, k: usize| data[k * nx + i];
        let a = at(i, k) + (at(i1, k) - at(i, k)) * tx;
        let b = at(i, k1) + (at(i1, k1) - at(i, k1)) * tx;
        Some(a + (b - a) * tz)
    }
}

/// A triangle mesh of a world.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Mesh {
    pub positions: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
    /// Per point.
    #[serde(default)]
    pub values: Values,
}

/// Every water surface the registered worlds of `state` give, with the
/// world each belongs to.
pub fn water_surfaces(state: &FrameState) -> impl Iterator<Item = (&WorldFrame, &Grid)> {
    (state.worlds.iter())
        .flat_map(|w| w.grids.iter().map(move |g| (w, g)))
        .filter(|(_, g)| g.is_water_surface())
}

/// Ends a checkpoint's snapshot with the registered worlds' own.
const SNAPSHOT_MAGIC: [u8; 8] = *b"OPWORLD1";

/// Puts the worlds' `snapshots` (one per world, in step order) after a
/// checkpoint's `bytes`.
pub(crate) fn append_snapshots(bytes: &mut Vec<u8>, snapshots: &[Vec<u8>]) -> Result<()> {
    let state =
        postcard::to_stdvec(snapshots).map_err(|e| PhysicsError::Format(format!("worlds: {e}")))?;
    bytes.extend_from_slice(&state);
    bytes.extend_from_slice(&(state.len() as u64).to_le_bytes());
    bytes.extend_from_slice(&SNAPSHOT_MAGIC);
    Ok(())
}

/// Splits a checkpoint made with [`append_snapshots`] into what comes
/// before and the `count` worlds' snapshots. One made for other worlds
/// (or none) is refused: the run goes on from an earlier checkpoint.
pub(crate) fn split_snapshots(bytes: &[u8], count: usize) -> Result<(&[u8], Vec<Vec<u8>>)> {
    let broken = || PhysicsError::Format("a checkpoint has no state of its worlds".into());
    let tail = bytes.len().checked_sub(16).ok_or_else(broken)?;
    if bytes[tail + 8..] != SNAPSHOT_MAGIC {
        return Err(broken());
    }
    let mut len = [0u8; 8];
    len.copy_from_slice(&bytes[tail..tail + 8]);
    let len = usize::try_from(u64::from_le_bytes(len)).map_err(|_| broken())?;
    let start = tail.checked_sub(len).ok_or_else(broken)?;
    let snapshots: Vec<Vec<u8>> = postcard::from_bytes(&bytes[start..tail])
        .map_err(|e| PhysicsError::Format(format!("worlds: {e}")))?;
    if snapshots.len() != count {
        return Err(broken());
    }
    Ok((&bytes[..start], snapshots))
}

/// The user's step hook and the registered worlds' together, as the one
/// hook the rigid solver takes: every push of each, added up.
pub(crate) struct Hooks(pub Vec<Arc<dyn StepHook>>);

impl StepHook for Hooks {
    fn key(&self) -> u64 {
        (self.0.iter()).fold(0xcbf2_9ce4_8422_2325, |k, h| {
            (k ^ h.key()).wrapping_mul(0x0100_0000_01b3)
        })
    }

    fn pushes(&self, step: &HookStep<'_>) -> Vec<HookPush> {
        self.0.iter().flat_map(|h| h.pushes(step)).collect()
    }
}
