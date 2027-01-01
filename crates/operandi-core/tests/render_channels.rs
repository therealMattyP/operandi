//! GitHub #41: the Render item's settings are channels: they hold keys,
//! pose, copy and paste, reset and join render passes.
use operandi_core::animation::{self, ChannelKey};
use operandi_core::channels::{self, ChannelType, Target};
use operandi_core::render_channels::{self, CHANNELS, GLARE, RENDER_LAYER, key};
use operandi_core::render_settings::*;
use operandi_core::*;

const RENDER: Target = Target::Layer(RENDER_LAYER);

fn line(e: &mut Editor, text: &str) -> Result<Option<String>> {
    command_line::run_line(e, text).expect("a headless command line")
}

fn ok(e: &mut Editor, text: &str) -> Option<String> {
    line(e, text).unwrap_or_else(|err| panic!("{text}: {err}"))
}

fn read(scene: &Scene, name: &str) -> f64 {
    animation::read(scene, &key(name)).unwrap_or_else(|| panic!("no channel {name}"))
}

/// A new document's settings, as the app starts with.
fn editor() -> Editor {
    let mut e = Editor::default();
    e.scene.render = RenderSettings::new_scene();
    e
}

/// Each choice channel names its choices as the panel does.
#[test]
fn choices_carry_the_panels_labels() {
    let names = |name: &str| match channels::find(&Scene::default(), RENDER, name).unwrap().ty {
        ChannelType::Enum(names) => names.to_vec(),
        _ => panic!("{name} isn't a choice"),
    };
    macro_rules! same {
        ($($name:literal $ty:ty),*) => {$(
            assert_eq!(names($name), <$ty>::ALL.iter().map(|c| c.label()).collect::<Vec<_>>());
        )*};
    }
    same!(
        "pixelFilter" PixelFilter,
        "samplingPattern" SamplingPattern,
        "indirectCaustics" Caustics,
        "directLightSampling" DirectLightSampling,
        "denoiseQuality" DenoiseQuality,
        "denoiseGuides" DenoiseGuides,
        "denoisePrefilter" DenoisePrefilter
    );
}

/// Every setting takes a new value through its channel, one undo step,
/// and changes nothing but itself.
#[test]
fn every_setting_sets_reads_back_and_undoes() {
    for c in CHANNELS.iter().chain(GLARE) {
        let mut e = editor();
        let before = e.scene.render.clone();
        let old = channels::get(&e.scene, RENDER, c.name).unwrap();
        let values: Vec<String> = match c.ty {
            ChannelType::Bool => vec!["true".into(), "false".into()],
            ChannelType::Enum(names) => names.iter().map(|n| format!("\"{n}\"")).collect(),
            ChannelType::Colour => vec!["0.25,0.5,0.75".into()],
            ChannelType::Int => ["1", "2", "64"].map(String::from).to_vec(),
            // The renderer and an item: covered by the pass test.
            ChannelType::Text | ChannelType::ItemRef => continue,
            _ => ["0.5", "0.75", "2"].map(String::from).to_vec(),
        };
        let changed = values.iter().any(|v| {
            let set = line(
                &mut e,
                &format!("item.channel layer:0 name:{} value:{v}", c.name),
            );
            set.is_ok() && channels::get(&e.scene, RENDER, c.name).unwrap() != old
        });
        assert!(changed, "{} takes a new value", c.name);
        for other in CHANNELS.iter().chain(GLARE).filter(|o| o.name != c.name) {
            let fresh = editor();
            assert_eq!(
                channels::get(&e.scene, RENDER, other.name).unwrap(),
                channels::get(&fresh.scene, RENDER, other.name).unwrap(),
                "setting {} left {} alone",
                c.name,
                other.name
            );
        }
        while e.scene.render != before {
            e.dispatch(Command::Undo).unwrap();
        }
    }
}

