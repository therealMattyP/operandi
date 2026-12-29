//! The Hard Edge map (KC-60..69): edges marked hard, where smooth shading
//! breaks with no vertex normal map needed. An edge is hard because it is
//! listed; soft takes it off the list.
//!
//! This is not the `HardEdges` selection set the Vertex Normal Tools use
//! (vertex_normals.rs): each ignores the other (KC-60).
//!
//! The map is stored the way UV seam maps are (uv_seams.rs), in
//! `MeshAttributes::edge_sets` under a key the selection set lists leave
//! out, so every edit that renumbers or removes edges carries it.
use crate::shading::SmoothingSettings;
use crate::topology::edge_key;
use crate::{Command, Editor, Mesh, Mode, Result, Scene, Selection};
use serde_json::{Map, Value};
use std::collections::BTreeSet;

type Edges = BTreeSet<(u32, u32)>;

/// The edge-set key of the map.
pub const HARD_EDGE_KEY: &str = "#hardedge";
/// The map's name in files and messages (KC-60, KC-68).
pub const HARD_EDGE_MAP: &str = "Hard Edge";
const SET_STEP: &str = "Set Hard Edges";
const SELECT_STEP: &str = "Select Hard Edges";

/// The mesh's hard edges (low point first), `None` when it has none.
pub fn hard_edges(mesh: &Mesh) -> Option<&Edges> {
    let edges = mesh.attributes.edge_sets.get(HARD_EDGE_KEY)?;
    (!edges.is_empty()).then_some(edges)
}

/// Make `edges` the mesh's hard edges; none removes the map.
pub fn set_hard_edges(mesh: &mut Mesh, edges: Edges) {
    let sets = &mut mesh.attributes.edge_sets;
    if edges.is_empty() {
        sets.remove(HARD_EDGE_KEY);
    } else {
        sets.insert(HARD_EDGE_KEY.into(), edges);
    }
}

/// Whether a scene file needs the version that knows hard edges
/// (`scene-features/hard_edges.feature`).
pub(crate) fn has_hard_edges(scene: &Scene) -> bool {
    !scene.smoothing.crease_by_hard_edges
        || scene.items.iter().any(|i| {
            let sets = &i.mesh.read_attributes().edge_sets;
            sets.contains_key(HARD_EDGE_KEY)
        })
}

// ---------------------------------------------------------- shading

/// The hard edges as shading asks for them: does one split the polygons
/// round a point?
pub struct HardShading<'a> {
    edges: &'a Edges,
    /// Per point, whether a hard edge touches it; `None` looks each edge up
    /// instead (a drag asks about a few corners only).
    touched: Option<Vec<bool>>,
}

impl<'a> HardShading<'a> {
    /// For a few corners. `None` when shading ignores hard edges: there are
    /// none, or Crease by Hard Edges is off (KC-64a).
    pub fn near(mesh: &'a Mesh, settings: &SmoothingSettings) -> Option<Self> {
        let edges = hard_edges(mesh).filter(|_| settings.crease_by_hard_edges)?;
        Some(Self {
            edges,
            touched: None,
        })
    }

    /// For every corner of the mesh.
    pub fn whole(mesh: &'a Mesh, settings: &SmoothingSettings) -> Option<Self> {
        let mut hard = Self::near(mesh, settings)?;
        let mut touched = vec![false; mesh.vertices.len()];
        for &(a, b) in hard.edges {
            for point in [a, b] {
                if let Some(t) = touched.get_mut(point as usize) {
                    *t = true;
                }
            }
        }
        hard.touched = Some(touched);
        Some(hard)
    }

