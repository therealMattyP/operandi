//! Stepping cloth (stage 6). [`crate::Simulation`] runs it after the rigid
//! solver (and the particles) have stepped a frame: the bodies' poses at
//! the frame before and now are blended per substep, so cloth slides off
//! moving bodies too. Points, triangles and rope spans all keep out of
//! the bodies, so a thin rod can't slip between two points. Cloth doesn't
//! push bodies back yet (one way).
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

use std::collections::{BTreeMap, BTreeSet, BinaryHeap, HashMap, HashSet};

use parry3d::math::{Matrix, Rotation};
use rapier3d::math::{Pose as RPose, Vector};
use rapier3d::parry::bounding_volume::BoundingVolume;
use rapier3d::parry::query;
use rapier3d::parry::shape::{Segment, Shape, Triangle};
use rapier3d::prelude::SharedShape;

use crate::cloth::{ClothDesc, ClothFrame, ClothSolver};
use crate::error::Result;
use crate::forces::{ForceField, Probe};
use crate::particle_world::{blend, blend_poses};
use crate::rapier_solver::{rapier_pose, shared_shape};
use crate::results::FrameState;
use crate::setup::{BodyId, IDENTITY_QUAT, Pose, SimSetup};
use crate::shape_cache::ShapeCache;

/// Shorter than this an edge or a distance counts as zero, metres.
const TINY: f32 = 1.0e-9;
/// VBD looks for bodies this many thicknesses around each point.
const CONTACT_REACH: f32 = 2.0;
/// Passes of the strain limit per substep (a few converge the cap).
const STRAIN_PASSES: usize = 4;
/// Iterations finding the rest shape's turn per substep (from the last
/// substep's, so a few suffice).
const ROTATION_PASSES: usize = 8;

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
    /// Point pairs that share an edge, skipped by self-collision.
    neighbours: HashSet<(u32, u32)>,
    /// Each point's rest place from the rest shape's centre of mass
    /// (keeping the shape); empty when that is off.
    rest: Vec<Vector>,
    /// The springs as VBD sees them; `None` with XPBD.
    springs: Option<crate::cloth_vbd::Springs>,
}

pub(crate) struct ClothWorld {
    cloths: Vec<ClothRun>,
    colliders: Vec<ClothCollider>,
    forces: ForceField,
    gravity: Vector,
    frame_seconds: f32,
}

impl ClothWorld {
    /// `None` when the setup has no cloth.
    pub fn new(setup: &SimSetup, shapes: &mut ShapeCache) -> Result<Option<ClothWorld>> {
        if setup.cloths.is_empty() {
            return Ok(None);
        }
        let mut descs = setup.cloths.clone();
        descs.sort_by_key(|c| c.id);
        let colliders = setup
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
        Ok(Some(ClothWorld {
            cloths: descs.into_iter().map(prepare).collect(),
            colliders,
            forces: ForceField::new(
                &setup.forces,
                &[],
                s.frame_rate.frame_seconds(),
                s.frame_start,
            ),
            gravity: vector(s.gravity),
            frame_seconds: s.frame_rate.frame_seconds() as f32,
        }))
    }

    /// Every cloth at rest in its start shape.
    pub fn start(&self) -> Vec<ClothFrame> {
        self.cloths
            .iter()
            .map(|c| ClothFrame {
                cloth: c.desc.id,
                positions: c.desc.points.clone(),
                velocities: vec![[0.0; 3]; c.desc.points.len()],
            })
            .collect()
    }

    /// Steps every cloth from the frame before into `frame`. `before` and
    /// `now` are the bodies at those frames.
    pub fn step(
        &self,
        state: &mut [ClothFrame],
        before: &FrameState,
        now: &FrameState,
        frame: i32,
    ) {
        for (run, cloth) in self.cloths.iter().zip(state.iter_mut()) {
            self.step_cloth(run, cloth, before, now, frame);
        }
    }

