//! The viewport-modes trial's shading pie (pie_lux.rs): Lux and Simple,
//! Materials on/off, Random and the short Display menu.
use crate::pie_menu::{self, Mark};
use crate::tests::box_app;
use crate::view::advanced_view::{Detail, SIMPLE_DEFAULT_LOOK};
use crate::view::view_display::Style;

/// Simple switches to Lux at the Simple level with the old Default
/// style's light levels, smoothed; Lux turns the richer level back on.
#[test]
fn simple_and_lux_slots_switch_the_engine_and_mark_themselves() {
    let mut a = box_app();
    a.execute("Lux Preset Simple");
    let s = &a.display.settings;
    assert_eq!(s.active.style, Style::Advanced);
    assert_eq!(s.drawing.advanced.detail, Detail::Simple);
    let simple = s.drawing.advanced.simple;
    assert_eq!((simple.ambient, simple.key), SIMPLE_DEFAULT_LOOK);
    assert!(simple.smooth);
    assert_eq!(a.pie_status("Lux Preset Simple").mark, Mark::Choice(true));
    assert_eq!(a.pie_status("Lux Preset Quality").mark, Mark::Choice(false));
    a.execute("Lux Preset Quality");
    assert_ne!(a.display.settings.drawing.advanced.detail, Detail::Simple);
    assert_eq!(a.pie_status("Lux Preset Quality").mark, Mark::Choice(true));
    a.execute("Shading Wireframe");
    assert_eq!(a.pie_status("Lux Preset Quality").mark, Mark::Choice(false));
}

/// Materials on/off flips image maps, normal maps and bump maps together.
#[test]
fn materials_toggle_flips_all_three() {
    let mut a = box_app();
    let flags = |a: &crate::Operandi| {
        let o = a.display.settings.drawing.advanced;
        (o.textures, o.normal_maps, o.bump_maps)
    };
    assert_eq!(flags(&a), (true, true, true));
    a.execute("Toggle Materials");
    assert_eq!(flags(&a), (false, false, false));
    assert_eq!(a.pie_status("Toggle Materials").mark, Mark::Toggle(false));
    a.execute("Toggle Materials");
    assert_eq!(flags(&a), (true, true, true));
}

/// Random and Matcap are pickable by name; Advanced still names Lux.
#[test]
fn new_and_old_names_reach_the_styles() {
    let mut a = box_app();
    for (line, style) in [
        ("Shading Random", Style::Random),
        ("Shading Matcap", Style::Reflection),
        ("Shading Advanced", Style::Advanced),
        ("Shading Lux", Style::Advanced),
    ] {
        a.execute(line);
        assert_eq!(a.display.settings.active.style, style, "{line}");
    }
    assert_eq!(Style::Advanced.label(), "Lux");
    assert_eq!(Style::Advanced.old_label(), Some("Advanced"));
}

/// The shading pie holds the trial's slots.
#[test]
fn shading_pie_has_the_trial_slots() {
    let pie = crate::Operandi::empty()
        .pie_named(pie_menu::SHADING)
        .expect("the shading pie ships");
    let labels: Vec<_> = (0..pie_menu::SLOTS)
        .map(|i| pie.slot(i).map(|e| e.label.clone()))
        .collect();
    let want = [
        Some("Wire"),
        Some("Hidden Line"),
        Some("Quality"),
        Some("Materials"),
        Some("Performance"),
        Some("Random"),
        Some("VMap"),
        Some("Matcap"),
    ];
    assert_eq!(
        labels.iter().map(|l| l.as_deref()).collect::<Vec<_>>(),
        want
    );
    let a = box_app();
    for i in 0..pie_menu::SLOTS {
        if let Some(e) = pie.slot(i) {
            assert!(!a.pie_status(&e.command).unknown, "{}", e.label);
        }
    }
}

/// Every shading-pie mode is a built-in viewport preset: the slot applies
/// it and is marked while the view still shows it.
#[test]
fn viewport_preset_slots_apply_and_mark_built_ins() {
    let mut a = box_app();
    a.camera.view = crate::view::camera::View::Left;
    a.execute("Viewport Preset Performance");
    assert_eq!(a.display.settings.active.style, Style::Advanced);
    assert_eq!(a.display.settings.drawing.advanced.detail, Detail::Simple);
    assert_eq!(
        a.pie_status("Viewport Preset Performance").mark,
        Mark::Choice(true)
    );
    assert_eq!(
        a.pie_status("Viewport Preset Quality").mark,
        Mark::Choice(false)
    );
    a.execute("viewport preset random");
    assert_eq!(a.display.settings.active.style, Style::Random);
    assert_eq!(
        a.pie_status("Viewport Preset Random").mark,
        Mark::Choice(true)
    );
    // A preset is only a look: the view's direction stays (Jason 12-19).
    assert_eq!(a.camera.view, crate::view::camera::View::Left);
    let missing = a.pie_status("Viewport Preset Nope");
    assert!(!missing.enabled);
}

