//! Live previews of the primitive tools: one function per tool, called from
//! `Editor::preview_one` (preview.rs).

use super::*;

impl Editor {
    /// Sphere and Cylinder: the primitive is drawn in world space and appended to the active mesh.
    pub(super) fn preview_radial_primitive(
        &self,
        scene: &mut Scene,
        live: &Live,
        p: &Parameters,
    ) -> Result<()> {
        let radial = p.radial.ok_or("Missing primitive Radius/resolution")?;
        // The flat first-draw base is a real disc that Drop keeps
        // (drag-creation-2026-11-06 rules 1 and 4; `flat_disc`).
        // Radii may be 0 or negative (`signed_radius`); every radius 0
        // previews as nothing.
        if !radial.radius.is_finite() {
            return Err("Radius must be finite".into());
        }
        if radial.radius == DVec3::ZERO {
            return Ok(());
        }
        let item = scene.active().ok_or("Select a mesh")?;
        if !scene.shows(item) {
            return Err("The selected mesh is hidden; show it before creating geometry".into());
        }
        // #15: the tool falloff shapes the primitive as it's made.
        let weights = self.primitive_weights();
        let weigh = weights
            .as_ref()
            .map(|w| w.weigher(scene.world_to_local(item.id).unwrap_or_default()));
        let weight = weigh.as_ref().map(|f| f as &dyn Fn(DVec3) -> f64);
        let mesh = crate::user_defaults::primitive_symmetry(self.symmetry)
            .doubled(radial_mesh(live.tool, p.position, radial, p, weight)?)?;
        // Drawn in world space; the mesh is local.
        let mesh = scene.mesh_world_to_local(item.id, mesh)?;
        crate::append_geometry(&mut scene.active_mut().ok_or("Select a mesh")?.mesh, mesh)?;
        Ok(())
    }

    /// Cube: built by its one generator, shaped by the tool falloff, and
    /// appended to the active mesh.
    pub(super) fn preview_box(&self, scene: &mut Scene, p: &Parameters) -> Result<()> {
        // The Cube's one generator, shared with its MeshOp (#14),
        // shaped by the tool falloff (#15).
        let to_local = scene
            .active()
            .map(|i| scene.world_to_local(i.id).unwrap_or_default())
            .unwrap_or_default();
        let weights = self.primitive_weights();
        let weigh = weights.as_ref().map(|w| w.weigher(to_local));
        let mesh = p
            .cube_shape()
            .mesh_weighted(weigh.as_ref().map(|f| f as &dyn Fn(DVec3) -> f64))?;
        // SYM-PR-01/02.
        let mesh =
            crate::user_defaults::primitive_symmetry(self.active_symmetry()).doubled(mesh)?;
        let item = scene.active().ok_or("Select an item")?;
        if !scene.shows(item) {
            return Err("The selected mesh is hidden; show it before creating geometry".into());
        }
        // Drawn in world space (UVs too); the mesh is local.
        let mesh = scene.mesh_world_to_local(item.id, mesh)?;
        let item = scene.active_mut().ok_or("Select an item")?;
        crate::primitive::append_geometry(&mut item.mesh, mesh)?;
        Ok(())
    }
}
