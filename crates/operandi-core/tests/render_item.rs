//! Render item settings (render item spec v1, RI-xx): new-scene and
//! old-scene values, Denoise on the Final Color output (RI-Q05), the frame
//! size and the camera override, invalid values, undo and save/reopen.
use operandi_core::camera_light_defaults::RENDER_FRAME;
use operandi_core::render_settings::{
    Caustics, DirectCaustics, GlobalIllumination, PixelFilter, RenderSettings,
};
use operandi_core::*;

/// What `Operandi::initialize_new_document` builds.
fn new_scene() -> Editor {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    e.scene.add_default_camera_and_light().unwrap();
    e.scene.use_new_scene_render_settings();
    e.next_item_id = e.scene.next_id;
    e
}

fn version(bytes: &[u8]) -> u64 {
    let doc: serde_json::Value = serde_json::from_slice(bytes).unwrap();
    doc["version"].as_u64().unwrap()
}

/// `bytes` as a file of an older build: same contents, `version`.
fn as_version(bytes: &[u8], version: u32) -> Vec<u8> {
    let mut doc: serde_json::Value = serde_json::from_slice(bytes).unwrap();
    doc["version"] = version.into();
    serde_json::to_vec(&doc).unwrap()
}

#[test]
fn a_new_scene_starts_with_the_render_item_defaults() {
    let e = new_scene();
    let r = &e.scene.render;
    assert_eq!(r.samples, render_settings::NEW_SCENE_SAMPLES);
    assert_eq!(r.samples, 64);
    assert_eq!(r.adaptive_threshold, 0.1);
    assert_eq!(r.frame, [1920, 1080]);
    assert_eq!(
        (r.diffuse_depth, r.reflection_depth, r.refraction_depth),
        (8, 4, 8)
    );
    // Preview tab (RI-P01/P02): 97.5 %, 5 minutes.
    assert_eq!(r.preview_convergence, 0.975);
    assert_eq!(r.preview_time_limit, 5.0);
    assert_eq!(r.preview_samples(256), 250);
    assert_eq!(r.preview_seconds(), 300.0);
    assert_eq!(r.max_radiance, 10.0);
    // Render fix F5: new scenes trace only refraction caustics.
    assert_eq!(r.caustics, Caustics::RefractionOnly);
    // RI-Q05: Final Color's Denoising (the one switch) starts on.
    assert!(e.scene.render_denoise());
}

#[test]
fn an_old_scene_keeps_what_it_rendered_with() {
    // A scene saved before the Render item: no render rows at all.
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    e.scene.add_default_camera_and_light().unwrap();
    let old = as_version(&persistence::encode(&e.scene).unwrap(), 35);
    let scene = persistence::decode(&old).unwrap();
    let r = &scene.render;
    // Samples 16, adaptive sampling off, Cycles' 7 bounces, clamp 10.
    assert_eq!(*r, RenderSettings::default());
    assert_eq!(r.samples, 16);
    assert_eq!(r.adaptive_threshold, 0.0);
    assert_eq!(r.max_bounces(), 7);
    // Its Preview ran to the full target with no time limit.
    assert_eq!(r.preview_samples(256), 256);
    assert_eq!(r.preview_seconds(), 0.0);
    assert!(scene.render_denoise());
}

#[test]
fn every_row_saves_and_reopens() {
    let mut e = new_scene();
    let settings = RenderSettings {
        samples: 1024,
        ocio_config: Default::default(),
        denoise: true,
        adaptive_threshold: 0.05,
        frame: [1000, 500],
        diffuse_depth: 2,
        reflection_depth: 3,
        refraction_depth: 1,
        max_radiance: 0.0,
        caustics: Caustics::RefractionOnly,
        direct_caustics: Default::default(),
        gi: Default::default(),
        cycles: Default::default(),
        pixel_filter: Default::default(),
        filter_width: 1.5,
        preview_convergence: 0.5,
        preview_time_limit: 0.25,
        post: Default::default(),
        renderer: "cycles".into(),
        renderer_settings: Default::default(),
    };
    e.dispatch(Command::SetRenderSettings(settings.clone()))
        .unwrap();
    let bytes = persistence::encode(&e.scene).unwrap();
    assert_eq!(version(&bytes), 36);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(back.render, settings);
    assert_eq!(back, e.scene);
    // Denoising off reopens off.
    let off = RenderSettings {
        denoise: false,
        ..settings
    };
    e.dispatch(Command::SetRenderSettings(off)).unwrap();
    let back = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert!(!back.render_denoise());
}

