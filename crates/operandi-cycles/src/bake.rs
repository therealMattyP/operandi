//! Texture bakes through Cycles: meshes' render, laid out in one of their
//! UV maps instead of seen through the camera. The scene lights it as in
//! any render, and every pass and material value a Render Output reads
//! comes back in the same [`Image`], so `output_pictures` turns a bake into
//! output pictures exactly as it does a render.
//!
//! A bake shows its targets' own surface, or the surface of other meshes
//! near it (`BakeSetup::sources`): a detailed mesh onto a simple one.
//!
//! Cycles bakes one of its objects at a time, and an item is one object per
//! shader tree surface, so [`bake`] runs one render per object that shows
//! and puts their pixels together. It also stops at a pixel once it has
//! written a normal or a position, so those two passes get renders of their
//! own.
//!
//! What a bake can't show: cut-out transparency (Cycles bakes the surface
//! itself), the Background pass, motion blur, and displacement finer than
//! the mesh (a baked mesh isn't diced).
use crate::{Image, Pass, RenderControl, RenderMesh, Session, Settings};
use glam::{DVec2, Vec3};
use operandi_core::Result;
use operandi_core::scene::Scene;
use std::sync::Arc;

pub mod displacement;
mod points;
pub mod tangents;
pub use points::{BakeFaces, BakePoints, TargetTriangle};
use points::{Point, bake_points};

/// The first UDIM tile: U and V 0 to 1.
pub const FIRST_TILE: u32 = 1001;
/// UDIM tiles run ten across before the next row up.
const TILES_ACROSS: u32 = 10;

/// The denoiser mixes a pixel with the ones around it, so a denoised bake
/// renders each surface this many pixels past its edge. Otherwise the empty
/// pixels there darken the edge, which shows as a seam.
const DENOISE_MARGIN: u32 = 16;

/// What a bake goes into, and what it shows there.
#[derive(Clone, Debug, PartialEq)]
pub struct BakeSetup {
    /// The UV map baked into.
    pub uv_map: String,
    /// The mesh items baked into, all into one picture. One without the map
    /// adds nothing.
    pub targets: Vec<u64>,
    /// The UDIM tile the picture covers.
    pub tile: u32,
    /// `None` bakes the targets' own surface.
    pub sources: Option<BakeSources>,
    /// Only the Normal and Position passes are wanted: the lit picture, the
    /// slow part, is left black.
    pub geometry_only: bool,
}

/// The meshes whose look a bake takes, and how far from the targets.
#[derive(Clone, Debug, PartialEq)]
pub struct BakeSources {
    pub items: Vec<u64>,
    /// The reach on both sides of the target, in world units.
    pub distance: f64,
    /// A morph map of the targets that sets the reach instead: as far as it
    /// moves the surface, on both sides. A target without the map uses
    /// `distance`.
    pub cage: Option<String>,
}

impl BakeSetup {
    /// The UV at the bottom left of the picture.
    fn tile_corner(&self) -> DVec2 {
        let tile = self.tile.saturating_sub(FIRST_TILE);
        DVec2::new((tile % TILES_ACROSS).into(), (tile / TILES_ACROSS).into())
    }

    pub(crate) fn cage(&self) -> Option<&str> {
        self.sources.as_ref()?.cage.as_deref()
    }

    /// Where polygon `index`'s triangles `tris` lie in the baked UV map,
    /// with the cage's `reach` at each corner.
    pub(crate) fn triangles(
        &self,
        mesh: &operandi_core::Mesh,
        index: usize,
        tris: &[[usize; 3]],
        reach: impl Fn(usize) -> Option<Vec3>,
    ) -> Vec<Option<TargetTriangle>> {
        let map = mesh.uv_maps.get(&self.uv_map).and_then(|m| m.get(index));
        let uv = |corner: usize| map?.get(corner).copied().flatten();
        let whole = |t: &[usize; 3]| {
            Some(TargetTriangle {
                uvs: [uv(t[0])?, uv(t[1])?, uv(t[2])?],
                reach: reach(t[0])
                    .zip(reach(t[1]))
                    .zip(reach(t[2]))
                    .map(|((a, b), c)| [a, b, c]),
            })
        };
        tris.iter().map(whole).collect()
    }
}

