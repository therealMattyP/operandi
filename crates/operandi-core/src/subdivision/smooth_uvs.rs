//! SUV-01..06: with Linear UVs off (the default), a smooth surface's UVs
//! are smoothed by the kind's own scheme run on the UV mesh: polygon
//! corners join only where they share both a point and the same UV value,
//! so UV seams cut the mesh open and each UV island smooths on its own.
//! Positions are untouched (they are refined on the whole geometric mesh).
//!
//! Boundaries of the UV mesh (open borders, seams, island outlines) follow
//! the curve rule (SUV-02). A UV corner (a UV boundary point whose number
//! of UV polygons is not 2, SUV-03) keeps its cage UV when the corner is
//! there because of a seam (SUV-04), and on the Catmull-Clark kind when the
//! UV Boundary Rule is Crease (SUV-05).
//!
//! Provisional: the UV mesh carries no edge weights (SUV-Q2), and
//! extraordinary points and n-gons on it use the kind's own rule (SUV-Q1).
use super::patches::Scheme;
use super::{BoundaryRule, Net, PolygonRepresentation, SubdivisionSettings, refine};
use crate::Mesh;
use crate::topology::edge_key;
use glam::{DVec2, DVec3};

/// Append the smoothed UVs of the refined polygons of `source` (one kind's
/// polygons of `mesh`, in the order the surface refines them) to `out`:
/// per refined polygon, per corner. A source polygon with an unmapped
/// corner keeps all its pieces unmapped, as with linear UVs.
pub(super) fn append(
    mesh: &Mesh,
    source: &[usize],
    rows: &[Vec<Option<DVec2>>],
    level: u8,
    patch_kind: bool,
    uv_rule: BoundaryRule,
    out: &mut Vec<Vec<Option<DVec2>>>,
) {
    if level == 0 {
        out.extend(source.iter().map(|&f| rows[f].clone()));
        return;
    }
    let (net, mapped) = uv_net(mesh, source, rows, patch_kind, uv_rule);
    let refined = refine(net, level, BoundaryRule::Smooth, patch_kind);
    let per_corner = super::pieces_per_corner(level, patch_kind);
    let mut pieces = refined.faces.iter();
    for (k, &f) in source.iter().enumerate() {
        for _ in 0..mesh.faces[f].vertices.len() * per_corner {
            let face = pieces.next().expect("one refined polygon per piece");
            out.push(
                face.iter()
                    .map(|&v| {
                        let p = refined.points[v as usize];
                        mapped[k].then_some(DVec2::new(p.x, p.y))
                    })
                    .collect(),
            );
        }
    }
}

/// The smoothed UVs of a mesh drawn as patches (`patches::scheme`), per
/// patch: the 3 × 3 grid `[a * 3 + b]` laid out as `PatchNet::grid`,
/// sampled the same way as the positions (biquadratic Bézier controls for
/// `Scheme::Curved`, the refined points themselves for
/// `Scheme::Polygonal`), so the patches show the stored surface's UVs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PatchUvGrids {
    /// Per mesh polygon, the index in `grids` of its corner 0's patch
    /// (one grid per corner after it), or `NOT_SMOOTHED`: not drawn as a
    /// patch, or not mapped.
    pub first: Vec<u32>,
    pub grids: Vec<[[f32; 2]; 9]>,
}

impl PatchUvGrids {
    pub const NOT_SMOOTHED: u32 = u32::MAX;
    /// Corner `k`'s grid of polygon `f`, if smoothed.
    pub fn at(&self, f: usize, k: usize) -> Option<&[[f32; 2]; 9]> {
        let first = *self.first.get(f)?;
        (first != Self::NOT_SMOOTHED).then(|| &self.grids[first as usize + k])
    }
}

/// `PatchUvGrids` of `rows` (one UV map of `mesh`) for `scheme` with
/// Linear UVs off. The same UV mesh the stored surface smooths
/// (`append`): the scheme's kind's polygons, all at once.
pub fn patch_grids(
    mesh: &Mesh,
    rows: &[Vec<Option<DVec2>>],
    scheme: Scheme,
    settings: &SubdivisionSettings,
) -> PatchUvGrids {
    let (rep, patch_kind) = match scheme {
        Scheme::Curved => (PolygonRepresentation::Subdivs, true),
        Scheme::Polygonal => (PolygonRepresentation::CatmullClark, false),
    };
    let kinds = super::effective_kinds(mesh);
    let source: Vec<usize> = (0..mesh.faces.len()).filter(|&f| kinds[f] == rep).collect();
    let (net, mapped) = uv_net(mesh, &source, rows, patch_kind, settings.uv_boundary_rule);
    let corner_grids = if patch_kind {
        curved_grids(&net)
    } else {
        polygonal_grids(&net)
    };
    let mut out = PatchUvGrids {
        first: vec![PatchUvGrids::NOT_SMOOTHED; mesh.faces.len()],
        grids: Vec::new(),
    };
    let mut corners = corner_grids.into_iter();
    for (k, &f) in source.iter().enumerate() {
        let n = mesh.faces[f].vertices.len();
        if mapped[k] {
            out.first[f] = out.grids.len() as u32;
            out.grids.extend(corners.by_ref().take(n));
        } else {
            corners.by_ref().take(n).for_each(drop);
        }
    }
    out
}