#[test]
fn only_old_rows_keep_an_older_version_and_new_rows_need_36() {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    e.scene.render.samples = 64;
    let bytes = persistence::encode(&e.scene).unwrap();
    assert_eq!(version(&bytes), 27, "older builds can still open it");
    e.scene.render.frame = [800, 600];
    let bytes = persistence::encode(&e.scene).unwrap();
    assert_eq!(version(&bytes), 36);
    let err = persistence::decode(&as_version(&bytes, 35)).unwrap_err();
    assert!(err.contains("version 36"), "{err}");
}

#[test]
fn invalid_values_are_refused_and_leave_the_scene() {
    let mut e = new_scene();
    let before = e.scene.clone();
    let steps = e.history.undo.len();
    for bad in [
        RenderSettings {
            frame: [0, 1080],
            ..e.scene.render.clone()
        },
        RenderSettings {
            frame: [1920, 20000],
            ..e.scene.render.clone()
        },
        RenderSettings {
            refraction_depth: 129,
            ..e.scene.render.clone()
        },
        RenderSettings {
            max_radiance: -1.0,
            ..e.scene.render.clone()
        },
        RenderSettings {
            adaptive_threshold: 1.5,
            ..e.scene.render.clone()
        },
        RenderSettings {
            samples: 0,
            ..e.scene.render.clone()
        },
        RenderSettings {
            preview_convergence: 1.2,
            ..e.scene.render.clone()
        },
        RenderSettings {
            preview_time_limit: -1.0,
            ..e.scene.render.clone()
        },
    ] {
        assert!(e.dispatch(Command::SetRenderSettings(bad)).is_err());
    }
    assert_eq!(e.scene, before);
    assert_eq!(e.history.undo.len(), steps);
}

#[test]
fn a_change_is_one_undo_step() {
    let mut e = new_scene();
    let before = e.scene.render.clone();
    let steps = e.history.undo.len();
    let after = RenderSettings {
        reflection_depth: 1,
        ..before.clone()
    };
    e.dispatch(Command::SetRenderSettings(after.clone()))
        .unwrap();
    assert_eq!(e.history.undo.len(), steps + 1);
    assert_eq!(e.history.undo.last().unwrap().label, "Render Settings");
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.render, before);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(e.scene.render, after);
    // Setting what is already there records nothing.
    e.dispatch(Command::SetRenderSettings(after)).unwrap();
    assert_eq!(e.history.undo.len(), steps + 1);
}

#[test]
fn the_frame_size_is_the_render_size_unless_the_camera_overrides_it() {
    let mut e = new_scene();
    let id = e.scene.render_camera().unwrap();
    let camera = |e: &Editor| {
        e.scene
            .items
            .iter()
            .find(|i| i.id == id)
            .unwrap()
            .camera
            .clone()
            .unwrap()
    };
    assert_eq!(camera(&e).render_size(e.scene.render.frame), RENDER_FRAME);
    let settings = RenderSettings {
        frame: [1000, 400],
        ..e.scene.render.clone()
    };
    e.dispatch(Command::SetRenderSettings(settings)).unwrap();
    assert_eq!(camera(&e).render_size(e.scene.render.frame), [1000, 400]);
    // CP-V17: Override Render Resolution wins.
    let mut c = camera(&e);
    c.resolution.enable = true;
    c.resolution.width = 640;
    c.resolution.height = 480;
    assert_eq!(c.render_size(e.scene.render.frame), [640, 480]);
}

