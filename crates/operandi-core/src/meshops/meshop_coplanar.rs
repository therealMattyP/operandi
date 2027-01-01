//! Select Coplanar Polygons' Connect and Range (LMO-105, LMO-106).
//!
//! A polygon is taken when it faces within Angle of a polygon the row starts
//! from, and touches a polygon already taken or lies within Range of the
//! start polygon's plane. Two rare points aren't measured and are Operandi's
//! own choice: one start polygon has to fit both, and one shared point counts
//! as touching in every mode.
use crate::meshop_selection::SelKind;
use crate::{Mesh, Scene};
use glam::DVec3;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Which polygons Select Coplanar Polygons reaches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CoplanarConnect {
    /// Those reached across edges from polygon to polygon. The first form of
    /// this row, which scenes without the setting mean.
    #[default]
    Edges,
    /// Anywhere in the mesh.
    None,
    /// In the pieces the start polygons are in.
    Polygon,
    /// Joined to a start polygon through taken ones.
    Select,
}
impl CoplanarConnect {
    pub const ALL: [(Self, &'static str); 4] = [
        (Self::Edges, "Edges"),
        (Self::None, "None"),
        (Self::Polygon, "Polygon"),
        (Self::Select, "Select"),
    ];
    pub(crate) fn is_edges(&self) -> bool {
        *self == Self::Edges
    }
    /// Whether Range counts.
    pub fn uses_range(self) -> bool {
        matches!(self, Self::None | Self::Polygon)
    }
}

/// Range's starting value, in meters.
pub const RANGE: f64 = 1.;
pub(crate) fn range() -> f64 {
    RANGE
}
pub(crate) fn is_range(range: &f64) -> bool {
    *range == RANGE
}

/// Whether a scene has a row with one of the newer settings.
pub(crate) fn has_connect(scene: &Scene) -> bool {
    let mut kinds = scene.selection_items.items.iter().map(|item| &item.kind);
    kinds.any(
        |kind| matches!(kind, SelKind::Coplanar { connect, range, .. } if !connect.is_edges() || !is_range(range)),
    )
}

/// The planes of the start polygons, found by the way they face.
struct Planes {
    cells: HashMap<[i32; 3], Vec<(DVec3, f64)>>,
    cell: f64,
    limit: f64,
}

impl Planes {
    /// `limit` in radians.
    fn new(planes: impl Iterator<Item = (DVec3, f64)>, limit: f64) -> Self {
        /// Smaller cells would only cost memory.
        const LEAST_CELL: f64 = 1. / 64.;
        // Two directions `limit` apart are at most this far from each other.
        let cell = (2. * (limit.min(std::f64::consts::PI) / 2.).sin() + 1e-9).max(LEAST_CELL);
        let mut out = Self {
            cells: HashMap::new(),
            cell,
            limit,
        };
        let mut seen = std::collections::HashSet::new();
        for (normal, at) in planes {
            // A flat region is one plane, however many polygons it has.
            let key = [normal.x, normal.y, normal.z, at].map(|v| (v * 1e9).round() as i64);
            if seen.insert(key) {
                let cell = out.key(normal);
                out.cells.entry(cell).or_default().push((normal, at));
            }
        }
        out
    }
    fn key(&self, normal: DVec3) -> [i32; 3] {
        (normal / self.cell).to_array().map(|v| v.floor() as i32)
    }
    /// Whether one of them faces within the limit of `normal` and `fits`.
    fn any(&self, normal: DVec3, fits: impl Fn(DVec3, f64) -> bool) -> bool {
        let [x, y, z] = self.key(normal);
        let near = (-1..=1)
            .flat_map(|i| (-1..=1).flat_map(move |j| (-1..=1).map(move |k| [x + i, y + j, z + k])));
        near.filter_map(|cell| self.cells.get(&cell))
            .flatten()
            .any(|(n, at)| n.angle_between(normal) <= self.limit && fits(*n, *at))
    }
}

/// The polygons taken from `starts` with an angle limit in radians.
pub(crate) fn picks(
    mesh: &Mesh,
    starts: &[bool],
    limit: f64,
    connect: CoplanarConnect,
    range: f64,
) -> Vec<bool> {
    let count = mesh.faces.len();
    let normals: Vec<DVec3> = (0..count).map(|f| mesh.normal(f)).collect();
    let middle = |f: usize| {
        let corners = &mesh.faces[f].vertices;
        let sum: DVec3 = corners.iter().map(|&v| mesh.vertices[v as usize]).sum();
        sum / corners.len().max(1) as f64
    };
    let started = (0..count).filter(|&f| starts[f] && normals[f] != DVec3::ZERO);
    let plane = |f: usize| (normals[f], normals[f].dot(middle(f)));
    let planes = Planes::new(started.map(plane), limit);
    let facing: Vec<bool> = (0..count)
        .map(|f| normals[f] != DVec3::ZERO && planes.any(normals[f], |_, _| true))
        .collect();
    let touching = Touching::new(mesh);
    let mut taken = starts.to_vec();
    if connect.uses_range() {
        let reach = match connect {
            CoplanarConnect::Polygon => touching.grown(starts, |_| true),
            _ => vec![true; count],
        };
        for f in (0..count).filter(|&f| facing[f] && reach[f]) {
            let at = middle(f);
            taken[f] |= planes.any(normals[f], |n, d| (n.dot(at) - d).abs() <= range);
        }
    }
    touching.grown(&taken, |f| facing[f])
}

/// Each point's polygons.
struct Touching<'a> {
    mesh: &'a Mesh,
    faces: Vec<Vec<u32>>,
}

impl<'a> Touching<'a> {
    fn new(mesh: &'a Mesh) -> Self {
        let mut faces = vec![Vec::new(); mesh.vertices.len()];
        for (f, face) in mesh.faces.iter().enumerate() {
            for &v in &face.vertices {
                faces[v as usize].push(f as u32);
            }
        }
        Self { mesh, faces }
    }
    /// `from` and every polygon that `fits` joined to it by shared points.
    fn grown(&self, from: &[bool], fits: impl Fn(usize) -> bool) -> Vec<bool> {
        let mut out = from.to_vec();
        let mut passed = vec![false; self.faces.len()];
        let mut next: Vec<usize> = (0..out.len()).filter(|&f| out[f]).collect();
        while let Some(f) = next.pop() {
            for &v in &self.mesh.faces[f].vertices {
                if std::mem::replace(&mut passed[v as usize], true) {
                    continue;
                }
                for &g in &self.faces[v as usize] {
                    let g = g as usize;
                    if !out[g] && fits(g) {
                        out[g] = true;
                        next.push(g);
                    }
                }
            }
        }
        out
    }
}
