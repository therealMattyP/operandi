//! Pictures for what standard MaterialX has no node for.
//!
//! [`bake`] takes an evaluated surface and gives it back with these parts
//! replaced by picture lookups, ready for `tree_standard`:
//!
//! - Gabor Noise: a repeating tile in the pattern's own plane ([`gabor`]).
//!   It needs no mesh and no UVs.
//! - Occlusion round the normal, up or down the slope: traced for one item,
//!   where it stands in the scene, into its UVs ([`occlusion`]).
//! - Stitch Holes: that item's dots, into its UVs ([`dots`]).
//!
//! What can't be baked stays as it is, with a note saying why, for the
//! caller's own fallback.
//!
//! # Using it
//!
//! ```ignore
//! let baked = baked::bake(&scene, Some(item), &surface, &options);
//! let mut with_pictures = scene.clone();
//! baked.add_images(&mut with_pictures);
//! tree_standard::document(&baked.surface, &with_pictures, name)
//! ```
//!
//! The surface names its new pictures by id, and the writers look those up
//! in `Scene::images`, so add them to a copy of the scene, never to the
//! user's own. An id comes from what is in the picture: the pictures of
//! many surfaces can go into one copy, and equal ones are one picture.
//!
//! Give the scene as it renders (evaluated: deformers and Instancer copies
//! in place), and bake once per item, not once per material: two items
//! with one material are darkened by different things.
//!
//! # The files
//!
//! A picture is a 16-bit grey PNG of plain numbers, named by a hash of all
//! that is in it (shapes, places, UVs, settings). The same inputs find the
//! file and don't bake again; other inputs make a new one. [`tidy`] removes
//! the oldest ones of a folder that has grown big.
use crate::shader_eval::{Expr, ImageLookup, Principled};
use crate::shader_tree::Filtering;
use crate::texture_locator::Tiling;
use crate::{Scene, backdrop::SceneImage};
use std::path::PathBuf;

mod dots;
mod gabor;
mod geometry;
mod occlusion;
mod store;

use geometry::{Geometry, Target};
pub use store::tidy;
use store::{Digest, Store};

/// Pixels a side unless told otherwise.
pub const DEFAULT_SIZE: u32 = 1024;
/// Occlusion rays per pixel unless told otherwise: noise of about one part
/// in a hundred where half the rays are stopped (spread rays; measured by
/// `occlusion_noise_is_small_at_the_default_rays`).
pub const DEFAULT_RAYS: u32 = 64;
/// The most rays a pixel takes, as many as an Occlusion texture may ask for.
pub const MAX_RAYS: u32 = 1024;
/// Pixels of padding round each UV island, as the other bakes have.
const PADDING: u32 = 16;

/// How [`bake`] makes its pictures.
#[derive(Clone, Debug, PartialEq)]
pub struct BakeOptions {
    /// Where the pictures go. Made when the first is written.
    pub folder: PathBuf,
    /// Pixels a side (kept within what other bakes take). Gabor tiles grow
    /// past it where their lines need more.
    pub size: u32,
    /// Occlusion rays per pixel, 1 to [`MAX_RAYS`]. A render takes the
    /// layer's own number at every hit and averages many; a picture is
    /// that average, so it has one number for all.
    pub rays: u32,
    /// Only use pictures already on disk, and never bake: for a live
    /// preview. The missing ones are counted in [`BakedSurface::waiting`].
    pub cached_only: bool,
}

impl BakeOptions {
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self {
            folder: folder.into(),
            size: DEFAULT_SIZE,
            rays: DEFAULT_RAYS,
            cached_only: false,
        }
    }
}

/// What [`bake`] gives back.
#[derive(Clone, Debug, PartialEq)]
pub struct BakedSurface {
    /// The surface with its pictures in place; equal to the one given when
    /// there was nothing to bake.
    pub surface: Principled,
    /// The pictures it reads, new or found on disk.
    pub images: Vec<SceneImage>,
    /// What stayed unbaked and why, and what the pictures can't show, each
    /// once.
    pub notes: Vec<String>,
    /// Pictures `cached_only` left out: a bake without it makes them.
    pub waiting: usize,
}

impl BakedSurface {
    /// Adds the pictures to `scene` (a copy for writing out, never the
    /// user's own scene), each once.
    pub fn add_images(&self, scene: &mut Scene) {
        for image in &self.images {
            if !scene.images.iter().any(|i| i.id == image.id) {
                scene.images.push(image.clone());
            }
        }
    }
}

/// `p` with what standard MaterialX has no node for baked to pictures; see
/// the module's notes. `item` is the mesh item whose polygons have this
/// surface; without one only Gabor Noise is baked.
pub fn bake(
    scene: &Scene,
    item: Option<u64>,
    p: &Principled,
    options: &BakeOptions,
) -> BakedSurface {
    let mut baker = Baker {
        scene,
        store: Store::new(scene, options),
        geometry: Geometry::new(scene, item, p),
        uv_map: first_named_uv_map(p),
        done: Vec::new(),
        notes: Vec::new(),
    };
    // The renderer moves the surface before there is anything for rays to
    // hit, so occlusion reads open there (kernel/svm/ao.h: no BVH yet).
    let open = |e: &Expr| matches!(e, Expr::Occlusion { .. }).then(|| Expr::scalar(1.));
    let mut p = p.clone();
    p.displacement = p.displacement.map(|e| e.map(&mut { open }));
    let surface = p.map_values(&mut |e| baker.value(e));
    // Cycles works out a bump's slope from heights a little apart, but its
    // occlusion node gives all of them the point's own value.
    let in_bump = |p: &Principled| p.bump.as_ref().is_some_and(occludes);
    if in_bump(&p) && !in_bump(&surface) {
        baker.note("an Occlusion layer in the bump shows as relief there, unlike in Cycles");
    }
    BakedSurface {
        surface,
        images: baker.store.images,
        notes: baker.notes,
        waiting: baker.store.waiting,
    }
}

