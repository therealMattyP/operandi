//! Grow with Pattern: rings out from the selection, kept or skipped by a
//! repeating pattern. Shared by the Select menu's command and the Mesh
//! Stack's selection step (meshops/meshop_grow_shrink.rs).
use crate::Mesh;

/// What kind of element is selected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    Vertex,
    Edge,
    Polygon,
}

/// Each element's neighbours by MSS-115's rule, for `element`.
pub(crate) fn neighbours(mesh: &Mesh, element: Part, edges: &[(u32, u32)]) -> Vec<Vec<u32>> {
    let points = mesh.vertices.len();
    match element {
        Part::Vertex => {
            let mut out = vec![Vec::new(); points];
            for &(a, b) in edges {
                out[a as usize].push(b);
                out[b as usize].push(a);
            }
            out
        }
        Part::Edge => {
            let mut at_point: Vec<Vec<u32>> = vec![Vec::new(); points];
            for (e, &(a, b)) in edges.iter().enumerate() {
                at_point[a as usize].push(e as u32);
                at_point[b as usize].push(e as u32);
            }
            edges
                .iter()
                .map(|&(a, b)| {
                    let mut n: Vec<u32> = at_point[a as usize]
                        .iter()
                        .chain(&at_point[b as usize])
                        .copied()
                        .collect();
                    n.sort_unstable();
                    n.dedup();
                    n
                })
                .collect()
        }
        Part::Polygon => {
            let mut at_point: Vec<Vec<u32>> = vec![Vec::new(); points];
            for (f, face) in mesh.faces.iter().enumerate() {
                for &v in &face.vertices {
                    at_point[v as usize].push(f as u32);
                }
            }
            mesh.faces
                .iter()
                .map(|face| {
                    let mut n: Vec<u32> = face
                        .vertices
                        .iter()
                        .flat_map(|&v| at_point[v as usize].iter().copied())
                        .collect();
                    n.sort_unstable();
                    n.dedup();
                    n
                })
                .collect()
        }
    }
}

/// Visit each ring once from all seeds together. A skipped ring still
/// leads to the next one, so visited and selected are separate masks.
pub(crate) fn grow_pattern(
    mesh: &Mesh,
    element: Part,
    edges: &[(u32, u32)],
    below: &[bool],
    steps: u32,
    offset: i32,
    pattern: &str,
) -> Vec<bool> {
    let mut mask: Vec<bool> = pattern
        .bytes()
        .filter_map(|b| match b {
            b'1' | b'T' | b't' => Some(true),
            b'0' | b'F' | b'f' => Some(false),
            _ => None,
        })
        .collect();
    if mask.is_empty() {
        mask.push(true);
    }
    let mut phase = i64::from(offset).rem_euclid(mask.len() as i64) as usize;
    let mut selected = vec![false; below.len()];
    let mut frontier: Vec<_> = (0..below.len()).filter(|&i| below[i]).collect();
    if frontier.is_empty() || steps == 0 {
        return if mask[phase] {
            below.to_vec()
        } else {
            selected
        };
    }
    let near = neighbours(mesh, element, edges);
    let mut seen = below.to_vec();
    let mut next = Vec::new();
    for ring in 0..=steps {
        for i in frontier.drain(..) {
            selected[i] = mask[phase];
            if ring == steps {
                continue;
            }
            for &j in &near[i] {
                let j = j as usize;
                if !seen[j] {
                    seen[j] = true;
                    next.push(j);
                }
            }
        }
        if next.is_empty() {
            break;
        }
        std::mem::swap(&mut frontier, &mut next);
        phase = (phase + 1) % mask.len();
    }
    selected
}
