//! Seeding FLIP particles (stage 10): filling the starting liquid and
//! emitting new liquid.
//!
//! Every random number is a hash of the setup's seed, the domain, and
//! where it is used (voxel and sample, or emitter and particle number), so
//! nothing random is carried between frames and a resumed run seeds the
//! same particles as a straight one. Starting liquid gets
//! `particles_per_cell` jittered samples per voxel (stratified when that
//! is a cube, 8 = 2×2×2), kept where they fall inside a fill and outside
//! every body. A closed mesh's inside is found by ray parity: a ray along
//! +X from the sample crosses the mesh an odd number of times; the
//! triangles are binned by voxel rows so a sample only tests those of its
//! row.
//!
//! An emitter adds `rate` m³ a second: the particles it has made by a
//! moment are the whole particles that fit in the volume it has emitted by
//! then, so a step adds the difference, again without carrying anything.

use rapier3d::math::{Pose as RPose, Vector};
use rapier3d::parry::bounding_volume::Aabb;

use crate::clock::Clock;
use crate::flip::{FlipDesc, FlipEmitter, FlipEmitterShape, FlipFrame, FlipShape};
use crate::particle_world::blend_poses;
use crate::rapier_solver::rapier_pose;
use crate::setup::{Pose, Vec3};
use crate::smoke_advect::Dims;
use crate::smoke_world::{SmokeCollider, array, vector};

/// splitmix64's finaliser: a good 64-bit mix.
fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// A random number in `0..1` from the keys.
pub(crate) fn unit(keys: &[u64]) -> f32 {
    let h = keys.iter().fold(0x5eed_u64, |h, &k| mix(h ^ k));
    (h >> 40) as f32 / (1u64 << 24) as f32
}

/// A body collider placed in world space.
pub(crate) struct PlacedCollider<'a> {
    pub collider: &'a SmokeCollider,
    pub pose: RPose,
    pub aabb: Aabb,
    /// The body's centre and velocity (linear, angular).
    pub centre: Vector,
    pub linear: Vector,
    pub angular: Vector,
    /// Whether it has no inside the grid can see (`flip_thin.rs`), and
    /// then which of its sides are wet this step.
    pub thin: bool,
    pub votes: Option<crate::flip_thin::Votes>,
}

impl PlacedCollider<'_> {
    pub fn contains(&self, p: [f32; 3]) -> bool {
        let (lo, hi) = (self.aabb.mins, self.aabb.maxs);
        let inside_box = p[0] >= lo.x
            && p[1] >= lo.y
            && p[2] >= lo.z
            && p[0] <= hi.x
            && p[1] <= hi.y
            && p[2] <= hi.z;
        inside_box && self.collider.shape.contains_point(&self.pose, vector(p))
    }
}

/// Whether a world point is inside one fill.
pub(crate) enum Inside {
    Box {
        unturn: RPose,
        half: [f32; 3],
    },
    Sphere {
        centre: [f32; 3],
        radius: f32,
    },
    Mesh(MeshParity),
    /// What lands in `inner` moving by up to `by` (`flip_source.rs`),
    /// tested at `samples` + 1 points along the way.
    Swept {
        inner: Box<Inside>,
        by: [f32; 3],
        samples: u32,
    },
}

impl Inside {
    pub(crate) fn contains(&self, p: [f32; 3]) -> bool {
        match self {
            Inside::Box { unturn, half } => {
                let local = array(*unturn * vector(p));
                (0..3).all(|a| local[a].abs() <= half[a])
            }
            Inside::Sphere { centre, radius } => {
                let d: f32 = (0..3).map(|a| (p[a] - centre[a]).powi(2)).sum();
                d <= radius * radius
            }
            Inside::Mesh(mesh) => mesh.contains(p),
            Inside::Swept { inner, by, samples } => (0..=*samples).any(|s| {
                let t = s as f32 / *samples as f32;
                inner.contains([0, 1, 2].map(|a| p[a] + by[a] * t))
            }),
        }
    }
}

/// A closed mesh in world space with its triangles binned by the voxel
/// rows (along X) their y-z bounds touch.
pub(crate) struct MeshParity {
    triangles: Vec<[[f64; 3]; 3]>,
    rows: Vec<Vec<u32>>,
    d: Dims,
}

