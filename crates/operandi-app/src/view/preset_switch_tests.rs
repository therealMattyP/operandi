//! New views' wireframe defaults, and what switching viewport presets keeps
//! (Jason 2026-12-29): preset_switch.rs.
use crate::tests::box_app;
use crate::view::advanced_view::{AmbientOcclusion, Detail, Lighting};
use crate::view::preset_switch::every_path_for_tests;
use crate::view::view_display::{Background, Include, Style, WIRE_OPACITY, built_in};
use crate::*;

fn fresh() -> Operandi {
    let mut a = box_app();
    a.display = a.new_view_display();
    a
}

fn pick(a: &mut Operandi, name: &str) {
    a.execute(&format!("Viewport Preset {name}"));
}

const ALL: Include = Include {
    drawing: true,
    active: true,
    inactive: true,
};

#[test]
fn new_views_start_with_faint_wires_and_inactive_wireframe() {
    let a = fresh();
    let s = a.display.settings;
    assert_eq!(WIRE_OPACITY, 20);
    assert_eq!((s.active.opacity, s.inactive.opacity), (20, 20));
    assert_eq!(s.active.style, Style::Advanced);
    assert_eq!(s.inactive.style, Style::Wireframe);
    assert_eq!(a.shading_button_label(), "Performance");
}

/// A saved "Default for 3D Viewport" still wins, and is the user's own.
#[test]
fn a_saved_default_wins_and_stays() {
    let mut a = fresh();
    let mut saved = a.display.settings;
    saved.active.opacity = 70;
    saved.inactive.style = Style::Cel;
    a.corner.properties.presets.default = Some(saved);
    a.display = a.new_view_display();
    assert_eq!(a.display.settings, saved);
    pick(&mut a, "Quality");
    assert_eq!(a.display.settings.active.opacity, 70);
    assert_eq!(a.display.settings.inactive.style, Style::Cel);
}

/// The Grid Visibility preference is the presets' grid, not a change.
#[test]
fn the_grid_preference_is_not_a_change() {
    let mut a = box_app();
    a.viewport_preferences.grid_visibility = false;
    a.display = a.new_view_display();
    assert_eq!(a.shading_button_label(), "Performance");
    pick(&mut a, "Quality");
    assert!(!a.display.settings.drawing.grid);
    assert_eq!(a.shading_button_label(), "Quality");
}

/// Untouched, every built-in gives exactly its own settings, whichever
/// preset came before.
#[test]
fn untouched_settings_follow_the_preset() {
    let mut a = fresh();
    for first in built_in() {
        for second in built_in() {
            pick(&mut a, &first.name);
            pick(&mut a, &second.name);
            let names = format!("{} then {}", first.name, second.name);
            assert!(second.matches(&a.display.settings), "{names}");
            assert!(!a.shading_button_label().ends_with('*'), "{names}");
        }
    }
}

/// Settings from every part of the panel stay through every preset.
#[test]
fn changed_settings_stay() {
    let mut a = fresh();
    let s = &mut a.display.settings;
    s.inactive.style = Style::Gooch;
    s.active.opacity = 45;
    s.active.wire_color = Some([1, 2, 3]);
    s.drawing.background = Background::Gradient;
    s.drawing.grid = false;
    s.drawing.cameras = !s.drawing.cameras;
    s.drawing.advanced.lighting = Some(Lighting::Scene);
    s.drawing.advanced.occlusion.radius_mm = 900;
    for preset in built_in() {
        pick(&mut a, &preset.name);
        let s = &a.display.settings;
        let name = &preset.name;
        assert_eq!(s.inactive.style, Style::Gooch, "{name}");
        assert_eq!(s.active.opacity, 45, "{name}");
        assert_eq!(s.active.wire_color, Some([1, 2, 3]), "{name}");
        assert_eq!(s.drawing.background, Background::Gradient, "{name}");
        assert!(!s.drawing.grid, "{name}");
        assert_eq!(s.drawing.advanced.lighting, Some(Lighting::Scene), "{name}");
        assert_eq!(s.drawing.advanced.occlusion.radius_mm, 900, "{name}");
        assert_eq!(Some(s.active.style), preset.active.map(|g| g.style));
        assert!(a.shading_button_label().ends_with('*'), "{name}");
    }
    // What wasn't touched beside it still followed: AO is Quality's.
    pick(&mut a, "Quality");
    let occlusion = a.display.settings.drawing.advanced.occlusion;
    assert_eq!(occlusion.mode, AmbientOcclusion::Hybrid);
}

/// Off in Quality stays off after a trip through Performance, where off is
/// the preset's own value.
#[test]
fn a_change_survives_a_preset_with_the_same_value() {
    let mut a = fresh();
    pick(&mut a, "Quality");
    assert!(a.display.settings.drawing.shadows);
    a.display.settings.drawing.shadows = false;
    pick(&mut a, "Performance");
    pick(&mut a, "Quality");
    assert!(!a.display.settings.drawing.shadows);
}

