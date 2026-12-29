//! Stepping smoke and fire (stage 9). [`crate::Simulation`] runs it after
//! every other solver each frame, against the rigid bodies of the frame
//! before and now (blended per step, so moving bodies push the air), and
//! against the cloth, particles, material points and liquid of the frame
//! (`smoke_matter.rs`), which push and stir it too.
//!
//! Each step, after Stam 1999 and Fedkiw, Stam and Jensen 2001:
//!
//! 1. the velocity, density, temperature and fuel move with the air
//!    (MacCormack-corrected semi-Lagrangian advection, `smoke_advect.rs`);
//! 2. voxels whose centres are inside a body, a cloth or packed points
//!    turn solid, with their velocity, and lose what was in them; air
//!    that sparse points move through is drawn along with them;
//! 3. sources add density, heat and fuel and may blow;
//! 4. hot enough fuel burns into heat, smoke and flame;
//! 5. density and heat fade;
//! 6. buoyancy (heat lifts, density sinks), vorticity confinement and the
//!    setup's forces change the velocity;
//! 7. the pressure projection makes the air incompressible
//!    (`smoke_pressure.rs`).
//!
//! Each step runs only in boxes around the smoke (`smoke_window.rs`), one
//! per separate piece of it (`smoke_islands.rs`). The velocity left at the end of a step is divergence-free inside it.
//! The heavy passes run on every core in fixed blocks, so the same input
//! gives the same bits on any machine. A domain's whole state (its boxes' grids) goes into every solver
//! checkpoint, so a resumed run gives exactly the frames of a straight one.

use rapier3d::math::{Pose as RPose, Vector};
use rapier3d::parry::bounding_volume::BoundingVolume;
use rapier3d::parry::query::PointQuery;
use rapier3d::parry::shape::Triangle;
use rapier3d::prelude::SharedShape;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::abort::Abort;
use crate::clock::Clock;
use crate::error::{PhysicsError, Result};
use crate::forces::{ForceField, Probe};
use crate::particle_world::{blend, blend_poses};
use crate::rapier_solver::{rapier_pose, shared_shape};
use crate::results::FrameState;
use crate::setup::{BodyId, IDENTITY_QUAT, Pose, SimSetup};
use crate::shape_cache::ShapeCache;
use crate::smoke::{
    FRAME_TILE, GROW_REACH, MAX_VOXELS, SmokeAdvection, SmokeDesc, SmokeFrame, SmokeShape,
    SmokeSource,
};
use crate::smoke_advect::{Ambient, Dims, Velocity, advect, keep_amount, par_map};
use crate::smoke_frame_tiles::{DENSE_FRAME_VOXELS, fill_tiles};
use crate::smoke_islands::{Busy, rebox, together};
use crate::smoke_live::{Live, cover};
use crate::smoke_matter::{Matter, Stir, stir};
use crate::smoke_pressure::{Boundary, face_sides, project_expanding};
use crate::smoke_window::{MARGIN, Window, copy_shared};

/// Density or fuel below this is nothing, so the active box stays tight.
pub(crate) const AMOUNT_CUTOFF: f32 = 1.0e-5;
/// Kelvin closer to ambient than this is ambient.
const HEAT_CUTOFF: f32 = 1.0e-3;
/// kg/m³ of air: a force in newtons acts on a voxel's worth of it.
const AIR_DENSITY: f32 = 1.2;
/// Shorter than this a gradient counts as none.
const TINY: f32 = 1.0e-12;

/// One box of a domain's smoke (`smoke_window.rs`; a domain has one per
/// separate piece of smoke, `smoke_islands.rs`, and outside them all is
/// empty and still): the dense channels over the box (voxel order, x
/// fastest) and the face velocities. Goes into checkpoints.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct SmokeGrid {
    pub window: Window,
    pub density: Vec<f32>,
    pub temperature: Vec<f32>,
    pub fuel: Vec<f32>,
    pub flame: Vec<f32>,
    /// m/s on the faces across x, y and z.
    pub u: Vec<f32>,
    pub v: Vec<f32>,
    pub w: Vec<f32>,
}

impl SmokeGrid {
    /// The velocity on face `face` across axis `a` (0 x, 1 y, 2 z).
    fn face_mut(&mut self, a: usize, face: usize) -> &mut f32 {
        match a {
            0 => &mut self.u[face],
            1 => &mut self.v[face],
            _ => &mut self.w[face],
        }
    }

    /// Box `window`, empty and still.
    pub fn empty(window: Window) -> SmokeGrid {
        let cells = window.cells();
        let faces = |a: usize| window.faces(a).cells();
        SmokeGrid {
            window,
            density: vec![0.0; cells],
            temperature: vec![0.0; cells],
            fuel: vec![0.0; cells],
            flame: vec![0.0; cells],
            u: vec![0.0; faces(0)],
            v: vec![0.0; faces(1)],
            w: vec![0.0; faces(2)],
        }
    }

    /// Whether the box's voxel `c` holds anything.
    pub fn busy(&self, c: usize) -> bool {
        self.density[c] != 0.0
            || self.temperature[c] != 0.0
            || self.fuel[c] != 0.0
            || self.flame[c] != 0.0
    }
}

/// One body collider as smoke (and the FLIP liquid) sees it.
pub(crate) struct SmokeCollider {
    pub body: BodyId,
    pub shape: SharedShape,
    pub offset: RPose,
}

/// Every body collider of the setup that has a shape.
pub(crate) fn body_colliders(setup: &SimSetup, shapes: &mut ShapeCache) -> Vec<SmokeCollider> {
    setup
        .colliders
        .iter()
        .filter_map(|c| {
            let shape = shapes.get_or_build(&c.shape, || shared_shape(&c.shape))?;
            Some(SmokeCollider {
                body: c.body,
                shape,
                offset: rapier_pose(c.offset),
            })
        })
        .collect()
}

/// A domain and its grid.
pub(crate) struct SmokeRun {
    pub desc: SmokeDesc,
    pub d: Dims,
    /// Cloth, particles, material points and liquid, which move the air
    /// too (`smoke_matter.rs`).
    pub(crate) matter: Matter,
    /// Against gravity (+Y without any).
    up: [f32; 3],
}

pub(crate) struct SmokeWorld {
    pub(crate) runs: Vec<SmokeRun>,
    /// Advection runs on the graphics card (Compute = GPU and a card that
    /// can compute; `smoke_gpu.rs`).
    #[cfg(feature = "gpu")]
    gpu: Option<std::sync::Arc<crate::smoke_gpu::SmokeGpu>>,
    colliders: Vec<SmokeCollider>,
    forces: ForceField,
    /// Simulated seconds of the step being taken: set by `pace` before
    /// each step, from `clock`.
    frame_seconds: f32,
    clock: Clock,
    /// What the sources that follow the simulation read.
    live: Live,
}

