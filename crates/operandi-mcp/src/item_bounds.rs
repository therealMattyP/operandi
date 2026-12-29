//! World bounds per item for `scene_info`: where each item's geometry is,
//! so an agent can check a part against its layout without reading every
//! point with `mesh_get`.
//!
//! Bounds come from the scene as renders and exports read it
//! (`Purpose::Final`: Mesh Stacks, deformers and simulations applied and
//! current, references' files brought in), stopped just before Instancers
//! make their copies, so they cover the geometry the person sees. (They
//! once read `Purpose::Pick`, which keeps Base Meshes: a part made in the
//! Mesh Stack had no bounds, or its profile's.) A Reference item's bounds cover
//! everything it brings in. Each mesh's own-space box is turned into
//! world space by its corners, so the box is exact for items that are
//! only moved and scaled, and may be a little larger for rotated ones.
//! Particles, sand, snow and liquid count where the simulation has their
//! points at the current frame, not where their mesh started. A Smoke
//! Domain covers the box it simulates.
use glam::DVec3;
use operandi_core::Editor;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

/// A box from `min` to `max`, metres in world space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub min: DVec3,
    pub max: DVec3,
}

impl Bounds {
    fn of_point(p: DVec3) -> Self {
        Self { min: p, max: p }
    }
    fn add(&mut self, other: Bounds) {
        self.min = self.min.min(other.min);
        self.max = self.max.max(other.max);
    }
    /// `{"min": [x, y, z], "max": [x, y, z], "size": [x, y, z]}`.
    pub fn json(self) -> Value {
        let v = |p: DVec3| json!([p.x, p.y, p.z]);
        json!({"min": v(self.min), "max": v(self.max), "size": v(self.max - self.min)})
    }
}

/// The world bounds of every item with geometry, by document item id
/// (a reference's members count for the Reference item).
pub fn world_bounds(editor: &Editor) -> HashMap<u64, Bounds> {
    let shown = editor.before_replicators(operandi_core::evaluate::Purpose::Final);
    let scene: &operandi_core::Scene = &shown;
    let mut out: HashMap<u64, Bounds> = HashMap::new();
    for (id, shown) in editor.scene.particle_points.iter() {
        let shows = (editor.scene.items.iter()).any(|i| i.id == id && i.shows_simulated_points());
        if !shows {
            continue;
        }
        for &p in &shown.data.positions {
            let b = Bounds::of_point(p);
            out.entry(id).and_modify(|o| o.add(b)).or_insert(b);
        }
    }
    for item in &scene.items {
        let (Some(d), Ok(world)) = (item.smoke_domain(), scene.world_matrix(item.id)) else {
            continue;
        };
        let (lo, hi) = d.world_box(world);
        let b = Bounds { min: lo, max: hi };
        out.entry(item.id).and_modify(|o| o.add(b)).or_insert(b);
    }
    let simulated: HashSet<u64> = out.keys().copied().collect();
    for item in &scene.items {
        if simulated.contains(&item.id) {
            continue;
        }
        let Some(first) = item.mesh.vertices.first() else {
            continue;
        };
        let Ok(world) = scene.world_matrix(item.id) else {
            continue;
        };
        let mut local = Bounds::of_point(*first);
        for p in &item.mesh.vertices[1..] {
            local.add(Bounds::of_point(*p));
        }
        let mut b: Option<Bounds> = None;
        for corner in 0..8 {
            let pick = |bit: usize, lo: f64, hi: f64| if corner & bit == 0 { lo } else { hi };
            let p = DVec3::new(
                pick(1, local.min.x, local.max.x),
                pick(2, local.min.y, local.max.y),
                pick(4, local.min.z, local.max.z),
            );
            let w = Bounds::of_point(world.transform_point3(p));
            match &mut b {
                Some(b) => b.add(w),
                None => b = Some(w),
            }
        }
        let Some(b) = b else { continue };
        let owner = operandi_core::reference_item::member_reference(item.id).unwrap_or(item.id);
        out.entry(owner).and_modify(|o| o.add(b)).or_insert(b);
    }
    out
}
