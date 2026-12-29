//! UV edge double-click (#2129): walk the clicked UV copy's topology.
use crate::selections::selection::LoopIncidence;
use crate::topology::edge_key;
use crate::uv_pipe::UvProxy;
use crate::{Editor, Mode, Result, Scene};
use std::collections::BTreeSet;

type Edge = (u32, u32);
type EdgeHit = (Edge, u32);

fn uv_loop(scene: &Scene, map: &str, edge: Edge, face: u32) -> Result<Vec<EdgeHit>> {
    // The UV proxy splits points at seams and omits hidden and unmapped
    // polygons. The ordinary loop walk therefore stops at UV boundaries.
    let proxy = UvProxy::build(scene, map, false)?;
    let corners = proxy
        .corners()
        .get(face as usize)
        .ok_or("Invalid UV face")?;
    let seed = (0..corners.len())
        .map(|i| edge_key(corners[i], corners[(i + 1) % corners.len()]))
        .find(|&(a, b)| edge_key(proxy.points[a as usize], proxy.points[b as usize]) == edge)
        .ok_or("Invalid UV edge")?;
    let mesh = proxy.mesh();
    let edges = mesh.edges();
    let index = edges.binary_search(&seed).map_err(|_| "Invalid UV edge")?;
    let incidence = LoopIncidence::new(mesh, &edges);
    let Some(walked) = incidence.walk_edge(&edges, index) else {
        return Ok(Vec::new());
    };
    let faces = mesh.edge_faces();
    Ok(walked
        .into_iter()
        .filter(|&i| i != index)
        .map(|i| {
            let (a, b) = edges[i];
            let edge = edge_key(proxy.points[a as usize], proxy.points[b as usize]);
            (edge, proxy.faces[faces[&(a, b)][0]])
        })
        .collect())
}

impl Editor {
    /// Extend the preceding click's selection by its UV loop. Keep the
    /// source faces of new edges so UV tools still use the selected side.
    pub(crate) fn select_uv_edge_loop(&mut self, map: String, edge: Edge, face: u32) -> Result<()> {
        self.require_idle()?;
        let edge = edge_key(edge.0, edge.1);
        let sel = &self.scene.selection;
        if sel.mode != Mode::Edge || !sel.edges.contains(&edge) {
            return Err("Select a UV edge first".into());
        }
        let mut selected: BTreeSet<_> = sel.edges.iter().copied().collect();
        let hits: Vec<_> = uv_loop(&self.scene, &map, edge, face)?
            .into_iter()
            .filter(|&(edge, _)| selected.insert(edge))
            .collect();
        if hits.is_empty() {
            return Ok(());
        }
        let previous = sel.uv_edge_picks(&map).cloned();
        let before = self.scene.clone();
        self.scene
            .selection
            .edges
            .extend(hits.iter().map(|&(edge, _)| edge));
        self.remember_uv_edge_picks(map, previous, false, hits)?;
        self.record_selection("Select Loop".into(), before);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Face, Mesh};
    use glam::{DVec2, DVec3};

    const MAP: &str = "Texture";

    /// A grid of `columns` x `rows` quads. As a cylinder its last column
    /// meets the first in 3D while the UV map stays cut open there; `cut`
    /// starts a second UV island at that column.
    fn scene(columns: u32, rows: u32, cylinder: bool, cut: Option<u32>) -> Scene {
        let around = if cylinder { columns } else { columns + 1 };
        let mut mesh = Mesh::default();
        for row in 0..=rows {
            for column in 0..around {
                let (x, z) = if cylinder {
                    let turn = f64::from(column) / f64::from(columns) * std::f64::consts::TAU;
                    (turn.cos(), turn.sin())
                } else {
                    (f64::from(column), 0.)
                };
                mesh.vertices.push(DVec3::new(x, f64::from(row), z));
            }
        }
        let mut uvs = Vec::new();
        for row in 0..rows {
            for column in 0..columns {
                let corners = [(0, 0), (1, 0), (1, 1), (0, 1)];
                mesh.faces.push(Face {
                    vertices: corners
                        .map(|(c, r)| (row + r) * around + (column + c) % around)
                        .to_vec(),
                    uv: None,
                    material: Default::default(),
                    smooth: false,
                    part: None,
                    material_label: None,
                });
                let gap = if cut.is_some_and(|c| column >= c) {
                    1.
                } else {
                    0.
                };
                uvs.push(
                    corners
                        .map(|(c, r)| {
                            Some(DVec2::new(f64::from(column + c) + gap, f64::from(row + r)))
                        })
                        .to_vec(),
                );
            }
        }
        mesh.uv_maps.insert(MAP.into(), uvs);
        mesh.validate().unwrap();
        let mut scene = Scene::default();
        scene.new_mesh().unwrap();
        scene.active_mut().unwrap().mesh = mesh.into();
        scene
    }

    /// Edges selected by a double-click on side `side` (bottom, right, top,
    /// left) of the polygon at `column`, `row`: the clicked one and its loop.
    fn count(scene: &Scene, columns: u32, (column, row): (u32, u32), side: usize) -> usize {
        let face = row * columns + column;
        let corners = &scene.active().unwrap().mesh.faces[face as usize].vertices;
        let edge = edge_key(corners[side], corners[(side + 1) % 4]);
        let found = uv_loop(scene, MAP, edge, face).unwrap();
        found
            .into_iter()
            .map(|(edge, _)| edge)
            .chain([edge])
            .collect::<BTreeSet<_>>()
            .len()
    }

    const BOTTOM: usize = 0;
    const LEFT: usize = 3;

    /// The counts measured by hand (UV-EDGE-DOUBLE-CLICK, 2026-12-22).
    #[test]
    fn loops_match_the_measured_counts() {
        // One island: 20 edges of outline, 8 top, 8 bottom, 4 on the seam.
        let one = scene(8, 4, true, None);
        assert_eq!(count(&one, 8, (3, 2), BOTTOM), 8, "inner row");
        assert_eq!(count(&one, 8, (3, 2), LEFT), 4, "inner column");
        assert_eq!(count(&one, 8, (0, 2), LEFT), 20, "UV seam");
        assert_eq!(count(&one, 8, (3, 0), BOTTOM), 20, "open border");
        // Two islands: the row stops at the cut, the outline is one island's.
        let two = scene(8, 4, true, Some(4));
        assert_eq!(count(&two, 8, (1, 2), BOTTOM), 4, "row in one island");
        assert_eq!(count(&two, 8, (0, 2), LEFT), 16, "seam of one island");
        assert_eq!(count(&two, 8, (4, 2), LEFT), 16, "seam of the other");
        assert_eq!(count(&two, 8, (1, 0), BOTTOM), 16, "border of one island");
        let grid = scene(4, 4, false, None);
        assert_eq!(count(&grid, 4, (1, 2), BOTTOM), 4, "inner grid edge");
        assert_eq!(count(&grid, 4, (1, 0), BOTTOM), 16, "grid border");
    }
}
