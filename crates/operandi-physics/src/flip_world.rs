//! Stepping the FLIP liquid (stage 10). [`crate::Simulation`] runs it
//! after the smoke each frame, against the rigid bodies of the frame
//! before and now (blended per step, so moving bodies push the liquid).
//!
//! Each step, after Zhu and Bridson 2005 and Bridson's "Fluid Simulation
//! for Computer Graphics" (2nd ed., chapters on FLIP and liquids):
//!
//! 1. emitters add particles (`flip_seed.rs`);
//! 2. voxels whose centres are inside a body turn solid, with the body's
//!    velocity (as for smoke);
//! 3. the particles' velocity goes onto the MAC grid and voxels holding a
//!    particle are liquid (`flip_grid.rs`); a copy is kept;
//! 4. gravity and the setup's forces change the velocity;
//! 5. the pressure projection makes the liquid incompressible, with zero
//!    pressure in the air (the free surface) and the bodies' velocity at
//!    their faces (`flip_pressure.rs`);
//! 6. the new velocity is extended into the air again;
//! 7. each particle takes the grid's change since the copy (FLIP) blended
//!    with the grid's velocity (PIC) by `flip_ratio`, and moves through
//!    the grid velocity with a midpoint (RK2) step;
//! 8. particles inside a body are pushed out to its surface, losing their
//!    velocity into it (and along it, for no-slip); closed walls hold them
//!    and open walls let them go.
//!
//! With `FlipDesc::push_bodies` the projection of step 5 also moves the
//! dynamic bodies the liquid touches (`flip_couple.rs`).
//!
//! A step works only on a box of voxels around each separate piece of
//! liquid (`flip_islands.rs`), so a big domain costs no more than the
//! liquid in it.
//!
//! The particles are the whole state, so a frame's particles are all a
//! resume needs. One thread where order matters, fixed blocks elsewhere:
//! the same input gives the same bits.

use rapier3d::math::Vector;
use rapier3d::parry::query::Ray;

use crate::abort::Abort;
use crate::clock::Clock;
use crate::cloth::{ClothFrame, ClothId};
use crate::error::{PhysicsError, Result};
use crate::flip::{
    FlipDesc, FlipFrame, FlipTransfer, InteriorCell, MAX_FLIP_SUBSTEPS, MAX_FLIP_VOXELS,
};
use crate::flip_apic::{affine_at, to_grid_affine};
use crate::flip_band::{BandStep, merge, unpack, update_band};
use crate::flip_cloth::{ClothSheet, ClothWalls};
use crate::flip_curvature::curvature;
use crate::flip_density::CellMatter;
use crate::flip_grid::{
    Faces, Transfer, cell_of, centre_velocities, extrapolate, grid_point, liquid_cells,
    liquid_faces, to_grid, velocity_at,
};
use crate::flip_interface::{Border, Mix, push_border, separate};
use crate::flip_islands::{boxes, members, rejoin};
use crate::flip_level::{SolidFaces, liquid_level_on, node_distances, room_in, solid_faces_from};
use crate::flip_pressure::{
    LiquidBoundary, enforce_shut, face_impulse, hold_deep_fill, liquid_outflow, particle_counts,
    project_liquid, volume_targets, with_solid_neighbours,
};
use crate::flip_reseed::{ReseedTime, reseed};
use crate::flip_seed::{PlacedCollider, StepTime, emit, fill};
use crate::flip_sheet::keep_sheets;
use crate::flip_solid_cache::{At, SolidCache};
use crate::flip_source::{hold_sources, keep_full};
use crate::flip_step_values::StepValues;
use crate::flip_thin::{ThinWalls, is_thin, stay_on_side};
use crate::flip_viscosity::{ViscousGrid, apply_viscosity};
use crate::forces::{ForceField, Probe};
use crate::particle_world::blend;
use crate::rest::{self, RestLayers};
use crate::results::FrameState;
use crate::setup::{BodyId, BodyKind, IDENTITY_QUAT, SimSetup};
use crate::shape_cache::ShapeCache;
use crate::smoke_advect::{Dims, par_map};
use crate::smoke_pressure::for_each_face;
use crate::smoke_window::Window;
use crate::smoke_world::{SmokeCollider, Solids, array, body_colliders, mark_solids, vector};
use crate::values::Values;

#[path = "flip_couple.rs"]
mod couple;
#[path = "flip_lift.rs"]
pub(crate) mod lift;
use crate::carry::Afloat;
use crate::mpm_world::couple as carry;
use crate::mpm_world::{Mover, Pushed};

/// The fewest steps a frame while the liquid carries bodies. Within a
/// step a carried body's faces move by its path while the liquid is told
/// the velocity it ends the step with, and the two part by up to half the
/// step's change of it (mostly the spin a tipping box picks up). In longer
/// steps the liquid flows past faces that go elsewhere, crowds against
/// them and loses its volume: two boxes dropped into a tank drained it.
const CARRY_SUBSTEPS: u32 = 4;
/// How far out of a body, in voxels, a pushed-out particle lands.
const SURFACE_MARGIN: f32 = 0.01;
/// How far inside a closed wall, in voxels, particles are held.
const WALL_MARGIN: f32 = 1.0e-3;

/// The most voxels a step may work on.
const MAX_VOXELS: usize = MAX_FLIP_VOXELS as usize;

/// The most hops a particle takes through one step's velocity field.
const MAX_HOPS: u32 = 32;

/// Voxels of air kept around the liquid's box past what a step reaches:
/// the level set and the curvature look this far.
const BOX_MARGIN: usize = 4;

/// What one step leaves for the tests: the projected grid velocity, the
/// liquid voxels, and (in tests only) each liquid voxel's weighted outflow
/// less its target right after the projection.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) struct StepReport {
    pub vel: Faces,
    pub wet: Vec<bool>,
    pub residual: Vec<f64>,
}

/// A domain and its grid.
#[derive(Clone)]
pub(crate) struct FlipRun {
    pub desc: FlipDesc,
    /// The voxels a step works on: the whole domain, or the box around
    /// its liquid ([`FlipRun::around_liquid`]).
    pub d: Dims,
    /// The domain's walls: what holds the particles or lets them go.
    walls: Walls,
    /// m/s², the setup's gravity times the domain's scale.
    gravity: [f32; 3],
    /// Which box of the domain `d` is: the whole domain until cut.
    window: Window,
}

/// A domain's box and which of its walls are closed.
#[derive(Clone, Copy)]
struct Walls {
    d: Dims,
    closed: [bool; 6],
}

impl FlipRun {
    /// This domain cut down to one box of voxels around (a separate piece
    /// of) its liquid, so a step costs what the liquid costs and not what
    /// the domain does. Where the box ends inside the domain its walls are
    /// open, which is what the air beyond them is to the liquid.
    fn cut_to(&mut self, window: &Window) {
        self.d = window.dims(&self.walls.d);
        self.window = *window;
        self.desc.closed_walls = window.closed(&self.walls.d, self.walls.closed);
    }
}

pub(crate) struct FlipWorld {
    pub(crate) runs: Vec<FlipRun>,
    colliders: Vec<SmokeCollider>,
    /// The bodies the simulation moves: their thin colliders are left to
    /// the particles (`flip_thin.rs`).
    dynamic: std::collections::HashSet<BodyId>,
    forces: ForceField,
    /// Simulated seconds of the step being taken: set by `pace` before
    /// each step, from `clock`.
    frame_seconds: f32,
    clock: Clock,
    seed: u64,
    /// The graphics card's kernels when Compute is GPU and the machine
    /// has a card that computes (`flip_gpu.rs`).
    #[cfg(feature = "gpu")]
    gpu: Option<std::sync::Arc<crate::flip_gpu::FlipGpu>>,
    /// The solid voxels and body distances while no body moves.
    still: SolidCache,
    /// The cloths liquid that pushes bodies meets, and where they were
    /// at the end of the frame before (`see_cloths`).
    sheets: Vec<ClothSheet>,
    cloths: Vec<ClothFrame>,
    /// What the pressure did to the cloth this frame: per sheet and point,
    /// the impulse (`take_cloth_push`).
    cloth_push: std::sync::Mutex<Vec<(u32, u32, parry3d::math::Vector)>>,
    /// Sand, snow and the other materials the liquid meets
    /// (`flip_matter.rs`), as they are after their step this frame.
    matter: crate::flip_matter::Matter,
    /// Per liquid, the push ahead the rigid solver was given for the
    /// frame being stepped (`flip_lift.rs`), which its pressure gives less.
    lifts: std::sync::Mutex<Vec<(crate::FlipId, lift::Lift)>>,
}