/// Where in time a step ends: the bodies at the frames before and now,
/// the frame, the share `t` of the way to it and the step's length `h`.
#[derive(Clone, Copy)]
pub(crate) struct Moment<'a> {
    pub before: &'a FrameState,
    pub now: &'a FrameState,
    pub frame: i32,
    pub t: f32,
    pub h: f32,
}

/// What one step on one box works with.
struct StepBox<'a> {
    run: &'a SmokeRun,
    /// The box's grid.
    d: &'a Dims,
    closed: [bool; 6],
    solids: &'a Solids,
    /// Air that points move through without filling it.
    stirs: &'a [Stir],
    at: &'a Moment<'a>,
}

/// Face velocities across x, y and z.
type Faces = [Vec<f32>; 3];

/// Advection-reflection's reflected velocity: `2 projected - carried`,
/// the carried velocity mirrored about the projected one, so the second
/// half step loses as little energy to the projection as it can.
fn reflect(carried: &Faces, projected: [&Vec<f32>; 3]) -> Faces {
    [0, 1, 2].map(|a| {
        carried[a]
            .iter()
            .zip(projected[a])
            .map(|(&c, &p)| 2.0 * p - c)
            .collect()
    })
}

/// Solid voxels and their velocity for one step.
pub(crate) struct Solids {
    pub solid: Vec<bool>,
    pub velocity: Vec<[f32; 3]>,
    /// Which voxels sand, snow or another material fills (empty when
    /// none does; `flip_matter.rs`).
    pub matter: Vec<bool>,
}

impl SmokeWorld {
    /// Takes the step length of the step into `frame` from the clock
    /// (slow motion, clock.rs). The stepper calls it before each step.
    pub fn pace(&mut self, frame: i32) {
        self.frame_seconds = self.clock.step_seconds(frame) as f32;
        self.live.frame_seconds = self.frame_seconds;
    }

