//! Steps a setup's shallow water domains (`shallow.rs`) through a frame:
//! sources, rain and soaking, the bodies standing in the water, and the
//! grid's steps (`shallow_grid.rs`), as many as the fastest wave needs.

use rapier3d::math::Pose as RPose;

use crate::abort::Abort;
use crate::carry::Afloat;
use crate::error::Result;
use crate::mpm_world::{Mover, Pushed};
use crate::particle_world::blend;
use crate::rapier_solver::rapier_pose;
use crate::results::{BodyState, FrameState};
use crate::setup::{BodyId, BodyKind, SimSetup, Vec3};
use crate::shallow::{ShallowDesc, ShallowFrame, ShallowSource};
use crate::shallow_bed::{Column, WaterCollider, centre, colliders, columns};
use crate::shallow_grid::{DRY, Dims, Params, longest_step, step};
use crate::shape_cache::ShapeCache;

/// How much higher than the water it overlaps a body pushes the surface,
/// before it is fully under. 1 would leave half of what is under the
/// surface of a body inside it as water; higher holds more out but makes
/// waves under bodies faster (and steps shorter).
pub(crate) const LIFT_STIFFNESS: f32 = 3.0;

/// The Froude numbers (flow speed over wave speed) from which water makes
/// any foam and all of it: 1 is where flow turns from calm to shooting.
const FOAM_FROUDE: [f32; 2] = [1.0, 2.0];
/// Water thinner than this, metres, makes no foam (a film running down a
/// wall is fast for its depth but has nothing to froth).
const FOAM_DEPTH: f32 = 0.005;

/// One domain with what stays the same through a run.
pub(crate) struct ShallowRun {
    pub desc: ShallowDesc,
    pub d: Dims,
    pub corner: [f32; 2],
    /// The ground's height per cell, now.
    pub bed: Vec<f32>,
    /// The ground of the static bodies, and the kinematic ground bodies
    /// that move it (`move_ground`).
    pub still_bed: Vec<f32>,
    pub moving: Vec<WaterCollider>,
    /// The colliders that stand in the water.
    pub standing: Vec<WaterCollider>,
    pub params: Params,
}

pub(crate) struct ShallowWorld {
    pub runs: Vec<ShallowRun>,
    /// The setup's gravity, m/s², for waking bodies.
    gravity: f32,
    /// Simulated seconds of the step being taken: set before each step
    /// (slow motion included).
    pub frame_seconds: f32,
}

/// A body as it is at a moment of a step: its pose and velocity.
#[derive(Clone, Copy)]
pub(crate) struct Posed {
    pub pose: RPose,
    pub state: BodyState,
}

impl ShallowWorld {
    /// `None` when `descs` is empty.
    pub fn new(
        descs: &[ShallowDesc],
        setup: &SimSetup,
        shapes: &mut ShapeCache,
    ) -> Result<Option<ShallowWorld>> {
        if descs.is_empty() {
            return Ok(None);
        }
        let gravity = -setup.settings.gravity[1];
        let mut runs: Vec<ShallowRun> = descs
            .iter()
            .map(|desc| {
                let (nx, nz) = desc.cells();
                let d = Dims {
                    nx,
                    nz,
                    dx: desc.cell_size,
                };
                let corner = [desc.min[0], desc.min[2]];
                let (ground, standing) = colliders(desc, setup, shapes);
                let (moving, still): (Vec<_>, Vec<_>) = ground
                    .into_iter()
                    .partition(|c| c.kind == BodyKind::Kinematic);
                let still_bed = crate::shallow_bed::bed(desc, d, corner, setup, &still);
                let mut bed = still_bed.clone();
                lay(
                    &mut bed,
                    &crate::shallow_bed::bed(desc, d, corner, setup, &moving),
                );
                ShallowRun {
                    params: Params {
                        gravity: gravity * desc.gravity_scale,
                        roughness: desc.roughness,
                        open: desc.open_sides,
                    },
                    desc: desc.clone(),
                    d,
                    corner,
                    bed,
                    still_bed,
                    moving,
                    standing,
                }
            })
            .collect();
        runs.sort_by_key(|r| r.desc.id);
        Ok(Some(ShallowWorld {
            runs,
            gravity,
            frame_seconds: setup.settings.frame_rate.frame_seconds() as f32,
        }))
    }

    /// Whether any domain pushes bodies back.
    pub fn pushes_bodies(&self) -> bool {
        self.runs
            .iter()
            .any(|r| r.desc.push_bodies && !r.standing.is_empty())
    }