/// A user's preset can replace a shipped pie's slot; the built-in presets
/// stay (they can't be deleted).
#[test]
fn a_user_preset_replaces_a_shipped_slot() {
    let mut a = crate::Operandi::empty();
    a.display.settings.active.style = Style::Gooch;
    a.view_presets
        .save(
            "My Look",
            &a.display.settings.clone(),
            crate::view::view_display::Include {
                drawing: false,
                active: true,
                inactive: false,
            },
        )
        .unwrap();
    a.add_preset_to_pie("My Look", pie_menu::SHADING, 5);
    let pie = a.pie_named(pie_menu::SHADING).unwrap();
    let slot = pie.slot(5).unwrap();
    assert_eq!(slot.label, "My Look");
    a.execute("Shading Wireframe");
    a.execute(&slot.command);
    assert_eq!(a.display.settings.active.style, Style::Gooch);
    assert!(!a.view_presets.delete("Quality"));
    assert!(a.view_presets.all().iter().any(|p| p.name == "Quality"));
}

/// New views start on the Performance preset (Jason 2026-12-19), not Default.
#[test]
fn new_views_start_on_simple() {
    let a = crate::Operandi::empty();
    let d = a.new_view_display();
    assert_eq!(d.settings.active.style, Style::Advanced);
    assert_eq!(d.settings.drawing.advanced.detail, Detail::Simple);
    assert_eq!(d.applied, None);
}

/// The view's Display button says Performance, not Quality, at the Simple level.
#[test]
fn display_button_names_simple() {
    let mut a = box_app();
    a.display = a.new_view_display();
    a.execute("Viewport Preset Performance");
    assert_eq!(a.shading_button_label(), "Performance");
    a.execute("Viewport Preset Quality");
    assert_eq!(a.shading_button_label(), "Quality");
}

/// The Display menu lists Performance and ticks the look the button names. It
/// had only Lux, ticked while the button read Quick (Jason 2026-12-22).
#[test]
fn display_menu_ticks_the_look_the_button_names() {
    let mut a = box_app();
    a.display = a.new_view_display();
    let labels: Vec<_> = a.shading_looks().iter().map(|(l, _)| l.label()).collect();
    assert_eq!(
        labels,
        [
            "Wireframe",
            "Vertex Map",
            "Matcap",
            "Random",
            "Quality",
            "Performance"
        ]
    );
    let ticked = |a: &crate::Operandi| -> Vec<&'static str> {
        a.shading_looks()
            .into_iter()
            .filter(|(_, on)| *on)
            .map(|(look, _)| look.label())
            .collect()
    };
    assert_eq!(a.shading_button_label(), "Performance");
    assert_eq!(ticked(&a), ["Performance"]);
    // Quality comes straight after Performance: it used to change nothing.
    for name in [
        "Quality",
        "Performance",
        "Wireframe",
        "Quality",
        "Matcap",
        "Performance",
    ] {
        let (look, _) = a
            .shading_looks()
            .into_iter()
            .find(|(look, _)| look.label() == name)
            .unwrap();
        a.pick_shading_look(look);
        assert_eq!(a.shading_button_label(), name);
        assert_eq!(ticked(&a), [name]);
    }
    // A retired style a saved view still uses shows, ticked.
    a.display.settings.active.style = Style::Gooch;
    assert_eq!(ticked(&a), ["Gooch Tone Shading"]);
}

/// Leaving Lux and coming back from the menu keeps the view's Lux Options.
#[test]
fn display_menu_lux_keeps_edited_options() {
    use crate::menus::pie_lux::ShadingLook;
    use crate::view::advanced_view::ShadowCascades;
    let mut a = box_app();
    a.execute("Viewport Preset Quality");
    a.display.settings.drawing.advanced.shadow_cascades = ShadowCascades::Off;
    a.pick_shading_look(ShadingLook::Style(Style::Wireframe));
    a.pick_shading_look(ShadingLook::Quality);
    assert_eq!(
        a.display.settings.drawing.advanced.shadow_cascades,
        ShadowCascades::Off
    );
}

