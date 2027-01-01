//! Stepping cloth (stage 6). [`crate::Simulation`] runs it after the rigid
//! solver (and the particles) have stepped a frame: the bodies' poses at
//! the frame before and now are blended per substep, so cloth slides off
//! moving bodies too. Points, triangles and rope spans all keep out of
//! the bodies, so a thin rod can't slip between two points. With
//! `ClothDesc::push_bodies` the cloth pushes the bodies back
//! (`cloth_couple.rs`).
//!
//! XPBD in the "small steps" form: many substeps of one projection each,
//! Gauss-Seidel over the constraints in a fixed order, so a run is the
//! same bit for bit every time. Ported from aisPhysics (`cloth.py`,
//! XPBDCloth: stretch and bend pairs, long-range attachments, the strain
//! limit, pressure, aerodynamics, self-collision) under the MIT licence;
//! its copyright and permission notice is in LICENSES/MIT-aisPhysics.txt.
//! Collisions with bodies, friction and the per-point mass from triangle
//! areas are Operandi's own, and so are ropes (lines with bending at each
//! joint) and keeping the shape of a soft body (shape matching, after
//! Müller et al. 2005, with the rotation found as in Müller, Bender,
//! Chentanez and Macklin 2016, "A Robust Method to Extract the Rotational
//! Part of Deformations").

use std::collections::{BTreeMap, BTreeSet, BinaryHeap, HashSet};

use parry3d::math::{Matrix, Rotation};
use rapier3d::math::{Pose as RPose, Vector};
use rapier3d::parry::bounding_volume::BoundingVolume;
use rapier3d::parry::query;
use rapier3d::parry::shape::{Segment, Shape, Triangle};
use rapier3d::prelude::SharedShape;

use std::sync::{Arc, Mutex};

use crate::abort::Abort;
use crate::carry::Afloat;
use crate::clock::{Clock, Slice};
use crate::cloth::{ClothDesc, ClothFrame, ClothId, ClothSolver};
use crate::cloth_attach::{self, Attached, Meets, Span};
use crate::cloth_drive::{self, Drive};
use crate::cloth_extension::{self as extension, Extensions};
use crate::cloth_hold::{self, Held};
use crate::cloth_tear;
use crate::error::Result;
use crate::forces::{ForceField, Probe};
use crate::mpm_world::couple as carry;
use crate::mpm_world::{Mover, Pushed};
use crate::particle_world::{blend, blend_poses};
use crate::rapier_solver::{rapier_pose, shared_shape};
use crate::results::FrameState;
use crate::rule_fields::Fields;
use crate::setup::{BodyId, IDENTITY_QUAT, Pose, SimSetup};
use crate::shape_cache::ShapeCache;
use crate::strand_run::StrandRun;

#[path = "cloth_carried.rs"]
mod carried;
#[path = "cloth_couple.rs"]
mod couple;
#[cfg(feature = "gpu")]
#[path = "cloth_world_gpu.rs"]
mod gpu;
#[path = "cloth_grains.rs"]
mod grains;
#[path = "cloth_mesh_spans.rs"]
mod mesh_spans;
use grains::Grains;
#[path = "cloth_cloth.rs"]
mod between;
#[path = "cloth_inside.rs"]
mod inside;
use between::{Others, take_pushes};

/// What reaches a cloth from outside its own world this frame.
#[derive(Clone, Copy, Default)]
struct Outside<'a> {
    /// The liquid there and the pressure it gave (`cloth_liquid.rs`).
    liquid: Option<(&'a LiquidField, &'a [Vector])>,
    /// The material's and the other cloths' pushes (`cloth_grains.rs`).
    grains: Option<&'a Grains>,
    /// The other cloths (`cloth_cloth.rs`).
    cloths: Option<&'a Others>,
}
use crate::cloth_liquid::{LiquidField, LiquidOf, Sheet, wet_cloth};
use couple::{Press, Reaction};

/// Shorter than this an edge or a distance counts as zero, metres.
const TINY: f32 = 1.0e-9;
/// A point this share of the thickness further from a body than the
/// thickness still touches it, for friction.
const TOUCH_SLACK: f32 = 0.01;
/// VBD looks for bodies this many thicknesses around each point.
const CONTACT_REACH: f32 = 2.0;
/// A point of a cloth tied to a body that starts this many thicknesses
/// from it, or inside it, doesn't meet it (`tied_start`).
const TIED_REACH: f32 = 2.0;
/// The most a point is moved by a contact, as a share of the contact's
/// push. A place that sits almost on a pinned point (where it can't move)
/// would otherwise throw the point beside it by the push over its tiny
/// weight there: a soft ball pinned where it rests on the floor blew up
/// to NaN in its first frame (#2531). An even
/// triangle's points move by at most about 1.4 times the push, so this
/// leaves those as they were.
const MAX_PUSH_SHARE: f32 = 2.0;
/// Passes of the strain limit per substep (a few converge the cap).
const STRAIN_PASSES: usize = 4;
/// Iterations finding the rest shape's turn per substep (from the last
/// substep's, so a few suffice).
const ROTATION_PASSES: usize = 8;
/// The same at a frame's first substep, which starts from no turn so a
/// resumed frame gives the same result; the iteration stops early once
/// it has converged.
const FIRST_ROTATION_PASSES: usize = 64;

/// Where the points were at a substep's start, and where they would be
/// now with nothing holding them.
#[derive(Clone, Copy)]
struct Moves<'a> {
    prev: &'a [Vector],
    predicted: &'a [Vector],
    /// Where the springs' solve left them, before self-collision.
    solved: &'a [Vector],
    /// VBD's contact planes (empty for XPBD).
    planes: &'a [Option<crate::cloth_vbd::Plane>],
    /// The points attached to bodies, which don't meet their own body.
    attached: &'a [Attached],
}

/// One body collider as cloth sees it.
struct ClothCollider {
    body: BodyId,
    shape: SharedShape,
    offset: RPose,
}

/// A cloth and everything worked out once from its rest shape.
struct ClothRun {
    desc: ClothDesc,
    inv_mass: Vec<f32>,
    mass: Vec<f32>,
    /// Stretch pairs (each edge once) and bend pairs (the two points
    /// across each inner edge), with their rest lengths.
    edges: Vec<(u32, u32, f32)>,
    bends: Vec<(u32, u32, f32)>,
    /// Pinned points in the pin frame's space at the start frame.
    pins: Vec<(u32, Vector)>,
    /// Per point the rest distance along the cloth to its nearest pin and
    /// that pin (long-range attachments); empty without tethers.
    tethers: Vec<(f32, u32)>,
    /// The start volume (pressure).
    volume: f32,
    /// Whether the triangles make a closed surface (cloth_hold.rs).
    closed: bool,
    /// m³ of liquid the cloth holds this frame and keeps room for; 0 when
    /// it holds none.
    hold: f32,
    /// Point pairs that share an edge, skipped by self-collision.
    neighbours: HashSet<(u32, u32)>,
    /// Each point's rest place from the rest shape's centre of mass
    /// (keeping the shape); empty when that is off.
    rest: Vec<Vector>,
    /// Per stretch and bend pair, its spring's share of the cloth's
    /// stiffness (from the points' `stiffness`); empty when all are 1.
    edge_scale: Vec<f32>,
    bend_scale: Vec<f32>,
    /// The springs as VBD sees them; `None` with XPBD.
    springs: Option<crate::cloth_vbd::Springs>,
    /// The solvers that add to this cloth (`cloth_extension.rs`).
    extensions: Extensions,
    /// What the extensions ask of the world itself (carried points,
    /// points that don't touch bodies, displaced volumes); `None` when
    /// none asks, so a plain cloth's loops check nothing more.
    extras: Option<Arc<extension::Extras>>,
    /// The lines as Cosserat rods (their bend and twist).
    rods: Arc<crate::cloth_rod::Rods>,
    /// The lines as strands (strands.rs); `None` without
    /// `ClothDesc::strands`.
    strands: Option<Arc<StrandRun>>,
    /// Which points start too near a body the cloth is tied to to meet it
    /// (`cloth_attach::TiedStart`).
    tied: Arc<cloth_attach::TiedStart>,
    /// The cloth with its burnt points' and torn springs' triangles and
    /// lines gone, for the points last burnt (`ClothFrame::removed`) and
    /// the springs last torn: made again only when more burn or tear, and
    /// the same from any frame with those gone.
    cut: Mutex<Option<CutKey>>,
}

/// What a cut cloth was cut by, and the cut cloth.
type CutKey = (Vec<bool>, Vec<[u32; 2]>, Arc<ClothRun>);

impl ClothRun {
    /// This cloth without the triangles, lines and pins on a `removed`
    /// point, and without the triangles and lines on a `torn` spring, and
    /// without its pressure; burnt points stay where they are. Its rest lengths and masses come
    /// from the rest shape, so it is the same however the cut got there.
    fn cut(&self, removed: &[bool], torn: &[[u32; 2]]) -> Arc<ClothRun> {
        let mut cached = self.cut.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((mask, springs, run)) = cached.as_ref()
            && mask == removed
            && springs == torn
        {
            return run.clone();
        }
        let gone = |i: u32| removed.get(i as usize).copied().unwrap_or(false);
        let keep = |p: &[u32]| !p.iter().any(|&i| gone(i)) && !cloth_tear::on_torn(p, torn);
        let mut desc = self.desc.clone();
        desc.triangles.retain(|t| keep(t));
        desc.lines.retain(|l| keep(l));
        desc.pinned.retain(|&i| !gone(i));
        // A cut cloth is open: it no longer holds a volume to keep, and
        // the volume of an open mesh would push it about.
        desc.pressure = None;
        let extensions = (self.extensions.iter())
            .map(|e| e.cut(&gone).unwrap_or_else(|| e.clone()))
            .collect();
        let mut left = prepare(desc, extensions);
        left.tied = self.tied.clone();
        // A tear splits the cloth but loses none of it: a point on a tear
        // keeps the mass it had before (the gap's triangles belong to the
        // sides). Left with only a sliver's mass, a stretched point would
        // snap back far faster than the cloth can (hundreds of m/s in a
        // slow-motion substep). A point left with no triangle or line
        // keeps its own mass and falls loose; burnt points stay put.
        let unburnt = point_masses(&self.desc, |p| !p.iter().any(|&i| gone(i)));
        // Masses an extension gives are its own, not the triangles'.
        let own = extension::replace_springs(&self.extensions);
        for (i, &kept) in unburnt.iter().enumerate() {
            if own || gone(i as u32) || self.inv_mass[i] == 0.0 {
                continue;
            }
            let mass = if kept > TINY { kept } else { self.mass[i] };
            if left.inv_mass[i] == 0.0 || mass > left.mass[i] {
                left.mass[i] = mass;
                left.inv_mass[i] = 1.0 / mass;
            }
        }
        let run = Arc::new(left);
        *cached = Some((removed.to_vec(), torn.to_vec(), run.clone()));
        run
    }

