//! A Shader layer's settings from the file's `defaultShader` item (#1111):
//! visibility, shadows, alpha, quality, fog and the control switches.
//! Only channels the files show are read; a value the file states in words
//! Operandi doesn't know is left at its starting value.
use super::phase1::{RawItem, number, text};
use crate::camera_light::LinkMode;
use crate::shader_tree::{AlphaType, FogType, ShaderChannels, ShaderEffect};

/// The Shader settings the item states, or `None` when it states nothing
/// that differs from the starting values (or they fail the panel's checks).
pub(super) fn shader(item: &RawItem) -> Option<ShaderChannels> {
    let mut s = ShaderChannels::default();
    let flag = |key: &str| number(item, key).map(|n| n != 0.);
    macro_rules! on {
        ($field:expr, $key:literal) => {
            if let Some(b) = flag($key) {
                $field = b;
            }
        };
    }
    macro_rules! num {
        ($field:expr, $key:literal) => {
            if let Some(n) = number(item, $key) {
                $field = n;
            }
        };
    }
    if let Some(effect) = text(item, "effect").and_then(effect) {
        s.effect = effect;
    }
    on!(s.gl_display, "gldisp");
    on!(s.cast_shadows, "shadCast");
    on!(s.receive_shadows, "shadRecv");
    on!(s.visible_to_camera, "visCam");
    on!(s.visible_to_indirect, "visInd");
    on!(s.visible_to_reflection, "visRefl");
    on!(s.visible_to_refraction, "visRefr");
    on!(s.more.visible_to_occlusion, "visOccl");
    on!(s.more.compute_shading, "shdEnable");
    on!(s.more.control_quality, "quaEnable");
    on!(s.more.control_visibility, "visEnable");
    on!(s.more.control_light_linking, "lgtEnable");
    on!(s.more.control_fog, "fogEnable");
    on!(s.more.fog_use_environment, "fogEnv");
    if let Some(alpha) = text(item, "alphaType").and_then(alpha_type) {
        s.alpha_type = alpha;
    }
    num!(s.alpha_value, "alphaVal");
    num!(s.more.shading_rate, "shadeRate");
    num!(s.more.direct_multiplier, "dirMult");
    num!(s.more.indirect_multiplier, "indMult");
    num!(s.more.incoming_indirect_saturation, "indSat");
    num!(s.more.outgoing_indirect_saturation, "indSatOut");
    num!(s.more.fog_start, "fogStart");
    num!(s.more.fog_end, "fogEnd");
    num!(s.more.fog_density, "fogDensity");
    for (k, axis) in ["R", "G", "B"].iter().enumerate() {
        if let Some(n) = number(item, &format!("fogColor.{axis}")) {
            s.more.fog_color[k] = n;
        }
    }
    if let Some(fog) = text(item, "fogType").and_then(fog_type) {
        s.more.fog_type = fog;
    }
    match text(item, "lightLink")
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("include") => s.more.link_mode = LinkMode::Include,
        Some("exclude") => s.more.link_mode = LinkMode::Exclude,
        _ => {}
    }
    (s != ShaderChannels::default() && s.channels().iter().all(|(_, c)| c.valid())).then_some(s)
}

fn effect(word: &str) -> Option<ShaderEffect> {
    Some(match word {
        "fullShade" => ShaderEffect::FullShading,
        "diffShade" => ShaderEffect::DiffuseShading,
        "specShade" => ShaderEffect::SpecularShading,
        "reflShade" => ShaderEffect::ReflectionShading,
        "tranShade" => ShaderEffect::TransparentShading,
        "subsShade" => ShaderEffect::SubsurfaceShading,
        "lumiShade" => ShaderEffect::LuminousShading,
        "fogShade" => ShaderEffect::FogShading,
        _ => return None,
    })
}

fn alpha_type(word: &str) -> Option<AlphaType> {
    match word.to_ascii_lowercase().as_str() {
        "opacity" => Some(AlphaType::Opacity),
        "constant" => Some(AlphaType::Constant),
        "shadowcatcher" | "shadow" => Some(AlphaType::ShadowCatcher),
        _ => None,
    }
}

fn fog_type(word: &str) -> Option<FogType> {
    match word.to_ascii_lowercase().as_str() {
        "none" => Some(FogType::None),
        "linear" => Some(FogType::Linear),
        "exponential" | "exp" => Some(FogType::Exponential),
        "layered" => Some(FogType::Layered),
        "underwater" => Some(FogType::Underwater),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lxo::phase1::Value;
    use std::collections::BTreeMap;

    fn item(channels: &[(&str, Value)]) -> RawItem {
        RawItem {
            id: 1,
            order: 0,
            kind: "defaultShader".into(),
            name: String::new(),
            visible_name: None,
            channels: channels
                .iter()
                .map(|(k, v)| ((*k).to_owned(), v.clone()))
                .collect(),
            links: Vec::new(),
            markers: Vec::new(),
            user: Vec::new(),
            grads: BTreeMap::new(),
            unset: Default::default(),
            grad_forms: BTreeMap::new(),
            tags: BTreeMap::new(),
            ident: None,
            blocks: BTreeMap::new(),
            lists: BTreeMap::new(),
        }
    }

    #[test]
    fn visibility_and_alpha_come_through() {
        let s = shader(&item(&[
            ("visCam", Value::Number(0.)),
            ("shadCast", Value::Number(0.)),
            ("alphaType", Value::Text("constant".into())),
            ("alphaVal", Value::Number(0.25)),
        ]))
        .unwrap();
        assert!(!s.visible_to_camera && !s.cast_shadows);
        assert_eq!(s.alpha_type, AlphaType::Constant);
        assert_eq!(s.alpha_value, 0.25);
        assert!(s.receive_shadows, "untouched channels keep their start");
    }

    #[test]
    fn starting_values_and_bad_numbers_add_nothing() {
        assert!(shader(&item(&[("visCam", Value::Number(1.))])).is_none());
        assert!(shader(&item(&[("alphaVal", Value::Number(40.))])).is_none());
    }
}
