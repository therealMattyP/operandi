//! Reference items (USD roadmap step 4, #228): a file linked, not copied.
//! The linked file's items show in the evaluated scene under the
//! Reference item, the scene file keeps only the path, a missing file
//! leaves the item in place, Reload picks up changes, and Make Local turns
//! the contents into ordinary items as one undo step. USD files go through
//! the same path (the app registers the USD importer); these tests link
//! Operandi scenes and OBJ files, which core reads itself.
use glam::DVec3;
use operandi_core::evaluate::Purpose;
use operandi_core::reference_item::{self, ReferenceEdit, member_reference};
use operandi_core::*;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

fn scratch(name: &str) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "operandi-reference-{}-{}-{name}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// An Operandi scene with two boxes (the second a child of the first),
/// saved at `path`.
fn save_prop(path: &Path) {
    let mut e = Editor::default();
    for k in 0..2 {
        e.dispatch(Command::NewMesh).unwrap();
        let lo = DVec3::splat(k as f64 * 2.);
        e.scene.active_mut().unwrap().mesh = Mesh::box_mesh(lo, lo + DVec3::ONE, 0).unwrap().into();
    }
    let (a, b) = (e.scene.items[0].id, e.scene.items[1].id);
    e.scene.item_mut(b).unwrap().parent = Some(a);
    persistence::save(path, &e.scene).unwrap();
}

fn triangle_obj(path: &Path, x: f64) {
    std::fs::write(path, format!("v {x} 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n")).unwrap();
}

fn add(e: &mut Editor, file: &Path) -> u64 {
    e.dispatch(Command::Reference(ReferenceEdit::Add {
        file: s(file),
        parent: None,
    }))
    .unwrap();
    e.scene.selection.item.unwrap()
}

/// The evaluated (render and export) scene's items that came from `id`'s
/// file.
fn members(e: &Editor, id: u64) -> Vec<Item> {
    e.evaluated(Purpose::Final)
        .items
        .iter()
        .filter(|i| member_reference(i.id) == Some(id))
        .cloned()
        .collect()
}

