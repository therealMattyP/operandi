//! `operandi.render.addOutput effect:<type>`: adds one Render Output of a
//! type to the Shader Tree, as Add Layer > Render Output does, so scripts
//! and kits can set up a scene's outputs (a kit then sets the new layer's
//! values with `item.channel ... layer:<id>`). One undo step.
use crate::shader_tree::{NewLayer, OutputEffect, ShaderTreeEdit};
use crate::{Command, Editor, Result};
use serde_json::{Map, Value};

/// The command's name (an Operandi command: not in the reference map).
pub const NAME: &str = "operandi.render.addOutput";

/// The registry's handler: the edit to dispatch.
pub(crate) fn run(
    _: &mut Editor,
    _name: &str,
    args: &Map<String, Value>,
) -> std::result::Result<Option<Command>, String> {
    let effect = args
        .get("effect")
        .and_then(Value::as_str)
        .ok_or("Give effect: the Render Output's type, e.g. effect:Depth")?;
    Ok(Some(add_output(parse_effect(effect)?)))
}

/// The output type named `text`: its Shader Tree label (`Shading
/// Normal`), in any case and with or without spaces (`shadingNormal`).
pub fn parse_effect(text: &str) -> Result<OutputEffect> {
    let key = squash(text);
    OutputEffect::ALL
        .iter()
        .copied()
        .find(|e| squash(e.label()) == key)
        .ok_or_else(|| format!("No Render Output type \"{text}\" (e.g. Depth, Shading Normal)"))
}

/// The edit that adds a Render Output of `effect` on top of the tree.
pub fn add_output(effect: OutputEffect) -> Command {
    Command::ShaderTree(ShaderTreeEdit::Add {
        layer: NewLayer::RenderOutput(effect),
        selected: None,
    })
}

/// Lower case without spaces, `-` or `_`: how names are compared.
fn squash(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_whitespace() && *c != '-' && *c != '_')
        .flat_map(char::to_lowercase)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effect_names_are_read_loosely() {
        assert_eq!(parse_effect("Depth"), Ok(OutputEffect::Depth));
        assert_eq!(parse_effect("segment id"), Ok(OutputEffect::SegmentId));
        assert_eq!(parse_effect("diffuseColor"), Ok(OutputEffect::DiffuseColor));
        assert_eq!(
            parse_effect("shading_normal"),
            Ok(OutputEffect::ShadingNormal)
        );
        assert!(parse_effect("Sparkles").unwrap_err().contains("Sparkles"));
    }
}
