//! Baked pictures for a snapshot's materials: what standard MaterialX has no
//! node for (`operandi_core::materialx::baked`).
//!
//! Baking takes seconds, so `snapshot::prepare`, which runs where the scene
//! is, only lists what it needs ([`Unbaked`]). A render bakes it on its own
//! thread; a live view takes what is on disk and has the rest baked while it
//! draws on ([`super::live_snapshots`]).
use super::snapshot::{same_geometry, same_surface};
use super::{RenderMesh, snapshot_network};
use operandi_core::materialx::baked::{self, BakeOptions, Needs};
use operandi_core::render_snapshot::{ImageFile, Snapshot};
use operandi_core::scene::Scene;
use operandi_core::shader_eval::Principled;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// The most the pictures kept for later renders may take on disk.
const MOST_BYTES: u64 = 2 << 30;

/// One material of a snapshot.
pub(super) struct Surface {
    pub principled: Option<Arc<Principled>>,
    needs: Needs,
    /// The first mesh with it.
    mesh: usize,
}

impl Surface {
    /// What to bake for material `k`, which this is.
    pub fn to_bake(&self, k: usize, meshes: &[RenderMesh]) -> Option<ToBake> {
        let mesh = &meshes[self.mesh];
        Some(ToBake {
            material: k,
            name: match mesh.material_name.as_str() {
                "" => format!("m{k}"),
                name => name.to_owned(),
            },
            item: match self.needs {
                Needs::Nothing => return None,
                Needs::Picture => None,
                Needs::PicturePerItem => Some(mesh.item_id),
            },
            surface: self.principled.clone()?,
        })
    }
}

/// The distinct materials of a render's meshes.
#[derive(Default)]
pub(super) struct Surfaces {
    pub surfaces: Vec<Surface>,
    /// Per mesh, its index in `surfaces`.
    pub of_mesh: Vec<usize>,
}

impl Surfaces {
    pub fn of(meshes: &[RenderMesh]) -> Self {
        let mut all = Self::default();
        for (n, m) in meshes.iter().enumerate() {
            let known = all.surfaces.iter().position(|s| {
                same_surface(&s.principled, &m.principled)
                    && (s.needs != Needs::PicturePerItem || share_pictures(&meshes[s.mesh], m))
            });
            let k = known.unwrap_or_else(|| {
                all.surfaces.push(Surface {
                    needs: m.principled.as_deref().map_or(Needs::Nothing, baked::needs),
                    principled: m.principled.clone(),
                    mesh: n,
                });
                all.surfaces.len() - 1
            });
            all.of_mesh.push(k);
        }
        all
    }
}

/// Whether two meshes with one surface get one set of pictures: the parts of
/// one item, and Replicator copies, which have the first copy's (thousands
/// may stand in a scene, and one geometry has one material).
fn share_pictures(a: &RenderMesh, b: &RenderMesh) -> bool {
    a.item_id == b.item_id
        || (a.transform.is_some() && b.transform.is_some() && same_geometry(a, b))
}

/// A material that needs pictures.
#[derive(Clone, Debug)]
pub(super) struct ToBake {
    /// Its index in the snapshot's.
    material: usize,
    name: String,
    item: Option<u64>,
    surface: Arc<Principled>,
}

/// The pictures a snapshot's materials need, and the scene to bake them in.
#[derive(Clone, Debug)]
pub struct Unbaked {
    scene: Arc<Scene>,
    materials: Vec<ToBake>,
}

impl Unbaked {
    pub(super) fn new(scene: &Scene, materials: Vec<ToBake>) -> Option<Self> {
        (!materials.is_empty()).then(|| Self {
            scene: Arc::new(scene.clone()),
            materials,
        })
    }

    /// Bakes everything and puts it in `snapshot`.
    pub(super) fn bake_into(&self, snapshot: &mut Snapshot) {
        for m in &self.materials {
            self.fill(m, false, snapshot);
        }
        baked::tidy(&baked::shared_folder(), MOST_BYTES);
    }

    /// Puts the pictures that are on disk in `snapshot`; what is left to
    /// bake, if anything.
    pub(super) fn use_baked(mut self, snapshot: &mut Snapshot) -> Option<Self> {
        let mut materials = std::mem::take(&mut self.materials);
        materials.retain(|m| self.fill(m, true, snapshot) > 0);
        self.materials = materials;
        (!self.materials.is_empty()).then_some(self)
    }

    /// Bakes the pictures to disk, for the next snapshot to find; stops
    /// between two materials once `stop` is set.
    pub fn bake(&self, stop: &AtomicBool) {
        for m in &self.materials {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            baked::bake(&self.scene, m.item, &m.surface, &options(false));
        }
        baked::tidy(&baked::shared_folder(), MOST_BYTES);
    }

    /// Material `m`'s network with its pictures; how many of them are
    /// missing (none unless `cached_only`).
    fn fill(&self, m: &ToBake, cached_only: bool, snapshot: &mut Snapshot) -> usize {
        let baked = baked::bake(&self.scene, m.item, &m.surface, &options(cached_only));
        let mut scene = Scene::clone(&self.scene);
        baked.add_images(&mut scene);
        // Without a network the material keeps the one it was prepared with.
        if let Ok(standard) = snapshot_network::standard(&scene, &baked.surface, &m.name) {
            let material = &mut snapshot.materials[m.material];
            material.network = Some(standard.network);
            material.network_notes = standard.left_out;
            material.network_notes.extend(baked.notes);
            for i in &baked.images {
                if !snapshot.images.iter().any(|known| known.path == i.path) {
                    let file = ImageFile::of(&i.path, i.width, i.height);
                    snapshot.images.push(file);
                }
            }
        }
        baked.waiting
    }
}

fn options(cached_only: bool) -> BakeOptions {
    let mut options = BakeOptions::new(baked::shared_folder());
    options.cached_only = cached_only;
    if cfg!(test) {
        // Unoptimised test builds bake slowly, and the bake's own tests
        // check how fine it is.
        (options.size, options.rays) = (128, 16);
    }
    options
}
