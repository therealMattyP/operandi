//! Scene building from scripts and the MCP bridge (feature requests from
//! building a scene over MCP, 2026-12-13): per-polygon data in
//! `operandi.mesh.setData`, Replicator clouds with per-point rotation and
//! scale (`operandi.cloud.set`), import without a dialog
//! (`operandi.scene.import`) and `select.item`'s modes.
use operandi_core::duplication::replicator::{ID_MAP, ROTATION_MAP, SCALE_MAP, point_transforms};
use operandi_core::*;
use serde_json::{Value, json};

fn run(e: &mut Editor, name: &str, a: Value) -> Result<()> {
    operandi_core::command_exec::run(e, name, a.as_object().unwrap()).map(|_| ())
}

/// An editor with one empty mesh, selected; its id.
fn one_mesh() -> (Editor, u64) {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    let id = e.scene.items.last().unwrap().id;
    e.scene.select_item(Some(id));
    (e, id)
}

fn new_mesh(e: &mut Editor) -> u64 {
    e.scene.new_mesh().unwrap();
    e.scene.items.last().unwrap().id
}

const QUAD_POINTS: &str = "[[0,0,0],[1,0,0],[1,1,0],[0,1,0],[2,0,0],[2,1,0]]";

fn quads() -> Value {
    json!([[0, 1, 2, 3], [1, 4, 5, 2]])
}

#[test]
fn set_data_writes_materials_parts_kinds_and_uvs_in_one_step() {
    let (mut e, id) = one_mesh();
    let undo = e.history.undo.len();
    run(
        &mut e,
        "operandi.mesh.setData",
        json!({
            "points": serde_json::from_str::<Value>(QUAD_POINTS).unwrap(),
            "polygons": quads(),
            "materials": ["Brick", null],
            "parts": ["Wall", "Trim"],
            "kinds": ["face", "subdiv"],
            "uvs": {"Texture": [[[0, 0], [1, 0], [1, 1], [0, 1]], null]},
        }),
    )
    .unwrap();
    assert_eq!(e.history.undo.len(), undo + 1, "one undo step");
    let mesh = e.scene.item(id).unwrap().mesh.open().clone();
    assert_eq!(mesh.faces[0].material, "Brick");
    assert_eq!(mesh.faces[1].material, material::DEFAULT_MATERIAL);
    assert_eq!(mesh.faces[0].part.as_deref(), Some("Wall"));
    assert_eq!(mesh.faces[1].part.as_deref(), Some("Trim"));
    assert_eq!(
        mesh.attributes.representations[1],
        PolygonRepresentation::Subdivs
    );
    let uv = &mesh.uv_maps["Texture"];
    assert_eq!(uv[0][2], Some(glam::DVec2::new(1.0, 1.0)));
    assert!(uv[1].iter().all(Option::is_none));
    // Undo brings the empty mesh back.
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.item(id).unwrap().mesh.open().faces.is_empty());
}

#[test]
fn set_data_with_points_alone_can_retag_the_polygons_it_keeps() {
    let (mut e, id) = one_mesh();
    let points: Value = serde_json::from_str(QUAD_POINTS).unwrap();
    run(
        &mut e,
        "operandi.mesh.setData",
        json!({"points": points.clone(), "polygons": quads()}),
    )
    .unwrap();
    run(
        &mut e,
        "operandi.mesh.setData",
        json!({"points": points, "materials": [null, "Glass"]}),
    )
    .unwrap();
    let mesh = e.scene.item(id).unwrap().mesh.open().clone();
    assert_eq!(mesh.faces[1].material, "Glass");
    assert_eq!(mesh.faces.len(), 2);
}

#[test]
fn set_data_with_new_polygons_and_a_material_list_puts_null_on_default() {
    // A mesh whose polygons are all Brick; new polygons with a list: a
    // null entry is Default, not the old polygons' Brick.
    let (mut e, id) = one_mesh();
    let points: Value = serde_json::from_str(QUAD_POINTS).unwrap();
    run(
        &mut e,
        "operandi.mesh.setData",
        json!({"points": points.clone(), "polygons": quads(), "materials": ["Brick", "Brick"]}),
    )
    .unwrap();
    run(
        &mut e,
        "operandi.mesh.setData",
        json!({"points": points.clone(), "polygons": quads(), "materials": [null, "Glass"]}),
    )
    .unwrap();
    let mesh = e.scene.item(id).unwrap().mesh.open().clone();
    assert_eq!(mesh.faces[0].material, material::DEFAULT_MATERIAL);
    assert_eq!(mesh.faces[1].material, "Glass");
    // Without a list, new polygons still take the first old one's.
    run(
        &mut e,
        "operandi.mesh.setData",
        json!({"points": points, "polygons": quads()}),
    )
    .unwrap();
    let mesh = e.scene.item(id).unwrap().mesh.open().clone();
    assert_eq!(mesh.faces[1].material, material::DEFAULT_MATERIAL);
}

