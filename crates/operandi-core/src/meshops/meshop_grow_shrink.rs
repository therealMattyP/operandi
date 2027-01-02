//! Grow / Shrink and Boundary Edges selection rows (BEHAVIOR-MESHOP-
//! SELECTIONS v1.2 MSS-112..116, GitHub #494). Both work on the combined
//! selection of the rows below (`below`, in the op's kind), as Select
//! Connected does.
//!
//! - **Grow / Shrink** (MSS-113..116): `steps` rings out (positive) or in
//!   (negative). Polygons reach through shared points, points along
//!   edges, edges through shared end points. Shrinking drops every
//!   element next to an unselected one; the mesh's open border is
//!   nothing, so it never shrinks a selection.
//! - **Boundary Edges** (MSS-112): the outline of the polygon region
//!   below, the edges with exactly one selected polygon on them (mesh
//!   border edges included).
use crate::Mesh;
use crate::meshop_types::SelElement;
use crate::selections::grow_pattern::{self, neighbours};

/// `below` grown (`steps` > 0) or shrunk (`steps` < 0) by that many
/// rings (MSS-113..116); 0 hands it on unchanged.
pub(crate) fn grow_shrink(
    mesh: &Mesh,
    element: SelElement,
    edges: &[(u32, u32)],
    below: &[bool],
    steps: i32,
) -> Vec<bool> {
    let mut sel = below.to_vec();
    if steps == 0 {
        return sel;
    }
    let near = neighbours(mesh, element.into(), edges);
    for _ in 0..steps.unsigned_abs() {
        sel = if steps > 0 {
            let mut next = sel.clone();
            for (_, n) in near.iter().enumerate().filter(|(i, _)| sel[*i]) {
                n.iter().for_each(|&j| next[j as usize] = true);
            }
            next
        } else {
            (0..sel.len())
                .map(|i| sel[i] && near[i].iter().all(|&j| sel[j as usize]))
                .collect()
        };
    }
    sel
}

/// Grow with Pattern on the combined selection of the rows below.
pub(crate) fn grow_by_pattern(
    mesh: &Mesh,
    element: SelElement,
    edges: &[(u32, u32)],
    below: &[bool],
    (steps, offset, pattern): (u32, i32, &str),
) -> Vec<bool> {
    grow_pattern::grow_pattern(mesh, element.into(), edges, below, steps, offset, pattern)
}

impl From<SelElement> for grow_pattern::Part {
    fn from(element: SelElement) -> Self {
        match element {
            SelElement::Point => Self::Vertex,
            SelElement::Edge => Self::Edge,
            SelElement::Polygon => Self::Polygon,
        }
    }
}

/// Boundary Edges (MSS-112): the outline of the polygons below, in
/// `element`'s kind. Edges or points below stand for the polygons they
/// fully cover (MSS-110's "all parts"); the outline then hands over as
/// its edges, their end points, or the polygons whose edges are all on
/// it.
pub(crate) fn boundary_edges(
    mesh: &Mesh,
    element: SelElement,
    edges: &[(u32, u32)],
    edge_at: &std::collections::HashMap<(u32, u32), u32>,
    below: &[bool],
) -> Vec<bool> {
    let face_edges = |f: usize| {
        mesh.element_spans(f)
            .filter_map(|(a, b)| edge_at.get(&(a.min(b), a.max(b))).copied())
            .collect::<Vec<u32>>()
    };
    let region: Vec<bool> = (0..mesh.faces.len())
        .map(|f| match element {
            SelElement::Polygon => below[f],
            SelElement::Edge => {
                let e = face_edges(f);
                !e.is_empty() && e.iter().all(|&e| below[e as usize])
            }
            SelElement::Point => {
                let v = &mesh.faces[f].vertices;
                !v.is_empty() && v.iter().all(|&v| below[v as usize])
            }
        })
        .collect();
    let mut on = vec![0u32; edges.len()];
    for f in (0..mesh.faces.len()).filter(|&f| region[f]) {
        face_edges(f).iter().for_each(|&e| on[e as usize] += 1);
    }
    let outline: Vec<bool> = on.iter().map(|&n| n == 1).collect();
    match element {
        SelElement::Edge => outline,
        SelElement::Point => {
            let mut out = vec![false; mesh.vertices.len()];
            for (e, _) in outline.iter().enumerate().filter(|(_, o)| **o) {
                let (a, b) = edges[e];
                out[a as usize] = true;
                out[b as usize] = true;
            }
            out
        }
        SelElement::Polygon => (0..mesh.faces.len())
            .map(|f| {
                let e = face_edges(f);
                !e.is_empty() && e.iter().all(|&e| outline[e as usize])
            })
            .collect(),
    }
}