    /// The polygons of `around` that hard edges cut off from `face` at
    /// `point` (KC-63). With no hard inside edge at the point (one two
    /// polygons share), nothing is cut off. With one, only the polygons you
    /// can walk to round the point without crossing a hard edge stay, so
    /// polygons that only touch at the point part too.
    pub(crate) fn cut_off(&self, mesh: &Mesh, face: usize, point: u32, around: &[u32]) -> Vec<u32> {
        let touched = |t: &Vec<bool>| t.get(point as usize).copied().unwrap_or(false);
        if !self.touched.as_ref().is_none_or(touched) {
            return Vec::new();
        }
        let sides: Vec<Option<[u32; 2]>> = around
            .iter()
            .map(|&f| sides_at(mesh, f as usize, point))
            .collect();
        let hard = |other: u32| self.edges.contains(&edge_key(point, other));
        let uses = |other: u32| {
            (sides.iter().flatten())
                .filter(|s| s.contains(&other))
                .count()
        };
        let hard_inside = |&&other: &&u32| hard(other) && uses(other) > 1;
        if (sides.iter().flatten().flatten())
            .find(hard_inside)
            .is_none()
        {
            return Vec::new();
        }
        let Some(start) = around.iter().position(|&f| f as usize == face) else {
            return Vec::new();
        };
        let kept = walk(&sides, start, |other| !hard(other));
        (around.iter().zip(kept))
            .filter(|(_, kept)| !kept)
            .map(|(&f, _)| f)
            .collect()
    }
}

/// The two points beside `point` on polygon `f`; `None` for a line.
fn sides_at(mesh: &Mesh, f: usize, point: u32) -> Option<[u32; 2]> {
    if mesh.is_polyline(f) {
        return None;
    }
    let v = &mesh.faces[f].vertices;
    let k = v.iter().position(|&x| x == point)?;
    Some([v[(k + v.len() - 1) % v.len()], v[(k + 1) % v.len()]])
}

/// Which polygons you reach from `start` stepping over the edges `open`
/// allows.
fn walk(sides: &[Option<[u32; 2]>], start: usize, open: impl Fn(u32) -> bool) -> Vec<bool> {
    let mut reached = vec![false; sides.len()];
    reached[start] = true;
    let mut next = vec![start];
    while let Some(i) = next.pop() {
        for other in sides[i].into_iter().flatten().filter(|&o| open(o)) {
            for (j, s) in sides.iter().enumerate() {
                if !reached[j] && s.is_some_and(|s| s.contains(&other)) {
                    reached[j] = true;
                    next.push(j);
                }
            }
        }
    }
    reached
}

// ---------------------------------------------------------- commands

/// What `hardedge.set` does to one mesh: the edges it lists and the edges
/// it takes off the list.
#[derive(Default)]
struct Change {
    harden: Edges,
    soften: Edges,
}

/// Mode auto (KC-61a) on mesh `id`. `any` tells whether anything is
/// selected on any of the meshes: with nothing selected every edge (in
/// Polygons mode, every polygon) counts, else each mesh uses its own
/// selection (KC-61b).
fn auto_change(mesh: &Mesh, s: &Selection, id: u64, any: bool, hard: bool) -> Change {
    let mut edges: Edges = match s.mode {
        Mode::Polygon if any => return outline_change(mesh, s.faces_of(id), hard),
        Mode::Polygon => {
            let all: Vec<u32> = (0..mesh.faces.len() as u32).collect();
            return outline_change(mesh, &all, hard);
        }
        Mode::Edge if any => (s.edges_of(id).iter())
            .map(|&(a, b)| edge_key(a, b))
            .collect(),
        _ => mesh.edges().iter().copied().collect(),
    };
    if s.mode == Mode::Vertex && any {
        let on: BTreeSet<u32> = s.vertices_of(id).iter().copied().collect();
        edges.retain(|(a, b)| on.contains(a) || on.contains(b));
    }
    let mut change = Change::default();
    if hard {
        change.harden = edges;
    } else {
        change.soften = edges;
    }
    change
}

/// Polygons mode (KC-61a): the outline of `faces` goes hard (or soft) and
/// the edges inside always go soft. The mesh's own border never changes.
fn outline_change(mesh: &Mesh, faces: &[u32], hard: bool) -> Change {
    let on: BTreeSet<usize> = faces.iter().map(|&f| f as usize).collect();
    let mut change = Change::default();
    for (&edge, users) in mesh.edge_faces().iter() {
        let inside = users.iter().filter(|f| on.contains(f)).count();
        if inside == 0 || users.len() < 2 {
            continue;
        }
        if hard && inside < users.len() {
            change.harden.insert(edge);
        } else {
            change.soften.insert(edge);
        }
    }
    change
}