/// Hidden Line: one flat fill whatever the item's colour, wire on top.
#[test]
fn hidden_line_fills_flat_with_the_wire_on() {
    let mut a = box_app();
    a.execute("Viewport Preset Hidden Line");
    let g = a.display.settings.active;
    assert_eq!(g.style, Style::HiddenLine);
    assert_eq!(g.overlay, crate::view::view_display::Overlay::Colored);
    assert_eq!(
        a.pie_status("Viewport Preset Hidden Line").mark,
        Mark::Choice(true)
    );
    assert_eq!(a.pie_status("Shading Hidden Line").mark, Mark::Choice(true));
}

/// Built-in presets restyle unselected meshes too (Jason 2026-12-19). In
/// Quality and Performance those are Wireframe (preset_switch_tests.rs).
#[test]
fn built_in_presets_set_inactive_meshes_too() {
    let mut a = box_app();
    a.display = a.new_view_display();
    for (name, style) in [
        ("Matcap", Style::Reflection),
        ("Random", Style::Random),
        ("Vertex Map", Style::VertexMap),
    ] {
        a.execute(&format!("Viewport Preset {name}"));
        assert_eq!(a.display.settings.inactive.style, style, "{name}");
    }
}

/// Lux with settings that aren't the Lux preset's reads "Quality*", so the
/// button never claims a look the view doesn't have (Jason 2026-12-20).
#[test]
fn lux_with_its_own_settings_reads_lux_star() {
    let mut a = box_app();
    a.display = a.new_view_display();
    a.execute("Viewport Preset Quality");
    assert_eq!(a.shading_button_label(), "Quality");
    a.display.settings.drawing.advanced.shadow_cascades =
        crate::view::advanced_view::ShadowCascades::Off;
    assert_eq!(a.shading_button_label(), "Quality*");
}

/// The Quality preset's own settings (Jason 2026-12-22). Performance has none of
/// the costly ones.
#[test]
fn quality_preset_settings() {
    use crate::view::advanced_view::{AmbientOcclusion, ScreenReflections, SurfaceAa, WireframeAa};
    let mut a = box_app();
    a.execute("Viewport Preset Quality");
    let d = &a.display.settings.drawing;
    assert!(d.shadows);
    assert_eq!(d.advanced.screen_reflections, ScreenReflections::Fast);
    assert_eq!(d.advanced.occlusion.mode, AmbientOcclusion::Hybrid);
    assert_eq!(d.advanced.occlusion.intensity_percent, 100);
    assert_eq!(d.advanced.surface_aa, SurfaceAa::System);
    assert_eq!(d.advanced.wireframe_aa, WireframeAa::Full);
    a.execute("Viewport Preset Performance");
    let d = &a.display.settings.drawing;
    assert_eq!(d.advanced.screen_reflections, ScreenReflections::Off);
    assert_eq!(d.advanced.occlusion.mode, AmbientOcclusion::Off);
}

/// Switching viewport presets keeps the background the user chose
/// (Jason 2026-12-22).
#[test]
fn presets_keep_the_background() {
    use crate::view::view_display::{Background, built_in};
    let mut a = box_app();
    for background in [
        Background::None,
        Background::Gradient,
        Background::Environment,
    ] {
        a.display.settings.drawing.background = background;
        for preset in built_in() {
            a.execute(&format!("Viewport Preset {}", preset.name));
            assert_eq!(
                a.display.settings.drawing.background, background,
                "{}",
                preset.name
            );
        }
    }
}

/// Switching viewport presets keeps the lighting the user set up. It belongs
/// to the preset, so the name gets its asterisk (Jason 2026-12-29).
#[test]
fn presets_keep_the_lighting() {
    use crate::view::advanced_view::Lighting;
    let mut a = box_app();
    a.display = a.new_view_display();
    for (lighting, _) in Lighting::CHOICES {
        let d = &mut a.display.settings.drawing;
        d.advanced.lighting = Some(*lighting);
        d.scene_lighting = lighting.scene();
        d.ambient_intensity = 70;
        d.ambient_color = [255, 200, 100];
        for preset in crate::view::view_display::built_in() {
            a.execute(&format!("Viewport Preset {}", preset.name));
            let d = &a.display.settings.drawing;
            assert_eq!(d.advanced.lighting, Some(*lighting), "{}", preset.name);
            assert_eq!(d.scene_lighting, lighting.scene(), "{}", preset.name);
            assert_eq!(d.ambient_intensity, 70, "{}", preset.name);
            assert_eq!(d.ambient_color, [255, 200, 100], "{}", preset.name);
        }
        a.execute("Viewport Preset Quality");
        assert_eq!(a.shading_button_label(), "Quality*");
    }
}

