//! New views' wireframe defaults, and what switching viewport presets keeps
//! (Jason 2026-12-29): preset_switch.rs.
use crate::tests::box_app;
use crate::view::advanced_view::{AmbientOcclusion, Detail, Lighting};
use crate::view::preset_switch::every_path_for_tests;
use crate::view::view_display::{Background, Include, Style, WIRE_OPACITY, built_in};
use crate::*;

/// A new Perspective view (`box_app` itself looks from the front).
fn fresh() -> Operandi {
    let mut a = box_app();
    a.camera.view = View::Perspective;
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

/// Quit with these settings, start again.
fn relaunch(a: &Operandi) -> Operandi {
    let mut b = box_app();
    b.camera.view = a.camera.view;
    b.corner.properties.presets.default = a.corner.properties.presets.default;
    // What a layout file keeps of a view: its settings, nothing else.
    b.display = view_display::ViewDisplay {
        settings: a.display.settings,
        applied: None,
    };
    b.start_views_on_new_look();
    b
}

/// #3054: Viewport Properties the user changed are still there after a
/// restart, in each of their groups.
#[test]
fn changed_settings_survive_a_restart() {
    let mut a = fresh();
    let s = &mut a.display.settings;
    s.drawing.background = Background::Environment;
    s.drawing.grid = false;
    s.drawing.show_verts = true;
    s.drawing.advanced.occlusion.mode = AmbientOcclusion::Off;
    s.inactive.style = Style::Cel;
    s.active.opacity = 65;
    let left = a.display.settings;
    let mut b = relaunch(&a);
    assert_eq!(b.display.settings, left);
    // They are still the user's when the preset changes, and Reset clears
    // them for the next start too.
    pick(&mut b, "Quality");
    assert_eq!(b.display.settings.inactive.style, Style::Cel);
    pick(&mut b, "Performance");
    b.reset_view_to_preset();
    // Vertex Display's Show Vertices is no part of a preset.
    assert!(b.display.settings.drawing.show_verts);
    b.display.settings.drawing.show_verts = false;
    assert_eq!(relaunch(&b).display.settings, fresh().display.settings);
}

/// Left in Quality, a view starts in Performance (Jason 2026-12-20) with
/// the user's own changes, but none of Quality's values.
#[test]
fn a_restart_leaves_quality_but_keeps_the_changes() {
    let mut a = fresh();
    pick(&mut a, "Quality");
    a.display.settings.drawing.grid = false;
    let mut expected = fresh().display.settings;
    expected.drawing.grid = false;
    let b = relaunch(&a);
    // The asterisk says a setting differs from the preset.
    assert_eq!(b.shading_button_label(), "Performance*");
    assert_eq!(b.display.settings, expected);
}

/// Changes made after Save Default stay as well, also one that goes back to
/// the built-in value.
#[test]
fn changes_on_top_of_a_saved_default_survive_a_restart() {
    let mut a = fresh();
    let mut saved = a.display.settings;
    saved.active.opacity = 70;
    saved.drawing.grid = false;
    a.corner.properties.presets.default = Some(saved);
    a.display = a.new_view_display();
    a.display.settings.drawing.grid = true;
    a.display.settings.inactive.style = Style::Cel;
    let left = a.display.settings;
    assert_eq!(relaunch(&a).display.settings, left);
}

const FLAT: [View; 6] = [
    View::Top,
    View::Bottom,
    View::Front,
    View::Back,
    View::Right,
    View::Left,
];

/// Top, Front, Right and their opposites start in Wireframe; Perspective and
/// Orthographic start in Performance (Jason 2027-01-01).
#[test]
fn flat_views_start_in_wireframe() {
    let a = box_app();
    let presets = a.viewport_presets();
    for (view, name) in FLAT
        .map(|v| (v, "Wireframe"))
        .into_iter()
        .chain([View::Perspective, View::Orthographic].map(|v| (v, "Performance")))
    {
        let d = a.new_view_display_in(view);
        assert_eq!(d.current(&presets).unwrap().name, name, "{view:?}");
        assert!(!d.modified(&presets), "{view:?}");
    }
}

/// The user's own Default for 3D Viewport still decides every view's start.
#[test]
fn a_saved_default_wins_in_flat_views_too() {
    let mut a = fresh();
    pick(&mut a, "Matcap");
    let saved = a.display.settings;
    a.corner.properties.presets.default = Some(saved);
    assert_eq!(a.new_view_display_in(View::Top).settings, saved);
}

/// Four Views from a lone Perspective view: three wireframe views, and the
/// view itself keeps its look.
#[test]
fn four_views_start_flat_views_in_wireframe() {
    let mut a = fresh();
    pick(&mut a, "Quality");
    a.make_quad(0);
    assert_eq!(a.shading_button_label(), "Quality");
    for view in a.views.viewports().into_iter().filter(|&v| v != 0) {
        assert!(a.cameras[&view].view.is_flat());
        assert_eq!(
            a.displays[&view].settings.active.style,
            Style::Wireframe,
            "view {view}"
        );
    }
}

/// Work in the Top view; opening a layout gives its views new keys.
fn show_top(a: &mut Operandi) {
    a.cameras.insert(a.active_view, a.camera.clone());
    let top = a
        .views
        .viewports()
        .into_iter()
        .find(|v| a.cameras[v].view == View::Top)
        .unwrap();
    a.activate_view(top);
}

/// A layout file leaves out a start nobody changed, and brings back a style
/// picked in a flat view.
#[test]
fn a_layout_keeps_a_style_picked_in_a_flat_view() {
    let mut a = fresh();
    a.make_quad(0);
    let doc = a.capture_layout().unwrap();
    assert!(!doc.to_json().contains("display"), "{}", doc.to_json());
    a.apply_layout_doc(&doc).unwrap();
    show_top(&mut a);
    assert_eq!(a.shading_button_label(), "Wireframe");

    pick(&mut a, "Matcap");
    let doc = a.capture_layout().unwrap();
    a.apply_layout_doc(&doc).unwrap();
    show_top(&mut a);
    assert_eq!(a.shading_button_label(), "Matcap");
}

/// Starting Operandi: a flat view opens in Wireframe, or in Performance if
/// that's what it was left in, never in Quality. Perspective is as before.
#[test]
fn a_restart_starts_each_view_in_its_own_look() {
    for (view, left, opens) in [
        (View::Top, "Wireframe", "Wireframe"),
        (View::Top, "Performance", "Performance"),
        (View::Top, "Quality", "Wireframe"),
        (View::Perspective, "Wireframe", "Performance"),
        (View::Perspective, "Quality", "Performance"),
    ] {
        let mut a = fresh();
        a.camera.view = view;
        pick(&mut a, left);
        a.display.applied = None;
        a.start_views_on_new_look();
        assert_eq!(a.shading_button_label(), opens, "{view:?} left in {left}");
    }
}

/// Views Four Views made before, with the bare defaults nobody picked, take
/// the new start when Operandi opens with their layout.
#[test]
fn an_older_four_views_layout_takes_the_new_start() {
    let mut a = fresh();
    a.make_quad(0);
    let others: Vec<u32> = a
        .views
        .viewports()
        .into_iter()
        .filter(|&v| v != 0)
        .collect();
    for view in &others {
        a.displays
            .insert(*view, view_display::ViewDisplay::default());
    }
    let doc = a.capture_layout().unwrap();
    assert!(doc.to_json().contains("display"));
    a.apply_layout_doc(&doc).unwrap();
    a.start_views_on_new_look();
    for view in a.views.viewports() {
        a.activate_view(view);
        let start = if a.camera.view.is_flat() {
            "Wireframe"
        } else {
            "Performance"
        };
        assert_eq!(a.shading_button_label(), start);
    }
}

/// The style belongs to the view, not to its type: switching between
/// Perspective and Top keeps it both ways (FVS-01, measured).
#[test]
fn a_type_switch_keeps_the_style() {
    let mut a = fresh();
    for command in ["Top View", "Perspective View"] {
        a.execute(command);
        assert_eq!(a.shading_button_label(), "Performance", "{command}");
    }
    a.execute("Front View");
    a.display = a.new_view_display_in(a.camera.view);
    a.execute("Perspective View");
    assert_eq!(a.camera.view, View::Perspective);
    assert_eq!(a.shading_button_label(), "Wireframe");
}