    /// `None` when the setup has no smoke.
    pub fn new(setup: &SimSetup, shapes: &mut ShapeCache) -> Result<Option<SmokeWorld>> {
        if setup.smokes.is_empty() {
            return Ok(None);
        }
        let mut descs = setup.smokes.clone();
        descs.sort_by_key(|s| s.id);
        let colliders = body_colliders(setup, shapes);
        let s = &setup.settings;
        let g = s.gravity;
        let g_len = (g[0] * g[0] + g[1] * g[1] + g[2] * g[2]).sqrt();
        let up = if g_len > 0.0 {
            g.map(|c| -c / g_len)
        } else {
            [0.0, 1.0, 0.0]
        };
        let runs = descs
            .into_iter()
            .map(|desc| {
                let d = desc.lattice().ok_or_else(|| {
                    PhysicsError::InvalidSetup(format!("smoke {} has a bad grid", desc.id.0))
                })?;
                let matter = Matter::new(setup, &desc);
                Ok(SmokeRun {
                    desc,
                    d,
                    matter,
                    up,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(Some(SmokeWorld {
            #[cfg(feature = "gpu")]
            gpu: (s.compute == crate::setup::Compute::Gpu)
                .then(crate::smoke_gpu::smoke_gpu)
                .flatten(),
            runs,
            colliders,
            forces: ForceField::new(&setup.forces, &[], &Clock::new(s)),
            frame_seconds: s.frame_rate.frame_seconds() as f32,
            clock: Clock::new(s),
            live: Live::new(setup, s.frame_rate.frame_seconds() as f32),
        }))
    }

    /// The steps each domain's next frame takes from `grids`.
    #[cfg(test)]
    pub(crate) fn steps(&self, grids: &[Vec<SmokeGrid>]) -> Vec<u32> {
        (self.runs.iter().zip(grids))
            .map(|(run, boxes)| steps_for(run, boxes, self.frame_seconds).0)
            .collect()
    }

    /// What domain `id`'s field `read` holds at `at` in `grids`: 0
    /// outside its boxes, and for a domain it doesn't have (rule_fields.rs).
    pub(crate) fn sample(
        &self,
        grids: &[Vec<SmokeGrid>],
        id: crate::smoke::SmokeId,
        read: crate::expr::FieldRead,
        at: crate::setup::Vec3,
    ) -> f32 {
        let Some(k) = self.runs.iter().position(|r| r.desc.id == id) else {
            return 0.0;
        };
        let boxes = grids.get(k).map_or(&[][..], |b| &b[..]);
        crate::rule_fields::sample_boxes(&self.runs[k].d, boxes, read, at)
    }

    /// The highest temperature any domain holds at `at` in `grids`, 0
    /// outside them all (`mpm_melt.rs`).
    pub(crate) fn hottest(&self, grids: &[Vec<SmokeGrid>], at: crate::setup::Vec3) -> f32 {
        (self.runs.iter().zip(grids))
            .map(|(run, boxes)| {
                let read = crate::expr::FieldRead::Temperature;
                crate::rule_fields::sample_boxes(&run.d, boxes, read, at)
            })
            .fold(0.0, f32::max)
    }

    /// How the air of domain `id` moves at `at` where `grids` hold the
    /// smoke: `None` outside the domain's box (or without the domain).
    pub(crate) fn flow(
        &self,
        grids: &[Vec<SmokeGrid>],
        id: crate::smoke::SmokeId,
        at: crate::setup::Vec3,
    ) -> Option<crate::setup::Vec3> {
        use crate::expr::FieldRead;
        let k = self.runs.iter().position(|r| r.desc.id == id)?;
        let d = &self.runs[k].d;
        if !crate::rule_fields::inside(d, at) {
            return None;
        }
        let boxes = grids.get(k).map_or(&[][..], |b| &b[..]);
        let read = |a| crate::rule_fields::sample_boxes(d, boxes, FieldRead::Flow(a), at);
        Some([read(0), read(1), read(2)])
    }

    /// How the air of domain `id` moves around a body whose centre of
    /// mass is at `com` and that reaches `reach` metres from it. Where
    /// the domain's air goes round bodies, the voxels inside one move with
    /// the body, so the air is the mean of what moves one voxel beyond
    /// its reach on either side along each axis (those of them inside the
    /// domain); where the air goes through bodies, it is the air at
    /// `com`. `None` when none of those places is inside the domain.
    pub(crate) fn air_around(
        &self,
        grids: &[Vec<SmokeGrid>],
        id: crate::smoke::SmokeId,
        com: crate::setup::Vec3,
        reach: f32,
    ) -> Option<crate::setup::Vec3> {
        let run = self.runs.iter().find(|r| r.desc.id == id)?;
        if !run.desc.collide {
            return self.flow(grids, id, com);
        }
        let out = reach.max(0.0) + run.d.dx;
        let (mut sum, mut count) = ([0.0f32; 3], 0.0f32);
        for axis in 0..3 {
            for side in [-1.0, 1.0] {
                let mut at = com;
                at[axis] += side * out;
                if let Some(a) = self.flow(grids, id, at) {
                    (0..3).for_each(|k| sum[k] += a[k]);
                    count += 1.0;
                }
            }
        }
        (count > 0.0).then(|| sum.map(|v| v / count))
    }

    /// Every domain empty and still, without a box.
    pub fn start(&self) -> Vec<Vec<SmokeGrid>> {
        self.runs.iter().map(|_| Vec::new()).collect()
    }

    /// The graphics card's path, when smoke runs on it.
    #[cfg(feature = "gpu")]
    pub fn compute_path(&self) -> Option<crate::solver::ComputePath> {
        self.gpu.as_ref().map(|g| g.path())
    }

    /// [`Self::frames`] with a frame whose box holds more than
    /// `dense_most` voxels kept in tiles.
    #[cfg(test)]
    pub(crate) fn frames_within(
        &self,
        grids: &[Vec<SmokeGrid>],
        dense_most: usize,
    ) -> Vec<SmokeFrame> {
        (self.runs.iter().zip(grids))
            .map(|(run, grid)| frame_within(run, grid, dense_most))
            .collect()
    }

    /// What core sees of each domain.
    pub fn frames(&self, grids: &[Vec<SmokeGrid>]) -> Vec<SmokeFrame> {
        self.runs
            .iter()
            .zip(grids)
            .map(|(run, grid)| frame_of(run, grid))
            .collect()
    }

    /// Steps every domain from the frame before into `frame`. `before` and
    /// `now` are the bodies at those frames. Told to give up by `abort`,
    /// it leaves between two steps with the state part-way.
    pub fn step(
        &self,
        grids: &mut [Vec<SmokeGrid>],
        before: &FrameState,
        now: &FrameState,
        frame: i32,
        abort: &Abort,
    ) {
        for (run, boxes) in self.runs.iter().zip(grids.iter_mut()) {
            self.step_run(run, boxes, (before, now), frame, abort);
        }
    }

    fn step_run(
        &self,
        run: &SmokeRun,
        boxes: &mut Vec<SmokeGrid>,
        (before, now): (&FrameState, &FrameState),
        frame: i32,
        abort: &Abort,
    ) {
        let d = &run.d;
        let (steps, capped) = steps_for(run, boxes, self.frame_seconds);
        let h = self.frame_seconds / steps as f32;
        for k in 0..steps {
            if abort.asked() {
                return;
            }
            let at = Moment {
                before,
                now,
                frame,
                t: (k + 1) as f32 / steps as f32,
                h,
            };
            let reach = if capped {
                reach_of(run, boxes, h)
            } else {
                run.desc.cfl.ceil() as usize
            };
            rebox(boxes, &windows(run, boxes, reach, &self.live, &at));
            for grid in boxes.iter_mut() {
                let closed = grid.window.closed(d, run.desc.closed_walls);
                self.step_box(run, &grid.window.dims(d), closed, grid, &at);
            }
        }
    }

    /// One step on grid `d` (the domain or a box of it) with walls
    /// `closed`: MacCormack advection and one projection, or
    /// advection-reflection (Zehnder et al. 2018) in two halves.
    fn step_box(
        &self,
        run: &SmokeRun,
        d: &Dims,
        closed: [bool; 6],
        grid: &mut SmokeGrid,
        at: &Moment,
    ) {
        let mut solids = Solids {
            solid: vec![false; d.cells()],
            velocity: vec![[0.0; 3]; d.cells()],
            matter: Vec::new(),
        };
        if run.desc.collide && !self.colliders.is_empty() {
            mark_solid_shells(&self.colliders, d, at.before, at.now, at.t, &mut solids);
        }
        let stirs = if run.desc.collide && !run.matter.is_empty() {
            let back = (1.0 - at.t) * self.frame_seconds;
            run.matter.mark(d, at.now, back, &mut solids)
        } else {
            Vec::new()
        };
        let box_ = StepBox {
            run,
            d,
            closed,
            solids: &solids,
            stirs: &stirs,
            at,
        };
        match run.desc.advection {
            SmokeAdvection::Reflection => {
                let half = 0.5 * at.h;
                self.advect_box(&box_, grid, None, half);
                let burning = self.act(&box_, grid, half);
                let carried = [grid.u.clone(), grid.v.clone(), grid.w.clone()];
                self.project_box(&box_, grid, &burning);
                let reflected = reflect(&carried, [&grid.u, &grid.v, &grid.w]);
                self.advect_box(&box_, grid, Some(&reflected), half);
                let burning = self.act(&box_, grid, half);
                self.project_box(&box_, grid, &burning);
            }
            _ => {
                self.advect_box(&box_, grid, None, at.h);
                let burning = self.act(&box_, grid, at.h);
                self.project_box(&box_, grid, &burning);
            }
        }
    }

    /// Moves the grid's channels and `faces` (or its own velocity) along
    /// its velocity for `h` seconds, on the graphics card when it can.
    fn advect_box(&self, b: &StepBox, grid: &mut SmokeGrid, faces: Option<&Faces>, h: f32) {
        #[cfg(feature = "gpu")]
        let on_card = self
            .gpu
            .as_ref()
            .is_some_and(|gpu| advect_grid_gpu(gpu, b, grid, faces, h));
        #[cfg(not(feature = "gpu"))]
        let on_card = false;
        if !on_card {
            let carry_flame = b.run.desc.fire.is_some_and(|f| f.flame_life > 0.0);
            advect_grid(b.d, b.closed, grid, (faces, carry_flame), h);
        }
    }

    /// What happens in a step besides moving and projecting, over `h`
    /// seconds: bodies and other matter empty their voxels, points stir
    /// the air, sources add, fuel burns, smoke and heat fade, and the
    /// forces push. Returns the fuel burned a second in each voxel (empty
    /// without a fire), for the projection.
    fn act(&self, b: &StepBox, grid: &mut SmokeGrid, h: f32) -> Vec<f32> {
        for (c, _) in b.solids.solid.iter().enumerate().filter(|(_, s)| **s) {
            grid.density[c] = 0.0;
            grid.temperature[c] = 0.0;
            grid.fuel[c] = 0.0;
        }
        if !b.stirs.is_empty() {
            let faces = [&mut grid.u, &mut grid.v, &mut grid.w];
            stir(b.d, b.stirs, &b.solids.solid, h, faces);
        }
        let (frame, t) = (b.at.frame, b.at.t);
        let at = Moment { h, ..*b.at };
        for source in &b.run.desc.sources {
            emit(b.d, source, grid, &b.solids.solid, &self.live, &at);
        }
        let burning = burn(b.run, grid, h);
        if let Some(fire) = &b.run.desc.fire {
            crate::smoke_flame_speed::spread(b.d, fire, grid, &burning, h);
        }
        fade(b.run, grid, h);
        self.add_forces(b.run, b.d, grid, &b.solids.solid, frame, t, h);
        burning
    }

    /// The pressure projection: the velocity becomes divergence-free, or,
    /// where fuel burns with an expansion, spreads out as much as the
    /// `burning` makes gas (the step's, not the lasting flame).
    fn project_box(&self, b: &StepBox, grid: &mut SmokeGrid, burning: &[f32]) {
        let boundary = Boundary {
            solid: &b.solids.solid,
            solid_velocity: &b.solids.velocity,
            closed: b.closed,
            liquid: None,
        };
        let expansion = (b.run.desc.fire).filter(|f| f.expansion > 0.0).map(|f| {
            burning
                .iter()
                .map(|&burning| burning * f.expansion)
                .collect::<Vec<f32>>()
        });
        project_expanding(
            b.d,
            [&mut grid.u, &mut grid.v, &mut grid.w],
            &boundary,
            expansion.as_deref(),
            (
                b.run.desc.pressure_iterations,
                b.run.desc.pressure_tolerance,
            ),
            self.card(),
        );
    }

    /// The graphics card, when the smoke runs on it.
    fn card(&self) -> crate::smoke_pressure::Card<'_> {
        #[cfg(feature = "gpu")]
        return self.gpu.as_deref();
        #[cfg(not(feature = "gpu"))]
        None
    }

    /// Buoyancy, vorticity confinement and the setup's forces.
    #[allow(clippy::too_many_arguments)]
    fn add_forces(
        &self,
        run: &SmokeRun,
        d: &Dims,
        grid: &mut SmokeGrid,
        solid: &[bool],
        frame: i32,
        t: f32,
        h: f32,
    ) {
        let desc = &run.desc;
        // Every voxel and face here depends only on its own inputs, so
        // they go to all cores and the bits stay the same on any count.
        let mut dv = vec![[0.0f32; 3]; d.cells()];
        dv.par_iter_mut().enumerate().for_each(|(c, change)| {
            let lift = desc.heat_lift * grid.temperature[c] - desc.density_weight * grid.density[c];
            if lift != 0.0 && !solid[c] {
                *change = run.up.map(|u| u * lift * h);
            }
        });
        let needs_centres = desc.vorticity > 0.0 || !self.forces.is_empty();
        let centres = if needs_centres {
            cell_velocities(d, grid)
        } else {
            Vec::new()
        };
        if desc.vorticity > 0.0 {
            add_confinement(d, &centres, solid, desc.vorticity * d.dx * h, &mut dv);
        }
        if !self.forces.is_empty() {
            self.add_field_forces(run, d, &centres, solid, frame, t, h, &mut dv);
        }
        // Each face gets the mean of the voxels on either side.
        let fields = [&mut grid.u, &mut grid.v, &mut grid.w];
        let dv = &dv;
        for (axis, field) in fields.into_iter().enumerate() {
            field.par_iter_mut().enumerate().for_each(|(face, v)| {
                let (lower, upper) = face_sides(d, axis, face);
                let (sum, count) = [lower, upper]
                    .into_iter()
                    .flatten()
                    .fold((0.0, 0.0), |(s, n), c| (s + dv[c][axis], n + 1.0));
                if count > 0.0 {
                    *v += sum / count;
                }
            });
        }
    }

    /// The setup's force fields on each open voxel's air.
    #[allow(clippy::too_many_arguments)]
    fn add_field_forces(
        &self,
        run: &SmokeRun,
        d: &Dims,
        centres: &[[f32; 3]],
        solid: &[bool],
        frame: i32,
        t: f32,
        h: f32,
        dv: &mut [[f32; 3]],
    ) {
        let mass = AIR_DENSITY * d.dx * d.dx * d.dx;
        let mut cells = Vec::new();
        let mut probes = Vec::new();
        for k in 0..d.n[2] {
            for j in 0..d.n[1] {
                for i in 0..d.n[0] {
                    let c = d.cell(i, j, k);
                    if solid[c] {
                        continue;
                    }
                    let p = d.cell_centre(i, j, k);
                    cells.push(c);
                    probes.push(Probe {
                        id: BodyId(run.desc.id.0),
                        com: p,
                        origin: p,
                        rotation: IDENTITY_QUAT,
                        linear: centres[c],
                        angular: [0.0; 3],
                        mass,
                    });
                }
            }
        }
        // Smoke isn't pushed by its own air (or another domain's).
        let still = crate::rule_fields::Fields::default();
        let pushes = (self.forces).pushes_on_points(&probes, (None, &still), frame, t, h);
        for (&c, push) in cells.iter().zip(&pushes) {
            for (change, add) in dv[c].iter_mut().zip(push.linear) {
                *change += add;
            }
        }
    }
}

/// The boxes this step works in (`smoke_window.rs`, `smoke_islands.rs`):
/// around what has anything in it and the sources that are on, with room
/// for air that moves `reach` voxels in the step. None when there's
/// nothing.
fn windows(
    run: &SmokeRun,
    boxes: &[SmokeGrid],
    reach: usize,
    live: &Live,
    at: &Moment,
) -> Vec<Window> {
    let d = &run.d;
    let frame = at.frame;
    if run.desc.cfl <= 0.0 {
        return vec![if run.desc.grow {
            start_box(run)
        } else {
            Window::whole(d)
        }];
    }
    let mut busy = Busy::default();
    for grid in boxes {
        busy.add_grid(grid);
    }
    let on = |s: &&SmokeSource| frame >= s.start && frame <= s.end;
    let mut fits = true;
    for source in run.desc.sources.iter().filter(on) {
        let cover = cover(d, source, live, at);
        fits &= !cover.too_wide;
        for (c, _) in cover.cells {
            busy.add(d.ijk(c));
        }
    }
    if fits {
        let next = busy.windows(d, MARGIN + reach);
        if together(&next) as u64 <= MAX_VOXELS {
            return next;
        }
    }
    // Too big: the boxes stay, and what reaches their edge leaves there.
    if !boxes.is_empty() {
        return boxes.iter().map(|b| b.window).collect();
    }
    // Nothing yet, so the domain's own box, if that isn't too big as well.
    let start = if run.desc.grow {
        start_box(run)
    } else {
        Window::whole(d)
    };
    if start.cells() as u64 <= MAX_VOXELS {
        vec![start]
    } else {
        Vec::new()
    }
}

/// The domain's own box on the lattice of one that grows.
fn start_box(run: &SmokeRun) -> Window {
    let closed = run.desc.closed_walls;
    let lo = [0, 1, 2].map(|a| if closed[2 * a] { 0 } else { GROW_REACH });
    Window {
        lo,
        n: run.desc.dims().unwrap_or_default(),
    }
}

/// Marks the voxels whose centres are inside a body at `t` through the
/// step, with the body's velocity there.
pub(crate) fn mark_solids(
    colliders: &[SmokeCollider],
    d: &Dims,
    before: &FrameState,
    now: &FrameState,
    t: f32,
    out: &mut Solids,
) {
    mark_within(colliders, d, [before, now], t, 0.0, out);
}

/// [`mark_solids`] for smoke, which also walls off thin and mesh bodies
/// (#1922): a body thinner than [`THIN`] voxels (a plate, a disc) holds
/// no voxel centre, and a mesh collider has no inside for parry to test,
/// so the air passed through both. For those, every voxel whose centre
/// lies within [`SHELL`] of the surface is solid too. Half a voxel is the
/// least that leaves no gap between face neighbours, which are what the
/// air moves through, however the surface is turned. Thicker bodies keep
/// the voxels inside them only, as before.
pub(crate) fn mark_solid_shells(
    colliders: &[SmokeCollider],
    d: &Dims,
    before: &FrameState,
    now: &FrameState,
    t: f32,
    out: &mut Solids,
) {
    mark_within(colliders, d, [before, now], t, SHELL * d.dx, out);
}

/// Voxels: a body whose smallest side is under this is walled off by its
/// surface (`mark_solid_shells`).
const THIN: f32 = 2.0;
/// Voxels around a thin or mesh body's surface that turn solid: half a
/// voxel and a little, so a surface on a voxel face (both neighbours
/// exactly half a voxel off) still gives a wall.
const SHELL: f32 = 0.51;

/// The voxels whose centres are inside a body at `t` between the two
/// states, and for a thin or mesh body those within `shell` of its
/// surface.
fn mark_within(
    colliders: &[SmokeCollider],
    d: &Dims,
    [before, now]: [&FrameState; 2],
    t: f32,
    shell: f32,
    out: &mut Solids,
) {
    out.solid.fill(false);
    out.velocity.fill([0.0; 3]);
    for c in colliders {
        let Some(b) = now.body(c.body) else {
            continue;
        };
        let a = before.body(c.body).unwrap_or(b);
        let body_pose = blend(a, b, t);
        let pose = body_pose * c.offset;
        let local = c.shape.compute_local_aabb();
        let thinnest = local.extents().min_element();
        let walled = shell > 0.0 && (c.shape.as_trimesh().is_some() || thinnest < THIN * d.dx);
        let shell = if walled { shell } else { 0.0 };
        let aabb = c.shape.compute_aabb(&pose).loosened(shell);
        let lo = [aabb.mins.x, aabb.mins.y, aabb.mins.z];
        let hi = [aabb.maxs.x, aabb.maxs.y, aabb.maxs.z];
        let Some(range) = cell_range(d, lo, hi) else {
            continue;
        };
        let lin = vector(b.velocity.linear);
        let ang = vector(b.velocity.angular);
        for_cells(d, range, |cell, p| {
            let p = vector(p);
            let hit = if shell > 0.0 {
                c.shape.distance_to_point(&pose, p, true) <= shell
            } else {
                c.shape.contains_point(&pose, p)
            };
            if hit {
                out.solid[cell] = true;
                out.velocity[cell] = array(lin + ang.cross(p - body_pose.translation));
            }
        });
    }
}

/// Steps for this frame: at least the domain's substeps, more when the
/// fastest air would cross more than `cfl` voxels in one, up to the
/// domain's `max_substeps`. Also whether that cap cut them short, so a
/// step moves air further than `cfl` voxels.
fn steps_for(run: &SmokeRun, boxes: &[SmokeGrid], frame_seconds: f32) -> (u32, bool) {
    let desc = &run.desc;
    if desc.cfl <= 0.0 {
        return (desc.substeps, false);
    }
    let needed = (fastest(boxes) * frame_seconds / (desc.cfl * run.d.dx)).ceil();
    if !needed.is_finite() {
        return (desc.max_substeps, true);
    }
    let most = desc.max_substeps.max(desc.substeps);
    let steps = (needed as u32).clamp(desc.substeps, most);
    (steps, needed > most as f32)
}

/// The fastest air along any axis, m/s.
fn fastest(boxes: &[SmokeGrid]) -> f32 {
    boxes
        .iter()
        .flat_map(|g| [&g.u, &g.v, &g.w])
        .flatten()
        .fold(0.0f32, |m, v| m.max(v.abs()))
}

/// Voxels the fastest air crosses in a step of `h` seconds when the
/// frame's steps were capped: what the boxes leave room for, never less
/// than the CFL number's own room.
fn reach_of(run: &SmokeRun, boxes: &[SmokeGrid], h: f32) -> usize {
    let cfl = run.desc.cfl.ceil() as usize;
    let voxels = (fastest(boxes) * h / run.d.dx).ceil();
    if voxels.is_finite() {
        // A box is never wider than the domain, so neither is its room.
        let most = run.d.n.into_iter().max().unwrap_or(cfl);
        (voxels as usize).clamp(cfl, most.max(cfl))
    } else {
        cfl
    }
}

/// Moves every channel and the velocity with the air for `h` seconds.
/// Moves the channels and `faces` (the grid's own velocity when `None`)
/// along the grid's velocity for `h` seconds; the moved faces become the
/// grid's velocity.
/// `carry_flame`: the flame lasts (a fire's `flame_life`) and moves too.
fn advect_grid(
    d: &Dims,
    closed: [bool; 6],
    grid: &mut SmokeGrid,
    (faces, carry_flame): (Option<&Faces>, bool),
    h: f32,
) {
    let vel = Velocity {
        u: &grid.u,
        v: &grid.v,
        w: &grid.w,
        d: *d,
    };
    let still = [&grid.u, &grid.v, &grid.w]
        .iter()
        .all(|f| f.iter().all(|&v| v == 0.0));
    if still {
        // Nothing moves: the faces stay where they are.
        if let Some([u, v, w]) = faces.cloned() {
            (grid.u, grid.v, grid.w) = (u, v, w);
        }
        return;
    }
    let ambient = Ambient::open(closed);
    let moved_faces = faces.map_or([&grid.u, &grid.v, &grid.w], |f| [&f[0], &f[1], &f[2]]);
    let faces: Vec<Vec<f32>> = moved_faces
        .iter()
        .enumerate()
        .map(|(a, field)| {
            let size = d.face_size(a);
            let offset = Dims::node_offset(Some(a));
            advect(&[field.as_slice()], size, offset, &vel, h, ambient)
                .pop()
                .unwrap_or_default()
        })
        .collect();
    // Only channels with something in them need moving.
    let flame = carry_flame.then_some(&mut grid.flame);
    let mut moving: Vec<&mut Vec<f32>> = [&mut grid.density, &mut grid.temperature, &mut grid.fuel]
        .into_iter()
        .chain(flame)
        .filter(|f| f.iter().any(|&v| v != 0.0))
        .collect();
    let sources: Vec<&[f32]> = moving.iter().map(|f| f.as_slice()).collect();
    let moved = advect(&sources, d.n, Dims::node_offset(None), &vel, h, ambient);
    for (field, mut values) in moving.iter_mut().zip(moved) {
        keep_amount(field, &mut values);
        **field = values;
    }
    let [u, v, w]: [Vec<f32>; 3] = faces.try_into().unwrap_or_default();
    grid.u = u;
    grid.v = v;
    grid.w = w;
}

/// [`advect_grid`] on the graphics card; false (nothing changed) when the
/// card can't, so the CPU does it.
#[cfg(feature = "gpu")]
fn advect_grid_gpu(
    gpu: &crate::smoke_gpu::SmokeGpu,
    b: &StepBox,
    grid: &mut SmokeGrid,
    faces: Option<&Faces>,
    h: f32,
) -> bool {
    use crate::smoke_gpu::GpuField;
    let (d, closed) = (b.d, b.closed);
    let carry_flame = b.run.desc.fire.is_some_and(|f| f.flame_life > 0.0);
    let still = [&grid.u, &grid.v, &grid.w]
        .iter()
        .all(|f| f.iter().all(|&v| v == 0.0));
    if still {
        // Nothing moves: the faces stay where they are.
        if let Some([u, v, w]) = faces.cloned() {
            (grid.u, grid.v, grid.w) = (u, v, w);
        }
        return true;
    }
    let vel = [grid.u.as_slice(), grid.v.as_slice(), grid.w.as_slice()];
    let moved_faces = faces.map_or(vel, |f| [&f[0][..], &f[1][..], &f[2][..]]);
    let mut fields: Vec<GpuField> = (0..3)
        .map(|a| GpuField {
            data: moved_faces[a],
            size: d.face_size(a),
            offset: Dims::node_offset(Some(a)),
        })
        .collect();
    // Only channels with something in them need moving.
    let channels = [&grid.density, &grid.temperature, &grid.fuel, &grid.flame];
    let count = if carry_flame { 4 } else { 3 };
    let moving: Vec<usize> = (0..count)
        .filter(|&k| channels[k].iter().any(|&v| v != 0.0))
        .collect();
    for &k in &moving {
        fields.push(GpuField {
            data: channels[k],
            size: d.n,
            offset: Dims::node_offset(None),
        });
    }
    let ambient = crate::smoke_advect::Ambient::open(closed);
    let Some(mut moved) = gpu.advect(d, vel, &fields, h, ambient) else {
        return false;
    };
    let mut channel_values = moved.split_off(3);
    for (&k, mut values) in moving.iter().zip(channel_values.drain(..)) {
        let field = match k {
            0 => &mut grid.density,
            1 => &mut grid.temperature,
            2 => &mut grid.fuel,
            _ => &mut grid.flame,
        };
        crate::smoke_advect::keep_amount(field, &mut values);
        *field = values;
    }
    let [u, v, w]: [Vec<f32>; 3] = match moved.try_into() {
        Ok(faces) => faces,
        Err(_) => return false,
    };
    grid.u = u;
    grid.v = v;
    grid.w = w;
    true
}

/// A source's frame `t` through the step into `frame`.
pub(crate) fn source_pose(s: &SmokeSource, frame: i32, t: f32) -> RPose {
    if s.track.is_empty() {
        return rapier_pose(s.frame);
    }
    let at = |f: i32| -> Pose {
        let i = (f - s.track_first_frame).clamp(0, s.track.len() as i32 - 1) as usize;
        s.track[i]
    };
    blend_poses(at(frame - 1), at(frame), t)
}

/// Adds a source's density, heat and fuel for `at.h` seconds, and its
/// push: the air it covers blows at the source's own velocity, plus
/// `inherit` of the motion of what the source follows.
fn emit(d: &Dims, s: &SmokeSource, grid: &mut SmokeGrid, solid: &[bool], live: &Live, at: &Moment) {
    if at.frame < s.start || at.frame > s.end {
        return;
    }
    let h = at.h;
    let cover = cover(d, s, live, at);
    for &(c, w) in cover.cells.iter().filter(|c| !solid[c.0]) {
        grid.density[c] += s.density * h * w;
        grid.fuel[c] += s.fuel * h * w;
        grid.temperature[c] = grid.temperature[c].max(s.temperature * w);
    }
    let follows = !cover.motion.is_empty();
    if s.velocity == [0.0; 3] && !follows {
        return;
    }
    let blow = array(cover.pose.rotation * vector(s.velocity));
    // The push stays on the voxels whose centres the shape holds.
    let held = |(_, c): &(usize, &(usize, f32))| c.1 >= 0.5 && !solid[c.0];
    for (n, &(c, _)) in cover.cells.iter().enumerate().filter(held) {
        let motion = if follows { cover.motion[n] } else { [0.0; 3] };
        for (a, pair) in faces_of(d, c).into_iter().enumerate() {
            for face in pair {
                *grid.face_mut(a, face) = blow[a] + s.inherit * motion[a];
            }
        }
    }
}

/// The two faces of voxel `c` on each axis, as indices into the
/// velocity's `u`, `v` and `w`.
fn faces_of(d: &Dims, c: usize) -> [[usize; 2]; 3] {
    let n = d.n;
    let (i, j, k) = (c % n[0], (c / n[0]) % n[1], c / (n[0] * n[1]));
    let u = i + (n[0] + 1) * (j + n[1] * k);
    let v = i + n[0] * (j + (n[1] + 1) * k);
    [[u, u + 1], [v, v + n[0]], [c, c + n[0] * n[1]]]
}

/// How full a voxel is whose centre lies `depth` metres inside a shape
/// (0–1): half a voxel either side of the edge.
pub(crate) fn fill(d: &Dims, depth: f32) -> f32 {
    ((depth + 0.5 * d.dx) / d.dx).clamp(0.0, 1.0)
}

/// The voxels a source's shape reaches, in voxel order, each with how much
/// of it the shape fills (0–1): a voxel whose centre lies on the shape's
/// edge is half filled, one a voxel further in fully. The soft rim keeps a
/// source from stamping a hard, blocky edge into the heat (#977).
///
/// None when one part of the shape reaches more than [`MAX_VOXELS`]: no
/// box can hold it, and listing its voxels could use up the memory.
pub(crate) fn covered(d: &Dims, shape: &SmokeShape, pose: &RPose) -> Option<Vec<(usize, f32)>> {
    let mut cells = Vec::new();
    let mut too_wide = false;
    let mut cell_range = |lo, hi| {
        let range = cell_range(d, lo, hi)?;
        let voxels: u64 = range.iter().map(|r| (r.1 - r.0 + 1) as u64).product();
        too_wide |= voxels > MAX_VOXELS;
        (voxels <= MAX_VOXELS).then_some(range)
    };
    let centre = pose.translation;
    let half = 0.5 * d.dx;
    let fill = |depth: f32| fill(d, depth);
    let mut ball = |cells: &mut Vec<(usize, f32)>, at: Vector, r: f32| {
        let c = array(at);
        let reach = r + half;
        if let Some(range) = cell_range(c.map(|v| v - reach), c.map(|v| v + reach)) {
            for_cells(d, range, |cell, p| {
                let w = fill(r - (vector(p) - at).length());
                if w > 0.0 {
                    cells.push((cell, w));
                }
            });
        }
    };
    match shape {
        SmokeShape::Sphere { radius } => ball(&mut cells, centre, *radius),
        SmokeShape::Box { half_extents: h } => {
            let axes = [Vector::X, Vector::Y, Vector::Z].map(|a| pose.rotation * a);
            let reach: [f32; 3] =
                [0, 1, 2].map(|w| (0..3).map(|a| (axes[a][w] * h[a]).abs()).sum::<f32>() + half);
            let c = array(centre);
            let lo = [0, 1, 2].map(|a| c[a] - reach[a]);
            let hi = [0, 1, 2].map(|a| c[a] + reach[a]);
            let unturn = pose.rotation.inverse();
            if let Some(range) = cell_range(lo, hi) {
                for_cells(d, range, |cell, p| {
                    let local = unturn * (vector(p) - centre);
                    let depth = (0..3)
                        .map(|a| h[a] - local[a].abs())
                        .fold(f32::MAX, f32::min);
                    let w = fill(depth);
                    if w > 0.0 {
                        cells.push((cell, w));
                    }
                });
            }
        }
        SmokeShape::Points { points, radius } => {
            for point in points {
                ball(&mut cells, *pose * vector(*point), *radius);
            }
        }
        SmokeShape::Surface {
            triangles,
            thickness,
        } => {
            for tri in triangles {
                let [a, b, c] = tri.map(|p| *pose * vector(p));
                let lo = array(a.min(b).min(c)).map(|v| v - thickness - half);
                let hi = array(a.max(b).max(c)).map(|v| v + thickness + half);
                let triangle = Triangle::new(a, b, c);
                if let Some(range) = cell_range(lo, hi) {
                    for_cells(d, range, |cell, p| {
                        let w =
                            fill(*thickness - triangle.distance_to_local_point(vector(p), true));
                        if w > 0.0 {
                            cells.push((cell, w));
                        }
                    });
                }
            }
        }
    }
    if too_wide {
        return None;
    }
    // Where shapes overlap, the fuller wins.
    cells.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)));
    cells.dedup_by_key(|c| c.0);
    Some(cells)
}