/// What a liquid without given values reads.
static NO_VALUES: Values = Values {
    channels: Vec::new(),
};

/// The bodies and the moment of one step.
pub(crate) struct Moment<'a> {
    pub before: &'a FrameState,
    pub now: &'a FrameState,
    pub frame: i32,
    /// How far through the frame the step ends, and its length in seconds.
    pub t: f32,
    pub h: f32,
    /// Which step of the frame this is (from 0).
    pub step: u32,
    /// The smoke Flow forces read.
    pub air: &'a crate::rule_fields::Fields<'a>,
    /// The cloths the liquid meets this step (`flip_cloth.rs`).
    pub walls: Option<&'a ClothWalls>,
    /// The liquid's particle values as the frame began
    /// (`flip_step_values.rs`); `None` reads every value as its default.
    pub values: Option<&'a StepValues<'a>>,
}

impl FlipWorld {
    /// Takes the step length of the step into `frame` from the clock
    /// (slow motion, clock.rs). The stepper calls it before each step.
    pub fn pace(&mut self, frame: i32) {
        self.frame_seconds = self.clock.step_seconds(frame) as f32;
    }

    /// `None` when the setup has no liquid.
    pub fn new(setup: &SimSetup, shapes: &mut ShapeCache) -> Result<Option<FlipWorld>> {
        if setup.flips.is_empty() {
            return Ok(None);
        }
        let mut descs = setup.flips.clone();
        descs.sort_by_key(|f| f.id);
        let s = &setup.settings;
        let runs = descs
            .into_iter()
            .map(|desc| {
                let d = desc.lattice().ok_or_else(|| {
                    PhysicsError::InvalidSetup(format!("liquid {} has a bad grid", desc.id.0))
                })?;
                let gravity = s.gravity.map(|g| g * desc.gravity_scale);
                let walls = Walls {
                    d,
                    closed: desc.closed_walls,
                };
                Ok(FlipRun {
                    desc,
                    d,
                    walls,
                    gravity,
                    window: Window::whole(&d),
                })
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(Some(FlipWorld {
            runs,
            colliders: body_colliders(setup, shapes),
            dynamic: (setup.bodies.iter())
                .filter(|b| b.kind == BodyKind::Dynamic)
                .map(|b| b.id)
                .collect(),
            forces: ForceField::new(&setup.forces, &[], &Clock::new(s)),
            frame_seconds: s.frame_rate.frame_seconds() as f32,
            clock: Clock::new(s),
            seed: s.seed,
            #[cfg(feature = "gpu")]
            gpu: (s.compute == crate::setup::Compute::Gpu)
                .then(crate::flip_gpu::flip_gpu)
                .flatten(),
            still: SolidCache::default(),
            sheets: ClothSheet::of(&setup.cloths),
            cloths: Vec::new(),
            cloth_push: Default::default(),
            lifts: Default::default(),
            matter: crate::flip_matter::Matter::of(&setup.mpms),
        }))
    }

    /// The graphics card's path, when the liquid runs on it.
    #[cfg(feature = "gpu")]
    pub fn compute_path(&self) -> Option<crate::solver::ComputePath> {
        self.gpu.as_ref().map(|g| g.path())
    }

    /// The card that solves the pressure, if any.
    fn card(&self) -> crate::smoke_pressure::Card<'_> {
        #[cfg(feature = "gpu")]
        return self.gpu.as_deref().and_then(|g| g.pressure());
        #[cfg(not(feature = "gpu"))]
        return None;
    }

    /// The steps each domain's next frame takes from `state`.
    #[cfg(test)]
    pub(crate) fn steps(&self, state: &[FlipFrame]) -> Vec<u32> {
        (self.runs.iter().zip(state))
            .map(|(run, particles)| self.steps_for(run, particles))
            .collect()
    }

    /// Every domain's starting liquid, outside the bodies of `bodies`.
    pub fn start(&self, bodies: &FrameState) -> Vec<FlipFrame> {
        self.runs
            .iter()
            .map(|run| {
                let placed = if run.desc.collide {
                    self.placed(run.d.dx, bodies, bodies, 1.0)
                } else {
                    Vec::new()
                };
                // The liquid starts inside the domain, grows or not.
                let start = run.desc.grid().unwrap_or(run.d);
                let mut liquid = fill(&run.desc, &start, self.seed, &placed);
                liquid.grid_origin = run.d.origin;
                liquid.grid_size = run.d.n.map(|n| n as u32);
                liquid
            })
            .collect()
    }

    /// The colliders where their bodies are `t` through the step from
    /// `before` to `now`.
    fn placed<'a>(
        &'a self,
        dx: f32,
        before: &FrameState,
        now: &FrameState,
        t: f32,
    ) -> Vec<PlacedCollider<'a>> {
        self.colliders
            .iter()
            .filter_map(|c| {
                let b = now.body(c.body)?;
                let a = before.body(c.body).unwrap_or(b);
                let body_pose = blend(a, b, t);
                let pose = body_pose * c.offset;
                Some(PlacedCollider {
                    collider: c,
                    aabb: c.shape.compute_aabb(&pose),
                    pose,
                    centre: body_pose.translation,
                    linear: vector(b.velocity.linear),
                    angular: vector(b.velocity.angular),
                    thin: !self.dynamic.contains(&c.body) && is_thin(&*c.shape, dx),
                    votes: None,
                })
            })
            .collect()
    }

    /// Steps every domain from the frame before into `frame`. `before` and
    /// `now` are the bodies at those frames, `movers` the dynamic ones as
    /// the solver left them. Returns how far the liquid pushed them, to be
    /// done in order. Told to give up by `abort`, it leaves between two
    /// steps with the state part-way.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn step(
        &self,
        state: &mut [FlipFrame],
        bodies: (&FrameState, &FrameState),
        movers: Vec<Mover>,
        (frame, air): (i32, &crate::rule_fields::Fields),
        abort: &Abort,
    ) -> Vec<Pushed> {
        self.step_with_values(state, bodies, movers, (frame, air, &[]), abort)
    }

    /// [`Self::step`], with each liquid's particle values as the frame
    /// began (`taken`: ids and values, in the liquids' order; a liquid
    /// past its end reads only defaults).
    pub fn step_with_values(
        &self,
        state: &mut [FlipFrame],
        (before, now): (&FrameState, &FrameState),
        mut movers: Vec<Mover>,
        (frame, air, taken): (i32, &crate::rule_fields::Fields, &[(Vec<u64>, Values)]),
        abort: &Abort,
    ) -> Vec<Pushed> {
        let mut pushes = Vec::new();
        // The next liquid meets the bodies where this one left them.
        let mut now = std::borrow::Cow::Borrowed(now);
        for (n, (run, particles)) in self.runs.iter().zip(state.iter_mut()).enumerate() {
            if taken
                .get(n)
                .is_some_and(|(ids, v)| crate::flip_sleep::asleep_in(ids.len(), v))
            {
                // Asleep and untouched (`wake_touched`): held still.
                crate::flip_sleep::hold(particles);
                continue;
            }
            let mut afloat = self.carry(run, particles, (before, &now), &movers);
            let values = (taken.get(n)).map(|(ids, v)| StepValues::new(ids, v, &run.desc.values));
            self.step_run(
                run,
                particles,
                (before, &now),
                (frame, air, values.as_ref(), abort),
                &mut afloat,
            );
            if abort.gave_up() {
                break;
            }
            let pushed = carry::pushes(&afloat.carried, &movers, |m| self.wakes_at(run, m));
            if !pushed.is_empty() {
                carry::move_on(&pushed, &mut movers, now.to_mut());
                pushes.extend(pushed);
            }
        }
        pushes
    }

    /// Before the frame's step (flip_sleep.rs), with the particles'
    /// values still on them: an asleep liquid that a moving body touches
    /// where the frame ends wakes, and so does one a rule woke part of.
    /// One still asleep then sleeps through the step.
    pub fn wake_touched(&self, state: &mut [FlipFrame], (before, now): (&FrameState, &FrameState)) {
        for (run, particles) in self.runs.iter().zip(state.iter_mut()) {
            let touched = crate::flip_sleep::asleep(particles) && {
                let placed = self.placed(run.d.dx, before, now, 1.0);
                crate::flip_sleep::touched(particles, &placed, run.d.dx)
            };
            if touched || !crate::flip_sleep::asleep(particles) {
                crate::flip_sleep::wake(particles);
            }
        }
    }

    /// Puts what each liquid takes in this frame (flip_take.rs, in the
    /// liquids' order) into its particles, before the frame's first step.
    pub fn take_in(&self, state: &mut [FlipFrame], takes: &[crate::flip_take::Taken], frame: i32) {
        for ((run, particles), taken) in self.runs.iter().zip(state.iter_mut()).zip(takes) {
            if taken.is_empty() {
                continue;
            }
            let had = particles.len();
            crate::flip_take::take_in((&run.desc, &run.d), (self.seed, frame), taken, particles);
            if particles.band_volume > 0.0 {
                let added = (particles.len() - had) as f64;
                particles.band_volume += added * f64::from(particles.particle_volume);
            }
        }
    }

    /// Keeps the materials as their step this frame left them (they step
    /// before the liquid; `flip_matter.rs`).
    pub fn see_matter(&mut self, frames: &[crate::mpm::MpmFrame]) {
        self.matter.see(frames);
    }

    /// Keeps the cloth as it is before the next step (the liquid steps
    /// before the cloth): only when some cloth meets the liquid.
    pub fn see_cloths(&mut self, cloths: &[ClothFrame]) {
        if !self.sheets.is_empty() {
            self.cloths = cloths.to_vec();
        }
    }

    /// What the liquid's pressure did to each cloth this frame: per cloth,
    /// point and impulse (N·s), in the order taken.
    pub fn take_cloth_push(&self) -> Vec<(ClothId, u32, [f32; 3])> {
        let all = self
            .cloth_push
            .lock()
            .map(|mut a| std::mem::take(&mut *a))
            .unwrap_or_default();
        (all.into_iter())
            .filter_map(|(s, p, v)| Some((self.sheets.get(s as usize)?.cloth, p, v.to_array())))
            .collect()
    }

    /// Whether some cloth meets a liquid.
    pub fn meets_cloth(&self) -> bool {
        !self.sheets.is_empty() && (self.runs.iter()).any(|r| r.desc.push_bodies && r.desc.collide)
    }

    /// The cloth has stepped through the frame from `was` to `now`, after
    /// the liquid, which met it where it would go on from `was`: each
    /// particle that ended up on the other side of the cloth from where it
    /// was at the frame's start (in `start`) goes back to its side
    /// (`flip_cloth.rs`).
    pub fn resettle(
        &self,
        state: &mut [FlipFrame],
        start: &[FlipFrame],
        (was, now): (&[ClothFrame], &[ClothFrame]),
    ) {
        for ((run, particles), first) in self.runs.iter().zip(state.iter_mut()).zip(start) {
            if !(run.desc.push_bodies && run.desc.collide) {
                continue;
            }
            let dx = run.d.dx;
            let before = ClothWalls::new(&self.sheets, was, 0.0, dx);
            let after = ClothWalls::new(&self.sheets, now, 0.0, dx);
            let from: std::collections::HashMap<u64, [f32; 3]> = (first.ids.iter().copied())
                .zip(first.positions.iter().copied())
                .collect();
            let f = particles;
            let ids = &f.ids;
            before.resettle(
                &after,
                |i| ids.get(i).and_then(|id| from.get(id)).copied(),
                (&mut f.positions, &mut f.velocities),
            );
        }
    }

    /// Whether any liquid pushes bodies.
    /// The push ahead the rigid solver gives bodies in the liquid `id`
    /// through this frame (`flip_lift.rs`).
    fn lifts_for(&self, id: crate::FlipId) -> Vec<lift::Lift> {
        let Ok(lifts) = self.lifts.lock() else {
            return Vec::new();
        };
        (lifts.iter())
            .filter(|(f, _)| *f == id)
            .map(|(_, l)| *l)
            .collect()
    }

    pub fn pushes_bodies(&self) -> bool {
        (self.runs.iter()).any(|r| r.desc.push_bodies && r.desc.collide)
    }

    fn step_run(
        &self,
        run: &FlipRun,
        particles: &mut FlipFrame,
        (before, now): (&FrameState, &FrameState),
        (frame, air, values, abort): (
            i32,
            &crate::rule_fields::Fields,
            Option<&StepValues>,
            &Abort,
        ),
        afloat: &mut Afloat,
    ) {
        let mut steps = self.steps_for(run, particles);
        if !afloat.is_empty() {
            steps = steps.max(CARRY_SUBSTEPS);
        }
        let h = self.frame_seconds / steps as f32;
        for k in 0..steps {
            if abort.asked() {
                return;
            }
            let t = (k + 1) as f32 / steps as f32;
            let time = StepTime {
                frame,
                clock: &self.clock,
                t0: k as f32 / steps as f32,
                t1: t,
            };
            let had = particles.len();
            emit(&run.desc, self.seed, &time, particles);
            if !run.desc.sources.is_empty() {
                // New liquid stays out of the bodies where this step ends.
                let bodies = if run.desc.collide {
                    self.placed(run.d.dx, before, now, t)
                } else {
                    Vec::new()
                };
                keep_full(&run.desc, &run.d, self.seed, (&time, h), &bodies, particles);
            }
            if particles.band_volume > 0.0 {
                let added = (particles.len() - had) as f64;
                particles.band_volume += added * f64::from(particles.particle_volume);
            }
            let reach = self.layers_for(run, particles, h) as usize + BOX_MARGIN;
            // With bodies afloat, every body where this step has it.
            let posed = (!afloat.is_empty()).then(|| self.bodies_at(afloat, (before, now), t));
            let (before, now) = posed.as_ref().map_or((before, now), |p| (p, p));
            let walls =
                (run.desc.push_bodies && run.desc.collide && !self.sheets.is_empty()).then(|| {
                    ClothWalls::new(
                        &self.sheets,
                        &self.cloths,
                        (t - 1.0 / steps as f32) * self.frame_seconds,
                        run.d.dx,
                    )
                });
            let moment = Moment {
                before,
                now,
                frame,
                t,
                h,
                step: k,
                air,
                walls: walls.as_ref().filter(|w| !w.is_empty()),
                values,
            };
            self.step_boxes(run, particles, reach, &moment, afloat);
            afloat.move_on(h);
        }
    }

    /// One step, in a box per separate piece of liquid with `reach` voxels
    /// of air around it (`flip_islands.rs`).
    fn step_boxes(
        &self,
        run: &FlipRun,
        particles: &mut FlipFrame,
        reach: usize,
        m: &Moment,
        afloat: &mut Afloat,
    ) {
        let d = &run.d;
        let narrow = run.desc.narrow_band > 0;
        let mut windows = boxes(d, particles, narrow, reach);
        if run.desc.grow && windows.iter().map(Window::cells).sum::<usize>() > MAX_VOXELS {
            // Too big to follow: what left the domain is gone, as through
            // an open wall.
            let start = run.desc.grid().unwrap_or(run.d);
            let lost = particles.leave_outside(&start, d);
            particles.band_volume = (particles.band_volume - lost).max(0.0);
            windows = boxes(d, particles, narrow, reach);
        }
        let mut boxed = run.clone();
        if let [window] = windows.as_slice() {
            boxed.cut_to(window);
            renumber(&mut particles.interior, |c| window.box_cell(d, c));
            self.substep_afloat(&boxed, particles, &self.solids(&boxed, m), m, afloat);
            renumber(&mut particles.interior, |c| window.domain_cell(d, c));
            return;
        }
        let mut parts = Vec::with_capacity(windows.len());
        let mut next_id = particles.next_id;
        for (window, picked) in windows.iter().zip(members(d, particles, &windows)) {
            boxed.cut_to(window);
            let mut part = particles.part(&picked);
            // Particles one box adds don't take the ids of another's.
            part.next_id = next_id;
            self.substep_afloat(&boxed, &mut part, &self.solids(&boxed, m), m, afloat);
            next_id = part.next_id;
            parts.push(part);
        }
        if let Some(all) = rejoin(parts) {
            *particles = all;
        }
    }

    /// The voxels of the run's box inside a body, with its velocity.
    fn solids(&self, run: &FlipRun, m: &Moment) -> Solids {
        let d = &run.d;
        if run.desc.collide && !self.colliders.is_empty() {
            let at = At {
                colliders: &self.colliders,
                before: m.before,
                now: m.now,
                t: m.t,
            };
            let placed = self.placed(run.d.dx, m.before, m.now, m.t);
            if let Some(still) = self.still.still(&run.walls.d, &run.window, &placed, &at) {
                return self.with_matter(run, m, still.solids(&run.window));
            }
        }
        let mut solids = Solids {
            solid: vec![false; d.cells()],
            velocity: vec![[0.0; 3]; d.cells()],
            matter: Vec::new(),
        };
        if run.desc.collide && !self.colliders.is_empty() {
            mark_solids(&self.colliders, d, m.before, m.now, m.t, &mut solids);
        }
        self.with_matter(run, m, solids)
    }

    /// `solids` with the sand, snow and other material the liquid meets
    /// (`flip_matter.rs`) marked in: it moves, so the still bodies' cache
    /// never holds it.
    fn with_matter(&self, run: &FlipRun, m: &Moment, mut solids: Solids) -> Solids {
        let d = &run.d;
        if run.desc.push_bodies && run.desc.collide && self.matter.any() {
            let back = (1.0 - m.t).max(0.0) * self.frame_seconds;
            self.matter.mark(d, back, &mut solids);
        }
        solids
    }

    /// Steps for this frame: at least the domain's substeps, more when the
    /// fastest particle (plus a frame of gravity) would cross more than
    /// `cfl` voxels in one (up to the domain's `max_substeps`), or surface
    /// tension needs shorter steps.
    fn steps_for(&self, run: &FlipRun, particles: &FlipFrame) -> u32 {
        let desc = &run.desc;
        if desc.cfl <= 0.0 {
            let capillary = capillary_steps(desc, particles, self.frame_seconds) as u32;
            return capillary.clamp(desc.substeps, MAX_FLIP_SUBSTEPS);
        }
        let fastest = particles
            .velocities
            .iter()
            .chain(particles.interior.iter().map(|c| &c.velocity))
            .fold(0.0f32, |m, v| m.max(length(*v)));
        let speed = fastest + length(run.gravity) * self.frame_seconds;
        let needed = (speed * self.frame_seconds / (desc.cfl * run.d.dx)).ceil();
        if !needed.is_finite() {
            return MAX_FLIP_SUBSTEPS;
        }
        // Surface tension blows up past its own step, so the cap is only
        // on what speed asks for.
        let needed = needed.min(desc.max_substeps as f32);
        let capillary = capillary_steps(desc, particles, self.frame_seconds);
        (needed.max(capillary) as u32).clamp(desc.substeps, MAX_FLIP_SUBSTEPS)
    }

    /// How many voxels into the air a step of `h` seconds needs the
    /// velocity: as far as the fastest particle moves, and two more.
    fn layers_for(&self, run: &FlipRun, particles: &FlipFrame, h: f32) -> u32 {
        let fastest = particles
            .velocities
            .iter()
            .fold(0.0f32, |s, v| s.max(length(*v)));
        let reach = fastest * h / run.d.dx;
        if reach.is_finite() {
            (reach.ceil() as u32).clamp(1, 2 * MAX_FLIP_SUBSTEPS) + 2
        } else {
            2
        }
    }

    /// One step of `m.h` seconds with no body afloat. Returns what the
    /// tests look at.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn substep(
        &self,
        run: &FlipRun,
        particles: &mut FlipFrame,
        solids: &Solids,
        m: &Moment,
    ) -> StepReport {
        self.substep_afloat(run, particles, solids, m, &mut Afloat::default())
    }

    /// One step of `m.h` seconds, which pushes the bodies `afloat`.
    fn substep_afloat(
        &self,
        run: &FlipRun,
        particles: &mut FlipFrame,
        solids: &Solids,
        m: &Moment,
        afloat: &mut Afloat,
    ) -> StepReport {
        let d = &run.d;
        let mut placed = if run.desc.collide {
            self.placed(run.d.dx, m.before, m.now, m.t)
        } else {
            Vec::new()
        };
        // Bodies without an inside the grid can see (`flip_thin.rs`).
        let thin = ThinWalls::new(d, particles, &mut placed);
        let bulk = solids;
        let with_thin = thin.with(bulk);
        let solids = with_thin.as_ref().unwrap_or(bulk);
        // Particles from here on are new this step (reseeded, seeded under
        // the band or bridging a sheet): they take their rest layers from
        // their neighbours.
        let first_new = particles.next_id;
        let layers = self.layers_for(run, particles, m.h);
        let apic = run.desc.transfer == FlipTransfer::Apic;
        // Liquid seeded or emitted since starts without a gradient.
        if apic {
            particles.affine.resize(particles.len(), [0.0; 9]);
        } else {
            particles.affine.clear();
        }
        // The card knows no cloth and can't keep particles out of sand
        // (`flip_matter.rs`): a step that meets either runs on the CPU.
        let on_card = m.walls.is_none() && solids.matter.is_empty();
        let (mut transfer, card) = self.to_grid(d, particles, apic, on_card);
        let mut liquid = liquid_cells(d, &particles.positions, &solids.solid);
        let interior = (run.desc.narrow_band > 0).then(|| unpack(d, &particles.interior));
        if let Some(deep) = &interior {
            merge(&mut transfer, deep);
            for ((l, &deep), &solid) in liquid.iter_mut().zip(&deep.liquid).zip(&solids.solid) {
                *l |= deep && !solid;
            }
        }
        // Every face a particle samples got some of that particle's own
        // weight, so the old velocity needs no extending: faces nothing
        // reached are just zeroed.
        let mut old = transfer.vel;
        let mut old_known = transfer.known;
        extrapolate(d, &mut old, &mut old_known, 0);
        let mut vel = old.clone();
        for (axis, field) in vel.iter_mut().enumerate() {
            let dv = run.gravity[axis] * m.h;
            if dv != 0.0 {
                field.iter_mut().for_each(|v| *v += dv);
            }
        }
        // Where particles carry their own density or viscosity.
        let matter = CellMatter::of(d, particles, m.values, &run.desc);
        if !self.forces.is_empty() {
            self.add_field_forces(run, (particles, &matter), &mut vel, &liquid, m);
        }
        let mut viscous = None;
        if let Some((nu, scale)) = matter.viscous(&run.desc) {
            let grid = ViscousGrid {
                d,
                liquid: &liquid,
                solids,
                closed: run.desc.closed_walls,
                no_slip: run.desc.no_slip,
                scale: scale.as_ref(),
            };
            viscous = Some(apply_viscosity(&grid, &mut vel, nu, m.h).solved);
        }
        let deep = interior.as_ref().map(|i| i.liquid.as_slice());
        if run.desc.narrow_band > 0 && particles.band_volume <= 0.0 {
            particles.band_volume = particles.volume();
        }
        let (faces, wet, residual) = self.project(
            run,
            particles,
            &mut vel,
            (&liquid, deep),
            (solids, &bulk.solid, &thin),
            (&mut placed, afloat),
            (m.h, card.as_ref(), m.walls, &matter),
        );
        if !run.desc.sources.is_empty() {
            hold_sources(&run.desc, d, m.frame, &mut vel);
        }
        let mut known = liquid_faces(d, &wet);
        if let Some(solved) = &viscous {
            // The faces in the air beside thick liquid keep what its
            // stress gave them (`flip_viscosity.rs`).
            for (known, solved) in known.iter_mut().zip(solved) {
                for (k, &s) in known.iter_mut().zip(solved) {
                    *k |= s;
                }
            }
        }
        let free = vel.clone();
        extrapolate(d, &mut vel, &mut known, layers);
        fall_freely(&mut vel, &known, &free, &old_known);
        enforce_shut(&mut vel, &faces.open, &faces.velocity);
        // The narrow band's deep liquid changed the first grid velocity on
        // the CPU: the card needs it back for FLIP's change.
        let card = card.as_ref().map(|c| (c, interior.is_some()));
        self.move_particles(run, particles, (&vel, &old), &placed, (m.h, card, m.walls));
        if !solids.matter.is_empty() {
            crate::flip_matter::keep_out(d, solids, particles);
        }
        if let (Some(rho), Some(density)) = (&matter.particles, &matter.density) {
            let open: Vec<bool> = (wet.iter().zip(&solids.solid))
                .map(|(&w, &s)| w && !s)
                .collect();
            let mix = Mix {
                density,
                open: &open,
                gravity: run.gravity,
                h: m.h,
            };
            separate(d, &run.desc, (particles, rho), &mix);
        }
        if run.desc.reseed {
            let time = ReseedTime {
                seed: self.seed,
                frame: m.frame,
                step: m.step,
            };
            reseed(&run.desc, d, &time, particles, &vel, &solids.solid, &placed);
            if run.desc.keep_sheets {
                keep_sheets(&run.desc, d, &time, particles, &solids.solid, &placed);
            }
        }
        match &interior {
            Some(deep) => {
                let time = ReseedTime {
                    seed: self.seed,
                    frame: m.frame,
                    step: m.step,
                };
                let band = BandStep {
                    h: m.h,
                    time: &time,
                    vel: &vel,
                    start: &liquid,
                    solid: &solids.solid,
                    bodies: &placed,
                };
                update_band(&run.desc, d, particles, deep, &band);
            }
            None => particles.interior.clear(),
        }
        // Last, once the particles are settled for the step: new ones get
        // their rest layers.
        if let Some(settings) = &run.desc.rest {
            advance_rest(d, settings, particles, &vel, m.h);
            inherit_rest(d, settings, particles, first_new);
        }
        StepReport { vel, wet, residual }
    }

    /// Particle to grid (FLIP or APIC), on the graphics card when there is
    /// one and the step may use it (`flip_gpu.rs`): then the particles
    /// stay there for the step.
    fn to_grid(
        &self,
        d: &Dims,
        particles: &FlipFrame,
        apic: bool,
        on_card: bool,
    ) -> (Transfer, Resident<'_>) {
        #[cfg(not(feature = "gpu"))]
        let _ = on_card;
        #[cfg(feature = "gpu")]
        if on_card
            && let Some(gpu) = &self.gpu
            && let Some((card, transfer)) = gpu.begin(d, particles, apic)
        {
            return (transfer, Some(card));
        }
        let transfer = if apic {
            to_grid_affine(
                d,
                &particles.positions,
                &particles.velocities,
                &particles.affine,
            )
        } else {
            to_grid(d, &particles.positions, &particles.velocities)
        };
        (transfer, None)
    }

    /// The pressure projection (`flip_pressure.rs`) with the level set,
    /// the faces' open shares, the volume correction and surface tension;
    /// shut faces end with the velocity of what shuts them. The bodies
    /// `afloat` take the pressure's push and end with the velocity it
    /// leaves them.
    #[allow(clippy::too_many_arguments)]
    fn project(
        &self,
        run: &FlipRun,
        particles: &FlipFrame,
        vel: &mut Faces,
        (liquid, deep): (&[bool], Option<&[bool]>),
        (solids, bulk, thin): (&Solids, &[bool], &ThinWalls),
        (placed, afloat): (&mut [PlacedCollider], &mut Afloat),
        (h, card, walls, matter): (
            f32,
            crate::flip_level::LevelCard,
            Option<&ClothWalls>,
            &CellMatter,
        ),
    ) -> (SolidFaces, Vec<bool>, Vec<f64>) {
        let d = &run.d;
        let desc = &run.desc;
        let points = (particles.positions.as_slice(), deep);
        let mut level = liquid_level_on(d, points, liquid, desc.closed_walls, card);
        let count = particle_counts(d, &particles.positions);
        level.take_in_full(d, &count, &solids.solid, desc.particles_per_cell);
        let unknown = with_solid_neighbours(d, &level.liquid, &solids.solid);
        let mut phi = level.phi;
        let inside = -1.0e-3 * d.dx;
        for (p, (&u, &l)) in phi.iter_mut().zip(unknown.iter().zip(&level.liquid)) {
            if u && !l {
                // A solid voxel taken in with the liquid beside it.
                *p = inside;
            }
        }
        let kept = || self.still.kept(&run.walls.d, &run.window);
        let still = desc.collide.then(kept).flatten();
        let mut nodes = match still {
            Some(still) => still.nodes(d, &run.window, bulk),
            None => node_distances(d, bulk, placed),
        };
        thin.lower(&mut nodes);
        let mut faces = solid_faces_from(
            d,
            desc.closed_walls,
            (&solids.solid, &unknown),
            &solids.velocity,
            (placed, &nodes),
        );
        thin.shut(d, placed, &mut faces);
        let shut = walls.map(|w| w.shut(d, &mut faces));
        let mut targets = volume_targets(
            d,
            desc,
            &count,
            (&level.liquid, &solids.solid),
            |c| room_in(d, &nodes, c),
            h,
        );
        let films = couple::film_faces(
            d,
            afloat,
            placed,
            (&solids.solid, desc.closed_walls),
            &faces,
        );
        let floaters = couple::floaters(d, afloat, (&faces, &films), placed, &mut targets);
        if desc.narrow_band > 0 {
            hold_band_volume(d, particles, &level.liquid, h, &mut targets);
        } else {
            let cells = (&level.liquid[..], &solids.solid[..]);
            hold_deep_fill(d, desc, &count, cells, h, &mut targets);
        }
        let surface = (desc.surface_tension > 0.0).then(|| {
            let scale = desc.surface_tension * h / desc.density;
            curvature(d, &phi)
                .into_iter()
                .map(|k| k * scale)
                .collect::<Vec<f32>>()
        });
        let lightness = matter.lightness(d, &level.liquid, desc.density);
        if let Some(rho) = (matter.particles.as_deref()).filter(|r| r.len() == particles.ids.len())
        {
            let border = Border {
                liquid: &level.liquid,
                lightness: lightness.as_ref(),
                h,
            };
            push_border(d, desc, (particles, rho), &border, vel);
        }
        let boundary = LiquidBoundary {
            liquid: &unknown,
            phi: &phi,
            open: &faces.open,
            solid_velocity: &faces.velocity,
            closed: desc.closed_walls,
            surface_pressure: surface.as_deref(),
            target: Some(&targets),
            floaters: &floaters,
            card: if walls.is_some() { None } else { self.card() },
            keep: shut.as_ref().is_some_and(|s| !s.is_empty()),
            density: f64::from(desc.density),
            lightness: lightness.as_ref(),
        };
        let done = project_liquid(
            d,
            vel,
            &boundary,
            desc.pressure_iterations,
            desc.pressure_tolerance,
        );
        // Before the bodies take the push: against the velocity the
        // projection started from, as it was solved.
        let residual = if cfg!(test) && floaters.is_empty() {
            liquid_outflow(d, vel, &boundary)
        } else {
            Vec::new()
        };
        if let (Some(walls), Some(shut)) = (walls, &shut) {
            let pressed = walls.pressed(
                d,
                shut,
                &done.pressure,
                face_impulse(d.dx, f64::from(desc.density)),
            );
            if let Ok(mut all) = self.cloth_push.lock() {
                all.extend(pressed);
            }
        }
        let wet = couple::Wet {
            done: &done,
            solids,
            closed: desc.closed_walls,
            fall: vector(run.gravity) * h,
            density: f64::from(desc.density),
            films: &films,
            lifts: &self.lifts_for(desc.id),
        };
        couple::take_pressure(d, afloat, &wet, (&mut faces, placed), h);
        enforce_shut(vel, &faces.open, &faces.velocity);
        (faces, level.liquid, residual)
    }

    /// Grid to particle (FLIP/PIC), advection, bodies and walls, through
    /// the projected velocity and the one before (`grid`); on the step's
    /// `card` when there is one (with whether the velocity before changed
    /// since it went up).
    fn move_particles(
        &self,
        run: &FlipRun,
        particles: &mut FlipFrame,
        grid: (&Faces, &Faces),
        placed: &[PlacedCollider],
        (h, card, walls): (f32, Option<(&CardStepOf, bool)>, Option<&ClothWalls>),
    ) {
        let apic = run.desc.transfer == FlipTransfer::Apic;
        let moved = match move_on_card(run, particles, grid, placed, (h, card)) {
            Some(moved) => moved,
            None => par_map(particles.len(), |i| {
                move_one(run, particles, i, grid, placed, (h, walls))
            }),
        };
        let mut keep = Vec::with_capacity(moved.len());
        for (i, (p, v, a, k)) in moved.into_iter().enumerate() {
            particles.positions[i] = p;
            particles.velocities[i] = v;
            if apic {
                particles.affine[i] = a;
            }
            keep.push(k);
        }
        if keep.iter().any(|k| !k) {
            if particles.band_volume > 0.0 {
                // Liquid that left through an open wall is gone for good.
                let lost = keep.iter().filter(|k| !**k).count() as f64;
                particles.band_volume -= lost * f64::from(particles.particle_volume);
            }
            particles.retain(&keep);
        }
    }

    /// The setup's force fields on each liquid voxel's water; each face
    /// gets the mean of the liquid voxels on either side.
    /// A force with Scale by Value pushes each voxel by the mean of that
    /// value over its particles (`flip_step_values.rs`).
    fn add_field_forces(
        &self,
        run: &FlipRun,
        (particles, matter): (&FlipFrame, &CellMatter),
        vel: &mut Faces,
        liquid: &[bool],
        m: &Moment,
    ) {
        let d = &run.d;
        let centres = centre_velocities(d, vel);
        // A force in newtons acts on a voxel's worth of the liquid.
        let mass = run.desc.density * d.dx * d.dx * d.dx;
        let mut cells = Vec::new();
        let mut probes = Vec::new();
        for k in 0..d.n[2] {
            for j in 0..d.n[1] {
                for i in 0..d.n[0] {
                    let c = d.cell(i, j, k);
                    if !liquid[c] {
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
                        mass: matter
                            .density
                            .as_ref()
                            .map_or(mass, |rho| mass * rho[c] / run.desc.density),
                    });
                }
            }
        }
        let names = self.forces.value_names();
        let shares = (!names.is_empty()).then(|| {
            let none = StepValues::new(&[], &NO_VALUES, &run.desc.values);
            let values = m.values.unwrap_or(&none);
            values.cell_means(d, particles, &cells, &names, crate::forces::share_of)
        });
        let pushes =
            self.forces
                .pushes_on_points(&probes, (shares.as_ref(), m.air), m.frame, m.t, m.h);
        let mut dv = vec![[0.0f32; 3]; d.cells()];
        for (&c, push) in cells.iter().zip(&pushes) {
            dv[c] = push.linear;
        }
        for (axis, field) in vel.iter_mut().enumerate() {
            for_each_face(d, axis, |face, lower, upper| {
                let (sum, count) = [lower, upper]
                    .into_iter()
                    .flatten()
                    .filter(|&c| liquid[c])
                    .fold((0.0, 0.0), |(s, n), c| (s + dv[c][axis], n + 1.0));
                if count > 0.0 {
                    field[face] += sum / count;
                }
            });
        }
    }
}

