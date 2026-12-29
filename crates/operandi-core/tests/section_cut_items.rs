//! Section Cut items (section_cut.rs): Add Item, settings one undo step
//! each, locked items, and save and reopen.
use operandi_core::channels::{self, Target};
use operandi_core::item_list::AddItemKind;
use operandi_core::scene_items::section_cut::{SECTION_CUT_NAME, SectionCut};
use operandi_core::*;

fn new_cut(e: &mut Editor) -> u64 {
    e.dispatch(Command::AddItem(AddItemKind::SectionCut))
        .unwrap();
    e.scene.selection.item.unwrap()
}

fn settings(e: &Editor, id: u64) -> SectionCut {
    e.scene
        .item(id)
        .unwrap()
        .section_cut
        .as_deref()
        .unwrap()
        .clone()
}

#[test]
fn add_item_makes_one_in_one_undo_step() {
    let mut e = Editor::default();
    let before = e.scene.items.len();
    let id = new_cut(&mut e);
    let item = e.scene.item(id).unwrap();
    assert_eq!(item.name, SECTION_CUT_NAME);
    assert!(!item.is_mesh() && item.parent.is_none());
    assert_eq!(settings(&e, id), SectionCut::default());
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.items.len(), before);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(settings(&e, id), SectionCut::default());
}

#[test]
fn settings_change_one_undo_step_each() {
    let mut e = Editor::default();
    let id = new_cut(&mut e);
    let t = Target::Item(id);
    let steps = e.history.undo.len();
    channels::set(&mut e, t, "cutRadius", "2").unwrap();
    channels::set(&mut e, t, "cutOwnMaterial", "false").unwrap();
    channels::set(&mut e, t, "cutShowBox", "false").unwrap();
    assert_eq!(e.history.undo.len(), steps + 3);
    let changed = SectionCut {
        radius: 2.0,
        own_material: false,
        show_box: false,
    };
    assert_eq!(settings(&e, id), changed);
    channels::set(&mut e, t, "cutRadius", "-1").unwrap();
    assert_eq!(settings(&e, id).radius, 0.0, "a negative Radius becomes 0");
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(settings(&e, id), changed);
}

#[test]
fn it_saves_and_reopens() {
    let mut e = Editor::default();
    let plain = persistence::encode(&e.scene).unwrap();
    assert!(!String::from_utf8_lossy(&plain).contains("section_cut"));
    let id = new_cut(&mut e);
    channels::set(&mut e, Target::Item(id), "cutRadius", "3").unwrap();
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        doc["version"].as_u64().unwrap(),
        u64::from(scene_features::version_of("section_cut").unwrap())
    );
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(back.item(id), e.scene.item(id));
}
