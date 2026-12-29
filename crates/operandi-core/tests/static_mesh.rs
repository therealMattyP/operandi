//! Static Mesh items (huge-scene-memory spec, HS-11..HS-16): OBJ import
//! as static meshes, the rule that no command edits one, Change Type and
//! save/reopen.
use glam::DVec3;
use operandi_core::camera_props::TransformReset;
use operandi_core::interchange::{self, IoOptions};
use operandi_core::item_common::ItemCommonEdit;
use operandi_core::*;

/// `text` as an OBJ file of its own for this test.
fn obj(name: &str, text: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("operandi-static-mesh-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    path
}

/// Two objects: a quad and a triangle with a material, then a pentagon.
const TWO_OBJECTS: &str = "v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nv 0.5 1.5 0\n\
    o Body\nusemtl red\nf 1 2 3 4\nf 1 2 3\no Lid\nusemtl blue\nf 1 2 3 5 4\n";

/// `text` imported with Import as Static Mesh on, in an editor.
fn imported(name: &str, text: &str) -> Editor {
    interchange::set_io_options(IoOptions {
        obj_static_mesh: true,
        // HS-15: ignored with Static Mesh on.
        obj_groups_as_meshes: true,
        ..Default::default()
    });
    let scene = interchange::import(&obj(name, text)).unwrap().scene;
    interchange::set_io_options(IoOptions::default());
    Editor {
        next_item_id: scene.next_id,
        scene,
        ..Default::default()
    }
}

fn static_item(e: &Editor) -> u64 {
    e.scene
        .items
        .iter()
        .find(|i| i.is_static_mesh())
        .unwrap()
        .id
}

fn set_type(e: &mut Editor, items: Vec<u64>, on: bool) -> Result<()> {
    e.dispatch(Command::EditItemCommon {
        items,
        edit: ItemCommonEdit::StaticMesh(on),
    })
}

#[test]
fn hs_15_import_gives_one_empty_mesh_and_triangulated_static_items() {
    let e = imported("two.obj", TWO_OBJECTS);
    let items: Vec<(&str, bool, usize)> = e
        .scene
        .items
        .iter()
        .map(|i| (i.name.as_str(), i.is_static_mesh(), i.mesh.faces.len()))
        .collect();
    // One empty editable mesh, then both small objects in one static
    // item named after the first: 2 + 1 + 3 triangles.
    assert_eq!(items.len(), 2);
    assert!(!items[0].1 && items[0].2 == 0);
    assert_eq!(items[1], ("Body", true, 6));
    let body = &e.scene.items[1].mesh;
    assert!(body.faces.iter().all(|f| f.vertices.len() == 3));
    // HS-12: polygon materials are kept.
    assert_eq!(body.faces.iter().filter(|f| f.material == "red").count(), 3);
    assert_eq!(
        statistics::ItemType::of(&e.scene.items[1]).label(),
        "Static Mesh"
    );
    e.scene.validate().unwrap();
}

/// Two ordinary quads surrounding a nonplanar bow-tie quad. As in the
/// generated scene, opposite edges cross in Triple's projection and the
/// polygon still has nonzero area.
const FOLDED_QUAD_OBJ: &str = "o Panel\n\
    v -3 0 0\nv -2 0 0\nv -2 1 0\nv -3 1 0\n\
    v 0 0 0\nv 0 3 2\nv 30 -1 10\nv 32 7 6\n\
    v 33 0 0\nv 34 0 0\nv 34 1 0\nv 33 1 0\n\
    vt 0 0\nvt 0 1\nvt 1 0\nvt 1 1\n\
    usemtl red\nf 1 2 3 4\nusemtl blue\nf 5/1 6/2 7/3 8/4\nusemtl red\nf 9 10 11 12\n";

fn import_obj(path: &std::path::Path, static_mesh: bool) -> Result<interchange::Imported> {
    interchange::set_io_options(IoOptions {
        obj_static_mesh: static_mesh,
        ..Default::default()
    });
    let result = interchange::import(path);
    interchange::set_io_options(IoOptions::default());
    result
}

#[test]
fn hs_12_static_import_keeps_a_refused_polygon_and_reports_it() {
    let path = obj("folded.obj", FOLDED_QUAD_OBJ);
    let editable = import_obj(&path, false).unwrap();
    let source = &editable.scene.items[0].mesh;
    let refusal = triple_faces(source, &[1]).unwrap_err();
    assert!(
        refusal.contains("self-intersecting, touching or folded polygon boundary"),
        "{refusal}"
    );
    let expected = triple_faces(source, &[0, 2]).unwrap().unwrap().mesh;

    let imported = import_obj(&path, true).unwrap();
    assert_eq!(
        imported.notes,
        ["Static Mesh import kept 1 polygon(s) untriangulated"]
    );
    let item = &imported.scene.items[1];
    assert!(item.is_static_mesh());
    assert_eq!(*item.mesh, expected);
    assert_eq!(item.mesh.faces[1], source.faces[1]);
    let packed = packed_mesh::PackedMesh::from_mesh(&item.mesh).unwrap();
    assert_eq!(packed.to_mesh(), expected);
    let saved = persistence::encode(&imported.scene).unwrap();
    assert!(persistence::decode(&saved).unwrap() == imported.scene);
}

#[test]
fn hs_12_static_triangulation_matches_triple_for_good_polygons() {
    let source = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap();
    let selected: Vec<u32> = (0..source.faces.len() as u32).collect();
    let expected = triple_faces(&source, &selected).unwrap().unwrap().mesh;
    assert_eq!(static_mesh::triangulated(&source).unwrap(), expected);
}

#[test]
fn hs_14_change_type_keeps_a_refused_polygon_through_undo_and_redo() {
    let path = obj("retype-folded.obj", FOLDED_QUAD_OBJ);
    let scene = import_obj(&path, false).unwrap().scene;
    let mut e = Editor {
        next_item_id: scene.next_id,
        scene,
        ..Default::default()
    };
    let before = e.scene.clone();
    let id = before.items[0].id;
    let expected = triple_faces(&before.items[0].mesh, &[0, 2])
        .unwrap()
        .unwrap()
        .mesh;
    let steps = e.history.undo.len();

    let args = serde_json::Map::from_iter([
        ("item".into(), id.into()),
        ("type".into(), "staticMesh".into()),
    ]);
    command_exec::run(&mut e, "item.setType", &args).unwrap();
    assert_eq!(e.history.undo.len(), steps + 1);
    let item = e.scene.item(id).unwrap();
    assert!(item.is_static_mesh());
    assert_eq!(*item.mesh, expected);
    let after = e.scene.clone();
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene == before);
    e.dispatch(Command::Redo).unwrap();
    assert!(e.scene == after);
}

