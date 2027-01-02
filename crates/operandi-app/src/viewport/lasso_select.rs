//! Lasso selection: what a finished lasso loop selects on each mesh.
use super::*;
use std::collections::HashMap;

impl Operandi {
    pub(crate) fn finish_lasso(&mut self, path: &[Pos2], middle: bool, mods: Modifiers, r: Rect) {
        // Half a point of tolerance: invisible on screen, but a hand-drawn
        // loop drops from thousands of points to a few dozen.
        let region = lasso::simplify(&lasso::outline(self.lasso_style, path), 0.5);
        if self.lasso_within && !mods.shift && !mods.ctrl {
            self.finish_lasso_within(&region, middle, r);
            return;
        }
        let result = self.lasso_hits(&region, middle, r);
        match result {
            Ok(meshes) => {
                if !mods.shift && !mods.ctrl {
                    self.run(Command::ClearSelection);
                }
                let how = if mods.ctrl {
                    ClickHow::Remove
                } else {
                    ClickHow::Add
                };
                for (item, hits) in meshes {
                    for hit in hits {
                        self.click_select(Click {
                            hit: Some((item, hit)),
                            how,
                            over_skipped_mesh: false,
                        });
                    }
                }
                self.run(Command::EndSelection { cancel: false });
                self.status = if self.editor.scene.selection.mode.is_item_selection() {
                    "Lasso selected the items it touched".into()
                } else {
                    "Lasso selected enclosed components".into()
                };
            }
            Err(error) => {
                self.run(Command::EndSelection { cancel: true });
                self.status = error;
            }
        }
    }
    pub(crate) fn lasso_hits(
        &self,
        region: &[Pos2],
        middle: bool,
        r: Rect,
    ) -> operandi_core::Result<Vec<(u64, Vec<Component>)>> {
        self.lasso_hits_with(region, middle, false, r)
    }
    /// Every mesh shown in the view that can be picked there, selected
    /// or not: what an Items-mode lasso can reach.
    fn pickable_shown_meshes(&self) -> Vec<u64> {
        let scene = &self.editor.scene;
        scene
            .items
            .iter()
            .filter(|i| i.is_mesh() && scene.shows(i) && i.is_viewport_selectable())
            .map(|i| i.id)
            .collect()
    }
    /// `lasso_hits`; `through` takes what is hidden too, in any shading.
    pub(super) fn lasso_hits_with(
        &self,
        region: &[Pos2],
        middle: bool,
        through: bool,
        r: Rect,
    ) -> operandi_core::Result<Vec<(u64, Vec<Component>)>> {
        if !lasso::valid(region) {
            return Err("Lasso requires a nonzero-area shape".into());
        }
        // Every shown active mesh (multi_active.rs), primary first, as
        // picking sees it: a mesh with a Mesh Stack at the selected row
        // (MSS-31). Items: every mesh shown in the view that can be picked
        // there, selected or not (the tester, 2026-11-29: with nothing
        // selected the lasso found nothing to select).
        let shown = if self.editor.scene.selection.mode.is_item_selection() {
            self.pickable_shown_meshes()
        } else {
            // A mesh the isolate leaves out is active while selected, but
            // a lasso doesn't reach it (#2764).
            let scene = &self.editor.scene;
            let reached = |id: &u64| scene.item(*id).is_some_and(|i| !scene.isolated_out(i));
            (scene.shown_active_meshes().into_iter())
                .filter(reached)
                .collect()
        };
        let pick = self
            .editor
            .evaluated(operandi_core::evaluate::Purpose::Pick);
        let meshes: Vec<&operandi_core::Item> =
            shown.iter().filter_map(|id| pick.item(*id)).collect();
        if meshes.is_empty() {
            return Err("Lasso requires an active visible mesh".into());
        }
        // Curves and polylines lasso like polygons: their points are mesh
        // points, their spans are edges and each line is one element
        // (Jason's QA, 2026-11-10: a mesh holding a curve refused the
        // lasso outright, so nothing on it could be lassoed).
        let corners: usize = meshes
            .iter()
            .flat_map(|i| i.mesh.faces.iter())
            .map(|f| f.vertices.len())
            .sum();
        // Each corner is tested against each outline segment a few times;
        // corners outside the outline's bounds are rejected up front.
        if corners.saturating_mul(region.len()) > 50_000_000 {
            return Err("Lasso exceeds the 50-million intersection-work budget; shorten the path or reduce geometry".into());
        }
        meshes
            .into_iter()
            .map(|item| Ok((item.id, self.lasso_mesh(item, region, middle, through, r)?)))
            .collect()
    }
    /// One mesh's components inside the lasso `region` (see `lasso_hits`).
    pub(super) fn lasso_mesh(
        &self,
        item: &operandi_core::Item,
        region: &[Pos2],
        middle: bool,
        through: bool,
        r: Rect,
    ) -> operandi_core::Result<Vec<Component>> {
        let partial = self.lasso_takes_partial();
        let prefs = self.selection_preferences;
        let wireframe = self.wireframe_view() && !prefs.lasso_ignore_shading;
        // With the default Polygon Selection the right button follows the
        // style and the middle one does the opposite: in Wireframe right
        // reaches through and middle takes what is visible (LSH-50, LSH-51).
        let cull = !through && prefs.polygon_selection.lasso_culls(wireframe, middle);
        // Where the points show (on a smooth surface, not its cage).
        let world: Vec<_> = self
            .shown_points(item)
            .iter()
            .map(|&v| self.editor.scene.world_point(item.id, v))
            .collect();
        // Edges and polygons test hiding at their cage centres, as before:
        // a chord between two surface points lies inside a convex surface.
        let cage: Vec<_> = item
            .mesh
            .vertices
            .iter()
            .map(|&v| self.editor.scene.world_point(item.id, v))
            .collect();
        let projected: Vec<_> = world
            .iter()
            .map(|&v| self.camera.project(v, r).map(|p| p.0))
            .collect();
        // Padded past the 0.001 on-the-line tolerance of `lasso::contains`.
        let bounds = Rect::from_points(region).expand(0.01);
        let accepts = |vertices: &[u32]| {
            let points: Option<Vec<_>> = vertices.iter().map(|&v| projected[v as usize]).collect();
            points.is_some_and(|points| {
                // Cheap bounds check first: a full enclosure needs every
                // corner inside the outline's bounds, a partial one needs
                // the element's bounds to touch them.
                let element = Rect::from_points(&points);
                let near = if partial {
                    element.intersects(bounds)
                } else {
                    bounds.contains_rect(element)
                };
                near && lasso::eligible(region, &points, partial)
            })
        };
        // Components use the same test as clicking (Jason, 2026-10-31 for
        // points, 2026-11-01 for edges and polygons): eligible unless a
        // surface lies in front of them. Edges are tested at their ends
        // (`edge_free`) and polygons at their center. This replaces a facing-only rule
        // that skipped unobstructed parts whose polygons face away.
        let surface = self.pick_surface();
        let unhidden = |at: DVec3| !cull || surface.visible(&self.camera, at, r);
        let center = |vertices: &[u32]| {
            vertices.iter().map(|&v| cage[v as usize]).sum::<DVec3>() / vertices.len() as f64
        };
        let mut hits = Vec::new();
        match self.editor.scene.selection.mode {
            Mode::Polygon => {
                for (index, face) in item.mesh.faces.iter().enumerate() {
                    // A polygon never hides its own centre (Quad Ball).
                    let shown = |at| {
                        !cull || surface.polygon_visible(&self.camera, at, r, item.id, index as u32)
                    };
                    if accepts(&face.vertices) && shown(center(&face.vertices)) {
                        hits.push(Component::Polygon(index as u32));
                    }
                }
            }
            Mode::Vertex => {
                for vertex in 0..item.mesh.vertices.len() as u32 {
                    if accepts(&[vertex]) && unhidden(world[vertex as usize]) {
                        hits.push(Component::Vertex(vertex));
                    }
                }
            }
            Mode::Edge => {
                let mut free_ends = HashMap::new();
                for (a, b) in item.mesh.edges() {
                    if !accepts(&[a, b]) {
                        continue;
                    }
                    let free = if partial || !cull {
                        // Partial takes an edge by its middle (LSH-60).
                        unhidden(center(&[a, b]))
                    } else {
                        self.edge_free(&surface, item.id, [a, b], &world, &mut free_ends)
                    };
                    if free {
                        hits.push(Component::Edge(a, b));
                    }
                }
            }
            // An item the lasso touches: any of its points or polygon centres
            // inside it and, for the plain lasso, not hidden behind a
            // surface (the middle-button lasso selects through).
            Mode::Item | Mode::Center | Mode::Pivot => {
                let inside = |at: DVec3| {
                    self.camera
                        .project(at, r)
                        .is_some_and(|p| bounds.contains(p.0) && lasso::contains(region, p.0))
                };
                let touched = world.iter().any(|&p| inside(p) && unhidden(p))
                    || item.mesh.faces.iter().any(|f| {
                        let c = center(&f.vertices);
                        inside(c) && unhidden(c)
                    });
                if touched {
                    hits.push(Component::Item);
                }
            }
        }
        Ok(hits)
    }
    /// Whether the lasso sees an edge of `item` (LSH-10, LSH-42): its own
    /// mesh must leave both ends free and may cover the middle. Another mesh
    /// hides it by covering its middle: in the reference it never does, but
    /// here the lasso goes by what a click sees (Jason, 2026-11-01).
    /// `free_ends` keeps the points already tested.
    fn edge_free(
        &self,
        surface: &picking::Surface,
        item: u64,
        ends: [u32; 2],
        world: &[DVec3],
        free_ends: &mut HashMap<u32, bool>,
    ) -> bool {
        let camera = &self.camera;
        let at = |v: u32| world[v as usize];
        let ends_free = ends.iter().all(|&v| {
            *free_ends
                .entry(v)
                .or_insert_with(|| surface.in_front(camera, at(v), Some(&[item])).is_none())
        });
        let middle = (at(ends[0]) + at(ends[1])) * 0.5;
        ends_free
            && surface
                .in_front(camera, middle, None)
                .is_none_or(|(blocker, _)| blocker == item)
    }
}