/// What [`bake`] would find to do in a surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Needs {
    Nothing,
    /// One picture for every item.
    Picture,
    /// Pictures of each item's own.
    PicturePerItem,
}

/// What `p` has to be baked, without baking it.
pub fn needs(p: &Principled) -> Needs {
    let mut found = Needs::Nothing;
    p.map_values(&mut |e| {
        e.map(&mut |x| {
            match x {
                Expr::Occlusion { .. } | Expr::Dots { .. } => found = Needs::PicturePerItem,
                Expr::Pattern(l) if is_gabor(l) && found == Needs::Nothing => {
                    found = Needs::Picture;
                }
                _ => {}
            }
            None
        })
    });
    found
}

/// Where pictures only a renderer reads go: a folder of this computer's
/// temporary ones, shared by all renders so they find each other's.
pub fn shared_folder() -> PathBuf {
    std::env::temp_dir().join("operandi-baked-pictures")
}

fn is_gabor(l: &crate::shader_eval::PatternLookup) -> bool {
    matches!(l.pattern, crate::procedural::Pattern::Gabor { .. })
}

/// Whether `e` reads occlusion that can be baked.
fn occludes(e: &Expr) -> bool {
    let mut found = false;
    e.map(&mut |x| {
        found |= matches!(x, Expr::Occlusion { .. });
        None
    });
    found
}

/// The named UV map the renderer gives a mesh for this surface: the first
/// it reads (`RenderShader::uv_map`). A render carries one map per mesh, so
/// the pictures go into the one the surface's own read; `None` is the
/// mesh's usual map.
fn first_named_uv_map(p: &Principled) -> Option<String> {
    let mut found = None;
    p.map_values(&mut |e| {
        e.map(&mut |x| {
            if let Expr::MeshUv { map: Some(m), .. } = x {
                found.get_or_insert_with(|| m.clone());
            }
            None
        })
    });
    found
}

/// Why a part stays unbaked, as a note for the user.
type Unbaked = String;

/// One surface being baked.
struct Baker<'a> {
    scene: &'a Scene,
    store: Store<'a>,
    geometry: Geometry<'a>,
    uv_map: Option<String>,
    /// Parts met already and what they became: a blend reads a layer's
    /// value and its mask from one part.
    done: Vec<(Expr, Option<Expr>)>,
    notes: Vec<String>,
}

impl Baker<'_> {
    fn note(&mut self, text: impl Into<String>) {
        let text = text.into();
        if !self.notes.contains(&text) {
            self.notes.push(text);
        }
    }

    /// `e` with every part that can be baked replaced.
    fn value(&mut self, e: &Expr) -> Expr {
        e.map(&mut |part| self.part(part))
    }

    /// What `part` becomes; `None` leaves it and looks inside it.
    fn part(&mut self, part: &Expr) -> Option<Expr> {
        let bakes = match part {
            Expr::Pattern(l) => is_gabor(l),
            Expr::Occlusion { .. } | Expr::Dots { .. } => true,
            _ => false,
        };
        if !bakes {
            return None;
        }
        if let Some((_, known)) = self.done.iter().find(|(e, _)| e == part) {
            return known.clone();
        }
        let baked = match part {
            Expr::Pattern(l) => self.gabor(l),
            Expr::Dots { of, field } => self.dots(of, field),
            _ => self.occlusion(part),
        };
        let new = baked.unwrap_or_else(|why| {
            self.note(why);
            None
        });
        self.done.push((part.clone(), new.clone()));
        new
    }

    /// The item's polygons to bake into, or why there are none.
    fn target(&mut self) -> Result<std::rc::Rc<Target>, Unbaked> {
        self.geometry.target(self.uv_map.as_deref())
    }

    /// Picture `id`, baked into the target's UVs, as a number.
    fn in_uvs(&self, id: u64) -> Expr {
        let uv = Expr::mesh_uv(self.uv_map.clone(), [1., 1.], 0.);
        number(id, uv, Tiling::Edge)
    }
}

/// Picture `id` read at `vector`, as a number: its first channel, so a
/// renderer that puts a grey picture in red alone gives the same as one
/// that spreads it over all three.
fn number(id: u64, vector: Expr, extension: Tiling) -> Expr {
    let lookup = ImageLookup {
        image: id,
        filtering: Filtering::Bilinear,
        vector,
        extension,
    };
    Expr::channel(Expr::ImageColor(Box::new(lookup)), 0)
}

#[cfg(test)]
#[path = "baked/tests.rs"]
mod tests;
