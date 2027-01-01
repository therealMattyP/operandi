//! The finished mesh: the old polygons that stay, what is left of the cut
//! ones, and the strip, each with the materials, UVs, weights, colours,
//! morphs, creases and edge sets of the place it covers.
use super::NAME;
use super::OffsetCut;
use super::cut::{Corner, Cut, Piece};
use super::seam::Seam;
use super::surface::Surface;
use crate::boolean::{blend_triangles, corner_blend_in};
use crate::geometry::mesh_carry::rebuilt::NO_NEW_POINTS;
use crate::geometry::mesh_carry::{OutFace, rebuilt_blending};
use crate::slicing::boolean_maps::Cuts;
use crate::topology::edge_key;
use crate::{Mesh, MeshCrease, Result};
use std::collections::{BTreeSet, HashMap, HashSet};

/// The parts each changed old edge is now in; one with none is gone.
type Parts = HashMap<(u32, u32), BTreeSet<(u32, u32)>>;

pub(super) fn build(s: &Surface<'_>, seam: &Seam, cut: Cut, narrowest: f64) -> Result<OffsetCut> {
    let old = s.mesh;
    closed_up(s, &cut)?;
    let base = old.vertices.len();
    let ids = numbering(base, &cut);
    let point = |id: u32| match (id as usize).checked_sub(base) {
        Some(new) => ids[new].unwrap_or(id),
        None => id,
    };
    let mut vertices = old.vertices.clone();
    vertices.extend((cut.points.iter().zip(&ids)).filter_map(|(&p, id)| id.map(|_| p)));
    let mut faces = Vec::with_capacity(old.faces.len() + cut.strip.len());
    let mut triangles = Triangles::new();
    let mut out_face = |piece: &Piece| carried(s, piece, &point, &mut triangles);
    for f in 0..old.faces.len() {
        if let Some(pieces) = cut.kept.get(&f) {
            faces.extend(pieces.iter().map(&mut out_face));
        } else if !cut.gone.contains(&f) {
            faces.push(OutFace::copy(old, f, old.faces[f].vertices.clone()));
        }
    }
    let first_strip = faces.len() as u32;
    faces.extend(cut.strip.iter().map(out_face));
    let last_strip = faces.len() as u32;
    let maps = Cuts::of(&faces, old, &HashSet::new());
    let mut mesh = rebuilt_blending(old, vertices, faces, NO_NEW_POINTS, NAME)?;
    maps.fill(&mut mesh, old);

    let new_seam = new_seam(s, seam, &cut, &point);
    let mut parts = parts(s, &cut, &point);
    for &(new, was) in &new_seam {
        parts.entry(was).or_default().insert(new);
    }
    carry_edges(old, &mut mesh, &parts);
    let orphans = orphans(old, &cut);
    let cleaned = crate::mesh_cleanup::remove_unreferenced(&mesh, Some(&orphans))?;
    let mut now = vec![0u32; mesh.vertices.len()];
    for (new, &was) in cleaned.survivors.iter().enumerate() {
        now[was] = new as u32;
    }
    let mut edges: Vec<(u32, u32)> = (new_seam.iter())
        .map(|&((a, b), _)| edge_key(now[a as usize], now[b as usize]))
        .collect();
    edges.sort_unstable();
    Ok(OffsetCut {
        mesh: cleaned.mesh,
        seam: edges,
        strip: (first_strip..last_strip).collect(),
        narrowest,
    })
}

/// The final number of each new point the polygons use, in order.
fn numbering(base: usize, cut: &Cut) -> Vec<Option<u32>> {
    let mut used = vec![false; cut.points.len()];
    for piece in cut.kept.values().flatten().chain(&cut.strip) {
        for c in &piece.corners {
            if let Some(new) = (c.id as usize).checked_sub(base) {
                used[new] = true;
            }
        }
    }
    let mut next = base as u32;
    let number = |used: bool| {
        used.then(|| {
            next += 1;
            next - 1
        })
    };
    used.into_iter().map(number).collect()
}

/// The triangles of each old polygon new corners lie in.
type Triangles = HashMap<usize, Vec<[usize; 3]>>;

fn carried(
    s: &Surface<'_>,
    piece: &Piece,
    point: &impl Fn(u32) -> u32,
    triangles: &mut Triangles,
) -> OutFace {
    let mut out = OutFace {
        template: piece.face,
        vertices: Vec::with_capacity(piece.corners.len()),
        donors: Vec::new(),
        blends: Vec::new(),
    };
    for c in &piece.corners {
        out.vertices.push(point(c.id));
        let own = &s.mesh.faces[c.from.face].vertices;
        let donor = own.iter().position(|&v| v == c.id);
        out.donors.push(donor.map(|k| (c.from.face, k)));
        out.blends.push(match donor {
            Some(_) => None,
            None => {
                let face = c.from.face;
                let inside =
                    (triangles.entry(face)).or_insert_with(|| blend_triangles(s.mesh, face));
                Some(corner_blend_in(s.mesh, face, inside, c.from.pos))
            }
        });
    }
    out
}