impl MeshParity {
    fn new(triangles: &[[[f32; 3]; 3]], pose: &RPose, d: &Dims) -> MeshParity {
        let triangles: Vec<[[f64; 3]; 3]> = triangles
            .iter()
            .map(|t| t.map(|p| array(*pose * vector(p)).map(f64::from)))
            .collect();
        let [ny, nz] = [d.n[1], d.n[2]];
        let mut rows = vec![Vec::new(); ny * nz];
        let row_of = |v: f64, a: usize| ((v - f64::from(d.origin[a])) / f64::from(d.dx)).floor();
        for (index, t) in triangles.iter().enumerate() {
            let lo = [1, 2].map(|a| t.iter().map(|p| p[a]).fold(f64::INFINITY, f64::min));
            let hi = [1, 2].map(|a| t.iter().map(|p| p[a]).fold(f64::NEG_INFINITY, f64::max));
            let (j0, j1) = (row_of(lo[0], 1), row_of(hi[0], 1));
            let (k0, k1) = (row_of(lo[1], 2), row_of(hi[1], 2));
            if j1 < 0.0 || k1 < 0.0 || j0 >= ny as f64 || k0 >= nz as f64 {
                continue;
            }
            let clamp = |v: f64, n: usize| v.clamp(0.0, (n - 1) as f64) as usize;
            for k in clamp(k0, nz)..=clamp(k1, nz) {
                for j in clamp(j0, ny)..=clamp(j1, ny) {
                    rows[j + ny * k].push(index as u32);
                }
            }
        }
        MeshParity {
            triangles,
            rows,
            d: *d,
        }
    }

    /// An odd number of crossings along +X.
    fn contains(&self, p: [f32; 3]) -> bool {
        let d = &self.d;
        let row = |a: usize| {
            let v = ((p[a] - d.origin[a]) / d.dx).floor();
            v.clamp(0.0, (d.n[a] - 1) as f32) as usize
        };
        let (j, k) = (row(1), row(2));
        let p = p.map(f64::from);
        let mut crossings = 0u32;
        for &t in &self.rows[j + d.n[1] * k] {
            let [a, b, c] = self.triangles[t as usize];
            // Signed areas in the y-z plane, as barycentric weights.
            let edge = |u: [f64; 3], v: [f64; 3]| {
                (v[1] - u[1]) * (p[2] - u[2]) - (v[2] - u[2]) * (p[1] - u[1])
            };
            let (wa, wb, wc) = (edge(b, c), edge(c, a), edge(a, b));
            let all_in =
                (wa >= 0.0 && wb >= 0.0 && wc >= 0.0) || (wa <= 0.0 && wb <= 0.0 && wc <= 0.0);
            let area = wa + wb + wc;
            if !all_in || area == 0.0 {
                continue;
            }
            let x = (wa * a[0] + wb * b[0] + wc * c[0]) / area;
            if x > p[0] {
                crossings += 1;
            }
        }
        crossings % 2 == 1
    }
}

pub(crate) fn inside_of(
    shape: &FlipShape,
    frame: Pose,
    d: &Dims,
) -> Option<(Inside, [f32; 3], [f32; 3])> {
    let pose = rapier_pose(frame);
    let centre = frame.position;
    match shape {
        FlipShape::Box { half_extents: h } => {
            let axes = [Vector::X, Vector::Y, Vector::Z].map(|a| pose.rotation * a);
            let reach: [f32; 3] =
                [0, 1, 2].map(|w| (0..3).map(|a| (axes[a][w] * h[a]).abs()).sum());
            let lo = [0, 1, 2].map(|a| centre[a] - reach[a]);
            let hi = [0, 1, 2].map(|a| centre[a] + reach[a]);
            Some((
                Inside::Box {
                    unturn: pose.inverse(),
                    half: *h,
                },
                lo,
                hi,
            ))
        }
        FlipShape::Sphere { radius } => Some((
            Inside::Sphere {
                centre,
                radius: *radius,
            },
            centre.map(|c| c - radius),
            centre.map(|c| c + radius),
        )),
        FlipShape::Mesh { triangles } => {
            let mesh = MeshParity::new(triangles, &pose, d);
            let corners = mesh.triangles.iter().flatten();
            let lo = [0, 1, 2].map(|a| {
                corners
                    .clone()
                    .map(|p| p[a] as f32)
                    .fold(f32::INFINITY, f32::min)
            });
            let hi = [0, 1, 2].map(|a| {
                corners
                    .clone()
                    .map(|p| p[a] as f32)
                    .fold(f32::NEG_INFINITY, f32::max)
            });
            Some((Inside::Mesh(mesh), lo, hi))
        }
        FlipShape::Points { .. } => None,
    }
}