/// Every number, on/off, choice and colour setting takes a key; the
/// renderer's name and the dicing camera say no.
#[test]
fn every_setting_but_the_renderer_and_the_dicing_camera_keys() {
    let mut e = editor();
    for c in CHANNELS.iter().chain(GLARE) {
        let names: Vec<String> = match c.ty {
            ChannelType::Colour => ["r", "g", "b"].map(|p| format!("{}.{p}", c.name)).to_vec(),
            _ => vec![c.name.into()],
        };
        let text = matches!(c.ty, ChannelType::Text | ChannelType::ItemRef);
        for name in names {
            let set = line(&mut e, &format!("operandi.key.set channels:layer:0:{name}"));
            assert_eq!(set.is_ok(), !text, "{name}: {set:?}");
            assert_eq!(e.scene.animation.has_keys(&key(&name)), !text, "{name}");
        }
    }
    // Posing every one of them at another frame is accepted.
    let before = e.scene.render.clone();
    ok(&mut e, "operandi.time.set frame:10");
    assert_eq!(e.scene.render, before);
}

/// A decimal setting eases between its keys, a whole number steps.
#[test]
fn keys_pose_the_settings() {
    let mut e = editor();
    ok(
        &mut e,
        "operandi.key.set channels:layer:0:bloomThreshold,layer:0:samples",
    );
    let (threshold, samples) = (read(&e.scene, "bloomThreshold"), read(&e.scene, "samples"));
    ok(&mut e, "operandi.time.set frame:24");
    ok(&mut e, "item.channel layer:0 name:bloomThreshold value:9");
    ok(&mut e, "item.channel layer:0 name:samples value:7");
    assert!(e.scene.animation.has_keys(&key("samples")));
    ok(&mut e, "operandi.time.set frame:12");
    let mid = read(&e.scene, "bloomThreshold");
    assert!(threshold < mid && mid < 9., "{mid}");
    assert_eq!(
        e.scene.render.samples, samples as u32,
        "holds until its key"
    );
    ok(&mut e, "operandi.time.set frame:24");
    assert_eq!(e.scene.render.samples, 7);
    assert_eq!(e.scene.render.post.bloom.threshold, 9.);
}

/// A curve that leaves the setting's range poses the nearest allowed value.
#[test]
fn a_curve_past_the_range_is_held_inside_it() {
    let mut scene = editor().scene;
    for (name, value, held) in [
        ("noiseThreshold", 1.5, 1.),
        ("noiseThreshold", -1., 0.),
        ("samples", -3., 1.),
        ("filterWidth", 1e9, *FILTER_WIDTH_RANGE.end()),
        ("tileSize", 0., f64::from(*TILE_SIZE_RANGE.start())),
        ("ambientColor.r", -0.5, 0.),
    ] {
        animation::write(&mut scene, &key(name), value).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(read(&scene, name), held, "{name}");
    }
}

/// Copied settings paste by name, and onto a like setting; an on/off
/// doesn't paste onto a number.
#[test]
fn settings_copy_and_paste() {
    let mut e = editor();
    ok(&mut e, "item.channel layer:0 name:diffuseDepth value:21");
    ok(
        &mut e,
        "operandi.channel.copy channels:layer:0:diffuseDepth",
    );
    let undo = e.history.undo.len();
    ok(
        &mut e,
        "operandi.channel.paste channels:layer:0:reflectionDepth",
    );
    assert_eq!(e.scene.render.reflection_depth, 21);
    assert_eq!(e.history.undo.len(), undo + 1, "one undo step");
    ok(&mut e, "item.channel layer:0 name:diffuseDepth value:3");
    ok(
        &mut e,
        "operandi.channel.paste channels:layer:0:diffuseDepth",
    );
    assert_eq!(e.scene.render.diffuse_depth, 21);
    ok(&mut e, "operandi.channel.copy channels:layer:0:bloom");
    let before = e.scene.render.clone();
    let _ = line(&mut e, "operandi.channel.paste channels:layer:0:samples");
    assert_eq!(e.scene.render, before, "on/off isn't a count");
}

/// Reset puts a new scene's value back, not zero.
#[test]
fn reset_restores_a_new_scenes_value() {
    let mut e = editor();
    let fresh = e.scene.render.clone();
    ok(&mut e, "item.channel layer:0 name:samples value:5");
    ok(&mut e, "item.channel layer:0 name:lightTree value:false");
    ok(
        &mut e,
        "operandi.key.reset channels:layer:0:samples,layer:0:lightTree",
    );
    assert_eq!(e.scene.render, fresh);
}