/// A particle's new position, velocity and gradient, and whether it
/// stays.
type MovedParticle = ([f32; 3], [f32; 3], [f32; 9], bool);

/// How far from a body, in voxels, the card's hops count as near it: a
/// particle that came this close moves again on the CPU.
#[cfg(feature = "gpu")]
const BODY_REACH: f32 = 0.05;

/// Whether the box from `lo` to `hi`, grown by `margin`, meets a body's.
#[cfg(feature = "gpu")]
fn near(body: &PlacedCollider, lo: [f32; 3], hi: [f32; 3], margin: f32) -> bool {
    let (bl, bh) = (body.aabb.mins, body.aabb.maxs);
    let (bl, bh) = ([bl.x, bl.y, bl.z], [bh.x, bh.y, bh.z]);
    (0..3).all(|a| hi[a] + margin >= bl[a] && lo[a] - margin <= bh[a])
}

/// The step on the card, when the liquid runs there (`flip_gpu.rs`).
#[cfg(feature = "gpu")]
type CardStepOf<'a> = crate::flip_gpu::CardStep<'a>;
#[cfg(not(feature = "gpu"))]
type CardStepOf<'a> = crate::flip_level::NoCard<'a>;
/// A step's card, if it began on one.
type Resident<'a> = Option<CardStepOf<'a>>;

