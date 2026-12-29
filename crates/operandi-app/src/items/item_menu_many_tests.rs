//! #447: the Items list's Rename… on a multi-selection renames every
//! selected item when the inline edit is committed; a rename started any
//! other way still renames just its row.
use super::*;

fn three() -> (Operandi, [u64; 3]) {
    let mut a = Operandi::empty();
    for _ in 0..3 {
        a.run(Command::NewMesh);
    }
    let ids: Vec<u64> = a.editor.scene.items.iter().map(|i| i.id).collect();
    (a, [ids[0], ids[1], ids[2]])
}

fn rename(a: &mut Operandi, id: u64, name: &str) {
    let key = ItemKey::Item(a.scenes.active_tab().id, id);
    let ctx = Context::default();
    let mut ev = Some(TreeEvent::Rename {
        key,
        name: name.into(),
    });
    let _ = ctx.run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            if let Some(ev) = ev.take() {
                a.item_event(ui, ev, &[]);
            }
        });
    });
}

fn names(a: &Operandi) -> Vec<String> {
    a.editor
        .scene
        .items
        .iter()
        .map(|i| i.name.clone())
        .collect()
}

#[test]
fn menu_rename_on_a_multi_selection_renames_them_all() {
    let (mut a, [x, y, z]) = three();
    a.run(Command::SelectItems(vec![x, y]));
    // What the row menu's Rename… leaves for the inline edit.
    a.item_list.rename_many = a.rename_order(a.menu_targets(y), y);
    rename(&mut a, y, "Bolt");
    let n = names(&a);
    // The edited row takes the typed name, the others numbered ones.
    assert_eq!(&n[..2], ["Bolt (2)", "Bolt"], "{}", a.status);
    assert_ne!(n[2], "Bolt");
    assert!(
        a.item_list.rename_many.is_empty(),
        "the targets are used up"
    );
    assert_eq!(a.editor.scene.selected_items().len(), 2, "selection kept");
    // A later plain rename takes just its row.
    rename(&mut a, z, "Nut");
    assert_eq!(names(&a)[..2], ["Bolt (2)", "Bolt"]);
    assert_eq!(names(&a)[2], "Nut");
}

fn choose_residency_entry(app: &mut Operandi, item: u64, title: &str) {
    let entries = app.mesh_residency_entries(item);
    let [Entry::Item(entry)] = entries.as_slice() else {
        panic!("expected one residency entry, got {entries:?}");
    };
    assert_eq!(entry.title, format!("{title}\tMiddle-click Eye"));
    assert!(entry.enabled);
    app.run_mesh_row_menu_action(&Context::default(), item, entry.action);
    assert!(app.last_failure.is_none(), "{}", app.status);
}

#[test]
fn mesh_row_menu_unloads_and_loads_an_unselected_mesh() {
    let (mut app, [mesh, selected, _]) = three();
    app.run(Command::SelectItems(vec![selected]));

    choose_residency_entry(&mut app, mesh, "Show as Bounding Box");
    assert!(app.gpu_memory.manual_unloads.contains(&mesh));
    assert!(!app.gpu_memory.unloaded(selected));
    assert!(app.editor.scene.item(mesh).unwrap().visible);

    choose_residency_entry(&mut app, mesh, "Load into Viewport");
    assert!(!app.gpu_memory.unloaded(mesh));
    assert_eq!(app.editor.scene.selected_items(), vec![selected]);
}

#[test]
fn mesh_row_menu_applies_to_selected_meshes_in_a_mixed_selection() {
    let (mut app, [first, second, unselected]) = three();
    app.run(Command::NewCamera);
    let camera = app.editor.scene.active().unwrap().id;
    app.run(Command::SelectItems(vec![first, second, camera]));
    assert!(app.mesh_row_menu_entries(camera).is_empty());

    // Start with one box and one loaded mesh. The clicked row supplies the action.
    app.gpu_memory.stand_ins.insert(first);
    choose_residency_entry(&mut app, second, "Show as Bounding Box");
    assert!(app.gpu_memory.manual_unloads.contains(&first));
    assert!(app.gpu_memory.manual_unloads.contains(&second));
    assert!(!app.gpu_memory.unloaded(unselected));
    assert!(!app.gpu_memory.unloaded(camera));

    choose_residency_entry(&mut app, first, "Load into Viewport");
    assert!(app.gpu_memory.manual_unloads.is_empty());
    assert!(app.gpu_memory.stand_ins.is_empty());
    assert_eq!(app.editor.scene.selected_items().len(), 3);
}

#[test]
fn mesh_row_menu_loads_an_automatic_bounding_box() {
    let (mut app, [mesh, _, _]) = three();
    app.gpu_memory.stand_ins.insert(mesh);
    choose_residency_entry(&mut app, mesh, "Load into Viewport");
    assert!(!app.gpu_memory.unloaded(mesh));
}

#[test]
fn mesh_row_merge_and_unmerge() {
    let (mut app, [first, second, third]) = three();
    for id in [first, second] {
        let item = app.editor.scene.item_mut(id).unwrap();
        item.mesh = operandi_core::Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0)
            .unwrap()
            .into();
    }
    app.editor.synchronize_identities().unwrap();
    app.run(Command::SelectItems(vec![first, second]));
    for (title, count) in [("Merge Meshes", 2), ("Unmerge Mesh", 3)] {
        let target = app.editor.scene.active().unwrap().id;
        if title == "Unmerge Mesh" {
            app.run(Command::SelectItems(vec![third, target]));
        }
        let entries = app.mesh_row_menu_entries(target);
        let action = entries.iter().find_map(|entry| match entry {
            Entry::Item(item) if item.title == title && item.enabled => Some(item.action),
            _ => None,
        });
        app.run_mesh_row_menu_action(&Context::default(), target, action.expect(title));
        assert_eq!(app.editor.scene.items.len(), count, "{}", app.status);
    }
}