/// Hot enough fuel burns into heat, smoke and flame. Returns the fuel
/// burned a second in each voxel (empty without a fire). The flame is
/// that burning, or, with a `flame_life`, what is left of the flame
/// carried here plus the burning's share of a step: a voxel that keeps
/// burning at one rate comes to a flame of that rate.
fn burn(run: &SmokeRun, grid: &mut SmokeGrid, h: f32) -> Vec<f32> {
    let Some(fire) = run.desc.fire else {
        return Vec::new();
    };
    let kept = fire.flame_kept(h);
    let mut burning = vec![0.0; grid.fuel.len()];
    for (c, rate) in burning.iter_mut().enumerate() {
        let fuel = grid.fuel[c];
        if fuel > 0.0 && grid.temperature[c] >= fire.ignition_temperature {
            let burned = fire.burn.burned(fuel, fire.burn_rate * fire.air(fuel), h);
            grid.fuel[c] = fuel - burned;
            grid.temperature[c] += fire.heat * burned;
            grid.density[c] += fire.smoke * burned;
            *rate = burned / h;
        }
        grid.flame[c] = match kept {
            Some(kept) => lasting_flame(grid.flame[c], *rate, kept),
            None => *rate,
        };
    }
    burning
}

/// A lasting flame after a step: `kept` of the flame carried here (none
/// below zero, which the carrying can leave), and `1 - kept` of the step's
/// `burning`; gone once too faint to see.
pub(crate) fn lasting_flame(flame: f32, burning: f32, kept: f32) -> f32 {
    let flame = flame.max(0.0) * kept + burning * (1.0 - kept);
    if flame < AMOUNT_CUTOFF { 0.0 } else { flame }
}