    /// This cloth for one frame of `drive`: held points get no inverse
    /// mass (so the springs hang from them) and the springs take the
    /// points' stiffness and rest scale.
    fn driven(&self, drive: &Drive) -> ClothRun {
        let held = drive.held_mask(self.mass.len());
        let inv_mass = (self.inv_mass.iter().zip(&held))
            .map(|(w, h)| if *h { 0.0 } else { *w })
            .collect();
        let shaped = self.rest_scaled(drive.rest_scale.as_deref());
        let (edges, bends, tethers, rest) = shaped.unwrap_or_else(|| {
            let own = (&self.edges, &self.bends, &self.tethers, &self.rest);
            (own.0.clone(), own.1.clone(), own.2.clone(), own.3.clone())
        });
        let scales = |pairs: &[Span]| -> Vec<f32> {
            drive.stiffness.as_ref().map_or_else(Vec::new, |s| {
                (pairs.iter())
                    .map(|&(i, j, _)| cloth_drive::pair_scale(s, i, j))
                    .collect()
            })
        };
        let (edge_scale, bend_scale) = (scales(&edges), scales(&bends));
        let springs = self.springs.as_ref().map(|_| {
            let groups = [
                (&edges[..], self.desc.stretch_compliance, &edge_scale[..]),
                (&bends[..], self.desc.bend_compliance, &bend_scale[..]),
            ];
            let own = !extension::replace_springs(&self.extensions);
            crate::cloth_vbd::Springs::new(self.mass.len(), if own { &groups } else { &[] })
        });
        let (stiffness, rest_scale) = (drive.stiffness.as_deref(), drive.rest_scale.as_deref());
        let extensions = (self.extensions.iter())
            .map(|e| e.driven(stiffness, rest_scale).unwrap_or_else(|| e.clone()))
            .collect();
        ClothRun {
            inv_mass,
            edges,
            bends,
            tethers,
            rest,
            edge_scale,
            bend_scale,
            springs,
            extensions,
            ..self.frame_copy()
        }
    }

    /// A copy of this cloth to change for one frame, without its cut.
    fn frame_copy(&self) -> ClothRun {
        ClothRun {
            desc: self.desc.clone(),
            inv_mass: self.inv_mass.clone(),
            mass: self.mass.clone(),
            edges: self.edges.clone(),
            bends: self.bends.clone(),
            pins: self.pins.clone(),
            tethers: self.tethers.clone(),
            volume: self.volume,
            closed: self.closed,
            hold: self.hold,
            neighbours: self.neighbours.clone(),
            rest: self.rest.clone(),
            edge_scale: self.edge_scale.clone(),
            bend_scale: self.bend_scale.clone(),
            springs: self.springs.clone(),
            extensions: self.extensions.clone(),
            extras: self.extras.clone(),
            rods: self.rods.clone(),
            strands: self.strands.clone(),
            tied: self.tied.clone(),
            cut: Mutex::new(None),
        }
    }

    /// This cloth for a frame in which it holds `held`: the liquid's mass
    /// rides on its free points, and it keeps room for the liquid.
    fn holding(&self, held: &Held) -> ClothRun {
        let mut run = self.frame_copy();
        for (i, add) in held.mass.iter().enumerate().take(run.mass.len()) {
            if run.inv_mass[i] > 0.0 {
                run.mass[i] += add;
                run.inv_mass[i] = 1.0 / run.mass[i];
            }
        }
        run.hold = held.volume;
        run
    }

    /// The stretch, bend and tether lengths and the kept shape of this
    /// cloth with each point's rest `scale`; `None` without one. The
    /// start volume stays: what a closed cloth holds doesn't change.
    fn rest_scaled(&self, scale: Option<&[f32]>) -> Option<RestShape> {
        let scale = scale?;
        let at = |i: usize| scale.get(i).copied().unwrap_or(1.0);
        let tethers = (self.tethers.iter().enumerate())
            .map(|(i, &(most, pin))| (most * 0.5 * (at(i) + at(pin as usize)), pin))
            .collect();
        let rest = (self.rest.iter().enumerate())
            .map(|(i, r)| *r * at(i))
            .collect();
        Some((
            cloth_drive::scaled_rest(&self.edges, scale),
            cloth_drive::scaled_rest(&self.bends, scale),
            tethers,
            rest,
        ))
    }
}

/// A cloth's stretch pairs, bend pairs, tethers and kept shape.
type RestShape = (Vec<Span>, Vec<Span>, Vec<(f32, u32)>, Vec<Vector>);

pub(crate) struct ClothWorld {
    cloths: Vec<ClothRun>,
    /// Each cloth's points attached to bodies (cloth_attach.rs), in point
    /// order, and the pairs of them on two bodies with the cloth's rest
    /// length between them (on XPBD cloth also each free point and its
    /// nearest point on a dynamic body, `cloth_attach::tethers`).
    attached: Vec<Vec<Attached>>,
    spans: Vec<Vec<Span>>,
    colliders: Vec<ClothCollider>,
    forces: ForceField,
    gravity: Vector,
    /// Simulated seconds of the step being taken: set by `pace` before
    /// each step, from `clock`.
    frame_seconds: f32,
    clock: Clock,
    /// The part of the frame being stepped (`pace_slice`).
    slice: Slice,
    /// The graphics card, when the solver's Compute setting asks for it
    /// and there is one; each cloth the card can take steps there
    /// (`cloth_world_gpu.rs`).
    #[cfg(feature = "gpu")]
    gpu: Option<std::sync::Arc<crate::cloth_gpu::ClothGpu>>,
    /// Whether the card stepped any frame.
    #[cfg(feature = "gpu")]
    used_gpu: std::sync::atomic::AtomicBool,
    /// The colliders' shapes as the card takes them (empty off the card).
    #[cfg(feature = "gpu")]
    card_shapes: crate::cloth_gpu_shapes::CardShapes,
    /// The liquids that drag and lift cloth that pushes bodies
    /// (`cloth_liquid.rs`).
    liquids: Vec<LiquidOf>,
    /// What the liquids' pressure did to the cloth this frame, per cloth,
    /// point and impulse (`push_by_liquid`).
    pressed: Vec<(ClothId, u32, [f32; 3])>,
    /// What sand, snow and the other materials did to the cloth this
    /// frame, per cloth, point and impulse (`push_by_grains`).
    grains: Vec<(ClothId, u32, [f32; 3])>,
    /// How much of the material leant on each point, kg
    /// (`weigh_by_grains`).
    grain_mass: Vec<(ClothId, u32, f32)>,
    /// How the material moved where it met each cloth point in that
    /// frame, m/s (`weigh_by_grains`).
    grain_flow: Vec<(ClothId, u32, [f32; 3])>,
    /// The cloths that meet other cloths (`cloth_cloth.rs`), and what
    /// they pushed on each other this frame, per cloth, point and impulse.
    sheets: Vec<crate::flip_cloth::ClothSheet>,
    /// The cloths whose ropes the others meet (`cloth_strands.rs`).
    strands: Vec<crate::cloth_strands::Strand>,
    between: Mutex<Vec<(ClothId, u32, Vector)>>,
    /// And how much of the pushing cloth leant on each point, kg.
    /// The most in any one substep.
    between_mass: Mutex<BTreeMap<(ClothId, u32), f32>>,
}

impl ClothWorld {
    /// Takes the step length of the step into `frame` from the clock
    /// (slow motion, clock.rs). The stepper calls it before each step.
    pub fn pace(&mut self, frame: i32) {
        self.pace_slice(frame, Slice::WHOLE);
    }

    /// Like `pace`, for only `slice` of the frame: the cloth takes turns
    /// with a material through the frame (`stepper_slices.rs`).
    pub(crate) fn pace_slice(&mut self, frame: i32, slice: Slice) {
        self.frame_seconds = (self.clock.step_seconds(frame) * f64::from(slice.share())) as f32;
        self.slice = slice;
    }

    /// The substeps of the slice being stepped.
    fn substeps_of(&self, d: &ClothDesc) -> u32 {
        self.slice.substeps(d.substeps)
    }

    /// How many slices the frame is cut into when the cloth takes turns
    /// with a material (`stepper_slices.rs`): one per substep, at most
    /// `most`, the fewest any cloth that pushes takes.
    pub(crate) fn slices(&self, most: u32) -> u32 {
        (self.cloths.iter())
            .filter(|c| c.desc.push_bodies || c.desc.meets_cloths())
            .map(|c| c.desc.substeps.min(most))
            .min()
            .unwrap_or(1)
            .max(1)
    }

    /// Whether two cloths here meet each other (`cloth_cloth.rs`): both
    /// meet cloths and aren't tied to the same body. Tied ones don't meet,
    /// and slicing them for nothing let the body they hang on move only
    /// between slices, so their leaves lagged off it.
    pub(crate) fn meets_itself(&self) -> bool {
        let meeting: Vec<ClothId> = (self.cloths.iter())
            .filter(|c| c.desc.meets_cloths())
            .filter(|c| self.sheets.iter().any(|s| s.cloth == c.desc.id))
            .map(|c| c.desc.id)
            .collect();
        (meeting.iter().enumerate())
            .any(|(i, a)| meeting[i + 1..].iter().any(|b| !self.tied_together(*a, *b)))
    }

    /// `None` when the setup has no cloth.
    pub fn new(setup: &SimSetup, shapes: &mut ShapeCache) -> Result<Option<ClothWorld>> {
        if setup.cloths.is_empty() {
            return Ok(None);
        }
        let mut descs = setup.cloths.clone();
        descs.sort_by_key(|c| c.id);
        let colliders: Vec<ClothCollider> = setup
            .colliders
            .iter()
            .filter_map(|c| {
                let shape = shapes.get_or_build(&c.shape, || shared_shape(&c.shape))?;
                Some(ClothCollider {
                    body: c.body,
                    shape,
                    offset: rapier_pose(c.offset),
                })
            })
            .collect();
        let s = &setup.settings;
        #[cfg(feature = "gpu")]
        let gpu = (s.compute == crate::setup::Compute::Gpu)
            .then(crate::cloth_gpu::cloth_gpu)
            .flatten();
        #[cfg(feature = "gpu")]
        let card_shapes = match gpu {
            Some(_) => crate::cloth_gpu_shapes::CardShapes::of(
                colliders
                    .iter()
                    .map(|c: &ClothCollider| &*c.shape as &dyn rapier3d::parry::shape::Shape),
            ),
            None => Default::default(),
        };
        let mass_of = |body: BodyId| {
            let spec = (setup.bodies.iter()).find(|b| b.id == body).map(|b| b.mass);
            let shapes = (colliders.iter()).filter(|c: &&ClothCollider| c.body == body);
            spec.map_or(0.0, |spec| {
                cloth_attach::body_mass(spec, shapes.map(|c| &c.shape))
            })
        };
        let attached: Vec<Vec<Attached>> = (descs.iter())
            .map(|d| cloth_attach::attached(d, setup, mass_of))
            .collect();
        let cloths = (descs.into_iter().zip(&attached))
            .map(|(d, a)| {
                let mut run = extended(d)?;
                cloth_attach::weigh(a, &run.mass, &mut run.inv_mass);
                run.tied = Arc::new(tied_start(&run, a, &colliders, setup));
                Ok(run)
            })
            .collect::<Result<Vec<ClothRun>>>()?;
        let spans = (cloths.iter().zip(&attached))
            .map(|(run, a)| {
                let n = run.desc.points.len();
                let along = |p: u32| {
                    geodesic_to_pins(n, &run.edges, &[p])
                        .into_iter()
                        .map(|d| d.0)
                        .collect()
                };
                let mut spans = cloth_attach::spans(a, along);
                let dynamic: Vec<u32> = (a.iter().filter(|t| t.dynamic)).map(|t| t.point).collect();
                // VBD solves each point with its springs' full stiffness and
                // holds such a chain already; held straight too, it fights them.
                let xpbd = matches!(run.desc.solver, ClothSolver::Xpbd);
                if xpbd && !dynamic.is_empty() && run.desc.stretch_compliance <= 0.0 {
                    let nearest = geodesic_to_pins(n, &run.edges, &dynamic);
                    spans.extend(cloth_attach::tethers(a, &nearest));
                }
                spans
            })
            .collect();
        Ok(Some(ClothWorld {
            cloths,
            attached,
            spans,
            colliders,
            forces: ForceField::new(&setup.forces, &[], &Clock::new(s)),
            gravity: vector(s.gravity),
            frame_seconds: s.frame_rate.frame_seconds() as f32,
            clock: Clock::new(s),
            slice: Slice::WHOLE,
            #[cfg(feature = "gpu")]
            gpu,
            #[cfg(feature = "gpu")]
            used_gpu: Default::default(),
            #[cfg(feature = "gpu")]
            card_shapes,
            liquids: LiquidOf::of(&setup.flips),
            pressed: Vec::new(),
            grains: Vec::new(),
            grain_mass: Vec::new(),
            grain_flow: Vec::new(),
            sheets: crate::flip_cloth::ClothSheet::meeting(&setup.cloths),
            strands: crate::cloth_strands::Strand::of(&setup.cloths),
            between: Mutex::new(Vec::new()),
            between_mass: Mutex::new(BTreeMap::new()),
        }))
    }