#[test]
fn hs_13_no_command_edits_a_static_mesh_and_item_level_work_still_does() {
    let mut e = imported("edit.obj", TWO_OBJECTS);
    let id = static_item(&e);
    e.dispatch(Command::SelectItem(Some(id))).unwrap();
    // Item level: place it.
    let mut placed = e.scene.item(id).unwrap().transform.clone();
    placed.translation = glam::DVec3::new(1., 2., 3.);
    e.dispatch(Command::ItemTransform {
        item: id,
        transform: placed.clone(),
    })
    .unwrap();
    assert_eq!(e.scene.item(id).unwrap().transform, placed);
    // Freeze would bake that into its points: refused, nothing changed.
    let before = e.scene.clone();
    let error = e
        .dispatch(Command::FreezeTransform {
            items: vec![id],
            part: TransformReset::All,
        })
        .unwrap_err();
    assert!(error.contains("Static Mesh"), "{error}");
    assert!(e.scene == before);
    // Its polygons can't be selected.
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    let _ = e.dispatch(Command::Select {
        item: id,
        hit: Component::Polygon(0),
        replace: true,
        remove: false,
    });
    assert!(e.scene.selection.faces.is_empty());
}

#[test]
fn hs_14_change_type_both_ways_with_undo() {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    let id = e.scene.items[0].id;
    e.scene.items[0].mesh = Mesh::box_mesh(glam::DVec3::ZERO, glam::DVec3::ONE, 1)
        .unwrap()
        .into();
    e.next_item_id = e.scene.next_id;
    let quads = e.scene.items[0].mesh.clone();
    let steps = e.history.undo.len();
    set_type(&mut e, vec![id], true).unwrap();
    assert_eq!(e.history.undo.len(), steps + 1);
    let item = e.scene.item(id).unwrap();
    assert!(item.is_static_mesh());
    assert_eq!(item.mesh.faces.len(), 12);
    assert!(item.mesh.faces.iter().all(|f| f.vertices.len() == 3));
    // Back: an editable triangle mesh; the quads don't return.
    set_type(&mut e, vec![id], false).unwrap();
    let item = e.scene.item(id).unwrap();
    assert!(!item.is_static_mesh() && item.mesh.faces.len() == 12);
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.item(id).unwrap().is_static_mesh());
    e.dispatch(Command::Undo).unwrap();
    let item = e.scene.item(id).unwrap();
    assert!(!item.is_static_mesh() && *item.mesh == *quads);
    e.dispatch(Command::Redo).unwrap();
    assert!(e.scene.item(id).unwrap().is_static_mesh());
}

