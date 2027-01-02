//! Live previews of the edge tools: one function per tool, called from
//! `Editor::preview_one` (preview.rs).

use super::*;

impl Editor {
    /// Edge Relax on the selected bevel rows, runs or loops of edges.
    pub(super) fn preview_edge_relax(&self, scene: &mut Scene, p: &Parameters) -> Result<()> {
        let edges = scene.selection.edges.clone();
        let item = scene.active().ok_or("Select a mesh for Edge Relax")?;
        let relax =
            |offset| crate::edge_relax::edge_relax_with(&item.mesh, &edges, offset, &p.edge_relax);
        let mut mesh = relax(p.shift)?;
        let welded = mesh.vertices.len() != item.mesh.vertices.len();
        // FOM-09: a falloff weighs only Offset, point by point: the relax
        // without Offset, plus each point's weighted share of what Offset
        // adds. Convergence welds the run and ignores Offset (ESR-02), so
        // there's nothing to weigh, and the points no longer match `w`.
        if !welded && let Some(w) = self.falloff_weights(scene, item.id)? {
            let relaxed = relax(0.)?;
            for (v, q) in mesh.vertices.iter_mut().enumerate() {
                *q = relaxed.vertices[v] + (*q - relaxed.vertices[v]) * w[v];
            }
        }
        scene.active_mut().unwrap().mesh = mesh.into();
        // Welded points renumber the mesh, so nothing stays selected (as
        // measured, ERX-relax-convergence).
        if welded {
            scene.selection.vertices.clear();
            scene.selection.edges.clear();
            scene.selection.faces.clear();
        }
        Ok(())
    }

    /// Edge Extend with Symmetry and a rotation or scale: each half turns about its own centre.
    pub(super) fn preview_edge_extend_mirrored(
        &self,
        scene: &mut Scene,
        live: &Live,
        p: &Parameters,
    ) -> Result<()> {
        // N27 (Jason, 2026-11-17): with Symmetry, Rotate and Scale
        // turn each half about its own centre, the far half
        // mirrored, instead of both about the point between them.
        let frame = live.action_frame.ok_or("Missing action frame")?;
        let at_zero = self.session.extend_from_click;
        let symmetry = self.active_symmetry();
        crate::symmetry_sides::two_pass(scene, symmetry, |scene, mirrored| {
            let item = scene.active().ok_or("Select a mesh for Extend")?;
            let weights = self.falloff_weights(scene, item.id)?;
            let edges = weighted_edges(scene.selection.edges.to_vec(), weights.as_deref());
            if edges.is_empty() && weights.is_some() {
                return Ok(());
            }
            let world = scene.world_matrix(item.id)?;
            let mut points: Vec<u32> = edges.iter().flat_map(|&(a, b)| [a, b]).collect();
            points.sort_unstable();
            points.dedup();
            let centre = points
                .iter()
                .filter_map(|&v| item.mesh.vertices.get(v as usize))
                .map(|&q| world.transform_point3(q))
                .sum::<DVec3>()
                / points.len().max(1) as f64;
            let mirror =
                crate::symmetry_sides::WorldMirror::new(symmetry, world).filter(|_| mirrored);
            let (basis, offset) = match &mirror {
                // A mirrored basis gives the mirror image of the
                // same rotate and scale (M·B·R·S·Bᵀ·M).
                Some(m) => (
                    glam::DMat3::from_mat4(m.matrix) * frame.basis,
                    m.vector(frame.basis * p.delta),
                ),
                None => (frame.basis, frame.basis * p.delta),
            };
            let shape = crate::ExtendShape {
                offset,
                inset: p.inset,
                shift: p.shift,
                rotate: p.rotation_delta,
                scale: p.scale_delta,
                frame: crate::ActionFrame {
                    center: centre,
                    basis,
                },
                segments: p.segments[0],
                make_uvs: p.edge_extend.make_uvs,
            };
            let (mesh, outer) = if let Some(w) = &weights {
                // FOM-07: each end point's Offset scaled by its weight.
                let offset = |v: u32| shape.offset * w[v as usize];
                crate::edge_extend::edge_extend_offsets(
                    &item.mesh, &edges, world, &shape, at_zero, &offset,
                )?
            } else if at_zero {
                crate::edge_extend_at_zero(&item.mesh, &edges, world, &shape)?
            } else {
                crate::edge_extend_shaped(&item.mesh, &edges, world, &shape)?
            };
            scene.active_mut().ok_or("Select a mesh")?.mesh = mesh.into();
            // PF-12: the new edges' points are the point selection too, so
            // Vertex mode shows them.
            scene.selection.vertices = crate::topology::edge_points(&outer).into();
            scene.selection.edges = outer.into();
            Ok(())
        })?;
        Ok(())
    }