    /// What the material's points did to the cloth in the frame about to
    /// be stepped (the material steps first; `cloth_grains.rs`).
    pub fn push_by_grains(&mut self, grains: Vec<(ClothId, u32, [f32; 3])>) {
        self.grains = grains;
    }

    /// More pushes for the frame about to be stepped, on top of the
    /// material's (the particles', `particle_cloth.rs`).
    pub fn add_grains(&mut self, more: Vec<(ClothId, u32, [f32; 3])>) {
        self.grains.extend(more);
    }

    /// How much material leant on each cloth point in that frame, kg
    /// (`cloth_grains.rs`): the point carries that along. Points left out
    /// are laden by what their push would hold up. `flow`: how the
    /// material moved where it met each point (m/s): no push takes a point
    /// past it.
    pub fn weigh_by_grains(
        &mut self,
        masses: Vec<(ClothId, u32, f32)>,
        flow: Vec<(ClothId, u32, [f32; 3])>,
    ) {
        self.grain_mass = masses;
        self.grain_flow = flow;
    }

    /// What the liquids' pressure did to the cloth in the frame about to
    /// be stepped (the liquid steps first).
    pub fn push_by_liquid(&mut self, pressed: Vec<(ClothId, u32, [f32; 3])>) {
        self.pressed = pressed;
    }

    /// Every cloth in its start shape, moving at its Start Velocity.
    pub fn start(&self) -> Vec<ClothFrame> {
        self.cloths
            .iter()
            .map(|c| {
                let n = c.desc.points.len();
                let mut values = crate::values::Values::default();
                for (name, v) in &c.desc.values {
                    values.channel_mut(name, n).fill(*v);
                }
                ClothFrame {
                    cloth: c.desc.id,
                    positions: c.desc.points.clone(),
                    velocities: c.desc.start_velocities(),
                    values,
                    torn: Vec::new(),
                    turns: Vec::new(),
                    spins: Vec::new(),
                }
            })
            .collect()
    }

    /// Whether any cloth pushes bodies.
    pub fn pushes_bodies(&self) -> bool {
        (self.cloths.iter()).any(|c| c.desc.push_bodies && c.desc.collide)
            || (self.attached.iter().flatten()).any(|a| a.dynamic)
    }

    /// Steps every cloth from the frame before into `frame`. `before` and
    /// `now` are the bodies at those frames, `movers` the dynamic ones as
    /// the solver left them. Returns how far the cloth pushed them, to be
    /// done in order. Told to give up by `abort`, it leaves between two
    /// substeps with the state part-way.
    pub fn step(
        &self,
        state: &mut [ClothFrame],
        (before, now): (&FrameState, &FrameState),
        mut movers: Vec<Mover>,
        (frame, air): (i32, &Fields),
        abort: &Abort,
    ) -> Vec<Pushed> {
        let mut pushes = Vec::new();
        // The next cloth meets the bodies where this one left them.
        let mut now = std::borrow::Cow::Borrowed(now);
        let field = (!self.liquids.is_empty()).then(|| LiquidField::new(&self.liquids, &now));
        // Where the frame before left every cloth (`cloth_cloth.rs`).
        let start = self.cloths_meet().then(|| state.to_vec());
        let cloths = self.cloths.iter().zip(&self.attached).zip(&self.spans);
        for (((run, attached), spans), cloth) in cloths.zip(state.iter_mut()) {
            let removed = cloth.removed();
            let whole = removed.is_empty() && cloth.torn.is_empty();
            let cut = (!whole).then(|| run.cut(&removed, &cloth.torn));
            let run = cut.as_deref().unwrap_or(run);
            let x: Vec<Vector> = cloth.positions.iter().map(|p| vector(*p)).collect();
            let drive = Drive::of(&cloth.values, &x, &run.desc.points);
            let own = (drive.as_ref())
                .filter(|d| d.reshapes())
                .map(|d| run.driven(d));
            let run = own.as_ref().unwrap_or(run);
            let meets = whole && run.closed && run.desc.push_bodies && run.desc.collide;
            let held = (field.as_ref().filter(|_| meets))
                .and_then(|f| cloth_hold::held(f, &run.desc.triangles, &x));
            let holding = held.as_ref().map(|h| run.holding(h));
            let run = holding.as_ref().unwrap_or(run);
            if let Some(f) = field.as_ref().filter(|_| run.desc.push_bodies) {
                cloth_hold::mark(&mut cloth.values, held.is_some(), f, &x);
            }
            let fall = self.gravity * run.desc.gravity_scale;
            let n = cloth.positions.len();
            let (pushed, leant) = take_pushes(cloth);
            let grains = (Grains::of(
                (&self.grains, &pushed),
                (&self.grain_mass, &leant),
                &self.grain_flow,
                (&run.mass, &cloth.velocities),
                (run.desc.id, n),
                fall,
                self.frame_seconds,
            ))
            .filter(|_| run.desc.push_bodies || run.desc.meets_cloths());
            let others = start.as_deref().and_then(|s| self.others(run, s));
            let laden = grains.as_ref().map(|g| run.laden(&g.load));
            let run = laden.as_ref().unwrap_or(run);
            let mut afloat = self.carry(&run.desc, attached, cloth, (before, &now), &movers);
            let states = (before, now.as_ref());
            let mut pressed = vec![Vector::ZERO; cloth.positions.len()];
            for (id, p, v) in &self.pressed {
                if *id == run.desc.id && (*p as usize) < pressed.len() {
                    pressed[*p as usize] += vector(*v);
                }
            }
            let outside = Outside {
                liquid: (field.as_ref())
                    .filter(|_| run.desc.push_bodies)
                    .map(|f| (f, pressed.as_slice())),
                grains: grains.as_ref(),
                cloths: others.as_ref(),
            };
            // The card can't tell a body how hard the cloth pushed it, feel
            // a liquid, sand or another cloth or hold points on bodies, so
            // such a cloth steps on the CPU.
            #[cfg(feature = "gpu")]
            let on_card = afloat.carried.is_empty()
                && outside.liquid.is_none()
                && outside.grains.is_none()
                && outside.cloths.is_none()
                && attached.is_empty()
                && run.desc.strands.is_none()
                && run.desc.surface.is_none()
                && self.slice == Slice::WHOLE
                && self.step_on_gpu(run, drive.as_ref(), cloth, states, frame);
            #[cfg(not(feature = "gpu"))]
            let on_card = false;
            if !on_card {
                self.step_cloth(
                    (run, attached, spans),
                    (drive.as_ref(), outside),
                    cloth,
                    states,
                    (frame, air, abort),
                    &mut afloat,
                );
            }
            if let Some(s) = run.strands.as_deref() {
                s.drive_children(cloth, self.frame_seconds);
            }
            if abort.gave_up() {
                break;
            }
            if !abort.asked() {
                cloth_tear::tear(&run.edges, cloth);
            }
            let pushed = carry::pushes(&afloat.carried, &movers, |m| self.wakes_at(m));
            if !pushed.is_empty() {
                carry::move_on(&pushed, &mut movers, now.to_mut());
                pushes.extend(pushed);
            }
        }
        if let Some(start) = &start {
            self.resettle_cloths(start, state);
            self.share_contacts(start, state);
            self.keep_sides(start, state);
        }
        self.leave_pushes(state);
        pushes
    }

