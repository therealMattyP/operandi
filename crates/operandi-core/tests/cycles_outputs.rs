//! Cycles placement spec CP-37..CP-40: the Mist, World Coordinates,
//! Denoising Albedo and Denoising Normal outputs. Also the Driver outputs
//! (#1192).
use operandi_core::shader_tree::{NewLayer, OutputEffect, ShaderTreeEdit};
use operandi_core::{Command, Editor, persistence};

fn version(e: &Editor) -> u64 {
    let bytes = persistence::encode(&e.scene).unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    v["version"].as_u64().unwrap()
}

#[test]
fn the_cycles_outputs_save_reopen_and_take_version_173_only_when_used() {
    let mut e = Editor::default();
    assert!(version(&e) < 173, "a scene without them keeps its number");
    let new = [
        OutputEffect::Mist,
        OutputEffect::WorldCoordinates,
        OutputEffect::DenoisingAlbedo,
        OutputEffect::DenoisingNormal,
    ];
    for effect in new {
        e.dispatch(Command::ShaderTree(ShaderTreeEdit::Add {
            layer: NewLayer::RenderOutput(effect),
            selected: None,
        }))
        .unwrap();
        let id = e.scene.shader_tree.next_id - 1;
        assert_eq!(
            e.scene.shader_tree.get(id).unwrap().name,
            format!("{} Output", effect.label())
        );
    }
    let bytes = persistence::encode(&e.scene).unwrap();
    assert_eq!(version(&e), 173);
    let back = persistence::decode(&bytes).unwrap();
    let effects: Vec<OutputEffect> = (back.shader_tree.render_outputs().iter())
        .map(|o| o.effect)
        .collect();
    for effect in new {
        assert!(effects.contains(&effect), "{effect:?} lost");
    }
    // Numbers, not light, except the albedo (a colour).
    assert!(OutputEffect::Mist.is_data() && OutputEffect::WorldCoordinates.is_data());
    assert!(OutputEffect::DenoisingNormal.is_data() && !OutputEffect::DenoisingAlbedo.is_data());
    // An older version is refused, cleanly.
    let mut v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    v["version"] = 172.into();
    let err = persistence::decode(&serde_json::to_vec(&v).unwrap()).unwrap_err();
    assert!(err.contains("version 173"), "{err}");
    // Undo takes the last one away again.
    e.dispatch(Command::Undo).unwrap();
    let left: Vec<OutputEffect> = (e.scene.shader_tree.render_outputs().iter())
        .map(|o| o.effect)
        .collect();
    assert!(!left.contains(&OutputEffect::DenoisingNormal));
}

/// #1192: the Driver outputs are offered, save, reopen and need 184.
#[test]
fn the_driver_outputs_save_reopen_and_take_version_182() {
    use OutputEffect::{DriverA, DriverB, DriverC, DriverD};
    let mut e = Editor::default();
    let new = [DriverA, DriverB, DriverC, DriverD];
    for effect in new {
        assert!(OutputEffect::MATERIAL_VALUES.contains(&effect));
        // A mask: raw numbers, not light.
        assert!(effect.is_data());
        e.dispatch(Command::ShaderTree(ShaderTreeEdit::Add {
            layer: NewLayer::RenderOutput(effect),
            selected: None,
        }))
        .unwrap();
    }
    assert_eq!(version(&e), 184);
    let bytes = persistence::encode(&e.scene).unwrap();
    let back = persistence::decode(&bytes).unwrap();
    let effects: Vec<OutputEffect> = (back.shader_tree.render_outputs().iter())
        .map(|o| o.effect)
        .collect();
    for effect in new {
        assert!(effects.contains(&effect), "{effect:?} lost");
    }
    let mut v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    v["version"] = 178.into();
    let err = persistence::decode(&serde_json::to_vec(&v).unwrap()).unwrap_err();
    assert!(err.contains("version 184"), "{err}");
}
