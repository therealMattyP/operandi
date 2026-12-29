//! Stepping granular and continuum materials (stage 8): MLS-MPM with APIC
//! transfers (Hu et al. 2018) on quadratic B-spline weights. See
//! `src/mpm.rs` for the materials and the papers.
//!
//! [`crate::Simulation`] runs it after the rigid solver, the particles
//! and the cloth have stepped a frame. Each substep:
//! 1. points hand mass, momentum and stress to the 27 grid nodes around
//!    them (P2G);
//! 2. the grid nodes move: gravity, the domain walls (slip with Coulomb
//!    friction) and the rigid bodies, posed between the frame before and
//!    now, whose surface velocity a node may not move into (again with
//!    friction);
//! 3. points read their velocity and velocity gradient back (G2P), move,
//!    update their deformation and plasticity, and are put back on the
//!    surface of any body they ended up in.
//!
//! With [`crate::MpmSolver::PositionBased`] a substep runs `pb_substep`
//! instead (`src/mpm_pb.rs`): gravity, then a few grid solves of the
//! materials' constraints, then the points move.
//!
//! Bodies push the material; with [`MpmDesc::push_bodies`] it pushes the
//! dynamic ones back (`mpm_couple.rs`). Forces (`src/forces.rs`) act on every point as on
//! particles, naming the material body's id.
//!
//! The grid is dense over the domain box (at most
//! [`crate::mpm::MAX_MPM_GRID_NODES`] nodes, 16 bytes each), or, when the
//! box has open sides, over the planes the points reach (`mpm_axes.rs`), allocated
//! while a frame steps; each substep clears and visits only the nodes
//! the points reach ([`Reached`]). Single threaded, every loop in a fixed order,
//! so a run is the same bit for bit every time, and a frame resumed from
//! the cache (which holds every point's whole state) gives the same
//! result as a straight run.

use parry3d::math::{Matrix, Vector};
use rapier3d::math::Pose as RPose;
use rapier3d::parry::bounding_volume::{Aabb, BoundingVolume};
use rapier3d::parry::query::{PointQuery, PointQueryWithLocation};
use rapier3d::prelude::{SharedShape, TriMeshFlags};
use rayon::prelude::*;

use crate::abort::Abort;
use crate::clock::{Clock, Slice};
use crate::error::{PhysicsError, Result};
use crate::forces::{ForceField, Probe};
use crate::mpm::{
    MAX_MPM_GRID_NODES, MAX_MPM_POINTS, MAX_MPM_SUBSTEPS, MpmDesc, MpmFrame, MpmSolver, MpmSource,
};
use crate::mpm_axes::Axis;
use crate::mpm_fill::{fill_mesh, mix};
use crate::mpm_material::Law;
use crate::mpm_melt::Melt;
use crate::mpm_pb::{Constants, constrain, longest_step, settle};
use crate::mpm_swell::Swell;
use crate::particle_world::blend;
use crate::rapier_solver::{rapier_pose, shared_shape};
use crate::rest;
use crate::results::FrameState;
use crate::rule_fields::Fields;
use crate::setup::{BodyId, ColliderShape, IDENTITY_QUAT, SimSetup};
use crate::shape_cache::ShapeCache;
use crate::smoke::GROW_REACH;
use crate::values::{SLEEP, Values};

#[cfg(feature = "gpu")]
#[path = "mpm_world_gpu.rs"]
mod gpu;

#[path = "mpm_couple.rs"]
pub(crate) mod couple;

#[path = "mpm_still.rs"]
mod still;

#[path = "mpm_group.rs"]
mod group;

#[path = "mpm_cloth.rs"]
mod cloth;

#[path = "mpm_water.rs"]
mod water;
use couple::Carried;
pub(crate) use couple::{Meeting, find_supports};
pub use couple::{Mover, Pushed};
use group::Group;
use still::StillContacts;

/// Points one task of the parallel passes takes at least: fewer cost
/// more to hand out than to step.
const POINTS_PER_TASK: usize = 1024;
/// Nodes this close to a face of the domain (in cells) are walls.
const WALL_CELLS: usize = 2;
/// Shorter than this a distance counts as zero, metres.
const TINY: f32 = 1.0e-9;

/// One body collider as the material sees it.
struct MpmCollider {
    body: BodyId,
    shape: SharedShape,
    offset: RPose,
    /// A triangle mesh: a surface, not a solid. Nodes collide with it in a
    /// band around its triangles (`surface_contact`), so a one-polygon
    /// ground plane holds the material up while far-off nodes behind an
    /// open mesh are left alone.
    thin: bool,
}

/// How deep behind a surface collider (in cells) a node still counts as
/// inside it. Material moves less than a cell per substep, so it never
/// gets further before it is turned back.
const THIN_DEPTH_CELLS: f32 = 4.0;

/// A collider posed for one substep: its pose, its body's origin, linear
/// and angular velocity, and its bounding box.
struct Posed {
    collider: usize,
    pose: RPose,
    origin: Vector,
    linear: Vector,
    angular: Vector,
    aabb: Aabb,
}

impl Posed {
    /// The body's surface velocity at `p`.
    fn velocity_at(&self, p: Vector) -> Vector {
        self.linear + self.angular.cross(p - self.origin)
    }
}

/// A material body and what is worked out once from its description.
struct MpmRun {
    desc: MpmDesc,
    law: Law,
    /// The points at the start frame.
    start: MpmFrame,
    /// Each point's mass and volume at the start.
    mass: f32,
    volume: f32,
}

impl MpmRun {
    /// The same body on cells `k` times as big; without its start frame,
    /// which stepping doesn't read.
    fn coarsened(&self, k: f32) -> MpmRun {
        MpmRun {
            desc: MpmDesc {
                cell_size: self.desc.cell_size * k,
                ..self.desc.clone()
            },
            law: self.law,
            start: MpmFrame::default(),
            mass: self.mass,
            volume: self.volume,
        }
    }
}

pub(crate) struct MpmWorld {
    /// The graphics card's kernels, when the solver computes there and a
    /// card can (`mpm_world_gpu.rs`).
    #[cfg(feature = "gpu")]
    gpu: Option<std::sync::Arc<crate::mpm_gpu::MpmGpu>>,
    /// Whether a frame has stepped on the card.
    #[cfg(feature = "gpu")]
    used_gpu: std::sync::atomic::AtomicBool,
    runs: Vec<MpmRun>,
    /// The runs that share a grid (`mpm_group.rs`), each run in one.
    groups: Vec<Group>,
    colliders: Vec<MpmCollider>,
    forces: ForceField,
    gravity: Vector,
    /// Simulated seconds of the step being taken: set by `pace` before
    /// each step, from `clock`.
    frame_seconds: f32,
    clock: Clock,
    /// The part of the frame being stepped (`pace_slice`).
    pub(super) slice: Slice,
    /// The cloths the material meets (`mpm_cloth.rs`), where they were
    /// at the end of the frame before (`see_cloths`).
    sheets: Vec<crate::flip_cloth::ClothSheet>,
    cloths: Vec<crate::cloth::ClothFrame>,
    /// What the material did to the cloth this frame: per sheet and
    /// point, the impulse (`take_cloth_grains`).
    grains: std::sync::Mutex<Vec<(u32, u32, Vector)>>,
    /// How much of the material leant on each cloth point (per sheet and
    /// point, kg), the most in any substep (`take_cloth_grain_masses`).
    grain_mass: std::sync::Mutex<std::collections::BTreeMap<(u32, u32), f32>>,
    /// The material's velocity where it met each cloth point (per sheet
    /// and point), summed over the stops by the mass in each, and that
    /// mass (`take_cloth_grain_flow`).
    grain_flow: std::sync::Mutex<std::collections::BTreeMap<(u32, u32), (Vector, f32)>>,
    /// The liquids the material meets (`mpm_water.rs`), as they are at
    /// the frame's start (`see_liquids`).
    liquids: Vec<crate::cloth_liquid::LiquidOf>,
    water: water::Water,
}

impl MpmWorld {
    /// Takes the step length of the step into `frame` from the clock
    /// (slow motion, clock.rs). The stepper calls it before each step.
    pub fn pace(&mut self, frame: i32) {
        self.pace_slice(frame, Slice::WHOLE);
    }