    /// Edge Extend on the selected edges.
    pub(super) fn preview_edge_extend(
        &self,
        scene: &mut Scene,
        live: &Live,
        p: &Parameters,
    ) -> Result<()> {
        let item = scene.active().ok_or("Select a mesh for Extend")?;
        let weights = self.falloff_weights(scene, item.id)?;
        let edges = weighted_edges(scene.selection.edges.to_vec(), weights.as_deref());
        if edges.is_empty() && weights.is_some() {
            // Every selected edge has two zero-weight ends: nothing moves.
            return Ok(());
        }
        // Offset is along the action axes (as Move's); the shape
        // works in world space and maps back to the mesh.
        let frame = live.action_frame.ok_or("Missing action frame")?;
        let shape = crate::ExtendShape {
            offset: frame.basis * p.delta,
            inset: p.inset,
            shift: p.shift,
            rotate: p.rotation_delta,
            scale: p.scale_delta,
            frame,
            segments: p.segments[0],
            make_uvs: p.edge_extend.make_uvs,
        };
        let world = scene.world_matrix(item.id)?;
        let symmetry = self.active_symmetry();
        let (mut mesh, outer) = if let Some(w) = &weights {
            // FOM-07: each end point's Offset is scaled by its weight,
            // mirrored per point for the partner side (SYM3-12).
            let primary = self.symmetry_primary(scene);
            let tolerance = crate::symmetry::match_tolerance(&item.mesh);
            let local = world.inverse().transform_vector3(shape.offset);
            let offset = |v: u32| {
                let at = item.mesh.vertices[v as usize];
                let v_local = symmetry.offset_at(at, local * w[v as usize], primary, tolerance);
                world.transform_vector3(v_local)
            };
            let at_zero = self.session.extend_from_click;
            crate::edge_extend::edge_extend_offsets(
                &item.mesh, &edges, world, &shape, at_zero, &offset,
            )?
        } else if self.session.extend_from_click {
            crate::edge_extend_at_zero(&item.mesh, &edges, world, &shape)?
        } else {
            crate::edge_extend_shaped(&item.mesh, &edges, world, &shape)?
        };
        // SYM3-12: the offset is mirrored for the partner side.
        if weights.is_none() && symmetry.axis.is_some() && shape.offset != DVec3::ZERO {
            let primary = self.symmetry_primary(scene);
            let v = world.inverse().transform_vector3(shape.offset);
            let moved: Vec<u32> = outer.iter().flat_map(|&(a, b)| [a, b]).collect();
            let tolerance = crate::symmetry::match_tolerance(&item.mesh);
            symmetry.mirror_offset(&mut mesh.vertices, &moved, v, primary, tolerance);
        }
        scene.active_mut().unwrap().mesh = mesh.into();
        // PF-12: the new edges' points are the point selection too, so
        // Vertex mode shows them.
        scene.selection.vertices = crate::topology::edge_points(&outer).into();
        scene.selection.edges = outer.into();
        Ok(())
    }

    /// Edge Crease: the subdivision weight of the selected edges, or the
    /// selected weight map's values (WX-90).
    pub(super) fn preview_edge_crease(&self, scene: &mut Scene, p: &Parameters) -> Result<()> {
        let item = scene.active().ok_or("Select a mesh for Edge Weight")?;
        let weights = self.falloff_weights(scene, item.id)?;
        let share = crate::weight_map_values::FalloffShare(weights.as_deref());
        if let Some(name) = self.weight_tool_map() {
            let chosen = scene.selection.points(&item.mesh);
            let mut mesh = (*item.mesh).clone();
            crate::weight_map_values::set_weights(
                &mut mesh,
                name,
                &chosen,
                p.shift,
                p.edge_weight_additive,
                share,
            )?;
            scene.active_mut().unwrap().mesh = mesh.into();
            return Ok(());
        }
        // VW-02: Vertex mode weights the selected points (none: every
        // point) and never touches edge weights.
        if scene.selection.mode == Mode::Vertex {
            let points: Vec<u32> = if scene.selection.vertices.is_empty() {
                (0..item.mesh.vertices.len() as u32).collect()
            } else {
                scene.selection.vertices.to_vec()
            };
            let mesh = crate::edge_crease::vertex_weight_weighted(
                &item.mesh,
                &points,
                p.shift,
                p.edge_weight_additive,
                share,
            )?;
            scene.active_mut().unwrap().mesh = mesh.into();
            return Ok(());
        }
        // SW-04: with nothing selected, every edge of the mesh.
        let edges = if scene.selection.edges.is_empty() {
            item.mesh.edges()
        } else {
            scene.selection.edges.to_vec()
        };
        let additive = p.edge_weight_additive;
        let mesh =
            crate::edge_crease::edge_crease_weighted(&item.mesh, &edges, p.shift, additive, share)?;
        scene.active_mut().unwrap().mesh = mesh.into();
        Ok(())
    }

