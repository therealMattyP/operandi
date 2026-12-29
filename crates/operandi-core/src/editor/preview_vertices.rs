//! Live previews of the vertex tools: one function per tool, called from
//! `Editor::preview_one` (preview.rs).

use super::*;

impl Editor {
    /// Vertex Create: the points placed so far.
    pub(super) fn preview_vertex_create(&self, scene: &mut Scene, p: &Parameters) -> Result<()> {
        let item = scene.active().ok_or("Select a mesh for Create")?;
        // The points are in the work plane's axes, like a new shape (WPT-10).
        let to_item = scene.world_matrix(item.id)?.inverse();
        let plane = scene.workplane_origin_frame();
        let mut points: Vec<DVec3> = p
            .sketch_path
            .iter()
            .map(|&q| plane.transform_point3(q))
            .collect();
        // Class F, Weld seam (SYM3-22/23): each placed point gets a
        // mirror point; one on the plane (within the matching
        // tolerance) is made once, exactly on it. All in the world (WPT-19f).
        let symmetry = self.new_geometry_symmetry();
        if symmetry.axis.is_some() {
            let tolerance = crate::symmetry::match_tolerance(&item.mesh).max(
                crate::symmetry::match_tolerance(&crate::Mesh {
                    vertices: points.clone(),
                    ..Default::default()
                }),
            );
            let mut mirrored = Vec::new();
            for q in &mut points {
                if symmetry.side(*q, tolerance) == Some(crate::Side::Plane) {
                    *q = symmetry.onto_plane(*q);
                } else {
                    mirrored.push(symmetry.mirror(*q));
                }
            }
            points.extend(mirrored);
        }
        for q in &mut points {
            *q = to_item.transform_point3(*q);
        }
        let (mesh, ids) = crate::add_points(&item.mesh, &points)?;
        scene.active_mut().unwrap().mesh = mesh.into();
        if !ids.is_empty() {
            scene.selection.vertices = ids.into();
        }
        Ok(())
    }

    /// Vertex Bevel, Extrude, Merge and Tear.
    pub(super) fn preview_vertex_tool(
        &self,
        scene: &mut Scene,
        live: &Live,
        p: &Parameters,
    ) -> Result<()> {
        let mut points = scene.selection.vertices.clone();
        let picked = !points.is_empty();
        let item = scene.active().ok_or("Select a mesh")?;
        // Vertex Extrude with nothing selected processes every point
        // (extrude-2026-11-05, VE08); so does Vertex Bevel (GitHub #93).
        if points.is_empty() && matches!(live.tool, Tool::VertexExtrude | Tool::VertexBevel) {
            points = (0..item.mesh.vertices.len() as u32).collect();
        }
        let world = scene.world_matrix(item.id)?;
        // Vertex Bevel's Inset is a mesh distance
        // (`Tool::types_mesh_distances`). The others' distances are world
        // lengths; the mesh is local (uniform scale assumed).
        let scale = crate::scene::uniform_scale(world);
        let (mesh, selected) = match live.tool {
            Tool::VertexBevel => crate::vertex_commands::vertex_bevel_selecting(
                &item.mesh,
                &points,
                p.inset,
                p.vertex_round_level,
                self.falloff_weights(scene, item.id)?.as_deref(),
                picked,
            )?,
            Tool::VertexExtrude => crate::vertex_commands::vertex_extrude_weighted(
                &item.mesh,
                &points,
                p.shift / scale,
                p.inset / scale,
                self.falloff_weights(scene, item.id)?.as_deref(),
            )?,
            Tool::VertexMerge => {
                // SSF-06: a falloff only leaves out the points it doesn't
                // reach; the rest merge at the full Distance.
                if let Some(weights) = self.falloff_weights(scene, item.id)? {
                    let reached =
                        |&v: &u32| !crate::polygons::falloff_topology::is_zero_weight(&weights, v);
                    points = points.iter().copied().filter(reached).collect();
                    // No points would mean every point to the command.
                    if points.is_empty() {
                        return Ok(());
                    }
                }
                crate::vertex_merge_with(
                    &item.mesh,
                    &points,
                    p.shift / scale,
                    crate::MergeOptions {
                        keep_small: p.vertex_merge_keep_small,
                        test_morphs: p.vertex_merge_test_morphs,
                        ..Default::default()
                    },
                )?
            }
            _ => crate::vertex_tear_geometry(
                &item.mesh,
                &points,
                &scene.selection.faces,
                world.inverse().transform_vector3(p.delta),
            )?,
        };
        let mut mesh = mesh;
        // SYM3-12: Tear's new points move by the drag; those torn
        // from the other side take the mirrored drag, seam points
        // keep only the part along the plane (SYM3-13).
        if live.tool == Tool::VertexTear && mesh.vertices.len() > item.mesh.vertices.len() {
            let symmetry = self.active_symmetry();
            let primary = self.symmetry_primary(scene);
            let torn: Vec<u32> =
                (item.mesh.vertices.len() as u32..mesh.vertices.len() as u32).collect();
            let v = world.inverse().transform_vector3(p.delta);
            let tolerance = crate::symmetry::match_tolerance(&item.mesh);
            symmetry.mirror_offset(&mut mesh.vertices, &torn, v, primary, tolerance);
        }
        // VTO-T02/T03 Use Material: tag the new polygons (every
        // polygon of a rounded cap, VX-B07).
        if p.vertex_use_material && matches!(live.tool, Tool::VertexBevel | Tool::VertexExtrude) {
            let new = crate::vertex_commands::new_vertex_tool_polygons(&item.mesh, &mesh);
            crate::vertex_commands::assign_material(&mut mesh, new, &p.vertex_material);
        }
        let same_polygons = item.mesh.faces == mesh.faces;
        scene.active_mut().unwrap().mesh = mesh.into();
        // Tear keeps polygon order, so its polygon selection stays.
        if !same_polygons && live.tool != Tool::VertexTear {
            scene.selection.edges.clear();
            scene.selection.faces.clear();
        }
        scene.selection.vertices = selected.into();
        Ok(())
    }