    /// Like `pace`, for only `slice` of the frame: the material takes
    /// turns with the cloth through the frame (`stepper_slices.rs`).
    pub(crate) fn pace_slice(&mut self, frame: i32, slice: Slice) {
        self.frame_seconds = (self.clock.step_seconds(frame) * f64::from(slice.share())) as f32;
        self.slice = slice;
    }

    /// `None` when the setup has no material bodies. Fills meshes with
    /// points, which can fail (nothing inside, too many points).
    pub fn new(setup: &SimSetup, shapes: &mut ShapeCache) -> Result<Option<MpmWorld>> {
        if setup.mpms.is_empty() {
            return Ok(None);
        }
        let mut descs = setup.mpms.clone();
        descs.sort_by_key(|m| m.id);
        let colliders = setup
            .colliders
            .iter()
            .filter_map(|c| {
                let (shape, thin) = match &c.shape {
                    ColliderShape::TriMesh { points, triangles } => {
                        (oriented_trimesh(points, triangles)?, true)
                    }
                    _ => (
                        shapes.get_or_build(&c.shape, || shared_shape(&c.shape))?,
                        false,
                    ),
                };
                Some(MpmCollider {
                    body: c.body,
                    shape,
                    offset: rapier_pose(c.offset),
                    thin,
                })
            })
            .collect();
        let s = &setup.settings;
        let runs = descs
            .into_iter()
            .map(|d| prepare(d, s.seed))
            .collect::<Result<Vec<_>>>()?;
        let groups = group::groups(&runs);
        Ok(Some(MpmWorld {
            #[cfg(feature = "gpu")]
            gpu: (s.compute == crate::setup::Compute::Gpu)
                .then(crate::mpm_gpu::mpm_gpu)
                .flatten(),
            #[cfg(feature = "gpu")]
            used_gpu: Default::default(),
            runs,
            groups,
            colliders,
            forces: ForceField::new(&setup.forces, &[], &Clock::new(s)),
            gravity: vector(s.gravity),
            frame_seconds: s.frame_rate.frame_seconds() as f32,
            clock: Clock::new(s),
            slice: Slice::WHOLE,
            sheets: crate::flip_cloth::ClothSheet::of(&setup.cloths),
            cloths: Vec::new(),
            grains: Default::default(),
            grain_mass: Default::default(),
            grain_flow: Default::default(),
            liquids: crate::cloth_liquid::LiquidOf::of(&setup.flips),
            water: Default::default(),
        }))
    }

    /// One frame of heat for every melting body (`mpm_melt.rs`): its
    /// points take up heat from the smoke and fire in `fields` and share
    /// it, in their `temperature` values.
    pub fn exchange_heat(&self, state: &mut [MpmFrame], fields: &Fields) {
        for (run, p) in self.runs.iter().zip(state) {
            let Some(m) = &run.desc.melting else {
                continue;
            };
            let n = p.positions.len();
            let temperature = p.values.channel_mut(crate::values::TEMPERATURE, n);
            let cell = run.desc.cell_size;
            crate::mpm_melt::exchange_heat(
                m,
                (&p.positions, temperature),
                (fields, cell),
                self.frame_seconds,
            );
        }
    }

    /// Every material body at the start frame.
    pub fn start(&self) -> Vec<MpmFrame> {
        self.runs.iter().map(|r| r.start.clone()).collect()
    }

    /// Steps every material body from the frame before into `frame`.
    /// `before` and `now` are the bodies at those frames, `movers` the
    /// dynamic ones as the solver left them. Returns how far the material
    /// pushed them, to be done in order. Told to give up by `abort`, it
    /// leaves between two substeps with the state part-way.
    pub fn step(
        &self,
        state: &mut [MpmFrame],
        (before, now): (&FrameState, &FrameState),
        mut movers: Vec<Mover>,
        (frame, air): (i32, &crate::rule_fields::Fields),
        abort: &Abort,
    ) -> Vec<Pushed> {
        let mut pushes = Vec::new();
        // The next material meets the bodies where this one left them.
        let mut now = std::borrow::Cow::Borrowed(now);
        let mut state: Vec<Option<&mut MpmFrame>> = state.iter_mut().map(Some).collect();
        for g in &self.groups {
            let mut points: Vec<&mut MpmFrame> = (g.members.iter())
                .filter_map(|&m| state.get_mut(m)?.take())
                .collect();
            let carried = if let [only] = &mut points[..] {
                let run = &self.runs[g.members[0]];
                let mut carried = self.carry(run, only, (before, &now), &movers);
                self.step_run(run, only, (before, &now), (frame, air, abort), &mut carried);
                carried
            } else {
                let mut carried = self.carry_group(g, &points, (before, &now), &movers);
                self.step_group(
                    g,
                    &mut points,
                    (before, &now),
                    (frame, air, abort),
                    &mut carried,
                );
                carried
            };
            if abort.gave_up() {
                break;
            }
            let pushed = self.pushes(&carried, &movers);
            if !pushed.is_empty() {
                couple::move_on(&pushed, &mut movers, now.to_mut());
                pushes.extend(pushed);
            }
        }
        pushes
    }

    /// Whether any material pushes bodies.
    pub fn pushes_bodies(&self) -> bool {
        (self.runs.iter()).any(|r| r.desc.push_bodies && r.desc.collide)
    }

    /// Substeps for this frame: fixed, or from the CFL number, the
    /// material's wave speed and the fastest point at the frame's start.
    fn substeps(&self, run: &MpmRun, points: &MpmFrame, gravity: Vector) -> u32 {
        let d = &run.desc;
        if d.substeps > 0 {
            return self.slice.substeps(d.substeps);
        }
        let fastest = points
            .velocities
            .iter()
            .map(|v| vector(*v).length())
            .fold(0.0f32, f32::max);
        let motion = fastest + gravity.length() * self.frame_seconds;
        if d.solver != MpmSolver::Mls {
            // Position-based: only the material's motion limits a substep.
            let dt = (d.cfl * d.cell_size / motion.max(TINY)).min(longest_step(&run.law));
            return ((self.frame_seconds / dt).ceil() as u32).clamp(1, MAX_MPM_SUBSTEPS);
        }
        let plastic_min = points.plastic.iter().copied().fold(f32::INFINITY, f32::min);
        let grown = Swell::of(points, &run.law).wave_factor();
        let wave = (run.law.wave_speed_sq(d.density, plastic_min) * grown).sqrt();
        let speed = wave + motion;
        let mut dt = d.cfl * d.cell_size / speed.max(TINY);
        // A melt is as thick as its viscosity says once a point is molten.
        let melt_viscosity = d.melting.map_or(0.0, |m| m.viscosity);
        let viscosity = run.law.viscosity().max(melt_viscosity);
        if viscosity > 0.0 {
            // Explicit viscosity's own limit.
            dt = dt.min(d.density * d.cell_size * d.cell_size / (8.0 * viscosity));
        }
        ((self.frame_seconds / dt).ceil() as u32).clamp(1, MAX_MPM_SUBSTEPS)
    }