/// Density and heat fade; what is left below the cut-offs is gone.
fn fade(run: &SmokeRun, grid: &mut SmokeGrid, h: f32) {
    let keep_density = 1.0 / (1.0 + run.desc.density_dissipation * h);
    let keep_heat = 1.0 / (1.0 + run.desc.temperature_dissipation * h);
    for v in &mut grid.density {
        *v *= keep_density;
        if v.abs() < AMOUNT_CUTOFF {
            *v = 0.0;
        }
    }
    for v in &mut grid.temperature {
        *v *= keep_heat;
        if v.abs() < HEAT_CUTOFF {
            *v = 0.0;
        }
    }
    for v in &mut grid.fuel {
        if v.abs() < AMOUNT_CUTOFF {
            *v = 0.0;
        }
    }
}

/// The velocity at each voxel's centre: the mean of its two faces per axis.
pub(crate) fn cell_velocities(d: &Dims, grid: &SmokeGrid) -> Vec<[f32; 3]> {
    let n = d.n;
    par_map(d.cells(), |c| {
        let [i, j, k] = d.ijk(c);
        let u = i + (n[0] + 1) * (j + n[1] * k);
        let v = i + n[0] * (j + (n[1] + 1) * k);
        [
            0.5 * (grid.u[u] + grid.u[u + 1]),
            0.5 * (grid.v[v] + grid.v[v + n[0]]),
            0.5 * (grid.w[c] + grid.w[c + n[0] * n[1]]),
        ]
    })
}

