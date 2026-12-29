//! Polygon Bevel's Thicken option: which picked polygons get a back copy,
//! and which points that copy needs of its own (PBT-02..06).
use crate::Mesh;
use std::collections::{BTreeMap, HashMap};

/// The picked polygons, split into patches joined by shared edges, and
/// what a back copy of each patch may use. The same with Group Polygons on
/// and off (PBT-04).
#[derive(Default)]
pub(crate) struct BackCopies {
    /// Per source polygon: its patch, named by one of its polygons. `None`
    /// for an unpicked polygon and for a patch without a back copy.
    patch: Vec<Option<usize>>,
    /// By source point and patch: the copy's own point. The patch's border
    /// points aren't here: the copy shares those with the walls (PBT-06).
    twins: BTreeMap<(u32, usize), u32>,
}

/// Who uses an edge: how many picked polygons, one of them, and whether an
/// unpicked polygon does too.
#[derive(Default)]
struct EdgeUse {
    picked: u32,
    face: usize,
    unpicked: bool,
}

/// The patch `face` is in, shortening the way there for the next look-up.
fn find(parent: &mut [usize], mut face: usize) -> usize {
    while parent[face] != face {
        parent[face] = parent[parent[face]];
        face = parent[face];
    }
    face
}

impl BackCopies {
    /// `built`: the picked polygons that are really bevelled.
    pub(crate) fn new(source: &Mesh, is_selected: &[bool], built: &[usize]) -> Self {
        let mut parent: Vec<usize> = (0..source.faces.len()).collect();
        let mut edges: HashMap<(u32, u32), EdgeUse> = HashMap::new();
        for (f, face) in source.faces.iter().enumerate() {
            // A curve is no polygon: it stops nothing.
            if source.is_polyline(f) {
                continue;
            }
            let points = &face.vertices;
            for (c, &a) in points.iter().enumerate() {
                let b = points[(c + 1) % points.len()];
                let edge = edges.entry((a.min(b), a.max(b))).or_default();
                if !is_selected[f] {
                    edge.unpicked = true;
                    continue;
                }
                if edge.picked == 0 {
                    edge.face = f;
                } else {
                    let (from, to) = (find(&mut parent, f), find(&mut parent, edge.face));
                    parent[from] = to;
                }
                edge.picked += 1;
            }
        }
        // PBT-03: one edge shared with an unpicked polygon stops the whole
        // patch. PBT-05: an open edge or a touch at a point doesn't.
        let mut stopped = vec![false; source.faces.len()];
        let mut twins = BTreeMap::new();
        let mut patch = vec![None; source.faces.len()];
        for edge in edges.values().filter(|e| e.picked > 0 && e.unpicked) {
            stopped[find(&mut parent, edge.face)] = true;
        }
        for &f in built {
            let root = find(&mut parent, f);
            if !stopped[root] {
                patch[f] = Some(root);
                for &v in &source.faces[f].vertices {
                    twins.insert((v, root), v);
                }
            }
        }
        for (&(a, b), edge) in edges.iter().filter(|(_, e)| e.picked == 1) {
            let root = find(&mut parent, edge.face);
            twins.remove(&(a, root));
            twins.remove(&(b, root));
        }
        Self { patch, twins }
    }

    /// Give every inner point of a copied patch its twin: `add` makes a new
    /// point from a source point and returns its index.
    pub(crate) fn add_twins(&mut self, mut add: impl FnMut(u32) -> u32) {
        for (&(source, _), twin) in &mut self.twins {
            *twin = add(source);
        }
    }

    /// The back copy of polygon `f`, turned round, or `None` without one.
    pub(crate) fn corners(&self, source: &Mesh, f: usize) -> Option<Vec<u32>> {
        let patch = (*self.patch.get(f)?)?;
        let corners = source.faces[f].vertices.iter().rev();
        Some(
            corners
                .map(|&v| self.twins.get(&(v, patch)).copied().unwrap_or(v))
                .collect(),
        )
    }
}