#[test]
fn set_data_refuses_lists_of_the_wrong_length_and_unknown_data() {
    let (mut e, id) = one_mesh();
    let points: Value = serde_json::from_str(QUAD_POINTS).unwrap();
    let bad = [
        (
            json!({"materials": ["Brick"]}),
            "1 materials for 2 polygons",
        ),
        (json!({"parts": ["A", "B", "C"]}), "3 parts for 2 polygons"),
        (
            json!({"materials": [3, null]}),
            "materials[0] is a material tag",
        ),
        (
            json!({"uvs": {"T": [[[0, 0]], null]}}),
            "give one (u, v) per corner (4)",
        ),
    ];
    for (extra, why) in bad {
        let mut a = json!({"points": points.clone(), "polygons": quads()});
        a.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        let err = run(&mut e, "operandi.mesh.setData", a).unwrap_err();
        assert!(err.contains(why), "{err}");
        assert!(e.scene.item(id).unwrap().mesh.open().faces.is_empty());
    }
    let err = e
        .set_mesh_data_with(
            Some(id),
            vec![],
            None,
            json!({"normals": []}).as_object().unwrap(),
        )
        .unwrap_err();
    assert!(err.contains("Unknown mesh data \"normals\""), "{err}");
}

#[test]
fn cloud_set_gives_each_point_its_rotation_and_scale() {
    let (mut e, id) = one_mesh();
    let undo = e.history.undo.len();
    run(
        &mut e,
        "operandi.cloud.set",
        json!({
            "points": [[0, 0, 0], [1, 0, 0], [2, 0, 0]],
            "rotations": [[0, 0, 0], [0, 1.5, 0], [0, 0, 0.25]],
            "scales": [1, 0.5, [1, 2, 3]],
        }),
    )
    .unwrap();
    assert_eq!(e.history.undo.len(), undo + 1);
    let mesh = e.scene.item(id).unwrap().mesh.open().clone();
    assert_eq!(mesh.vertices.len(), 3);
    assert!(mesh.faces.is_empty(), "a points-only cloud");
    let maps = &mesh.attributes.typed_maps;
    assert_eq!(maps[ROTATION_MAP].points[&1], vec![0.0, 1.5, 0.0]);
    assert_eq!(maps[SCALE_MAP].points[&1], vec![0.5, 0.5, 0.5]);
    assert_eq!(maps[SCALE_MAP].points[&2], vec![1.0, 2.0, 3.0]);
    assert_eq!(maps[ID_MAP].points.len(), 3);
    // Replicators place copies with these transforms.
    let placed = point_transforms(&mesh);
    let (scale, _, translation) = placed[1].to_scale_rotation_translation();
    assert!((scale - glam::DVec3::splat(0.5)).length() < 1e-9);
    assert_eq!(translation, glam::DVec3::new(1.0, 0.0, 0.0));
}

#[test]
fn cloud_set_refuses_a_rotation_list_of_the_wrong_length() {
    let (mut e, id) = one_mesh();
    let err = run(
        &mut e,
        "operandi.cloud.set",
        json!({"points": [[0, 0, 0], [1, 0, 0]], "rotations": [[0, 0, 0]]}),
    )
    .unwrap_err();
    assert!(err.contains("1 rotations for 2 points"), "{err}");
    let err = run(
        &mut e,
        "operandi.cloud.set",
        json!({"points": [[0, 0, 0]], "scales": [[1, 2]]}),
    )
    .unwrap_err();
    assert!(err.contains("isn't [x, y, z]"), "{err}");
    assert!(e.scene.item(id).unwrap().mesh.open().vertices.is_empty());
}