    fn step_cloth(
        &self,
        (run, attached, spans): (&ClothRun, &[Attached], &[Span]),
        (drive, outside): (Option<&Drive>, Outside),
        cloth: &mut ClothFrame,
        (before, now): (&FrameState, &FrameState),
        (frame, air, abort): (i32, &Fields, &Abort),
        afloat: &mut Afloat,
    ) {
        let d = &run.desc;
        let substeps = self.substeps_of(d);
        let h = self.frame_seconds / substeps as f32;
        let mut x: Vec<Vector> = cloth.positions.iter().map(|p| vector(*p)).collect();
        // Attached points start the frame on their bodies as the frame
        // before ended. Another cloth tied to the same body may have moved
        // it after this one stepped; taken for this cloth's own motion in
        // the first substep, that move came back as a pull on the body, and
        // two leaves on one light core spun it up until it blew apart.
        cloth_attach::snap(attached, None, (before, before), 0.0, &mut x);
        let mut v: Vec<Vector> = cloth.velocities.iter().map(|p| vector(*p)).collect();
        let n = x.len();
        let mut prev = x.clone();
        let start = x.clone();
        let (rest_points, piece) = self_rest(run, n);
        // Where each point would be this substep with nothing holding it
        // (after the forces, before the springs and the bodies).
        let mut predicted = x.clone();
        let mut solved = x.clone();
        let keep = 1.0 / (1.0 + d.damping * h);
        // Keep Shape is a share per frame; spread over the substeps.
        let shape_share = 1.0 - (1.0 - d.shape_stiffness).powf(1.0 / d.substeps.max(1) as f32);
        // The turn of the rest shape, found again from no turn each frame
        // so a resumed frame gives the same result.
        let mut turn = Rotation::IDENTITY;
        let mut colliders = Vec::new();
        // The self-contact pairs, found again only when the cloth has moved
        // far enough (`cloth_self::Near`).
        let mut near = crate::cloth_self::Near::default();
        let holding = cloth.values.get(crate::values::HOLDING);
        let mut more = extension::frames(&run.extensions, &x);
        // The ropes' turns (XPBD only: VBD ropes of light hair shook
        // without them already, and the rods' projections after the VBD
        // solve shook a resting curl apart).
        let rods = &run.rods;
        let mut turning = (!rods.is_empty() && run.springs.is_none())
            .then(|| rods.start(&cloth.turns, &cloth.spins));
        for k in 0..substeps {
            if abort.asked() {
                return;
            }
            let t = (k + 1) as f32 / substeps as f32;
            // Pinned points ride on their frame.
            let pin_frame = pin_pose(d, frame, self.slice.frame_t(t));
            // External velocity changes: gravity, forces, the air.
            let dv = self.velocity_changes(
                run,
                (drive, outside),
                (&x, &v, &cloth.values),
                (frame, t, air),
                h,
            );
            for i in 0..n {
                prev[i] = x[i];
                if run.inv_mass[i] > 0.0 {
                    v[i] = (v[i] + dv[i]) * keep;
                    x[i] += v[i] * h;
                }
            }
            place_pins(run, &pin_frame, (frame, t), &mut x);
            if let Some(at) = turning.as_mut() {
                rods.predict(at, keep, h);
            }
            if let Some(held) = drive.and_then(|d| d.held.as_deref()) {
                cloth_drive::hold(held, &start, t, &mut x);
            }
            let touches = d.collide && !self.colliders.is_empty();
            // With bodies carried, every body where this substep has it.
            let posed = ((touches || !attached.is_empty()) && !afloat.is_empty())
                .then(|| afloat.bodies_at((before, now), t, self.frame_seconds));
            // Attached points start the substep on their bodies.
            let mut anchors =
                cloth_attach::snap(attached, posed.as_ref(), (before, now), t, &mut x);
            cloth_attach::lead(attached, afloat, h, &mut anchors, &mut x);
            if touches {
                predicted.copy_from_slice(&x);
                let (before, now) = posed.as_ref().map_or((before, now), |p| (p, p));
                self.collider_poses(before, now, t, &mut colliders);
                self.tied_first(attached, &mut colliders);
            }
            let planes = if touches && run.springs.is_some() {
                self.contact_planes(run, &x, &colliders)
            } else {
                Vec::new()
            };
            solve_springs(run, &mut x, (h, &planes), &mut more);
            let held = (attached, posed.as_ref(), (before, now), t);
            hold_rods(
                run,
                turning.as_mut(),
                held,
                (pin_frame.rotation, frame, h),
                (&prev, &mut x),
            );
            if touches {
                solved.copy_from_slice(&x);
            }
            keep_volume(run, (outside.liquid.map(|l| l.0), holding), &prev, &mut x);
            if !run.rest.is_empty() {
                let passes = rotation_passes(k);
                keep_shape(run, (shape_share, passes), &mut turn, &mut x);
            }
            if !run.tethers.is_empty() {
                project_tethers(run, &mut x);
            }
            after_constraints(run, &mut more, (frame, t, h), (&mut x, &prev));
            cloth_attach::limit(spans, &run.inv_mass, &mut x);
            if let Some(goal) = drive.and_then(|d| d.goal.as_deref()) {
                cloth_drive::pull(goal, &run.inv_mass, substeps, &mut x);
            }
            if let Some(limit) = d.strain_limit {
                for _ in 0..STRAIN_PASSES {
                    limit_strain(&run.edges, limit, &run.inv_mass, &mut x);
                }
            }
            if d.self_collide && d.thickness > 0.0 {
                hold_layers_apart(run, (&rest_points, &piece), (&mut x, &mut prev), &mut near);
            }
            if touches {
                let moves = Moves {
                    prev: &prev,
                    predicted: &predicted,
                    solved: &solved,
                    planes: &planes,
                    attached,
                };
                let bodies = self.colliders.iter().map(|c| c.body);
                let mut reaction = Reaction::new(afloat, bodies, x.len());
                self.collide(run, &mut x, moves, &colliders, h, (afloat, &mut reaction));
                cloth_attach::pull(attached, &anchors, afloat, h, &mut x);
                if !afloat.is_empty() {
                    reaction.hand_over(afloat, h, &run.mass, &mut prev);
                }
            } else if !attached.is_empty() {
                cloth_attach::pull(attached, &anchors, afloat, h, &mut x);
                if !afloat.is_empty() {
                    afloat.move_on(h);
                }
            }
            if let Some(others) = outside.cloths {
                self.meet_cloths(run, others, (&mut x, &mut prev), h);
            }
            // Pinned points get their frame's velocity, so a cached frame
            // resumes exactly.
            for i in 0..n {
                v[i] = (x[i] - prev[i]) / h;
            }
            if let Some(at) = turning.as_mut() {
                rods.settle(at, h);
            }
        }
        if let Some(at) = &turning {
            (cloth.turns, cloth.spins) = rods.store(at);
        }
        cloth.positions = x.iter().map(|p| array(*p)).collect();
        cloth.velocities = v.iter().map(|p| array(*p)).collect();
    }

    /// What gravity, the forces, the air and an inflating drive change of
    /// each point's velocity over a substep of `h` seconds, `t` through
    /// `frame`.
    fn velocity_changes(
        &self,
        run: &ClothRun,
        (drive, outside): (Option<&Drive>, Outside),
        (x, v, values): (&[Vector], &[Vector], &crate::values::Values),
        (frame, t, air): (i32, f32, &Fields),
        h: f32,
    ) -> Vec<Vector> {
        let d = &run.desc;
        let n = x.len();
        let mut dv = vec![self.gravity * d.gravity_scale * h; n];
        // A cloth with air drag meets the wind through it: the wind moves
        // the air its triangles push against (so a flag flaps) instead of
        // pulling every point alike (which holds a flag stiff downwind).
        let aero = d.drag_normal > 0.0 || d.drag_tangent > 0.0;
        if !self.forces.is_empty() {
            let probes: Vec<Probe> = (0..n)
                .map(|i| Probe {
                    id: BodyId(d.id.0),
                    com: array(x[i]),
                    origin: array(x[i]),
                    rotation: IDENTITY_QUAT,
                    linear: array(v[i]),
                    angular: [0.0; 3],
                    mass: run.mass[i].max(TINY),
                })
                .collect();
            for (i, push) in self
                .forces
                .pushes_on_sheet(
                    &probes,
                    (Some(values), air),
                    frame,
                    self.slice.frame_t(t),
                    (h, aero),
                )
                .iter()
                .enumerate()
            {
                dv[i] += vector(push.linear);
            }
        }
        if aero {
            let points: Vec<_> = x.iter().map(|p| array(*p)).collect();
            let air = self.forces.wind_air(BodyId(d.id.0), &points, frame);
            let relative: Vec<Vector> =
                (v.iter().zip(&air)).map(|(v, a)| *v - vector(*a)).collect();
            aerodynamics(d, x, &relative, &run.inv_mass, h, &mut dv);
        }
        if let Some(pressure) = drive.and_then(|d| d.inflate.as_deref()) {
            cloth_drive::inflate(&d.triangles, pressure, x, &run.inv_mass, h, &mut dv);
        }
        if let Some(g) = outside.grains {
            g.apply(
                run,
                self.substeps_of(d),
                self.gravity * d.gravity_scale * h,
                &mut dv,
            );
        }
        if let Some((field, pressed)) = outside.liquid {
            let displaced = run.extras.as_deref().and_then(|e| e.displaced.as_deref());
            if let Some(displaced) = displaced {
                // A body floats by its volume, not its skin.
                let body = crate::solid_float::Body {
                    displaced,
                    mass: &run.mass,
                    inv_mass: &run.inv_mass,
                };
                crate::solid_float::float(field, &body, (x, v), self.gravity, h, &mut dv);
            } else {
                let sheet = Sheet {
                    triangles: &d.triangles,
                    pressed,
                    substeps: self.substeps_of(d),
                    thickness: d.thickness,
                    mass: &run.mass,
                    inv_mass: &run.inv_mass,
                };
                wet_cloth(field, &sheet, (x, v), self.gravity, h, &mut dv);
            }
        }
        dv
    }

    /// Every collider's pose at `t` through the step and its body's
    /// velocity, with its bounding box.
    fn collider_poses(
        &self,
        before: &FrameState,
        now: &FrameState,
        t: f32,
        out: &mut Vec<PosedCollider>,
    ) {
        out.clear();
        for (i, c) in self.colliders.iter().enumerate() {
            let Some(b) = now.body(c.body) else {
                continue;
            };
            let a = before.body(c.body).unwrap_or(b);
            let pose = blend(a, b, t) * c.offset;
            let aabb = c.shape.compute_aabb(&pose);
            out.push((
                i,
                pose,
                vector(b.velocity.linear),
                vector(b.velocity.angular),
                aabb,
            ));
        }
    }

    /// Pushes points out of bodies to `thickness` and takes friction off
    /// their slide along the body's surface.
    fn collide(
        &self,
        run: &ClothRun,
        x: &mut [Vector],
        moves: Moves,
        colliders: &[PosedCollider],
        h: f32,
        (afloat, reaction): (&Afloat, &mut Reaction),
    ) {
        let d = &run.desc;
        let r = d.thickness;
        let prev = moves.prev;
        // VBD's contact planes already stopped a point's fall in the
        // springs' solve: that much the body held it too.
        let planes = run.springs.is_some();
        // Resting points sit right at the thickness (VBD's contact planes
        // put them there): just past it they still touch.
        let reach = r * (1.0 + TOUCH_SLACK);
        for i in 0..x.len() {
            if run.inv_mass[i] <= 0.0 || !touches(run, i) {
                continue;
            }
            for (ci, pose, lin, ang, aabb) in colliders {
                if !aabb.loosened(r).contains_local_point(x[i]) {
                    continue;
                }
                let c = &self.colliders[*ci];
                let meets = run.tied.meets(c.body, i);
                if meets == Meets::Not {
                    continue;
                }
                if let Some(stop) = through_mesh(&*c.shape, pose, prev[i], x[i], r) {
                    x[i] = stop;
                }
                let proj = c.shape.project_point(pose, x[i], false);
                let offset = x[i] - proj.point;
                let distance = offset.length();
                let (normal, depth) = if proj.is_inside {
                    if distance <= TINY {
                        continue;
                    }
                    (-offset / distance, r + distance)
                } else if distance < reach && distance > TINY {
                    (offset / distance, (r - distance).max(0.0))
                } else {
                    continue;
                };
                let was = x[i];
                x[i] += normal * depth;
                // Friction: the slide relative to the body's surface this
                // substep shrinks by friction × how far the body held the
                // point back this substep: pushed out here, or how far the
                // point was headed into it (its fall), which VBD's contact
                // planes already stopped in the springs' solve and left
                // nothing to push out. Counting only the push out, VBD
                // cloth slid on almost unbraked. Other pushes (the springs,
                // self-collision) don't count: they aren't the body's.
                let into = (-normal.dot(moves.predicted[i] - prev[i])).max(0.0);
                // Under a loaded spot (the bottom edge of a standing sheet)
                // VBD's contact plane carried the weight of the cloth above
                // too: its penalty force, as the distance it would move the
                // point in a substep (CONTACT × how far the solve left the
                // point inside the plane). Without it a standing sheet
                // braked by one point's own weight and slid off sideways.
                let carried = moves.planes.get(i).copied().flatten().map_or(0.0, |p| {
                    crate::cloth_vbd::CONTACT * (-p.gap(moves.solved[i])).max(0.0)
                });
                let held = into.max(depth).max(carried);
                let surface = (*lin + ang.cross(proj.point - pose.translation)) * h;
                let velocity = (x[i] - prev[i]) / h;
                let moved = x[i] - prev[i] - surface;
                let slide = moved - normal * moved.dot(normal);
                let slide_len = slide.length();
                if slide_len > TINY {
                    let stop = (d.friction * held).min(slide_len);
                    x[i] -= slide * (stop / slide_len);
                }
                if meets == Meets::Tied {
                    // Moves with the cloth: neither pushed nor pushing.
                } else if reaction.carries(*ci) {
                    // Heading in relative to the body's surface: a body
                    // moving off stopped nothing.
                    let toward = -normal.dot(moves.predicted[i] - prev[i] - surface);
                    let stopped = if planes {
                        (toward.max(0.0) - depth).max(0.0)
                    } else {
                        0.0
                    };
                    let moved = x[i] - was + normal * stopped;
                    reaction.press(Press {
                        collider: *ci,
                        point: i,
                        at: proj.point,
                        normal,
                        depth,
                        gained: moved * (run.mass[i] / h),
                        velocity,
                        friction: d.friction,
                    });
                } else {
                    reaction.back(i, normal, surface / h);
                }
            }
        }
        self.collide_spans(
            run,
            (x, prev),
            moves.attached,
            colliders,
            h,
            (afloat, reaction),
        );
        self.collide_carried(run, (x, prev), colliders, h, (afloat, reaction));
    }

