//! CP-10..51: editing an item frame, including headless entry points.
use glam::{DMat4, DVec3};
use operandi_core::{Command, Editor, Mesh, Mode, Scene, Tool};

fn mesh() -> (Editor, u64) {
    let mut editor = Editor::default();
    editor.dispatch(Command::NewMesh).unwrap();
    let item = editor.scene.active_mut().unwrap();
    item.mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::splat(2.), 0)
        .unwrap()
        .into();
    item.transform.translation.x = 2.;
    let id = item.id;
    (editor, id)
}

fn world_points(scene: &Scene, id: u64) -> Vec<DVec3> {
    let placement = scene.world_matrix(id).unwrap();
    scene
        .item(id)
        .unwrap()
        .mesh
        .vertices
        .iter()
        .map(|&point| placement.transform_point3(point))
        .collect()
}

fn preview(editor: &mut Editor, tool: Tool, value: DVec3) {
    editor.dispatch(Command::Activate(tool)).unwrap();
    let mut params = editor.session.live.as_ref().unwrap().params.clone();
    params.delta = value;
    editor.dispatch(Command::Preview(params)).unwrap();
}

fn line(editor: &mut Editor, command: &str) {
    operandi_core::command_line::run_line(editor, command)
        .unwrap()
        .unwrap();
}

fn close(a: DVec3, b: DVec3) {
    assert!(a.abs_diff_eq(b, 1e-9), "{a} != {b}");
}

#[test]
fn center_move_and_rotate_compensate_points_and_child() {
    let (mut e, id) = mesh();
    e.dispatch(Command::NewMesh).unwrap();
    let child = e.scene.active_mut().unwrap();
    child.parent = Some(id);
    child.transform.translation = DVec3::Y;
    let child = child.id;
    let pose = e.scene.world_matrix(child).unwrap();
    let points = world_points(&e.scene, id);
    e.dispatch(Command::SelectItem(Some(id))).unwrap();
    line(&mut e, "Center");
    preview(&mut e, Tool::Move, DVec3::X * 0.5);
    close(
        e.scene.item(id).unwrap().transform.translation,
        DVec3::X * 2.5,
    );
    e.dispatch(Command::Drop).unwrap();
    preview(&mut e, Tool::Rotate, DVec3::Y * 90.);
    e.dispatch(Command::Drop).unwrap();
    close(
        e.scene.item(id).unwrap().transform.rotation,
        DVec3::Y * std::f64::consts::FRAC_PI_2,
    );
    for (a, b) in points.into_iter().zip(world_points(&e.scene, id)) {
        close(a, b);
    }
    assert!(pose.abs_diff_eq(e.scene.world_matrix(child).unwrap(), 1e-9));
    let locator = e.scene.add_locator().unwrap();
    e.dispatch(Command::SelectItem(Some(locator))).unwrap();
    let start = e.scene.world_matrix(locator).unwrap().w_axis.truncate();
    preview(&mut e, Tool::Move, DVec3::Z);
    close(
        e.scene.world_matrix(locator).unwrap().w_axis.truncate(),
        start + DVec3::Z,
    );
}

#[test]
fn pivot_drag_keeps_item_still_and_item_rotate_uses_the_new_pivot() {
    let (mut e, id) = mesh();
    let before = e.scene.world_matrix(id).unwrap();
    line(&mut e, "Pivot");
    preview(&mut e, Tool::Move, DVec3::X);
    e.dispatch(Command::Drop).unwrap();
    preview(&mut e, Tool::Rotate, DVec3::Y * 30.);
    e.dispatch(Command::Drop).unwrap();
    assert!(e.scene.world_matrix(id).unwrap().abs_diff_eq(before, 1e-9));
    close(e.scene.item_pivot(id).unwrap(), DVec3::X * 3.);
    let pivot = e.scene.item_frame(id, Mode::Pivot).unwrap();
    assert!(pivot.abs_diff_eq(
        DMat4::from_translation(DVec3::X * 3.) * DMat4::from_rotation_y(30f64.to_radians()),
        1e-9
    ));
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    preview(&mut e, Tool::Rotate, DVec3::Y * 90.);
    assert!(!e.scene.world_matrix(id).unwrap().abs_diff_eq(before, 1e-9));
    close(e.scene.item_pivot(id).unwrap(), DVec3::X * 3.);
}

#[test]
fn frame_preview_cancel_scale_and_one_step_history() {
    for mode in [Mode::Center, Mode::Pivot] {
        let (mut e, _) = mesh();
        e.dispatch(Command::Mode(mode)).unwrap();
        let before = e.scene.clone();
        preview(&mut e, Tool::Scale, DVec3::splat(2.));
        e.dispatch(Command::Drop).unwrap();
        assert_eq!(e.scene, before);
        preview(&mut e, Tool::Move, DVec3::Y);
        e.dispatch(Command::Cancel).unwrap();
        assert_eq!(e.scene, before);
        preview(&mut e, Tool::Move, DVec3::Z);
        let previewed = e.scene.clone();
        e.dispatch(Command::CommitTransformStep).unwrap();
        e.dispatch(Command::Drop).unwrap();
        assert_eq!(e.scene, previewed);
        e.dispatch(Command::Undo).unwrap();
        assert_eq!(e.scene, before);
        e.dispatch(Command::Redo).unwrap();
        assert_eq!(e.scene, previewed);
    }
}

