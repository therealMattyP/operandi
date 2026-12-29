//! Polygon Extrude's live preview.

use super::*;
use crate::polygons::falloff_topology::{FalloffExtrudePlan, falloff_extrude_plan};

impl Editor {
    pub(super) fn preview_extrude(
        &mut self,
        mut scene: Scene,
        p: Parameters,
        apply: bool,
    ) -> Result<()> {
        let live = self.session.live.as_ref().ok_or("No active tool")?;
        let picked = extrude_selected_faces(&scene, live)?;
        let item = scene.active().ok_or("Select a mesh")?;
        // CM-05: Extrude sweeps the curves it works on into strips.
        let selected = item.mesh.without_curves(&picked);
        let nothing_picked = scene.selection.faces.is_empty();
        let world = scene.world_matrix(item.id)?;
        if !item.mesh.attributes.polygon_sets.is_empty()
            && (world != glam::DMat4::IDENTITY || self.action_context != Default::default())
        {
            return Err(
                "I1-S named sets require identity world transform and neutral context".into(),
            );
        }
        if !world.is_finite() || world.determinant().abs() < 1e-15 {
            return Err("Extrude requires an invertible world transform".into());
        }
        let weights = self.falloff_weights(&scene, item.id)?;
        let curves =
            self.extrude_curves_of(&item.mesh, &picked, nothing_picked, weights.is_some())?;
        let offset = world.inverse().transform_vector3(p.extent);
        let base = self.extrude_base(&item.mesh, item.id, &curves, selected, offset, &p)?;
        let plan = extrude_falloff_plan(
            &base.mesh,
            base.selected.clone(),
            p.extrude_mode,
            weights.as_deref(),
        );
        // With every selected polygon left out by a zero-weight corner
        // nothing moves, as with no extent.
        if (!apply && p.extent == DVec3::ZERO)
            || (plan.extruded.is_empty() && base.strips.is_empty())
        {
            self.extrude_moved_caps = scene.selection.faces.to_vec();
            self.scene = scene;
            if let Some(ids) = &live.identity_base {
                self.identities.current = ids.clone();
                self.identities.observe(&self.scene)?;
            }
            let l = self.session.live.as_mut().unwrap();
            l.identity_preview = None;
            l.params = p;
            l.applied = true;
            l.preview_error = None;
            return Ok(());
        }
        let mut source = base.mesh.clone();
        // Facing is evaluated in world coordinates, including mirrored
        // transforms; stored attributes remain authored local payloads.
        for v in &mut source.vertices {
            *v = world.transform_point3(*v);
        }
        let map = p
            .extrude_uv_map
            .as_deref()
            .filter(|n| source.uv_maps.contains_key(*n));
        let mut result = extrude_faces(&source, &plan, &p, map, weights.as_deref())?;
        let inverse = world.inverse();
        for (index, v) in result.mesh.vertices.iter_mut().enumerate() {
            // Preserve untouched local coordinates exactly; a world/local
            // roundtrip must not introduce drift in unselected geometry.
            if index < source.vertices.len() && *v == source.vertices[index] {
                *v = base.mesh.vertices[index];
            } else {
                *v = inverse.transform_point3(*v);
            }
        }
        // SYM3-12: the extrude offset is mirrored for the caps on the
        // partner side (a normal-only extrude is symmetric anyway).
        let symmetry = self.active_symmetry();
        if symmetry.axis.is_some() && p.extent != DVec3::ZERO {
            let primary = self.symmetry_primary(&scene);
            let v = inverse.transform_vector3(p.extent);
            let moved: Vec<u32> = result
                .moved_caps
                .iter()
                .filter_map(|&f| result.mesh.faces.get(f as usize))
                .flat_map(|f| f.vertices.iter().copied())
                .collect();
            let tolerance = crate::symmetry::match_tolerance(&item.mesh);
            // Under a falloff each point moved by its weight's share of the
            // extent (the weight is read on the + side, FAL-B2-04).
            let sources = &result.correspondence.vertex_sources;
            let share = |q: u32| {
                let source = sources.get(q as usize).copied().unwrap_or(q);
                weights.as_deref().map_or(1., |w| w[source as usize])
            };
            symmetry.mirror_offsets(
                &mut result.mesh.vertices,
                &moved,
                |q| v * share(q),
                primary,
                tolerance,
            );
        }
        let source_ids = live
            .identity_base
            .as_ref()
            .and_then(|ids| ids.meshes.get(&item.id))
            .ok_or("Missing extrusion stage identity basis")?;
        let ids = if let Some((old_plan, ids)) = &live.identity_preview
            && old_plan == &result.correspondence
        {
            ids.validate(&result.mesh)?;
            ids.clone()
        } else {
            self.identities.with_ids(|next| {
                let stage = base.ids.as_ref().unwrap_or(source_ids);
                stage.transported(&base.mesh, &result.mesh, &result.correspondence, next)
            })?
        };
        // The cache holds the unwelded result's identities: the weld below
        // depends on positions, which change every frame of a drag.
        self.session.live.as_mut().unwrap().identity_preview =
            Some((result.correspondence.clone(), ids.clone()));
        // BF-Q1: new points that landed on the selection's own points merge
        // into them; polygons keep their indices.
        let mut caps = result.caps;
        let mut moved_caps = result.moved_caps;
        let left_out = plan.left_out;
        let (mesh, ids) = match crate::polygons::extrude_weld::weld_landed_points(
            &result.mesh,
            &result.correspondence,
        ) {
            Some(w) => {
                let welded_ids = self
                    .identities
                    .with_ids(|next| ids.reduced(&result.mesh, &w.mesh, &w.plan, next))?;
                (w.mesh, welded_ids)
            }
            None => (result.mesh, ids),
        };
        let topology_changed = mesh != *item.mesh;
        self.identities.current.meshes.insert(item.id, ids.into());
        scene.active_mut().unwrap().mesh = mesh.into();
        // While the tool is live the moving caps stay selected (a
        // continuation extrudes them again); Apply, and Drop
        // (`select_extrude_caps`), select both caps (PE-M-03).
        // Polygons a falloff left out stay selected (FAL-O-F2-01-w0).
        moved_caps.extend_from_slice(&left_out);
        scene.selection.faces = if apply {
            caps.extend_from_slice(&left_out);
            caps.into()
        } else {
            moved_caps.clone().into()
        };
        if topology_changed {
            scene.selection.vertices.clear();
            scene.selection.edges.clear();
        }
        // CM-05: with nothing picked beforehand the new strips are selected.
        if nothing_picked && !base.strips.is_empty() {
            let mut faces = scene.selection.faces.to_vec();
            faces.extend_from_slice(&base.strips);
            scene.selection.faces = faces.into();
        }
        scene.validate()?;
        self.extrude_moved_caps = moved_caps;
        self.identities.observe(&scene)?;
        self.finish_preview(scene, p, None)
    }
}

