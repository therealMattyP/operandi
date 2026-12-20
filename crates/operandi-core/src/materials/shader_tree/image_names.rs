//! Image layer names and the name-to-Effect rules (spec MIT, issue #1743).
//!
//! - An image layer is named after its image: `<image name> (Image)`
//!   (MIT-09), with the usual number when that is taken (MIT-10). Its
//!   locator is `<layer name> (Texture)` (MIT-11).
//! - Files dropped in the Shader Tree or on a surface are named the same
//!   way (Jason 2026-12-19: drops keep the image's name).
//! - The name follows the image until the user renames the layer
//!   (MIT-12): picking another image renames a layer whose name is still
//!   the one made for it.
//! - A layer that gets a name holding a known map word takes that map's
//!   Effect (MIT-19..26): `brick_Normal (Image)` becomes Normal and its
//!   image reads as plain numbers. Preference: "Set Effect from Image
//!   Name" (`UserDefaults::image_name_effects`, on by default as in the
//!   reference, MIT-19/20).
use super::*;
use crate::backdrop::ImageColorspace;

/// What every image layer's automatic name ends with (MIT-09).
const IMAGE_SUFFIX: &str = " (Image)";
/// What a locator's automatic name ends with (MIT-11).
const LOCATOR_SUFFIX: &str = " (Texture)";
/// The image part of a layer that shows no image (MIT-42).
const NO_IMAGE: &str = "(none)";

/// The automatic name of an image layer showing `image` (MIT-09).
pub fn image_layer_name(image: &str) -> String {
    format!("{image}{IMAGE_SUFFIX}")
}

/// One map word rule (MIT-22): its search words, the Effect it sets,
/// whether the image then reads as plain numbers ("none" colour space)
/// and whether the layer is inverted.
struct MapWord {
    words: &'static [&'static str],
    effect: TextureEffect,
    data: bool,
    invert: bool,
}

/// MIT-22's enabled definitions, in the reference's order. The first
/// rule that matches wins (one measured case, MIT-27; O-8 still open).
const MAP_WORDS: &[MapWord] = {
    use TextureEffect::*;
    const fn rule(
        words: &'static [&'static str],
        effect: TextureEffect,
        data: bool,
        invert: bool,
    ) -> MapWord {
        MapWord {
            words,
            effect,
            data,
            invert,
        }
    }
    &[
        rule(
            &["albedo", "basecolor", "diffuse", "col"],
            DiffuseColor,
            false,
            false,
        ),
        rule(&["bump"], Bump, true, false),
        rule(&["displacement", "disp"], Displacement, true, false),
        rule(&["normal", "nrm"], Normal, true, false),
        rule(&["specular"], SpecularAmount, true, false),
        rule(&["roughness", "rgh"], Roughness, true, false),
        rule(&["ao", "cavity"], DiffuseAmount, true, false),
        rule(&["metalness"], Metallic, true, false),
        rule(&["grp", "grpmask", "mask"], GroupMask, true, false),
        rule(&["opacity"], Stencil, true, true),
        rule(&["translucency"], SubsurfaceColor, false, false),
        rule(&["gloss"], Roughness, true, true),
    ]
};

/// What a matching name sets on a layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NameEffect {
    pub effect: TextureEffect,
    /// The image reads as plain numbers (colour space "none"); colour
    /// maps leave their image's colour space alone (MIT-26).
    pub data: bool,
    pub invert: bool,
}

/// The map a layer name asks for, if any (MIT-23/24): a search word,
/// any case, anywhere after the name's first `_`, `-` or space. It may be
/// part of a longer word (`brick_normalmap`).
pub fn effect_for_name(name: &str) -> Option<NameEffect> {
    let first = name.find(['_', '-', ' '])?;
    let tail = name[first + 1..].to_lowercase();
    MAP_WORDS
        .iter()
        .find(|rule| rule.words.iter().any(|w| tail.contains(w)))
        .map(|rule| NameEffect {
            effect: rule.effect,
            data: rule.data,
            invert: rule.invert,
        })
}

/// True when `name` is `base` or `base` with a duplicate number.
fn is_numbered(name: &str, base: &str) -> bool {
    name == base
        || crate::user_defaults::index_style()
            .number(base, name)
            .is_some()
}