    fn step_run(
        &self,
        run: &MpmRun,
        points: &mut MpmFrame,
        (before, now): (&FrameState, &FrameState),
        (frame, air, abort): (i32, &crate::rule_fields::Fields, &Abort),
        carried: &mut [Carried],
    ) {
        if abort.asked() {
            return;
        }
        #[cfg(feature = "gpu")]
        if carried.is_empty()
            && points.values.is_empty()
            && !self.forces.by_value()
            && !self.forces.reads_smoke()
            && !self.meets(run)
            && !self.wets(run)
            && self.step_on_gpu(run, points, before, now)
        {
            return;
        }
        // A swollen body's points spread apart: its grid coarsens with them
        // (mpm_swell.rs).
        let coarse;
        let run = match Swell::of(points, &run.law).cell_scale(run.desc.spacing, run.desc.cell_size)
        {
            k if k > 1.0 => {
                coarse = run.coarsened(k);
                &coarse
            }
            _ => run,
        };
        let d = &run.desc;
        let gravity = self.gravity * d.gravity_scale;
        let mut substeps = self.substeps(run, points, gravity);
        if d.substeps == 0 && !carried.is_empty() {
            let calm = (self.frame_seconds / couple::LONGEST_STEP).ceil() as u32;
            substeps = substeps.max(calm).min(MAX_MPM_SUBSTEPS);
        }
        let dt = self.frame_seconds / substeps as f32;
        let mls = d.solver == MpmSolver::Mls;
        let mut s = State::from_frame(points, run, mls);
        let held = Held::of(points, &s);
        let mut grid = Grid::new(d);
        grid.still = StillContacts::new(&self.colliders, (before, now), grid.dims);
        let mut reached = Reached::new(grid.size);
        let mut posed = Vec::new();
        for k in 0..substeps {
            if abort.asked() {
                return;
            }
            let t = (k + 1) as f32 / substeps as f32;
            s.swell.ease(t);
            if !self.forces.is_empty() {
                self.push_with_forces(run, &mut s, (&points.values, air), (frame, t, dt));
            }
            self.soak(run, &mut s, dt);
            posed.clear();
            if d.collide {
                self.pose_colliders(before, now, t, &mut posed);
            }
            let own = self.pose_carried(carried, before, t, &mut posed);
            grid.follow(&mut s.x, &mut s.v);
            let walls = self.cloth_walls(run, k as f32 * dt);
            let from = cloth::from_of(walls.as_ref(), &s);
            if let MpmSolver::PositionBased { iterations } = d.solver {
                // A node's mass there is how full its cell is.
                let kilos = d.density * d.cell_size.powi(3);
                let walls = Walls {
                    hold: Hold {
                        friction: d.friction,
                        grip: d.adhesion * d.cell_size * d.cell_size * dt / kilos,
                        dt,
                    },
                    posed: &posed,
                    colliders: &self.colliders,
                };
                pb_substep(
                    (&mut grid, &mut reached),
                    run,
                    &mut s,
                    iterations,
                    (dt, gravity * dt),
                    &walls,
                    |grid, reached| {
                        self.meet(
                            (grid, reached),
                            carried,
                            (&own, &posed),
                            (d.friction, dt),
                            kilos,
                        );
                    },
                );
            } else {
                grid.clear_around(&s.x, &mut reached);
                grid.scatter(run, &s, dt);
                let hold = Hold {
                    friction: d.friction,
                    grip: d.adhesion * d.cell_size * d.cell_size * dt,
                    dt,
                };
                grid.update(&reached, gravity * dt, hold, &posed, &self.colliders);
                self.meet(
                    (&mut grid, &reached),
                    carried,
                    (&own, &posed),
                    (d.friction, dt),
                    1.0,
                );
                grid.gather(run, &mut s, dt);
            }
            self.keep_out_of_bodies(run, &mut s, &posed, &grid.lattice());
            if let (Some(w), Some(from)) = (&walls, &from) {
                self.stop_at_cloth(run, &mut s, from, (w, dt));
            }
            self.move_carried(run, &mut s, carried, &own, dt);
            grid.keep_inside(&mut s.x);
            held.put_back(&mut s);
            advance_rest(run, &s, points, dt);
        }
        s.write_to(points, &run.law);
    }

    /// Forces as velocity changes on every point.
    fn push_with_forces(
        &self,
        run: &MpmRun,
        s: &mut State,
        (values, air): (&Values, &crate::rule_fields::Fields),
        (frame, t, dt): (i32, f32, f32),
    ) {
        let probes: Vec<Probe> = (0..s.x.len())
            .map(|i| Probe {
                id: BodyId(run.desc.id.0),
                com: array(s.x[i]),
                origin: array(s.x[i]),
                rotation: IDENTITY_QUAT,
                linear: array(s.v[i]),
                angular: [0.0; 3],
                mass: run.mass,
            })
            .collect();
        for (v, push) in s.v.iter_mut().zip(self.forces.pushes_on_points(
            &probes,
            (Some(values), air),
            frame,
            self.slice.frame_t(t),
            dt,
        )) {
            *v += vector(push.linear);
        }
    }

    /// Every collider at `t` through the frame, with its body's velocity
    /// over the frame (from the poses) and its spin now.
    fn pose_colliders(&self, before: &FrameState, now: &FrameState, t: f32, out: &mut Vec<Posed>) {
        for (i, c) in self.colliders.iter().enumerate() {
            let Some(b) = now.body(c.body) else {
                continue;
            };
            let a = before.body(c.body).unwrap_or(b);
            let body_pose = blend(a, b, t);
            let pose = body_pose * c.offset;
            let linear = (vector(b.pose.position) - vector(a.pose.position)) / self.frame_seconds;
            out.push(Posed {
                collider: i,
                aabb: c.shape.compute_aabb(&pose),
                pose,
                origin: body_pose.translation,
                linear,
                angular: vector(b.velocity.angular),
            });
        }
    }

    /// The nearest place on the surface of `p` and its normal there, when
    /// `x` is inside it.
    fn way_out(&self, run: &MpmRun, x: Vector, p: &Posed) -> Option<(Vector, Vector)> {
        let collider = &self.colliders[p.collider];
        let band = THIN_DEPTH_CELLS * run.desc.cell_size;
        if !p
            .aabb
            .loosened(behind(collider, band))
            .contains_local_point(x)
        {
            return None;
        }
        let proj = match collider.shape.as_trimesh().filter(|_| collider.thin) {
            // Behind a surface collider only its contact band counts, so
            // the search for the nearest triangle stops there.
            Some(mesh) => {
                let local = p.pose.inverse_transform_point(x);
                let mut proj = mesh.project_local_point_with_max_dist(local, false, band)?;
                proj.point = p.pose * proj.point;
                proj
            }
            None => collider.shape.project_point(&p.pose, x, false),
        };
        if !proj.is_inside {
            return None;
        }
        let out = proj.point - x;
        let depth = out.length();
        let too_deep = collider.thin && depth > band;
        (depth > TINY && !too_deep).then(|| (proj.point, out / depth))
    }

    /// Whether the point at `x` is surely not behind still surface collider
    /// `p` (`mpm_still.rs`): the lattice node nearest it lies further in
    /// front of the surface than the point is from the node, or so far
    /// from it that the point is past the contact band either way.
    fn clear_of(&self, run: &MpmRun, grid: &Lattice, x: Vector, p: &Posed) -> bool {
        let (Some(still), Some(mesh)) = (grid.still, self.colliders[p.collider].shape.as_trimesh())
        else {
            return false;
        };
        let dx = run.desc.cell_size;
        let cells = (x - grid.origin) / dx;
        let node: [usize; 3] = std::array::from_fn(|a| {
            (cells[a].round() as i64 + grid.lead[a] as i64).max(0) as usize
        });
        let reach = (THIN_DEPTH_CELLS + NODE_TO_POINT_CELLS) * dx * BAND_REACH_SLACK;
        let find = || {
            let at = p.pose.inverse_transform_point(grid.position(node));
            match mesh.project_local_point_with_max_dist(at, false, reach) {
                Some(proj) if proj.is_inside => -(proj.point - at).length(),
                Some(proj) => (proj.point - at).length(),
                None => f32::INFINITY,
            }
        };
        still
            .clearance(p.collider, node, find)
            .is_some_and(|signed| {
                signed.is_infinite() || signed > NODE_TO_POINT_CELLS * dx * BAND_REACH_SLACK
            })
    }

    /// Puts points that ended up inside a body back on its surface, without
    /// velocity into it.
    fn keep_out_of_bodies(&self, run: &MpmRun, s: &mut State, posed: &[Posed], grid: &Lattice) {
        if posed.is_empty() {
            return;
        }
        let clear = |x: Vector, p: &Posed| self.clear_of(run, grid, x, p);
        // Every point on its own: all cores.
        (&mut s.x[..], &mut s.v[..])
            .into_par_iter()
            .with_min_len(POINTS_PER_TASK)
            .for_each(|(x, v)| {
                for p in posed {
                    if clear(*x, p) {
                        continue;
                    }
                    if let Some((point, normal)) = self.way_out(run, *x, p) {
                        *x = point;
                        *v = coulomb(*v, p.velocity_at(point), normal, run.desc.friction);
                    }
                }
            });
    }
}