/// A fill's inside test, its world bounds (low, high) and its velocity.
pub(crate) type FillShape = (Inside, [f32; 3], [f32; 3], [f32; 3]);

/// Whether a point is inside the domain's box.
pub(crate) fn in_domain(d: &Dims, p: [f32; 3]) -> bool {
    (0..3).all(|a| p[a] >= d.origin[a] && p[a] <= d.origin[a] + d.n[a] as f32 * d.dx)
}

/// The starting particles of a domain: its fills, outside the bodies at
/// the start frame.
pub(crate) fn fill(desc: &FlipDesc, d: &Dims, seed: u64, bodies: &[PlacedCollider]) -> FlipFrame {
    let mut out = FlipFrame {
        flip: desc.id,
        particle_volume: desc.particle_volume(),
        voxel_size: desc.voxel_size,
        grid_origin: d.origin,
        grid_size: d.n.map(|n| n as u32),
        ..FlipFrame::default()
    };
    let cap = desc.max_particles as usize;
    let blocked = |p: [f32; 3]| bodies.iter().any(|b| b.contains(p));
    let push = |out: &mut FlipFrame, p: [f32; 3], v: [f32; 3]| out.push(p, v, desc.rest.as_ref());
    // Point fills first, as given.
    for fill in &desc.fills {
        if let FlipShape::Points { points } = &fill.shape {
            let pose = rapier_pose(fill.frame);
            for &p in points {
                let p = array(pose * vector(p));
                if out.len() < cap && in_domain(d, p) && !blocked(p) {
                    push(&mut out, p, fill.velocity);
                }
            }
        }
    }
    let shapes: Vec<FillShape> = desc
        .fills
        .iter()
        .filter_map(|f| inside_of(&f.shape, f.frame, d).map(|(i, lo, hi)| (i, lo, hi, f.velocity)))
        .collect();
    seed_shapes(desc, d, [seed, desc.id.0], &shapes, &blocked, &mut out);
    out
}

/// Liquid filling the inside of the closed `triangles` (world space),
/// moving at `velocity`, seeded as a fill is but with `keys`, past the
/// voxels `skip` turns down.
pub(crate) fn fill_inside(
    desc: &FlipDesc,
    d: &Dims,
    keys: [u64; 2],
    (triangles, velocity): (Vec<[Vec3; 3]>, Vec3),
    skip: &dyn Fn([f32; 3]) -> bool,
    out: &mut FlipFrame,
) {
    let shape = FlipShape::Mesh { triangles };
    if let Some((inside, lo, hi)) = inside_of(&shape, Pose::IDENTITY, d) {
        seed_shapes(desc, d, keys, &[(inside, lo, hi, velocity)], skip, out);
    }
}

/// Seeds `desc.particles_per_cell` jittered particles in every voxel
/// that overlaps `shapes`, where a shape holds them and `skip` doesn't
/// turn them down, up to the cap.
pub(crate) fn seed_shapes(
    desc: &FlipDesc,
    d: &Dims,
    keys: [u64; 2],
    shapes: &[FillShape],
    skip: &dyn Fn([f32; 3]) -> bool,
    out: &mut FlipFrame,
) {
    if shapes.is_empty() {
        return;
    }
    let cap = desc.max_particles as usize;
    let range = |a: usize| {
        let lo = shapes.iter().map(|s| s.1[a]).fold(f32::INFINITY, f32::min);
        let hi = shapes
            .iter()
            .map(|s| s.2[a])
            .fold(f32::NEG_INFINITY, f32::max);
        let cell = |v: f32| {
            ((v - d.origin[a]) / d.dx)
                .floor()
                .clamp(0.0, (d.n[a] - 1) as f32) as usize
        };
        cell(lo)..=cell(hi)
    };
    let ppc = desc.particles_per_cell as usize;
    let side = (ppc as f32).cbrt().round() as usize;
    let stratified = side * side * side == ppc;
    for k in range(2) {
        for j in range(1) {
            for i in range(0) {
                let cell = d.cell(i, j, k) as u64;
                for s in 0..ppc {
                    if out.len() >= cap {
                        return;
                    }
                    let r = |a: u64| unit(&[keys[0], keys[1], cell, s as u64, a]);
                    let jitter: [f32; 3] = if stratified {
                        let sub = [s % side, (s / side) % side, s / (side * side)];
                        [0, 1, 2].map(|a| (sub[a] as f32 + r(a as u64)) / side as f32)
                    } else {
                        [0, 1, 2].map(|a| r(a as u64))
                    };
                    let ijk = [i, j, k];
                    let p = [0, 1, 2].map(|a| d.origin[a] + (ijk[a] as f32 + jitter[a]) * d.dx);
                    let Some(shape) = shapes.iter().find(|s| s.0.contains(p)) else {
                        continue;
                    };
                    if !skip(p) {
                        out.push(p, shape.3, desc.rest.as_ref());
                    }
                }
            }
        }
    }
}