/// Auto Key All keys an edited setting; Animated leaves an unkeyed one.
#[test]
fn auto_key_all_keys_an_edited_setting() {
    let mut e = editor();
    ok(&mut e, "item.channel layer:0 name:samples value:5");
    assert!(!e.scene.animation.has_keys(&key("samples")));
    ok(&mut e, "operandi.key.autoKey mode:all");
    ok(&mut e, "item.channel layer:0 name:samples value:6");
    assert!(e.scene.animation.has_keys(&key("samples")));
    assert!(!e.scene.animation.has_keys(&key("diffuseDepth")));
}

/// A pass group carries any setting, the renderer's name included, and
/// gives the base back.
#[test]
fn passes_carry_render_settings() {
    let mut e = editor();
    let base = e.scene.render.clone();
    ok(
        &mut e,
        "operandi.passGroup.create name:Quality channels:layer:0:samples,layer:0:renderer",
    );
    ok(&mut e, "operandi.pass.create name:Draft");
    ok(&mut e, "operandi.pass.activate pass:Draft");
    ok(&mut e, "item.channel layer:0 name:samples value:4");
    ok(&mut e, "item.channel layer:0 name:renderer value:kit.other");
    ok(&mut e, "operandi.pass.activate pass:none");
    assert_eq!(e.scene.render, base);
    ok(&mut e, "operandi.pass.activate pass:Draft");
    assert_eq!(e.scene.render.samples, 4);
    assert_eq!(e.scene.render.renderer, "kit.other");
}

/// Rec adds the setting that changed to the group.
#[test]
fn rec_adds_a_changed_setting() {
    let mut e = editor();
    ok(
        &mut e,
        "operandi.passGroup.create name:Looks channels:layer:0:samples",
    );
    ok(&mut e, "operandi.pass.record enable:true");
    ok(&mut e, "item.channel layer:0 name:denoise value:true");
    let changed = e.scene.render.denoise != RenderSettings::new_scene().denoise;
    let has = |name: &str| {
        let addr = render_passes::ChannelAddr::parse(&format!("layer:0:{name}")).unwrap();
        e.scene.render_passes.groups[0].channels.contains(&addr)
    };
    assert_eq!(has("denoise"), changed);
    assert!(!has("seed"));
}

/// Keys survive save and reopen; only a scene that uses them needs the
/// new version.
#[test]
fn keys_save_and_reopen() {
    let version = scene_features::version_of("render_channels").unwrap();
    let written = |s: &Scene| -> u64 {
        let v: serde_json::Value =
            serde_json::from_slice(&persistence::encode(s).unwrap()).unwrap();
        v["version"].as_u64().unwrap()
    };
    let mut e = editor();
    assert!(written(&e.scene) < u64::from(version));
    ok(&mut e, "operandi.key.set channels:layer:0:samples");
    ok(&mut e, "operandi.time.set frame:24");
    ok(&mut e, "item.channel layer:0 name:samples value:9");
    assert_eq!(written(&e.scene), u64::from(version));
    let back = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(back.animation, e.scene.animation);
    assert_eq!(back.render, e.scene.render);
}

/// Key names parse back to the same channel.
#[test]
fn keys_have_a_text_form() {
    let k = render_channels::key("samples");
    assert_eq!(k.text(), "layer:0:samples");
    assert_eq!(ChannelKey::parse("layer:0:samples").unwrap(), k);
}

/// A kit renderer, `moon.fast`, with `settings`.
fn moon(settings: serde_json::Value) -> kit_render::KitRenderer {
    let second = std::time::Duration::from_secs(1);
    kit_render::KitRenderer {
        id: "moon.fast".into(),
        name: "fast".into(),
        settings: serde_json::from_value(settings).unwrap(),
        unavailable: None,
        kit_id: "moon".into(),
        kit_name: "Moon".into(),
        kit_dir: "/none".into(),
        label: "Moon Fast".into(),
        outputs: vec!["combined".into()],
        helper: None,
        timeout: second,
        cancel_grace: second,
        cache_dir: "/none".into(),
        env: Vec::new(),
        live: false,
        live_command: None,
        renderer_displacement: false,
        command: None,
        reads_snapshot: true,
        buttons: Vec::new(),
        ignores: Vec::new(),
        uses: Vec::new(),
    }
}

