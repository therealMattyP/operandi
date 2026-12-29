//! Image Textures: one `image` node a picture, its colour and alpha read
//! from it.
use super::{Conv, Src};
use crate::node_graph::FlatValue;

impl Conv<'_> {
    pub(super) fn image(&mut self, node: usize, socket: &str) -> Option<Src> {
        let label = self.label(node);
        let key = (node, "__picture".to_string());
        let picture = match self.memo.get(&key).cloned().flatten() {
            Some(p) => p,
            None => {
                let p = self.picture(node)?;
                self.memo.insert(key, Some(p.clone()));
                p
            }
        };
        match socket {
            "Color" => Some(self.cast(&label, picture, "color3")),
            "Alpha" => Some(self.extract(&label, picture, 3)),
            _ => None,
        }
    }

    fn picture(&mut self, node: usize) -> Option<Src> {
        let Some(FlatValue::Text(file)) = self.setting(node, "Filename") else {
            return None;
        };
        let file = file.clone();
        if !matches!(self.word(node, "Projection").as_str(), "" | "flat") {
            self.note(node, "its box, sphere or tube projection is drawn flat");
        }
        let space = match self.word(node, "Colorspace").as_str() {
            "data" => "raw",
            "scene_linear" => "lin_rec709",
            _ => "srgb_texture",
        };
        let address = match self.word(node, "Extension").as_str() {
            "clamp" => "clamp",
            "black" => "constant",
            "mirror" => "mirror",
            _ => "periodic",
        };
        let filter = match self.word(node, "Interpolation").as_str() {
            "closest" => "closest",
            "cubic" | "smart" => "cubic",
            _ => "linear",
        };
        let mut picture = Self::typed("file", "filename", file);
        picture.colorspace = Some(space.into());
        let mut inputs = vec![picture];
        if self.flat.is_linked(node, "Vector")
            && let Some(uv) = self.input(node, "Vector", "vector2")
        {
            inputs.push(Self::port("texcoord", "vector2", &uv));
        }
        for (input, value) in [
            ("uaddressmode", address),
            ("vaddressmode", address),
            ("filtertype", filter),
        ] {
            inputs.push(Self::typed(input, "string", value.into()));
        }
        let label = self.label(node);
        Some(self.push(&label, "image", "color4", inputs))
    }
}