/// An emitter's frame `t` through the step into `frame`.
fn emitter_pose(e: &FlipEmitter, frame: i32, t: f32) -> RPose {
    if e.track.is_empty() {
        return rapier_pose(e.frame);
    }
    let at = |f: i32| -> Pose {
        let i = (i64::from(f) - i64::from(e.track_first_frame)).clamp(0, e.track.len() as i64 - 1);
        e.track[i as usize]
    };
    blend_poses(at(frame - 1), at(frame), t)
}

/// When the emitting starts and stops, in frames since the start frame
/// (the step into frame `start` begins at `start - 1`).
fn window(e: &FlipEmitter, frame_start: i32) -> (f64, f64) {
    let from = (i64::from(e.start) - 1 - i64::from(frame_start)) as f64;
    let to = (i64::from(e.end) - i64::from(frame_start)) as f64;
    (from, to)
}

/// How many particles an emitter has made by `time` (frames since the
/// start frame).
fn made_by(e: &FlipEmitter, clock: &Clock, particle_volume: f64, time: f64) -> u64 {
    let (from, to) = window(e, clock.frame_start());
    let seconds = clock.seconds_between(from, time.clamp(from, to));
    let count = f64::from(e.rate) * seconds / particle_volume;
    if count.is_finite() && count > 0.0 {
        count.floor() as u64
    } else {
        0
    }
}

/// When a step runs: into `frame`, from `t0` to `t1` of the way through it.
pub(crate) struct StepTime<'a> {
    pub frame: i32,
    /// Simulated time (slow motion).
    pub clock: &'a Clock,
    pub t0: f32,
    pub t1: f32,
}

/// Adds what each emitter makes during one step, up to the cap.
pub(crate) fn emit(desc: &FlipDesc, seed: u64, time: &StepTime, out: &mut FlipFrame) {
    let pv = f64::from(desc.particle_volume());
    let base = f64::from(time.frame - 1 - time.clock.frame_start());
    let cap = desc.max_particles as usize;
    for (n, e) in desc.emitters.iter().enumerate() {
        let made = |t: f32| made_by(e, time.clock, pv, base + f64::from(t));
        let (first, last) = (made(time.t0), made(time.t1));
        if first == last {
            continue;
        }
        let pose = emitter_pose(e, time.frame, time.t1);
        let velocity = array(pose.rotation * vector(e.velocity));
        for serial in first..last {
            if out.len() >= cap {
                return;
            }
            let keys = [seed, desc.id.0, n as u64, serial];
            let local = sample_shape(&e.shape, &keys);
            out.push(array(pose * vector(local)), velocity, desc.rest.as_ref());
        }
    }
}

/// A random point in an emitter's shape (its own space).
fn sample_shape(shape: &FlipEmitterShape, keys: &[u64; 4]) -> [f32; 3] {
    let r = |attempt: u64, a: u64| unit(&[keys[0], keys[1], keys[2], keys[3], attempt, a]);
    match shape {
        FlipEmitterShape::Box { half_extents: h } => {
            [0, 1, 2].map(|a| (2.0 * r(0, a as u64) - 1.0) * h[a])
        }
        FlipEmitterShape::Sphere { radius } => {
            for attempt in 0..64 {
                let p = [0, 1, 2].map(|a| 2.0 * r(attempt, a) - 1.0);
                if p.iter().map(|v| v * v).sum::<f32>() <= 1.0 {
                    return p.map(|v| v * radius);
                }
            }
            [0.0; 3]
        }
    }
}
