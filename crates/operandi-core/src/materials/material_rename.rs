//! Rename Material (GitHub #299): `operandi.material.rename old:<tag>
//! new:<tag>`, one undo step. It renames material tag `old` on every polygon
//! that carries it, in every mesh; every Material Group mask that names it;
//! the stored material settings (`Scene::materials`); and the `<old>
//! Material` layer `ensure_material` put in those groups. A group's label
//! follows only while it still reads `old` (the name Set Material gave
//! it): a group the user named differently keeps its label.
//!
//! Renaming a Material Group in the Shader Tree is a different thing: it
//! changes only the label, and the group keeps masking its tag.
use crate::command_exec::req_str;
use crate::shader_tree::{NodeKind, TagMask, TagType};
use crate::{Command, Editor, FaceSummary, Mesh, Result, Scene};
use serde_json::{Map, Value};
use std::collections::BTreeSet;

/// The suffix `ensure_material` gives a tag's own Material layer.
const MATERIAL_LAYER_SUFFIX: &str = " Material";

pub(crate) fn script_command(
    _: &mut Editor,
    _: &str,
    a: &Map<String, Value>,
) -> Result<Option<Command>> {
    Ok(Some(Command::RenameMaterial {
        old: req_str(a, "old")?.to_owned(),
        new: req_str(a, "new")?.to_owned(),
    }))
}

impl Editor {
    /// Rename Material as one undo step ("Rename Material <new>"). A refusal
    /// changes nothing; renaming a material to its own name records nothing.
    pub(crate) fn rename_material(&mut self, old: &str, new: &str) -> Result<()> {
        if self.session.has_active_task() || self.i2_active() || self.selection_start.is_some() {
            return Err("Finish or cancel the current edit before Rename Material".into());
        }
        let mut candidate = self.scene.clone();
        if !candidate.rename_material(old, new)? {
            return Ok(());
        }
        candidate.shader_tree.check_locks(&self.scene.shader_tree)?;
        let before = std::mem::replace(&mut self.scene, candidate);
        self.record(format!("Rename Material {}", new.trim()), before);
        Ok(())
    }
}

impl Scene {
    fn uses_material_tag(&self, tag: &str) -> bool {
        self.materials.contains_key(tag)
            || self.shader_tree.nodes.iter().any(|node| {
                matches!(&node.kind, NodeKind::Group(g) if g.tag_type == TagType::Material
                    && matches!(&g.tag, TagMask::Name(name) if name == tag))
            })
            || self.items.iter().any(|item| {
                has_tag(&item.mesh.face_summary(), tag)
                    || item
                        .multires
                        .as_ref()
                        .is_some_and(|m| has_tag(&m.base.face_summary(), tag))
            })
    }

    /// Checks the dialog and script arguments against all users of a tag,
    /// including a material mask whose last polygon has been deleted.
    pub fn check_material_rename(&self, old: &str, new: &str) -> Result<()> {
        let new = new.trim();
        if crate::material::is_default_name(old) {
            return Err("The default material can't be renamed".into());
        }
        if !self.uses_material_tag(old) {
            return Err(format!("There is no material named {old}"));
        }
        if !crate::material::valid_material_name(new) {
            return Err("Enter a valid material name".into());
        }
        if crate::material::is_default_name(new) {
            return Err(format!("{new} is the default material's name"));
        }
        if old != new && self.uses_material_tag(new) {
            return Err(format!("A material named {new} already exists"));
        }
        Ok(())
    }

    fn rename_material(&mut self, old: &str, new: &str) -> Result<bool> {
        let new = new.trim();
        self.check_material_rename(old, new)?;
        if new == old {
            return Ok(false);
        }
        self.rename_tag_in_tree(old, new)?;
        self.rename_tag_on_polygons(old, new);
        if let Some(settings) = self.materials.remove(old) {
            self.materials.insert(new.to_owned(), settings);
        }
        Ok(true)
    }

    /// The group masks naming `old`, the labels still reading `old` and
    /// those groups' `<old> Material` layers.
    fn rename_tag_in_tree(&mut self, old: &str, new: &str) -> Result<()> {
        let old_layer = format!("{old}{MATERIAL_LAYER_SUFFIX}");
        let mut groups = BTreeSet::new();
        for node in &mut self.shader_tree.nodes {
            if let NodeKind::Group(g) = &mut node.kind
                && g.tag_type == TagType::Material
                && matches!(&g.tag, TagMask::Name(tag) if tag == old)
            {
                g.tag = TagMask::Name(new.to_owned());
                if node.name == old {
                    node.name = new.to_owned();
                }
                groups.insert(node.id);
            }
        }
        for node in &mut self.shader_tree.nodes {
            if node.parent.is_some_and(|p| groups.contains(&p))
                && matches!(node.kind, NodeKind::Material(_))
                && node.name == old_layer
            {
                node.name = format!("{new}{MATERIAL_LAYER_SUFFIX}");
                // The generated layer label must also fit the saved scene.
                node.validate()?;
            }
        }
        Ok(())
    }

    /// Every polygon tagged `old`, in every mesh. A mesh with none keeps
    /// its shared polygon list.
    fn rename_tag_on_polygons(&mut self, old: &str, new: &str) {
        for item in &mut self.items {
            if has_tag(&item.mesh.face_summary(), old) {
                rename_faces(&mut item.mesh, old, new);
            }
            // Changing sculpt levels rebuilds the polygons from this cage.
            if let Some(m) = &mut item.multires
                && has_tag(&m.base.face_summary(), old)
            {
                rename_faces(&mut m.base, old, new);
            }
        }
    }
}

fn has_tag(summary: &FaceSummary, tag: &str) -> bool {
    summary
        .materials
        .binary_search_by(|m| m.as_str().cmp(tag))
        .is_ok()
}

fn rename_faces(mesh: &mut Mesh, old: &str, new: &str) {
    for face in mesh.faces.iter_mut().filter(|f| f.material == old) {
        face.material = new.into();
        // Set Material and LXO export use the explicit polygon label.
        face.material_label = Some(new.into());
    }
}