/// Extrude on the faces of `plan` (none: only curves are swept, and the
/// mesh is unchanged here).
fn extrude_faces(
    source: &crate::Mesh,
    plan: &FalloffExtrudePlan,
    p: &Parameters,
    map: Option<&str>,
    weights: Option<&[f64]>,
) -> Result<crate::ExtrudeResult> {
    if plan.extruded.is_empty() {
        return Ok(crate::ExtrudeResult {
            mesh: source.clone(),
            caps: Vec::new(),
            moved_caps: Vec::new(),
            correspondence: crate::EditCorrespondence::identity(source),
        });
    }
    crate::extrude_geometry(
        source,
        &plan.extruded,
        p.extent,
        p.extrude_sides,
        plan.mode,
        p.extrude_uvs,
        map,
        weights,
    )
}

/// Without a falloff Extrude extrudes the whole selection; with one,
/// polygons with a weight-zero corner are left out (FAL-T-04, FOM-06).
fn extrude_falloff_plan(
    source: &crate::Mesh,
    selected: Vec<u32>,
    mode: crate::ExtrudeMode,
    weights: Option<&[f64]>,
) -> FalloffExtrudePlan {
    match weights {
        Some(weights) => falloff_extrude_plan(source, &selected, mode, weights),
        None => FalloffExtrudePlan {
            extruded: selected,
            left_out: Vec::new(),
            mode,
        },
    }
}

/// The polygons Extrude works on, as indices into the active mesh: the
/// selection (or every polygon when nothing is selected, PE-O-03), resolved
/// through the drag's identity basis.
fn extrude_selected_faces(scene: &Scene, live: &Live) -> Result<Vec<u32>> {
    let item = scene.active().ok_or("Select a mesh")?;
    let source_ids = live
        .identity_base
        .as_ref()
        .and_then(|ids| ids.meshes.get(&item.id))
        .ok_or("Missing extrusion identity basis")?;
    source_ids.validate_shared(item.mesh.shared())?;
    // Stable ordered targets are resolved once into this private
    // kernel view; neither a coordinate nor a stale dense offset
    // supplies correspondence after the edit.
    // PE-O-03: with nothing selected every polygon is extruded.
    // CM-05: curves included; the preview sweeps them.
    let faces: Vec<u32> = if scene.selection.faces.is_empty() {
        (0..item.mesh.faces.len() as u32).collect()
    } else {
        scene.selection.faces.to_vec()
    };
    let targets = faces
        .iter()
        .map(|&f| {
            source_ids
                .faces
                .get(f as usize)
                .copied()
                .map(|face| crate::FaceHandle {
                    scope: source_ids.scope,
                    face,
                })
                .ok_or_else(|| String::from("Invalid source face target"))
        })
        .collect::<Result<Vec<_>>>()?;
    targets
        .into_iter()
        .map(|h| source_ids.face_index(h))
        .collect::<Result<Vec<_>>>()
}