/// [`FlipWorld::move_particles`]' moves with the grid part on the step's
/// card: a particle whose hops came near a body moves again on the CPU,
/// exactly as without a card; the others only meet the walls. `None`
/// without a card or when it can't.
#[cfg(feature = "gpu")]
fn move_on_card(
    run: &FlipRun,
    particles: &FlipFrame,
    grid: (&Faces, &Faces),
    placed: &[PlacedCollider],
    (h, card): (f32, Option<(&CardStepOf, bool)>),
) -> Option<Vec<MovedParticle>> {
    let (card, old_changed) = card?;
    if card.len() != particles.len() {
        return None;
    }
    let desc = &run.desc;
    let advance = crate::flip_gpu::Advance {
        ratio: desc.flip_ratio,
        apic: desc.transfer == FlipTransfer::Apic,
        h,
        cfl: desc.cfl,
    };
    let old = old_changed.then_some(grid.1);
    let moved = card.advance(grid.0, old, advance)?;
    // A thin body may have swept over a particle and on.
    let margins: Vec<f32> = (placed.iter())
        .map(|b| BODY_REACH * run.d.dx + if b.thin { b.travel(h) } else { 0.0 })
        .collect();
    Some(par_map(particles.len(), |i| {
        let m = &moved[i];
        if (placed.iter().zip(&margins)).any(|(b, &margin)| near(b, m.lo, m.hi, margin)) {
            return move_one(run, particles, i, grid, placed, (h, None));
        }
        let (mut p, mut v) = (m.position, m.velocity);
        let keep = hold_in(&run.walls.d, run.walls.closed, &mut p, &mut v)
            && p.iter().chain(&v).chain(&m.affine).all(|x| x.is_finite());
        // A wall changed the velocity: its gradient no longer describes
        // the particle's neighbourhood.
        let affine = if v == m.velocity { m.affine } else { [0.0; 9] };
        (p, v, affine, keep)
    }))
}