/// The meshes a bake reads.
pub struct BakeMeshes {
    /// What Cycles renders: the scene, or with sources only them and the
    /// scene's lights, so that neither the targets nor other meshes shade
    /// what is baked.
    pub rendered: Vec<RenderMesh>,
    /// With sources: the targets, which only say where to look.
    pub(crate) targets: Vec<RenderMesh>,
}

/// The meshes a bake of `setup` reads from `scene`. What the scene hides
/// from renders is left out, targets and sources too.
pub fn bake_meshes(scene: &Scene, setup: &BakeSetup) -> Result<BakeMeshes> {
    let all = crate::scene_meshes_of(scene, true, true, None, Some(setup), None)?;
    let Some(sources) = &setup.sources else {
        return Ok(BakeMeshes {
            rendered: all,
            targets: Vec::new(),
        });
    };
    let targets = all
        .iter()
        .filter(|m| !m.bake.targets.is_empty())
        .cloned()
        .collect();
    let is_mesh = |id| scene.item(id).is_some_and(|i| i.is_mesh());
    let rendered = all
        .into_iter()
        .filter(|m| sources.items.contains(&m.item_id) || !is_mesh(m.item_id))
        .collect();
    Ok(BakeMeshes { rendered, targets })
}

/// The renders a bake of `settings` takes: everything Cycles can write
/// together first, then a normal and a position each on their own.
///
/// With `geometry_only` the first one is left out.
fn bake_steps(settings: &Settings, geometry_only: bool) -> Vec<Settings> {
    let alone = |p: &Pass| matches!(p, Pass::Normal | Pass::Position);
    let mut main = settings.clone();
    main.region = None;
    main.motion = None;
    // Pixels without a surface keep alpha 0.
    main.transparent = true;
    // The background is not on the baked surface, and asking for it makes
    // Cycles bake the world instead.
    main.passes.retain(|p| !alone(p) && *p != Pass::Background);
    let single = settings.passes.iter().filter(|p| alone(p)).map(|&pass| {
        let mut s = main.clone();
        s.passes = vec![pass];
        s.values.clear();
        s.light_groups.clear();
        s.denoise = false;
        // Adaptive sampling watches the picture, which stays black here.
        s.adaptive_threshold = 0.0;
        if pass == Pass::Position {
            // A bake adds up the position of every sample instead of
            // keeping the first one's, so take one.
            s.samples = 1;
        }
        s
    });
    let single: Vec<Settings> = single.collect();
    let lit = (!geometry_only).then_some(main);
    lit.into_iter().chain(single).collect()
}

/// A finished bake.
#[derive(Debug)]
pub struct Baked {
    /// The picture and its passes, as a render gives them.
    pub image: Image,
    /// Per pixel: a polygon covers it. The rest is black with alpha 0, for
    /// the caller to pad (`operandi_core::bake::padding`).
    pub covered: Vec<bool>,
}

/// Bakes `setup` at `settings`' size, with its passes, values and light
/// groups; `meshes` are [`bake_meshes`]'s. Nothing to show is no error: the
/// picture stays empty. The settings' camera still matters: screen- and
/// distance-based shading reads it. Blocks until done; `control` steers
/// every render of it, and the settings' time limit applies to each.
pub fn bake(
    session: &mut Session,
    meshes: &BakeMeshes,
    setup: &BakeSetup,
    settings: &Settings,
    control: &RenderControl,
) -> Result<Baked> {
    let (width, height) = (settings.width, settings.height);
    let points = bake_points(meshes, setup, width, height);
    let mut shown: Vec<u32> = points.iter().flatten().map(|p| p.mesh).collect();
    shown.sort_unstable();
    shown.dedup();
    let mut whole: Option<Image> = None;
    for step in bake_steps(settings, setup.geometry_only) {
        let mut step_image = empty_image(&step);
        for &mesh in &shown {
            let mut s = step.clone();
            let mine = BakePoints::of_mesh(&points, mesh);
            s.bake = Some(Arc::new(match step.passes[..] {
                // A bake adds up every sample's position; at one sample,
                // taken at the pixel's centre, that is the position.
                [Pass::Position] => mine.centred(),
                _ if step.denoise => mine.padded(width, height, DENOISE_MARGIN),
                _ => mine,
            }));
            let image = session.render(&meshes.rendered, &s, None, control)?;
            add_piece(&mut step_image, image, &points, mesh);
        }
        turn_normals_from_behind(&mut step_image, &points);
        match &mut whole {
            None => whole = Some(step_image),
            Some(all) => all.passes.extend(step_image.passes),
        }
    }
    let mut image = whole.ok_or("Nothing was baked")?;
    // In the order asked for, as a render gives them.
    let order = |p: Pass| settings.passes.iter().position(|q| *q == p);
    image.passes.sort_by_key(|(p, _)| order(*p));
    let covered = points.iter().map(Option::is_some).collect();
    Ok(Baked { image, covered })
}

