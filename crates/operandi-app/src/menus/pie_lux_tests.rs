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
        Some("Lux"),
        Some("Materials"),
        Some("Quick"),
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
    a.execute("Viewport Preset Quick");
    assert_eq!(a.display.settings.active.style, Style::Advanced);
    assert_eq!(a.display.settings.drawing.advanced.detail, Detail::Simple);
    assert_eq!(
        a.pie_status("Viewport Preset Quick").mark,
        Mark::Choice(true)
    );
    assert_eq!(
        a.pie_status("Viewport Preset Lux").mark,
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
    assert!(!a.view_presets.delete("Lux"));
    assert!(a.view_presets.all().iter().any(|p| p.name == "Lux"));
}

/// New views start on the Quick preset (Jason 2026-12-19), not Default.
#[test]
fn new_views_start_on_simple() {
    let a = crate::Operandi::empty();
    let d = a.new_view_display();
    assert_eq!(d.settings.active.style, Style::Advanced);
    assert_eq!(d.settings.drawing.advanced.detail, Detail::Simple);
    assert_eq!(d.applied, None);
}

/// The view's Display button says Quick, not Lux, at the Simple level.
#[test]
fn display_button_names_simple() {
    let mut a = box_app();
    a.execute("Viewport Preset Quick");
    assert_eq!(a.shading_button_label(), "Quick");
    a.execute("Viewport Preset Lux");
    assert_eq!(a.shading_button_label(), "Lux");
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

/// Built-in presets restyle unselected meshes too (Jason 2026-12-19).
#[test]
fn built_in_presets_set_inactive_meshes_too() {
    let mut a = box_app();
    for (name, style) in [
        ("Quick", Style::Advanced),
        ("Matcap", Style::Reflection),
        ("Random", Style::Random),
        ("Vertex Map", Style::VertexMap),
    ] {
        a.execute(&format!("Viewport Preset {name}"));
        assert_eq!(a.display.settings.inactive.style, style, "{name}");
    }
    let d = a.new_view_display();
    assert_eq!(d.settings.inactive.style, Style::Advanced);
}

/// Lux with settings that aren't the Lux preset's reads "Lux*", so the
/// button never claims a look the view doesn't have (Jason 2026-12-20).
#[test]
fn lux_with_its_own_settings_reads_lux_star() {
    let mut a = box_app();
    a.execute("Viewport Preset Lux");
    assert_eq!(a.shading_button_label(), "Lux");
    a.display.settings.drawing.advanced.shadow_cascades =
        crate::view::advanced_view::ShadowCascades::Off;
    assert_eq!(a.shading_button_label(), "Lux*");
}

/// The Lux preset lights with the scene's lights (and the environment), so
/// shadows follow a scene light's direction (Jason 2026-12-20).
#[test]
fn lux_preset_uses_scene_lights() {
    use crate::view::advanced_view::Lighting;
    let mut a = box_app();
    a.execute("Viewport Preset Lux");
    let d = &a.display.settings.drawing;
    assert_eq!(d.advanced.lighting, Some(Lighting::SceneEnvironment));
    assert!(d.shadows);
    // Lux shows the HDRI behind; Quick goes back to the plain background.
    use crate::view::view_display::Background;
    assert_eq!(d.background, Background::Environment);
    a.execute("Viewport Preset Quick");
    assert_eq!(a.display.settings.drawing.background, Background::None);
}