#[test]
fn bounding_box_places_each_frame_and_center_to_pivot_keeps_geometry() {
    for (side, point) in [
        ("center", DVec3::ZERO),
        ("top", DVec3::Y),
        ("bottom", -DVec3::Y),
        ("left", -DVec3::X),
        ("right", DVec3::X),
        ("front", DVec3::Z),
        ("back", -DVec3::Z),
    ] {
        let (mut e, id) = mesh();
        let before = world_points(&e.scene, id);
        e.dispatch(Command::Mode(Mode::Item)).unwrap();
        line(&mut e, &format!("operandi.pivot.toBounds side:{side}"));
        close(e.scene.item_pivot(id).unwrap(), DVec3::X * 2. + point);
        close(
            e.scene.world_matrix(id).unwrap().w_axis.truncate(),
            DVec3::X * 2.,
        );
        line(&mut e, "operandi.center.toPivot");
        close(
            e.scene.world_matrix(id).unwrap().w_axis.truncate(),
            DVec3::X * 2. + point,
        );
        close(e.scene.item_pivot(id).unwrap(), DVec3::X * 2. + point);
        line(&mut e, &format!("operandi.center.toBounds side:{side}"));
        assert_eq!(before, world_points(&e.scene, id));
    }
}

#[test]
fn set_match_and_work_plane_share_the_selection_mode() {
    let (mut e, first) = mesh();
    e.dispatch(Command::NewMesh).unwrap();
    let second = e.scene.active().unwrap().id;
    e.dispatch(Command::SelectItem(Some(first))).unwrap();
    e.dispatch(Command::ToggleItemSelection(second)).unwrap();
    line(&mut e, "Pivot");
    line(&mut e, "operandi.transform.setPosition mode:local x:1");
    let destination = e.scene.item_pivot(second).unwrap();
    line(&mut e, "item.drop action:match_position");
    close(e.scene.item_pivot(first).unwrap(), destination);
    line(&mut e, "operandi.transform.setRotation mode:world y:0.5");
    assert!((e.scene.pivot_of(first).unwrap().rotation.y - 0.5).abs() < 1e-9);
    let points = world_points(&e.scene, first);
    let pivot = e.scene.item_frame(first, Mode::Pivot).unwrap();
    line(&mut e, "Center");
    line(&mut e, "operandi.workPlane.matchPosition");
    close(
        e.scene.world_matrix(first).unwrap().w_axis.truncate(),
        DVec3::ZERO,
    );
    let plane = operandi_core::scene::Workplane {
        fixed: true,
        center: DVec3::new(3., 2., 1.),
        rotation: Some(glam::DQuat::from_rotation_x(0.3)),
        ..Default::default()
    };
    e.dispatch(Command::Workplane(plane)).unwrap();
    line(&mut e, "operandi.workPlane.matchPosition");
    line(&mut e, "operandi.workPlane.matchRotation");
    let center = e.scene.item_frame(first, Mode::Center).unwrap();
    close(center.w_axis.truncate(), e.scene.workplane.center);
    assert!(glam::DMat3::from_mat4(center).abs_diff_eq(e.scene.workplane.frame(), 1e-9));
    // The pivot went along with the center's moves and stayed at its turn.
    let moved = DMat4::from_translation(e.scene.workplane.center - DVec3::X * 2.);
    assert!(
        e.scene
            .item_frame(first, Mode::Pivot)
            .unwrap()
            .abs_diff_eq(moved * pivot, 1e-9)
    );
    let world = e.scene.world_matrix(first).unwrap();
    line(&mut e, "Pivot");
    line(&mut e, "operandi.workPlane.matchPosition");
    line(&mut e, "operandi.workPlane.matchRotation");
    let pivot = e.scene.item_frame(first, Mode::Pivot).unwrap();
    close(pivot.w_axis.truncate(), e.scene.workplane.center);
    assert!(glam::DMat3::from_mat4(pivot).abs_diff_eq(e.scene.workplane.frame(), 1e-9));
    assert!(
        e.scene
            .world_matrix(first)
            .unwrap()
            .abs_diff_eq(world, 1e-9)
    );
    for (a, b) in points.into_iter().zip(world_points(&e.scene, first)) {
        close(a, b);
    }
}

