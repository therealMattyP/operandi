//! Kit panels docked like Operandi's own (kit_panel_tab.rs): offered in the
//! "+" menu, Window > Panels and the zones, saved with the layout, in place
//! while their kit is off.
use crate::layouts_tests::{data_root, frames, launch};
use crate::panel_registry::{self, Category, PanelKind};
use crate::window_layout::kit_panel_tab::{self, KitPanelId};
use crate::window_pie::{Content, ZONE, Zone};
use crate::*;
use operandi_core::kit_folder::KitState;
use operandi_core::kit_panel;
use std::path::Path;

/// Tests that read kits take turns (kit_manager_tests.rs).
fn turn() -> std::sync::MutexGuard<'static, ()> {
    crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// Kit `id`, on, with one panel "Loom Settings".
fn put_kit(data: &Path, id: &str) {
    let dir = data.join("Kits").join(id);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("kit.toml"),
        format!(
            "[kit]\nid = \"{id}\"\nname = \"Loom\"\nversion = \"1.0.0\"\napi_version = 2\n\
             licence = \"MIT\"\nauthors = [\"Tester\"]\ndescription = \"A panel.\"\n\n\
             [[panel]]\nid = \"settings\"\nlabel = \"Loom Settings\"\n\n\
             [[panel.field]]\nkey = \"note\"\nlabel = \"Note\"\nkind = \"text\"\n"
        ),
    )
    .unwrap();
    turn_kit(data, id, true);
}

fn turn_kit(data: &Path, id: &str, on: bool) {
    let path = data.join("kits.toml");
    let mut state = KitState::read(&path);
    state.known.insert(id.into());
    if on {
        state.enabled.insert(id.into());
    } else {
        state.enabled.remove(id);
    }
    state.write(&path).unwrap();
}

/// Operandi started on `root` (the panel table is one per process, so a
/// restart in a test empties the kit's part of it).
fn start(root: &Path, id: &str) -> (Operandi, Context) {
    kit_panel::forget_kit(id);
    let ctx = Context::default();
    let mut a = launch(root, &ctx);
    a.load_kits();
    a.load_palettes();
    frames(&mut a, &ctx, 2);
    (a, ctx)
}

fn kind(id: &str) -> PanelKind {
    PanelKind::Kit(KitPanelId::new(&format!("{id}.settings")))
}

#[test]
fn a_kit_panels_saved_name_reads_back_and_other_names_dont() {
    let kind = kind("name_toy");
    let name = panel_registry::panel_type(kind).name;
    assert_eq!(name, "Kit Panel name_toy.settings");
    assert_eq!(layouts::kind_named(name), Some(kind));
    assert_eq!(Content::named(name), Some(Content::Panel(kind)));
    let text = serde_json::to_string(&Content::Panel(kind)).unwrap();
    assert_eq!(
        serde_json::from_str::<Content>(&text).unwrap(),
        Content::Panel(kind),
        "{text}"
    );
    assert_eq!(kit_panel_tab::kind_named("Kit Panel "), None);
    assert_eq!(
        kit_panel_tab::kind_named("Kit View name_toy.settings"),
        None
    );
    // With its kit off, people see the id.
    assert_eq!(kit_panel_tab::label(kind), "name_toy.settings");
}

#[test]
fn a_kit_panel_is_offered_docks_and_is_saved_with_the_layout() {
    let _turn = turn();
    let root = data_root();
    let id = "dock_toy";
    put_kit(&root, id);
    let kind = kind(id);
    let line = format!("operandi.panel.show kind:{{Kit Panel {id}.settings}}");
    {
        let (mut a, ctx) = start(&root, id);
        assert_eq!(a.kit_panel_kinds(), [kind]);
        let menu = panel_registry::menu(&a.kit_panel_kinds());
        let (_, utilities) = menu
            .iter()
            .find(|(c, _)| *c == Category::Utilities)
            .unwrap();
        assert!(utilities.iter().any(|t| t.kind == kind));
        assert!(!a.registry_panel_open(kind));
        a.execute(&line);
        frames(&mut a, &ctx, 2);
        assert!(a.registry_panel_open(kind), "{}", a.status);
        assert_eq!(kit_panel_tab::label(kind), "Loom Settings");
        // Its own window can be open beside it, as for any panel.
        a.execute(&format!("layout.window hash:kit.{id}.settings open:true"));
        frames(&mut a, &ctx, 2);
        assert!(a.registry_panel_open(kind));
        a.persist_layout_on_exit();
    }
    // Quit and launch: docked again.
    let (a, _) = start(&root, id);
    assert!(a.registry_panel_open(kind));
    drop(a);
    // With the kit off the tab keeps its place, and is saved again.
    turn_kit(&root, id, false);
    {
        let (mut a, ctx) = start(&root, id);
        assert!(a.registry_panel_open(kind), "the tab stays");
        assert!(a.kit_panel_kinds().is_empty(), "but isn't offered");
        frames(&mut a, &ctx, 2);
        a.persist_layout_on_exit();
    }
    turn_kit(&root, id, true);
    let (mut a, ctx) = start(&root, id);
    assert!(
        a.registry_panel_open(kind),
        "and is there with the kit back"
    );
    a.close_registry_panel(kind).unwrap();
    frames(&mut a, &ctx, 2);
    assert!(!a.registry_panel_open(kind));
    assert!(a.status.contains("Loom Settings"), "{}", a.status);
    kit_panel::forget_kit(id);
}

#[test]
fn a_kit_panel_that_isnt_there_cant_be_shown() {
    let (mut a, _) = {
        let _turn = turn();
        start(&data_root(), "none_toy")
    };
    a.execute("operandi.panel.show kind:{Kit Panel none_toy.settings}");
    assert!(a.status.contains("is its kit on?"), "{}", a.status);
    assert!(!a.registry_panel_open(kind("none_toy")));
}

#[test]
fn a_viewport_zone_shows_a_kit_panel() {
    let _turn = turn();
    let root = data_root();
    let id = "zone_toy";
    put_kit(&root, id);
    let (mut a, ctx) = start(&root, id);
    a.execute(&format!(
        "{ZONE} zone:{} show:{{Kit Panel {id}.settings}}",
        Zone::Lower.word()
    ));
    frames(&mut a, &ctx, 2);
    let pane = a.zone_pane(Zone::Lower).expect("the zone is open");
    assert_eq!(
        Operandi::pane_content(&a.views, pane),
        Some(Content::Panel(kind(id)))
    );
    assert!(a.status.contains("Loom Settings"), "{}", a.status);
    kit_panel::forget_kit(id);
}
