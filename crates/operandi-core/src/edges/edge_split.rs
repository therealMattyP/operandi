//! Edge Split (ME-C04, `edge.split`): the polygons on either side of the
//! selected edges come apart, each side with its own points; a Gap moves the
//! sides away from each other and Cap Sections closes them.
//!
//! Spec MTS-03 and MTS-04 (tool-recheck-2026-12-22):
//!
//! * A run opens everywhere except where it stops inside the surface. A
//!   selection that separates nothing changes nothing.
//! * Gap: each split point slides half the Gap along the first unselected
//!   edge of its side, going anticlockwise round the point (seen from the
//!   polygons' front), and stops at that edge's far end. A side with no
//!   unselected edge is one polygon's corner: it moves half the Gap along
//!   both selected edges, without a limit. The outside of a corner so moves
//!   along one edge only; that is the measured behaviour, not a slip.
//!   A negative Gap counts as 0.
//! * Cap Sections: one polygon on each side of a closed loop; open runs get
//!   none. The caps use the sides' own moved points (a deliberate
//!   difference: the reference can use a left-over point, D2).
//! * Nothing stays selected, also when nothing changed.
use crate::edges::edge_commands::{OutFace, finish, rebuild};
use crate::topology::edge_key;
use crate::{Mesh, Result};
use glam::DVec3;
use std::collections::{BTreeMap, BTreeSet};

/// Edge Split's settings; the default is a plain split.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EdgeSplitOptions {
    /// Cap Sections: close both sides of a closed loop with a polygon.
    pub caps: bool,
    /// The distance between the two sides.
    pub gap: f64,
}

type EdgeSet = BTreeSet<(u32, u32)>;

/// One side of the cut along one selected edge: its polygon and the corner
/// the edge starts at there.
type SideEdge = (usize, usize);

/// Split `mesh` along `edges`.
pub fn edge_split_geometry(
    mesh: &Mesh,
    edges: &[(u32, u32)],
    options: EdgeSplitOptions,
) -> Result<Mesh> {
    let ordered = crate::edges::edge_commands::checked_edges(mesh, edges, "Split")?;
    split(mesh, &ordered, options)
}

/// `edge_split_geometry` on edges already checked.
pub(crate) fn split(mesh: &Mesh, edges: &[(u32, u32)], options: EdgeSplitOptions) -> Result<Mesh> {
    if !options.gap.is_finite() {
        return Err("Gap must be a number".into());
    }
    let chosen: EdgeSet = edges.iter().map(|&(a, b)| edge_key(a, b)).collect();
    let points: BTreeSet<u32> = chosen.iter().flat_map(|&(a, b)| [a, b]).collect();
    let half_gap = options.gap.max(0.) / 2.;
    let mut vertices = mesh.vertices.clone();
    let mut faces: Vec<Vec<u32>> = mesh.faces.iter().map(|f| f.vertices.clone()).collect();
    let mut copies = Vec::new();
    let point_faces = mesh.point_faces();
    for &v in &points {
        // From the mesh's point lookup: scanning every polygon for every
        // point made a whole-mesh selection quadratic.
        let mut around: Vec<usize> = point_faces
            .of(v)
            .iter()
            .map(|&f| f as usize)
            .filter(|&f| !mesh.is_polyline(f))
            .collect();
        around.dedup();
        let sides = sides_at(mesh, &chosen, v, &around);
        if sides.len() < 2 {
            continue;
        }
        for (k, side) in sides.iter().enumerate() {
            let at = moved(mesh, &chosen, v, side, half_gap);
            // The first side keeps the point, so none is left loose.
            if k == 0 {
                vertices[v as usize] = at;
                continue;
            }
            let new = u32::try_from(vertices.len()).map_err(|_| "Mesh point budget exceeded")?;
            vertices.push(at);
            copies.push((new, v));
            for &f in side {
                for x in &mut faces[f] {
                    if *x == v {
                        *x = new;
                    }
                }
            }
        }
    }
    let caps = if options.caps {
        cap_faces(mesh, &chosen, &faces)
    } else {
        Vec::new()
    };
    let out_faces = faces
        .into_iter()
        .enumerate()
        .map(|(f, vs)| OutFace::copy(mesh, f, vs))
        .chain(caps)
        .collect();
    finish(
        rebuild(mesh, vertices, out_faces, &copies, "Split")?,
        "Split",
    )
}