/// Whether `name` is still a name made for an image layer showing `image`
/// (or no image yet): the layer was not renamed by hand (MIT-12).
fn is_automatic(name: &str, image: Option<&str>) -> bool {
    let made = image.map_or_else(|| image_layer_name(NO_IMAGE), image_layer_name);
    is_numbered(name, &made) || (image.is_none() && is_numbered(name, NewLayer::ImageMap.label()))
}

impl crate::Scene {
    /// The name of scene image `id`.
    fn image_name(&self, id: Option<u64>) -> Option<String> {
        let id = id?;
        self.images
            .iter()
            .find(|i| i.id == id)
            .map(|i| i.name.clone())
    }

    /// MIT-12: after layer `node`'s image changed from `old` (an image id),
    /// a layer still carrying its automatic name takes the new image's,
    /// and so does its locator while that still carries the layer's.
    pub(crate) fn follow_image_name(&mut self, node: NodeId, old: Option<u64>) {
        let Some(layer) = self.shader_tree.get(node) else {
            return;
        };
        let old_name = self.image_name(old);
        if !is_automatic(&layer.name, old_name.as_deref()) {
            return;
        }
        let new_image = self.image_name(self.shader_tree.layer_image(node));
        let base = image_layer_name(new_image.as_deref().unwrap_or(NO_IMAGE));
        let previous = layer.name.clone();
        if is_numbered(&previous, &base) {
            return;
        }
        let name = self.shader_tree.unique_name(&base);
        if let Some(i) = self.shader_tree.index(node) {
            self.shader_tree.nodes[i].name = name.clone();
        }
        self.rename_layer_locator(node, &previous, &name);
    }

    /// The layer's locator follows the layer's new name while it still
    /// carries the old one (MIT-11/12).
    fn rename_layer_locator(&mut self, node: NodeId, previous: &str, name: &str) {
        let locator = match self.shader_tree.get(node).map(|n| &n.kind) {
            Some(NodeKind::Texture(t)) => t.locator,
            _ => None,
        };
        let Some(locator) = locator else {
            return;
        };
        let old_base = format!("{previous}{LOCATOR_SUFFIX}");
        let keeps_old = self
            .item(locator)
            .is_some_and(|item| is_numbered(&item.name, &old_base));
        if !keeps_old {
            return;
        }
        let new_name = self.free_name(&format!("{name}{LOCATOR_SUFFIX}"));
        if let Some(item) = self.item_mut(locator) {
            item.name = new_name;
        }
    }

    /// MIT-19/21: image layers whose name changed in this edit take the
    /// Effect their new name asks for, with its colour space and invert.
    /// Layers new in this edit are left alone here (a duplicate or paste
    /// keeps the Effect it was copied with); the add routes that name a
    /// layer after its image call `apply_name_effect` themselves.
    pub(crate) fn apply_name_effects(&mut self, before: &ShaderTree) {
        let renamed: Vec<NodeId> = self
            .shader_tree
            .nodes
            .iter()
            .filter(|n| before.get(n.id).is_some_and(|old| old.name != n.name))
            .map(|n| n.id)
            .collect();
        for id in renamed {
            self.apply_name_effect(id);
        }
    }

    /// MIT-19/22/26: image layer `id` takes the map its name asks for, when
    /// Set Effect from Image Name is on.
    pub(crate) fn apply_name_effect(&mut self, id: NodeId) {
        if !crate::user_defaults::current().image_name_effects {
            return;
        }
        let Some(node) = self.shader_tree.get(id) else {
            return;
        };
        let is_image = matches!(&node.kind, NodeKind::Texture(t)
            if matches!(t.source, TextureSource::ImageMap { .. }));
        let Some(rule) = effect_for_name(&node.name).filter(|_| is_image) else {
            return;
        };
        let image = self.shader_tree.layer_image(id);
        if let Some(i) = self.shader_tree.index(id) {
            let node = &mut self.shader_tree.nodes[i];
            if let NodeKind::Texture(t) = &mut node.kind {
                t.effect = rule.effect;
            }
            if rule.invert {
                node.layer.invert = true;
            }
        }
        if rule.data
            && let Some(image) = image
            && let Some(entry) = self.images.iter_mut().find(|i| i.id == image)
        {
            entry.colorspace = ImageColorspace::Raw;
        }
    }
}