#[test]
fn select_item_modes_add_remove_and_toggle() {
    let (mut e, a) = one_mesh();
    let b = new_mesh(&mut e);
    let c = new_mesh(&mut e);
    run(&mut e, "select.item", json!({"item": a})).unwrap();
    run(&mut e, "select.item", json!({"item": b, "mode": "add"})).unwrap();
    run(&mut e, "select.item", json!({"item": c, "mode": 1})).unwrap();
    assert_eq!(
        e.scene.selected_items(),
        vec![c, a, b],
        "the added item is primary, the earlier ones oldest first, as with clicks"
    );
    run(&mut e, "select.item", json!({"item": b, "mode": "remove"})).unwrap();
    assert_eq!(e.scene.selected_items(), vec![c, a]);
    run(&mut e, "select.item", json!({"item": a, "mode": "toggle"})).unwrap();
    assert_eq!(e.scene.selected_items(), vec![c]);
    run(&mut e, "select.item", json!({"item": c, "mode": "remove"})).unwrap();
    assert!(e.scene.selected_items().is_empty());
    run(&mut e, "select.item", json!({"item": b, "mode": "set"})).unwrap();
    assert_eq!(e.scene.selected_items(), vec![b]);
    let err = run(
        &mut e,
        "select.item",
        json!({"item": b, "mode": "sideways"}),
    )
    .unwrap_err();
    assert!(err.contains("mode is set, add, remove or toggle"), "{err}");
    let err = run(&mut e, "select.item", json!({"mode": "add"})).unwrap_err();
    assert!(err.contains("need an item"), "{err}");
}

#[test]
fn several_selected_items_delete_in_one_command() {
    let (mut e, a) = one_mesh();
    let b = new_mesh(&mut e);
    let keep = new_mesh(&mut e);
    run(&mut e, "select.item", json!({"item": a})).unwrap();
    run(&mut e, "select.item", json!({"item": b, "mode": "add"})).unwrap();
    run(&mut e, "item.delete", json!({"children": "root"})).unwrap();
    assert!(e.scene.item(a).is_none() && e.scene.item(b).is_none());
    assert!(e.scene.item(keep).is_some());
}

