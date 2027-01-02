//! A kit renderer's settings on the Render item (renderer_settings_ui.rs):
//! its own tabs, drop-downs, greyed and hidden rows, units and the item's
//! name.
use crate::render_item_ui::{FRAME_TAB, SETTINGS_TAB, TABS};
use crate::render_item_ui_tests::{click, field_rects, renderer_panel};
use crate::shading_panel::ShaderKey;
use crate::*;
use operandi_core::kit_render::{self, RendererSetting, SettingValue};

const SETTINGS: &str = r#"[
 {"key": "samples", "label": "Samples", "type": "int", "default": 16, "min": 1, "max": 64},
 {"key": "mode", "label": "Mode", "type": "string", "default": "path", "tab": "Kernel",
  "section": "Tracing", "choices": ["path", {"value": "pt", "label": "Photon Tracing"}]},
 {"key": "photons", "label": "Photons", "type": "bool", "default": false, "tab": "Kernel",
  "section": "Tracing", "enabled_by": {"key": "mode", "is": ["pt"]}},
 {"key": "gamma", "label": "Gamma", "type": "float", "default": 0.5, "tab": "Preview",
  "min": 0, "max": 1, "unit": "percent"}]"#;

/// The panel with `fake.fast` picked, its settings [`SETTINGS`].
fn panel() -> (Operandi, Context) {
    let (mut a, ctx, mut renderer) = renderer_panel();
    renderer.settings = serde_json::from_str::<Vec<RendererSetting>>(SETTINGS).unwrap();
    kit_render::set_kit_renderers(vec![renderer]);
    a.execute("operandi.render.renderer name:fake.fast");
    (a, ctx)
}

fn stored(a: &Operandi, key: &str) -> Option<SettingValue> {
    let settings = &a.editor.scene.render.renderer_settings;
    settings.get("fake.fast")?.get(key).cloned()
}

#[test]
fn a_kit_renderer_s_tabs_come_after_settings_and_go_with_it() {
    let _turn = crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let (mut a, ctx) = panel();
    // A tab the Render item already has takes the renderer's name.
    let tabs = a.property_tabs();
    assert_eq!(tabs[..4], ["Frame", SETTINGS_TAB, "Kernel", "Fast Preview"]);
    assert_eq!(tabs[4..], TABS[2..]);
    let rects = field_rects(&mut a, &ctx);
    assert!(rects.contains_key("Samples") && !rects.contains_key("Mode"));
    a.properties_tab = "Kernel".into();
    let rects = field_rects(&mut a, &ctx);
    assert!(rects.contains_key("Mode") && !rects.contains_key("Samples"));
    a.properties_tab = "Fast Preview".into();
    assert!(field_rects(&mut a, &ctx).contains_key("Gamma"));
    a.properties_tab = "Preview".into();
    assert!(field_rects(&mut a, &ctx).contains_key("Convergence Target"));
    // Back to Cycles: its tabs go, and a shown one gives way to the first.
    a.properties_tab = "Kernel".into();
    a.execute("operandi.render.renderer name:cycles");
    assert_eq!(a.property_tabs(), TABS);
    assert!(field_rects(&mut a, &ctx).contains_key("Frame Width"));
    kit_render::set_kit_renderers(Vec::new());
}

#[test]
fn a_greyed_out_row_stays_in_place_and_takes_no_clicks() {
    let _turn = crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let (mut a, ctx) = panel();
    a.properties_tab = "Kernel".into();
    let grey = field_rects(&mut a, &ctx)["Photons"];
    click(&mut a, &ctx, grey.center());
    assert_eq!(stored(&a, "photons"), None);
    a.execute("operandi.render.rendererSetting key:mode value:pt");
    let live = field_rects(&mut a, &ctx)["Photons"];
    assert_eq!(live, grey, "rows never move (UIC-92)");
    click(&mut a, &ctx, live.center());
    kit_render::set_kit_renderers(Vec::new());
    assert_eq!(stored(&a, "photons"), Some(SettingValue::Bool(true)));
}

