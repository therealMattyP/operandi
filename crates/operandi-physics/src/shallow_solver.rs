//! Shallow water (`shallow.rs`) on the common solver interface
//! (`solver_world.rs`): one world per domain, kind [`KIND`], its settings a
//! [`ShallowDesc`].
//!
//! Its frame's first mesh is the water surface to show (`shallow_mesh.rs`),
//! with the weight maps [`DEPTH`], [`SPEED`] and [`FOAM`] per point.
//! Its frame holds one flat grid (dims `[nx, 1, nz]`, Y up) that every
//! reader of water surfaces sees (`water_height`, `water_depth`), with the
//! foam and the velocity at the cell centres beside them; the face
//! velocities ride in `state`. That is its whole state, so a resume needs
//! nothing else.

use serde::{Deserialize, Serialize};

use crate::abort::Abort;
use crate::error::{PhysicsError, Result};
use crate::setup::SimSetup;
use crate::shallow::{ShallowDesc, ShallowFrame, ShallowId};
use crate::shallow_item::ShallowSettings;
use crate::shallow_world::ShallowWorld;
use crate::shape_cache::ShapeCache;
use crate::solver_world::{
    Coupling, Grid, ItemDesc, Mesh, SolverWorld, WATER_DEPTH, WATER_HEIGHT, WorldDesc, WorldFrame,
    WorldStep,
};
use crate::values::{Channel, Values};

/// The registry's name of the kind. Never changes once a file holds it.
pub const KIND: &str = "shallow_water";
/// The layout of its frames (`WorldFrame::format`).
const FORMAT: u32 = 1;
/// The grid's channels besides the water surface's.
pub const FOAM: &str = "foam";
pub const VELOCITY_X: &str = "velocity_x";
pub const VELOCITY_Z: &str = "velocity_z";
/// How far bodies push the surface up per cell, metres (part of
/// `water_height`): above 0 where a body sits in the water.
pub const LIFT: &str = "lift";
/// The surface mesh's weight maps besides foam.
pub const DEPTH: &str = "depth";
pub const SPEED: &str = "speed";

/// The face velocities, in the frame's `state` (postcard: nothing skipped).
#[derive(Serialize, Deserialize)]
struct Faces {
    u: Vec<f32>,
    w: Vec<f32>,
}

/// A shallow water domain as a registered world.
pub(crate) struct ShallowSolver {
    id: u64,
    world: ShallowWorld,
    /// The water where it is now; `None` before `start` or `resume`.
    water: Option<ShallowFrame>,
}

/// Makes the world for `desc` (registry: `solver_registry.rs`). The
/// domain's id is the world's.
pub(crate) fn make(
    desc: &WorldDesc,
    setup: &SimSetup,
    shapes: &mut ShapeCache,
) -> Result<Box<dyn SolverWorld>> {
    // From a scene item (core's World item), or given whole.
    let mut d: ShallowDesc = if desc.desc.get("item").is_some() {
        let item: ItemDesc<ShallowSettings> = desc.read()?;
        crate::shallow_item::desc_of(desc.id, &item, setup)
    } else {
        desc.read()?
    };
    d.id = ShallowId(desc.id);
    if let Some(why) = d.problem() {
        return Err(PhysicsError::InvalidSetup(format!(
            "shallow water {}: {why}",
            desc.id
        )));
    }
    let world = ShallowWorld::new(&[d], setup, shapes)?.expect("one domain");
    Ok(Box::new(ShallowSolver {
        id: desc.id,
        world,
        water: None,
    }))
}

/// A setup entry for `desc`.
pub fn world_desc(desc: &ShallowDesc) -> Result<WorldDesc> {
    WorldDesc::new(KIND, desc.id.0, desc)
}

impl SolverWorld for ShallowSolver {
    fn kind(&self) -> &'static str {
        KIND
    }

    fn id(&self) -> u64 {
        self.id
    }

    fn pushes_bodies(&self) -> bool {
        self.world.pushes_bodies()
    }

    fn start(&mut self, at: &Coupling) -> Result<WorldFrame> {
        let water = self.world.start(at.now).remove(0);
        let frame = world_frame(self.id, &water)?;
        self.water = Some(water);
        Ok(frame)
    }

    fn step(&mut self, at: &Coupling, abort: &Abort) -> Result<WorldStep> {
        let Some(water) = self.water.as_mut() else {
            return Err(PhysicsError::Solver(format!(
                "shallow water {} stepped before it started",
                self.id
            )));
        };
        self.world.frame_seconds = at.seconds;
        let before = at.before.unwrap_or(at.now);
        let pushes = self.world.step(
            std::slice::from_mut(water),
            (before, at.now),
            at.movers.to_vec(),
            at.frame,
            abort,
        );
        Ok(WorldStep {
            frame: world_frame(self.id, water)?,
            pushes,
        })
    }

    fn resume(&mut self, from: &WorldFrame) -> Result<()> {
        self.water = Some(shallow_frame(from)?);
        Ok(())
    }
}