/// The change of `get` along `axis` at voxel `(i, j, k)` per metre, by
/// central differences (one-sided at the walls).
fn gradient_along(d: &Dims, ijk: [usize; 3], axis: usize, get: &impl Fn(usize) -> f32) -> f32 {
    let n = d.n[axis];
    if n < 2 {
        return 0.0;
    }
    let (mut lo, mut hi) = (ijk, ijk);
    lo[axis] = ijk[axis].saturating_sub(1);
    hi[axis] = (ijk[axis] + 1).min(n - 1);
    let span = (hi[axis] - lo[axis]) as f32 * d.dx;
    (get(d.cell(hi[0], hi[1], hi[2])) - get(d.cell(lo[0], lo[1], lo[2]))) / span
}

/// Vorticity confinement (Fedkiw, Stam and Jensen 2001): a push along
/// `N × ω`, where `ω` is the curl and `N` points up the slope of its size,
/// scaled by `scale` (strength × voxel size × step).
fn add_confinement(
    d: &Dims,
    centres: &[[f32; 3]],
    solid: &[bool],
    scale: f32,
    dv: &mut [[f32; 3]],
) {
    // Each voxel's curl and push depend only on the fields before, so
    // they are worked out in parallel (`par_map` keeps the bits the same
    // on any thread count).
    let curl = par_map(d.cells(), |c| {
        let ijk = d.ijk(c);
        let g =
            |axis: usize, comp: usize| gradient_along(d, ijk, axis, &|c: usize| centres[c][comp]);
        [g(1, 2) - g(2, 1), g(2, 0) - g(0, 2), g(0, 1) - g(1, 0)]
    });
    let size: Vec<f32> = curl
        .par_iter()
        .map(|w| (w[0] * w[0] + w[1] * w[1] + w[2] * w[2]).sqrt())
        .collect();
    let pushes = par_map(d.cells(), |c| {
        if solid[c] {
            return None;
        }
        let ijk = d.ijk(c);
        let grad = [0, 1, 2].map(|a| gradient_along(d, ijk, a, &|c| size[c]));
        let len = (grad[0] * grad[0] + grad[1] * grad[1] + grad[2] * grad[2]).sqrt();
        if len <= TINY {
            return None;
        }
        let nn = grad.map(|g| g / len);
        let w = curl[c];
        Some([
            nn[1] * w[2] - nn[2] * w[1],
            nn[2] * w[0] - nn[0] * w[2],
            nn[0] * w[1] - nn[1] * w[0],
        ])
    });
    dv.par_iter_mut().zip(pushes).for_each(|(change, push)| {
        if let Some(push) = push {
            for a in 0..3 {
                change[a] += scale * push[a];
            }
        }
    });
}