/// Every point's state as vectors and matrices while a frame steps, with
/// its stress for the next transfer.
struct State {
    x: Vec<Vector>,
    v: Vec<Vector>,
    c: Vec<Matrix>,
    f: Vec<Matrix>,
    plastic: Vec<f32>,
    tau: Vec<Matrix>,
    /// Each point's extra cohesion in pascals (its `cohesion` value);
    /// empty when no point has one.
    cohesion: Vec<f32>,
    /// Each point's melt from its temperature (`mpm_melt.rs`), for the
    /// whole frame; empty when the body doesn't melt.
    melt: Vec<Melt>,
    /// How wet each point is (its `wet` value, `mpm_water.rs`); empty
    /// while it has met no liquid.
    wet: Vec<f32>,
    /// Each point's size over the frame (mpm_swell.rs).
    swell: Swell,
}

impl State {
    /// From a frame; the stress is worked out from the state alone, so a
    /// resumed frame starts exactly like a straight run.
    /// `stress`: work out each point's stress (MLS-MPM needs it,
    /// position-based MPM doesn't).
    fn from_frame(p: &MpmFrame, run: &MpmRun, stress: bool) -> State {
        let (law, n) = (&run.law, p.positions.len());
        let temperature = p.values.get(crate::values::TEMPERATURE);
        let melt = crate::mpm_melt::melts(run.desc.melting.as_ref(), temperature, n);
        let melt_of = |i: usize| melt.get(i).copied().unwrap_or(Melt::SOLID);
        let c: Vec<Matrix> = p.affine.iter().map(Matrix::from_cols_array).collect();
        let f: Vec<Matrix> = if p.deformation.is_empty() {
            vec![Matrix::IDENTITY; n]
        } else {
            p.deformation.iter().map(Matrix::from_cols_array).collect()
        };
        let swell = Swell::of(p, law);
        let tau = if stress {
            (0..n)
                .map(|i| {
                    let grown = swell.at(i).powi(3);
                    law.stress(swell.seen(i, f[i]), p.plastic[i], c[i], melt_of(i)) * grown
                })
                .collect()
        } else {
            Vec::new()
        };
        State {
            x: p.positions.iter().map(|&v| vector(v)).collect(),
            v: p.velocities.iter().map(|&v| vector(v)).collect(),
            c,
            f,
            plastic: p.plastic.clone(),
            tau,
            cohesion: (p.values.get(crate::values::COHESION))
                .map_or_else(Vec::new, <[f32]>::to_vec),
            melt,
            wet: (p.values.get(crate::values::WET)).map_or_else(Vec::new, <[f32]>::to_vec),
            swell,
        }
    }

    fn write_to(self, p: &mut MpmFrame, law: &Law) {
        p.positions = self.x.iter().map(|&v| array(v)).collect();
        p.velocities = self.v.iter().map(|&v| array(v)).collect();
        p.affine = self.c.iter().map(Matrix::to_cols_array).collect();
        p.deformation = if law.keeps_deformation() {
            self.f.iter().map(Matrix::to_cols_array).collect()
        } else {
            Vec::new()
        };
        p.plastic = self.plastic;
        if !self.wet.is_empty() {
            let n = self.wet.len();
            *p.values.channel_mut(crate::values::WET, n) = self.wet;
        }
        self.swell.write(p);
    }
}

/// The points whose `sleep` is above 0.5, as they were at the frame's
/// start: each substep puts them back, still. Others still land on them.
struct Held {
    points: Vec<(usize, Vector, Matrix, f32)>,
}

impl Held {
    fn of(p: &MpmFrame, s: &State) -> Held {
        let Some(sleep) = p.values.get(SLEEP) else {
            return Held { points: Vec::new() };
        };
        let points = (sleep.iter().enumerate())
            .filter(|(_, v)| **v > 0.5)
            .map(|(i, _)| (i, s.x[i], s.f[i], s.plastic[i]))
            .collect();
        Held { points }
    }

    fn put_back(&self, s: &mut State) {
        for &(i, x, f, plastic) in &self.points {
            s.x[i] = x;
            s.v[i] = Vector::ZERO;
            s.c[i] = Matrix::ZERO;
            s.f[i] = f;
            s.plastic[i] = plastic;
        }
    }
}

/// The background grid of one material body: per node momentum (then
/// velocity) and mass.
struct Grid {
    /// Nodes along each axis of the lattice: the domain's, and
    /// [`GROW_REACH`] more past each open side.
    dims: [usize; 3],
    /// Lattice planes before the one at `origin`, the domain's corner.
    lead: [usize; 3],
    origin: Vector,
    dx: f32,
    open: [bool; 6],
    /// The lattice planes the grid keeps, and how many along each axis.
    axes: [Axis; 3],
    size: [usize; 3],
    /// The kept nodes, x fastest (there may be more than `size` needs).
    nodes: Vec<[f32; 4]>,
    /// The still surface colliders' contacts found so far this frame.
    still: Option<StillContacts>,
}

/// The most nodes a grid that follows its material may keep (512 MB).
/// Past it the grid stops following and the material is held where it is.
const MAX_FOLLOWING_NODES: usize = 4 * MAX_MPM_GRID_NODES;

/// The nodes the points' stencils reach. Each row of nodes along x is cut
/// into 64 blocks with a bit each (on a grid up to 64 nodes wide that is a
/// bit per node), so a step neither clears nor visits the empty grid
/// between pieces of material, wherever they are.
struct Reached {
    /// Nodes in a block.
    block: usize,
    /// The blocks reached in each row, rows along y first.
    rows: Vec<u64>,
}

impl Reached {
    fn new(size: [usize; 3]) -> Reached {
        let mut reached = Reached {
            block: 1,
            rows: Vec::new(),
        };
        reached.fit(size);
        reached
    }

    /// Nothing reached on a grid of `size` nodes.
    fn fit(&mut self, size: [usize; 3]) {
        self.block = size[0].div_ceil(u64::BITS as usize);
        self.rows.clear();
        self.rows.resize(size[1] * size[2], 0);
    }

    /// Finds the nodes `x` reach on `grid`.
    fn find(&mut self, grid: &Lattice, x: &[Vector]) {
        self.fit(grid.size);
        self.mark(grid, x);
        self.spread(grid.size[1]);
    }

    /// Marks the blocks `x`'s stencils start in.
    fn mark(&mut self, grid: &Lattice, x: &[Vector]) {
        let ny = grid.size[1];
        for &p in x {
            let (base, _, _) = stencil_in(grid, p);
            let (first, last) = (base[0] / self.block, (base[0] + 2) / self.block);
            self.rows[base[2] * ny + base[1]] |=
                (1 << first) | (1 << ((first + last) / 2)) | (1 << last);
        }
    }

    /// Spreads the marks over the rows the stencils cover (`ny` rows of
    /// nodes along y).
    fn spread(&mut self, ny: usize) {
        // A stencil covers three rows each way from the one it starts in.
        // Going down, every row still reads the ones before as marked above.
        for row in (0..self.rows.len()).rev() {
            let y = row % ny;
            for back in 1..=2.min(y) {
                self.rows[row] |= self.rows[row - back];
            }
        }
        for row in (ny..self.rows.len()).rev() {
            self.rows[row] |= self.rows[row - ny];
            if row >= 2 * ny {
                self.rows[row] |= self.rows[row - 2 * ny];
            }
        }
    }

    /// Whether node `i` of row `row` is reached (or shares a block with
    /// one that is).
    fn has(&self, row: usize, i: usize) -> bool {
        self.rows[row] >> (i / self.block) & 1 == 1
    }

    /// The reached nodes of row `row`, as runs of one or more blocks.
    fn runs(&self, row: usize, nx: usize) -> impl Iterator<Item = std::ops::Range<usize>> {
        let (mut bits, block) = (self.rows[row], self.block);
        std::iter::from_fn(move || {
            if bits == 0 {
                return None;
            }
            let first = bits.trailing_zeros();
            let count = (bits >> first).trailing_ones();
            // All blocks from `first` on are done once this run is.
            let done = first + count;
            bits = if done >= u64::BITS {
                0
            } else {
                bits >> done << done
            };
            Some(first as usize * block..(done as usize * block).min(nx))
        })
    }
}

/// The grid node a point's stencil starts at and its quadratic B-spline weights
/// per axis, with the point's place in cells from that node.
fn stencil(grid: &Grid, x: Vector) -> ([usize; 3], [[f32; 3]; 3], Vector) {
    stencil_in(&grid.lattice(), x)
}

