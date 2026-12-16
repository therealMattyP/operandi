//! Which mesh a primitive tool builds in when no mesh is selected
//! (research spec primitive-no-mesh-2026-12-15, PNM-xx).
//!
//! - The selected mesh, as always.
//! - PNM-02..04: else the last selected mesh (VP-04, last_mesh.rs), also
//!   in Item mode and with a camera, light or locator selected. It is
//!   selected again so the tool edits it (provisional: the reference keeps
//!   the other item selected; PNM-Q1).
//! - PNM-D1 (Jason, 2026-12-15, departure): else a new Mesh item, as its
//!   own "New Mesh" step, so the button never looks dead. The primitive
//!   still draws nothing until the first drag or Apply (12-15 18:31Z
//!   rule); if the tool closes with nothing drawn in the new mesh, the
//!   mesh goes again and leaves no step behind (`settle_primitive_mesh`).
use crate::{Command, Editor, Result, Scene};

/// Whether `cmd` starts a primitive, which may make its own mesh.
pub(crate) fn starts_primitive(cmd: &Command) -> bool {
    match cmd {
        Command::Activate(t) => t.is_primitive(),
        Command::ArmCone | Command::ArmEllipsoid | Command::ArmShape(_) => true,
        _ => false,
    }
}

impl Editor {
    /// The mesh a starting primitive builds in (see the module notes).
    /// Called by each primitive's start, after its own refusals.
    pub(crate) fn primitive_target(&mut self) -> Result<u64> {
        if let Some(item) = self.scene.active().filter(|i| i.is_mesh()) {
            return Ok(item.id);
        }
        if let Some(id) = self.scene.remembered_mesh() {
            self.scene.select_item(Some(id));
            return Ok(id);
        }
        self.dispatch(Command::NewMesh)?;
        let id = self.scene.selection.item.ok_or("New Mesh made no item")?;
        self.session.primitive_mesh = Some(id);
        Ok(id)
    }

    /// The same for a Unit shape added to an existing mesh, on the
    /// `scene` its one step is building: a new mesh is made there, so it
    /// is part of that step.
    pub(crate) fn unit_target(&mut self, scene: &mut Scene) -> Result<()> {
        if scene.active().is_some_and(|i| i.is_mesh()) {
            return Ok(());
        }
        if let Some(id) = scene.remembered_mesh() {
            scene.select_item(Some(id));
            return Ok(());
        }
        let next = scene.next_id.max(self.next_item_id);
        if next >= u64::MAX - 1 || scene.items.len() >= crate::MAX_SCENE_ITEMS {
            return Err("Scene item/identity budget exhausted".into());
        }
        scene.next_id = next;
        scene.new_mesh()
    }

    /// After each top-level command: once the primitive that made a new
    /// mesh has closed, take that mesh back when nothing was drawn in it
    /// and its "New Mesh" is still the newest step. Anything done since
    /// (a drawn shape, another step) keeps it.
    pub(crate) fn settle_primitive_mesh(&mut self) -> Result<()> {
        let Some(id) = self.session.primitive_mesh else {
            return Ok(());
        };
        if self.session.has_active_task() {
            return Ok(());
        }
        self.session.primitive_mesh = None;
        let Some(step) = self.history.undo.last() else {
            return Ok(());
        };
        let made_by_step = step.label == "New Mesh"
            && step.before.item(id).is_none()
            && step.after.item(id).map(|i| &i.mesh) == self.scene.item(id).map(|i| &i.mesh);
        if !made_by_step {
            return Ok(());
        }
        let Some(step) = self.history.undo.pop() else {
            return Ok(());
        };
        let left = std::mem::replace(&mut self.scene, step.before.clone());
        // As Undo: the current time stays (TK-05).
        crate::animation::keep_time(&left, &mut self.scene);
        if let Some(ids) = &step.identity_before {
            self.identities.current = ids.clone();
            self.identities.observe(&self.scene)?;
        }
        self.history.history_serial = self.history.history_serial.wrapping_add(1);
        self.revision = self.revision.wrapping_add(1);
        Ok(())
    }
}
