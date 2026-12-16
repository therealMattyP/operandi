//! Geodesic Weight as a Mesh Stack op (`pmodel.geodesic.mOp`,
//! TYPE-IDS.md): a weight map (Map Name) of each point's distance from
//! the chosen points, measured along the mesh's edges. Normalize scales
//! it so the farthest point is 100%; Invert turns it round so the chosen
//! points are 100% and the farthest 0%. Points the chosen ones can't
//! reach get no weight.
//!
//! Advanced (on by default) measures across the polygons with the heat
//! method (heat_geodesic.rs, from Taz' heat_weight kit); off, distance
//! runs along the edges (shortest edge path). If the heat solve fails (no
//! polygons, a degenerate surface) the op falls back to edge paths.
//!
//! Start points (MFP-Q7, measured 2026-12-16): the op has no Selection
//! input. Its **Start Locators** (plain Locator items) give the start
//! points: the mesh point nearest each locator, whether the locator sits
//! on a point, between points or off the surface; a locator's size plays
//! no part. Each point takes its distance to the nearest start point.
//! With no locator linked, or with Triangulate Mesh off, no map is
//! written. (The reference reads the locators through an array input;
//! Operandi links them directly.)
use crate::mesh_stack_builtin::check;
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, SelElement, Typed, TypedOp};
use crate::{Mesh, Result};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GeodesicWeightOp {
    pub normalize: bool,
    pub advanced: bool,
    pub triangulate: bool,
    pub invert: bool,
    pub mapname: String,
    /// Start Locators: plain Locator item ids (MFP-Q7). Older files have
    /// none.
    #[serde(default)]
    pub locators: Vec<u64>,
}
impl Default for GeodesicWeightOp {
    fn default() -> Self {
        Self {
            normalize: true,
            advanced: true,
            triangulate: true,
            invert: false,
            mapname: "Geodesic".into(),
            locators: Vec::new(),
        }
    }
}

/// Shortest edge-path distance from `sources` to every point it reaches.
pub(crate) fn edge_distances(mesh: &Mesh, sources: &[u32]) -> Vec<Option<f64>> {
    let n = mesh.vertices.len();
    let mut next: Vec<Vec<u32>> = vec![Vec::new(); n];
    for (a, b) in mesh.edges() {
        next[a as usize].push(b);
        next[b as usize].push(a);
    }
    let mut best: Vec<Option<f64>> = vec![None; n];
    // Distances as ordered bits: non-negative floats sort like their bits.
    let mut queue = BinaryHeap::new();
    for &s in sources {
        best[s as usize] = Some(0.);
        queue.push(Reverse((0u64, s)));
    }
    while let Some(Reverse((bits, v))) = queue.pop() {
        let d = f64::from_bits(bits);
        if best[v as usize].is_some_and(|b| b < d) {
            continue;
        }
        for &w in &next[v as usize] {
            let nd = d + mesh.vertices[v as usize].distance(mesh.vertices[w as usize]);
            if best[w as usize].is_none_or(|b| nd < b) {
                best[w as usize] = Some(nd);
                queue.push(Reverse((nd.to_bits(), w)));
            }
        }
    }
    best
}

/// The mesh point nearest each linked locator, in the mesh's own space
/// (MFP-Q7): one start point per locator, repeats dropped.
fn start_points(ctx: &OpContext) -> Result<Vec<u32>> {
    let mut out = Vec::new();
    for source in ctx.sources()? {
        let at = source.to_local.transform_point3(glam::DVec3::ZERO);
        let nearest = ctx
            .input
            .vertices
            .iter()
            .enumerate()
            .min_by(|a, b| {
                a.1.distance_squared(at)
                    .total_cmp(&b.1.distance_squared(at))
            })
            .map(|(i, _)| i as u32);
        out.extend(nearest.filter(|v| !out.contains(v)));
    }
    Ok(out)
}

impl TypedOp for GeodesicWeightOp {
    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        let mut out = ctx.input.clone();
        // MFP-Q7: Triangulate Mesh off writes no map.
        if !self.triangulate {
            return Ok(out);
        }
        let sources = start_points(ctx)?;
        if sources.is_empty() {
            return Ok(out);
        }
        let found = if self.advanced {
            crate::heat_geodesic::heat_distances(&out, &sources)
                .unwrap_or_else(|_| edge_distances(&out, &sources))
        } else {
            edge_distances(&out, &sources)
        };
        let far = found.iter().flatten().fold(0f64, |m, &d| m.max(d));
        let mut weights = BTreeMap::new();
        for (v, d) in found.iter().enumerate() {
            let Some(d) = *d else {
                continue;
            };
            let mut w = if self.normalize && far > 0. {
                d / far
            } else {
                d
            };
            if self.invert {
                w = if self.normalize { 1. - w } else { far - w };
            }
            weights.insert(v as u32, w);
        }
        let name = match self.mapname.trim() {
            "" => "Geodesic".to_owned(),
            n => n.to_owned(),
        };
        out.attributes.point_weights.insert(name, weights);
        Ok(out)
    }
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    crate::meshop_types::with_element(
        vec![Arc::new(Typed::<GeodesicWeightOp>::new(
            "pmodel.geodesic.mOp",
            "Geodesic Weight",
            "Vertex Map",
            // MFP-Q7: no Selection; Start Locators give the start points.
            false,
            vec![
                Field::new("mapname", "Map Name", FieldKind::Text),
                Field::new("locators", "Start Locator", FieldKind::Locators),
                check("normalize", "Normalize"),
                check("invert", "Invert"),
                check("advanced", "Advanced Solver"),
                check("triangulate", "Triangulate Mesh"),
            ],
        ))],
        SelElement::Point,
    )
}