    /// Edge Slide along the neighbouring polygons.
    pub(super) fn preview_edge_slide(&self, scene: &mut Scene, p: &Parameters) -> Result<()> {
        let edges = scene.selection.edges.clone();
        let item = scene.active().ok_or("Select a mesh for Slide")?;
        let weights = self.falloff_weights(scene, item.id)?;
        let symmetry = self.active_symmetry();
        let (mesh, after) = crate::edge_slide::edge_slide_ruled(
            &item.mesh,
            &edges,
            p.shift,
            p.edge_slide_distance,
            weights.as_deref(),
            &p.slide_extras,
            crate::edge_slide::SideRule::with(symmetry),
        )?;
        let merged = mesh.vertices.len() != item.mesh.vertices.len();
        let mut mesh = mesh;
        if !merged {
            // SYM3-12: the slide direction is mirrored for the
            // partner side.
            let primary = self.symmetry_primary(scene);
            symmetry.mirror_moved(&item.mesh, &mut mesh, primary);
        }
        scene.active_mut().unwrap().mesh = mesh.into();
        if merged {
            // ES-04: merged points renumber the mesh.
            scene.selection.edges = after.into();
            scene.selection.vertices.clear();
            scene.selection.faces.clear();
        }
        Ok(())
    }

    /// Edge Extrude on the selected edges.
    pub(super) fn preview_edge_extrude(&self, scene: &mut Scene, p: &Parameters) -> Result<()> {
        let item = scene.active().ok_or("Select a mesh for Edge Extrude")?;
        // FAL-B3-01: under a falloff, edges with two zero-weight ends are
        // left out and stay selected; the others scale Width and Extrude
        // per end point.
        let weights = self.falloff_weights(scene, item.id)?;
        let selected = scene.selection.edges.clone();
        let edges = weighted_edges(selected.to_vec(), weights.as_deref());
        if edges.is_empty() && !selected.is_empty() {
            return Ok(());
        }
        let left_out: Vec<(u32, u32)> = selected
            .into_iter()
            .filter(|e| !edges.contains(e))
            .collect();
        // Use Material tags the ridge quads (extrude-2026-11-05, EE08).
        let material = p.vertex_use_material.then_some(p.vertex_material.as_str());
        let (mesh, raised) = crate::edge_extrude_with(
            &item.mesh,
            &edges,
            p.shift,
            p.inset,
            material,
            weights.as_deref(),
        )?;
        // Left-out edges stay selected; the extrude may renumber points,
        // so they are found again by where their ends are.
        let kept = edges_at(&mesh, &item.mesh, &left_out);
        scene.active_mut().unwrap().mesh = mesh.into();
        // The ridge edges and their points are selected after.
        scene.selection.vertices = crate::topology::edge_points(&raised).into();
        scene.selection.edges = raised.into();
        scene.selection.edges.extend(kept);
        scene.selection.edges.sort_unstable();
        scene.selection.edges.dedup();
        Ok(())
    }

    /// Offset Cut: along the selected edges, or the mesh's Boolean seam with
    /// none selected. The seam's edges are selected after, ready to bevel.
    /// Gives what to say when the strip had to be narrower somewhere.
    pub(super) fn preview_offset_cut(
        &self,
        scene: &mut Scene,
        p: &Parameters,
    ) -> Result<Option<String>> {
        let item = scene.active().ok_or("Select a mesh for Offset Cut")?;
        let edges = crate::offset_cut::seam_of(&item.mesh, &scene.selection.edges)?;
        // Width is a world length on the item's own units, as Inset's.
        let scale = crate::scene::uniform_scale(scene.world_matrix(item.id)?);
        let settings = crate::offset_cut::OffsetCutSettings {
            width: p.offset_cut.width / scale,
            ..p.offset_cut
        };
        let output = crate::offset_cut::offset_cut(&item.mesh, &edges, &settings)?;
        let note = output.narrowed(settings.width).map(|narrowest| {
            let narrowest = crate::units::format_distance_short(narrowest * scale);
            format!("There isn't room for the whole Width everywhere: the strip is {narrowest} wide at its narrowest. Keep a bevel under half of that")
        });
        scene.active_mut().unwrap().mesh = output.mesh.into();
        scene.selection.vertices = crate::topology::edge_points(&output.seam).into();
        scene.selection.edges = output.seam.into();
        Ok(note)
    }

