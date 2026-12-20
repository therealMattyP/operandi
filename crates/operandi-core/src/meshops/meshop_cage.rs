//! Cage Deformer as a Mesh Stack deformer (`deform.cage.item`,
//! Operandi's own id; deformer sources step 6): any mesh item can be a
//! cage around another mesh. Moving the cage's points, moving the cage
//! item, or deforming it with its own stack (a skin on a rig, say) moves
//! the mesh inside smoothly with it, so a low-poly cage can drive a
//! high-poly mesh.
//!
//! Method: **mean value coordinates** for closed triangle meshes (Ju,
//! Schaefer and Warren, "Mean Value Coordinates for Closed Triangular
//! Meshes", SIGGRAPH 2005), from the published formula. Each point of the
//! mesh gets one weight per cage point (they add up to 1, and the
//! weighted rest cage points give back the point itself), so a cage that
//! is moved, turned or scaled as a whole carries the mesh exactly, and
//! the weights are smooth everywhere. They are closed-form (no solve), so
//! binding stays quick on big meshes. Points outside the cage still
//! follow, more loosely.
//!
//! Bind saves only the cage's points as they are at that moment, in this
//! mesh's space (`rest`), with the step. The weights are worked out from
//! the step's input and that rest cage, kept in memory and reused while
//! neither changes, so a drag only pays for `points × moved cage points`
//! multiply-adds a frame, split over the cores. A point moves by the
//! weighted sum of the cage points' moves from rest, so an unmoved cage
//! leaves the mesh exactly as it was.
//!
//! Provisional (MOQ-68): values and defaults are Operandi's own. The cage
//! should be closed with its polygons facing one way; an open cage still
//! deforms, without the exact carry. When the cage's point count changes
//! after Bind the step passes the mesh through and asks for a Rebind.
use crate::meshop_deformer_common::{FOLDER, deform_points, strength};
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, OpNote, Typed, TypedOp};
use crate::{Mesh, Result};
use glam::{DMat4, DVec3};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::hash::{Hash, Hasher};
use std::sync::{Arc, LazyLock, Mutex};

pub const CAGE_ID: &str = "deform.cage.item";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct CageOp {
    /// The cage mesh item (0 = none).
    pub cage: u64,
    pub strength: f64,
    /// The cage's points at Bind, in this mesh's space; empty until bound.
    pub rest: Vec<[f64; 3]>,
}
impl Default for CageOp {
    fn default() -> Self {
        Self {
            cage: 0,
            strength: 1.,
            rest: Vec::new(),
        }
    }
}

/// Each mesh point's weight on each cage point, row by row (`n` per
/// point). Kept as `f32` to halve the memory on big meshes; the move
/// they weigh is added in `f64`. A row of zeros is a point the cage
/// can't place (it stays).
pub struct Weights {
    pub n: usize,
    pub w: Vec<f32>,
}

/// The cage's triangles as point triples (curves and broken polygons
/// left out).
pub fn cage_triangles(cage: &Mesh) -> Vec<[u32; 3]> {
    let mut out = Vec::new();
    for (f, face) in cage.faces.iter().enumerate() {
        if cage.is_polyline(f) {
            continue;
        }
        // The drawn surface's triangles (bent quads too); a polygon that
        // can't be cut that way is fanned from its first point, so the
        // cage never gets a hole.
        match cage.surface_triangles(f) {
            Ok(tris) => out.extend(tris.into_iter().map(|t| t.map(|c| face.vertices[c]))),
            Err(_) => {
                let v = &face.vertices;
                out.extend((1..v.len().saturating_sub(1)).map(|k| [v[0], v[k], v[k + 1]]));
            }
        }
    }
    out
}