    /// Puts the bodies a cloth is tied to first, so every other body has
    /// the last word on where its points go. A tied body doesn't give way
    /// to its cloth: met last, a lettuce core resting on the floor pushed
    /// its own leaves down through it.
    fn tied_first(&self, attached: &[Attached], colliders: &mut [PosedCollider]) {
        if !attached.is_empty() {
            colliders.sort_by_key(|c| !cloth_attach::tied_to(attached, self.colliders[c.0].body));
        }
    }

    /// For VBD: each point's nearest body surface within twice the
    /// thickness, as a plane at the thickness (`cloth_vbd::Plane`).
    fn contact_planes(
        &self,
        run: &ClothRun,
        x: &[Vector],
        colliders: &[PosedCollider],
    ) -> Vec<Option<crate::cloth_vbd::Plane>> {
        let r = run.desc.thickness;
        let reach = CONTACT_REACH * r.max(TINY);
        x.iter()
            .enumerate()
            .map(|(i, &p)| {
                if run.inv_mass[i] <= 0.0 || !touches(run, i) {
                    return None;
                }
                let mut best: Option<(f32, crate::cloth_vbd::Plane)> = None;
                for (ci, pose, _, _, aabb) in colliders {
                    let c = &self.colliders[*ci];
                    if !aabb.loosened(reach).contains_local_point(p)
                        || run.tied.meets(c.body, i) == Meets::Not
                    {
                        continue;
                    }
                    let proj = c.shape.project_point(pose, p, false);
                    let offset = p - proj.point;
                    let distance = offset.length();
                    if distance <= TINY || (!proj.is_inside && distance > reach) {
                        continue;
                    }
                    let normal = if proj.is_inside { -offset } else { offset } / distance;
                    let signed = if proj.is_inside { -distance } else { distance };
                    if best.is_none_or(|(d, _)| signed < d) {
                        let plane = crate::cloth_vbd::Plane {
                            normal,
                            offset: normal.dot(proj.point) + r,
                        };
                        best = Some((signed, plane));
                    }
                }
                best.map(|(_, plane)| plane)
            })
            .collect()
    }

    /// Pushes triangles and rope spans out of bodies that poke between
    /// their points (a thin rod under a coarse cloth, a sharp box edge):
    /// the nearest place on the triangle or span moves out to
    /// `thickness`, shared among its points by their weight there and
    /// their mass (an XPBD contact on the barycentric point).
    fn collide_spans(
        &self,
        run: &ClothRun,
        (x, prev): (&mut [Vector], &[Vector]),
        attached: &[Attached],
        colliders: &[PosedCollider],
        h: f32,
        (afloat, reaction): (&Afloat, &mut Reaction),
    ) {
        let d = &run.desc;
        let r = d.thickness;
        let w = &run.inv_mass;
        // The whole cloth's box: a collider it doesn't reach needs no look
        // at any triangle (most of a big scene's colliders; review of #862).
        let Some(first) = x.first() else {
            return;
        };
        let (lo, hi) = (x.iter()).fold((*first, *first), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        let cloth = rapier3d::parry::bounding_volume::Aabb::new(lo, hi);
        for (ci, pose, lin, ang, aabb) in colliders {
            let near = aabb.loosened(r);
            if !near.intersects(&cloth) {
                continue;
            }
            let contact = Contact {
                pose,
                lin: *lin,
                ang: *ang,
                friction: d.friction,
                h,
            };
            let body = self.colliders[*ci].body;
            // A cloth tied to the body moves with it: it doesn't push it.
            let carried = reaction.carries(*ci) && !cloth_attach::tied_to(attached, body);
            // What the contact on `ids` gave the cloth there, to the body.
            let mut give = |ids: &[usize], weights: &[f32], was: &[Vector], x: &[Vector], at| {
                let mass: f32 = ids.iter().zip(weights).map(|(&i, b)| run.mass[i] * b).sum();
                let gained: Vec<(usize, Vector)> = (ids.iter().zip(was))
                    .map(|(&i, p)| (i, (x[i] - *p) * (run.mass[i] / h)))
                    .collect();
                reaction.add(afloat, *ci, at, &gained, mass);
            };
            let shape = &*self.colliders[*ci].shape;
            for tri in &d.triangles {
                let [a, b, c] = tri.map(|i| i as usize);
                let untouched = !(touches(run, a) || touches(run, b) || touches(run, c));
                if w[a] + w[b] + w[c] <= 0.0
                    || untouched
                    || run.tied.meets_all(body, &[a, b, c]) == Meets::Not
                {
                    continue;
                }
                let element = Triangle::new(x[a], x[b], x[c]);
                if !near.intersects(&element.local_aabb()) {
                    continue;
                }
                let found = mesh_spans::mesh_span_contact(&element, pose, shape, r)
                    .unwrap_or_else(|| span_contact(&element, pose, shape, r));
                let Some((point, normal, depth)) = found else {
                    continue;
                };
                let weights = barycentric(x[a], x[b], x[c], point);
                let was = [x[a], x[b], x[c]];
                contact.resolve(&[a, b, c], &weights, point, normal, depth, w, x, prev);
                if carried {
                    give(&[a, b, c], &weights, &was, x, point);
                }
            }
            for line in &d.lines {
                let [a, b] = line.map(|i| i as usize);
                let untouched = !(touches(run, a) || touches(run, b));
                if w[a] + w[b] <= 0.0
                    || untouched
                    || run.tied.meets_all(body, &[a, b]) == Meets::Not
                {
                    continue;
                }
                let element = Segment::new(x[a], x[b]);
                if !near.intersects(&element.local_aabb()) {
                    continue;
                }
                let Some((point, normal, depth)) = span_contact(&element, pose, shape, r) else {
                    continue;
                };
                let along = element.scaled_direction();
                let t =
                    ((point - x[a]).dot(along) / along.length_squared().max(TINY)).clamp(0.0, 1.0);
                let was = [x[a], x[b]];
                contact.resolve(&[a, b], &[1.0 - t, t], point, normal, depth, w, x, prev);
                if carried {
                    give(&[a, b], &[1.0 - t, t], &was, x, point);
                }
            }
        }
    }
}

/// Whether point `i` collides with bodies itself (an extension's cage
/// corner doesn't, `ClothExtension::touches_bodies`).
fn touches(run: &ClothRun, i: usize) -> bool {
    run.extras.as_deref().is_none_or(|e| e.touches(i))
}

/// Where a point that went from `from` to `to` this substep stops when
/// that way crosses a Mesh collider's surface: `r` off it on the side it
/// came from. A Mesh collider has no inside, so a point that went further
/// than its Thickness in one substep was past the surface before the
/// contact could see it: a soft ball with a Thickness of 4 mm fell
/// through a Mesh floor (#2516). Other shapes find a point inside them.
fn through_mesh(
    shape: &dyn Shape,
    pose: &RPose,
    from: Vector,
    to: Vector,
    r: f32,
) -> Option<Vector> {
    shape.as_trimesh()?;
    let travel = to - from;
    if travel.length() <= r {
        return None;
    }
    let ray = query::Ray::new(from, travel);
    let hit = shape.cast_ray_and_get_normal(pose, &ray, 1.0, false)?;
    let normal = hit.normal.normalize_or_zero();
    if normal == Vector::ZERO {
        return None;
    }
    let back = if normal.dot(travel) > 0.0 {
        -normal
    } else {
        normal
    };
    Some(ray.point_at(hit.time_of_impact) + back * r)
}

/// A body collider at a moment of the step: its index, pose, linear and
/// angular velocity, and bounding box.
type PosedCollider = (
    usize,
    RPose,
    Vector,
    Vector,
    rapier3d::parry::bounding_volume::Aabb,
);

/// Where a cloth triangle or span (in world space) comes closer than `r`
/// to a body: the place on it, the way out and how far.
fn span_contact(
    element: &dyn Shape,
    pose: &RPose,
    shape: &dyn Shape,
    r: f32,
) -> Option<(Vector, Vector, f32)> {
    let c = query::contact(&RPose::IDENTITY, element, pose, shape, r).ok()??;
    // How far the place on the element really is from the body. Parry's
    // own distance can be far off for an element lying flat along a
    // face: a triangle resting 1 cm over the ground came out 19 cm deep,
    // and the push threw the cloth 20 m up. Trust the place, measure the
    // depth again.
    let proj = shape.project_point(pose, c.point1, false);
    let apart = (c.point1 - proj.point).length();
    let dist = if proj.is_inside { -apart } else { apart };
    let depth = r - dist;
    (depth > 0.0).then_some((c.point1, -c.normal1, depth))
}

/// The weights of `p` (on the triangle) for its three corners.
fn barycentric(a: Vector, b: Vector, c: Vector, p: Vector) -> [f32; 3] {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d00, d01, d11) = (ab.dot(ab), ab.dot(ac), ac.dot(ac));
    let (d20, d21) = (ap.dot(ab), ap.dot(ac));
    let det = d00 * d11 - d01 * d01;
    if det.abs() <= TINY {
        return [1.0 / 3.0; 3];
    }
    let v = ((d11 * d20 - d01 * d21) / det).clamp(0.0, 1.0);
    let u = ((d00 * d21 - d01 * d20) / det).clamp(0.0, 1.0 - v);
    [1.0 - v - u, v, u]
}

/// A body a cloth triangle or span touches this substep.
struct Contact<'a> {
    pose: &'a RPose,
    lin: Vector,
    ang: Vector,
    friction: f32,
    h: f32,
}

impl Contact<'_> {
    /// Pushes the place weighted by `weights` on points `ids` out along
    /// `normal` by `depth`, then takes friction × `depth` off its slide
    /// along the body's surface, like a point's contact.
    #[allow(clippy::too_many_arguments)]
    fn resolve(
        &self,
        ids: &[usize],
        weights: &[f32],
        point: Vector,
        normal: Vector,
        depth: f32,
        w: &[f32],
        x: &mut [Vector],
        prev: &[Vector],
    ) {
        push_out(ids, weights, normal * depth, w, x);
        let place =
            |p: &[Vector]| -> Vector { ids.iter().zip(weights).map(|(&i, b)| p[i] * *b).sum() };
        let surface = (self.lin + self.ang.cross(point - self.pose.translation)) * self.h;
        let moved = place(x) - place(prev) - surface;
        let slide = moved - normal * moved.dot(normal);
        let slide_len = slide.length();
        if slide_len > TINY {
            let stop = (self.friction * depth).min(slide_len);
            push_out(ids, weights, -slide * (stop / slide_len), w, x);
        }
    }
}

/// Moves the weighted place on points `ids` by `shift`, each point as
/// much as its weight there and its inverse mass say.
fn push_out(ids: &[usize], weights: &[f32], shift: Vector, w: &[f32], x: &mut [Vector]) {
    let sum: f32 = ids.iter().zip(weights).map(|(&i, b)| w[i] * b * b).sum();
    if sum <= TINY {
        return;
    }
    for (&i, b) in ids.iter().zip(weights) {
        x[i] += shift * (w[i] * b / sum).min(MAX_PUSH_SHARE);
    }
}

