//! The Items list opens as it was left: the rows folded on Save are saved
//! with the scene and folded again on Open. Folding a row doesn't make the
//! scene need saving.
use crate::tests::box_app;
use crate::*;

#[test]
fn folded_rows_are_saved_and_folded_again_on_open() {
    let dir = std::env::temp_dir().join(format!("operandi-folded-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("Folded.opscene");
    let mut a = box_app();
    let id = a.editor.scene.active().unwrap().id;
    a.collapsed_items.insert(id);
    // An item no longer in the scene isn't saved.
    a.collapsed_items.insert(u64::MAX);
    assert!(a.save(path.clone()), "{}", a.status);
    assert!(!a.dirty());
    let saved = persistence::load(&path).unwrap();
    assert_eq!(saved.folded_items, [id].into());
    // Unfolding after Save leaves the scene as saved.
    a.collapsed_items.clear();
    assert!(!a.dirty());

    let mut b = Operandi::empty();
    b.open_loaded(path.clone(), saved);
    assert_eq!(b.collapsed_items, [id].into());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_scene_with_nothing_folded_opens_with_everything_open() {
    let dir = std::env::temp_dir().join(format!("operandi-unfolded-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("Open.opscene");
    let mut a = box_app();
    assert!(a.save(path.clone()), "{}", a.status);
    let saved = persistence::load(&path).unwrap();
    assert!(saved.folded_items.is_empty());
    let mut b = Operandi::empty();
    b.collapsed_items.insert(7);
    b.open_loaded(path.clone(), saved);
    assert!(b.collapsed_items.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}
