//! Particle Surface meshing (physics stage 11): a closed, smooth surface
//! around a cloud of particles, for liquids, sand and particle systems.
//!
//! Operandi's own method, written for this tool (no library):
//!
//! 1. **Field.** Every grid point near particles gets a distance-like
//!    value from the particles around it: the weighted mean position x̄ and
//!    mean radius r̄ of the particles within reach (weight
//!    `(1 - d²/R²)³`, R = reach), and the value `|x - x̄| - r̄`
//!    (the averaged-position surface of Zhu and Bridson, "Animating Sand
//!    as a Fluid", 2005). A lone particle becomes a sphere of its radius;
//!    a packed crowd becomes one flat sheet instead of a heap of balls.
//!    The grid is sparse: blocks of 8×8×8 points exist only near
//!    particles, so a splash far from the pool costs only its own blocks.
//!    The lattice is anchored at the world origin, so a still surface
//!    doesn't shimmer from frame to frame.
//! 2. **Untangling.** Where a grid cell's inside corners (or outside
//!    ones) don't touch along the cell's edges, a surface through it would
//!    pinch or put four polygons on one edge. The nearest outside corner
//!    of such a cell is moved just inside, until no cell is like that
//!    (it only ever adds inside, so it ends). The surface stays closed and
//!    every edge has two polygons; thin necks are joined, not torn.
//! 3. **Surface nets.** One point per grid cell the surface passes
//!    through, at the mean of the crossings on the cell's edges (found by
//!    linear interpolation of the field), and one quad per grid edge whose
//!    ends lie on different sides, facing out.
//! 4. **Smoothing.** Taubin passes (a shrink step, then a slightly bigger
//!    grow step) round off the grid's stair steps without shrinking the
//!    body the way plain averaging would.
//!
//! With Point Smoothing or Stretched blobs (physics_surface_kernels.rs)
//! the particles first become blobs: moved towards their neighbours and,
//! stretched, shaped like how their neighbours spread (after Yu and Turk
//! 2013). Stretched blobs weigh by their stretched distance q (weight
//! `(1 − q²)³`) and step 1 also averages their shapes: the value is
//! `(|S̄·(x − x̄)| − 1)·r̄`, S̄ the weighted mean of the matrices taking an
//! offset to the blob's own radius ball. A round blob's S is 1/r, so a
//! lone particle is still a ball of its radius and a packed crowd is still
//! as big as with round blobs; a one-particle sheet is as thin as its
//! flattened blobs.
//!
//! Pure geometry: no scene, no items; `physics_surface.rs` feeds it the
//! shown particles and puts the result in the scene.
use glam::{DMat3, DVec3};
use rayon::prelude::*;

use crate::Result;
use crate::fxhash::{FxHashMap, FxHashSet};
use crate::physics::physics_surface_kernels::{BlobSettings, Blobs, blobs};
use crate::physics::physics_surface_nets::{
    BLOCK, BLOCK_POINTS, BlockField, BlockKey, Field, local_index, surface_nets, untangle,
};

/// Most grid points one surface may use (2^27, about 1 GB of field at
/// its worst); past it the Voxel Size is too fine for the particles.
pub const MAX_GRID_POINTS: usize = 1 << 27;
/// Taubin's shrink factor (λ) and grow factor (μ): the textbook pair,
/// μ slightly bigger than λ so a pass keeps the volume.
const TAUBIN_LAMBDA: f64 = 0.5;
const TAUBIN_MU: f64 = -0.53;

/// How the surface is built.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceParams {
    /// Metres: a lone particle's sphere radius at size 1.
    pub radius: f64,
    /// Metres: the grid spacing. Smaller is finer and slower.
    pub voxel_size: f64,
    /// Reach of a particle, as a multiple of its radius (more joins
    /// particles farther apart into one sheet).
    pub reach: f64,
    /// Smoothing passes over the finished surface.
    pub smoothing: u32,
    /// 0 to 1: how far each particle moves to its neighbours' mean first.
    pub point_smoothing: f64,
    /// Stretched blobs at most this many times longer than wide; `None`
    /// keeps them round (the averaged-position field).
    pub stretch: Option<f64>,
}

/// A finished surface: points and outward-facing quads, in world space.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SurfaceMesh {
    pub points: Vec<DVec3>,
    pub quads: Vec<[u32; 4]>,
}