/// Self-collision for one substep: points off the cloth's triangles,
/// then the surfaces kept apart with their friction, which holds back
/// some of each point's start (`prev`).
fn hold_layers_apart(
    run: &ClothRun,
    (rest_points, piece): (&[Vector], &[u32]),
    (x, prev): (&mut [Vector], &mut [Vector]),
    near: &mut crate::cloth_self::Near,
) {
    let d = &run.desc;
    let before = x.to_vec();
    let mut still = vec![Vector::ZERO; x.len()];
    self_collide(run, (rest_points, piece), (prev, &mut still), x);
    let contact = crate::cloth_self::SelfContact {
        triangles: &d.triangles,
        edges: &run.edges,
        inv_mass: &run.inv_mass,
        rest: rest_points,
        piece,
        gap: 2.0 * d.thickness,
        friction: d.friction,
    };
    crate::cloth_self::collide_surfaces(&contact, x, prev, &mut still, near);
    for i in 0..x.len() {
        prev[i] += held_share(x[i] - before[i], still[i]);
    }
}

/// Pinned points onto their frame `pin`, then those riding a surface
/// onto it, `t` through the step into `frame`.
fn place_pins(run: &ClothRun, pin: &RPose, (frame, t): (i32, f32), x: &mut [Vector]) {
    for &(i, local) in &run.pins {
        x[i as usize] = pin.rotation * local + pin.translation;
    }
    if let Some(surface) = &run.desc.surface {
        surface.place(frame, t, x);
    }
}

/// Which of `run`'s points start too near a body it is tied to by
/// `attached` to meet it: inside it or within twice the thickness.
fn tied_start(
    run: &ClothRun,
    attached: &[Attached],
    colliders: &[ClothCollider],
    setup: &SimSetup,
) -> cloth_attach::TiedStart {
    if attached.is_empty() {
        return Default::default();
    }
    let reach = TIED_REACH * run.desc.thickness;
    let points: Vec<Vector> = run.desc.points.iter().map(|p| vector(*p)).collect();
    cloth_attach::TiedStart::new(attached, &points, |body, p| {
        let Some(start) = setup.bodies.iter().find(|b| b.id == body) else {
            return true;
        };
        let pose = rapier_pose(start.start_pose);
        (colliders.iter().filter(|c| c.body == body)).any(|c| {
            let proj = c.shape.project_point(&(pose * c.offset), p, false);
            proj.is_inside || (p - proj.point).length() <= reach
        })
    })
}

/// What Self Collide compares against: each of the `n` points at rest and
/// the piece of cloth it belongs to; empty without it.
fn self_rest(run: &ClothRun, n: usize) -> (Vec<Vector>, Vec<u32>) {
    if !run.desc.self_collide {
        return (Vec::new(), Vec::new());
    }
    let rest = run.desc.points.iter().map(|p| vector(*p)).collect();
    (rest, crate::cloth_self::pieces(n, &run.edges))
}

/// One substep's rods and strands, after the springs: strand roots on
/// their bodies, the rods' bend and twist, then the strands' style and
/// volume (strand_run.rs). `held` is the attached points with where their
/// bodies are `t` through the frame.
fn hold_rods(
    run: &ClothRun,
    turning: Option<&mut crate::cloth_rod::Turning>,
    (attached, posed, (before, now), t): (
        &[Attached],
        Option<&FrameState>,
        (&FrameState, &FrameState),
        f32,
    ),
    (pin, frame, h): (Rotation, i32, f32),
    (prev, x): (&[Vector], &mut [Vector]),
) {
    let strands = run.strands.as_deref();
    let surface = run.desc.surface.as_ref();
    // A held piece on the surface turns with it; the rest with the pin
    // frame. Its turn is kept in the pin frame's space at the start.
    let start = rapier_pose(run.desc.frame).rotation;
    let held_turn = |point: u32| {
        (surface.and_then(|s| s.turn(frame, t, point))).map_or(pin, |turn| turn * start)
    };
    let turning = turning.map(|at| {
        if let Some(s) = strands {
            let turned = |a: &Attached| cloth_attach::turned(a, posed, (before, now), t);
            let on_surface = |point: u32| surface.and_then(|s| s.turn(frame, t, point));
            s.hold_roots(at, (attached, turned), on_surface);
        }
        let bend = (
            StrandRun::compliance(strands, run.desc.bend_compliance),
            &held_turn as &dyn Fn(u32) -> Rotation,
        );
        run.rods.hold(at, (&run.inv_mass, x), bend, h);
        &*at
    });
    if let Some(s) = strands {
        s.after_rods(turning, (&run.mass, &run.inv_mass), (prev, x), h);
    }
}

/// Each point's mass from the triangles and lines of `desc` that `keep`
/// takes: a triangle's mass goes in thirds to its corners, a line's in
/// halves to its ends (a line listed twice counts once).
fn point_masses(desc: &ClothDesc, keep: impl Fn(&[u32]) -> bool) -> Vec<f32> {
    let p: Vec<Vector> = desc.points.iter().map(|q| vector(*q)).collect();
    let mut mass = vec![0.0f32; p.len()];
    for tri in desc.triangles.iter().filter(|t| keep(&t[..])) {
        let [a, b, c] = tri.map(|v| p[v as usize]);
        let area = 0.5 * (b - a).cross(c - a).length();
        for &v in tri {
            mass[v as usize] += area * desc.mass_per_area / 3.0;
        }
    }
    let mut lines: BTreeSet<(u32, u32)> = BTreeSet::new();
    for &[i, j] in desc.lines.iter().filter(|l| keep(&l[..])) {
        if lines.insert((i.min(j), i.max(j))) {
            let half = 0.5 * (p[i as usize] - p[j as usize]).length() * desc.mass_per_length;
            mass[i as usize] += half;
            mass[j as usize] += half;
        }
    }
    mass
}

/// How many passes find the rest shape's turn in substep `k`. The frame's
/// first starts from no turn: it gets enough to find a large one (a
/// tumbled body), or the goal shape jumps and throws the body.
fn rotation_passes(k: u32) -> usize {
    if k == 0 {
        FIRST_ROTATION_PASSES
    } else {
        ROTATION_PASSES
    }
}

/// The extensions' turn in a substep `t` through `frame`, `h` long.
fn after_constraints(
    run: &ClothRun,
    more: &mut extension::Frames,
    (frame, t, h): (i32, f32, f32),
    (x, prev): (&mut [Vector], &[Vector]),
) {
    if !more.is_empty() {
        let (cloth, mass, inv_mass) = (run.desc.id, &run.mass[..], &run.inv_mass[..]);
        let mut s = extension::ClothSubstep {
            cloth,
            frame,
            t,
            h,
            x,
            prev,
            mass,
            inv_mass,
        };
        extension::after_constraints(more, &mut s);
    }
    // Carried points go where their tetrahedra (or other carriers) put
    // them, after every constraint has moved those.
    if let Some(extras) = run.extras.as_deref() {
        extension::place_carried(extras, x);
    }
}

/// [`prepare`] after the cloth's extensions have added to it.
fn extended(mut desc: ClothDesc) -> Result<ClothRun> {
    let mut made = extension::make_all(&desc)?;
    for e in &mut made {
        e.prepare(&mut desc)?;
    }
    Ok(prepare(desc, made.into_iter().map(Arc::from).collect()))
}

/// The topology, masses, pins and tethers of a cloth.
fn prepare(desc: ClothDesc, extensions: Extensions) -> ClothRun {
    let n = desc.points.len();
    let p: Vec<Vector> = desc.points.iter().map(|q| vector(*q)).collect();
    let mut mass = point_masses(&desc, |_| true);
    for e in &extensions {
        e.masses(&desc, &mut mass);
    }
    let own_springs = !extension::replace_springs(&extensions);
    let mut edge_tris: BTreeMap<(u32, u32), Vec<usize>> = BTreeMap::new();
    for (t, tri) in desc.triangles.iter().enumerate() {
        for (i, j) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
            edge_tris.entry((i.min(j), i.max(j))).or_default().push(t);
        }
    }
    // A point joining two lines bends between its neighbours.
    let line_set: BTreeSet<(u32, u32)> = (desc.lines.iter())
        .map(|&[i, j]| (i.min(j), i.max(j)))
        .collect();
    let rods = {
        let unframe = rapier_pose(desc.frame).rotation.inverse();
        let rods = crate::cloth_rod::Rods::new(&p, &line_set, &mass, (&desc.pinned, unframe));
        Arc::new(rods)
    };
    let strands = StrandRun::new(&desc, &rods, &mass).map(Arc::new);
    let mut along: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for &(i, j) in &line_set {
        along.entry(i).or_default().push(j);
        along.entry(j).or_default().push(i);
    }
    let pinned: HashSet<u32> = desc.pinned.iter().copied().collect();
    let extras = extension::extras(&extensions, n);
    let mut inv_mass: Vec<f32> = (0..n)
        .map(|i| {
            if pinned.contains(&(i as u32)) || mass[i] <= TINY {
                0.0
            } else {
                1.0 / mass[i]
            }
        })
        .collect();
    // Carried points move with their carriers, not by themselves.
    for c in extras.iter().flat_map(|e| &e.carried) {
        inv_mass[c.point as usize] = 0.0;
    }
    if let Some(s) = &strands {
        s.zero_children(&mut inv_mass);
    }
    let length = |i: u32, j: u32| (p[i as usize] - p[j as usize]).length();
    let extra = (extensions.iter().flat_map(|e| e.extra_edges()))
        .filter(|&[i, j]| i != j && (i as usize) < n && (j as usize) < n)
        .map(|[i, j]| (i.min(j), i.max(j)));
    let edge_set: BTreeSet<(u32, u32)> = (edge_tris.keys().copied())
        .chain(line_set)
        .chain(extra)
        .collect();
    let edges: Vec<(u32, u32, f32)> = edge_set
        .into_iter()
        .map(|(i, j)| (i, j, length(i, j)))
        .collect();
    let mut bend_set: Vec<(u32, u32)> = Vec::new();
    for (&(i, j), tris) in &edge_tris {
        if tris.len() != 2 {
            continue;
        }
        let opposite: Vec<u32> = tris
            .iter()
            .filter_map(|&t| {
                desc.triangles[t]
                    .iter()
                    .copied()
                    .find(|&v| v != i && v != j)
            })
            .collect();
        if let [a, b] = opposite[..]
            && a != b
        {
            bend_set.push((a.min(b), a.max(b)));
        }
    }
    for ends in along.values() {
        if let [a, b] = ends[..] {
            bend_set.push((a.min(b), a.max(b)));
        }
    }
    bend_set.sort_unstable();
    bend_set.dedup();
    let bends: Vec<(u32, u32, f32)> = bend_set
        .into_iter()
        .map(|(i, j)| (i, j, length(i, j)))
        .collect();
    let frame = rapier_pose(desc.frame);
    let unframe = frame.inverse();
    let pins = desc
        .pinned
        .iter()
        .map(|&i| (i, unframe.rotation * (p[i as usize] - frame.translation)))
        .collect();
    let tethers = if desc.tethers && !desc.pinned.is_empty() {
        geodesic_to_pins(n, &edges, &desc.pinned)
    } else {
        Vec::new()
    };
    let volume = volume_of(&p, &desc.triangles);
    let neighbours = if desc.self_collide {
        edges.iter().map(|&(i, j, _)| (i, j)).collect()
    } else {
        HashSet::new()
    };
    let rest = if desc.shape_stiffness > 0.0 {
        let centre = centre_of(&p, &mass);
        p.iter().map(|q| *q - centre).collect()
    } else {
        Vec::new()
    };
    let springs = matches!(desc.solver, ClothSolver::Vbd { .. }).then(|| {
        let groups = [
            (&edges[..], desc.stretch_compliance, &[][..]),
            (&bends[..], desc.bend_compliance, &[][..]),
        ];
        crate::cloth_vbd::Springs::new(n, if own_springs { &groups } else { &[] })
    });
    ClothRun {
        edge_scale: Vec::new(),
        bend_scale: Vec::new(),
        springs,
        extensions,
        extras: extras.map(Arc::new),
        closed: cloth_hold::closed(&desc.triangles),
        hold: 0.0,
        rods,
        strands,
        tied: Default::default(),
        desc,
        inv_mass,
        mass,
        edges,
        bends,
        pins,
        tethers,
        volume,
        neighbours,
        rest,
        cut: Mutex::new(None),
    }
}