#[test]
fn empty_and_locked_frame_edits_leave_scene_unchanged() {
    let (mut e, id) = mesh();
    line(&mut e, "Center");
    e.dispatch(Command::SelectItem(None)).unwrap();
    let before = e.scene.clone();
    assert!(e.dispatch(Command::Activate(Tool::Move)).is_err());
    assert!(
        operandi_core::command_line::run_line(&mut e, "operandi.center.toBounds")
            .unwrap()
            .is_err()
    );
    assert_eq!(e.scene, before);
    e.dispatch(Command::SelectItem(Some(id))).unwrap();
    e.scene.item_mut(id).unwrap().common.assembly.lock = operandi_core::item_common::Choice::Yes;
    let before = e.scene.clone();
    assert!(
        operandi_core::command_line::run_line(&mut e, "operandi.center.toBounds side:top")
            .unwrap()
            .is_err()
    );
    assert_eq!(e.scene, before);
}

#[test]
fn edited_frames_round_trip_through_native_and_lxo_files() {
    let (mut e, id) = mesh();
    line(&mut e, "Center");
    preview(&mut e, Tool::Rotate, DVec3::Y * 25.);
    e.dispatch(Command::Drop).unwrap();
    line(&mut e, "Pivot");
    preview(&mut e, Tool::Move, DVec3::Z * 0.3);
    e.dispatch(Command::Drop).unwrap();
    preview(&mut e, Tool::Rotate, DVec3::Y * 20.);
    e.dispatch(Command::Drop).unwrap();
    let native = operandi_core::persistence::encode(&e.scene).unwrap();
    assert_eq!(
        operandi_core::persistence::decode(&native).unwrap(),
        e.scene
    );

    let path =
        std::env::temp_dir().join(format!("operandi-edited-frames-{}.lxo", std::process::id()));
    use operandi_core::{interchange, lxo};
    interchange::export(&path, &e.scene, interchange::ExportFormat::Lxo).unwrap();
    let loaded = lxo::load(&path, &mut lxo::Control::new(&mut |_| true))
        .unwrap()
        .strict()
        .unwrap();
    std::fs::remove_file(path).unwrap();
    let imported = loaded.scene.active().unwrap().id;
    for mode in [Mode::Center, Mode::Pivot] {
        let actual = loaded.scene.item_frame(imported, mode).unwrap();
        assert!(actual.abs_diff_eq(e.scene.item_frame(id, mode).unwrap(), 1e-6));
    }
}

#[test]
fn duplicate_and_instance_keep_imported_item_frames() {
    use operandi_core::transform_duplicate::TransformDuplicate;
    use operandi_core::{interchange, lxo};

    let (mut e, id) = mesh();
    let item = e.scene.item_mut(id).unwrap();
    item.mesh = Mesh::box_mesh(DVec3::X, DVec3::splat(2.), 0)
        .unwrap()
        .into();
    item.transform.rotation.y = 0.5;
    line(&mut e, "Pivot");
    preview(&mut e, Tool::Move, DVec3::X * 0.75);
    e.dispatch(Command::Drop).unwrap();

    let path = std::env::temp_dir().join(format!(
        "operandi-copy-imported-frames-{}.lxo",
        std::process::id()
    ));
    interchange::export(&path, &e.scene, interchange::ExportFormat::Lxo).unwrap();
    let loaded = lxo::load(&path, &mut lxo::Control::new(&mut |_| true))
        .unwrap()
        .strict()
        .unwrap();
    std::fs::remove_file(path).unwrap();

    e.scene = loaded.scene;
    let source = e.scene.active().unwrap().id;
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    let center = e.scene.item_frame(source, Mode::Center).unwrap();
    let pivot = e.scene.item_frame(source, Mode::Pivot).unwrap();
    assert!(!center.abs_diff_eq(pivot, 1e-6));
    let points = world_points(&e.scene, source);
    let original = e.scene.clone();
    for command in [
        Command::DuplicateItem,
        Command::InstanceItems,
        Command::DuplicateHierarchy,
        Command::DuplicateForDrag(TransformDuplicate::Duplicate),
        Command::DuplicateForDrag(TransformDuplicate::Instance),
    ] {
        let mut e = Editor {
            scene: original.clone(),
            ..Default::default()
        };
        e.dispatch(command).unwrap();
        let copy = e.scene.active().unwrap().id;
        assert_ne!(copy, source);
        assert!(
            e.scene
                .item_frame(copy, Mode::Center)
                .unwrap()
                .abs_diff_eq(center, 1e-9)
        );
        assert!(
            e.scene
                .item_frame(copy, Mode::Pivot)
                .unwrap()
                .abs_diff_eq(pivot, 1e-9)
        );
        for (a, b) in points.iter().zip(world_points(&e.scene, copy)) {
            close(*a, b);
        }
        e.dispatch(Command::Undo).unwrap();
        assert!(e.scene.item(copy).is_none());
        assert!(e.scene.pivot_of(copy).is_none());
        e.dispatch(Command::Redo).unwrap();
        assert!(
            e.scene
                .item_frame(copy, Mode::Center)
                .unwrap()
                .abs_diff_eq(center, 1e-9)
        );
        assert!(
            e.scene
                .item_frame(copy, Mode::Pivot)
                .unwrap()
                .abs_diff_eq(pivot, 1e-9)
        );
    }
}