#[test]
fn a_hidden_row_goes_with_its_section_and_tab_and_comes_back_as_it_was() {
    let _turn = crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let (mut a, ctx, mut renderer) = renderer_panel();
    renderer.settings = serde_json::from_str(
        r#"[
 {"key": "view", "label": "Kit View", "type": "string", "default": "plain", "choices": ["plain", "npr"]},
 {"key": "dots", "label": "Dots", "type": "bool", "default": false, "section": "Drawing",
  "shown_by": {"key": "view", "is": ["npr"]}},
 {"key": "paper", "label": "Paper", "type": "bool", "default": false, "tab": "Paper",
  "shown_by": {"key": "view", "is": ["npr"]}}]"#,
    )
    .unwrap();
    kit_render::set_kit_renderers(vec![renderer]);
    a.execute("operandi.render.renderer name:fake.fast");
    a.properties_tab = SETTINGS_TAB.into();
    let below = "Maximum Quality";
    let plain = field_rects(&mut a, &ctx);
    assert!(plain.contains_key("Kit View") && !plain.contains_key("Dots"));
    assert!(!a.property_tabs().contains(&"Paper"));
    a.execute("operandi.render.rendererSetting key:view value:npr");
    let npr = field_rects(&mut a, &ctx);
    assert!(npr[below].top() > plain[below].top());
    assert!(a.property_tabs().contains(&"Paper"));
    click(&mut a, &ctx, npr["Dots"].center());
    assert_eq!(stored(&a, "dots"), Some(SettingValue::Bool(true)));
    // The section's title goes too: the rows below are where they were.
    a.execute("operandi.render.rendererSetting key:view value:plain");
    let again = field_rects(&mut a, &ctx);
    assert!(!again.contains_key("Dots"));
    assert_eq!(again[below], plain[below]);
    assert_eq!(stored(&a, "dots"), Some(SettingValue::Bool(true)));
    // The same rows in the 3D view's Viewport Properties.
    let live = |a: &mut Operandi| {
        crate::ui_inventory::take_rects();
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                a.live_renderer_rows(ui, kit_render::renderer("fake.fast").unwrap());
            });
        });
        crate::ui_inventory::take_rects()
    };
    let rows = live(&mut a);
    assert!(rows.contains_key("Kit View") && !rows.contains_key("Dots"));
    a.execute("operandi.render.rendererSetting key:view value:npr");
    let rows = live(&mut a);
    assert!(rows.contains_key("Dots") && rows.contains_key("Paper"));
    kit_render::set_kit_renderers(Vec::new());
}

#[test]
fn the_render_row_is_named_after_the_kit_renderer() {
    let _turn = crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let (mut a, _ctx) = panel();
    let name = |a: &Operandi| {
        let rows = a.shading_tree_rows();
        let row = rows.iter().find(|r| r.key == ShaderKey::Section("Render"));
        row.unwrap().name.clone()
    };
    assert_eq!(name(&a), "Fast Renderer");
    a.run(Command::Undo);
    assert_eq!(name(&a), "Render");
    kit_render::set_kit_renderers(Vec::new());
}

#[test]
fn maximum_quality_greys_out_for_a_renderer_with_its_own_samples() {
    let _turn = crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let (mut a, ctx) = panel();
    a.properties_tab = SETTINGS_TAB.into();
    let why = |a: &Operandi| crate::render_item_ui::samples_unused(&a.editor.scene.render);
    let live = field_rects(&mut a, &ctx)["Maximum Quality"];
    assert_eq!(why(&a), None);
    let mut renderer = kit_render::renderer("fake.fast").unwrap();
    renderer.ignores = vec!["samples".into()];
    kit_render::set_kit_renderers(vec![renderer]);
    assert_eq!(why(&a).as_deref(), Some("Not used by Fast"));
    let grey = field_rects(&mut a, &ctx)["Maximum Quality"];
    assert_eq!(live, grey, "rows never move (UIC-92)");
    a.execute("operandi.render.renderer name:cycles");
    assert_eq!(why(&a), None);
    kit_render::set_kit_renderers(Vec::new());
}