#[test]
fn max_bounces_is_the_largest_depth() {
    let r = RenderSettings::new_scene();
    assert_eq!(r.max_bounces(), 8);
    assert_eq!(RenderSettings::default().max_bounces(), 7);
    for (c, reflect, refract) in [
        (Caustics::None, false, false),
        (Caustics::ReflectionOnly, true, false),
        (Caustics::RefractionOnly, false, true),
        (Caustics::Both, true, true),
    ] {
        assert_eq!((c.reflective(), c.refractive()), (reflect, refract));
    }
}

/// Direct Caustics spec v1: the switch saves and reopens at version 46;
/// off, it is left out, so the file keeps the older version. A file
/// holding the photon rows nothing rendered with (before 2026-12-12)
/// still opens, and they are dropped.
#[test]
fn direct_caustics_saves_and_reopens() {
    let mut e = new_scene();
    let plain = persistence::encode(&e.scene).unwrap();
    assert!(version(&plain) < 46);
    assert!(!String::from_utf8_lossy(&plain).contains("direct_caustics"));
    let on = RenderSettings {
        direct_caustics: DirectCaustics { enabled: true },
        ..e.scene.render.clone()
    };
    e.dispatch(Command::SetRenderSettings(on.clone())).unwrap();
    let bytes = persistence::encode(&e.scene).unwrap();
    assert_eq!(version(&bytes), 46);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(back.render, on);
    let err = persistence::decode(&as_version(&bytes, 45)).unwrap_err();
    assert!(err.contains("version 46"), "{err}");
    let mut doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let dc = doc.pointer_mut("/scene/render/direct_caustics").unwrap();
    dc["total_photons"] = 2_000_000.into();
    dc["local_photons"] = 64.into();
    dc["walkthrough"] = true.into();
    let old = persistence::decode(&serde_json::to_vec(&doc).unwrap()).unwrap();
    assert_eq!(old.render, on);
    e.dispatch(Command::Undo).unwrap();
    assert!(!e.scene.render.direct_caustics.enabled);
}

/// A light's Affect Caustics is one undo step, kept 0..1, and saved.
#[test]
fn affect_caustics_edits_undo_and_save() {
    use operandi_core::camera_light::{LightEdit, LightKind, LightSettings};
    let mut e = new_scene();
    let id = e
        .scene
        .add_light(LightSettings::new(LightKind::Spot), Default::default())
        .unwrap();
    let edit = |v| Command::EditLight {
        item: id,
        edit: LightEdit::AffectCaustics(v),
    };
    let caustics = |e: &Editor| {
        let item = e.scene.items.iter().find(|i| i.id == id).unwrap();
        item.light.as_ref().unwrap().stored.affect_caustics
    };
    assert_eq!(caustics(&e), 1.0);
    e.dispatch(edit(0.0)).unwrap();
    assert_eq!(caustics(&e), 0.0);
    let back = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(back, e.scene);
    assert!(e.dispatch(edit(1.5)).is_err());
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(caustics(&e), 1.0);
}

/// A light's Shadow Color starts black, is one undo step, refuses negative
/// colours and is saved.
#[test]
fn shadow_color_edits_undo_and_save() {
    use operandi_core::camera_light::{LightEdit, LightKind, LightSettings};
    let mut e = new_scene();
    let id = e
        .scene
        .add_light(LightSettings::new(LightKind::Spot), Default::default())
        .unwrap();
    let edit = |c| Command::EditLight {
        item: id,
        edit: LightEdit::ShadowColor(c),
    };
    let shadow = |e: &Editor| {
        let item = e.scene.items.iter().find(|i| i.id == id).unwrap();
        item.light.as_ref().unwrap().stored.shadow_color
    };
    assert_eq!(shadow(&e), [0.0; 3]);
    e.dispatch(edit([0.1, 0.2, 0.6])).unwrap();
    assert_eq!(shadow(&e), [0.1, 0.2, 0.6]);
    let back = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(back, e.scene);
    assert!(e.dispatch(edit([0.1, -0.2, 0.6])).is_err());
    assert!(e.dispatch(edit([f64::NAN, 0.2, 0.6])).is_err());
    assert_eq!(shadow(&e), [0.1, 0.2, 0.6]);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(shadow(&e), [0.0; 3]);
}