/// `water`'s lift per cell, zeros where it has none.
fn lift_of(water: &ShallowFrame) -> Vec<f32> {
    if water.lift.len() == water.depth.len() {
        water.lift.clone()
    } else {
        vec![0.0; water.depth.len()]
    }
}

/// `water` in the common form.
pub fn world_frame(id: u64, water: &ShallowFrame) -> Result<WorldFrame> {
    let velocity: Vec<[f32; 2]> = (0..water.depth.len())
        .map(|c| water.velocity_at(c))
        .collect();
    let channel = |name: &str, data: Vec<f32>| Channel {
        name: name.to_owned(),
        data,
    };
    let values = Values {
        channels: vec![
            channel(WATER_HEIGHT, water.surface.clone()),
            channel(WATER_DEPTH, water.depth.clone()),
            channel(FOAM, water.foam.clone()),
            channel(VELOCITY_X, velocity.iter().map(|v| v[0]).collect()),
            channel(VELOCITY_Z, velocity.iter().map(|v| v[1]).collect()),
            channel(LIFT, lift_of(water)),
        ],
    };
    let faces = Faces {
        u: water.u.clone(),
        w: water.w.clone(),
    };
    let state = postcard::to_stdvec(&faces)
        .map_err(|e| PhysicsError::Solver(format!("shallow water {id}: {e}")))?;
    Ok(WorldFrame {
        kind: KIND.to_owned(),
        id,
        // The stepper sets it (`SimSetup::world_key`).
        key: 0,
        format: FORMAT,
        points: None,
        poses: Vec::new(),
        grids: vec![Grid {
            origin: [water.corner[0], 0.0, water.corner[1]],
            cell: water.cell,
            dims: [water.nx, 1, water.nz],
            values,
        }],
        meshes: vec![surface(water)],
        images: Vec::new(),
        state,
    })
}

/// The water surface as the frame's mesh.
fn surface(water: &ShallowFrame) -> Mesh {
    let m = water.surface_mesh();
    let channel = |name: &str, data: Vec<f32>| Channel {
        name: name.to_owned(),
        data,
    };
    Mesh {
        item: None,
        positions: m.positions,
        triangles: m.triangles,
        values: Values {
            channels: vec![
                channel(DEPTH, m.depth),
                channel(SPEED, m.speed),
                channel(FOAM, m.foam),
            ],
        },
        uvs: Vec::new(),
    }
}

/// The water a frame in the common form holds (made by [`world_frame`]).
pub fn shallow_frame(from: &WorldFrame) -> Result<ShallowFrame> {
    let bad = |why: &str| PhysicsError::Solver(format!("shallow water {}: {why}", from.id));
    if from.kind != KIND || from.format != FORMAT {
        return Err(bad("the frame is of another kind or layout"));
    }
    let grid = from
        .grids
        .first()
        .ok_or_else(|| bad("the frame has no grid"))?;
    let faces: Faces = postcard::from_bytes(&from.state).map_err(|e| bad(&e.to_string()))?;
    let [nx, _, nz] = grid.dims;
    let channel = |name: &str| -> Result<Vec<f32>> {
        let data = grid
            .values
            .get(name)
            .ok_or_else(|| bad("a channel is missing"))?;
        Ok(data.to_vec())
    };
    let water = ShallowFrame {
        id: ShallowId(from.id),
        nx,
        nz,
        corner: [grid.origin[0], grid.origin[2]],
        cell: grid.cell,
        depth: channel(WATER_DEPTH)?,
        surface: channel(WATER_HEIGHT)?,
        u: faces.u,
        w: faces.w,
        foam: channel(FOAM)?,
        lift: grid
            .values
            .get(LIFT)
            .map(<[f32]>::to_vec)
            .unwrap_or_default(),
    };
    let (n, nxf, nzf) = (
        nx as usize * nz as usize,
        (nx as usize + 1) * nz as usize,
        nx as usize * (nz as usize + 1),
    );
    let fits = water.depth.len() == n
        && water.surface.len() == n
        && water.foam.len() == n
        && (water.lift.is_empty() || water.lift.len() == n)
        && water.u.len() == nxf
        && water.w.len() == nzf;
    fits.then_some(water)
        .ok_or_else(|| bad("its lists don't fit its grid"))
}
