//! Live previews of the polygon tools: one function per tool, called from
//! `Editor::preview_one` (preview.rs).

use super::*;

impl Editor {
    /// Chamfer.
    pub(super) fn preview_chamfer(&self, scene: &mut Scene, p: &Parameters) -> Result<()> {
        let selected = scene.selection.faces.clone();
        let item = scene.active().ok_or("Select a mesh for Chamfer Edit")?;
        // SSF-06: a falloff weighs Offset, point by point.
        let weights = self.falloff_weights(scene, item.id)?;
        let output = crate::chamfer::chamfer_geometry_weighted(
            &item.mesh,
            &selected,
            p.chamfer,
            weights.as_deref(),
        )?;
        // Rule 11: the selection stays when no polygons were added
        // or removed (CE02, CE10); a rebuilt strip clears it.
        let rebuilt = output.faces.len() != item.mesh.faces.len();
        scene.active_mut().unwrap().mesh = output.into();
        if rebuilt {
            scene.selection.faces.clear();
        }
        Ok(())
    }

    /// Inset and Shift.
    pub(super) fn preview_inset_or_shift(
        &self,
        scene: &mut Scene,
        live: &Live,
        p: &Parameters,
    ) -> Result<()> {
        let selected = scene.selection.faces.clone();
        let item = scene.active().ok_or("Select a mesh")?;
        // World distances on the item's own units (uniform scale
        // assumed, as for the vertex tools).
        let scale = crate::scene::uniform_scale(scene.world_matrix(item.id)?);
        // FOM-04/05: a falloff weighs Inset per corner and Shift per
        // polygon, and leaves out polygons with a zero-weight corner.
        let weights = self.falloff_weights(scene, item.id)?;
        let output = if live.tool == Tool::Inset {
            crate::inset::inset_weighted(
                &item.mesh,
                &selected,
                p.inset / scale,
                weights.as_deref(),
            )?
        } else {
            crate::inset::shift_weighted(
                &item.mesh,
                &selected,
                p.shift / scale,
                weights.as_deref(),
            )?
        };
        scene.active_mut().unwrap().mesh = output.mesh.into();
        scene.selection.faces = output.selected.into();
        Ok(())
    }

    /// Smart Inset.
    pub(super) fn preview_smart_inset(&self, scene: &mut Scene, p: &Parameters) -> Result<()> {
        let selected = scene.selection.faces.clone();
        let item = scene.active().ok_or("Select a mesh")?;
        // World distances on the item's own units, as Inset.
        let scale = crate::scene::uniform_scale(scene.world_matrix(item.id)?);
        let o = &p.smart_inset;
        let local = crate::SmartInsetParameters {
            offset: o.offset / scale,
            threshold: o.threshold / scale,
            merge_distance: o.merge_distance / scale,
            ..*o
        };
        let output = crate::smart_inset_geometry(&item.mesh, &selected, &local)?;
        scene.active_mut().unwrap().mesh = output.mesh.into();
        scene.selection.faces = output.selected.into();
        Ok(())
    }