/// Global Illumination tab (mapping plan 2026-12-12): its rows save and
/// reopen at version 122, are left out of files at their defaults (old
/// scenes keep their version and render), an older-version file holding
/// them is refused, and bad values are refused.
#[test]
fn global_illumination_rows_save_and_reopen() {
    let mut e = new_scene();
    let plain = persistence::encode(&e.scene).unwrap();
    assert!(!String::from_utf8_lossy(&plain).contains("\"gi\""));
    let back = persistence::decode(&plain).unwrap();
    assert!(back.render.gi.is_default());
    let gi = GlobalIllumination {
        ambient_intensity: 0.25,
        ambient_color: [1.0, 0.5, 0.25],
        indirect: false,
    };
    let on = RenderSettings {
        gi: gi.clone(),
        ..e.scene.render.clone()
    };
    e.dispatch(Command::SetRenderSettings(on.clone())).unwrap();
    let bytes = persistence::encode(&e.scene).unwrap();
    assert_eq!(version(&bytes), 122);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(back.render, on);
    let err = persistence::decode(&as_version(&bytes, 119)).unwrap_err();
    assert!(err.contains("version 122"), "{err}");
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.render.gi.is_default());
    for bad in [
        GlobalIllumination {
            ambient_intensity: -1.0,
            ..gi.clone()
        },
        GlobalIllumination {
            ambient_color: [-1.0, 0.0, 0.0],
            ..gi.clone()
        },
    ] {
        let s = RenderSettings {
            gi: bad,
            ..on.clone()
        };
        assert!(e.dispatch(Command::SetRenderSettings(s)).is_err());
    }
}

/// Indirect Illumination off cuts diffuse bounces only; Bounces is
/// Diffuse Depth itself (plan J1).
#[test]
fn indirect_illumination_off_cuts_diffuse_bounces() {
    let mut r = RenderSettings::new_scene();
    assert_eq!(r.diffuse_bounces(), r.diffuse_depth);
    r.gi.indirect = false;
    assert_eq!(r.diffuse_bounces(), 0);
    assert_eq!(r.max_bounces(), 8, "reflection and refraction keep theirs");
}

/// RS-S05: every scene renders with Gaussian 1.5 px unless it says
/// otherwise, old files included; other filters save and reopen at
/// version 123; a bad width is refused.
#[test]
fn pixel_filter_saves_and_reopens() {
    let mut e = new_scene();
    let plain = persistence::encode(&e.scene).unwrap();
    assert!(!String::from_utf8_lossy(&plain).contains("pixel_filter"));
    let back = persistence::decode(&plain).unwrap();
    assert_eq!(
        (back.render.pixel_filter, back.render.filter_width),
        (PixelFilter::Gaussian, 1.5)
    );
    assert_eq!(
        RenderSettings::default().pixel_filter,
        PixelFilter::Gaussian
    );
    let boxed = RenderSettings {
        pixel_filter: PixelFilter::Box,
        filter_width: 1.0,
        ..e.scene.render.clone()
    };
    e.dispatch(Command::SetRenderSettings(boxed.clone()))
        .unwrap();
    let bytes = persistence::encode(&e.scene).unwrap();
    assert_eq!(version(&bytes), 123);
    assert_eq!(persistence::decode(&bytes).unwrap().render, boxed);
    let err = persistence::decode(&as_version(&bytes, 122)).unwrap_err();
    assert!(err.contains("version 123"), "{err}");
    for bad in [0.0, 11.0, f64::NAN] {
        let s = RenderSettings {
            filter_width: bad,
            ..boxed.clone()
        };
        assert!(e.dispatch(Command::SetRenderSettings(s)).is_err());
    }
}