fn sides(corners: &[Corner]) -> impl Iterator<Item = (u32, u32, Option<(u32, u32)>)> {
    let n = corners.len();
    (0..n).map(move |i| (corners[i].id, corners[(i + 1) % n].id, corners[i].along))
}

/// Every side of the new polygons meets another one, an old polygon that
/// stays, or the mesh's own border; a cut never leaves a hole.
fn closed_up(s: &Surface<'_>, cut: &Cut) -> Result<()> {
    let all = || cut.kept.values().flatten().chain(&cut.strip);
    let mut have: HashSet<(u32, u32)> = HashSet::new();
    for (a, b, _) in all().flat_map(|p| sides(&p.corners)) {
        if !have.insert((a, b)) {
            return Err("The strip's polygons don't fit together".into());
        }
    }
    let stays = |f: usize| !cut.gone.contains(&f) && !cut.kept.contains_key(&f);
    let faces = s.mesh.edge_faces();
    for (a, b, along) in all().flat_map(|p| sides(&p.corners)) {
        if have.contains(&(b, a)) {
            continue;
        }
        let beside = along.and_then(|key| Some((key, faces.get(&key)?)));
        let fits = beside.is_some_and(|(key, beside)| {
            beside.len() == 1 || (key == edge_key(a, b) && beside.iter().any(|&f| stays(f)))
        });
        if !fits {
            return Err("The strip's polygons don't fit together".into());
        }
    }
    // And no polygon that stays lost its neighbour.
    let changed = cut.kept.keys().chain(&cut.gone);
    for (f, i) in changed.flat_map(|&f| (0..s.len(f)).map(move |i| (f, i))) {
        if let Some((g, _)) = s.mate((f, i))
            && stays(g)
            && !have.contains(&s.ends((f, i)))
        {
            return Err("The strip's polygons don't fit together".into());
        }
    }
    Ok(())
}

/// The new seam edges, each with the old edge it lies on.
#[allow(clippy::type_complexity)]
fn new_seam(
    s: &Surface<'_>,
    seam: &Seam,
    cut: &Cut,
    point: &impl Fn(u32) -> u32,
) -> Vec<((u32, u32), (u32, u32))> {
    // The new points start with the seam's own, in order.
    let mut next = s.mesh.vertices.len() as u32;
    let ids: Vec<u32> = (seam.points.iter())
        .map(|p| {
            p.old.unwrap_or_else(|| {
                next += 1;
                next - 1
            })
        })
        .collect();
    debug_assert!(next as usize <= s.mesh.vertices.len() + cut.points.len());
    (seam.edges.iter())
        .map(|&((a, b), was)| (edge_key(point(ids[a]), point(ids[b])), was))
        .collect()
}

fn parts(s: &Surface<'_>, cut: &Cut, point: &impl Fn(u32) -> u32) -> Parts {
    let mut parts = Parts::new();
    for &f in cut.kept.keys().chain(&cut.gone) {
        for i in 0..s.len(f) {
            // One the strip doesn't touch on its other side stays whole.
            parts.entry(s.key((f, i))).or_default();
        }
    }
    for piece in cut.kept.values().flatten().chain(&cut.strip) {
        for (a, b, along) in sides(&piece.corners) {
            if let Some(key) = along {
                let part = edge_key(point(a), point(b));
                parts.entry(key).or_default().insert(part);
            }
        }
    }
    parts
}

/// Creases and edge sets follow an edge into its parts (AGENTS.md: nobody
/// loses work).
fn carry_edges(old: &Mesh, mesh: &mut Mesh, parts: &Parts) {
    let from = &old.attributes;
    if !from.creases.is_empty() {
        let mut creases: Vec<MeshCrease> = Vec::with_capacity(from.creases.len());
        for c in &from.creases {
            match parts.get(&edge_key(c.a, c.b)) {
                None => creases.push(c.clone()),
                Some(parts) => creases.extend(parts.iter().map(|&(a, b)| MeshCrease {
                    a,
                    b,
                    weight: c.weight,
                })),
            }
        }
        mesh.attributes.creases = creases;
    }
    for (name, set) in &from.edge_sets {
        if !set
            .iter()
            .any(|&(a, b)| parts.contains_key(&edge_key(a, b)))
        {
            continue;
        }
        let mut now = BTreeSet::new();
        for &(a, b) in set {
            match parts.get(&edge_key(a, b)) {
                None => drop(now.insert((a, b))),
                Some(parts) => now.extend(parts),
            }
        }
        mesh.attributes.edge_sets.insert(name.clone(), now);
    }
}

/// The old points only polygons under the strip used.
fn orphans(old: &Mesh, cut: &Cut) -> BTreeSet<u32> {
    (cut.kept.keys().chain(&cut.gone))
        .flat_map(|&f| old.faces[f].vertices.iter().copied())
        .collect()
}