/// Without the `gpu` feature the CPU always moves the particles.
#[cfg(not(feature = "gpu"))]
fn move_on_card(
    _: &FlipRun,
    _: &FlipFrame,
    _: (&Faces, &Faces),
    _: &[PlacedCollider],
    _: (f32, Option<(&CardStepOf, bool)>),
) -> Option<Vec<MovedParticle>> {
    None
}

/// Grid to particle (FLIP/PIC or APIC) for particle `i` through the
/// projected velocity and the one before (`vel`, `old`), its hops, the
/// bodies and the walls.
fn move_one(
    run: &FlipRun,
    particles: &FlipFrame,
    i: usize,
    (vel, old): (&Faces, &Faces),
    placed: &[PlacedCollider],
    (h, walls): (f32, Option<&ClothWalls>),
) -> MovedParticle {
    let d = &run.d;
    let desc = &run.desc;
    let ratio = desc.flip_ratio;
    let apic = desc.transfer == FlipTransfer::Apic;
    let p = particles.positions[i];
    let v = particles.velocities[i];
    let g = grid_point(d, p);
    let pic = velocity_at(d, vel, g);
    let mut affine = if apic { affine_at(d, vel, g) } else { [0.0; 9] };
    let mut v: [f32; 3] = if apic {
        pic
    } else {
        let before = velocity_at(d, old, g);
        [0, 1, 2].map(|a| ratio * (v[a] + pic[a] - before[a]) + (1.0 - ratio) * pic[a])
    };
    // A particle the step would carry further than the CFL number (the
    // frame's steps were capped, or the projection sped it up) goes in
    // shorter hops through the same velocity, meeting the bodies after
    // each, so it can't skip a thin one.
    let hops = hops_for(length(pic) * h, desc.cfl * d.dx);
    let hop = h / hops as f32;
    let mut p = p;
    let mut room = true;
    let thin = placed.iter().any(|b| b.thin);
    for n in 0..hops {
        let k1 = if n == 0 {
            pic
        } else {
            velocity_at(d, vel, grid_point(d, p))
        };
        let mid = [0, 1, 2].map(|a| p[a] + 0.5 * hop * k1[a]);
        let k2 = velocity_at(d, vel, grid_point(d, mid));
        let from = p;
        p = [0, 1, 2].map(|a| p[a] + hop * k2[a]);
        room = keep_out(placed, desc.no_slip, d.dx, from, &mut p, &mut v);
        if let Some(walls) = walls {
            walls.stop(from, &mut p, &mut v, hop);
        }
        if thin {
            // The bodies stand where the step takes them from the first
            // hop on.
            let (mut from, mut moved) = (from, if n == 0 { h } else { 0.0 });
            for _ in 0..WALL_ROUNDS {
                stay_on_side(placed, (d.dx, moved), from, &mut p, |body, at, normal| {
                    stop(body, desc.no_slip, at, normal, &mut v);
                });
                // Put back by a wall beside a slope it can land under it.
                (from, moved) = (p, 0.0);
                hold_in(&run.walls.d, run.walls.closed, &mut p, &mut v);
                if p == from {
                    break;
                }
            }
        }
    }
    // A particle squeezed between two bodies that has no room outside
    // them goes, like the liquid pressed out of the gap.
    let keep = room
        && hold_in(&run.walls.d, run.walls.closed, &mut p, &mut v)
        && p.iter().chain(&v).chain(&affine).all(|x| x.is_finite());
    if v != pic {
        // A body or wall changed the velocity: its gradient no longer
        // describes the particle's neighbourhood.
        affine = [0.0; 9];
    }
    (p, v, affine, keep)
}

