//! Texture bakes: bake items that bake into Image Map layers of the Shader
//! Tree (bake items spec v2, sections 10 to 12). The layer's Effect says
//! which map is made, its image how large it is, and its Texture Locator
//! which UV map lays it out. Switched off layers bake like the others.
use super::{BakeItem, BakePlan, tangent_normal_output};
use crate::backdrop::ImageColorspace;
use crate::material_values::MaterialValue;
use crate::render_outputs::RenderOutput;
use crate::shader_eval::{BakedLayer, BakedValue, Ch};
use crate::shader_tree::{
    MaterialChannels, NodeId, NodeKind, OutputEffect, Projection, ShaderTree, ShadingModel,
    TextureEffect, TextureLayer, TextureSource,
};
use crate::texture_locator::{TangentType, TextureLocator};
use crate::{Scene, vertex_map_order};

/// The maps a texture bake can make.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextureMap {
    TangentNormal,
    /// Normals in the scene's directions.
    WorldNormal,
    /// How far the sources lie from the surface; `distance` is the reach.
    /// A surface with Displacement layers of its own gives their value
    /// instead, and so does a bake without sources (TBE-10).
    Displacement,
    /// The material's own value for the layer's effect, without any light
    /// (TBE-01).
    Value(BakedValue),
}

impl TextureMap {
    /// The map a layer with `effect` takes. Masks, RGBA and the effects that
    /// give a surface no value have none.
    fn of(effect: TextureEffect) -> Option<Self> {
        match effect {
            TextureEffect::Normal => Some(Self::TangentNormal),
            TextureEffect::ObjectNormal => Some(Self::WorldNormal),
            TextureEffect::Displacement => Some(Self::Displacement),
            _ => BakedValue::new(effect).map(Self::Value),
        }
    }
}

/// One texture of a texture bake item, ready to bake.
#[derive(Clone, Debug, PartialEq)]
pub struct TextureBake {
    pub layer: NodeId,
    /// The layer's name, which the bake goes by.
    pub name: String,
    /// The scene image baked into.
    pub image: u64,
    pub map: TextureMap,
    /// The layer reads its image's green upside down, so it is baked so.
    pub invert_green: bool,
    /// Its Texture Locator's, for a tangent space normal map.
    pub tangent: TangentType,
    /// The bake item, with the texture's UV map.
    pub item: BakeItem,
}

impl TextureBake {
    /// `item`'s bake into image layer `layer`, or why it can't be.
    pub fn new(scene: &Scene, item: &BakeItem, layer: NodeId) -> Result<Self, String> {
        let node = scene.shader_tree.get(layer).ok_or("The texture is gone")?;
        let NodeKind::Texture(texture) = &node.kind else {
            return Err(NO_IMAGE_MAP.into());
        };
        let TextureSource::ImageMap { image, settings } = &texture.source else {
            return Err(NO_IMAGE_MAP.into());
        };
        let map = TextureMap::of(texture.effect).ok_or_else(|| {
            let effect = texture.effect.label();
            format!("Its Effect is {effect}, which can't be baked")
        })?;
        let there = |id: &u64| scene.images.iter().any(|i| i.id == *id);
        let image = image.filter(there).ok_or("It has no image to bake into")?;
        let mut item = item.clone();
        item.uv_map = uv_map(scene, texture, &item)?;
        Ok(Self {
            layer,
            name: node.name.clone(),
            image,
            map,
            invert_green: settings.invert_green && map == TextureMap::TangentNormal,
            tangent: locator(scene, texture).map_or(TangentType::DpduDpdv, |l| l.tangent),
            item,
        })
    }