/// Mean value coordinates of `x` against cage `points` with triangles
/// `tris` (Ju, Schaefer and Warren 2005), written into `out` (one per
/// cage point, adding up to 1). `false` when `x` can't be placed (a
/// degenerate cage): `out` is then all zero.
pub fn mean_value_coordinates(
    x: DVec3,
    points: &[DVec3],
    tris: &[[u32; 3]],
    out: &mut [f64],
) -> bool {
    out.fill(0.);
    // On a cage point: all its weight.
    let mut d = Vec::with_capacity(points.len());
    let mut u = Vec::with_capacity(points.len());
    for (j, p) in points.iter().enumerate() {
        let v = *p - x;
        let len = v.length();
        if len < 1e-12 {
            out[j] = 1.;
            return true;
        }
        d.push(len);
        u.push(v / len);
    }
    for t in tris {
        let i = t.map(|k| k as usize);
        let uu = i.map(|k| u[k]);
        let dd = i.map(|k| d[k]);
        let mut th = [0.; 3];
        for k in 0..3 {
            let l = (uu[(k + 1) % 3] - uu[(k + 2) % 3]).length();
            th[k] = 2. * (l / 2.).min(1.).asin();
        }
        let h = (th[0] + th[1] + th[2]) / 2.;
        if std::f64::consts::PI - h < 1e-9 {
            // On this triangle: its own barycentric weights alone.
            out.fill(0.);
            for k in 0..3 {
                out[i[k]] = th[k].sin() * dd[(k + 2) % 3] * dd[(k + 1) % 3];
            }
            let sum: f64 = i.iter().map(|&k| out[k]).sum();
            if sum.abs() < 1e-300 {
                out.fill(0.);
                return false;
            }
            i.iter().for_each(|&k| out[k] /= sum);
            return true;
        }
        let sign = uu[0].dot(uu[1].cross(uu[2])).signum();
        let mut c = [0.; 3];
        let mut s = [0.; 3];
        let mut skip = false;
        for k in 0..3 {
            let below = th[(k + 1) % 3].sin() * th[(k + 2) % 3].sin();
            if below.abs() < 1e-12 {
                skip = true;
                break;
            }
            c[k] = (2. * h.sin() * (h - th[k]).sin() / below - 1.).clamp(-1., 1.);
            s[k] = sign * (1. - c[k] * c[k]).max(0.).sqrt();
            if s[k].abs() <= 1e-9 {
                // Beside the triangle in its own plane: it adds nothing.
                skip = true;
                break;
            }
        }
        if skip {
            continue;
        }
        for k in 0..3 {
            let (k1, k2) = ((k + 1) % 3, (k + 2) % 3);
            out[i[k]] += (th[k] - c[k1] * th[k2] - c[k2] * th[k1]) / (dd[k] * th[k1].sin() * s[k2]);
        }
    }
    let sum: f64 = out.iter().sum();
    if !sum.is_finite() || sum.abs() < 1e-300 {
        out.fill(0.);
        return false;
    }
    out.iter_mut().for_each(|w| *w /= sum);
    true
}

/// Every point's weights (in parallel).
pub fn weights_of(points: &[DVec3], cage: &[DVec3], tris: &[[u32; 3]]) -> Weights {
    let n = cage.len();
    let mut w = vec![0f32; points.len() * n];
    if n > 0 {
        w.par_chunks_mut(n).zip(points.par_iter()).for_each_init(
            || vec![0.; n],
            |row, (out, &p)| {
                mean_value_coordinates(p, cage, tris, row);
                out.iter_mut()
                    .zip(row.iter())
                    .for_each(|(o, &x)| *o = x as f32);
            },
        );
    }
    Weights { n, w }
}

/// The weights cache: the last few bindings worked out, by what they were
/// worked out from (a hash of the points, the rest cage and its
/// triangles).
type Cache = Vec<(u64, Arc<Weights>)>;
static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(Default::default);
/// How many bindings the cache keeps (a cage step or two being edited,
/// plus the copies other evaluations make).
const KEEP: usize = 4;

fn key(points: &[DVec3], cage: &[DVec3], tris: &[[u32; 3]]) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    points.len().hash(&mut h);
    for p in points.iter().chain(cage) {
        p.to_array().map(f64::to_bits).hash(&mut h);
    }
    tris.hash(&mut h);
    h.finish()
}

/// The weights for `points` in cage `cage` (its rest points) with `tris`,
/// from the cache when they were worked out before.
pub fn cached_weights(points: &[DVec3], cage: &[DVec3], tris: &[[u32; 3]]) -> Arc<Weights> {
    let k = key(points, cage, tris);
    {
        let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(at) = c.iter().position(|(x, _)| *x == k) {
            let hit = c.remove(at);
            let w = hit.1.clone();
            c.insert(0, hit);
            return w;
        }
    }
    let w = Arc::new(weights_of(points, cage, tris));
    let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    c.insert(0, (k, w.clone()));
    c.truncate(KEEP);
    w
}

/// The cage's triangles cut in its rest shape: how a polygon is split
/// depends on where its points are, so cutting the moved cage would give
/// other triangles (other weights, and a cache miss) as it moves.
fn rest_triangles(cage: &Mesh, rest: &[DVec3]) -> Vec<[u32; 3]> {
    let mut at_rest = cage.clone();
    at_rest.vertices = rest.to_vec();
    cage_triangles(&at_rest)
}

fn points_of(rest: &[[f64; 3]]) -> Vec<DVec3> {
    rest.iter().map(|&p| DVec3::from_array(p)).collect()
}