/// The surface around `points`, each with `sizes[i]` × `radius` as its
/// radius (`sizes` empty: all size 1). Empty when there are no points.
pub fn mesh_particles(points: &[DVec3], sizes: &[f64], p: &SurfaceParams) -> Result<SurfaceMesh> {
    check(p)?;
    let radii: Vec<f64> = (0..points.len())
        .map(|i| p.radius * sizes.get(i).copied().unwrap_or(1.0).max(0.0))
        .collect();
    let keep: Vec<usize> = (0..points.len())
        .filter(|&i| radii[i] > 0.0 && points[i].is_finite())
        .collect();
    if keep.is_empty() {
        return Ok(SurfaceMesh::default());
    }
    let settings = BlobSettings {
        reach: p.reach,
        point_smoothing: p.point_smoothing,
        stretch: p.stretch,
    };
    let blobs = blobs(points, &radii, &keep, settings);
    let mut field = build_field(&blobs, &radii, &keep, p)?;
    untangle(&mut field);
    let mut mesh = surface_nets(&field);
    smooth(&mut mesh, p.smoothing);
    Ok(mesh)
}

fn check(p: &SurfaceParams) -> Result<()> {
    if !(p.radius.is_finite() && p.radius > 0.0) {
        return Err("Particle Radius must be above 0".into());
    }
    if !(p.voxel_size.is_finite() && p.voxel_size > 0.0) {
        return Err("Voxel Size must be above 0".into());
    }
    if !(p.reach.is_finite() && p.reach >= 1.0) {
        return Err("Reach must be at least 1".into());
    }
    if !(0.0..=1.0).contains(&p.point_smoothing) {
        return Err("Point Smoothing must be between 0 and 1".into());
    }
    if p.stretch.is_some_and(|k| !(k.is_finite() && k >= 1.0)) {
        return Err("Stretch must be at least 1".into());
    }
    Ok(())
}

/// Particles binned by the block they sit in.
fn bin(points: &[DVec3], keep: &[usize], h: f64) -> FxHashMap<BlockKey, Vec<u32>> {
    let mut bins: FxHashMap<BlockKey, Vec<u32>> = FxHashMap::default();
    let block = h * BLOCK as f64;
    for &i in keep {
        let q = points[i] / block;
        let key = [q.x.floor() as i64, q.y.floor() as i64, q.z.floor() as i64];
        bins.entry(key).or_default().push(i as u32);
    }
    bins
}

fn build_field(blobs: &Blobs, radii: &[f64], keep: &[usize], p: &SurfaceParams) -> Result<Field> {
    let h = p.voxel_size;
    // Stretched blobs reach farther along a sheet than round ones.
    let max_reach = blobs.max_extent(keep);
    let outside = keep.iter().map(|&i| radii[i]).fold(0.0, f64::max) * p.reach;
    let bins = bin(&blobs.centres, keep, h);
    // Blocks a particle can touch, plus one grid step so every cell with an
    // inside corner has its lowest corner in a block (surface_nets walks
    // cells by their lowest corner).
    let span = ((max_reach + 2.0 * h) / (h * BLOCK as f64)).ceil() as i64;
    let mut targets: FxHashSet<BlockKey> = FxHashSet::default();
    for key in bins.keys() {
        for dz in -span..=span {
            for dy in -span..=span {
                for dx in -span..=span {
                    targets.insert([key[0] + dx, key[1] + dy, key[2] + dz]);
                }
            }
            if targets.len() * BLOCK_POINTS > MAX_GRID_POINTS {
                return Err(too_fine());
            }
        }
    }
    let targets: Vec<BlockKey> = targets.into_iter().collect();
    let ctx = Splat {
        points: &blobs.centres,
        extents: &blobs.extents,
        radii,
        reach: p.reach,
        h,
        bins: &bins,
        span,
        outside,
        shapes: blobs.shapes.as_deref(),
    };
    let blocks: FxHashMap<BlockKey, BlockField> = targets
        .par_iter()
        .filter_map(|&key| ctx.block(key).map(|b| (key, b)))
        .collect();
    Ok(Field { h, blocks, outside })
}

fn too_fine() -> String {
    "Voxel Size is too small for these particles: raise it".into()
}

/// What filling one block needs.
struct Splat<'a> {
    /// The blobs' centres.
    points: &'a [DVec3],
    /// Half the box around each blob.
    extents: &'a [DVec3],
    radii: &'a [f64],
    reach: f64,
    h: f64,
    bins: &'a FxHashMap<BlockKey, Vec<u32>>,
    span: i64,
    outside: f64,
    /// Stretched blobs' shapes (offset to unit ball at their reach);
    /// `None`: round blobs.
    shapes: Option<&'a [DMat3]>,
}

/// One block's running sums: weight, weighted position, radius and (with
/// stretched blobs) shape.
struct Sums {
    w: [f64; BLOCK_POINTS],
    wp: [DVec3; BLOCK_POINTS],
    wr: [f64; BLOCK_POINTS],
    /// Empty for round blobs.
    ws: Vec<DMat3>,
}