    /// Every domain at the start frame: its fills, the bodies where they
    /// start.
    pub fn start(&self, bodies: &FrameState) -> Vec<ShallowFrame> {
        self.runs
            .iter()
            .map(|run| {
                let mut f = run.filled();
                let posed = posed_now(bodies);
                let cols = run.columns(&posed);
                let lift = run.lift(&f.depth, &cols);
                f.surface = (0..run.d.cells())
                    .map(|c| run.bed[c] + f.depth[c] + lift[c])
                    .collect();
                f.lift = lift;
                f
            })
            .collect()
    }

    /// Steps every domain from the frame before into `frame`. `before` and
    /// `now` are the bodies at those frames, `movers` the dynamic bodies as
    /// the rigid solver left them. Returns how far the water pushed them,
    /// to be done in order. Told to give up by `abort`, it leaves between
    /// two steps with the state part-way.
    pub fn step(
        &mut self,
        state: &mut [ShallowFrame],
        (before, now): (&FrameState, &FrameState),
        mut movers: Vec<Mover>,
        frame: i32,
        abort: &Abort,
    ) -> Vec<Pushed> {
        for run in &mut self.runs {
            run.move_ground(now);
        }
        let mut pushes = Vec::new();
        let mut now = std::borrow::Cow::Borrowed(now);
        for (run, f) in self.runs.iter().zip(state.iter_mut()) {
            let mut afloat = self.carry(run, (before, &now), &movers);
            if !self.step_run(run, f, (before, &now), &mut afloat, frame, abort) {
                return pushes;
            }
            if afloat.is_empty() {
                continue;
            }
            let gravity = self.gravity;
            let seconds = self.frame_seconds;
            let wakes = |m: &Mover| crate::mpm_world::couple::wake_impulse(m, gravity, seconds);
            let pushed = crate::mpm_world::couple::pushes(&afloat.carried, &movers, wakes);
            if !pushed.is_empty() {
                crate::mpm_world::couple::move_on(&pushed, &mut movers, now.to_mut());
                pushes.extend(pushed);
            }
        }
        pushes
    }

    /// One domain through the frame; `false` when told to give up.
    fn step_run(
        &self,
        run: &ShallowRun,
        f: &mut ShallowFrame,
        (before, now): (&FrameState, &FrameState),
        afloat: &mut Afloat,
        frame: i32,
        abort: &Abort,
    ) -> bool {
        let seconds = self.frame_seconds;
        if seconds <= 0.0 {
            return true;
        }
        let shortest = seconds / run.desc.max_substeps as f32;
        let stiffness = if run.standing.is_empty() {
            1.0
        } else {
            1.0 + LIFT_STIFFNESS
        };
        let mut t = 0.0f32;
        while t < seconds {
            if abort.asked() {
                return false;
            }
            let longest = longest_step(&run.params, run.d, f, run.desc.cfl, stiffness);
            let dt = longest.max(shortest).min(seconds - t);
            // A last sliver is taken with the step before.
            let dt = if seconds - t - dt < 1.0e-3 * seconds {
                seconds - t
            } else {
                dt
            };
            let t1 = (t + dt) / seconds;
            let posed = if afloat.is_empty() {
                posed_between(before, now, t1)
            } else {
                posed_now(&afloat.bodies_at((before, now), t1, seconds))
            };
            run.bring_in(f, (frame, &posed), dt);
            let cols = run.columns(&posed);
            let lift = |depth: &[f32]| run.lift(depth, &cols);
            step(&run.params, run.d, (&run.bed, &lift), f, dt);
            crate::shallow_bodies::meet(run, f, (&posed, &cols), afloat, dt);
            if !afloat.is_empty() {
                afloat.move_on(dt);
            }
            t += dt;
        }
        run.make_foam(f, seconds);
        true
    }

    /// The movers `run`'s water may reach this frame, when it pushes
    /// bodies.
    fn carry(
        &self,
        run: &ShallowRun,
        (before, now): (&FrameState, &FrameState),
        movers: &[Mover],
    ) -> Afloat {
        if !run.desc.push_bodies || movers.is_empty() {
            return Afloat::default();
        }
        let seconds = self.frame_seconds;
        let carried = movers
            .iter()
            .filter(|m| run.standing.iter().any(|c| m.members.contains(&c.body)))
            .filter_map(|m| {
                let wakes_at = crate::mpm_world::couple::wake_impulse(m, self.gravity, seconds);
                crate::mpm_world::couple::Carried::begin(
                    m.clone(),
                    (before, now),
                    seconds,
                    wakes_at,
                )
            })
            .collect();
        Afloat::new(carried)
    }
}

/// Every body where `now` has it.
/// `bed` raised to `other` wherever that is higher.
fn lay(bed: &mut [f32], other: &[f32]) {
    for (b, &o) in bed.iter_mut().zip(other) {
        *b = b.max(o);
    }
}