fn word<'a>(a: &'a Map<String, Value>, name: &str, default: &'a str) -> &'a str {
    a.get(name)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or(default)
}

/// `type`: hard or soft.
fn is_hard(a: &Map<String, Value>) -> Result<bool> {
    match word(a, "type", "hard") {
        "hard" => Ok(true),
        "soft" => Ok(false),
        other => Err(format!("type is hard or soft, not {other}")),
    }
}

/// `hardedge.set` and `hardedge.select`, each one undo step.
pub fn run(e: &mut Editor, name: &str, a: &Map<String, Value>) -> Result<Option<Command>> {
    e.require_idle()?;
    let meshes = e.scene.active_meshes();
    if meshes.is_empty() {
        return Err("Select a mesh".into());
    }
    match name {
        "hardedge.set" => set(e, &meshes, a)?,
        "hardedge.select" => select(e, &meshes, a)?,
        _ => return Err(format!("Unknown hard edge command {name}")),
    }
    Ok(None)
}

fn set(e: &mut Editor, meshes: &[u64], a: &Map<String, Value>) -> Result<()> {
    let hard = is_hard(a)?;
    let mode = word(a, "mode", "default");
    if !matches!(mode, "default" | "auto") {
        return Err(format!("Mode {mode} isn't available yet: use auto")); // HE-Q01
    }
    let any = e.scene.selection.component_count() > 0;
    let mut edited = Vec::new();
    for &id in meshes {
        let mesh = &e.scene.item(id).ok_or("Missing mesh")?.mesh;
        let change = auto_change(mesh, &e.scene.selection, id, any, hard);
        let old = hard_edges(mesh).cloned().unwrap_or_default();
        let mut new = old.clone();
        new.extend(change.harden);
        new.retain(|edge| !change.soften.contains(edge));
        if new != old {
            edited.push((id, new));
        }
    }
    if edited.is_empty() {
        return Ok(());
    }
    let before = e.scene.clone();
    for (id, edges) in edited {
        let item = e.scene.item_mut(id).ok_or("Missing mesh")?;
        set_hard_edges(&mut item.mesh, edges);
    }
    e.record(SET_STEP.into(), before);
    Ok(())
}

/// KC-62: the hard (or soft: every edge not listed) edges replace, join or
/// leave the edge selection, in Edges mode.
fn select(e: &mut Editor, meshes: &[u64], a: &Map<String, Value>) -> Result<()> {
    let hard = is_hard(a)?;
    let mode = word(a, "mode", "set");
    if !matches!(mode, "set" | "add" | "remove") {
        return Err(format!("mode is set, add or remove, not {mode}"));
    }
    let before = e.scene.clone();
    for &id in meshes {
        let mesh = &e.scene.item(id).ok_or("Missing mesh")?.mesh;
        let listed = hard_edges(mesh).cloned().unwrap_or_default();
        let found: Edges = if hard {
            listed
        } else {
            let edges = mesh.edges();
            (edges.iter().copied())
                .filter(|edge| !listed.contains(edge))
                .collect()
        };
        let s = &mut e.scene.selection;
        let mut parts = s.take_components(id);
        let mut edges: Vec<(u32, u32)> = parts.edges.to_vec();
        match mode {
            "add" => {
                let have: Edges = edges.iter().map(|&(a, b)| edge_key(a, b)).collect();
                edges.extend(found.difference(&have));
            }
            "remove" => edges.retain(|&(a, b)| !found.contains(&edge_key(a, b))),
            _ => edges = found.into_iter().collect(),
        }
        parts.edges = edges.into();
        s.put_components(id, parts);
    }
    e.scene.selection.mode = Mode::Edge;
    e.scene.selection.tag = None;
    if e.scene != before {
        e.record_selection(SELECT_STEP.into(), before);
    }
    Ok(())
}