    /// What this bakes in `scene` (the evaluated one). The texture
    /// itself is switched off, and the layers above it don't count (`ShaderTree::over_baked`).
    pub fn plan(&self, scene: &Scene) -> BakePlan {
        let mut plan = BakePlan::new(scene, &self.item);
        let layers = plan.scene.shader_tree.nodes.iter_mut();
        for layer in layers.filter(|n| n.id == self.layer) {
            layer.layer.enable = false;
            layer.extras.baked = Some(match self.map {
                TextureMap::Value(value) => BakedLayer::Value(value),
                TextureMap::Displacement => BakedLayer::Relief(Some(DISPLACEMENT)),
                TextureMap::TangentNormal | TextureMap::WorldNormal => BakedLayer::Relief(None),
            });
        }
        plan.outputs = match self.map {
            TextureMap::Displacement => vec![value_output(DISPLACEMENT)],
            TextureMap::TangentNormal | TextureMap::WorldNormal => vec![tangent_normal_output()],
            TextureMap::Value(value) => {
                fix_unused_settings(&mut plan.scene.shader_tree);
                vec![value_output(value)]
            }
        };
        plan.tangent_normal = (self.map == TextureMap::TangentNormal).then_some(0);
        plan
    }

    /// Whether the picture is stored with the sRGB curve: as the renderer
    /// will read it back, so the texture gives the value baked into it.
    /// `float` images hold linear numbers unless their Colorspace says sRGB.
    pub fn stores_srgb(&self, scene: &Scene, float: bool) -> bool {
        let image = scene.images.iter().find(|i| i.id == self.image);
        match image.map(|i| i.colorspace).unwrap_or_default() {
            ImageColorspace::Srgb => true,
            ImageColorspace::Linear | ImageColorspace::Raw => false,
            ImageColorspace::Default => {
                !float && matches!(self.map, TextureMap::Value(v) if v.0.is_color())
            }
        }
    }

    /// Whether the texture shows its picture where the bake puts it.
    pub(super) fn shows_in_place(&self, scene: &Scene) -> bool {
        let Some(NodeKind::Texture(texture)) = scene.shader_tree.get(self.layer).map(|n| &n.kind)
        else {
            return false;
        };
        locator(scene, texture).is_none_or(|l| {
            l.projection == Projection::UvMap && l.repeat == [1.0; 2] && l.uv_rotation == 0.0
        })
    }
}

/// Stands for `value` among a bake's outputs.
fn value_output(value: BakedValue) -> RenderOutput {
    let effect = match value.place() {
        MaterialValue::DiffuseCoefficient => OutputEffect::DiffuseCoefficient,
        _ => OutputEffect::DriverA,
    };
    RenderOutput {
        effect,
        name: String::new(),
        ..tangent_normal_output()
    }
}

/// What our renderer never reads from a Principled material bakes as full,
/// whatever was typed there (TBE-02). Layers over it still count.
fn fix_unused_settings(tree: &mut ShaderTree) {
    const FULL: f64 = 1.0;
    for node in &mut tree.nodes {
        let NodeKind::Material(material) = &mut node.kind else {
            continue;
        };
        let material: &mut MaterialChannels = material;
        if material.shading_model != ShadingModel::Principled {
            continue;
        }
        material.diffuse_amount = FULL;
        material.fresnel = FULL;
        if material.match_specular {
            material.reflection_fresnel = FULL;
        }
    }
}

/// What Displacement layers add up to.
const DISPLACEMENT: BakedValue = BakedValue(Ch::Displacement);

const NO_IMAGE_MAP: &str = "Only Image Map layers can be baked into";

fn locator<'a>(scene: &'a Scene, texture: &TextureLayer) -> Option<&'a TextureLocator> {
    scene.texture_locator(texture.locator?)
}

/// The UV map `texture` is laid out by. A texture that names none shows
/// each mesh's first one, so that is it when the listed targets agree.
fn uv_map(scene: &Scene, texture: &TextureLayer, item: &BakeItem) -> Result<String, String> {
    if let Some(named) = locator(scene, texture).and_then(|l| l.uv_map.clone()) {
        return Ok(named);
    }
    if item.targets.is_empty() {
        return Err("Pick a UV Map in its Texture Locator, or list the meshes to bake into".into());
    }
    let targets = item.target_meshes(scene);
    let mut firsts = targets
        .iter()
        .filter_map(|i| vertex_map_order::first_uv_map(&i.mesh));
    let first = firsts.next().ok_or("The target meshes have no UV map")?;
    match firsts.all(|other| other == first) {
        true => Ok(first),
        false => Err("Pick a UV Map in its Texture Locator: the targets' first ones differ".into()),
    }
}