/// Setting a value back to the preset's gives it back to the presets.
#[test]
fn a_setting_put_back_follows_again() {
    let mut a = fresh();
    a.display.settings.drawing.shadows = true;
    pick(&mut a, "Performance");
    assert!(a.display.settings.drawing.shadows);
    a.display.settings.drawing.shadows = false;
    pick(&mut a, "Quality");
    assert!(a.display.settings.drawing.shadows);
}

/// The Display menu and the pie end on the same settings.
#[test]
fn the_menu_and_the_pie_do_the_same() {
    for name in ["Wireframe", "Vertex Map", "Matcap", "Random", "Quality"] {
        let [mut menu, mut pie] = [fresh(), fresh()];
        for a in [&mut menu, &mut pie] {
            a.display.settings.active.opacity = 45;
            a.display.settings.drawing.background = Background::Gradient;
        }
        for name in [name, "Performance"] {
            let rows = menu.shading_looks();
            let look = rows.iter().find(|(look, _)| look.label() == name);
            menu.pick_shading_look(look.unwrap().0);
            pick(&mut pie, name);
            assert_eq!(menu.display, pie.display, "{name}");
        }
    }
}

#[test]
fn reset_puts_everything_back_to_the_current_preset() {
    let mut a = fresh();
    pick(&mut a, "Quality");
    let own = a.display.settings;
    let s = &mut a.display.settings;
    s.inactive.style = Style::Cel;
    s.active.opacity = 60;
    s.drawing.background = Background::Gradient;
    s.drawing.grid = false;
    s.drawing.advanced.lighting = Some(Lighting::Scene);
    s.drawing.advanced.detail = Detail::Basic;
    assert_eq!(a.shading_button_label(), "Quality*");
    a.reset_view_to_preset();
    assert_eq!(a.display.settings, own);
    assert_eq!(a.shading_button_label(), "Quality");
    // And they follow the presets again.
    pick(&mut a, "Matcap");
    assert_eq!(a.display.settings.inactive.style, Style::Reflection);
}

/// Topology Mode and Show Verts aren't in Viewport Properties, so no preset
/// or reset touches them.
#[test]
fn settings_outside_the_panel_stay() {
    let mut a = fresh();
    a.display.settings.drawing.topology = true;
    a.display.settings.drawing.show_verts = true;
    assert_eq!(a.shading_button_label(), "Performance");
    pick(&mut a, "Matcap");
    a.reset_view_to_preset();
    assert!(a.display.settings.drawing.topology);
    assert!(a.display.settings.drawing.show_verts);
}

/// A saved preset gives every value it was saved with, changes or not.
#[test]
fn a_saved_preset_is_applied_whole() {
    let mut a = fresh();
    let mut mine = a.display.settings;
    mine.inactive.style = Style::Cel;
    mine.active.opacity = 80;
    a.view_presets.save("Mine", &mine, ALL).unwrap();
    a.display.settings.active.opacity = 45;
    pick(&mut a, "Mine");
    assert_eq!(a.display.settings, mine);
    pick(&mut a, "Performance");
    assert_eq!(a.display.settings.active.opacity, WIRE_OPACITY);
    assert_eq!(a.display.settings.inactive.style, Style::Wireframe);
}

/// What a Lux Options preset sets isn't the user's change.
#[test]
fn lux_options_presets_do_not_pin_their_settings() {
    let mut a = fresh();
    pick(&mut a, "Quality");
    let quality = a.display.settings;
    a.display.settings.active.opacity = 45;
    a.execute("operandi.view3d.advancedPreset {Simplified Modelling}");
    assert_ne!(a.display.settings.drawing, quality.drawing);
    pick(&mut a, "Quality");
    assert_eq!(a.display.settings.drawing, quality.drawing);
    assert_eq!(a.display.settings.active.opacity, 45);
}

/// A view from a saved layout has no record of what the user changed: what
/// isn't its preset's own stays.
#[test]
fn a_view_from_a_layout_keeps_its_differences() {
    let mut a = fresh();
    pick(&mut a, "Quality");
    a.display.settings.inactive.style = Style::Gooch;
    a.display.applied = None;
    pick(&mut a, "Performance");
    assert_eq!(a.display.settings.inactive.style, Style::Gooch);
    assert!(!a.display.settings.drawing.shadows);
}

/// Hidden Line is only its wire, so it doesn't take the fainter default.
#[test]
fn hidden_line_keeps_its_stronger_wire() {
    let mut a = fresh();
    pick(&mut a, "Hidden Line");
    assert_eq!(a.display.settings.active.opacity, 70);
}

/// Each setting survives on its own, so none is lost in the merge.
#[test]
fn every_setting_can_be_kept_alone() {
    every_path_for_tests();
}