/// The pin frame's pose `t` through the step into `frame`.
fn pin_pose(d: &ClothDesc, frame: i32, t: f32) -> RPose {
    if d.track.is_empty() {
        return rapier_pose(d.frame);
    }
    let at = |f: i32| -> Pose {
        let i = (f - d.track_first_frame).clamp(0, d.track.len() as i32 - 1) as usize;
        d.track[i]
    };
    blend_poses(at(frame - 1), at(frame), t)
}

/// The stretch and bend springs for one substep of `h` seconds: one XPBD
/// projection each, or VBD's sweeps from the predicted places `x`, with
/// the bodies near each point as contact planes (`planes`).
fn solve_springs(
    run: &ClothRun,
    x: &mut [Vector],
    (h, planes): (f32, &[Option<crate::cloth_vbd::Plane>]),
    more: &mut extension::Frames,
) {
    let d = &run.desc;
    match (d.solver, &run.springs) {
        (ClothSolver::Vbd { passes }, Some(springs)) => {
            let predicted = x.to_vec();
            let step = crate::cloth_vbd::Step {
                inv_mass: &run.inv_mass,
                predicted: &predicted,
                planes,
                h,
                passes: passes.max(1) as usize,
                chebyshev: extension::chebyshev(&run.extensions),
            };
            crate::cloth_vbd::descend(springs, &step, more, x);
        }
        _ if extension::replace_springs(&run.extensions) => {}
        _ => {
            // The stretch pairs go forward and then back, around the bend
            // pairs. Gauss-Seidel in one order only is not symmetric: on a
            // stiff sheet some motions grew a little every substep, so a
            // sheet in free fall shook itself up to 20 m/s within a second
            // from float rounding alone, and worse at more substeps.
            let (edges, bends) = (&run.edges, &run.bends);
            let w = &run.inv_mass;
            let stretch = |order, x: &mut [Vector]| {
                let c = d.stretch_compliance;
                project_pairs(edges, c, &run.edge_scale, (h, order), w, x);
            };
            stretch(Sweep::Forward, x);
            let bend = (h, Sweep::Once);
            project_pairs(bends, d.bend_compliance, &run.bend_scale, bend, w, x);
            stretch(Sweep::Back, x);
        }
    }
}

/// How [`project_pairs`] goes through its pairs.
#[derive(Clone, Copy, PartialEq)]
enum Sweep {
    /// In order, the whole correction.
    Once,
    /// In order, then (`Back`) in reverse: each pass takes the share of
    /// the correction that leaves, after both, what one pass would.
    Forward,
    Back,
}

/// One XPBD projection of distance constraints of `compliance` over a
/// substep of `h` seconds, in `sweep`'s order. A pair's `scale` (1 when
/// the list is empty) changes its compliance
/// (`cloth_drive::scaled_compliance`); at 0 the pair is left out.
fn project_pairs(
    pairs: &[Span],
    compliance: f32,
    scale: &[f32],
    (h, sweep): (f32, Sweep),
    w: &[f32],
    x: &mut [Vector],
) {
    let n = pairs.len();
    for step in 0..n {
        let k = if sweep == Sweep::Back {
            n - 1 - step
        } else {
            step
        };
        let (i, j, rest) = pairs[k];
        let (i, j) = (i as usize, j as usize);
        let c = match scale.get(k) {
            None => compliance,
            Some(s) => match cloth_drive::scaled_compliance(compliance, *s) {
                Some(c) => c,
                None => continue,
            },
        };
        let mut alpha = c / (h * h);
        let wij = w[i] + w[j];
        if sweep != Sweep::Once && alpha > 0.0 && wij > TINY {
            // One pass leaves alpha / (w + alpha) of the error; two leave
            // that if each leaves its square root.
            let left = (alpha / (wij + alpha)).sqrt();
            alpha = wij * left / (1.0 - left);
        }
        let ws = wij + alpha;
        if ws <= TINY {
            continue;
        }
        let d = x[i] - x[j];
        let dist = d.length();
        if dist <= TINY {
            continue;
        }
        let n = d / dist;
        let dl = -(dist - rest) / ws;
        x[i] += n * (dl * w[i]);
        x[j] -= n * (dl * w[j]);
    }
}

/// Caps every edge at (1 + limit) times its rest length.
fn limit_strain(edges: &[Span], limit: f32, w: &[f32], x: &mut [Vector]) {
    for &(i, j, rest) in edges {
        let (i, j) = (i as usize, j as usize);
        let ws = w[i] + w[j];
        if ws <= TINY {
            continue;
        }
        let d = x[i] - x[j];
        let dist = d.length();
        let most = rest * (1.0 + limit);
        if dist <= most || dist <= TINY {
            continue;
        }
        let n = d / dist;
        let over = dist - most;
        x[i] -= n * (over * w[i] / ws);
        x[j] += n * (over * w[j] / ws);
    }
}

/// Keeps each point within its rest distance along the cloth from its
/// nearest pin.
fn project_tethers(run: &ClothRun, x: &mut [Vector]) {
    for (i, &(most, pin)) in run.tethers.iter().enumerate() {
        if run.inv_mass[i] <= 0.0 || !most.is_finite() {
            continue;
        }
        let anchor = x[pin as usize];
        let d = x[i] - anchor;
        let dist = d.length();
        if dist > most && dist > TINY {
            x[i] = anchor + d * (most / dist);
        }
    }
}

/// One XPBD projection of the closed volume towards `target` m³.
/// Keeps the cloth's volume: what Pressure asks for, at least the liquid
/// it holds (which can't be squeezed), and the points that held liquid
/// out of it once the cloth tore (`cloth_hold.rs`).
fn keep_volume(
    run: &ClothRun,
    (liquid, holding): (Option<&LiquidField>, Option<&[f32]>),
    prev: &[Vector],
    x: &mut [Vector],
) {
    if let Some(factor) = run.desc.pressure
        && run.volume.abs() > TINY
    {
        project_volume(run, factor * run.volume, x);
    }
    if run.hold > 0.0 && volume_of(x, &run.desc.triangles) < run.hold {
        project_volume(run, run.hold, x);
    }
    if let (true, Some(field), Some(holding)) = (run.hold <= 0.0, liquid, holding) {
        cloth_hold::keep_out(field, (holding, &run.inv_mass), prev, x);
    }
}

fn project_volume(run: &ClothRun, target: f32, x: &mut [Vector]) {
    let tris = &run.desc.triangles;
    let now = volume_of(x, tris);
    let c = now - target;
    let mut grad = vec![Vector::ZERO; x.len()];
    for t in tris {
        let [a, b, cc] = t.map(|v| x[v as usize]);
        grad[t[0] as usize] += b.cross(cc) / 6.0;
        grad[t[1] as usize] += cc.cross(a) / 6.0;
        grad[t[2] as usize] += a.cross(b) / 6.0;
    }
    let denom: f32 = grad
        .iter()
        .zip(&run.inv_mass)
        .map(|(g, w)| w * g.dot(*g))
        .sum();
    if denom <= TINY {
        return;
    }
    let dl = -c / denom;
    for (i, g) in grad.iter().enumerate() {
        x[i] += *g * (dl * run.inv_mass[i]);
    }
}

/// The mass-weighted centre of `x`.
fn centre_of(x: &[Vector], mass: &[f32]) -> Vector {
    let total: f32 = mass.iter().sum();
    if total <= TINY {
        return x.iter().copied().sum::<Vector>() / x.len().max(1) as f32;
    }
    x.iter().zip(mass).map(|(p, m)| *p * *m).sum::<Vector>() / total
}

/// Shape matching: moves each free point `share` of the way to its rest
/// place, turned by the rest shape's best-fitting rotation (`turn`, kept
/// from substep to substep) about the cloth's centre of mass now.
fn keep_shape(
    run: &ClothRun,
    (share, passes): (f32, usize),
    turn: &mut Rotation,
    x: &mut [Vector],
) {
    // A point tied to a dynamic body carries its share of that body
    // (`cloth_attach::weigh`): weighed as bare cloth, the shape moved the
    // body with it and gave the two a push from nowhere every substep.
    let mass: Vec<f32> = (run.inv_mass.iter().zip(&run.mass))
        .map(|(w, m)| if *w > 0.0 { m.max(1.0 / w) } else { *m })
        .collect();
    let mass = &mass[..];
    let centre = centre_of(x, mass);
    // The rest shape about its own centre with these masses: the cloth's
    // own masses centre it already, but a point laden with material
    // (`cloth_grains.rs`) moves the centre of mass now and not the rest
    // shape's. Matched about the laden centre, every substep the whole
    // shape was pulled towards the load: a soft ball pressed into sand
    // sped up into it, flattened and threw the sand (#2514).
    let middle = centre_of(&run.rest, mass);
    let mut a = Matrix::ZERO;
    for ((p, r), m) in x.iter().zip(&run.rest).zip(mass) {
        let d = (*p - centre) * *m;
        let r = *r - middle;
        a += Matrix::from_cols(d * r.x, d * r.y, d * r.z);
    }
    *turn = rotation_of(a, *turn, passes);
    for (i, r) in run.rest.iter().enumerate() {
        if run.inv_mass[i] > 0.0 {
            let goal = centre + *turn * (*r - middle);
            x[i] += (goal - x[i]) * share;
        }
    }
}

/// The rotation part of `a`, by Müller et al.'s iteration from `q`.
fn rotation_of(a: Matrix, mut q: Rotation, passes: usize) -> Rotation {
    for _ in 0..passes {
        let r = Matrix::from_quat(q);
        let omega = (r.x_axis.cross(a.x_axis)
            + r.y_axis.cross(a.y_axis)
            + r.z_axis.cross(a.z_axis))
            / ((r.x_axis.dot(a.x_axis) + r.y_axis.dot(a.y_axis) + r.z_axis.dot(a.z_axis)).abs()
                + 1.0e-9);
        let w = omega.length();
        if w < 1.0e-9 {
            break;
        }
        q = (Rotation::from_axis_angle(omega / w, w) * q).normalize();
    }
    q
}

fn volume_of(x: &[Vector], tris: &[[u32; 3]]) -> f32 {
    tris.iter()
        .map(|t| {
            let [a, b, c] = t.map(|v| x[v as usize]);
            a.dot(b.cross(c))
        })
        .sum::<f32>()
        / 6.0
}