impl Splat<'_> {
    /// The field of the block at `key`; `None` when no particle reaches it.
    fn block(&self, key: BlockKey) -> Option<BlockField> {
        let mut sums = Sums {
            w: [0.0; BLOCK_POINTS],
            wp: [DVec3::ZERO; BLOCK_POINTS],
            wr: [0.0; BLOCK_POINTS],
            ws: match self.shapes {
                Some(_) => vec![DMat3::ZERO; BLOCK_POINTS],
                None => Vec::new(),
            },
        };
        let base = key.map(|c| c * BLOCK);
        let mut any = false;
        for dz in -self.span..=self.span {
            for dy in -self.span..=self.span {
                for dx in -self.span..=self.span {
                    let Some(list) = self.bins.get(&[key[0] + dx, key[1] + dy, key[2] + dz]) else {
                        continue;
                    };
                    for &i in list {
                        let i = i as usize;
                        any |= self.add(base, i, &mut sums);
                    }
                }
            }
        }
        if !any {
            return None;
        }
        let mut out: BlockField = Box::new([self.outside; BLOCK_POINTS]);
        for z in 0..BLOCK {
            for y in 0..BLOCK {
                for x in 0..BLOCK {
                    let n = local_index([x, y, z]);
                    let w = sums.w[n];
                    if w <= 0.0 {
                        continue;
                    }
                    let at = DVec3::new(
                        (base[0] + x) as f64,
                        (base[1] + y) as f64,
                        (base[2] + z) as f64,
                    ) * self.h;
                    let (off, r) = (at - sums.wp[n] / w, sums.wr[n] / w);
                    out[n] = match sums.ws.get(n) {
                        Some(s) => ((*s * off).length() / w - 1.0) * r,
                        None => off.length() - r,
                    };
                }
            }
        }
        Some(out)
    }

    /// Adds particle `i`'s weights to the block whose first point is
    /// `base`; whether it reached any point.
    fn add(&self, base: [i64; 3], i: usize, sums: &mut Sums) -> bool {
        let p = self.points[i];
        let r = self.radii[i];
        let reach = r * self.reach;
        let lo = (p - self.extents[i]) / self.h;
        let hi = (p + self.extents[i]) / self.h;
        let range = |a: usize| {
            let from = (lo[a].ceil() as i64).max(base[a]) - base[a];
            let to = (hi[a].floor() as i64).min(base[a] + BLOCK - 1) - base[a];
            from..=to
        };
        let (rx, ry, rz) = (range(0), range(1), range(2));
        if rx.is_empty() || ry.is_empty() || rz.is_empty() {
            return false;
        }
        let inv = 1.0 / (reach * reach);
        let shape = self.shapes.map(|s| s[i]);
        // The blob's shape scaled to its radius ball (1/r when round).
        let own = shape.map(|g| g * self.reach);
        let mut hit = false;
        for z in rz {
            for y in ry.clone() {
                for x in rx.clone() {
                    let at = DVec3::new(
                        (base[0] + x) as f64,
                        (base[1] + y) as f64,
                        (base[2] + z) as f64,
                    ) * self.h;
                    let s = match shape {
                        Some(g) => (g * (at - p)).length_squared(),
                        None => (at - p).length_squared() * inv,
                    };
                    if s >= 1.0 {
                        continue;
                    }
                    let k = (1.0 - s).powi(3);
                    let n = local_index([x, y, z]);
                    sums.w[n] += k;
                    sums.wp[n] += p * k;
                    sums.wr[n] += r * k;
                    if let Some(g) = own {
                        sums.ws[n] += g * k;
                    }
                    hit = true;
                }
            }
        }
        hit
    }
}

/// `passes` Taubin smoothing passes over the points, along the quads'
/// edges.
fn smooth(mesh: &mut SurfaceMesh, passes: u32) {
    if passes == 0 || mesh.points.is_empty() {
        return;
    }
    let mut neighbours: Vec<Vec<u32>> = vec![Vec::new(); mesh.points.len()];
    for q in &mesh.quads {
        for j in 0..4 {
            let (a, b) = (q[j], q[(j + 1) % 4]);
            neighbours[a as usize].push(b);
            neighbours[b as usize].push(a);
        }
    }
    for list in &mut neighbours {
        list.sort_unstable();
        list.dedup();
    }
    for _ in 0..passes {
        for factor in [TAUBIN_LAMBDA, TAUBIN_MU] {
            let old = &mesh.points;
            let new: Vec<DVec3> = (0..old.len())
                .into_par_iter()
                .map(|i| {
                    let list = &neighbours[i];
                    if list.is_empty() {
                        return old[i];
                    }
                    let mean =
                        list.iter().map(|&j| old[j as usize]).sum::<DVec3>() / list.len() as f64;
                    old[i] + (mean - old[i]) * factor
                })
                .collect();
            mesh.points = new;
        }
    }
}