    fn step_cloth(
        &self,
        run: &ClothRun,
        cloth: &mut ClothFrame,
        before: &FrameState,
        now: &FrameState,
        frame: i32,
    ) {
        let d = &run.desc;
        let substeps = d.substeps.max(1);
        let h = self.frame_seconds / substeps as f32;
        let mut x: Vec<Vector> = cloth.positions.iter().map(|p| vector(*p)).collect();
        let mut v: Vec<Vector> = cloth.velocities.iter().map(|p| vector(*p)).collect();
        let n = x.len();
        let mut prev = x.clone();
        let g = self.gravity * d.gravity_scale;
        let keep = 1.0 / (1.0 + d.damping * h);
        // Keep Shape is a share per frame; spread over the substeps.
        let shape_share = 1.0 - (1.0 - d.shape_stiffness).powf(1.0 / substeps as f32);
        // The turn of the rest shape, found again from no turn each frame
        // so a resumed frame gives the same result.
        let mut turn = Rotation::IDENTITY;
        let mut colliders = Vec::new();
        for k in 0..substeps {
            let t = (k + 1) as f32 / substeps as f32;
            // Pinned points ride on their frame.
            let pin_frame = pin_pose(d, frame, t);
            // External velocity changes: gravity, forces, the air.
            let mut dv = vec![g * h; n];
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
                    .pushes_on_points(&probes, frame, t, h)
                    .iter()
                    .enumerate()
                {
                    dv[i] += vector(push.linear);
                }
            }
            if d.drag_normal > 0.0 || d.drag_tangent > 0.0 {
                aerodynamics(d, &x, &v, &run.inv_mass, h, &mut dv);
            }
            for i in 0..n {
                prev[i] = x[i];
                if run.inv_mass[i] > 0.0 {
                    v[i] = (v[i] + dv[i]) * keep;
                    x[i] += v[i] * h;
                }
            }
            for &(i, local) in &run.pins {
                x[i as usize] = pin_frame.rotation * local + pin_frame.translation;
            }
            let touches = d.collide && !self.colliders.is_empty();
            if touches {
                self.collider_poses(before, now, t, &mut colliders);
            }
            let planes = if touches && run.springs.is_some() {
                self.contact_planes(run, &x, &colliders)
            } else {
                Vec::new()
            };
            solve_springs(run, &mut x, h, &planes);
            if let Some(factor) = d.pressure
                && run.volume.abs() > TINY
            {
                project_volume(run, factor, &mut x);
            }
            if !run.rest.is_empty() {
                keep_shape(run, shape_share, &mut turn, &mut x);
            }
            if !run.tethers.is_empty() {
                project_tethers(run, &mut x);
            }
            if let Some(limit) = d.strain_limit {
                for _ in 0..STRAIN_PASSES {
                    limit_strain(&run.edges, limit, &run.inv_mass, &mut x);
                }
            }
            if d.self_collide && d.thickness > 0.0 {
                self_collide(run, &mut x);
            }
            if touches {
                self.collide(run, &mut x, &prev, &colliders, h);
            }
            // Pinned points get their frame's velocity, so a cached frame
            // resumes exactly.
            for i in 0..n {
                v[i] = (x[i] - prev[i]) / h;
            }
        }
        cloth.positions = x.iter().map(|p| array(*p)).collect();
        cloth.velocities = v.iter().map(|p| array(*p)).collect();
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
        prev: &[Vector],
        colliders: &[PosedCollider],
        h: f32,
    ) {
        let d = &run.desc;
        let r = d.thickness;
        for i in 0..x.len() {
            if run.inv_mass[i] <= 0.0 {
                continue;
            }
            for (ci, pose, lin, ang, aabb) in colliders {
                if !aabb.loosened(r).contains_local_point(x[i]) {
                    continue;
                }
                let c = &self.colliders[*ci];
                let proj = c.shape.project_point(pose, x[i], false);
                let offset = x[i] - proj.point;
                let distance = offset.length();
                let (normal, depth) = if proj.is_inside {
                    if distance <= TINY {
                        continue;
                    }
                    (-offset / distance, r + distance)
                } else if distance < r && distance > TINY {
                    (offset / distance, r - distance)
                } else {
                    continue;
                };
                x[i] += normal * depth;
                // Friction: the slide relative to the body's surface this
                // substep shrinks by friction × how far it was pushed out.
                let surface = (*lin + ang.cross(proj.point - pose.translation)) * h;
                let moved = x[i] - prev[i] - surface;
                let slide = moved - normal * moved.dot(normal);
                let slide_len = slide.length();
                if slide_len > TINY {
                    let stop = (d.friction * depth).min(slide_len);
                    x[i] -= slide * (stop / slide_len);
                }
            }
        }
        self.collide_spans(run, x, prev, colliders, h);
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
                if run.inv_mass[i] <= 0.0 {
                    return None;
                }
                let mut best: Option<(f32, crate::cloth_vbd::Plane)> = None;
                for (ci, pose, _, _, aabb) in colliders {
                    if !aabb.loosened(reach).contains_local_point(p) {
                        continue;
                    }
                    let proj = self.colliders[*ci].shape.project_point(pose, p, false);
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
        x: &mut [Vector],
        prev: &[Vector],
        colliders: &[PosedCollider],
        h: f32,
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
            let shape = &*self.colliders[*ci].shape;
            for tri in &d.triangles {
                let [a, b, c] = tri.map(|i| i as usize);
                if w[a] + w[b] + w[c] <= 0.0 {
                    continue;
                }
                let element = Triangle::new(x[a], x[b], x[c]);
                if !near.intersects(&element.local_aabb()) {
                    continue;
                }
                let Some((point, normal, depth)) = span_contact(&element, pose, shape, r) else {
                    continue;
                };
                let weights = barycentric(x[a], x[b], x[c], point);
                contact.resolve(&[a, b, c], &weights, point, normal, depth, w, x, prev);
            }
            for line in &d.lines {
                let [a, b] = line.map(|i| i as usize);
                if w[a] + w[b] <= 0.0 {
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
                contact.resolve(&[a, b], &[1.0 - t, t], point, normal, depth, w, x, prev);
            }
        }
    }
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
    let depth = r - c.dist;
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
        x[i] += shift * (w[i] * b / sum);
    }
}