/// Every particle of `particles` moved through `grid` as a step of `h`
/// would, with no bodies, in a domain of `desc`; for the graphics card's
/// tests.
#[cfg(all(test, feature = "gpu"))]
pub(crate) fn move_alone(
    desc: &FlipDesc,
    particles: &FlipFrame,
    grid: (&Faces, &Faces),
    h: f32,
) -> Vec<MovedParticle> {
    let d = desc.lattice().expect("a good grid");
    let walls = Walls {
        d,
        closed: desc.closed_walls,
    };
    let run = FlipRun {
        desc: desc.clone(),
        d,
        walls,
        gravity: [0.0; 3],
        window: Window::whole(&d),
    };
    par_map(particles.len(), |i| {
        move_one(&run, particles, i, grid, &[], (h, None))
    })
}

/// A lone drop too small to count as liquid (`flip_level.rs`), out of the
/// liquid's reach, keeps the velocity it had with gravity added (`free`,
/// on the faces `had` it reached): nothing presses on it. With the zero of
/// an unknown face it stopped dead in the air and hung there for good.
fn fall_freely(vel: &mut Faces, known: &[Vec<bool>; 3], free: &Faces, had: &[Vec<bool>; 3]) {
    for a in 0..3 {
        for (f, v) in vel[a].iter_mut().enumerate() {
            if !known[a][f] && had[a][f] {
                *v = free[a][f];
            }
        }
    }
}