/// [`stencil`] on a grid's lattice.
fn stencil_in(grid: &Lattice, x: Vector) -> ([usize; 3], [[f32; 3]; 3], Vector) {
    let cells = (x - grid.origin) / grid.dx;
    let (start, at) = grid.start(cells);
    let base = [0, 1, 2].map(|a| grid.axes[a].on_grid(start[a]));
    let mut w = [[0.0f32; 3]; 3];
    let mut fx = Vector::ZERO;
    for a in 0..3 {
        let f = cells[a] - at[a];
        fx[a] = f;
        w[a] = [
            0.5 * (1.5 - f) * (1.5 - f),
            0.75 - (f - 1.0) * (f - 1.0),
            0.5 * (f - 0.5) * (f - 0.5),
        ];
    }
    (base, w, fx)
}

impl Grid {
    fn new(d: &MpmDesc) -> Grid {
        let n = d.grid_dims();
        let (lead, dims) = lattice_of(d);
        Grid {
            dims,
            lead,
            origin: vector(d.grid_corner()),
            dx: d.cell_size,
            open: d.open_sides,
            axes: [0, 1, 2].map(|a| Axis::range(dims[a], lead[a], lead[a] + n[a])),
            size: n,
            nodes: vec![[0.0; 4]; n[0] * n[1] * n[2]],
            still: None,
        }
    }

    /// Keeps the nodes the points' stencils reach, when the domain has an
    /// open side. Where that would be too many, the grid stays as it was
    /// and holds the points that were leaving it.
    fn follow(&mut self, x: &mut [Vector], v: &mut [Vector]) {
        if self.open.iter().all(|o| !o) {
            return;
        }
        let mut marked = self.dims.map(|n| vec![false; n]);
        for &p in x.iter() {
            let (start, _) = self.lattice().start((p - self.origin) / self.dx);
            for a in 0..3 {
                marked[a][start[a]] = true;
            }
        }
        let axes = marked.map(|m| Axis::stencils(&m));
        let size = [0, 1, 2].map(|a| axes[a].len());
        let nodes = size[0] * size[1] * size[2];
        if nodes > MAX_FOLLOWING_NODES {
            self.hold(x, v);
            return;
        }
        (self.axes, self.size) = (axes, size);
        if self.nodes.len() < nodes {
            self.nodes.resize(nodes, [0.0; 4]);
        }
    }

    /// Brings points whose stencil the grid doesn't keep back to the
    /// nearest place it does, at rest across the edge.
    fn hold(&self, x: &mut [Vector], v: &mut [Vector]) {
        for (p, v) in x.iter_mut().zip(v) {
            let (start, at) = self.lattice().start((*p - self.origin) / self.dx);
            for a in 0..3 {
                let Some(near) = self.axes[a].nearest(start[a]).filter(|&n| n != start[a]) else {
                    continue;
                };
                // The middle of the places whose stencil starts there.
                let cells = at[a] + (near as f32 - start[a] as f32) + 1.0;
                p[a] = self.origin[a] + cells * self.dx;
                v[a] = 0.0;
            }
        }
    }

    /// Finds the nodes the points' stencils reach and clears them.
    fn clear_around(&mut self, x: &[Vector], reached: &mut Reached) {
        reached.find(&self.lattice(), x);
        self.clear(reached);
    }

    /// Clears the reached nodes.
    fn clear(&mut self, reached: &Reached) {
        let nx = self.size[0];
        for row in 0..reached.rows.len() {
            for run in reached.runs(row, nx) {
                self.nodes[row * nx + run.start..row * nx + run.end].fill([0.0; 4]);
            }
        }
    }

    /// P2G: every point's mass and momentum, with its stress and APIC
    /// affine velocity folded in (MLS-MPM). Plain arrays in the inner
    /// loops: they run 27 times a point a substep.
    fn scatter(&mut self, run: &MpmRun, s: &State, dt: f32) {
        let inv_dx = 1.0 / self.dx;
        let stress_scale = -dt * run.volume * 4.0 * inv_dx * inv_dx;
        self.scatter_with(&s.x, run.mass, |p| {
            (
                s.v[p] * run.mass,
                s.tau[p] * stress_scale + s.c[p] * run.mass,
            )
        });
    }

    /// P2G of every point's mass and of what `each` gives for point `p`:
    /// its momentum and the affine matrix that spreads it over the
    /// stencil (a node gets momentum + affine·(node − point)).
    fn scatter_with<E>(&mut self, x: &[Vector], mass: f32, each: E)
    where
        E: Fn(usize) -> (Vector, Matrix) + Sync,
    {
        let (nx, nxy) = (self.size[0], self.size[0] * self.size[1]);
        let count = nxy * self.size[2];
        // Points by the z layer their stencil starts at. A stencil covers
        // three layers, so layers three apart never share a node: each of
        // three passes spreads the groups `pass`, `pass + 3`, … over the
        // cores. Every node sums its points in the same order however many
        // cores there are, so the result stays exactly the same.
        let mut layers: Vec<Vec<u32>> = vec![Vec::new(); self.size[2]];
        for (p, &x) in x.iter().enumerate() {
            layers[stencil(self, x).0[2]].push(p as u32);
        }
        let (lattice, nodes) = self.split();
        for pass in 0..STENCIL_LAYERS {
            let start = pass * nxy;
            if start >= count {
                break;
            }
            nodes[start..count]
                .par_chunks_mut(STENCIL_LAYERS * nxy)
                .enumerate()
                .for_each(|(m, slab)| {
                    let k = pass + STENCIL_LAYERS * m;
                    for &p in &layers[k] {
                        let p = p as usize;
                        let (base, w, fx) = stencil_in(&lattice, x[p]);
                        let (momentum, affine) = each(p);
                        // momentum + affine·(d − fx)·dx, split along the
                        // stencil's axes.
                        let start = (momentum - affine * fx * lattice.dx).to_array();
                        let cols = [affine.x_axis, affine.y_axis, affine.z_axis]
                            .map(|c| (c * lattice.dx).to_array());
                        let first = base[1] * nx + base[0];
                        for (dk, wz) in w[2].iter().enumerate() {
                            for (dj, wy) in w[1].iter().enumerate() {
                                let wyz = wy * wz;
                                let row = first + dk * nxy + dj * nx;
                                let (fj, fk) = (dj as f32, dk as f32);
                                let m: [f32; 3] = std::array::from_fn(|a| {
                                    start[a] + cols[1][a] * fj + cols[2][a] * fk
                                });
                                for (di, wx) in w[0].iter().enumerate() {
                                    let weight = wx * wyz;
                                    let fi = di as f32;
                                    let node = &mut slab[row + di];
                                    node[0] += (m[0] + cols[0][0] * fi) * weight;
                                    node[1] += (m[1] + cols[0][1] * fi) * weight;
                                    node[2] += (m[2] + cols[0][2] * fi) * weight;
                                    node[3] += weight * mass;
                                }
                            }
                        }
                    }
                });
        }
    }

    /// Momentum to velocity, plus gravity, walls and bodies.
    fn update(
        &mut self,
        reached: &Reached,
        dv: Vector,
        hold: Hold,
        posed: &[Posed],
        colliders: &[MpmCollider],
    ) {
        let [nx, ny, nz] = self.size;
        let (lattice, nodes) = self.split();
        // Each z layer on its own core: nodes don't read each other.
        nodes[..nx * ny * nz]
            .par_chunks_mut(nx * ny)
            .enumerate()
            .for_each(|(k, layer)| {
                for j in 0..ny {
                    for i in reached.runs(k * ny + j, nx).flatten() {
                        let n = j * nx + i;
                        let node = layer[n];
                        if node[3] <= 0.0 {
                            continue;
                        }
                        let mut v = Vector::new(node[0], node[1], node[2]) / node[3] + dv;
                        let at = lattice.on_lattice([i, j, k]);
                        v = lattice.walls(at, v, hold.friction);
                        if !posed.is_empty() {
                            let pull = hold.grip / node[3];
                            v = lattice.collide_node(at, v, (hold, pull), posed, colliders);
                        }
                        layer[n] = [v.x, v.y, v.z, node[3]];
                    }
                }
            });
    }

