//! Boolean on Subdivision and Catmull-Clark polygons (BSM-Q01 in
//! docs/questions/boolean-smoothed-cuts.md, BTY-83). A smoothed polygon next to a
//! plain one isn't drawn joined to it, so a cut has to leave both sides of
//! its edges the same kind.
use crate::boolean::Gathered;
use crate::geometry::mesh_carry::OutFace;
use crate::polygons::convex_partition::{convex_partition, is_convex};
use crate::topology::edge_key;
use crate::{Mesh, MeshCrease, PolygonRepresentation};
use glam::{DVec2, DVec3};
use std::collections::{BTreeSet, HashSet};

/// What a Boolean does with polygon kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kinds {
    /// Every polygon keeps its own (the slicing tools that share the engine).
    Keep,
    /// The result is all plain polygons: the `poly.boolean` command on a
    /// plain target.
    Plain,
    /// Every polygon keeps its own (BTY-56, Union All), and smoothed ones with
    /// a notch are split so they don't fold over.
    Own,
    /// The Mesh Stack step, and the command on a smoothed target: with a smoothed polygon in the result, the plain
    /// ones become smoothed too, every edge fully creased. A creased polygon
    /// keeps its flat shape, and its edges follow the smoothed neighbour's.
    Join,
}

/// A crease no subdivision level rounds.
const FULL_CREASE: f64 = 1.;
/// Slack in telling flat, straight corners from notches, for a polygon 1 m
/// across.
const FLAT: f64 = 1e-9;

fn is_smoothed(kind: PolygonRepresentation) -> bool {
    use PolygonRepresentation as P;
    matches!(kind, P::Subdivs | P::CatmullClark)
}

fn kind_of(mesh: &Mesh, f: usize) -> PolygonRepresentation {
    let kinds = &mesh.attributes.representations;
    kinds.get(f).copied().unwrap_or_default()
}

/// What the `poly.boolean` command does: a smoothed target stays smoothed
/// (BTY-83), a plain one plain, whatever the driver is.
pub(crate) fn command_kinds(g: &Gathered) -> Kinds {
    let aside: HashSet<usize> = g.aside.iter().copied().collect();
    let smoothed = |f: usize| !aside.contains(&f) && is_smoothed(kind_of(&g.combined, f));
    if g.target.faces.iter().any(|&f| smoothed(f)) {
        Kinds::Join
    } else {
        Kinds::Plain
    }
}

/// Splits the polygons of `faces` that aren't convex and end up smoothed: a
/// smoothed polygon is refined round its middle, which can lie outside a polygon with a notch, so the surface would fold over it or
/// cover the hole that was cut.
pub(crate) fn split_notched(
    faces: Vec<OutFace>,
    g: &Gathered,
    vertices: &[DVec3],
    kinds: Kinds,
) -> Vec<OutFace> {
    let smoothed = |f: &OutFace| is_smoothed(kind_of(&g.combined, f.template));
    if !matches!(kinds, Kinds::Join | Kinds::Own) || !faces.iter().any(smoothed) {
        return faces;
    }
    // A new edge between two pieces mustn't be one the mesh has already.
    let mut edges: HashSet<(u32, u32)> = (faces.iter())
        .flat_map(|f| polygon_edges(&f.vertices))
        .collect();
    let mut out = Vec::with_capacity(faces.len());
    for face in faces {
        if kinds == Kinds::Own && !smoothed(&face) {
            out.push(face);
            continue;
        }
        let ids = &face.vertices;
        let taken = |a: usize, b: usize| edges.contains(&edge_key(ids[a], ids[b]));
        let Some(pieces) = convex_pieces(ids, vertices, &taken) else {
            out.push(face);
            continue;
        };
        for piece in pieces {
            let part = OutFace {
                template: face.template,
                vertices: piece.iter().map(|&c| face.vertices[c]).collect(),
                donors: piece.iter().map(|&c| face.donors[c]).collect(),
                blends: (piece.iter())
                    .filter_map(|&c| face.blends.get(c).cloned())
                    .collect(),
            };
            edges.extend(polygon_edges(&part.vertices));
            out.push(part);
        }
    }
    out
}

fn polygon_edges(v: &[u32]) -> impl Iterator<Item = (u32, u32)> {
    (0..v.len()).map(|i| edge_key(v[i], v[(i + 1) % v.len()]))
}

/// The flat polygon `ids` as convex pieces (corner numbers). `None` when it
/// is convex already or can't be split.
fn convex_pieces(
    ids: &[u32],
    vertices: &[DVec3],
    taken: &dyn Fn(usize, usize) -> bool,
) -> Option<Vec<Vec<usize>>> {
    let at: Vec<DVec3> = ids.iter().map(|&v| vertices[v as usize]).collect();
    let around: DVec3 = (1..at.len() - 1)
        .map(|i| (at[i] - at[0]).cross(at[i + 1] - at[0]))
        .sum();
    let normal = around.try_normalize()?;
    let (u, v) = normal.any_orthonormal_pair();
    let q: Vec<DVec2> = (at.iter())
        .map(|&p| DVec2::new((p - at[0]).dot(u), (p - at[0]).dot(v)))
        .collect();
    let size = q.iter().fold(0f64, |m, p| m.max(p.length()));
    let (near, small) = (FLAT * size, FLAT * size * size);
    let all: Vec<usize> = (0..q.len()).collect();
    if is_convex(&q, &all, small) {
        return None;
    }
    let triangles = crate::polygon_triple::triangulate_polygon(&at, taken).ok()?;
    let pieces = convex_partition(&q, &triangles, near, small, taken);
    (pieces.len() > 1).then_some(pieces)
}

/// Gives `mesh`, built from `sources` (polygons of `g.combined`), its
/// polygon kinds. Polygons that took no part in the cut keep theirs.
pub(crate) fn set_kinds(mesh: &mut Mesh, sources: &[usize], g: &Gathered, kinds: Kinds) {
    let aside: HashSet<usize> = g.aside.iter().copied().collect();
    let cut = |f: &usize| !aside.contains(f);
    let mut kinds_cut = (sources.iter().filter(|f| cut(f))).map(|&f| kind_of(&g.combined, f));
    let Some(smoothed) = kinds_cut.find(|&k| is_smoothed(k)) else {
        return;
    };
    if matches!(kinds, Kinds::Keep | Kinds::Own) || sources.len() != mesh.faces.len() {
        return;
    }
    let count = mesh.faces.len();
    let list = &mut mesh.attributes.representations;
    list.resize(count, PolygonRepresentation::Face);
    if kinds == Kinds::Plain {
        for (kind, _) in (list.iter_mut().zip(sources)).filter(|(k, f)| is_smoothed(**k) && cut(f))
        {
            *kind = PolygonRepresentation::Face;
        }
        return;
    }
    let mut sharp = BTreeSet::new();
    for ((face, kind), from) in mesh.faces.iter().zip(list).zip(sources) {
        if *kind != PolygonRepresentation::Face || !cut(from) {
            continue;
        }
        *kind = smoothed;
        sharp.extend(polygon_edges(&face.vertices));
    }
    let creases = &mut mesh.attributes.creases;
    creases.retain(|c| !sharp.contains(&edge_key(c.a, c.b)));
    creases.extend(sharp.into_iter().map(|(a, b)| MeshCrease {
        a,
        b,
        weight: FULL_CREASE,
    }));
}