#[test]
fn transparent_background_is_live_for_a_renderer_that_uses_it() {
    use kit_render::TRANSPARENT_BACKGROUND;
    let _turn = crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let (mut a, ctx) = panel();
    a.properties_tab = FRAME_TAB.into();
    let row = "Transparent Background";
    let why = |a: &Operandi| {
        crate::render_item_ui::cycles_row_unused(&a.editor.scene.render, TRANSPARENT_BACKGROUND)
    };
    let on = |a: &Operandi| a.editor.scene.render.cycles.transparent_background;
    let grey = field_rects(&mut a, &ctx)[row];
    assert_eq!(why(&a), Some(crate::render_item_ui::CYCLES_ONLY));
    click(&mut a, &ctx, grey.center());
    assert!(!on(&a), "a grey row takes no click");
    let mut renderer = kit_render::renderer("fake.fast").unwrap();
    renderer.uses = vec![TRANSPARENT_BACKGROUND.into()];
    kit_render::set_kit_renderers(vec![renderer]);
    assert_eq!(why(&a), None);
    let live = field_rects(&mut a, &ctx)[row];
    assert_eq!(live, grey, "rows never move (UIC-92)");
    click(&mut a, &ctx, live.center());
    assert!(on(&a));
    // The snapshot doesn't carry the rows under it, so they stay grey.
    let glass = field_rects(&mut a, &ctx)["Transparent Glass"];
    click(&mut a, &ctx, glass.center());
    assert!(!a.editor.scene.render.cycles.transparent_glass);
    a.execute("operandi.render.renderer name:cycles");
    assert_eq!(why(&a), None);
    assert!(on(&a), "the row keeps its value");
    kit_render::set_kit_renderers(Vec::new());
}

#[test]
fn a_file_row_has_a_browse_button_whose_choice_is_one_undo_step() {
    let _turn = crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let (mut a, ctx, mut renderer) = renderer_panel();
    renderer.settings = serde_json::from_str(
        r#"[{"key": "lut", "label": "LUT", "type": "string", "default": "", "file": true},
            {"key": "view", "label": "View", "type": "string", "default": "", "choices_change": true}]"#,
    )
    .unwrap();
    renderer.settings[1].choices =
        serde_json::from_str(r#"[{"value": "", "label": "Default"}]"#).unwrap();
    renderer.buttons = serde_json::from_str(
        r#"[{"label": "New Mesh", "command": "mesh.new"},
            {"label": "Look Up", "command": "nobody.home"},
            {"label": "Needs LUT", "command": "mesh.new", "enabled_by": "lut"}]"#,
    )
    .unwrap();
    kit_render::set_kit_renderers(vec![renderer]);
    a.execute("operandi.render.renderer name:fake.fast");
    let steps = a.editor.history.undo.len();
    let path = std::path::Path::new("/a folder/it's \"new\".cube");
    a.renderer_setting_file_chosen("fake.fast", "lut", path);
    let kept = SettingValue::Text(path.to_string_lossy().into_owned());
    assert_eq!(stored(&a, "lut"), Some(kept));
    assert_eq!(a.editor.history.undo.len(), steps + 1);
    a.run(Command::Undo);
    assert_eq!(stored(&a, "lut"), None);
    // A value the kit doesn't offer stays when the panel draws.
    a.execute("operandi.render.rendererSetting key:view value:Filmic");
    let rects = field_rects(&mut a, &ctx);
    assert_eq!(
        stored(&a, "view"),
        Some(SettingValue::Text("Filmic".into()))
    );
    assert!(rects["Browse…"].top() > rects["LUT"].top());
    assert!(rects["Browse…"].top() < rects["View"].top());
    // Buttons come under the rows; a grey one takes no clicks.
    let items = a.editor.scene.items.len();
    for label in ["Look Up", "Needs LUT"] {
        assert!(rects[label].top() > rects["View"].top());
        click(&mut a, &ctx, rects[label].center());
    }
    assert_eq!(a.editor.scene.items.len(), items);
    click(&mut a, &ctx, rects["New Mesh"].center());
    kit_render::set_kit_renderers(Vec::new());
    assert_eq!(a.editor.scene.items.len(), items + 1);
}