#[test]
fn cycles_only_rows_save_and_reopen() {
    use operandi_core::render_settings::CyclesExtras;
    let mut e = new_scene();
    let plain = persistence::encode(&e.scene).unwrap();
    assert!(!String::from_utf8_lossy(&plain).contains("\"cycles\""));
    let tuned = RenderSettings {
        cycles: CyclesExtras {
            min_samples: 16,
            seed: 7,
            animate_seed: true,
            clamp_direct: 4.0,
            time_limit: 2.5,
            total_bounces: 3,
            volume_depth: 2,
            transparency_depth: 32,
            light_tree: false,
            light_threshold: 0.01,
            filter_glossy: 0.5,
            path_guiding: true,
            surface_guiding: false,
            volume_guiding: true,
            training_samples: 64,
            ..Default::default()
        },
        ..e.scene.render.clone()
    };
    e.dispatch(Command::SetRenderSettings(tuned.clone()))
        .unwrap();
    // Total Bounces, when set, caps every kind of bounce.
    assert_eq!(e.scene.render.max_bounces(), 3);
    let bytes = persistence::encode(&e.scene).unwrap();
    assert_eq!(version(&bytes), 124);
    assert_eq!(persistence::decode(&bytes).unwrap().render, tuned);
    let err = persistence::decode(&as_version(&bytes, 123)).unwrap_err();
    assert!(err.contains("version 124"), "{err}");
    let bad = RenderSettings {
        cycles: CyclesExtras {
            training_samples: 0,
            ..tuned.cycles.clone()
        },
        ..tuned
    };
    assert!(e.dispatch(Command::SetRenderSettings(bad)).is_err());
}

#[test]
fn performance_and_volume_rows_save_and_reopen() {
    use operandi_core::render_settings::CyclesExtras;
    let mut e = new_scene();
    let tuned = RenderSettings {
        cycles: CyclesExtras {
            transparent_background: true,
            volume_step_rate: 4.0,
            max_volume_steps: 256,
            use_tiling: false,
            tile_size: 512,
            texture_limit: 1024,
            ..Default::default()
        },
        ..e.scene.render.clone()
    };
    e.dispatch(Command::SetRenderSettings(tuned.clone()))
        .unwrap();
    let bytes = persistence::encode(&e.scene).unwrap();
    assert_eq!(version(&bytes), 125);
    assert_eq!(persistence::decode(&bytes).unwrap().render, tuned);
    let err = persistence::decode(&as_version(&bytes, 124)).unwrap_err();
    assert!(err.contains("version 125"), "{err}");
}

#[test]
fn placement_spec_cycles_rows_save_and_reopen() {
    use operandi_core::render_settings::{CyclesExtras, DirectLightSampling, SamplingPattern};
    let mut e = new_scene();
    let tuned = RenderSettings {
        cycles: CyclesExtras {
            sampling_pattern: SamplingPattern::BlueNoise,
            scrambling_distance: 0.25,
            min_bounces: 2,
            min_transparent_bounces: 3,
            volume_biased: true,
            direct_light_sampling: DirectLightSampling::NextEventEstimation,
            transparent_background: true,
            transparent_glass: true,
            transparent_roughness: 0.1,
            ..Default::default()
        },
        ..e.scene.render.clone()
    };
    e.dispatch(Command::SetRenderSettings(tuned.clone()))
        .unwrap();
    let bytes = persistence::encode(&e.scene).unwrap();
    assert_eq!(version(&bytes), 167);
    assert_eq!(persistence::decode(&bytes).unwrap().render, tuned);
    let err = persistence::decode(&as_version(&bytes, 166)).unwrap_err();
    assert!(err.contains("version 167"), "{err}");
    for bad in [
        CyclesExtras {
            scrambling_distance: 2.0,
            ..tuned.cycles.clone()
        },
        CyclesExtras {
            transparent_roughness: f64::NAN,
            ..tuned.cycles.clone()
        },
    ] {
        let bad = RenderSettings {
            cycles: bad,
            ..tuned.clone()
        };
        assert!(e.dispatch(Command::SetRenderSettings(bad)).is_err());
    }
}

