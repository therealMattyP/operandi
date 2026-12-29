//! Material colours for polygons drawn off the graphics card (#1125).
//!
//! The projected path draws an item a primitive tool is adding to (and a
//! numeric tool's preview) on the CPU. It filled every polygon with the
//! plain fill, so a mesh's materials vanished while a primitive tool was
//! live on it and came back on the drop. `FaceLooks` gives those polygons
//! the colour the graphics card gives them (`Source::base`).
use super::{LookKey, Looked, MaterialLooks, Resident, palette};
use eframe::egui::Color32;
use operandi_core::Item;
use std::collections::HashMap;

/// Polygon colours from the current material looks, each polygon context
/// folded once per frame.
pub(crate) struct FaceLooks<'m, 'a> {
    materials: &'m MaterialLooks,
    looked: HashMap<(u64, LookKey<'a>), Looked>,
}

impl<'m, 'a> FaceLooks<'m, 'a> {
    /// Polygon `f`'s unselected colour: its material's, or the plain fill
    /// when the material keeps the defaults.
    pub(crate) fn base(&mut self, item: &'a Item, f: usize) -> Color32 {
        let face = &item.mesh.faces[f];
        let key: LookKey<'a> = (
            face.material.as_str(),
            face.part.as_deref(),
            self.materials.set_mask(&item.mesh, f),
        );
        let materials = self.materials;
        self.looked
            .entry((item.id, key))
            .or_insert_with(|| materials.look(super::shade_id(item), key.0, key.1, key.2))
            .unwrap_or_else(palette::solid)
    }
}

impl Resident {
    /// Colours for polygons the projected path draws (#1125).
    pub(crate) fn face_looks<'a>(&self) -> FaceLooks<'_, 'a> {
        FaceLooks {
            materials: &self.materials.0,
            looked: HashMap::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;
    use operandi_core::shader_tree::NodeKind;
    use operandi_core::{Mesh, Scene};

    /// A cube whose first three polygons use "Paint" (a red material) and
    /// the rest "Default".
    fn scene() -> Scene {
        let mut scene = Scene::default();
        scene.new_mesh().unwrap();
        let mut mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap();
        for face in mesh.faces.iter_mut().take(3) {
            face.material = "Paint".into();
        }
        scene.items.last_mut().unwrap().mesh = mesh.into();
        let tree = &mut scene.shader_tree;
        tree.ensure_material("Paint", &Default::default()).unwrap();
        let id = tree.material_for_tag("Paint").unwrap();
        let mut node = tree.get(id).unwrap().clone();
        let NodeKind::Material(m) = &mut node.kind else {
            panic!("material")
        };
        m.diffuse_color = [0.9, 0.1, 0.1];
        tree.replace(node).unwrap();
        scene
    }

    /// #1125: polygons drawn off the graphics card (an item a primitive
    /// tool is adding to) get the colour the card gives them, not the
    /// plain fill.
    #[test]
    fn projected_polygons_keep_their_material_colour() {
        let scene = scene();
        let mut resident = Resident::default();
        resident.sync_materials(&scene, false);
        let item = &scene.items[0];
        let expected = MaterialLooks::of(&scene)
            .look(item.id, "Paint", None, 0)
            .expect("Paint has a colour");
        let mut looks = resident.face_looks();
        assert_eq!(looks.base(item, 0), expected);
        assert_ne!(expected, palette::solid());
        // "Default" keeps the defaults: the plain fill, as on the card.
        assert_eq!(looks.base(item, 5), palette::solid());
    }
}
