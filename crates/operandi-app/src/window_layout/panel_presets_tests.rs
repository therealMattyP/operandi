//! Panel presets in the Properties header (panel_presets.rs): One Tab
//! saves the rows of the tab on show, All Tabs every tab's (drawn unseen),
//! and loading puts the values onto another item of the kind as one undo
//! step; saved presets survive a restart.
use crate::panel_presets::Pending;
use crate::tests::{box_app, draw};
use crate::*;
use operandi_core::animation::{self, ChannelKey};

const SIZE: Vec2 = vec2(1400., 900.);

fn frame(a: &mut Operandi, ctx: &Context) {
    draw(a, ctx, SIZE, vec![]);
}
fn read(a: &Operandi, item: u64, name: &str) -> f64 {
    animation::read(&a.editor.scene, &ChannelKey::new(item, name)).unwrap()
}
fn select_only(a: &mut Operandi, item: u64) {
    a.run(Command::SelectItem(Some(item)));
    assert_eq!(a.editor.scene.active().map(|i| i.id), Some(item));
}
/// Box app with Properties on its first item tab ("Mesh").
fn app() -> (Operandi, Context, u64) {
    let mut a = box_app();
    let ctx = Context::default();
    let id = a.editor.scene.active().unwrap().id;
    a.properties_tab = "Mesh".into();
    frame(&mut a, &ctx);
    (a, ctx, id)
}
fn save(a: &mut Operandi, ctx: &Context, name: &str, one_tab: bool, tabs: &[&str]) {
    a.value_presets.panel.pending = Some(Pending::Save {
        name: name.into(),
        one_tab,
        tabs: tabs.iter().map(|t| t.to_string()).collect(),
    });
    frame(a, ctx);
    assert!(
        a.value_presets.panel.pending.is_none(),
        "run where Properties draws"
    );
}

#[test]
fn the_header_names_the_kind_and_draws_its_menus() {
    let (mut a, ctx, _) = app();
    let (key, label) = a.panel_preset_kind().expect("a mesh has presets");
    assert_eq!((key.as_str(), label.as_str()), ("Item/Mesh", "Mesh"));
    crate::ui_inventory::take_rects();
    frame(&mut a, &ctx);
    let rects = crate::ui_inventory::take_rects();
    for menu in ["Presets ⏷", "One Tab ⏷", "All Tabs ⏷"] {
        assert!(
            rects.contains_key(&format!("panel preset {menu}")),
            "{menu} drawn: {:?}",
            rects.keys().collect::<Vec<_>>()
        );
    }
}

/// UIC-103: the three menus' names keep a clear gap between them.
#[test]
fn the_header_menus_do_not_run_together() {
    let (mut a, ctx, _) = app();
    crate::ui_inventory::take_rects();
    frame(&mut a, &ctx);
    let rects = crate::ui_inventory::take_rects();
    let menu = |name: &str| rects[&format!("panel preset {name}")];
    let row = [menu("Presets ⏷"), menu("One Tab ⏷"), menu("All Tabs ⏷")];
    for pair in row.windows(2) {
        let gap = pair[1].left() - pair[0].right();
        assert!(gap >= crate::panel_presets::MENU_GAP - 0.5, "gap {gap}");
    }
}

#[test]
fn one_tab_saves_the_shown_rows_and_loads_onto_another_item() {
    let (mut a, ctx, first) = app();
    {
        let t = &mut a.editor.scene.item_mut(first).unwrap().transform;
        t.translation.x = 0.5;
        t.rotation.y = 25.;
    }
    frame(&mut a, &ctx);
    let moved_x = read(&a, first, "pos.X");
    let turned = read(&a, first, "rot.Y");
    assert!(moved_x != 0. && turned != 0.);
    let name = r#"Moved {left "a""#;
    save(&mut a, &ctx, name, true, &["Mesh"]);
    let presets = a.value_presets.panel.store.of("Item/Mesh").to_vec();
    assert_eq!(presets.len(), 1, "{}", a.status);
    assert!(presets[0].one_tab);
    assert_eq!(presets[0].tabs, ["Mesh"]);
    assert_eq!(presets[0].value("pos.X"), Some(moved_x));

    a.run(Command::NewMesh);
    let second = a.editor.scene.active().unwrap().id;
    assert_ne!(second, first);
    select_only(&mut a, second);
    frame(&mut a, &ctx);
    // A headless editor with different selection and no preset store.
    let mut replay = Editor {
        scene: a.editor.scene.clone(),
        ..Default::default()
    };
    replay.dispatch(Command::SelectItem(Some(first))).unwrap();
    let undo = a.editor.history.undo.len();
    a.value_presets.panel.pending = Some(Pending::Load(0));
    frame(&mut a, &ctx);
    assert_eq!(read(&a, second, "pos.X"), moved_x, "{}", a.status);
    assert_eq!(read(&a, second, "rot.Y"), turned);
    assert_eq!(a.editor.history.undo.len(), undo + 1, "one undo step");
    let step = a.editor.history.undo.last().unwrap();
    assert_eq!(step.label, format!("Load Preset {name}"));
    let [record] = step.records.0.as_slice() else {
        panic!("the load should have one command record");
    };
    assert!(record.ok);
    assert_eq!(record.class, operandi_core::CommandClass::Undoable);
    assert_eq!(record.source, operandi_core::Source::Menu);
    assert_eq!(a.status, format!("Loaded preset \"{name}\""));
    operandi_core::command_line::run_line(&mut replay, &record.line)
        .expect("the recorded command is registered")
        .expect("replay applies with no preset store");
    for (item, channel) in [(first, "pos.X"), (second, "pos.X"), (second, "rot.Y")] {
        let key = ChannelKey::new(item, channel);
        assert_eq!(
            animation::read(&replay.scene, &key),
            animation::read(&a.editor.scene, &key)
        );
    }
    a.run(Command::Undo);
    assert_eq!(read(&a, second, "pos.X"), 0.);
    a.run(Command::Redo);
    assert_eq!(read(&a, second, "pos.X"), moved_x);
}