    /// Vertex Slide along the edges around each point.
    pub(super) fn preview_vertex_slide(&self, scene: &mut Scene, p: &Parameters) -> Result<()> {
        let points = scene.selection.vertices.clone();
        let item = scene.active().ok_or("Select a mesh for Slide")?;
        let world = scene.world_matrix(item.id)?;
        let rail = world.inverse().transform_vector3(p.delta);
        // Distance is a world length; the mesh is local (uniform
        // scale assumed, as for the other vertex tools).
        let amount = if p.edge_slide_distance {
            p.shift / crate::scene::uniform_scale(world)
        } else {
            p.shift
        };
        let weights = self.falloff_weights(scene, item.id)?;
        let options = crate::vertex_commands::SlideOptions {
            by_distance: p.edge_slide_distance,
            merge: p.vertex_slide_merge,
        };
        // VS-Q12: along the normal the copies move and the points stay.
        if p.slide_extras.duplicate && p.vertex_slide_along_normal {
            let (mesh, selected) =
                crate::polygons::vertex_slide_duplicate::vertex_duplicate_along_normals(
                    &item.mesh,
                    &points,
                    amount,
                    p.slide_extras.segments,
                    weights.as_deref(),
                )?;
            scene.active_mut().unwrap().mesh = mesh.into();
            scene.selection.vertices = selected.into();
            return Ok(());
        }
        // SSF-05.
        if p.slide_extras.duplicate {
            // SYM3-12: the rail is mirrored for the partner side.
            let symmetry = self.active_symmetry();
            let primary = self.symmetry_primary(scene);
            let tolerance = crate::symmetry::match_tolerance(&item.mesh);
            let (mesh, selected) = crate::polygons::vertex_slide_duplicate::vertex_slide_duplicate(
                &item.mesh,
                &points,
                |v| symmetry.offset_at(item.mesh.vertices[v as usize], rail, primary, tolerance),
                amount,
                options,
                &p.slide_extras,
                weights.as_deref(),
            )?;
            scene.active_mut().unwrap().mesh = mesh.into();
            // The edges slid along are cut in two; polygons keep theirs.
            scene.selection.edges.clear();
            scene.selection.vertices = selected.into();
            return Ok(());
        }
        // VS-EDGE-16: the normal arrow moves each point along its normal.
        let (mut mesh, selected) = if p.vertex_slide_along_normal {
            crate::vertex_commands::vertex_slide_along_normals(
                &item.mesh,
                &points,
                amount,
                weights.as_deref(),
            )?
        } else {
            // FOM-08/FOM-10: each point slides its weight's share of the
            // distance, and still merges when that share reaches its
            // neighbour.
            crate::vertex_commands::vertex_slide_weighted(
                &item.mesh,
                &points,
                rail,
                amount,
                options,
                &p.slide_extras,
                weights.as_deref(),
            )?
        };
        let merged = mesh.vertices.len() != item.mesh.vertices.len();
        if !merged {
            // SYM3-12: the rail is mirrored for the partner side.
            let symmetry = self.active_symmetry();
            let primary = self.symmetry_primary(scene);
            symmetry.mirror_moved(&item.mesh, &mut mesh, primary);
        }
        scene.active_mut().unwrap().mesh = mesh.into();
        // Merged points renumber the mesh; edge and polygon picks
        // would point at the wrong components.
        if merged {
            scene.selection.edges.clear();
            scene.selection.faces.clear();
        }
        scene.selection.vertices = selected.into();
        Ok(())
    }
}