impl ShallowRun {
    /// The ground with its kinematic bodies where they are `now`; the
    /// water over it keeps its depth, so it rides a rising floor.
    fn move_ground(&mut self, now: &FrameState) {
        if self.moving.is_empty() {
            return;
        }
        let pose_of = |id: BodyId| now.body(id).map(|b| b.pose);
        let moved =
            crate::shallow_bed::bed_at(&self.desc, (self.d, self.corner), &self.moving, pose_of);
        self.bed.clone_from(&self.still_bed);
        lay(&mut self.bed, &moved);
    }
}

/// Where source `s` is in `frame`: on its body as `posed` has it, else
/// along its track.
fn source_centre(s: &ShallowSource, frame: i32, posed: &[Posed]) -> Vec3 {
    let on = s.body.and_then(|b| posed.iter().find(|p| p.state.id == b));
    match on {
        Some(p) => {
            let pose = p.state.pose;
            let r = crate::forces::rotate(pose.rotation, s.offset);
            [0, 1, 2].map(|a| r[a] + pose.position[a])
        }
        None => s.centre_at(frame),
    }
}

fn posed_now(now: &FrameState) -> Vec<Posed> {
    (now.bodies.iter())
        .map(|b| Posed {
            pose: rapier_pose(b.pose),
            state: *b,
        })
        .collect()
}

/// Every body `t` of the way from `before` to `now`, with `now`'s
/// velocity.
fn posed_between(before: &FrameState, now: &FrameState, t: f32) -> Vec<Posed> {
    (now.bodies.iter())
        .map(|b| Posed {
            pose: blend(before.body(b.id).unwrap_or(b), b, t),
            state: *b,
        })
        .collect()
}

/// The body `id` among `posed` (in id order).
pub(crate) fn find(posed: &[Posed], id: BodyId) -> Option<&Posed> {
    let i = posed.binary_search_by_key(&id, |p| p.state.id).ok()?;
    Some(&posed[i])
}

impl ShallowRun {
    /// The domain with its fills in and still.
    pub fn filled(&self) -> ShallowFrame {
        let d = self.d;
        let mut depth = vec![0.0f32; d.cells()];
        let mut u = vec![0.0f32; d.x_faces()];
        let mut w = vec![0.0f32; d.z_faces()];
        for fill in &self.desc.fills {
            for (c, h) in depth.iter_mut().enumerate() {
                let (x, z) = centre(d, self.corner, c);
                let inside =
                    x >= fill.min[0] && x <= fill.max[0] && z >= fill.min[1] && z <= fill.max[1];
                if inside && fill.level > self.bed[c] {
                    *h = h.max(fill.level - self.bed[c]);
                }
            }
        }
        // Filled cells' faces start with the fills' velocities.
        for fill in &self.desc.fills {
            for (k, v) in u.iter_mut().enumerate() {
                let (i, j) = (k % (d.nx + 1), k / (d.nx + 1));
                let (x, z) = (
                    self.corner[0] + i as f32 * d.dx,
                    self.corner[1] + (j as f32 + 0.5) * d.dx,
                );
                if i > 0
                    && i < d.nx
                    && x >= fill.min[0]
                    && x <= fill.max[0]
                    && z >= fill.min[1]
                    && z <= fill.max[1]
                {
                    *v = fill.velocity[0];
                }
            }
            for (k, v) in w.iter_mut().enumerate() {
                let (i, j) = (k % d.nx, k / d.nx);
                let (x, z) = (
                    self.corner[0] + (i as f32 + 0.5) * d.dx,
                    self.corner[1] + j as f32 * d.dx,
                );
                if j > 0
                    && j < d.nz
                    && x >= fill.min[0]
                    && x <= fill.max[0]
                    && z >= fill.min[1]
                    && z <= fill.max[1]
                {
                    *v = fill.velocity[1];
                }
            }
        }
        ShallowFrame {
            id: self.desc.id,
            nx: d.nx as u32,
            nz: d.nz as u32,
            corner: self.corner,
            cell: d.dx,
            surface: (0..d.cells()).map(|c| self.bed[c] + depth[c]).collect(),
            foam: vec![0.0; d.cells()],
            depth,
            u,
            w,
            lift: Vec::new(),
        }
    }

