//! The Boolean seam (BOOL-30 and DRILL-22, Intersecting Edges): the edges a
//! Boolean or drill made where two surfaces cross, kept so one click can
//! select them again.
//!
//! The mesh carries only its latest cut's seam. It is stored the way UV
//! seam maps are (uv_seams.rs), in `MeshAttributes::edge_sets` under a key
//! the selection set lists leave out, so every edit that renumbers or
//! removes edges carries it and files need no new version.
use crate::geometry::mesh_attributes::BOOLEAN_SEAM_KEY;
use crate::topology::edge_key;
use crate::{Command, Editor, Mesh, Mode, Result};
use glam::DVec3;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

type Edges = BTreeSet<(u32, u32)>;

const SELECT_STEP: &str = "Select Boolean Seam";

/// The edges of the mesh's latest cut (low point first), `None` when it has
/// none left.
pub fn boolean_seam(mesh: &Mesh) -> Option<&Edges> {
    let edges = mesh.attributes.edge_sets.get(BOOLEAN_SEAM_KEY)?;
    (!edges.is_empty()).then_some(edges)
}

/// Make `edges` the mesh's seam in place of an earlier cut's.
pub(crate) fn set_boolean_seam(mesh: &mut Mesh, edges: Edges) {
    let sets = &mut mesh.attributes.edge_sets;
    if edges.is_empty() {
        sets.remove(BOOLEAN_SEAM_KEY);
    } else {
        sets.insert(BOOLEAN_SEAM_KEY.into(), edges);
    }
}

/// What a Boolean started from, for finding the edges it made.
pub(crate) struct Inputs<'a> {
    /// The target and the drivers in one mesh.
    pub(crate) mesh: &'a Mesh,
    /// Each driver's polygons in it.
    pub(crate) drivers: Vec<&'a [usize]>,
    /// Points this near each other are one place.
    pub(crate) tolerance: f64,
}

/// Where polygons from two different pieces of `inputs` meet in `result`,
/// whose polygons come from the input polygons `sources`. Within one piece
/// every edge was there before the cut, and so was the one where two pieces
/// of the same mesh already touched edge to edge (a letter's parts).
pub(crate) fn crossing_edges(result: &Mesh, sources: &[usize], inputs: &Inputs<'_>) -> Edges {
    let mut piece_of = vec![0usize; inputs.mesh.faces.len()];
    for (k, piece) in crate::item_merge::pieces(inputs.mesh).iter().enumerate() {
        for &f in piece {
            piece_of[f] = k;
        }
    }
    let mut mesh_of = vec![0usize; inputs.mesh.faces.len()];
    for (k, faces) in inputs.drivers.iter().enumerate() {
        for &f in *faces {
            mesh_of[f] = k + 1;
        }
    }
    let mut first: BTreeMap<(u32, u32), usize> = BTreeMap::new();
    let mut crossing = Edges::new();
    for (face, &source) in result.faces.iter().zip(sources) {
        let v = &face.vertices;
        for i in 0..v.len() {
            let edge = edge_key(v[i], v[(i + 1) % v.len()]);
            let other = *first.entry(edge).or_insert(source);
            if piece_of[other] == piece_of[source] {
                continue;
            }
            let ends = [edge.0, edge.1].map(|p| result.vertices[p as usize]);
            let touched = mesh_of[other] == mesh_of[source]
                && inputs.has_edge(other, ends)
                && inputs.has_edge(source, ends);
            if !touched {
                crossing.insert(edge);
            }
        }
    }
    crossing
}

impl Inputs<'_> {
    /// Whether the line between `ends` lies on an edge of polygon `face`.
    fn has_edge(&self, face: usize, ends: [DVec3; 2]) -> bool {
        let v = &self.mesh.faces[face].vertices;
        (0..v.len()).any(|i| {
            let [a, b] = [v[i], v[(i + 1) % v.len()]].map(|p| self.mesh.vertices[p as usize]);
            let along = b - a;
            ends.iter().all(|&p| {
                let t = (p - a).dot(along) / along.length_squared().max(f64::MIN_POSITIVE);
                p.distance(a + along * t.clamp(0., 1.)) <= self.tolerance
            })
        })
    }
}

/// `operandi.select.booleanSeam`: the selected meshes' seams replace, join
/// or leave the edge selection, in Edges mode. One undo step.
pub fn run(e: &mut Editor, _: &str, a: &Map<String, Value>) -> Result<Option<Command>> {
    e.require_idle()?;
    let mode = a.get("mode").and_then(Value::as_str).unwrap_or("set");
    if !matches!(mode, "set" | "add" | "remove") {
        return Err(format!("mode is set, add or remove, not {mode}"));
    }
    let meshes = e.scene.active_meshes();
    if meshes.is_empty() {
        return Err("Select a mesh".into());
    }
    let mut found = Vec::new();
    for &id in &meshes {
        let mesh = &e.scene.item(id).ok_or("Missing mesh")?.mesh;
        found.push((id, boolean_seam(mesh).cloned().unwrap_or_default()));
    }
    if found.iter().all(|(_, seam)| seam.is_empty()) {
        return Err("No Boolean seam here: run a Boolean or a drill on this mesh first".into());
    }
    let before = e.scene.clone();
    let s = &mut e.scene.selection;
    for (id, seam) in found {
        let mut parts = s.take_components(id);
        let mut edges: Vec<(u32, u32)> = parts.edges.to_vec();
        match mode {
            "add" => {
                let have: Edges = edges.iter().map(|&(a, b)| edge_key(a, b)).collect();
                edges.extend(seam.difference(&have));
            }
            "remove" => edges.retain(|&(a, b)| !seam.contains(&edge_key(a, b))),
            _ => edges = seam.into_iter().collect(),
        }
        parts.edges = edges.into();
        s.put_components(id, parts);
    }
    s.mode = Mode::Edge;
    s.tag = None;
    if e.scene != before {
        e.record_selection(SELECT_STEP.into(), before);
    }
    Ok(None)
}