/// Per corner quad of one Subdivision step of the UV net, its Bézier
/// controls (as `patch_surface` takes them).
fn curved_grids(net: &Net) -> Vec<[[f32; 2]; 9]> {
    let step = super::catmull_clark_step(net, BoundaryRule::Smooth, true);
    super::patch_grids(&step)
        .iter()
        .map(|c| std::array::from_fn(|g| flat(c[g / 3][g % 3])))
        .collect()
}

/// Per corner quad of one Catmull-Clark step of the UV net, the nine
/// points of the second step on it (as `patches::polygonal` lays out a
/// patch's controls).
fn polygonal_grids(net: &Net) -> Vec<[[f32; 2]; 9]> {
    let first = super::catmull_clark_step(net, BoundaryRule::Smooth, false);
    let second = super::step_points(&first, BoundaryRule::Smooth, false);
    let n_first = first.points.len();
    let centre_base = n_first + second.edge_uses.len();
    let at = |i: usize| flat(second.points[i]);
    first
        .faces
        .iter()
        .zip(&second.corner_edge)
        .enumerate()
        .map(|(fi, (f, e))| {
            let corner = |k: usize| at(f[k] as usize);
            let side = |k: usize| at(n_first + e[k] as usize);
            [
                corner(0),
                side(3),
                corner(3),
                side(0),
                at(centre_base + fi),
                side(2),
                corner(1),
                side(1),
                corner(2),
            ]
        })
        .collect()
}

fn flat(p: DVec3) -> [f32; 2] {
    [p.x as f32, p.y as f32]
}

/// The UV mesh of `source` as a net whose points are UVs (z = 0), with its
/// pinned corners, and per source polygon whether it is mapped. An
/// unmapped polygon gets points of its own, so it touches nothing.
fn uv_net(
    mesh: &Mesh,
    source: &[usize],
    rows: &[Vec<Option<DVec2>>],
    patch_kind: bool,
    uv_rule: BoundaryRule,
) -> (Net, Vec<bool>) {
    let mut net = Net::default();
    let mut mapped = Vec::with_capacity(source.len());
    // (cage point, exact UV) -> UV point, and each UV point's cage point.
    let mut index: crate::fxhash::FxHashMap<(u32, [u64; 2]), u32> = Default::default();
    let mut cage_point: Vec<Option<u32>> = Vec::new();
    for &f in source {
        let corners = &mesh.faces[f].vertices;
        let uvs: Option<Vec<DVec2>> = rows[f].iter().copied().collect();
        mapped.push(uvs.is_some());
        let face = corners
            .iter()
            .enumerate()
            .map(|(c, &v)| {
                let next = net.points.len() as u32;
                let Some(uvs) = &uvs else {
                    net.points.push(DVec3::ZERO);
                    cage_point.push(None);
                    return next;
                };
                let uv = uvs[c];
                *index
                    .entry((v, [uv.x.to_bits(), uv.y.to_bits()]))
                    .or_insert_with(|| {
                        net.points.push(DVec3::new(uv.x, uv.y, 0.0));
                        cage_point.push(Some(v));
                        next
                    })
            })
            .collect::<Vec<u32>>();
        net.sides.push(vec![None; face.len()]);
        net.faces.push(face);
    }
    net.pinned = pinned_corners(mesh, source, &net, &cage_point, patch_kind, uv_rule);
    (net, mapped)
}

/// SUV-03..05: which UV points keep their cage UV.
fn pinned_corners(
    mesh: &Mesh,
    source: &[usize],
    net: &Net,
    cage_point: &[Option<u32>],
    patch_kind: bool,
    uv_rule: BoundaryRule,
) -> Vec<bool> {
    // Polygons around each UV point and each cage point (within the
    // polygons refined together), and the UV edges' uses.
    let mut uv_faces = vec![0u32; net.points.len()];
    let mut cage_faces = vec![0u32; mesh.vertices.len()];
    let mut edge_uses: crate::fxhash::FxHashMap<(u32, u32), u32> = Default::default();
    for (face, &f) in net.faces.iter().zip(source) {
        for &v in &mesh.faces[f].vertices {
            cage_faces[v as usize] += 1;
        }
        for (i, &p) in face.iter().enumerate() {
            uv_faces[p as usize] += 1;
            *edge_uses
                .entry(edge_key(p, face[(i + 1) % face.len()]))
                .or_default() += 1;
        }
    }
    let mut on_boundary = vec![false; net.points.len()];
    for (&(a, b), &uses) in &edge_uses {
        if uses != 2 {
            on_boundary[a as usize] = true;
            on_boundary[b as usize] = true;
        }
    }
    let border_corners_pin = !patch_kind && uv_rule == BoundaryRule::Crease;
    (0..net.points.len())
        .map(|p| {
            let Some(v) = cage_point[p] else {
                return false;
            };
            let corner = on_boundary[p] && uv_faces[p] != 2;
            let seam = uv_faces[p] != cage_faces[v as usize];
            corner && (seam || border_corners_pin)
        })
        .collect()
}

#[cfg(test)]
mod tests;
