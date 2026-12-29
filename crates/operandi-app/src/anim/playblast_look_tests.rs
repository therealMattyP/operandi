//! What a playblast records unselected meshes in (playblast_look.rs).
use crate::tests::{box_app, draw};
use crate::view::view_display::{Group, Include, Settings, Style};
use crate::*;

/// The inactive and active looks, and the settings, while `a` records;
/// checks that both are back as they were afterwards.
fn recorded(a: &mut Operandi, name: &str) -> [Option<Group>; 2] {
    let ctx = Context::default();
    let frame = |a: &mut Operandi| {
        let _ = draw(a, &ctx, egui::vec2(1400., 900.), vec![]);
    };
    frame(a);
    let before: (Settings, _) = (a.display.settings, a.projected_looks());
    let folder = format!("operandi-pb-look-{name}-{}", std::process::id());
    let dir = std::env::temp_dir().join(folder);
    let _ = std::fs::remove_dir_all(&dir);
    a.execute(&format!(
        "operandi.view.playblast start:0 end:2 format:images open:false folder:{{{}}}",
        dir.display()
    ));
    frame(a);
    frame(a);
    assert!(a.playblasting(), "{}", a.status);
    let looks = a.projected_looks();
    let mut settings = a.display.settings;
    settings.recording_one_look = false;
    assert_eq!(settings, before.0, "the settings stay");
    a.execute("operandi.render.cancelRange");
    frame(a);
    frame(a);
    assert_eq!((a.display.settings, a.projected_looks()), before);
    let _ = std::fs::remove_dir_all(&dir);
    looks
}

fn fresh() -> Operandi {
    let mut a = box_app();
    a.display = a.new_view_display();
    a
}

fn styles(looks: [Option<Group>; 2]) -> [Option<Style>; 2] {
    looks.map(|look| look.map(|g| g.style))
}

/// The graphics card's looks take the same choice, wire colour included.
#[test]
fn a_new_view_records_every_mesh_like_the_active_one() {
    let mut a = fresh();
    assert_eq!(a.display.settings.inactive.style, Style::Wireframe);
    let [inactive, active] = recorded(&mut a, "new");
    assert_eq!(inactive, active);
    assert_eq!(active.unwrap().style, Style::Advanced);

    a.display.settings.recording_one_look = true;
    let [active, inactive] = crate::gpu::Look::pair(&a.display, operandi_core::Mode::Item);
    assert_eq!(active.style, inactive.style);
    assert_eq!(active.plain_wire, inactive.plain_wire);
}

#[test]
fn every_built_in_preset_records_one_look() {
    for preset in crate::view::view_display::built_in() {
        let mut a = fresh();
        a.execute(&format!("Viewport Preset {}", preset.name));
        let [inactive, active] = recorded(&mut a, "built-in");
        assert_eq!(inactive, active, "{}", preset.name);
    }
}

#[test]
fn a_chosen_inactive_style_records_as_chosen() {
    let mut a = fresh();
    a.set_inactive_style(Style::Gooch);
    let chosen = [Some(Style::Gooch), Some(Style::Advanced)];
    assert_eq!(styles(recorded(&mut a, "chosen")), chosen);
    // It stays chosen through a preset switch.
    a.execute("Viewport Preset Quality");
    assert_eq!(styles(recorded(&mut a, "switched")), chosen);
}

#[test]
fn a_saved_presets_inactive_style_records_as_saved() {
    let mut a = fresh();
    let all = Include {
        drawing: true,
        active: true,
        inactive: true,
    };
    let settings = a.display.settings;
    a.view_presets.save("Mine", &settings, all).unwrap();
    a.execute("Viewport Preset Mine");
    let saved = [Some(Style::Wireframe), Some(Style::Advanced)];
    assert_eq!(styles(recorded(&mut a, "saved")), saved);
}

#[test]
fn hidden_inactive_meshes_stay_hidden() {
    let mut a = fresh();
    a.display.settings.drawing.inactive_invisible = true;
    a.display.settings.recording_one_look = true;
    assert_eq!(a.display.group(false), None);
}