/// The voxels whose centres lie in `lo..=hi`, as inclusive index ranges,
/// or `None` when that misses the grid.
pub(crate) fn cell_range(d: &Dims, lo: [f32; 3], hi: [f32; 3]) -> Option<[(usize, usize); 3]> {
    let mut range = [(0, 0); 3];
    for a in 0..3 {
        let first = ((lo[a] - d.origin[a]) / d.dx - 0.5).ceil().max(0.0);
        let last = ((hi[a] - d.origin[a]) / d.dx - 0.5).floor();
        if !(first.is_finite() && last.is_finite()) || last < first {
            return None;
        }
        let last = (last as usize).min(d.n[a] - 1);
        let first = first as usize;
        if first > last {
            return None;
        }
        range[a] = (first, last);
    }
    Some(range)
}

/// Calls `visit(cell, centre)` for every voxel in the ranges, in voxel
/// order.
pub(crate) fn for_cells(
    d: &Dims,
    range: [(usize, usize); 3],
    mut visit: impl FnMut(usize, [f32; 3]),
) {
    for k in range[2].0..=range[2].1 {
        for j in range[1].0..=range[1].1 {
            for i in range[0].0..=range[0].1 {
                visit(d.cell(i, j, k), d.cell_centre(i, j, k));
            }
        }
    }
}