    /// Poly Haul.
    pub(super) fn preview_poly_haul(&self, scene: &mut Scene, p: &Parameters) -> Result<()> {
        let selected = scene.selection.faces.clone();
        let item = scene.active().ok_or("Select a mesh for Poly Haul")?;
        let local = scene.world_matrix(item.id)?.inverse();
        let amount = crate::HaulAmount {
            offset: p.poly_haul_offset,
            vector: local.transform_vector3(p.poly_haul_amount.vector),
            ..p.poly_haul_amount
        };
        let untouched = p.poly_haul_target == crate::HaulTarget::None
            && !(p.poly_haul_mode.uses_selection() && !selected.is_empty());
        // Nothing to act on yet (no selection, or no drag started on
        // an element): the base scene stays.
        if !untouched {
            let symmetry = self.active_symmetry();
            let splits = match (p.poly_haul_mode, p.poly_haul_target) {
                (crate::PolyHaulMode::Split, crate::HaulTarget::Polygon(f)) => Some(f),
                _ => None,
            };
            let mut output = match splits {
                // Cuts the mirror polygon too.
                Some(f) => crate::poly_haul_modes::split_picked_polygon(
                    &item.mesh,
                    f,
                    amount.position,
                    symmetry,
                )?,
                None => crate::poly_haul_mode_geometry(
                    &item.mesh,
                    &selected,
                    p.poly_haul_mode,
                    p.poly_haul_target,
                    amount,
                )?,
            };
            // SYM3-10/12: a picked edge, point or polygon has its
            // mirror partner hauled too, with the mirrored drag. A
            // haul of the selection acts on a symmetric one already.
            let partner = || {
                crate::symmetry_sides::mirrored_haul_target(
                    &item.mesh,
                    &output.mesh,
                    p.poly_haul_target,
                    symmetry,
                    p.poly_haul_mode == crate::PolyHaulMode::Tear,
                )
            };
            if let Some(target) = splits.is_none().then(partner).flatten() {
                let mirrored = crate::HaulAmount {
                    vector: symmetry.mirror_vector(amount.vector),
                    ..amount
                };
                let faces = output.faces.clone().unwrap_or_else(|| selected.to_vec());
                // The mirrored polygon runs the other way round.
                let target = match target {
                    crate::HaulTarget::Edge(a, b)
                        if p.poly_haul_mode == crate::PolyHaulMode::Tear =>
                    {
                        crate::HaulTarget::Edge(b, a)
                    }
                    other => other,
                };
                // By place: the second haul renumbers points.
                let first_points: Option<Vec<DVec3>> = (output.points.as_ref()).map(|points| {
                    points
                        .iter()
                        .map(|&v| output.mesh.vertices[v as usize])
                        .collect()
                });
                output = crate::poly_haul_mode_geometry(
                    &output.mesh,
                    &faces,
                    p.poly_haul_mode,
                    target,
                    mirrored,
                )?;
                if output.faces.is_none() {
                    output.faces = Some(faces);
                }
                // Both sides' new points, where the first side's still are.
                if let (Some(points), Some(first)) = (&mut output.points, first_points) {
                    for (v, place) in output.mesh.vertices.iter().enumerate() {
                        if first.contains(place) && !points.contains(&(v as u32)) {
                            points.push(v as u32);
                        }
                    }
                }
            }
            let old_points = item.mesh.vertices.len();
            let old_faces = item.mesh.faces.len();
            let mesh = output.mesh;
            if let Some(points) = output.points {
                // The new polygon's sides.
                let caps =
                    (mesh.faces.iter()).filter(|f| f.vertices.iter().all(|v| points.contains(v)));
                scene.selection.edges = caps
                    .flat_map(|f| {
                        let ring = &f.vertices;
                        (0..ring.len()).map(|i| {
                            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                            (a.min(b), a.max(b))
                        })
                    })
                    .collect::<Vec<_>>()
                    .into();
                scene.selection.vertices = points.into();
            } else if mesh.vertices.len() < old_points {
                // Points were renumbered.
                scene.selection.vertices = Vec::new().into();
                scene.selection.edges = Vec::new().into();
            } else if mesh.faces.len() < old_faces && !scene.selection.edges.is_empty() {
                let left = mesh.edge_counts();
                let mut edges = scene.selection.edges.to_vec();
                edges.retain(|&(a, b)| left.contains_key(&(a.min(b), a.max(b))));
                scene.selection.edges = edges.into();
            }
            scene.active_mut().unwrap().mesh = mesh.into();
            if let Some(faces) = output.faces {
                scene.selection.faces = faces.into();
            }
        }
        Ok(())
    }

    /// Sketch Extrude.
    pub(super) fn preview_sketch_extrude(&self, scene: &mut Scene, p: &Parameters) -> Result<()> {
        if !p.sketch_precision.is_finite() || !(1. ..=1000.).contains(&p.sketch_precision) {
            return Err("Sketch Extrude Precision must be 1–1000 logical pixels".into());
        }
        if !p.sketch_path.is_empty() {
            // SYM3-12: with Symmetry, the other side's polygons
            // follow the mirrored path.
            let symmetry = self.active_symmetry();
            crate::symmetry_sides::two_pass(scene, symmetry, |scene, mirrored| {
                let selected = scene.selection.faces.clone();
                let item = scene.active().ok_or("Select a mesh for Sketch Extrude")?;
                // The drawn path is in world space; the mesh is local.
                let local = scene.world_matrix(item.id)?.inverse();
                let path: Vec<DVec3> = p
                    .sketch_path
                    .iter()
                    .map(|&q| local.transform_point3(q))
                    .map(|q| if mirrored { symmetry.mirror(q) } else { q })
                    .collect();
                let (mesh, caps) = crate::sketch_extrude_geometry(&item.mesh, &selected, &path)?;
                scene.active_mut().unwrap().mesh = mesh.into();
                scene.selection.faces = caps.into();
                Ok(())
            })?;
        }
        Ok(())
    }