#[test]
fn denoise_rows_save_and_reopen() {
    use operandi_core::render_settings::{
        CyclesExtras, DenoiseGuides, DenoisePrefilter, DenoiseQuality,
    };
    let mut e = new_scene();
    let tuned = RenderSettings {
        denoise: true,
        cycles: CyclesExtras {
            denoise_quality: DenoiseQuality::Balanced,
            denoise_guides: DenoiseGuides::Albedo,
            denoise_prefilter: DenoisePrefilter::Fast,
            ..Default::default()
        },
        ..e.scene.render.clone()
    };
    e.dispatch(Command::SetRenderSettings(tuned.clone()))
        .unwrap();
    let bytes = persistence::encode(&e.scene).unwrap();
    assert_eq!(version(&bytes), 168);
    assert_eq!(persistence::decode(&bytes).unwrap().render, tuned);
    let err = persistence::decode(&as_version(&bytes, 167)).unwrap_err();
    assert!(err.contains("version 168"), "{err}");
}

/// CP-05..CP-08: the Geometry rows save, reopen, and need version 172.
#[test]
fn geometry_rows_save_and_reopen() {
    use operandi_core::render_settings::CyclesExtras;
    let mut e = new_scene();
    let tuned = RenderSettings {
        cycles: CyclesExtras {
            dicing_rate: 2.5,
            offscreen_dicing_scale: 4.0,
            max_subdivisions: 8,
            dicing_camera: Some(7),
            ..Default::default()
        },
        ..e.scene.render.clone()
    };
    e.dispatch(Command::SetRenderSettings(tuned.clone()))
        .unwrap();
    let bytes = persistence::encode(&e.scene).unwrap();
    assert_eq!(version(&bytes), 172);
    assert_eq!(persistence::decode(&bytes).unwrap().render, tuned);
    let err = persistence::decode(&as_version(&bytes, 171)).unwrap_err();
    assert!(err.contains("version 172"), "{err}");
    // Out of range is refused, and leaves the scene as it was.
    let bad = RenderSettings {
        cycles: CyclesExtras {
            max_subdivisions: 17,
            ..Default::default()
        },
        ..tuned.clone()
    };
    assert!(e.dispatch(Command::SetRenderSettings(bad)).is_err());
    assert_eq!(e.scene.render, tuned);
}

/// CP-11..CP-15: Fast GI and Light Paths save, reopen, and need version
/// 175.
#[test]
fn fast_gi_and_light_paths_save_and_reopen() {
    use operandi_core::render_settings::CyclesExtras;
    let mut e = new_scene();
    let mut cycles = CyclesExtras {
        fast_gi: true,
        fast_gi_bounces: 2,
        fast_gi_ao_distance: 3.5,
        ..Default::default()
    };
    cycles.light_paths.glossy = false;
    let tuned = RenderSettings {
        cycles,
        ..e.scene.render.clone()
    };
    e.dispatch(Command::SetRenderSettings(tuned.clone()))
        .unwrap();
    let bytes = persistence::encode(&e.scene).unwrap();
    assert_eq!(version(&bytes), 175);
    assert_eq!(persistence::decode(&bytes).unwrap().render, tuned);
    let err = persistence::decode(&as_version(&bytes, 174)).unwrap_err();
    assert!(err.contains("version 175"), "{err}");
    e.dispatch(Command::Undo).unwrap();
    assert!(!e.scene.render.cycles.has_gi_rows());
}

/// CP-18..CP-20: Persistent Data and the Acceleration rows save, reopen,
/// need version 176 and undo in one step.
#[test]
fn performance_rows_save_and_reopen() {
    use operandi_core::render_settings::CyclesExtras;
    let mut e = new_scene();
    let tuned = RenderSettings {
        cycles: CyclesExtras {
            persistent_data: true,
            bvh_spatial_splits: true,
            bvh_compact: false,
            ..Default::default()
        },
        ..e.scene.render.clone()
    };
    e.dispatch(Command::SetRenderSettings(tuned.clone()))
        .unwrap();
    let bytes = persistence::encode(&e.scene).unwrap();
    assert_eq!(version(&bytes), 176);
    assert_eq!(persistence::decode(&bytes).unwrap().render, tuned);
    let err = persistence::decode(&as_version(&bytes, 175)).unwrap_err();
    assert!(err.contains("version 176"), "{err}");
    e.dispatch(Command::Undo).unwrap();
    assert!(!e.scene.render.cycles.has_performance_rows());
}