#[test]
fn all_tabs_requires_one_selected_item() {
    let (mut a, _, first) = app();
    assert!(a.panel_all_tabs_enabled());
    a.run(Command::NewMesh);
    let second = a.editor.scene.active().unwrap().id;
    a.run(Command::SelectItems(vec![first, second]));
    assert!(a.panel_preset_kind().is_some());
    assert!(!a.panel_all_tabs_enabled());
}

#[test]
fn all_tabs_holds_tabs_that_are_not_on_show() {
    let (mut a, ctx, _) = app();
    let tabs = a.property_tabs();
    assert!(tabs.len() > 1, "{tabs:?}");
    let owned: Vec<&str> = tabs.to_vec();
    save(&mut a, &ctx, "Everything", false, &owned);
    let preset = a.value_presets.panel.store.of("Item/Mesh")[0].clone();
    assert!(!preset.one_tab);
    assert!(
        preset.tabs.len() > 1,
        "more than the shown tab: {:?}",
        preset.tabs
    );
    assert_eq!(a.properties_tab, "Mesh", "the tab on show stays");
}

#[test]
fn saved_presets_survive_a_restart_and_delete() {
    let (mut a, ctx, _) = app();
    save(&mut a, &ctx, "Keep", true, &["Mesh"]);
    let path = a.environment.paths().panel_presets();
    let back = operandi_core::preset::channel_presets::ChannelPresets::load(&path);
    assert_eq!(back, a.value_presets.panel.store);
    // A new app on the same data folder reads them when Properties draws.
    let mut again = Operandi::empty_at(a.environment.paths().data_root().to_path_buf());
    again.run(Command::NewMesh);
    again.properties_tab = "Mesh".into();
    assert!(!again.value_presets.panel.loaded);
    frame(&mut again, &Context::default());
    assert!(again.value_presets.panel.loaded);
    assert_eq!(again.value_presets.panel.store, back);
    assert!(a.value_presets.panel.store.delete("Item/Mesh", 0));
    a.save_panel_presets();
    let back = operandi_core::preset::channel_presets::ChannelPresets::load(&path);
    assert!(back.of("Item/Mesh").is_empty());
}

#[test]
fn a_blank_tab_or_nothing_selected_saves_nothing() {
    let (mut a, ctx, _) = app();
    save(&mut a, &ctx, "None", true, &["No Such Tab"]);
    assert!(a.value_presets.panel.store.of("Item/Mesh").is_empty());
    assert!(a.status.contains("Nothing here"), "{}", a.status);
    a.run(Command::SelectItem(None));
    frame(&mut a, &ctx);
    assert!(
        a.panel_preset_kind().is_none(),
        "no header without a selection"
    );
}

/// Any kind takes part without its own preset code: a spot light's tab
/// saves its light rows and loads them onto another spot light, and the
/// mesh's presets aren't offered for it.
#[test]
fn a_light_tab_saves_and_loads_like_a_mesh_tab() {
    use operandi_core::camera_light::LightKind;
    let (mut a, ctx, _) = app();
    save(&mut a, &ctx, "Mesh only", true, &["Mesh"]);
    a.run(Command::NewLight(LightKind::Spot));
    let first = a.editor.scene.active().unwrap().id;
    let tab = a.property_tabs()[0].to_owned();
    a.properties_tab = tab.clone();
    frame(&mut a, &ctx);
    let (key, label) = a.panel_preset_kind().unwrap();
    assert_eq!(key, format!("Item/{tab}"));
    assert_eq!(label, tab);
    save(&mut a, &ctx, "Bright", true, &[&tab]);
    let preset = a.value_presets.panel.store.of(&key)[0].clone();
    assert!(!preset.values.is_empty(), "{}", a.status);
    let (channel, value) = (preset.values[0].channel.clone(), preset.values[0].value);

    a.run(Command::NewLight(LightKind::Spot));
    let second = a.editor.scene.active().unwrap().id;
    assert_ne!(first, second);
    // Change the second light's first saved channel, then load.
    let changed = value + 1.;
    animation::write(
        &mut a.editor.scene,
        &ChannelKey::new(second, &channel),
        changed,
    )
    .unwrap();
    assert_eq!(read(&a, second, &channel), changed);
    frame(&mut a, &ctx);
    a.value_presets.panel.pending = Some(Pending::Load(0));
    frame(&mut a, &ctx);
    assert_eq!(read(&a, second, &channel), value, "{}", a.status);
    assert_eq!(a.value_presets.panel.store.of("Item/Mesh").len(), 1);
}