    /// Smooth Shift and Thicken.
    pub(super) fn preview_smooth_shift_or_thicken(
        &self,
        scene: &mut Scene,
        live: &Live,
        p: &Parameters,
    ) -> Result<()> {
        let selected = scene.selection.faces.clone();
        let item = scene.active().ok_or("Select an editable visible mesh")?;
        if !scene.shows_to_edit(item) || scene.selection.mode != Mode::Polygon {
            return Err("Select a visible mesh in Polygon mode".into());
        }
        // Q-SS-04 (Jason, 2026-11-18): Scale follows the selected action
        // centre. Origin uses the item's own origin. Element and Screen
        // convert their world points to item space.
        let to_local = scene.world_matrix(item.id)?.inverse();
        let symmetry = self.active_symmetry();
        let point = |at: DVec3| crate::SmoothShiftPivot::Point {
            at,
            mirror: symmetry.axis.is_some().then_some(symmetry),
        };
        // ACS-20 (Jason, 2026-11-18): through the pivot service like
        // a transform tool: a placed centre (ACS-07) and, with
        // Symmetry, the service's primary pivot, the other side
        // scaling about its mirror image (ACS-04) and seam points
        // about its foot on the plane (ACS-05).
        use crate::CenterMode as C;
        let mirrored = symmetry.axis.is_some();
        let pivot = match (live.placed_centre, self.action_context.center) {
            (Some(at), _) => point(to_local.transform_point3(at)),
            // #1503: Thicken tapers disconnected pieces in place by default.
            (None, C::None) if live.tool == Tool::Thicken => crate::SmoothShiftPivot::Local,
            (None, C::Local) => crate::SmoothShiftPivot::Local,
            // Part (beyond Modo): each piece about its own centre,
            // as Local; Smooth Shift doesn't read the box spot yet.
            (None, C::Part(_)) => crate::SmoothShiftPivot::Local,
            (None, C::None | C::Selection | C::SelectionAutoAxis | C::Automatic) if mirrored => {
                crate::SmoothShiftPivot::HalfBox(symmetry)
            }
            (None, C::SelectionBorder) if mirrored => crate::SmoothShiftPivot::HalfBorder(symmetry),
            (None, C::None | C::Selection | C::SelectionAutoAxis | C::Automatic) => {
                crate::SmoothShiftPivot::SelectionBox
            }
            (None, C::SelectionBorder) => crate::SmoothShiftPivot::SelectionBorder,
            (None, C::Origin) => point(DVec3::ZERO),
            (None, C::Element(at) | C::Screen(at)) => point(to_local.transform_point3(at.point())),
            (None, C::Parent | C::Pivot) => point(
                to_local.transform_point3(live.action_frame.map_or(DVec3::ZERO, |f| f.center)),
            ),
        };
        // FOM-02/03: a falloff weighs each point's Shift; Scale ignores it.
        let weights = self.falloff_weights(scene, item.id)?;
        let result = crate::smooth_shift_geometry_about(
            &item.mesh,
            &selected,
            p.smooth_shift,
            weights.as_deref(),
            pivot,
        )?;
        scene.active_mut().unwrap().mesh = result.mesh.into();
        scene.selection.faces = result.selected.into();
        scene.selection.vertices.clear();
        scene.selection.edges.clear();
        Ok(())
    }

    /// Polygon Bevel.
    pub(super) fn preview_bevel(
        &self,
        scene: &mut Scene,
        p: &Parameters,
        apply: bool,
    ) -> Result<()> {
        // PB-O-01: nothing selected bevels every polygon and leaves
        // nothing selected. bevel-activation-2026-11-05 BA11 says the
        // opposite; kept as measured in polygon-bevel-2026-11-02 until
        // the spec side settles it (SPECIFICATION_QUESTIONS BA-Q01).
        let everything = scene.selection.faces.is_empty();
        let selected = if everything {
            scene
                .active()
                .ok_or("Select an item")?
                .mesh
                .surface_faces()
                .into()
        } else {
            scene.selection.faces.clone()
        };
        let item = scene.active().ok_or("Select an item")?;
        let weights = self.falloff_weights(scene, item.id)?;
        let bevel = if apply {
            crate::bevel_geometry_applied
        } else {
            crate::bevel_geometry_with_profile
        };
        let result = bevel(
            &item.mesh,
            &selected,
            p.shift,
            p.inset,
            p.group_polygons,
            &p.bevel,
            weights.as_deref(),
            self.bevel_profile.as_ref(),
        )
        .map_err(|e| format!("Bevel Shift/Inset: {e}"))?;
        let topology_changed = result.mesh != *item.mesh;
        scene.active_mut().unwrap().mesh = result.mesh.into();
        scene.selection.faces = if everything {
            Default::default()
        } else {
            result.selected.into()
        };
        if topology_changed {
            scene.selection.vertices.clear();
            scene.selection.edges.clear();
        }
        Ok(())
    }
}