/// A kit renderer's own settings key, pose, paste and reset like the built-in
/// ones; its text settings don't key.
#[test]
fn a_kit_renderers_settings_key_too() {
    let _turn = super::kit_renderers::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    kit_render::set_kit_renderers(vec![moon(serde_json::json!([
        {"key": "glow", "label": "Glow", "type": "float", "default": 0.5},
        {"key": "haze", "label": "Haze", "type": "float", "default": 0.0},
        {"key": "photons", "label": "Photons", "type": "int", "default": 100},
        {"key": "fog", "label": "Fog", "type": "bool", "default": false},
        {"key": "note", "label": "Note", "type": "string", "default": ""},
    ]))]);
    let mut e = editor();
    e.scene.render.renderer = "moon.fast".into();
    ok(
        &mut e,
        "operandi.key.set channels:layer:0:moon.fast/glow,layer:0:moon.fast/photons",
    );
    assert!(line(&mut e, "operandi.key.set channels:layer:0:moon.fast/note").is_err());
    ok(&mut e, "operandi.time.set frame:24");
    ok(&mut e, "item.channel layer:0 name:moon.fast/glow value:1.5");
    ok(
        &mut e,
        "item.channel layer:0 name:moon.fast/photons value:300",
    );
    ok(&mut e, "operandi.time.set frame:12");
    assert_eq!(read(&e.scene, "moon.fast/glow"), 1.);
    assert_eq!(read(&e.scene, "moon.fast/photons"), 100., "whole: it steps");
    ok(
        &mut e,
        "operandi.channel.copy channels:layer:0:moon.fast/glow",
    );
    ok(
        &mut e,
        "operandi.channel.paste channels:layer:0:moon.fast/haze",
    );
    assert_eq!(read(&e.scene, "moon.fast/haze"), 1.);
    ok(&mut e, "operandi.key.reset channels:layer:0:moon.fast/haze");
    assert_eq!(read(&e.scene, "moon.fast/haze"), 0.);
    let names = animation::keyable_channels(&e.scene, key("x").item);
    assert!(names.iter().any(|n| n == "moon.fast/fog"), "{names:?}");
    kit_render::set_kit_renderers(Vec::new());
}

/// A drop-down setting keys by its place in the list, text ones too, and
/// steps; a number is held inside its limits.
#[test]
fn a_kit_renderers_choices_and_limits_key_too() {
    let _turn = super::kit_renderers::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    kit_render::set_kit_renderers(vec![moon(serde_json::json!([
        {"key": "mode", "label": "Mode", "type": "string", "default": "path",
         "choices": ["path", {"value": "pt", "label": "Photon Tracing"}]},
        {"key": "level", "label": "Level", "type": "int", "default": 4,
         "choices": [{"value": 4, "label": "Low"}, {"value": 9, "label": "High"}]},
        {"key": "view", "label": "View", "type": "string", "default": "std",
         "choices": ["std", "raw"], "choices_change": true},
        {"key": "amount", "label": "Amount", "type": "float", "default": 0.5, "min": 0, "max": 1},
    ]))]);
    let mut e = editor();
    e.scene.render.renderer = "moon.fast".into();
    let get = |e: &Editor, name: &str| channels::get(&e.scene, RENDER, name).unwrap();
    ok(
        &mut e,
        "operandi.key.set channels:layer:0:moon.fast/mode,layer:0:moon.fast/level",
    );
    ok(&mut e, "operandi.time.set frame:24");
    ok(&mut e, "item.channel layer:0 name:moon.fast/mode value:pt");
    // The kit may change this list, so a place in it means nothing later.
    assert!(line(&mut e, "operandi.key.set channels:layer:0:moon.fast/view").is_err());
    ok(&mut e, "item.channel layer:0 name:moon.fast/view value:raw");
    assert_eq!(get(&e, "moon.fast/view"), "raw");
    ok(
        &mut e,
        "item.channel layer:0 name:moon.fast/level value:High",
    );
    ok(&mut e, "operandi.time.set frame:12");
    assert_eq!(get(&e, "moon.fast/mode"), "path");
    assert_eq!(get(&e, "moon.fast/level"), "4");
    ok(&mut e, "operandi.time.set frame:24");
    assert_eq!(get(&e, "moon.fast/mode"), "pt");
    assert_eq!(get(&e, "moon.fast/level"), "9");
    animation::write(&mut e.scene, &key("moon.fast/amount"), 1.7).unwrap();
    assert_eq!(read(&e.scene, "moon.fast/amount"), 1.);
    kit_render::set_kit_renderers(Vec::new());
}