/// The points before and after `v` in polygon `f`.
fn neighbours(mesh: &Mesh, f: usize, v: u32) -> [u32; 2] {
    let vs = &mesh.faces[f].vertices;
    let i = vs.iter().position(|&x| x == v).unwrap_or(0);
    [vs[(i + vs.len() - 1) % vs.len()], vs[(i + 1) % vs.len()]]
}

/// The polygons `around` point `v` as the sides the cut makes: polygons
/// stay together across unselected edges.
fn sides_at(mesh: &Mesh, chosen: &EdgeSet, v: u32, around: &[usize]) -> Vec<Vec<usize>> {
    fn root(g: &mut [usize], mut i: usize) -> usize {
        while g[i] != i {
            i = g[i];
        }
        i
    }
    let ends: Vec<[u32; 2]> = around.iter().map(|&f| neighbours(mesh, f, v)).collect();
    let mut group: Vec<usize> = (0..around.len()).collect();
    for i in 0..around.len() {
        for j in i + 1..around.len() {
            let shared = ends[i].into_iter().find(|w| ends[j].contains(w));
            if let Some(w) = shared
                && !chosen.contains(&edge_key(v, w))
            {
                let (ri, rj) = (root(&mut group, i), root(&mut group, j));
                group[ri] = rj;
            }
        }
    }
    let mut sides: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (i, &f) in around.iter().enumerate() {
        sides.entry(root(&mut group, i)).or_default().push(f);
    }
    sides.into_values().collect()
}

/// Where point `v` goes on `side` of the cut (MTS-04's Gap rule).
fn moved(mesh: &Mesh, chosen: &EdgeSet, v: u32, side: &[usize], distance: f64) -> DVec3 {
    let at = mesh.vertices[v as usize];
    if distance == 0. {
        return at;
    }
    let ends: Vec<[u32; 2]> = side.iter().map(|&f| neighbours(mesh, f, v)).collect();
    let selected = |w: u32| chosen.contains(&edge_key(v, w));
    // Polygons that only touched the cut's point aren't a side of it.
    if !ends.iter().flatten().any(|&w| selected(w)) {
        return at;
    }
    let along = |w: u32| mesh.vertices[w as usize] - at;
    // Anticlockwise, a polygon's corner runs from the edge to its next point
    // round to the edge from its previous one. The side starts at the
    // polygon no other one of the side comes before.
    let before: BTreeSet<u32> = ends.iter().map(|&[prev, _]| prev).collect();
    let [prev, next] = ends
        .iter()
        .copied()
        .find(|&[_, next]| selected(next) || !before.contains(&next))
        .unwrap_or(ends[0]);
    match [next, prev].into_iter().find(|&w| !selected(w)) {
        Some(w) => at + along(w).clamp_length_max(distance),
        None => at + (along(next).normalize_or_zero() + along(prev).normalize_or_zero()) * distance,
    }
}

/// The caps of every closed loop in the selection: a run whose points each
/// join exactly two selected edges, with a polygon on both sides of every
/// edge. `faces` are the polygons after the split. Each cap runs against
/// the polygons beside it, so the surface stays consistently oriented.
fn cap_faces(mesh: &Mesh, chosen: &EdgeSet, faces: &[Vec<u32>]) -> Vec<OutFace> {
    let mut joined: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for &(a, b) in chosen {
        joined.entry(a).or_default().push(b);
        joined.entry(b).or_default().push(a);
    }
    let point_faces = mesh.point_faces();
    let mut caps = Vec::new();
    let mut seen = BTreeSet::new();
    for &start in joined.keys() {
        if !seen.insert(start) {
            continue;
        }
        // Everything the selection joins to `start`.
        let mut run = vec![start];
        let mut i = 0;
        while i < run.len() {
            for &w in &joined[&run[i]] {
                if seen.insert(w) {
                    run.push(w);
                }
            }
            i += 1;
        }
        if run.iter().any(|v| joined[v].len() != 2) {
            continue;
        }
        let edges: EdgeSet = run
            .iter()
            .flat_map(|&v| joined[&v].iter().map(move |&w| edge_key(v, w)))
            .collect();
        if let Some(side_edges) = both_sides(mesh, &point_faces, &edges) {
            caps.extend(caps_of_loop(mesh, faces, &side_edges));
        }
    }
    caps
}