    fn lattice(&self) -> Lattice<'_> {
        Lattice {
            dims: self.dims,
            lead: self.lead,
            size: self.size,
            origin: self.origin,
            dx: self.dx,
            open: self.open,
            axes: &self.axes,
            still: self.still.as_ref(),
        }
    }

    /// Where the nodes are, and the nodes to write.
    fn split(&mut self) -> (Lattice<'_>, &mut [[f32; 4]]) {
        let lattice = Lattice {
            dims: self.dims,
            lead: self.lead,
            size: self.size,
            origin: self.origin,
            dx: self.dx,
            open: self.open,
            axes: &self.axes,
            still: self.still.as_ref(),
        };
        (lattice, &mut self.nodes)
    }
}

/// Where a grid's nodes are: what the passes that run on several cores
/// read while the nodes themselves are being written.
#[derive(Clone, Copy)]
struct Lattice<'a> {
    dims: [usize; 3],
    lead: [usize; 3],
    size: [usize; 3],
    origin: Vector,
    dx: f32,
    open: [bool; 6],
    axes: &'a [Axis; 3],
    /// Contacts kept for the frame (`mpm_still.rs`).
    still: Option<&'a StillContacts>,
}

/// How many z layers one point's stencil covers.
const STENCIL_LAYERS: usize = 3;

impl Lattice<'_> {
    /// The lattice plane across each axis where the stencil of a point at
    /// `cells` (counted from the domain's corner) starts, and the same
    /// counted from the domain's corner: a domain that reaches further
    /// rounds exactly as one that doesn't.
    #[inline(always)]
    fn start(&self, cells: Vector) -> ([usize; 3], [f32; 3]) {
        let mut start = [0usize; 3];
        let mut at = [0.0f32; 3];
        for a in 0..3 {
            let lead = self.lead[a] as i64;
            let last = self.dims[a] as i64 - 3;
            let b = ((cells[a] - 0.5).floor() as i64 + lead).clamp(0, last);
            start[a] = b as usize;
            at[a] = (b - lead) as f32;
        }
        (start, at)
    }

    /// The lattice planes of a grid node.
    #[inline(always)]
    fn on_lattice(&self, node: [usize; 3]) -> [usize; 3] {
        [0, 1, 2].map(|a| self.axes[a].on_lattice(node[a]))
    }

    fn position(&self, at: [usize; 3]) -> Vector {
        let cells = [0, 1, 2].map(|a| (at[a] as i64 - self.lead[a] as i64) as f32);
        self.origin + Vector::from_array(cells) * self.dx
    }

    /// The domain's faces: a node near one may not move out through it.
    fn walls(&self, at: [usize; 3], mut v: Vector, friction: f32) -> Vector {
        for (a, &at) in at.iter().enumerate() {
            let mut normal = Vector::ZERO;
            if at < WALL_CELLS && v[a] < 0.0 && !self.open[2 * a] {
                normal[a] = 1.0;
            } else if at + WALL_CELLS >= self.dims[a] && v[a] > 0.0 && !self.open[2 * a + 1] {
                normal[a] = -1.0;
            }
            if normal != Vector::ZERO {
                v = coulomb(v, Vector::ZERO, normal, friction);
            }
        }
        v
    }

    /// A node inside (or on) a body may not move into it, one in front of
    /// a surface collider may close the gap but not cross it in this
    /// substep, and one touching it may leave it only faster than `pull`
    /// (m/s, the material's adhesion over this node's mass) takes off.
    fn collide_node(
        &self,
        node: [usize; 3],
        mut v: Vector,
        (hold, pull): (Hold, f32),
        posed: &[Posed],
        colliders: &[MpmCollider],
    ) -> Vector {
        let at = self.position(node);
        for p in posed {
            let find = || self.node_normal(at, p, &colliders[p.collider]);
            let contact = match self.still {
                Some(still) => still.get(p.collider, node, find),
                None => None,
            };
            let Some((normal, signed)) = contact.unwrap_or_else(find) else {
                continue;
            };
            let surface = p.velocity_at(at);
            v = if signed > 0.0 {
                coulomb_gap(v, surface, normal, signed / hold.dt, hold.friction)
            } else {
                stick(v, surface, normal, hold.friction, pull)
            };
        }
        v
    }

    /// The outward normal of posed collider `p` at node `at` and the
    /// node's signed distance from its surface (positive in front) when
    /// the node is inside a solid or in a surface collider's contact band.
    fn node_normal(&self, at: Vector, p: &Posed, collider: &MpmCollider) -> Option<(Vector, f32)> {
        let reach = self.dx.max(behind(collider, THIN_DEPTH_CELLS * self.dx));
        if !p.aabb.loosened(reach).contains_local_point(at) {
            return None;
        }
        if collider.thin {
            return surface_contact(collider, &p.pose, at, self.dx, SURFACE_GAP_CELLS);
        }
        let proj = collider.shape.project_point(&p.pose, at, false);
        let offset = proj.point - at;
        let distance = offset.length();
        (distance > TINY && proj.is_inside).then(|| (offset / distance, -distance))
    }
}

impl Grid {
    /// G2P: every point's velocity and velocity gradient from the grid;
    /// then it moves and its material advances.
    fn gather(&self, run: &MpmRun, s: &mut State, dt: f32) {
        let (cohesion, melt, wet, swell) = (&s.cohesion, &s.melt, &s.wet, &s.swell);
        // Every point reads the grid and writes only itself: all cores.
        (
            &mut s.x[..],
            &mut s.v[..],
            &mut s.c[..],
            &mut s.f[..],
            &mut s.plastic[..],
            &mut s.tau[..],
        )
            .into_par_iter()
            .enumerate()
            .with_min_len(POINTS_PER_TASK)
            .for_each(|(i, (x, vel, c, f, plastic, tau))| {
                let (v, affine, _) = self.sample(*x);
                *vel = v;
                *c = affine;
                *x += v * dt;
                let law = match cohesion.get(i) {
                    Some(&pa) => run.law.with_cohesion(pa),
                    None => run.law,
                };
                let melt = melt.get(i).copied().unwrap_or(Melt::SOLID);
                let law = wet.get(i).map_or(law, |&w| law.wetted(w));
                // A swollen point's deformation is kept against its size
                // as made (mpm_swell.rs).
                let (next_f, next_plastic, next_tau) =
                    law.advance((swell.seen(i, *f), *plastic), affine, dt, melt);
                *f = next_f * swell.at(i);
                *plastic = next_plastic;
                *tau = next_tau * swell.at(i).powi(3);
            });
    }

    /// A point's velocity, velocity gradient and Σ weight × node mass read
    /// from the grid at `x`.
    fn sample(&self, x: Vector) -> (Vector, Matrix, f32) {
        let scale = 4.0 / self.dx;
        let (nx, nxy) = (self.size[0], self.size[0] * self.size[1]);
        let (base, w, fx) = stencil(self, x);
        let first = base[2] * nxy + base[1] * nx + base[0];
        let mut v = [0.0f32; 3];
        let mut mass = 0.0;
        // Per stencil axis: Σ weight × node velocity × offset in cells.
        let mut along = [[0.0f32; 3]; 3];
        for (dk, wz) in w[2].iter().enumerate() {
            for (dj, wy) in w[1].iter().enumerate() {
                let wyz = wy * wz;
                let row = first + dk * nxy + dj * nx;
                for (di, wx) in w[0].iter().enumerate() {
                    let weight = wx * wyz;
                    let node = &self.nodes[row + di];
                    mass += node[3] * weight;
                    let offsets = [di as f32, dj as f32, dk as f32];
                    for c in 0..3 {
                        let gv = node[c] * weight;
                        v[c] += gv;
                        for (a, o) in offsets.iter().enumerate() {
                            along[a][c] += gv * o;
                        }
                    }
                }
            }
        }
        let v = Vector::from_array(v);
        // C = 4/dx² Σ w v (d − fx)ᵀ dx.
        let column = |a: usize| (Vector::from_array(along[a]) - v * fx[a]) * scale;
        (v, Matrix::from_cols(column(0), column(1), column(2)), mass)
    }