    /// Foam carried, faded and made over the frame of `seconds`: made
    /// where the water is faster than its waves, by how much
    /// (`FOAM_FROUDE`).
    fn make_foam(&self, f: &mut ShallowFrame, seconds: f32) {
        let d = self.d;
        let g = self.params.gravity.abs();
        let velocity: Vec<[f32; 2]> = (0..d.cells()).map(|c| f.velocity_at(c)).collect();
        let wet: Vec<bool> = f.depth.iter().map(|&h| h > DRY).collect();
        let source: Vec<f32> = (0..d.cells())
            .map(|c| {
                let h = f.depth[c];
                if h <= FOAM_DEPTH {
                    return 0.0;
                }
                let [u, w] = velocity[c];
                let froude = (u * u + w * w).sqrt() / (g * h).sqrt().max(f32::MIN_POSITIVE);
                ((froude - FOAM_FROUDE[0]) / (FOAM_FROUDE[1] - FOAM_FROUDE[0])).clamp(0.0, 1.0)
            })
            .collect();
        let mut field = crate::foam_field::FoamField {
            grid: crate::foam_field::FoamGrid {
                origin: self.corner,
                cell: d.dx,
                nx: d.nx,
                nz: d.nz,
            },
            foam: std::mem::take(&mut f.foam),
        };
        if field.foam.len() != d.cells() {
            field.foam = vec![0.0; d.cells()];
        }
        let step = crate::foam_field::FoamStep {
            dt: seconds,
            source: &source,
            velocity: &velocity,
            wet: Some(&wet),
        };
        field.step(&self.desc.foam, &step);
        f.foam = field.foam;
    }

    /// Sources, rain and soaking over a step of `dt` in `frame`.
    fn bring_in(&self, f: &mut ShallowFrame, (frame, posed): (i32, &[Posed]), dt: f32) {
        let desc = &self.desc;
        for s in desc.sources.iter().filter(|s| s.runs_in(frame)) {
            let at = source_centre(s, frame, posed);
            self.pour(f, s, at, dt);
        }
        if desc.rain > 0.0 {
            for h in &mut f.depth {
                *h += desc.rain * dt;
            }
        }
        if desc.soak > 0.0 {
            for h in &mut f.depth {
                *h = (*h - desc.soak * dt).max(0.0);
            }
        }
    }

    /// Source `s` over a step: its water spread evenly over the cells its
    /// disc covers (at least the one under its centre); a drain takes from
    /// them as evenly as they hold.
    fn pour(&self, f: &mut ShallowFrame, s: &ShallowSource, at: Vec3, dt: f32) {
        let d = self.d;
        let covered: Vec<usize> = (0..d.cells())
            .filter(|&c| {
                let (x, z) = centre(d, self.corner, c);
                (x - at[0]).powi(2) + (z - at[2]).powi(2) <= s.radius * s.radius
            })
            .collect();
        let covered = if covered.is_empty() {
            f.cell_at(at[0], at[2]).into_iter().collect()
        } else {
            covered
        };
        if covered.is_empty() {
            return;
        }
        let area = d.dx * d.dx;
        let volume = s.rate * dt;
        if volume >= 0.0 {
            let rise = volume / (area * covered.len() as f32);
            for &c in &covered {
                f.depth[c] += rise;
            }
            self.push_faces(f, &covered, s.velocity);
            return;
        }
        let held: f32 = covered.iter().map(|&c| f.depth[c]).sum::<f32>() * area;
        let share = (-volume / held.max(f32::MIN_POSITIVE)).min(1.0);
        for &c in &covered {
            f.depth[c] *= 1.0 - share;
        }
    }

    /// Gives the faces around `cells` the velocity `v` (X, Z), where it is
    /// not zero.
    fn push_faces(&self, f: &mut ShallowFrame, cells: &[usize], v: [f32; 2]) {
        let nx = self.d.nx;
        for &c in cells {
            let (i, j) = (c % nx, c / nx);
            if v[0] != 0.0 {
                f.u[i + j * (nx + 1)] = v[0];
                f.u[i + 1 + j * (nx + 1)] = v[0];
            }
            if v[1] != 0.0 {
                f.w[i + j * nx] = v[1];
                f.w[i + (j + 1) * nx] = v[1];
            }
        }
    }

    /// Every standing collider's columns, where `posed` has its body:
    /// (collider, column).
    pub fn columns(&self, posed: &[Posed]) -> Vec<(usize, Column)> {
        let mut out = Vec::new();
        for (ci, c) in self.standing.iter().enumerate() {
            let Some(b) = find(posed, c.body) else {
                continue;
            };
            let pose = b.pose * c.offset;
            out.extend(
                columns(self.d, self.corner, &c.shape, &pose)
                    .into_iter()
                    .map(|col| (ci, col)),
            );
        }
        out
    }

    /// How far the bodies in `cols` push the surface up over each cell,
    /// with the water `depth` deep there (`LIFT_STIFFNESS`).
    pub fn lift(&self, depth: &[f32], cols: &[(usize, Column)]) -> Vec<f32> {
        let mut lift = vec![0.0f32; self.d.cells()];
        for (_, col) in cols {
            let c = col.cell;
            let (b, water) = (self.bed[c], self.bed[c] + depth[c]);
            let low = col.bottom.max(b);
            if water <= low || depth[c] <= DRY {
                continue;
            }
            let overlap = water.min(col.top) - low;
            let thick = col.top - low;
            lift[c] += (LIFT_STIFFNESS * overlap).min(thick).max(0.0);
        }
        lift
    }
}