#[test]
fn scene_import_adds_a_file_as_one_step() {
    let (mut e, id) = one_mesh();
    let dir = std::env::temp_dir().join(format!("operandi-import-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let obj = dir.join("tri.obj");
    std::fs::write(&obj, "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n").unwrap();
    let count = e.scene.items.len();
    let undo = e.history.undo.len();
    run(
        &mut e,
        "operandi.scene.import",
        json!({"filename": obj.to_string_lossy()}),
    )
    .unwrap();
    assert!(e.scene.items.len() > count);
    assert_eq!(e.history.undo.len(), undo + 1);
    assert_eq!(e.history.undo.last().unwrap().label, "Import tri.obj");
    // As MCP scene_import always did: the added meshes become the item
    // selection (the Item/Assembly preset load).
    assert!(!e.scene.selected_items().contains(&id));
    let err = run(
        &mut e,
        "operandi.scene.import",
        json!({"filename": dir.join("missing.obj").to_string_lossy()}),
    )
    .unwrap_err();
    assert!(err.starts_with("No file at"), "{err}");
    std::fs::remove_dir_all(&dir).ok();
}

/// #1960: material tags written with the mesh get their Material Group
/// and Material in the same undo step, as put_items and Set Material do.
#[test]
fn mesh_data_materials_get_their_shader_tree_materials() {
    let (mut e, id) = one_mesh();
    let undo = e.history.undo.len();
    e.set_mesh_data_with(
        Some(id),
        vec![[0., 0., 0.], [1., 0., 0.], [1., 1., 0.], [0., 1., 0.]],
        Some(vec![vec![0, 1, 2], vec![0, 2, 3]]),
        json!({"materials": ["Exposed Concrete", null]})
            .as_object()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(e.history.undo.len(), undo + 1, "one step");
    let tree = e.scene.render_shader_tree();
    assert!(tree.material_for_tag("Exposed Concrete").is_some());
    e.dispatch(Command::Undo).unwrap();
    assert!(
        e.scene
            .render_shader_tree()
            .material_for_tag("Exposed Concrete")
            .is_none()
    );
}

/// New polygons on a smoothed mesh stay smoothed unless kinds are given
/// (they came out flat, with no word), and mesh_get's own spelling of a
/// kind is taken back.
#[test]
fn set_mesh_data_keeps_a_smoothed_mesh_smoothed() {
    use PolygonRepresentation::{CatmullClark, Face, Subdivs};
    let points: Value = serde_json::from_str(QUAD_POINTS).unwrap();
    let set = |e: &mut Editor, kinds: Option<Value>| {
        let mut a = json!({"points": points.clone(), "polygons": quads()});
        if let Some(kinds) = kinds {
            a["kinds"] = kinds;
        }
        run(e, "operandi.mesh.setData", a)
    };
    let kinds = |e: &Editor, id: u64| {
        let mesh = &e.scene.item(id).unwrap().mesh;
        let have = &mesh.attributes.representations;
        (0..mesh.faces.len())
            .map(|f| have.get(f).copied().unwrap_or_default())
            .collect::<Vec<_>>()
    };
    let (mut e, id) = one_mesh();
    set(&mut e, None).unwrap();
    assert_eq!(kinds(&e, id), [Face, Face]);
    set(&mut e, Some(json!(["catmullClark", "catmull_clark"]))).unwrap();
    assert_eq!(kinds(&e, id), [CatmullClark, CatmullClark]);
    set(&mut e, None).unwrap();
    assert_eq!(kinds(&e, id), [CatmullClark, CatmullClark], "stays smooth");
    // A mixed mesh has no one kind to keep.
    set(&mut e, Some(json!(["face", "subdivision"]))).unwrap();
    assert_eq!(kinds(&e, id), [Face, Subdivs]);
    set(&mut e, None).unwrap();
    assert_eq!(kinds(&e, id), [Face, Face]);
    let why = set(&mut e, Some(json!(["face", "smoothish"]))).unwrap_err();
    assert!(why.contains("catmull_clark"), "names the kinds: {why}");
}

/// JSON lists of texts, as a script's run() writes them on the line.
#[test]
fn a_typed_line_takes_json_lists_of_texts() {
    let (mut e, id) = one_mesh();
    let line = r#"operandi.mesh.setData points:[[0,0,0],[1,0,0],[1,1,0]] polygons:[[0,1,2]] kinds:{["line"]}"#;
    command_line::run_line(&mut e, line)
        .expect("headless")
        .unwrap();
    assert!(e.scene.item(id).unwrap().mesh.has_polylines());
}

/// `put_items` with a material and no mesh gives it to the polygons the item
/// has; an item with none of its own says where they come from.
#[test]
fn put_items_gives_a_material_to_a_part_that_exists() {
    use operandi_core::item_put::ItemPut;
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.mesh =
        operandi_core::primitive::segmented_cube(glam::DVec3::ZERO, glam::DVec3::ONE, [1; 3])
            .unwrap()
            .into();
    let id = item.id;
    let put = |item: u64| ItemPut {
        item: Some(item),
        material: Some("Brass".into()),
        ..Default::default()
    };
    e.put_items("Put", vec![put(id)]).unwrap();
    let mesh = &e.scene.item(id).unwrap().mesh;
    assert!(mesh.faces.iter().all(|f| f.material == "Brass"));
    assert!(e.scene.shader_tree.material_for_tag("Brass").is_some());
    e.dispatch(Command::Undo).unwrap();
    let mesh = &e.scene.item(id).unwrap().mesh;
    assert!(mesh.faces.iter().all(|f| f.material != "Brass"));

    e.dispatch(Command::NewMesh).unwrap();
    let empty = e.scene.active().unwrap().id;
    e.dispatch(Command::MeshOpCreate("prim.cube.item".into()))
        .unwrap();
    let before = e.scene.clone();
    let why = e.put_items("Put", vec![put(empty)]).unwrap_err();
    assert!(why.contains("Material Tag step"), "{why}");
    assert_eq!(e.scene.items, before.items);
}

/// A rotation alone keeps the item's Rotation Order; copies found among
/// existing items are placed by XYZ angles, so those set it.
#[test]
fn put_items_keeps_the_rotation_order_it_isnt_given() {
    use operandi_core::RotationOrder;
    use operandi_core::item_put::ItemPut;
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.transform.set_rotation_order(RotationOrder::Zxy);
    let id = item.id;
    let mut put = ItemPut {
        item: Some(id),
        rotation: Some([0.3, -1.1, 0.7]),
        ..Default::default()
    };
    e.put_items("Turn", vec![put.clone()]).unwrap();
    let order = |e: &Editor, id| e.scene.item(id).unwrap().transform.rotation_order();
    assert_eq!(order(&e, id), RotationOrder::Zxy);
    put.rotation_order = Some(RotationOrder::Yxz);
    e.put_items("Turn", vec![put.clone()]).unwrap();
    assert_eq!(order(&e, id), RotationOrder::Yxz);
    // A new item's angles are XYZ, as they always were.
    (put.item, put.rotation_order) = (None, None);
    let new = e.put_items("New", vec![put]).unwrap()[0];
    assert_eq!(order(&e, new), RotationOrder::Xyz);
}