/// Gives the deep liquid's voxels their numbers in another box.
fn renumber(cells: &mut [InteriorCell], number: impl Fn(usize) -> usize) {
    for c in cells {
        c.cell = number(c.cell as usize) as u32;
    }
}

/// Steps a frame needs so surface tension stays stable: a step no longer
/// than the shortest capillary wave's period allows, √(ρ Δx³ / (2π σ))
/// (Brackbill, Kothe and Zemach 1992). Between two parts of the liquid
/// the wave carries the mean of their densities; half the liquid's own
/// stands for it (a light part of almost nothing in the liquid). The
/// interface tension counts only while `particles` differ in density.
fn capillary_steps(desc: &FlipDesc, particles: &FlipFrame, frame_seconds: f32) -> f32 {
    let dx = desc.voxel_size;
    let limit = |rho: f32, sigma: f32| {
        (sigma > 0.0).then(|| (rho * dx * dx * dx / (std::f32::consts::TAU * sigma)).sqrt())
    };
    let surface = limit(desc.density, desc.surface_tension);
    let parts = desc.interface_tension > 0.0 && densities_differ(desc, particles);
    let interface = parts
        .then(|| limit(0.5 * desc.density, desc.interface_tension))
        .flatten();
    match surface.into_iter().chain(interface).reduce(f32::min) {
        Some(limit) => (frame_seconds / limit).ceil(),
        None => 0.0,
    }
}

/// Whether `particles` carry more than one density (a value of 0 or less
/// is the liquid's own).
fn densities_differ(desc: &FlipDesc, particles: &FlipFrame) -> bool {
    let Some(rho) = particles.values.get(crate::values::DENSITY) else {
        return false;
    };
    let own = |r: f32| {
        if r > 0.0 && r.is_finite() {
            r
        } else {
            desc.density
        }
    };
    let mut all = rho.iter().map(|&r| own(r));
    let first = all.next();
    first.is_some_and(|f| all.any(|r| r != f))
}

fn length(v: [f32; 3]) -> f32 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

/// Hops for a particle that moves `distance` metres in a step, none longer
/// than `longest` (0 is no limit: fixed substeps).
fn hops_for(distance: f32, longest: f32) -> u32 {
    if longest <= 0.0 || distance <= longest {
        return 1;
    }
    let hops = (distance / longest).ceil();
    if hops.is_finite() {
        (hops as u32).clamp(1, MAX_HOPS)
    } else {
        1
    }
}

/// Rounds of pushing a particle that started inside a body out of the
/// bodies one after another: where two meet, the way out of one can lead
/// into the other.
const PUSH_ROUNDS: usize = 3;

/// Rounds of keeping a particle on its side of the thin bodies and inside
/// the walls: where a slope meets a wall one can lead past the other.
const WALL_ROUNDS: usize = 4;

/// Keeps a particle out of the bodies after a hop from `from`. Mostly it
/// goes to the nearest surface, as before. When that way out leads to a
/// thin body's far side, or into a second body where two meet (a wall's
/// foot on the floor), it goes back to where the hop entered instead. One
/// that started inside (a body came over it) and finds no way out goes:
/// it had no room. Whether it stays.
fn keep_out(
    bodies: &[PlacedCollider],
    no_slip: bool,
    dx: f32,
    from: [f32; 3],
    p: &mut [f32; 3],
    v: &mut [f32; 3],
) -> bool {
    if !bodies.iter().any(|b| b.contains(*p)) {
        return true;
    }
    let back = vector(from) - vector(*p);
    let (mut q, mut w) = (*p, *v);
    let mut same_side = true;
    for body in bodies {
        if let Some(normal) = push_out(body, no_slip, dx, &mut q, &mut w) {
            same_side &= normal.dot(back) >= 0.0;
        }
    }
    if same_side && !bodies.iter().any(|b| b.contains(q)) {
        (*p, *v) = (q, w);
        return true;
    }
    if let Some((body, at, normal)) = entry(bodies, from, *p) {
        *p = array(at + normal * (SURFACE_MARGIN * dx));
        stop(body, no_slip, at, normal, v);
        return true;
    }
    (*p, *v) = (q, w);
    for _ in 1..PUSH_ROUNDS {
        if !bodies.iter().any(|b| b.contains(*p)) {
            return true;
        }
        for body in bodies {
            push_out(body, no_slip, dx, p, v);
        }
    }
    !bodies.iter().any(|b| b.contains(*p))
}

/// Where the straight way from `from` to `to` first enters a body: that
/// body, the point and the body's outward normal there. `None` when `from`
/// is inside one already.
fn entry<'b, 'a>(
    bodies: &'b [PlacedCollider<'a>],
    from: [f32; 3],
    to: [f32; 3],
) -> Option<(&'b PlacedCollider<'a>, Vector, Vector)> {
    let ray = Ray::new(vector(from), vector(to) - vector(from));
    let lo = [0, 1, 2].map(|a| from[a].min(to[a]));
    let hi = [0, 1, 2].map(|a| from[a].max(to[a]));
    let mut first: Option<(&PlacedCollider, f32, Vector)> = None;
    for b in bodies {
        let (bl, bh) = (b.aabb.mins, b.aabb.maxs);
        if hi[0] < bl.x
            || hi[1] < bl.y
            || hi[2] < bl.z
            || lo[0] > bh.x
            || lo[1] > bh.y
            || lo[2] > bh.z
        {
            continue;
        }
        let Some(hit) = (b.collider.shape).cast_ray_and_get_normal(&b.pose, &ray, 1.0, true) else {
            continue;
        };
        if hit.time_of_impact <= 0.0 {
            return None;
        }
        if first.is_none_or(|f| hit.time_of_impact < f.1) {
            first = Some((b, hit.time_of_impact, hit.normal));
        }
    }
    let (body, t, normal) = first?;
    (normal.length() > f32::EPSILON).then(|| (body, ray.point_at(t), normal.normalize()))
}

/// Moves a particle inside a body out to its surface and takes away its
/// velocity into the body; the way out it took, if it was inside.
fn push_out(
    body: &PlacedCollider,
    no_slip: bool,
    dx: f32,
    p: &mut [f32; 3],
    v: &mut [f32; 3],
) -> Option<Vector> {
    let (lo, hi) = (body.aabb.mins, body.aabb.maxs);
    let x = vector(*p);
    if x.x < lo.x || x.y < lo.y || x.z < lo.z || x.x > hi.x || x.y > hi.y || x.z > hi.z {
        return None;
    }
    let proj = body.collider.shape.project_point(&body.pose, x, false);
    if !proj.is_inside {
        return None;
    }
    let out = proj.point - x;
    let depth = out.length();
    if depth <= f32::EPSILON {
        return None;
    }
    let normal = out / depth;
    *p = array(proj.point + normal * (SURFACE_MARGIN * dx));
    stop(body, no_slip, x, normal, v);
    Some(normal)
}

/// Takes away a particle's velocity into a body at `at` (relative to the
/// body's own there), and along it too for no-slip.
fn stop(body: &PlacedCollider, no_slip: bool, at: Vector, normal: Vector, v: &mut [f32; 3]) {
    let body_v: Vector = body.linear + body.angular.cross(at - body.centre);
    let mut rel = vector(*v) - body_v;
    let into = rel.dot(normal);
    if into < 0.0 {
        rel -= normal * into;
    }
    if no_slip {
        rel = normal * rel.dot(normal).max(0.0);
    }
    *v = array(body_v + rel);
}