/// Air drag on each triangle: across it (the part that lifts and makes
/// cloth flutter) and along it, shared out to its corners.
fn aerodynamics(d: &ClothDesc, x: &[Vector], v: &[Vector], w: &[f32], h: f32, dv: &mut [Vector]) {
    for t in &d.triangles {
        let [a, b, c] = t.map(|i| x[i as usize]);
        let cross = (b - a).cross(c - a);
        let twice = cross.length();
        if twice <= TINY {
            continue;
        }
        let n = cross / twice;
        let area = 0.5 * twice;
        let vel = (v[t[0] as usize] + v[t[1] as usize] + v[t[2] as usize]) / 3.0;
        let vn = vel.dot(n);
        let tangent = vel - n * vn;
        let force = (n * (-d.drag_normal * area * vn) - tangent * (d.drag_tangent * area)) / 3.0;
        for &i in t {
            dv[i as usize] += force * (w[i as usize] * h);
        }
    }
}

/// Points closer than twice the thickness that share no edge are pushed
/// apart (spatial hash, cells two thicknesses wide).
/// A cell of [`self_collide`]'s grid.
type Cell = (i64, i64, i64);

/// The occupied cells of a grid with where their points start and end in
/// a list sorted by cell, in open addressing: [`self_collide`] looks up 27
/// cells around every occupied one each substep, and a general map's
/// hashing was most of the pass's time.
struct Cells {
    slots: Vec<(Cell, u32, u32)>,
    mask: usize,
}

/// Marks an empty slot of [`Cells`] (no point reaches it).
const NO_CELL: Cell = (i64::MIN, i64::MIN, i64::MIN);

impl Cells {
    fn slot(&self, k: Cell) -> usize {
        let h = (k.0.wrapping_mul(92_837_111))
            ^ (k.1.wrapping_mul(689_287_499))
            ^ (k.2.wrapping_mul(283_923_481));
        (h as u64 as usize) & self.mask
    }

    /// `sorted` must be sorted by cell.
    fn new(sorted: &[(Cell, u32)]) -> Cells {
        let size = (2 * sorted.len()).next_power_of_two().max(2);
        let mut cells = Cells {
            slots: vec![(NO_CELL, 0, 0); size],
            mask: size - 1,
        };
        let mut first = 0;
        while first < sorted.len() {
            let k = sorted[first].0;
            let last = first + sorted[first..].partition_point(|e| e.0 == k);
            let mut s = cells.slot(k);
            while cells.slots[s].0 != NO_CELL {
                s = (s + 1) & cells.mask;
            }
            cells.slots[s] = (k, first as u32, last as u32);
            first = last;
        }
        cells
    }

    /// Where cell `k`'s points start and end in the sorted list.
    fn get(&self, k: Cell) -> std::ops::Range<usize> {
        let mut s = self.slot(k);
        loop {
            let (key, from, to) = self.slots[s];
            if key == k {
                return from as usize..to as usize;
            }
            if key == NO_CELL {
                return 0..0;
            }
            s = (s + 1) & self.mask;
        }
    }
}

/// Holds the cloth's points twice its thickness apart. The part
/// of a push that only undoes an overlap the pair already had at the
/// substep's start (at `prev`) is gathered in `still`, as the surface
/// passes do (`cloth_self.rs`), so it adds no speed: a point a tear had
/// just cut loose beside its old neighbours was pushed out of them in one
/// substep, and in slow motion flew off at hundreds of m/s.
fn self_collide(
    run: &ClothRun,
    (rest, piece): (&[Vector], &[u32]),
    (prev, still): (&[Vector], &mut [Vector]),
    x: &mut [Vector],
) {
    let r = run.desc.thickness;
    let cell = 2.0 * r;
    let key = |p: Vector| {
        (
            (p.x / cell).floor() as i64,
            (p.y / cell).floor() as i64,
            (p.z / cell).floor() as i64,
        )
    };
    // The points sorted by cell, each cell's in index order: the cells go
    // in a fixed order, so the result never depends on hashing.
    let mut sorted: Vec<(Cell, u32)> = (x.iter().enumerate())
        .map(|(i, p)| (key(*p), i as u32))
        .collect();
    sorted.sort_unstable();
    let cells = Cells::new(&sorted);
    let w = &run.inv_mass;
    let mut around = Vec::with_capacity(27);
    let mut first = 0;
    while first < sorted.len() {
        let k = sorted[first].0;
        let here = cells.get(k);
        around.clear();
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let others = cells.get((k.0 + dx, k.1 + dy, k.2 + dz));
                    if !others.is_empty() {
                        around.push(others);
                    }
                }
            }
        }
        for m in here.clone() {
            let a = sorted[m].1;
            for others in &around {
                for &(_, b) in &sorted[others.clone()] {
                    if b <= a || run.neighbours.contains(&(a, b)) {
                        continue;
                    }
                    let (ia, ib) = (a as usize, b as usize);
                    // Nearer than that in the rest shape of one piece:
                    // meant to be (a fine mesh's further neighbours).
                    if piece[ia] == piece[ib] && (rest[ia] - rest[ib]).length() < cell {
                        continue;
                    }
                    let ws = w[ia] + w[ib];
                    if ws <= TINY {
                        continue;
                    }
                    let d = x[ia] - x[ib];
                    let dist = d.length();
                    if dist < cell && dist > TINY {
                        let depth = cell - dist;
                        let n = d / dist;
                        x[ia] += n * (depth * w[ia] / ws);
                        x[ib] -= n * (depth * w[ib] / ws);
                        let had = cell - (prev[ia] - prev[ib]).length();
                        let held = had.clamp(0.0, depth);
                        still[ia] += n * (held * w[ia] / ws);
                        still[ib] -= n * (held * w[ib] / ws);
                    }
                }
            }
        }
        first = here.end;
    }
}

/// Dijkstra over the edges from every pin: per point its rest distance
/// along the cloth to the nearest pin, and that pin.
fn geodesic_to_pins(n: usize, edges: &[Span], pins: &[u32]) -> Vec<(f32, u32)> {
    let mut adjacent: Vec<Vec<(u32, f32)>> = vec![Vec::new(); n];
    for &(i, j, l) in edges {
        adjacent[i as usize].push((j, l));
        adjacent[j as usize].push((i, l));
    }
    let mut best = vec![(f32::INFINITY, u32::MAX); n];
    // Max-heap on the negated, bit-ordered distance (all distances ≥ 0).
    let mut heap: BinaryHeap<(std::cmp::Reverse<u32>, u32)> = BinaryHeap::new();
    for &p in pins {
        best[p as usize] = (0.0, p);
        heap.push((std::cmp::Reverse(0f32.to_bits()), p));
    }
    while let Some((std::cmp::Reverse(bits), v)) = heap.pop() {
        let d = f32::from_bits(bits);
        if d > best[v as usize].0 {
            continue;
        }
        let source = best[v as usize].1;
        for &(u, l) in &adjacent[v as usize] {
            let nd = d + l;
            if nd < best[u as usize].0 {
                best[u as usize] = (nd, source);
                heap.push((std::cmp::Reverse(nd.to_bits()), u));
            }
        }
    }
    best
}

fn vector(v: [f32; 3]) -> Vector {
    Vector::new(v[0], v[1], v[2])
}

fn array(v: Vector) -> [f32; 3] {
    [v.x, v.y, v.z]
}

/// The part of a point's self-contact push `moved` that only undid an
/// overlap it already had (`still`, gathered pair by pair): never more
/// than the push itself and only along it, so pairs that pushed a point
/// both ways can't move its start further than the point moved.
fn held_share(moved: Vector, still: Vector) -> Vector {
    let len2 = moved.length_squared();
    if len2 <= 1e-20 {
        return Vector::ZERO;
    }
    moved * (still.dot(moved) / len2).clamp(0.0, 1.0)
}

#[cfg(test)]
mod span_tests {
    use super::*;
    use rapier3d::parry::shape::Cuboid;

    #[test]
    fn a_triangle_lying_on_the_ground_is_not_deep_in_it() {
        // Taken from a sheet that flew up: 1 cm over the top of a ground
        // box (top at y = 0), Parry put it 19 cm deep.
        let ground = Cuboid::new(Vector::new(20.0, 0.5, 20.0));
        let pose = RPose::from_translation(Vector::new(0.0, -0.5, 0.0));
        let tri = Triangle::new(
            Vector::new(0.32971886, 0.010000001, -0.35635585),
            Vector::new(0.33033293, 0.010081769, -0.3981203),
            Vector::new(0.37138185, 0.01, -0.35563743),
        );
        let found = span_contact(&tri, &pose, &ground, 0.01);
        let depth = found.map_or(0.0, |(_, _, depth)| depth);
        assert!(depth < 1.0e-3, "taken for {depth} m deep");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_large_turn_is_found_from_no_turn() {
        // A soft body that tumbled 150° and is squashed as it lands: the
        // frame's first substep searches for its turn from no turn.
        let axis = Vector::new(1.0, 1.0, 0.3).normalize();
        let turned = Rotation::from_axis_angle(axis, 150f32.to_radians());
        let squashed = Matrix::from_diagonal(Vector::new(2.5, 0.3, 1.0));
        let a = Matrix::from_quat(turned) * squashed;
        let exact = rotation_of(a, turned, 200);
        let found = rotation_of(a, Rotation::IDENTITY, FIRST_ROTATION_PASSES);
        assert!(
            found.angle_between(exact) < 1.0e-3,
            "off by {}",
            found.angle_between(exact)
        );
        // The few passes that do from the last substep's turn are off by
        // most of a radian from here: the goal shape jumped and threw
        // the body (a soft cube tumbling off a box hopped 0.4 m).
        let few = rotation_of(a, Rotation::IDENTITY, ROTATION_PASSES);
        assert!(few.angle_between(exact) > 0.5);
    }

    /// A flat 4 × 4 sheet, 0.3 m across, its 18 triangles each 0.005 m².
    fn sheet() -> ClothRun {
        let (points, triangles) = crate::cloth_tests::grid(4, 0.3, [0.0; 3], false);
        prepare(ClothDesc::new(ClothId(1), points, triangles), Vec::new())
    }

    #[test]
    fn a_tear_keeps_every_points_mass() {
        // Tear the sheet across its middle row of squares: the six
        // triangles there go, the sheet falls in two, and no point gets
        // lighter. Before, the points along the tear kept only their
        // remaining triangles' mass, and a stretched sliver snapped back
        // at hundreds of m/s in a slow-motion substep.
        let whole = sheet();
        let mut torn: Vec<[u32; 2]> = (0..4).map(|i| [4 + i, 8 + i]).collect();
        torn.extend((0..3).map(|i| [5 + i, 8 + i]));
        torn.sort_unstable();
        let cut = whole.cut(&[], &torn);
        assert_eq!(cut.desc.triangles.len(), 12, "the middle row went");
        assert_eq!(cut.mass, whole.mass);
        assert_eq!(cut.inv_mass, whole.inv_mass);
    }

    #[test]
    fn a_burnt_point_takes_its_triangles_mass_with_it() {
        // Point 5 burns: the six triangles around it go with their mass,
        // and nothing else changes.
        let whole = sheet();
        let mut removed = vec![false; 16];
        removed[5] = true;
        let cut = whole.cut(&removed, &[]);
        assert_eq!(cut.desc.triangles.len(), 12);
        let triangle = 0.5 * 0.1 * 0.1 * cut.desc.mass_per_area;
        let left: f32 = (cut.mass.iter().enumerate())
            .filter(|(i, _)| *i != 5)
            .map(|(_, m)| m)
            .sum();
        assert!((left - 12.0 * triangle).abs() < 1.0e-6, "{left}");
        assert_eq!(cut.inv_mass[5], 0.0, "a burnt point stays put");
        // Points no burnt triangle touched keep their mass exactly.
        assert_eq!(cut.mass[15], whole.mass[15]);
    }
}