/// The topology, masses, pins and tethers of a cloth.
fn prepare(desc: ClothDesc) -> ClothRun {
    let n = desc.points.len();
    let p: Vec<Vector> = desc.points.iter().map(|q| vector(*q)).collect();
    // Each triangle's mass goes in thirds to its corners.
    let mut mass = vec![0.0f32; n];
    let mut edge_tris: BTreeMap<(u32, u32), Vec<usize>> = BTreeMap::new();
    for (t, tri) in desc.triangles.iter().enumerate() {
        let [a, b, c] = tri.map(|v| p[v as usize]);
        let area = 0.5 * (b - a).cross(c - a).length();
        for &v in tri {
            mass[v as usize] += area * desc.mass_per_area / 3.0;
        }
        for (i, j) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
            edge_tris.entry((i.min(j), i.max(j))).or_default().push(t);
        }
    }
    // Each line's mass goes in halves to its ends; a point joining two
    // lines bends between its neighbours.
    let mut line_set: BTreeSet<(u32, u32)> = BTreeSet::new();
    for &[i, j] in &desc.lines {
        if line_set.insert((i.min(j), i.max(j))) {
            let half = 0.5 * (p[i as usize] - p[j as usize]).length() * desc.mass_per_length;
            mass[i as usize] += half;
            mass[j as usize] += half;
        }
    }
    let mut along: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for &(i, j) in &line_set {
        along.entry(i).or_default().push(j);
        along.entry(j).or_default().push(i);
    }
    let pinned: HashSet<u32> = desc.pinned.iter().copied().collect();
    let inv_mass: Vec<f32> = (0..n)
        .map(|i| {
            if pinned.contains(&(i as u32)) || mass[i] <= TINY {
                0.0
            } else {
                1.0 / mass[i]
            }
        })
        .collect();
    let length = |i: u32, j: u32| (p[i as usize] - p[j as usize]).length();
    let edge_set: BTreeSet<(u32, u32)> = edge_tris.keys().copied().chain(line_set).collect();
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
        crate::cloth_vbd::Springs::new(
            n,
            &[
                (&edges[..], desc.stretch_compliance),
                (&bends[..], desc.bend_compliance),
            ],
        )
    });
    ClothRun {
        springs,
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
    h: f32,
    planes: &[Option<crate::cloth_vbd::Plane>],
) {
    let d = &run.desc;
    match (d.solver, &run.springs) {
        (ClothSolver::Vbd { passes }, Some(springs)) => {
            let predicted = x.to_vec();
            let step = crate::cloth_vbd::Step {
                mass: &run.mass,
                inv_mass: &run.inv_mass,
                predicted: &predicted,
                planes,
                h,
                passes: passes.max(1) as usize,
            };
            crate::cloth_vbd::descend(springs, &step, x);
        }
        _ => {
            let alpha = |compliance: f32| compliance / (h * h);
            project_pairs(&run.edges, alpha(d.stretch_compliance), &run.inv_mass, x);
            project_pairs(&run.bends, alpha(d.bend_compliance), &run.inv_mass, x);
        }
    }
}

