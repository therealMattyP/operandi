//! Where an actor's onion skins stand and what shape they have: each copy
//! is the whole document posed at its time (keys, then the rig), so a
//! moving parent outside the actor counts too (OS-09).
use super::instance_time_mesh::TimedMeshes;
use crate::actors::Actor;
use crate::anim::actors::onion::Skin;
use crate::{Mesh, Scene, Shared, subdivision};
use glam::DMat4;

/// One item of a copy.
pub struct SkinItem {
    pub item: u64,
    pub world: DMat4,
    /// Its mesh in its own space, smoothed as the 3D view shows it; `None`
    /// for an item that isn't a mesh.
    pub mesh: Option<Shared<Mesh>>,
}

/// One copy of an actor, ready to draw.
pub struct SkinShape {
    pub skin: Skin,
    pub items: Vec<SkinItem>,
}

impl Scene {
    /// The copies of `actor` that show now, with their shapes.
    pub fn onion_shapes(&self, actor: &Actor) -> Vec<SkinShape> {
        let skins = self.onion_skins(actor);
        if skins.is_empty() {
            return Vec::new();
        }
        let items = self.onion_items(actor);
        let mut timed = TimedMeshes::new(self);
        let mut out = Vec::with_capacity(skins.len());
        for skin in skins {
            let shaped = items.iter().filter_map(|&item| {
                // An instance shows its source's mesh.
                let source = self.item(item)?.instance_of.unwrap_or(item);
                let stacked = timed.mesh(source, skin.time);
                let posed = timed.posed(skin.time);
                let world = posed.world_matrix(item).ok()?;
                let shown = posed.item(item).filter(|i| i.is_mesh());
                let mesh = shown.map(|i| {
                    let mesh = stacked.as_ref().unwrap_or(&i.mesh).shared();
                    smoothed(mesh, i.subdivision.as_ref())
                });
                Some(SkinItem { item, world, mesh })
            });
            out.push(SkinShape {
                skin,
                items: shaped.collect(),
            });
        }
        out
    }
}

/// `mesh` as a 3D view fills it. A mesh that can't be smoothed keeps its
/// own polygons, as the view does.
fn smoothed(
    mesh: &Shared<Mesh>,
    settings: Option<&subdivision::SubdivisionSettings>,
) -> Shared<Mesh> {
    if !subdivision::has_smooth(mesh) {
        return mesh.clone();
    }
    let settings = settings.cloned().unwrap_or_default();
    match subdivision::display_surface(mesh, &settings) {
        Ok((surface, _)) => Shared::from(surface),
        Err(_) => mesh.clone(),
    }
}
