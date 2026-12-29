//! Each planned material's MaterialX network (USD export, U6).
//!
//! In order of choice: its graph layer's graph (MaterialX as it is, a
//! Blender graph as the MaterialX nodes it maps to); its Material and Image
//! Map layers (MX-05) when that leaves nothing out, since it reads back as
//! the same layers; the tree surface's standard MaterialX form with the
//! group's free nodes (stage 3, node editing); else MX-05 anyway.
use crate::plan::Plan;
use operandi_core::Scene;
use operandi_core::material::DEFAULT_MATERIAL;
use operandi_core::materialx::baked::{self, BakeOptions, Needs};
use operandi_core::materialx::network::Network;
use operandi_core::shader_eval::Principled;
use std::borrow::Cow;

/// Fills in `plan.materials`' networks. `surfaces` and `items` are, per
/// material, its surface and the item whose own pictures it needs.
pub(crate) fn add(plan: &mut Plan, scene: &Scene, surfaces: &[Principled], items: &[Option<u64>]) {
    let mut short = Shortfalls::default();
    for ((m, surface), item) in plan.materials.iter_mut().zip(surfaces).zip(items) {
        let tag = match m.tag.as_str() {
            "" => DEFAULT_MATERIAL,
            tag => tag,
        };
        let ready = Ready::new(scene, surface, *item);
        m.mtlx = network(&ready, tag, &m.name, &mut short);
        for image in ready.images {
            if !plan.baked.iter().any(|i| i.id == image.id) {
                plan.baked.push(image);
            }
        }
    }
    plan.notes.extend(short.into_lines());
}

/// A surface with what MaterialX has no node for in pictures.
struct Ready<'a> {
    /// With the pictures in its images.
    scene: Cow<'a, Scene>,
    surface: Cow<'a, Principled>,
    images: Vec<operandi_core::backdrop::SceneImage>,
    notes: Vec<String>,
}

impl<'a> Ready<'a> {
    fn new(scene: &'a Scene, surface: &'a Principled, item: Option<u64>) -> Self {
        if baked::needs(surface) == Needs::Nothing {
            return Self {
                scene: Cow::Borrowed(scene),
                surface: Cow::Borrowed(surface),
                images: Vec::new(),
                notes: Vec::new(),
            };
        }
        let options = BakeOptions::new(baked::shared_folder());
        let baked = baked::bake(scene, item, surface, &options);
        let mut with_pictures = scene.clone();
        baked.add_images(&mut with_pictures);
        Self {
            scene: Cow::Owned(with_pictures),
            surface: Cow::Owned(baked.surface),
            images: baked.images,
            notes: baked.notes,
        }
    }
}

/// The network of material `name`, bound to polygon tag `tag`.
fn network(ready: &Ready, tag: &str, name: &str, short: &mut Shortfalls) -> Option<Network> {
    let (scene, surface) = (&*ready.scene, &*ready.surface);
    let free =
        crate::materialx_out::group_for(scene, tag).and_then(|g| scene.shader_tree.group_nodes(g));
    let mut with_notes = |(net, mut left_out): (Network, Vec<String>)| {
        left_out.extend(ready.notes.iter().cloned());
        if !left_out.is_empty() {
            let line = format!("{name} ({})", left_out.join(", "));
            short.partial.push(line);
        }
        Some(net)
    };
    match crate::cycles_mtlx::graph_or_mix(scene, tag, Some(surface), name, free) {
        Ok(Some(found)) => return with_notes(found),
        Ok(None) => {}
        Err(e) => {
            short.missing.push(format!("{name} ({e})"));
            return None;
        }
    }
    let tree = || crate::materialx_out::tree_network(scene, surface, name, free);
    let (simple, losses) = match crate::materialx_out::network(scene, tag) {
        Ok(found) => found?,
        // A group without a Material layer still has a surface.
        Err(e) => {
            return match tree() {
                Ok(found) => with_notes(found),
                Err(_) => {
                    short.missing.push(format!("{name} ({e})"));
                    None
                }
            };
        }
    };
    if losses.is_empty() {
        return Some(simple);
    }
    match tree() {
        Ok(found) => with_notes(found),
        Err(why) => {
            short.simplified.push(format!("{name} ({why})"));
            Some(simple)
        }
    }
}

/// Materials whose network isn't the whole of them, with why.
#[derive(Default)]
struct Shortfalls {
    missing: Vec<String>,
    simplified: Vec<String>,
    partial: Vec<String>,
}

impl Shortfalls {
    fn into_lines(self) -> impl Iterator<Item = String> {
        [
            (
                "MaterialX networks left out (Preview Surface only)",
                self.missing.join(", "),
            ),
            (
                "MaterialX networks with the materials' constants and images only",
                self.simplified.join(", "),
            ),
            (
                "MaterialX networks without some parts",
                self.partial.join("; "),
            ),
        ]
        .into_iter()
        .filter(|(_, materials)| !materials.is_empty())
        .map(|(what, materials)| format!("{what}: {materials}"))
    }
}