/// One XPBD projection of distance constraints, in order.
fn project_pairs(pairs: &[(u32, u32, f32)], alpha: f32, w: &[f32], x: &mut [Vector]) {
    for &(i, j, rest) in pairs {
        let (i, j) = (i as usize, j as usize);
        let ws = w[i] + w[j] + alpha;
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
fn limit_strain(edges: &[(u32, u32, f32)], limit: f32, w: &[f32], x: &mut [Vector]) {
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

/// One XPBD projection of the closed volume towards `factor` × the start.
fn project_volume(run: &ClothRun, factor: f32, x: &mut [Vector]) {
    let tris = &run.desc.triangles;
    let now = volume_of(x, tris);
    let c = now - factor * run.volume;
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
fn keep_shape(run: &ClothRun, share: f32, turn: &mut Rotation, x: &mut [Vector]) {
    let centre = centre_of(x, &run.mass);
    let mut a = Matrix::ZERO;
    for ((p, r), m) in x.iter().zip(&run.rest).zip(&run.mass) {
        let d = (*p - centre) * *m;
        a += Matrix::from_cols(d * r.x, d * r.y, d * r.z);
    }
    *turn = rotation_of(a, *turn);
    for (i, r) in run.rest.iter().enumerate() {
        if run.inv_mass[i] > 0.0 {
            let goal = centre + *turn * *r;
            x[i] += (goal - x[i]) * share;
        }
    }
}

/// The rotation part of `a`, by Müller et al.'s iteration from `q`.
fn rotation_of(a: Matrix, mut q: Rotation) -> Rotation {
    for _ in 0..ROTATION_PASSES {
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
fn self_collide(run: &ClothRun, x: &mut [Vector]) {
    let r = run.desc.thickness;
    let cell = 2.0 * r;
    let key = |p: Vector| {
        (
            (p.x / cell).floor() as i64,
            (p.y / cell).floor() as i64,
            (p.z / cell).floor() as i64,
        )
    };
    let mut grid: HashMap<(i64, i64, i64), Vec<u32>> = HashMap::new();
    for (i, p) in x.iter().enumerate() {
        grid.entry(key(*p)).or_default().push(i as u32);
    }
    // Cells in a fixed order, so the result never depends on hashing.
    let mut cells: Vec<(i64, i64, i64)> = grid.keys().copied().collect();
    cells.sort_unstable();
    let w = &run.inv_mass;
    for k in cells {
        let members = grid[&k].clone();
        for &a in &members {
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        let Some(others) = grid.get(&(k.0 + dx, k.1 + dy, k.2 + dz)) else {
                            continue;
                        };
                        for &b in others {
                            if b <= a || run.neighbours.contains(&(a, b)) {
                                continue;
                            }
                            let (ia, ib) = (a as usize, b as usize);
                            let ws = w[ia] + w[ib];
                            if ws <= TINY {
                                continue;
                            }
                            let d = x[ia] - x[ib];
                            let dist = d.length();
                            if dist < cell && dist > TINY {
                                let push = d / dist * (cell - dist);
                                x[ia] += push * (w[ia] / ws);
                                x[ib] -= push * (w[ib] / ws);
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Dijkstra over the edges from every pin: per point its rest distance
/// along the cloth to the nearest pin, and that pin.
fn geodesic_to_pins(n: usize, edges: &[(u32, u32, f32)], pins: &[u32]) -> Vec<(f32, u32)> {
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