/// Both sides of every edge, or `None` when an edge has a polygon on one
/// side only.
fn both_sides(
    mesh: &Mesh,
    point_faces: &crate::topology_cache::PointFaces,
    edges: &EdgeSet,
) -> Option<Vec<SideEdge>> {
    let mut out = Vec::new();
    for &(a, b) in edges {
        let from = out.len();
        for &f in point_faces.of(a) {
            let f = f as usize;
            let vs = &mesh.faces[f].vertices;
            let corner = (0..vs.len())
                .find(|&i| edge_key(vs[i], vs[(i + 1) % vs.len()]) == edge_key(a, b))
                .filter(|_| !mesh.is_polyline(f));
            if let Some(i) = corner
                && !out[from..].contains(&(f, i))
            {
                out.push((f, i));
            }
        }
        if out.len() - from != 2 {
            return None;
        }
    }
    Some(out)
}

/// One cap for each side of a loop that closes after the split.
fn caps_of_loop(mesh: &Mesh, faces: &[Vec<u32>], side_edges: &[SideEdge]) -> Vec<OutFace> {
    // Each new point's way along its side: the next point, and the corner
    // of the polygon beside it, which gives the cap its corner data.
    let mut next: BTreeMap<u32, (u32, SideEdge)> = BTreeMap::new();
    for &(f, i) in side_edges {
        let vs = &faces[f];
        next.insert(vs[i], (vs[(i + 1) % vs.len()], (f, i)));
    }
    if next.len() != side_edges.len() {
        // The sides still share a point: nothing came apart there.
        return Vec::new();
    }
    let mut caps = Vec::new();
    while let Some((&start, _)) = next.first_key_value() {
        let (mut vertices, mut donors) = (Vec::new(), Vec::new());
        let mut at = start;
        while let Some((to, corner)) = next.remove(&at) {
            vertices.push(at);
            donors.push(Some(corner));
            at = to;
        }
        if at != start || vertices.len() < 3 {
            continue;
        }
        let Some(Some((template, _))) = donors.first().copied() else {
            continue;
        };
        vertices.reverse();
        donors.reverse();
        let mut cap = OutFace::copy(mesh, template, vertices);
        cap.donors = donors;
        caps.push(cap);
    }
    caps
}

impl crate::Editor {
    /// Split the selected edges as one undoable edit. Nothing stays
    /// selected, also when the edges separate nothing (MTS-04).
    pub(crate) fn split_edges(&mut self, options: EdgeSplitOptions) -> Result<()> {
        let item = self.edge_insert_target("Split")?;
        if self.scene.selection.mode != crate::Mode::Edge {
            return Err("Split works in Edge mode".into());
        }
        // Gap is typed in world metres (uniform scale, as Add Loop's Gap).
        let scale = self
            .scene
            .world_matrix(item)
            .map(crate::scene::uniform_scale)
            .unwrap_or(1.);
        let options = EdgeSplitOptions {
            gap: options.gap / scale,
            ..options
        };
        let mesh = &self.scene.active().ok_or("Select a mesh")?.mesh;
        let out = edge_split_geometry(mesh, &self.scene.selection.edges, options)?;
        if out == **mesh {
            let before = self.scene.clone();
            self.scene.selection.edges = Vec::new().into();
            self.record_selection("Split".into(), before);
            return Ok(());
        }
        self.publish_edge_edit(item, out, "Split", Some(Vec::new()))
    }
}