#[test]
fn change_type_refuses_what_isnt_a_plain_mesh() {
    let mut e = Editor::default();
    e.dispatch(Command::AddItem(item_list::AddItemKind::Camera))
        .unwrap();
    let camera = e.scene.items.last().unwrap().id;
    let before = e.scene.clone();
    assert!(set_type(&mut e, vec![camera], true).is_err());
    assert!(set_type(&mut e, vec![], true).is_err());
    assert!(e.scene == before);
}

#[test]
fn a_static_mesh_survives_save_and_reopen() {
    let e = imported("save.obj", TWO_OBJECTS);
    let bytes = persistence::encode(&e.scene).unwrap();
    let back = persistence::decode(&bytes).unwrap();
    assert!(back == e.scene);
    assert!(back.items.iter().any(|i| i.is_static_mesh()));
    // A scene without one keeps an older version number.
    let mut plain = e.scene.clone();
    for item in &mut plain.items {
        item.common.static_mesh = false;
    }
    let text =
        |scene: &Scene| String::from_utf8_lossy(&persistence::encode(scene).unwrap()).into_owned();
    assert!(text(&e.scene).contains("static_mesh"));
    assert!(!text(&plain).contains("static_mesh"));
}

/// A grid of `n` x `n` quads as OBJ text, with UVs.
fn grid_obj(n: usize) -> String {
    let mut t = String::from("o Grid\nusemtl red\n");
    for y in 0..=n {
        for x in 0..=n {
            t.push_str(&format!("v {x} {y} 0\nvt {x} {y}\n"));
        }
    }
    for y in 0..n {
        for x in 0..n {
            let a = y * (n + 1) + x + 1;
            let (b, c, d) = (a + 1, a + n + 2, a + n + 1);
            t.push_str(&format!("f {a}/{a} {b}/{b} {c}/{c} {d}/{d}\n"));
        }
    }
    t
}

