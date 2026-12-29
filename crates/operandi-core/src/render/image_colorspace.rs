//! A scene image's Colorspace (RP-02, spec render-prefs-2026-12-16): how
//! renders read the picture's numbers.
//!
//! - Default: the rule renders always used, by what the picture is
//!   plugged into (RP-02 "Operandi today"): colour effects read an 8-bit
//!   or 16-bit picture as sRGB and a float one (EXR, HDR, PFM) as linear;
//!   number effects (roughness, metal, bump, normal...) read it as plain
//!   numbers.
//! - sRGB, Linear, Raw: every use of the picture reads it that way,
//!   whatever it is plugged into. sRGB decodes the sRGB curve to linear,
//!   Linear takes the numbers as linear colour, Raw takes them as plain
//!   numbers with no colour conversion.
//!
//! It belongs to the image, not to a layer: every Image Map showing the
//! picture reads it the same way (the reference keeps it on the image's
//! own settings, RP-02). Renders follow it (Cycles); the viewport draws
//! every picture as before.
use crate::channels::Target;
use crate::shader_tree::{NodeKind, ShaderTreeEdit, TextureSource};
use crate::{Command, Result, Scene};
use serde::{Deserialize, Serialize};

/// A scene image's Colorspace.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageColorspace {
    /// Decided by what the picture is plugged into (the old rule).
    #[default]
    Default,
    /// sRGB-encoded colour, decoded to linear.
    Srgb,
    /// Linear colour, read as it is.
    Linear,
    /// Plain numbers, no colour conversion (data maps).
    Raw,
}

impl ImageColorspace {
    /// The `item.channel` name of an Image Map layer's image Colorspace
    /// (UIC-165: a shader layer value, set through the general setter).
    pub const CHANNEL: &'static str = "colorspace";

    /// Display order of the Colorspace row.
    pub const ALL: [Self; 4] = [Self::Default, Self::Srgb, Self::Linear, Self::Raw];

    pub fn label(self) -> &'static str {
        match self {
            Self::Default => "Default",
            Self::Srgb => "sRGB",
            Self::Linear => "Linear",
            Self::Raw => "Raw",
        }
    }

    /// The word scripts use (`operandi.clip.colorspace colorspace:`).
    pub fn word(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Srgb => "srgb",
            Self::Linear => "linear",
            Self::Raw => "raw",
        }
    }

    /// A script word (any case) back to its Colorspace.
    pub fn from_word(word: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|c| c.word().eq_ignore_ascii_case(word.trim()))
    }

    pub fn is_default(&self) -> bool {
        *self == Self::Default
    }

    /// Whether a read of the picture by a number effect (`data`) or a
    /// colour effect is plain numbers: Raw always, sRGB and Linear never,
    /// Default as the effect says.
    pub fn reads_as_data(self, data: bool) -> bool {
        match self {
            Self::Default => data,
            Self::Raw => true,
            Self::Srgb | Self::Linear => false,
        }
    }
}

/// Native version 137: a scene image with a Colorspace other than Default.
/// Older builds refuse the unknown field; a scene without any keeps its
/// older number.
pub fn scene_has_colorspaces(scene: &Scene) -> bool {
    scene.images.iter().any(|i| !i.colorspace.is_default())
}

/// Sets image `image`'s Colorspace in `candidate`. Refuses a missing image
/// and a no-op (nothing to undo). Returns the undo label.
pub(crate) fn set(
    candidate: &mut Scene,
    image: u64,
    colorspace: ImageColorspace,
) -> Result<String> {
    let entry = candidate
        .images
        .iter_mut()
        .find(|i| i.id == image)
        .ok_or("No scene image with that id")?;
    if entry.colorspace == colorspace {
        return Err(format!("{} is already {}", entry.name, colorspace.label()));
    }
    entry.colorspace = colorspace;
    Ok("Image Colorspace".into())
}

/// The image Image Map layer `layer` shows, when `name` is the Colorspace
/// channel. `None` for any other channel, target or layer kind, so other
/// lookups run.
fn layer_image(scene: &Scene, target: Target, name: &str) -> Option<Result<u64>> {
    let Target::Layer(layer) = target else {
        return None;
    };
    if !name.eq_ignore_ascii_case(ImageColorspace::CHANNEL) {
        return None;
    }
    // Other layers keep their own `colorspace` (a Render Output's).
    let NodeKind::Texture(t) = &scene.shader_tree.get(layer)?.kind else {
        return None;
    };
    match t.source {
        TextureSource::ImageMap {
            image: Some(id), ..
        } => Some(Ok(id)),
        TextureSource::ImageMap { image: None, .. } => {
            Some(Err("This Image Map shows no image; pick one first".into()))
        }
        _ => None,
    }
}