    /// Keeps points a cell inside the domain, so their stencils stay on
    /// the grid whatever a step does.
    fn keep_inside(&self, x: &mut [Vector]) {
        let first = self.origin - whole(self.lead) * self.dx;
        let (lo, hi) = safe_box(first, self.dims, self.dx);
        for p in x {
            *p = p.clamp(lo, hi);
        }
    }
}

/// What a grid node may not move into: the domain's walls and the posed
/// bodies, with Coulomb friction.
struct Walls<'a> {
    hold: Hold,
    posed: &'a [Posed],
    colliders: &'a [MpmCollider],
}

/// One position-based substep (`mpm_pb.rs`): gravity, then `iterations`
/// grid solves (each: the material's constraints on every point, P2G,
/// walls and bodies on the grid, G2P), then the points move and their
/// deformation settles. Velocities and velocity gradients stand in for the
/// reference's displacements (`d = v·dt`, `D = C·dt`), so a frame's state
/// is the same as MLS-MPM's.
fn pb_substep(
    (grid, reached): (&mut Grid, &mut Reached),
    run: &MpmRun,
    s: &mut State,
    iterations: u32,
    (dt, dv): (f32, Vector),
    walls: &Walls,
    mut meet: impl FnMut(&mut Grid, &Reached),
) {
    let law = &run.law;
    let k = Constants::new(law, run.desc.density, dt, run.desc.cell_size);
    // A point's share of a cell: P2G with this as each point's mass leaves
    // every node with how full its cell is.
    let share = run.volume / run.desc.cell_size.powi(3);
    let liquid = !law.keeps_deformation();
    for v in &mut s.v {
        *v += dv;
    }
    grid.clear_around(&s.x, reached);
    let swell = &s.swell;
    for iteration in 0..iterations {
        if iteration > 0 {
            grid.clear(reached);
        }
        (&mut s.c[..], &s.f[..], &s.plastic[..])
            .into_par_iter()
            .enumerate()
            .with_min_len(POINTS_PER_TASK)
            .for_each(|(i, (c, f, plastic))| {
                *c = constrain(law, k, swell.seen(i, *f), *plastic, *c * dt) / dt;
            });
        let (v, c) = (&s.v, &s.c);
        grid.scatter_with(&s.x, share, |p| (v[p] * share, c[p] * share));
        grid.update(
            reached,
            Vector::ZERO,
            walls.hold,
            walls.posed,
            walls.colliders,
        );
        meet(grid, reached);
        let g = &*grid;
        (&s.x[..], &mut s.v[..], &mut s.c[..], &mut s.plastic[..])
            .into_par_iter()
            .with_min_len(POINTS_PER_TASK)
            .for_each(|(x, v, c, plastic)| {
                let fill;
                (*v, *c, fill) = g.sample(*x);
                if liquid {
                    *plastic = grid_volume(*plastic, fill);
                }
            });
    }
    (
        &mut s.x[..],
        &s.v[..],
        &s.c[..],
        &mut s.f[..],
        &mut s.plastic[..],
    )
        .into_par_iter()
        .enumerate()
        .with_min_len(POINTS_PER_TASK)
        .for_each(|(i, (x, v, c, f, plastic))| {
            *x += *v * dt;
            let settled;
            (settled, *plastic) = settle(law, swell.seen(i, *f), *plastic, *c * dt);
            *f = settled * swell.at(i);
        });
}

/// A liquid point's volume ratio `j` nudged toward the one its grid
/// neighbourhood shows (`fill`: how full the cells around it are), when
/// that one says it is squeezed. Integrating the volume alone loses it
/// slowly under shear; the grid can't see stretching, so only
/// compression counts (as in the reference).
fn grid_volume(j: f32, fill: f32) -> f32 {
    let seen = 1.0 / fill.max(TINY);
    if seen < 1.0 {
        j + (seen - j) * GRID_VOLUME_MIX
    } else {
        j
    }
}

/// How far each iteration moves a liquid's volume ratio toward the
/// grid's (the reference's 0.1).
const GRID_VOLUME_MIX: f32 = 0.1;

/// The lattice of a material body: its planes before the domain's corner
/// and all its planes, along each axis.
fn lattice_of(d: &MpmDesc) -> ([usize; 3], [usize; 3]) {
    let n = d.grid_dims();
    let reach = |side: usize| if d.open_sides[side] { GROW_REACH } else { 0 };
    let lead = [0, 1, 2].map(|a| reach(2 * a));
    let dims = [0, 1, 2].map(|a| n[a] + reach(2 * a) + reach(2 * a + 1));
    (lead, dims)
}

fn whole(n: [usize; 3]) -> Vector {
    Vector::from_array(n.map(|n| n as f32))
}

/// Where points may be: a cell inside the domain box.
fn safe_box(origin: Vector, dims: [usize; 3], dx: f32) -> (Vector, Vector) {
    let last = Vector::new(
        (dims[0] - 2) as f32,
        (dims[1] - 2) as f32,
        (dims[2] - 2) as f32,
    );
    (origin + Vector::splat(dx), origin + last * dx)
}

/// How far outside its bounding box a point or node may still be behind
/// collider `c`: a surface collider's contact band reaches `band` behind
/// it, and behind a mesh whose normals face in (a glass, a bowl) is
/// outside its box. Without this, grains that slipped past the corner of
/// a glass's floor were never put back.
fn behind(c: &MpmCollider, band: f32) -> f32 {
    if c.thin { band } else { 0.0 }
}

/// How grid nodes meet bodies in a substep.
#[derive(Clone, Copy)]
pub(super) struct Hold {
    /// Coulomb friction.
    pub friction: f32,
    /// The material's adhesion as the m/s it takes off a node of unit
    /// mass leaving a body it touches.
    pub grip: f32,
    /// The substep's length.
    pub dt: f32,
}

/// How far in front of a surface collider (cells) a node meets it: it may
/// close the gap within the substep but not cross it. A band that stopped
/// every node half a cell in front of the surface held the material off
/// it, which choked narrow openings (an hourglass neck three cells wide
/// let through a fifth of the sand). The card does the same
/// (`mpm_world_gpu.rs`'s `GAP_CELLS`).
const SURFACE_GAP_CELLS: f32 = 1.0;

/// [`coulomb`] for a node a gap in front of a surface, which it may close
/// at up to `room` (m/s) within the substep but not cross; Coulomb
/// friction takes `friction` × what is stopped off the slide (the card's
/// `coulomb_gap`).
fn coulomb_gap(v: Vector, surface: Vector, n: Vector, room: f32, friction: f32) -> Vector {
    let relative = v - surface;
    let normal_part = relative.dot(n);
    let into = normal_part + room;
    if into >= 0.0 {
        return v;
    }
    let slide = relative - n * normal_part;
    let slide_len = slide.length();
    let kept = if slide_len <= -friction * into || slide_len <= TINY {
        Vector::ZERO
    } else {
        slide * (1.0 + friction * into / slide_len)
    };
    surface - n * room + kept
}

/// [`coulomb`] for a node that touches the surface and is held to it:
/// up to `pull` (m/s) of its velocity away from it is taken off, and that
/// hold presses like a normal force for the friction along it. What the
/// hold doesn't spend pulling it back also holds it against sliding, so
/// sticky material stays on a wall instead of running down it.
fn stick(v: Vector, surface: Vector, n: Vector, friction: f32, pull: f32) -> Vector {
    let relative = v - surface;
    let away = relative.dot(n);
    if pull <= 0.0 {
        return coulomb(v, surface, n, friction);
    }
    let held = away.clamp(0.0, pull);
    let pressed = (-away).max(0.0);
    let slide = relative - n * away;
    let slide_len = slide.length();
    let grip = friction * (held + pressed) + (pull - held);
    let kept = if slide_len <= grip || slide_len <= TINY {
        Vector::ZERO
    } else {
        slide * (1.0 - grip / slide_len)
    };
    surface + n * (away.max(0.0) - held) + kept
}

/// A velocity that may not move into a surface (normal `n`, moving at
/// `surface`): the part into it goes, and Coulomb friction takes
/// `friction` × that much off the slide along it.
fn coulomb(v: Vector, surface: Vector, n: Vector, friction: f32) -> Vector {
    let relative = v - surface;
    let into = relative.dot(n);
    if into >= 0.0 {
        return v;
    }
    let slide = relative - n * into;
    let slide_len = slide.length();
    let kept = if slide_len <= -friction * into || slide_len <= TINY {
        Vector::ZERO
    } else {
        slide * (1.0 + friction * into / slide_len)
    };
    surface + kept
}