/// HS-11: a static mesh is held packed, and stays packed through
/// commands, copies, undo and save/reopen; reading it opens a copy that
/// the next command gives back.
#[test]
fn hs_11_a_static_mesh_stays_packed() {
    use operandi_core::mesh_slot::read_opens;
    let mut e = imported("packed.obj", &grid_obj(24));
    let id = static_item(&e);
    let packed = |e: &Editor| e.scene.item(id).unwrap().mesh.is_packed();
    assert!(packed(&e), "packed on import");
    let opens = read_opens();
    // Item-level work and work on other items open nothing.
    e.dispatch(Command::SelectItem(Some(id))).unwrap();
    let mut placed = e.scene.item(id).unwrap().transform.clone();
    placed.translation = DVec3::new(1., 2., 3.);
    e.dispatch(Command::ItemTransform {
        item: id,
        transform: placed,
    })
    .unwrap();
    e.dispatch(Command::AddItem(item_list::AddItemKind::Camera))
        .unwrap();
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(read_opens(), opens, "nothing opened it");
    assert!(packed(&e));
    // A refused edit leaves it packed too.
    assert!(
        e.dispatch(Command::FreezeTransform {
            items: vec![id],
            part: TransformReset::All,
        })
        .is_err()
    );
    assert!(packed(&e));
    // Reading opens a copy. Scene copies share their items, so they see
    // it too, undo steps included; the sweep gives it back in all of them
    // (`Editor::shed_open_copies`), and so does packing the scene itself.
    assert_eq!(e.scene.item(id).unwrap().mesh.faces.len(), 2 * 24 * 24);
    assert!(!packed(&e));
    let held = |e: &Editor| {
        let steps = e.history.undo.iter().chain(&e.history.redo);
        steps
            .flat_map(|s| [&s.before, &s.after])
            .filter(|s| s.items.iter().any(|i| i.mesh.has_spare_open()))
            .count()
    };
    assert!(held(&e) > 0, "an undo step shares the opened item");
    assert!(e.shed_open_copies() > 0);
    assert!(packed(&e));
    assert_eq!(held(&e), 0);
    assert_eq!(e.shed_open_copies(), 0);
    assert_eq!(e.scene.item(id).unwrap().mesh.faces.len(), 2 * 24 * 24);
    assert_eq!(e.scene.pack_static(), 1);
    assert!(packed(&e));
    // Save and reopen: equal, and packed again.
    let path = obj("packed.opscene", "");
    persistence::save(&path, &e.scene).unwrap();
    let back = persistence::load(&path).unwrap();
    assert!(back.item(id).unwrap().mesh.is_packed());
    assert!(back == e.scene);
    // Change Type back: an ordinary open mesh; undo: packed again.
    set_type(&mut e, vec![id], false).unwrap();
    let item = e.scene.item(id).unwrap();
    assert!(!item.mesh.is_packed() && !item.mesh.has_packed());
    e.dispatch(Command::Undo).unwrap();
    assert!(packed(&e));
}

/// A holder of an item list it can only read (a list shared with undo
/// steps) sheds read-opened copies by swapping the list: `None` and no
/// copy while nothing is open, the same items packed again otherwise.
#[test]
fn a_shared_item_list_sheds_open_copies_by_being_swapped() {
    use operandi_core::mesh_slot::read_opens;
    let e = imported("shed.obj", &grid_obj(24));
    let id = static_item(&e);
    let items: std::sync::Arc<Vec<Item>> = std::sync::Arc::new(e.scene.items.to_vec());
    let sharer = items.clone();
    let slot = |list: &[Item]| list.iter().find(|i| i.id == id).unwrap().mesh.clone();
    let shed_all = |items: &[Item]| {
        let mut sweep = static_mesh::OpenCopySweep::default();
        let places = sweep.find(items);
        (!places.is_empty()).then(|| sweep.without(items, &places))
    };
    assert!(shed_all(&items).is_none(), "nothing open");

    // A read through one holder opens the copy every holder sees.
    let opens = read_opens();
    assert_eq!(
        items.iter().find(|i| i.id == id).unwrap().mesh.faces.len(),
        2 * 24 * 24
    );
    assert_eq!(read_opens(), opens + 1);
    let open_in = |list: &[Item]| list.iter().any(|i| i.mesh.has_spare_open());
    assert!(open_in(&items) && open_in(&sharer));

    let shed = shed_all(&items).expect("one item holds an open copy");
    assert!(!open_in(&shed));
    assert_eq!(shed.len(), items.len());
    assert!(shed.iter().zip(items.iter()).all(|(a, b)| a == b));
    assert_eq!(
        slot(&shed).stamp(),
        slot(&items).stamp(),
        "the same contents"
    );
    assert!(shed_all(&shed).is_none());
    assert_eq!(
        read_opens(),
        opens + 1,
        "shedding and comparing opened nothing"
    );
}