impl TypedOp for CageOp {
    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        if self.cage == 0 {
            return Ok(ctx.input.clone());
        }
        let pass = |text: String| {
            ctx.note(OpNote {
                item: self.cage,
                text,
                problem: true,
            });
            Ok(ctx.input.clone())
        };
        let source = match ctx.links.iter().find(|l| l.item == self.cage) {
            Some(l) => match &l.source {
                Ok(s) => s,
                Err(why) => return pass(format!("Cage: {why}")),
            },
            None => return pass("Cage: the cage item is gone".into()),
        };
        if self.rest.is_empty() {
            return pass("Not bound yet: press Bind to fit the mesh into the Cage".into());
        }
        let cage = source.local_mesh();
        if cage.vertices.len() != self.rest.len() {
            return pass("The Cage's points changed since binding: press Rebind".into());
        }
        let rest = points_of(&self.rest);
        let tris = rest_triangles(&cage, &rest);
        if tris.is_empty() {
            return pass(format!("Cage: {} has no polygons", source.name));
        }
        // Only the cage points that moved from rest count: an unmoved cage
        // is no change at all, and a drag of a few points stays cheap.
        let moved: Vec<(usize, DVec3)> = cage
            .vertices
            .iter()
            .zip(&rest)
            .map(|(now, was)| *now - *was)
            .enumerate()
            .filter(|(_, d)| *d != DVec3::ZERO)
            .collect();
        if moved.is_empty() {
            return Ok(ctx.input.clone());
        }
        let w = cached_weights(&ctx.input.vertices, &rest, &tris);
        let n = w.n;
        let to: Vec<DVec3> = ctx
            .input
            .vertices
            .par_iter()
            .enumerate()
            .map(|(i, &p)| {
                let row = &w.w[i * n..(i + 1) * n];
                p + moved
                    .iter()
                    .map(|&(j, d)| d * f64::from(row[j]))
                    .sum::<DVec3>()
            })
            .collect();
        deform_points(ctx, self.strength, |i, p| to.get(i).copied().unwrap_or(p))
    }
}

/// Bind: the Rest value for Cage step `op` of `item`: the cage's points
/// as they are now (its own stack evaluated afresh), in `item`'s space.
/// Also works the weights out once, so the first frame after it is quick.
pub fn bind(scene: &crate::Scene, item: u64, op: u64) -> Result<serde_json::Value> {
    let it = scene.item(item).ok_or("Cage: the item is gone")?;
    let stack = it
        .mesh_stack
        .as_ref()
        .ok_or("Cage: the item has no Mesh Stack")?;
    let index = stack.index_of(op).ok_or("Cage: the step is gone")?;
    if stack.ops[index].kind.type_id() != CAGE_ID {
        return Err("Only a Cage Deformer step binds to a cage".into());
    }
    let values: CageOp = serde_json::from_value(
        crate::meshops::meshop_deformer_influence::own_values(&stack.ops[index].kind.values()),
    )
    .map_err(|e| format!("Cage: {e}"))?;
    if values.cage == 0 {
        return Err("Cage: pick a Cage first".into());
    }
    let cage = scene
        .item(values.cage)
        .filter(|c| c.is_mesh() && c.kit.is_none() && c.id != item)
        .ok_or("Cage: the Cage isn't another mesh item")?;
    let runtime = crate::mesh_stack::Runtime::default();
    let cage_mesh: Mesh = match runtime.current(scene, cage) {
        Some(e) => (*e.mesh).clone(),
        None => (**cage.mesh.shared()).clone(),
    };
    let to_local: DMat4 = scene.world_to_local(item)? * scene.world_matrix(values.cage)?;
    let rest: Vec<DVec3> = cage_mesh
        .vertices
        .iter()
        .map(|&p| to_local.transform_point3(p))
        .collect();
    let tris = rest_triangles(&cage_mesh, &rest);
    if tris.is_empty() {
        return Err(format!("Cage: {} has no polygons", cage.name));
    }
    // The step's input: the stack evaluated up to (not including) it.
    let mut below = scene.clone();
    if let Some(s) = below.item_mut(item).and_then(|i| i.mesh_stack.as_mut()) {
        s.ops.truncate(index);
    }
    let cut = below.item(item).ok_or("Cage: the item is gone")?;
    let input: Mesh = match runtime.current(&below, cut) {
        Some(e) => (*e.mesh).clone(),
        None => (**cut.mesh.shared()).clone(),
    };
    cached_weights(&input.vertices, &rest, &tris);
    serde_json::to_value(rest.iter().map(|p| p.to_array()).collect::<Vec<_>>())
        .map_err(|e| e.to_string())
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    crate::meshops::meshop_deformer_influence::deformers(vec![Arc::new(Typed::<CageOp>::new(
        CAGE_ID,
        "Cage Deformer",
        FOLDER,
        true,
        vec![
            Field::new("cage", "Cage", FieldKind::Item),
            strength(),
            Field::new("rest", "Rest Cage", FieldKind::Hidden),
        ],
    ))])
}