/// A new view is lit by the built-in light and the environment, in
/// Performance and after switching to Quality. The scene's own light, which
/// every new scene has, stays out (Jason 2026-12-28).
#[test]
fn new_views_start_without_the_scene_lights() {
    use crate::view::advanced_view::Lighting;
    let mut a = box_app();
    a.editor.scene.add_default_camera_and_light().unwrap();
    a.display = a.new_view_display();
    for name in ["Performance", "Quality"] {
        a.execute(&format!("Viewport Preset {name}"));
        let d = &a.display.settings.drawing;
        assert_eq!(d.advanced.lighting, Some(Lighting::DefaultEnvironment));
        assert!(!d.scene_lighting);
        assert_eq!(d.ambient_intensity, 15);
        let lights = crate::graphics::viewport_lighting::lights(
            &a.editor.scene,
            d.advanced.lighting,
            d.scene_lighting,
            glam::Vec3::Z,
        );
        assert_eq!(lights.len(), 1, "{name}: only the built-in light");
    }
}

/// Show Scene Lighting survives a switch between the viewport presets.
#[test]
fn presets_keep_show_scene_lighting() {
    use crate::view::advanced_view::Lighting;
    let mut a = box_app();
    for (on, source) in [
        (true, Lighting::SceneEnvironment),
        (false, Lighting::DefaultEnvironment),
    ] {
        let d = &mut a.display.settings.drawing;
        d.advanced.lighting = None;
        d.scene_lighting = on;
        a.execute("Viewport Preset Quality");
        let d = &a.display.settings.drawing;
        assert_eq!(d.advanced.lighting, Some(source));
        assert_eq!(d.scene_lighting, on);
    }
}

/// A relaunch starts every view on Performance, even when the layout was saved
/// with Lux (Jason 2026-12-20: a heavy scene must never open in Lux).
/// Switching layouts in the session still brings their saved look.
#[test]
fn a_relaunch_starts_on_quick_whatever_the_layout_saved() {
    use crate::window_layout::layouts_tests::{data_root, frames, launch};
    let root = data_root();
    let ctx = eframe::egui::Context::default();
    let mut a = launch(&root, &ctx);
    a.execute("Viewport Preset Quality");
    assert_eq!(a.shading_button_label(), "Quality");
    frames(&mut a, &ctx, 2);
    let saved = a.display.settings;

    let ctx2 = eframe::egui::Context::default();
    let mut b = launch(&root, &ctx2);
    assert_eq!(b.display.settings, saved, "the layout kept the Lux look");
    b.start_views_on_new_look();
    assert_eq!(b.shading_button_label(), "Performance");
    assert_eq!(b.display.settings, b.new_view_display().settings);
    assert!(
        b.displays
            .values()
            .all(|d| d.settings == b.new_view_display().settings)
    );
}

/// Pies, keys and scripts saved with a built-in's earlier name still run it
/// (Jason 2026-12-22 renamed Quick and Lux).
#[test]
fn earlier_preset_names_still_work() {
    let mut a = box_app();
    a.display = a.new_view_display();
    for (old, now) in [
        ("Quick", "Performance"),
        ("Lux", "Quality"),
        ("simple", "Performance"),
        ("lux", "Quality"),
    ] {
        a.execute(&format!("Viewport Preset {old}"));
        assert_eq!(a.shading_button_label(), now, "{old}");
        assert_eq!(a.status, format!("Viewport preset: {now}"));
        let line = format!("Viewport Preset {old}");
        assert_eq!(a.pie_status(&line).mark, Mark::Choice(true), "{old}");
    }
    // A user's own preset with an earlier name wins over it.
    a.execute("Viewport Preset Wireframe");
    let include = crate::view::view_display::Include {
        drawing: true,
        active: true,
        inactive: true,
    };
    let settings = a.display.settings;
    a.view_presets.save("Quick", &settings, include).unwrap();
    a.execute("Viewport Preset Quality");
    a.execute("Viewport Preset Quick");
    assert_eq!(a.display.settings.active.style, Style::Wireframe);
}

/// Lux Options > Presets: its own Quality reads "Quality (AVP)", so it isn't
/// taken for the viewport preset; both old names still run.
#[test]
fn lux_options_presets_keep_their_old_command_names() {
    let mut a = box_app();
    for (old, now) in [("Quality", "Quality (AVP)"), ("Simple", "Performance")] {
        a.execute(&format!("operandi.view3d.advancedPreset {{{now}}}"));
        assert_eq!(a.status, format!("Viewport preset: {now}"));
        let settings = a.display.settings;
        a.execute("Viewport Preset Quality");
        a.execute(&format!("operandi.view3d.advancedPreset {old}"));
        assert_eq!(a.status, format!("Viewport preset: {now}"));
        assert_eq!(
            a.display.settings.drawing.advanced,
            settings.drawing.advanced
        );
    }
}