/// The outward normal of surface collider `c` (posed at `pose`) and node
/// `at`'s signed distance from it (positive in front) when the node lies
/// in its contact band: at most `front` cells in front of a triangle or
/// up to `THIN_DEPTH_CELLS` behind it, over the triangle rather than past
/// the mesh's edge. A node exactly on the surface counts too, which a
/// solid's inside test can't see.
fn surface_contact(
    c: &MpmCollider,
    pose: &RPose,
    at: Vector,
    dx: f32,
    front: f32,
) -> Option<(Vector, f32)> {
    let mesh = c.shape.as_trimesh()?;
    let local = pose.inverse_transform_point(at);
    // Nothing further than this can be in the band: the search for the
    // nearest triangle stops there.
    let reach = dx * (THIN_DEPTH_CELLS.max(front).powi(2) + 0.25).sqrt() * BAND_REACH_SLACK;
    let (proj, (triangle, _)) =
        mesh.project_local_point_and_get_location_with_max_dist(local, false, reach)?;
    let n = mesh.triangle(triangle).normal()?;
    let offset = local - proj.point;
    let signed = offset.dot(n);
    if signed > front * dx || signed < -THIN_DEPTH_CELLS * dx {
        return None;
    }
    if (offset - n * signed).length() > 0.5 * dx {
        return None;
    }
    Some((pose.rotation * n, signed))
}

/// How far (cells) a point is from the lattice node nearest it at most:
/// half a cell's diagonal.
const NODE_TO_POINT_CELLS: f32 = 0.866_025_4;

/// A little more than the band's corner distance, so rounding can't cut
/// off a node the band would take.
const BAND_REACH_SLACK: f32 = 1.01;

/// A surface collider for the grid: the triangles with duplicate points
/// merged and Parry's pseudo-normals (`ORIENTED`); a mesh Parry can't
/// orient collides as given.
fn oriented_trimesh(points: &[crate::setup::Vec3], triangles: &[[u32; 3]]) -> Option<SharedShape> {
    let vertices: Vec<Vector> = points
        .iter()
        .map(|p| Vector::new(p[0], p[1], p[2]))
        .collect();
    let flags = TriMeshFlags::ORIENTED | TriMeshFlags::MERGE_DUPLICATE_VERTICES;
    SharedShape::trimesh_with_flags(vertices.clone(), triangles.to_vec(), flags)
        .or_else(|_| SharedShape::trimesh(vertices, triangles.to_vec()))
        .ok()
}

/// The start points of a material body.
fn prepare(desc: MpmDesc, seed: u64) -> Result<MpmRun> {
    let id = desc.id.0;
    let positions = match &desc.source {
        MpmSource::Points { points } => points.clone(),
        MpmSource::Mesh { points, triangles } => {
            fill_mesh(points, triangles, desc.spacing, desc.jitter, seed ^ mix(id))?
        }
    };
    if positions.is_empty() {
        return Err(PhysicsError::InvalidSetup(format!(
            "material body {id}: the source mesh holds no points at this spacing (is it closed?)"
        )));
    }
    if positions.len() > MAX_MPM_POINTS {
        return Err(PhysicsError::InvalidSetup(format!(
            "material body {id}: filling the mesh makes more than {MAX_MPM_POINTS} points"
        )));
    }
    let (lead, dims) = lattice_of(&desc);
    let first = vector(desc.grid_corner()) - whole(lead) * desc.cell_size;
    let (lo, hi) = safe_box(first, dims, desc.cell_size);
    let positions: Vec<_> = positions
        .iter()
        .map(|&p| array(vector(p).clamp(lo, hi)))
        .collect();
    let law = Law::new(&desc);
    let n = positions.len();
    let volume = desc.spacing * desc.spacing * desc.spacing;
    let start = MpmFrame {
        mpm: desc.id,
        ids: (0..n as u32).collect(),
        positions,
        velocities: vec![desc.initial_velocity; n],
        affine: vec![[0.0; 9]; n],
        deformation: if law.keeps_deformation() {
            vec![Matrix::IDENTITY.to_cols_array(); n]
        } else {
            Vec::new()
        },
        plastic: vec![1.0; n],
        rest: Vec::new(),
        rest_distortion: Vec::new(),
        values: Values::default(),
    };
    let mut start = start;
    for (name, v) in &desc.values {
        *start.values.channel_mut(name, n) = vec![*v; n];
    }
    if let Some(settings) = &desc.rest {
        for &p in &start.positions {
            rest::start(settings, p, &mut start.rest, &mut start.rest_distortion);
        }
    }
    Ok(MpmRun {
        mass: desc.density * volume,
        volume,
        law,
        start,
        desc,
    })
}

/// One substep of every point's rest layers (`rest.rs`), with the point's
/// velocity gradient (MLS-MPM's affine matrix) where it now is.
fn advance_rest(run: &MpmRun, s: &State, points: &mut MpmFrame, dt: f32) {
    let Some(settings) = &run.desc.rest else {
        return;
    };
    let layers = settings.layers as usize;
    if points.rest.len() != layers * s.x.len() {
        return;
    }
    for i in 0..s.x.len() {
        let span = i * layers..(i + 1) * layers;
        rest::advance(
            settings,
            &mut points.rest[span.clone()],
            &mut points.rest_distortion[span],
            array(s.x[i]),
            &s.c[i].to_cols_array(),
            dt,
        );
    }
}

fn vector(v: [f32; 3]) -> Vector {
    Vector::new(v[0], v[1], v[2])
}

fn array(v: Vector) -> [f32; 3] {
    [v.x, v.y, v.z]
}

/// The substeps the first frame of `setup`'s first material body takes.
#[cfg(test)]
pub(crate) fn substeps_for(desc: &MpmDesc, setup: &SimSetup) -> u32 {
    let world = MpmWorld::new(setup, &mut ShapeCache::default())
        .unwrap()
        .unwrap();
    let run = &world.runs[0];
    world.substeps(run, &run.start, world.gravity * desc.gravity_scale)
}

#[cfg(test)]
mod reached_tests {
    use super::*;

    /// The reached nodes hold every stencil node, and none further than a
    /// block beside one, on narrow grids (a bit per node) and wide ones.
    #[test]
    fn reached_nodes_are_the_stencils_and_no_more() {
        for nx in [20, 64, 65, 150, 400] {
            let dims = [nx, 12, 9];
            let axes = dims.map(|n| Axis::range(n, 0, n));
            let grid = Lattice {
                dims,
                lead: [0; 3],
                size: dims,
                origin: Vector::ZERO,
                dx: 1.0,
                open: [false; 6],
                axes: &axes,
                still: None,
            };
            let far = nx as f32 - 2.0;
            let points = [
                Vector::new(1.0, 1.0, 1.0),
                Vector::new(far, 2.2, 1.4),
                Vector::new(far, 10.0, 7.0),
                Vector::new(0.4 * far, 5.6, 4.1),
            ];
            let mut reached = Reached::new(grid.dims);
            // What an earlier step reached is forgotten.
            reached.find(&grid, &[Vector::new(5.0, 8.0, 4.0)]);
            reached.find(&grid, &points);
            let touched = |i: usize, j: usize, k: usize, beside: usize| {
                points.iter().any(|&p| {
                    let b = stencil_in(&grid, p).0;
                    i + beside >= b[0]
                        && i <= b[0] + 2 + beside
                        && (b[1]..b[1] + 3).contains(&j)
                        && (b[2]..b[2] + 3).contains(&k)
                })
            };
            for k in 0..9 {
                for j in 0..12 {
                    let row: Vec<usize> = reached.runs(k * 12 + j, nx).flatten().collect();
                    for i in 0..nx {
                        let held = row.contains(&i);
                        assert!(held || !touched(i, j, k, 0), "{nx}: {i} {j} {k} missing");
                        let near = touched(i, j, k, reached.block - 1);
                        assert!(near || !held, "{nx}: {i} {j} {k} for nothing");
                    }
                }
            }
        }
    }
}