/// Every picture of `image`, in a fixed order.
fn pictures(image: &mut Image) -> impl Iterator<Item = &mut Vec<f32>> {
    std::iter::once(&mut image.rgba)
        .chain(image.passes.iter_mut().map(|(_, p)| p))
        .chain(image.values.iter_mut().map(|(_, p)| p))
        .chain(image.light_groups.iter_mut().map(|(_, p)| p))
}

/// An empty picture for each one a render with `settings` makes.
fn empty_image(settings: &Settings) -> Image {
    let empty = || vec![0.0; settings.width as usize * settings.height as usize * 4];
    let groups = settings.light_groups.iter();
    Image {
        width: settings.width,
        height: settings.height,
        rgba: empty(),
        device: String::new(),
        used_gpu: false,
        denoised: false,
        samples: 0,
        light_groups: groups.map(|g| (g.clone(), empty())).collect(),
        passes: settings.passes.iter().map(|&p| (p, empty())).collect(),
        values: settings.values.iter().map(|&v| (v, empty())).collect(),
        cryptomatte_manifests: Vec::new(),
    }
}

/// Moves the pixels that show `mesh` from its render `piece` into `all`,
/// and how it was rendered. Only those pixels: the denoiser spreads a
/// little past the surface's edge.
fn add_piece(all: &mut Image, mut piece: Image, points: &[Option<Point>], mesh: u32) {
    for (to, from) in pictures(all).zip(pictures(&mut piece)) {
        let pixels = to.as_chunks_mut::<4>().0.iter_mut();
        for ((to, from), point) in pixels.zip(from.as_chunks::<4>().0).zip(points) {
            if point.is_some_and(|p| p.mesh == mesh) {
                *to = *from;
            }
        }
    }
    all.device = piece.device;
    all.used_gpu = piece.used_gpu;
    all.denoised = piece.denoised;
    all.samples = piece.samples;
    all.cryptomatte_manifests = piece.cryptomatte_manifests;
}

/// Turns the normals of surfaces seen from behind (a double-sided source)
/// round: they are baked as if the surface faced the target.
fn turn_normals_from_behind(image: &mut Image, points: &[Option<Point>]) {
    let normals = image.passes.iter_mut().filter(|(p, _)| *p == Pass::Normal);
    for (_, picture) in normals {
        let pixels = picture.as_chunks_mut::<4>().0.iter_mut();
        for (pixel, point) in pixels.zip(points) {
            if point.is_some_and(|p| p.behind) {
                pixel[..3].iter_mut().for_each(|v| *v = -*v);
            }
        }
    }
}

#[cfg(feature = "cycles")]
pub(crate) mod ffi {
    use super::BakePoints;

    /// `OcBake` in operandi_cycles.h. Borrows from the `BakePoints` it is
    /// made of.
    #[repr(C)]
    pub(crate) struct OcBake {
        mesh: u32,
        triangles: *const i32,
        weights: *const f32,
        spread: *const f32,
    }

    impl OcBake {
        pub(crate) fn new(points: Option<&BakePoints>) -> Self {
            use std::ptr::null;
            Self {
                mesh: points.map_or(0, |p| p.mesh),
                triangles: points.map_or(null(), |p| p.triangles.as_ptr()),
                weights: points.map_or(null(), |p| p.weights.as_ptr().cast()),
                spread: points.map_or(null(), |p| p.spread.as_ptr().cast()),
            }
        }
    }
}

#[cfg(test)]
#[path = "bake_tests.rs"]
mod tests;