/// The box around the voxels with anything in them, and the channels
/// over it; in tiles when that box holds more than
/// [`DENSE_FRAME_VOXELS`] (`smoke_frame_tiles.rs`).
fn frame_of(run: &SmokeRun, boxes: &[SmokeGrid]) -> SmokeFrame {
    frame_within(run, boxes, DENSE_FRAME_VOXELS)
}

/// [`frame_of`] with a frame whose box holds more than `dense_most`
/// voxels kept in tiles.
fn frame_within(run: &SmokeRun, boxes: &[SmokeGrid], dense_most: usize) -> SmokeFrame {
    let d = &run.d;
    let mut busy = Busy::default();
    for grid in boxes {
        busy.add_grid(grid);
    }
    let (min, max) = busy.range().unwrap_or(([0; 3], [0; 3]));
    let n = [0, 1, 2].map(|a| max[a] - min[a]);
    let cells = n[0] * n[1] * n[2];
    let velocity = run.desc.output_velocity && !boxes.is_empty();
    let mut frame = SmokeFrame {
        smoke: run.desc.id,
        dims: d.n.map(|v| v as u32),
        origin: d.origin,
        voxel_size: d.dx,
        active_min: min.map(|v| v as u32),
        active_max: max.map(|v| v as u32),
        ..SmokeFrame::default()
    };
    if cells > dense_most {
        let near = busy.tiles().map(|t| t.map(|v| (v as u32) * FRAME_TILE));
        fill_tiles(&mut frame, d, boxes, near.collect(), velocity);
        return frame;
    }
    frame.density = vec![0.0; cells];
    frame.temperature = vec![0.0; cells];
    frame.fuel = vec![0.0; cells];
    frame.flame = vec![0.0; cells];
    frame.velocity = vec![[0.0; 3]; if velocity { cells } else { 0 }];
    let to = (min, n);
    for grid in boxes {
        let from = (grid.window.lo, grid.window.n);
        copy_shared(&grid.density, from, &mut frame.density, to);
        copy_shared(&grid.temperature, from, &mut frame.temperature, to);
        copy_shared(&grid.fuel, from, &mut frame.fuel, to);
        copy_shared(&grid.flame, from, &mut frame.flame, to);
        if velocity {
            let centres = cell_velocities(&grid.window.dims(d), grid);
            copy_shared(&centres, from, &mut frame.velocity, to);
        }
    }
    frame
}

/// Marks the end of a checkpoint that carries smoke after the solver's
/// own bytes: `[solver][smoke state][state length u64][STATE_MAGIC]`.
/// `OPSMOKE3` (2026-12): the state is a list of boxes per domain. The
/// whole domain's (`OPSMOKE1`) and one box's (`OPSMOKE2`) are dropped and
/// stepped again.
const STATE_MAGIC: [u8; 8] = *b"OPSMOKE3";

/// Puts every domain's whole state after a solver checkpoint.
pub(crate) fn append_state(bytes: &mut Vec<u8>, grids: &[Vec<SmokeGrid>]) -> Result<()> {
    let state =
        postcard::to_stdvec(grids).map_err(|e| PhysicsError::Format(format!("smoke: {e}")))?;
    bytes.extend_from_slice(&state);
    bytes.extend_from_slice(&(state.len() as u64).to_le_bytes());
    bytes.extend_from_slice(&STATE_MAGIC);
    Ok(())
}

/// Splits a checkpoint made by [`append_state`] into the solver's bytes
/// and the smoke state.
pub(crate) fn split_state(bytes: &[u8]) -> Result<(&[u8], Vec<Vec<SmokeGrid>>)> {
    let broken = || PhysicsError::Format("a checkpoint has no smoke state".into());
    let tail = bytes.len().checked_sub(16).ok_or_else(broken)?;
    if bytes[tail + 8..] != STATE_MAGIC {
        return Err(broken());
    }
    let mut len = [0u8; 8];
    len.copy_from_slice(&bytes[tail..tail + 8]);
    let len = usize::try_from(u64::from_le_bytes(len)).map_err(|_| broken())?;
    let start = tail.checked_sub(len).ok_or_else(broken)?;
    let grids = postcard::from_bytes(&bytes[start..tail])
        .map_err(|e| PhysicsError::Format(format!("smoke: {e}")))?;
    Ok((&bytes[..start], grids))
}

pub(crate) fn vector(v: [f32; 3]) -> Vector {
    Vector::new(v[0], v[1], v[2])
}

pub(crate) fn array(v: Vector) -> [f32; 3] {
    [v.x, v.y, v.z]
}