/// `item.channel layer:<Image Map> name:colorspace value:?`: the word of
/// its image's Colorspace.
pub(crate) fn channel_get(scene: &Scene, target: Target, name: &str) -> Option<Result<String>> {
    Some(layer_image(scene, target, name)?.and_then(|id| {
        scene
            .images
            .iter()
            .find(|i| i.id == id)
            .map(|i| i.colorspace.word().to_owned())
            .ok_or_else(|| "The layer's image is missing".into())
    }))
}

/// `item.channel layer:<Image Map> name:colorspace value:<word>`: one undo
/// step setting its image's Colorspace.
pub(crate) fn channel_command(
    scene: &Scene,
    target: Target,
    name: &str,
    value: &str,
) -> Option<Result<Command>> {
    Some(layer_image(scene, target, name)?.and_then(|image| {
        let colorspace = ImageColorspace::from_word(value).ok_or_else(|| {
            format!("colorspace takes default, srgb, linear or raw, not \"{value}\"")
        })?;
        Ok(Command::ShaderTree(ShaderTreeEdit::SetImageColorspace {
            image,
            colorspace,
        }))
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_round_trip_and_default_keeps_the_effect_rule() {
        for c in ImageColorspace::ALL {
            assert_eq!(ImageColorspace::from_word(c.word()), Some(c));
        }
        assert_eq!(
            ImageColorspace::from_word("SRGB"),
            Some(ImageColorspace::Srgb)
        );
        assert_eq!(ImageColorspace::from_word("acescg"), None);
        assert!(ImageColorspace::Default.reads_as_data(true));
        assert!(!ImageColorspace::Default.reads_as_data(false));
        assert!(ImageColorspace::Raw.reads_as_data(false));
        assert!(!ImageColorspace::Srgb.reads_as_data(true));
        assert!(!ImageColorspace::Linear.reads_as_data(true));
    }

    /// A scene with one image shown by an Image Map layer; gives the
    /// editor, the layer and the image.
    fn image_map() -> (crate::Editor, u64, u64) {
        use crate::shader_tree::NewLayer;
        let mut e = crate::Editor::default();
        e.scene.images.push(crate::backdrop::SceneImage {
            id: 900,
            name: "wood.png".into(),
            path: "/maps/wood.png".into(),
            width: 2,
            height: 2,
            colorspace: ImageColorspace::Default,
            sequence: None,
        });
        e.scene.next_id = e.scene.next_id.max(901);
        let layer = e.scene.shader_tree.add(NewLayer::ImageMap, None).unwrap();
        let mut node = e.scene.shader_tree.get(layer).unwrap().clone();
        if let NodeKind::Texture(t) = &mut node.kind
            && let TextureSource::ImageMap { image, .. } = &mut t.source
        {
            *image = Some(900);
        }
        e.scene.shader_tree.replace(node).unwrap();
        (e, layer, 900)
    }

    #[test]
    fn item_channel_sets_reads_undoes_and_saves_the_colorspace() {
        use crate::channels::{get, set};
        let (mut e, layer, image) = image_map();
        e.scene.legacy_textures();
        let target = Target::Layer(layer);
        let before = e.scene.clone();
        let old = crate::persistence::encode(&e.scene).unwrap();
        assert_eq!(get(&e.scene, target, "colorspace").unwrap(), "default");
        set(&mut e, target, "colorspace", "Raw").unwrap();
        assert_eq!(get(&e.scene, target, "colorspace").unwrap(), "raw");
        let after = e.scene.clone();
        // One undo step.
        e.dispatch(Command::Undo).unwrap();
        assert_eq!(e.scene, before);
        e.dispatch(Command::Redo).unwrap();
        assert_eq!(e.scene, after);
        // Save and reopen keep it, at native version 137; a scene left on
        // Default keeps its older number and writes no field.
        let bytes = crate::persistence::encode(&after).unwrap();
        let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(json["version"], 137);
        let reopened = crate::persistence::decode(&bytes).unwrap();
        let saved = reopened.images.iter().find(|i| i.id == image).unwrap();
        assert_eq!(saved.colorspace, ImageColorspace::Raw);
        let plain: serde_json::Value = serde_json::from_slice(&old).unwrap();
        assert!(plain["version"].as_u64().unwrap() < 137);
        assert!(!String::from_utf8_lossy(&old).contains("colorspace"));
    }

    #[test]
    fn bad_values_and_no_ops_change_nothing() {
        use crate::channels::set;
        let (mut e, layer, _) = image_map();
        let before = e.scene.clone();
        let target = Target::Layer(layer);
        let err = set(&mut e, target, "colorspace", "acescg").unwrap_err();
        assert!(err.contains("default, srgb, linear or raw"), "{err}");
        assert!(
            set(&mut e, target, "colorspace", "default").is_err(),
            "already Default"
        );
        // Not an Image Map: the Base Material has no Colorspace.
        let material = e
            .scene
            .shader_tree
            .nodes
            .iter()
            .find(|n| matches!(n.kind, NodeKind::Material(_)))
            .unwrap()
            .id;
        assert!(set(&mut e, Target::Layer(material), "colorspace", "raw").is_err());
        assert_eq!(e.scene, before);
    }
}