    /// Edge Bevel and Edge Chamfer.
    pub(super) fn preview_edge_bevel(
        &self,
        scene: &mut Scene,
        live: &Live,
        p: &Parameters,
    ) -> Result<()> {
        let item = scene.active().ok_or("Select a mesh for Edge Bevel")?;
        // TA-06: nothing selected bevels every edge. Activation refuses
        // Edge Chamfer without a selection, so it gets here with none only
        // by a middle-click repeat after a chamfer (which selects nothing):
        // that chamfers every edge, as the reference does (MR-03a; Jason,
        // 2026-12-02).
        let edges = if scene.selection.edges.is_empty() {
            item.mesh.edges()
        } else {
            scene.selection.edges.to_vec()
        };
        // Offset and Mitering are mesh distances, whatever the item's scale
        // (`Tool::types_mesh_distances`).
        let weights = self.falloff_weights(scene, item.id)?;
        let settings = crate::EdgeBevelSettings {
            width: p.chamfer.offset,
            rows: p.chamfer.segments,
            depth: p.chamfer.depth,
            chamfer: live.tool == Tool::EdgeChamfer,
            options: p.edge_bevel.clone(),
        };
        let mut result = crate::edge_bevel_tool(&item.mesh, &edges, &settings, weights.as_deref())?;
        let options = &settings.options;
        if options.clean_shading && !settings.chamfer && settings.width > 0. {
            let round =
                options.shape == crate::EdgeBevelShape::Round && options.profile.shape.is_none();
            crate::edges::edge_bevel_shading::keep_sides_clean(
                &mut result.mesh,
                &item.mesh,
                &edges,
                &scene.smoothing,
                round,
            );
        }
        scene.active_mut().unwrap().mesh = result.mesh.into();
        // EBC-J-01 / EBC-P-02: Edge Bevel selects the strips' edges,
        // Edge Chamfer nothing (the original edges with Square).
        // EBC-B3 oracles: the points selected are the ends of those
        // edges.
        scene.selection.vertices = crate::topology::edge_points(&result.selected_after).into();
        scene.selection.edges = result.selected_after.into();
        Ok(())
    }
}

/// The selected edges an edge tool works on under a falloff: an edge
/// whose two ends both have zero weight is left out (FOM-07, FAL-B3-01).
fn weighted_edges(edges: Vec<(u32, u32)>, weights: Option<&[f64]>) -> Vec<(u32, u32)> {
    use crate::polygons::falloff_topology::is_zero_weight;
    match weights {
        Some(w) => edges
            .into_iter()
            .filter(|&(a, b)| !(is_zero_weight(w, a) && is_zero_weight(w, b)))
            .collect(),
        None => edges,
    }
}

/// The edges of `mesh` that join the places where `edges`' ends were in
/// `before` (edges with no such match are skipped).
fn edges_at(mesh: &crate::Mesh, before: &crate::Mesh, edges: &[(u32, u32)]) -> Vec<(u32, u32)> {
    if edges.is_empty() {
        return Vec::new();
    }
    let at = |m: &crate::Mesh, v: u32| m.vertices[v as usize].to_array().map(f64::to_bits);
    let mut found = Vec::new();
    for (a, b) in mesh.edges() {
        let ends = (at(mesh, a), at(mesh, b));
        if edges.iter().any(|&(x, y)| {
            let (px, py) = (at(before, x), at(before, y));
            ends == (px, py) || ends == (py, px)
        }) {
            found.push((a, b));
        }
    }
    found
}

/// Whether `next` differs from `current` only in Edge Weight's switches
/// (Additive, Show Weight, Fine Steps), not in Weight or anything else.
pub(super) fn edge_weight_options_only(current: &Parameters, next: &Parameters) -> bool {
    let same_switches = Parameters {
        edge_weight_additive: current.edge_weight_additive,
        edge_weight_show: current.edge_weight_show,
        edge_weight_fine: current.edge_weight_fine,
        ..next.clone()
    };
    same_switches == *current && next != current
}
