//! Where a Shift-click on a Create tab shape puts its new mesh item, and
//! what it is called (measured rules PCL-20..27).
use glam::DVec3;
use operandi_core::camera_light::LightKind;
use operandi_core::item_list::AddItemKind;
use operandi_core::*;

/// Every shape a Shift-click makes, by the name its item gets.
fn shapes() -> Vec<(&'static str, Command)> {
    let destination = UnitDestination::NewMesh;
    let mut out: Vec<_> = [
        UnitShape::Cone,
        UnitShape::Torus,
        UnitShape::Capsule,
        UnitShape::Plane,
        UnitShape::Teapot,
    ]
    .into_iter()
    .map(|s| (s.label(), Command::InsertShapeUnit(s, destination)))
    .collect();
    for tool in [Tool::Box, Tool::Sphere, Tool::Cylinder] {
        out.push((tool.label(), Command::InsertUnit { tool, destination }));
    }
    out.push(("Ellipsoid", Command::InsertEllipsoidUnit(destination)));
    out
}

/// A moved, turned and scaled group P with the meshes A, B and C in it,
/// then a mesh, a camera and a light at the top level.
fn scene() -> (Editor, [u64; 7]) {
    let mut e = Editor::default();
    let mut add = |kind| {
        e.dispatch(Command::SelectItem(None)).unwrap();
        e.dispatch(Command::AddItem(kind)).unwrap();
        e.scene.selection.item.unwrap()
    };
    let group = add(AddItemKind::GroupLocator);
    let [a, b, c, top] = [(); 4].map(|_| add(AddItemKind::Mesh));
    let camera = add(AddItemKind::Camera);
    let light = add(AddItemKind::Light(LightKind::Point));
    for id in [a, b, c] {
        e.scene.item_mut(id).unwrap().parent = Some(group);
    }
    let p = e.scene.item_mut(group).unwrap();
    p.transform.translation = DVec3::new(1., 2., 3.);
    p.transform.rotation = DVec3::new(0., 0.5, 0.3);
    p.transform.scale = DVec3::splat(2.);
    (e, [group, a, b, c, top, camera, light])
}

fn siblings(e: &Editor, parent: Option<u64>) -> Vec<u64> {
    let items = e.scene.items.iter().filter(|i| i.parent == parent);
    items.map(|i| i.id).collect()
}

fn world_bounds(e: &Editor) -> (DVec3, DVec3) {
    let item = e.scene.active().unwrap();
    let m = e.scene.world_matrix(item.id).unwrap();
    item.mesh
        .vertices
        .iter()
        .fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), &v| {
            let p = m.transform_point3(v);
            (lo.min(p), hi.max(p))
        })
}

#[test]
fn a_second_shape_is_numbered() {
    for (name, make) in shapes() {
        let mut e = Editor::default();
        for want in [
            name.to_owned(),
            format!("{name} (2)"),
            format!("{name} (3)"),
        ] {
            e.dispatch(make.clone()).unwrap();
            assert_eq!(e.scene.active().unwrap().name, want);
        }
    }
}

#[test]
fn it_goes_before_a_selected_mesh_under_the_same_parent() {
    for (name, make) in shapes() {
        let (mut e, [group, a, b, c, ..]) = scene();
        e.dispatch(Command::SelectItem(Some(b))).unwrap();
        let before = e.scene.clone();
        e.dispatch(make).unwrap();
        let new = e.scene.active().unwrap();
        let id = new.id;
        assert_eq!(new.transform, Default::default(), "{name}: PCL-23");
        assert_eq!(siblings(&e, Some(group)), [a, id, b, c], "{name}");
        assert_eq!(e.scene.selected_items(), [id], "{name}: PCL-25");
        e.dispatch(Command::Undo).unwrap();
        assert_eq!(e.scene, before, "{name}: one step (PCL-27)");
    }
}

/// PCL-23: the points make up for the parent, so the shape is the same in
/// the world as with nothing selected.
#[test]
fn a_moved_turned_scaled_parent_does_not_move_the_shape() {
    for (name, make) in shapes() {
        let mut plain = Editor::default();
        plain.dispatch(make.clone()).unwrap();
        let (lo, hi) = world_bounds(&plain);
        let (mut e, [_, a, ..]) = scene();
        e.dispatch(Command::SelectItem(Some(a))).unwrap();
        e.dispatch(make).unwrap();
        let (got_lo, got_hi) = world_bounds(&e);
        assert!(got_lo.abs_diff_eq(lo, 1e-9), "{name}: {got_lo} {lo}");
        assert!(got_hi.abs_diff_eq(hi, 1e-9), "{name}: {got_hi} {hi}");
    }
}

/// PCL-22f: the type of the selected item makes no difference, and it is
/// never made a child of it.
#[test]
fn it_goes_before_any_selected_item_and_last_with_none() {
    let (_, cube) = shapes().swap_remove(5);
    for pick in [0, 4, 5, 6] {
        let (mut e, ids) = scene();
        let render_camera = e.scene.render_camera();
        e.dispatch(Command::SelectItem(Some(ids[pick]))).unwrap();
        e.dispatch(cube.clone()).unwrap();
        let top = siblings(&e, None);
        let at = top.iter().position(|&id| id == ids[pick]).unwrap();
        assert_eq!(Some(top[at - 1]), e.scene.selection.item);
        assert_eq!(e.scene.render_camera(), render_camera);
    }
    // Also with a mesh remembered from earlier (VP-04).
    for (name, make) in shapes() {
        let (mut e, _) = scene();
        e.dispatch(Command::SelectItem(None)).unwrap();
        e.dispatch(make).unwrap();
        let last = e.scene.items.last().map(|i| i.id);
        assert_eq!(last, e.scene.selection.item, "{name}");
        assert_eq!(e.scene.active().unwrap().parent, None, "{name}");
    }
}

/// PCL-21 and, for the N key, NI-11: of several selected items, the one
/// picked first counts.
#[test]
fn the_first_picked_item_decides() {
    let (_, cube) = shapes().swap_remove(5);
    for make in [cube, Command::NewMeshBeside] {
        let (mut e, [group, a, b, c, top, ..]) = scene();
        e.scene.select_item(Some(top));
        e.scene.selection.also = vec![c].into();
        e.dispatch(make).unwrap();
        let id = e.scene.selection.item.unwrap();
        assert_eq!(siblings(&e, Some(group)), [a, b, id, c]);
    }
}

/// A hidden group hides the new shape with it, but the click still works.
#[test]
fn a_hidden_parent_does_not_refuse_the_click() {
    for (name, make) in shapes() {
        let (mut e, [group, a, ..]) = scene();
        e.dispatch(Command::SelectItem(Some(a))).unwrap();
        e.scene.item_mut(group).unwrap().visible = false;
        e.dispatch(make).unwrap();
        assert_eq!(e.scene.active().unwrap().parent, Some(group), "{name}");
    }
}