#[test]
fn a_linked_file_shows_under_its_item_but_isnt_copied_into_the_scene() {
    let dir = scratch("show");
    let prop = dir.join("prop.opscene");
    save_prop(&prop);
    let mut e = Editor::default();
    let undo = e.history.undo.len();
    let id = add(&mut e, &prop);
    assert_eq!(e.history.undo.len(), undo + 1, "one undo step");
    let item = e.scene.item(id).unwrap();
    assert_eq!(item.name, "prop");
    assert!(item.is_group_locator() && item.mesh.faces.is_empty());
    assert_eq!(
        e.scene.items.len(),
        1,
        "the file's items aren't document items"
    );

    let shown = members(&e, id);
    assert_eq!(shown.len(), 2);
    assert!(shown.iter().all(|m| m.mesh.faces.len() == 6));
    // The file's hierarchy is kept below the Reference item.
    assert_eq!(shown[0].parent, Some(id));
    assert_eq!(shown[1].parent, Some(shown[0].id));
    // The viewport shows them too; picking keeps the document's items.
    let display = e.evaluated(Purpose::Display { base_edit: None });
    assert_eq!(display.items.len(), 3);
    assert_eq!(e.evaluated(Purpose::Pick).items.len(), 1);

    // Moving the Reference item moves what it shows.
    e.scene.item_mut(id).unwrap().transform.translation = DVec3::new(5., 0., 0.);
    let world = e
        .evaluated(Purpose::Final)
        .world_matrix(shown[0].id)
        .unwrap();
    assert!(
        world
            .transform_point3(DVec3::ZERO)
            .abs_diff_eq(DVec3::new(5., 0., 0.), 1e-9)
    );

    // Hidden, it shows nothing.
    e.scene.item_mut(id).unwrap().visible = false;
    assert!(members(&e, id).is_empty());

    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.items.is_empty());
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(members(&e, id).len(), 2);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn the_scene_file_keeps_the_path_not_the_geometry_as_version_84() {
    let dir = scratch("save");
    let prop = dir.join("prop.opscene");
    save_prop(&prop);
    let mut e = Editor::default();
    let id = add(&mut e, &prop);
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"].as_u64(), Some(84));
    assert_eq!(doc["scene"]["items"].as_array().unwrap().len(), 1);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(
        back.item(id).unwrap().reference.as_ref().unwrap().file,
        s(&prop)
    );
    assert_eq!(reference_item::expand(&back).unwrap().items.len(), 3);

    // A file that says it is older can't hold one.
    let mut old = doc.clone();
    old["version"] = 83.into();
    let err = persistence::decode(&serde_json::to_vec(&old).unwrap()).unwrap_err();
    assert!(err.contains("84"), "{err}");
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn inside_a_project_the_path_is_saved_relative_and_a_moved_project_finds_it() {
    let root = scratch("project");
    let a = root.join("A");
    std::fs::create_dir_all(a.join("assets")).unwrap();
    project::Project::create(&a, "A").unwrap();
    let prop = a.join("assets").join("prop.opscene");
    save_prop(&prop);
    let mut e = Editor::default();
    let id = add(&mut e, &prop);
    let scene_file = a.join("shot.opscene");
    persistence::save(&scene_file, &e.scene).unwrap();
    let text = std::fs::read_to_string(&scene_file).unwrap();
    assert!(text.contains("\"project:assets/prop.opscene\""), "{text}");

    std::fs::rename(&a, root.join("B")).unwrap();
    let moved = root.join("B");
    let back = persistence::load(&moved.join("shot.opscene")).unwrap();
    let file = &back.item(id).unwrap().reference.as_ref().unwrap().file;
    assert_eq!(Path::new(file), moved.join("assets").join("prop.opscene"));
    assert_eq!(reference_item::expand(&back).unwrap().items.len(), 3);
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn a_missing_file_keeps_the_item_and_the_scene_still_opens() {
    let dir = scratch("missing");
    let prop = dir.join("prop.opscene");
    save_prop(&prop);
    let mut e = Editor::default();
    let id = add(&mut e, &prop);
    let scene_file = dir.join("shot.opscene");
    persistence::save(&scene_file, &e.scene).unwrap();
    std::fs::remove_file(&prop).unwrap();
    reference_item::reload(&s(&prop));

    let back = persistence::load(&scene_file).unwrap();
    assert!(back.item(id).unwrap().reference.is_some());
    let err = reference_item::content(&s(&prop)).unwrap_err();
    assert!(err.contains("missing"), "{err}");
    let shown = reference_item::expand(&back).unwrap();
    assert_eq!(shown.items.len(), 1, "nothing shows for a missing file");

    // Adding a missing file is refused, with nothing changed.
    let mut e = Editor::default();
    let err = e
        .dispatch(Command::Reference(ReferenceEdit::Add {
            file: s(&dir.join("nope.usda")),
            parent: None,
        }))
        .unwrap_err();
    assert!(err.contains("missing"), "{err}");
    assert!(e.scene.items.is_empty() && e.history.undo.is_empty());
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn a_changed_file_is_noticed_and_reload_shows_the_new_version() {
    let dir = scratch("reload");
    let obj = dir.join("tri.obj");
    triangle_obj(&obj, 0.);
    let mut e = Editor::default();
    let id = add(&mut e, &obj);
    let first = members(&e, id);
    assert_eq!(first.len(), 1);
    assert!(!reference_item::changed_on_disk(&s(&obj)));

    // Rewrite with a later time stamp (some file systems keep whole
    // seconds).
    triangle_obj(&obj, -3.);
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
    std::fs::File::options()
        .write(true)
        .open(&obj)
        .unwrap()
        .set_modified(later)
        .unwrap();
    assert!(reference_item::changed_on_disk(&s(&obj)));
    assert_eq!(
        members(&e, id)[0].mesh.vertices,
        first[0].mesh.vertices,
        "kept until Reload"
    );

    reference_item::reload(&s(&obj));
    let now = members(&e, id);
    assert!(now[0].mesh.vertices.iter().any(|v| v.x == -3.));
    assert!(!reference_item::changed_on_disk(&s(&obj)));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn make_local_turns_the_contents_into_items_as_one_undo_step() {
    let dir = scratch("local");
    let prop = dir.join("prop.opscene");
    save_prop(&prop);
    let mut e = Editor::default();
    let id = add(&mut e, &prop);
    e.scene.item_mut(id).unwrap().transform.translation = DVec3::new(0., 4., 0.);
    let before = e.evaluated(Purpose::Final).into_owned();
    let undo = e.history.undo.len();
    e.dispatch(Command::Reference(ReferenceEdit::MakeLocal { item: id }))
        .unwrap();
    assert_eq!(e.history.undo.len(), undo + 1);
    assert!(e.scene.item(id).unwrap().reference.is_none());
    let meshes: Vec<&Item> = e.scene.items.iter().filter(|i| i.is_mesh()).collect();
    assert_eq!(meshes.len(), 2);
    assert_eq!(meshes[0].parent, Some(id));
    assert_eq!(meshes[1].parent, Some(meshes[0].id));
    // Each box is where it showed while referenced.
    let shown: Vec<&Item> = before
        .items
        .iter()
        .filter(|i| member_reference(i.id) == Some(id))
        .collect();
    for (local, was) in meshes.iter().zip(&shown) {
        let now = e.scene.world_matrix(local.id).unwrap();
        let then = before.world_matrix(was.id).unwrap();
        assert!(now.abs_diff_eq(then, 1e-9));
    }
    assert!(members(&e, id).is_empty(), "nothing referenced any more");

    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.item(id).unwrap().reference.is_some());
    assert_eq!(e.scene.items.len(), 1);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(e.scene.items.iter().filter(|i| i.is_mesh()).count(), 2);

    // Only a Reference item can be made local.
    let mesh = e.scene.items.iter().find(|i| i.is_mesh()).unwrap().id;
    assert!(
        e.dispatch(Command::Reference(ReferenceEdit::MakeLocal { item: mesh }))
            .is_err()
    );
    std::fs::remove_dir_all(dir).ok();
}

/// A new Reference item goes to the top of the scene whatever is
/// selected, or under the item `parent` names (Jason, 2026-12-13: placing
/// it next to the selection nested every new part inside the last one).
#[test]
fn a_reference_goes_to_the_top_or_under_its_parent_never_next_to_the_selection() {
    let dir = scratch("parent");
    let prop = dir.join("prop.opscene");
    save_prop(&prop);
    let mut e = Editor::default();
    let first = add(&mut e, &prop);
    // A child of the first is selected: the next one still goes to the top.
    e.dispatch(Command::NewMesh).unwrap();
    let child = e.scene.selection.item.unwrap();
    e.scene.set_parent(child, Some(first), false).unwrap();
    e.dispatch(Command::SelectItem(Some(child))).unwrap();
    let second = add(&mut e, &prop);
    assert_eq!(e.scene.item(second).unwrap().parent, None);
    // Under a parent: its child, the file showing in the parent's place.
    e.scene.item_mut(first).unwrap().transform.translation = DVec3::new(5., 0., 0.);
    e.dispatch(Command::Reference(ReferenceEdit::Add {
        file: s(&prop),
        parent: Some(first),
    }))
    .unwrap();
    let third = e.scene.selection.item.unwrap();
    assert_eq!(e.scene.item(third).unwrap().parent, Some(first));
    assert_eq!(
        e.scene.item(third).unwrap().transform.translation,
        DVec3::ZERO
    );
    // A missing parent is refused, nothing changed.
    let undo = e.history.undo.len();
    let err = e
        .dispatch(Command::Reference(ReferenceEdit::Add {
            file: s(&prop),
            parent: Some(9999),
        }))
        .unwrap_err();
    assert!(err.contains("9999"), "{err}");
    assert_eq!(e.history.undo.len(), undo);
    std::fs::remove_dir_all(dir).ok();
}

/// The `reference.*` commands run without a window (bridge, scripts):
/// add with a parent, reload one item or one file, Make Local by id.
#[test]
fn reference_commands_run_headless() {
    let dir = scratch("headless");
    let (a, b) = (dir.join("a.opscene"), dir.join("b.opscene"));
    save_prop(&a);
    save_prop(&b);
    let run = |e: &mut Editor, line: serde_json::Value| {
        let serde_json::Value::Object(m) = line["args"].clone() else {
            unreachable!()
        };
        command_exec::run(e, line["name"].as_str().unwrap(), &m)
    };
    let mut e = Editor::default();
    run(
        &mut e,
        serde_json::json!({"name": "reference.add", "args": {"filename": s(&a)}}),
    )
    .unwrap();
    let ra = e.scene.selection.item.unwrap();
    run(
        &mut e,
        serde_json::json!({"name": "reference.add", "args": {"filename": s(&b), "parent": ra}}),
    )
    .unwrap();
    let rb = e.scene.selection.item.unwrap();
    assert_eq!(e.scene.item(rb).unwrap().parent, Some(ra));
    assert!(
        run(
            &mut e,
            serde_json::json!({"name": "reference.add", "args": {}})
        )
        .is_err()
    );

    // Reload by item and by file; a file no item links is an error.
    let undo = e.history.undo.len();
    run(
        &mut e,
        serde_json::json!({"name": "reference.reload", "args": {"item": rb}}),
    )
    .unwrap();
    run(
        &mut e,
        serde_json::json!({"name": "reference.reload", "args": {"filename": s(&a)}}),
    )
    .unwrap();
    assert_eq!(e.history.undo.len(), undo, "Reload isn't an undo step");
    let err = run(
        &mut e,
        serde_json::json!({"name": "reference.reload", "args": {"filename": "/nope.opscene"}}),
    )
    .unwrap_err();
    assert!(err.contains("No Reference item links"), "{err}");
    let err = run(
        &mut e,
        serde_json::json!({"name": "reference.reload", "args": {"item": 9999}}),
    )
    .unwrap_err();
    assert!(err.contains("isn't a Reference item"), "{err}");

    // Make Local by id, whatever is selected.
    e.dispatch(Command::SelectItem(None)).unwrap();
    run(
        &mut e,
        serde_json::json!({"name": "reference.makeLocal", "args": {"item": ra}}),
    )
    .unwrap();
    assert!(e.scene.item(ra).unwrap().reference.is_none());
    assert!(e.scene.item(rb).unwrap().reference.is_some());
    std::fs::remove_dir_all(dir).ok();
}