/// Holds a particle inside the closed walls (no velocity out through
/// them); `false` when it left through an open one.
fn hold_in(d: &Dims, closed: [bool; 6], p: &mut [f32; 3], v: &mut [f32; 3]) -> bool {
    for a in 0..3 {
        let lo = d.origin[a];
        let hi = d.origin[a] + d.n[a] as f32 * d.dx;
        let margin = WALL_MARGIN * d.dx;
        if p[a] < lo + margin {
            if !closed[2 * a] {
                if p[a] < lo {
                    return false;
                }
            } else {
                p[a] = lo + margin;
                v[a] = v[a].max(0.0);
            }
        }
        if p[a] > hi - margin {
            if !closed[2 * a + 1] {
                if p[a] > hi {
                    return false;
                }
            } else {
                p[a] = hi - margin;
                v[a] = v[a].min(0.0);
            }
        }
    }
    true
}

/// Rest layers for particles that have none yet (new ones, or all when
/// the layer count changed), then one step of every particle's layers
/// with the grid's velocity gradient where it now is (`rest.rs`).
fn advance_rest(d: &Dims, settings: &RestLayers, particles: &mut FlipFrame, vel: &Faces, h: f32) {
    let layers = settings.layers as usize;
    let have = particles.rest.len();
    if !have.is_multiple_of(layers) || have / layers > particles.len() {
        particles.rest.clear();
        particles.rest_distortion.clear();
    }
    for i in particles.rest.len() / layers..particles.len() {
        let p = particles.positions[i];
        rest::start(
            settings,
            p,
            &mut particles.rest,
            &mut particles.rest_distortion,
        );
    }
    let gradients = par_map(particles.len(), |i| {
        affine_at(d, vel, grid_point(d, particles.positions[i]))
    });
    for (i, c) in gradients.iter().enumerate() {
        let span = i * layers..(i + 1) * layers;
        rest::advance(
            settings,
            &mut particles.rest[span.clone()],
            &mut particles.rest_distortion[span],
            particles.positions[i],
            c,
            h,
        );
    }
}

/// How much of a narrow band's volume error one step corrects: the
/// particles in the band and the carried deep region each drift a little
/// (Ferstl et al. 2016 note it too), and nothing else holds the sum.
/// Tuned on the deep dam test: 0.05 was too slow to catch the drift, 0.5
/// overshoots and swings.
const BAND_VOLUME_RATE: f64 = 0.2;
/// The most a voxel's outflow target is moved by it, in voxels a step.
const MAX_BAND_PUSH: f32 = 0.05;

/// Adds to every liquid voxel's outflow target an even share of what it
/// takes to bring the narrow band's volume ([`FlipFrame::volume`]) a step
/// back towards what it should hold ([`FlipFrame::band_volume`]).
fn hold_band_volume(d: &Dims, particles: &FlipFrame, liquid: &[bool], h: f32, targets: &mut [f32]) {
    let cells = liquid.iter().filter(|&&l| l).count();
    if particles.band_volume <= 0.0 || cells == 0 || h <= 0.0 {
        return;
    }
    let error = particles.volume() - particles.band_volume;
    let area = f64::from(d.dx).powi(2);
    let push = (-BAND_VOLUME_RATE * error / (cells as f64 * area * f64::from(h))) as f32;
    let limit = MAX_BAND_PUSH * d.dx / h;
    let push = push.clamp(-limit, limit);
    for (t, &l) in targets.iter_mut().zip(liquid) {
        if l {
            *t += push;
        }
    }
}

/// Gives the particles with ids from `first_new` on the rest layers of the
/// nearest older particle within a voxel: each layer's offset from rest
/// and its distortion, so the texture runs on across them instead of
/// starting afresh there. (The nearest, not a blend: layers near their
/// limit wrap round, and a blend of a just-anchored and an about-to-be
/// layer would mean nothing.) A new particle with no older one near keeps
/// its fresh layers.
pub(crate) fn inherit_rest(
    d: &Dims,
    settings: &RestLayers,
    particles: &mut FlipFrame,
    first_new: u64,
) {
    let layers = settings.layers as usize;
    if particles.rest.len() != layers * particles.len()
        || !particles.ids.iter().any(|&id| id >= first_new)
    {
        return;
    }
    let mut buckets: std::collections::HashMap<usize, Vec<usize>> = Default::default();
    for (i, p) in particles.positions.iter().enumerate() {
        if particles.ids[i] < first_new {
            buckets.entry(cell_of(d, *p)).or_default().push(i);
        }
    }
    let pos = &particles.positions;
    let pairs: Vec<(usize, usize)> = (0..particles.len())
        .filter(|&i| particles.ids[i] >= first_new)
        .filter_map(|i| {
            let p = pos[i];
            neighbours(d, &buckets, p)
                .map(|j| (length([0, 1, 2].map(|a| pos[j][a] - p[a])), j))
                .filter(|&(r, _)| r < d.dx)
                .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
                .map(|(_, j)| (i, j))
        })
        .collect();
    for (i, j) in pairs {
        for l in 0..layers {
            let (new, old) = (i * layers + l, j * layers + l);
            let offset = [0, 1, 2].map(|a| particles.rest[old][a] - pos[j][a]);
            particles.rest[new] = [0, 1, 2].map(|a| pos[i][a] + offset[a]);
            particles.rest_distortion[new] = particles.rest_distortion[old];
        }
    }
}

/// The older particles in the 27 voxels around `p`.
fn neighbours<'a>(
    d: &'a Dims,
    buckets: &'a std::collections::HashMap<usize, Vec<usize>>,
    p: [f32; 3],
) -> impl Iterator<Item = usize> + 'a {
    let g = grid_point(d, p);
    let ijk = [0, 1, 2].map(|a| (g[a].floor() as i64).clamp(0, d.n[a] as i64 - 1));
    (0..27).flat_map(move |k| {
        let m = [k % 3, (k / 3) % 3, k / 9].map(|o| o as i64 - 1);
        let at = [0, 1, 2].map(|a| ijk[a] + m[a]);
        let inside = (0..3).all(|a| at[a] >= 0 && at[a] < d.n[a] as i64);
        let cell = inside.then(|| d.cell(at[0] as usize, at[1] as usize, at[2] as usize));
        cell.and_then(|c| buckets.get(&c))
            .into_iter()
            .flatten()
            .copied()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rapier3d::geometry::SharedShape;
    use rapier3d::math::Pose as RPose;

    /// A box of half size `half` around `at`, standing still.
    fn wall(at: [f32; 3], half: [f32; 3]) -> SmokeCollider {
        SmokeCollider {
            body: BodyId(1),
            shape: SharedShape::cuboid(half[0], half[1], half[2]),
            offset: RPose::from_parts(vector(at), Default::default()),
        }
    }

    fn placed(c: &SmokeCollider) -> PlacedCollider<'_> {
        PlacedCollider {
            collider: c,
            pose: c.offset,
            aabb: c.shape.compute_aabb(&c.offset),
            centre: c.offset.translation,
            linear: Vector::ZERO,
            angular: Vector::ZERO,
            thin: false,
            votes: None,
        }
    }

    /// A hop that ends past the middle of a thin wall goes back to the side
    /// it came from (the nearest surface would be the far one), and stops
    /// moving into the wall.
    #[test]
    fn a_hop_into_a_thin_wall_goes_back_where_it_entered() {
        let c = wall([0.0; 3], [0.05, 1.0, 1.0]);
        let bodies = [placed(&c)];
        let (mut p, mut v) = ([0.03, 0.2, 0.0], [3.0, 0.5, 0.0]);
        assert!(keep_out(
            &bodies,
            false,
            0.05,
            [-0.12, 0.2, 0.0],
            &mut p,
            &mut v
        ));
        assert!(p[0] < -0.05 && p[0] > -0.051, "{p:?}");
        assert_eq!(v, [0.0, 0.5, 0.0]);
    }

    /// Pushed out of one body into another that touches it (a wall's foot
    /// on the floor) and back, a particle that started inside goes; one
    /// nearer a free side gets out there.
    #[test]
    fn a_particle_with_no_room_between_two_bodies_goes() {
        let floor = wall([0.0, -0.5, 0.0], [2.0, 0.5, 2.0]);
        let block = wall([0.0, 0.5, 0.0], [0.5, 0.5, 0.5]);
        let bodies = [placed(&floor), placed(&block)];
        // Inside the block a hair above the floor, and it started there.
        let (mut p, mut v) = ([0.0, 0.001, 0.0], [0.0; 3]);
        assert!(!keep_out(&bodies, false, 0.05, p, &mut p, &mut v));
        // Nearer the block's side it gets out that way.
        let (mut p, mut v) = ([0.49, 0.2, 0.0], [0.0; 3]);
        assert!(keep_out(&bodies, false, 0.05, p, &mut p, &mut v));
        assert!(p[0] > 0.5, "{p:?}");
    }
}
