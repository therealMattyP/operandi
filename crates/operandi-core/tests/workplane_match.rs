//! MWP acceptance, through the registered headless command lines.
use glam::{DMat3, DMat4, DVec3};
use operandi_core::{Command, Editor, Mode, Workplane, animation, command_line, persistence};

const POSITION: &str = "operandi.workPlane.matchPosition";
const ROTATION: &str = "operandi.workPlane.matchRotation";
const EPSILON: f64 = 1e-9;

fn run(editor: &mut Editor, line: &str) {
    command_line::run_line(editor, line).unwrap().unwrap();
}

fn subject(editor: &mut Editor, parent: Option<u64>, position: DVec3) -> u64 {
    let scene = &mut editor.scene;
    scene.new_mesh().unwrap();
    let item = scene.active_mut().unwrap();
    item.parent = parent;
    item.transform.translation = position;
    item.transform.rotation = DVec3::new(0.2, 0.6, 0.4);
    item.id
}

fn cube(editor: &mut Editor) -> u64 {
    let id = subject(editor, None, DVec3::splat(2.));
    editor.scene.active_mut().unwrap().mesh =
        operandi_core::Mesh::box_mesh(DVec3::ZERO, DVec3::splat(2.), 1)
            .unwrap()
            .into();
    id
}

fn world(editor: &Editor, id: u64) -> DMat4 {
    editor.scene.world_matrix(id).unwrap()
}

fn fixed(editor: &mut Editor) {
    editor.scene.workplane = Workplane::fixed_with_frame(
        DVec3::new(1., -3., 5.),
        DMat3::from_rotation_y(0.8) * DMat3::from_rotation_x(0.3),
    );
}

fn close(actual: DMat4, expected: DMat4) {
    assert!(
        actual.abs_diff_eq(expected, EPSILON),
        "{actual:?} != {expected:?}"
    );
}

#[test]
fn matches_each_part_of_the_plane_independently() {
    let mut editor = Editor::default();
    let parent = subject(&mut editor, None, DVec3::new(2., 3., 4.));
    let id = subject(&mut editor, Some(parent), DVec3::splat(2.));
    editor.scene.active_mut().unwrap().transform.scale = DVec3::new(2., 3., 4.);
    editor.scene.selection.mode = Mode::Item;
    fixed(&mut editor);
    let before = world(&editor, id);
    let expected = DMat4::from_scale_rotation_translation(
        DVec3::new(2., 3., 4.),
        glam::DQuat::from_mat3(&editor.scene.workplane.frame()),
        editor.scene.workplane.center,
    );
    run(&mut editor, POSITION);
    close(
        world(&editor, id),
        DMat4 {
            w_axis: expected.w_axis,
            ..before
        },
    );
    run(&mut editor, ROTATION);
    close(world(&editor, id), expected);
}

#[test]
fn automatic_matches_world_and_ignores_the_cached_plane_axes() {
    let mut editor = Editor::default();
    let id = subject(&mut editor, None, DVec3::splat(2.));
    fixed(&mut editor);
    editor.scene.workplane.fixed = false;
    // The explicit item variant can be bound independently of the mode.
    run(&mut editor, "operandi.workPlane.matchItemPosition");
    run(&mut editor, "operandi.workPlane.matchItemRotation");
    close(world(&editor, id), DMat4::IDENTITY);
}

#[test]
fn components_move_only_the_items_that_own_them() {
    for (mode, components) in [
        (Mode::Vertex, (vec![0], vec![], vec![])),
        (Mode::Edge, (vec![], vec![(0, 1)], vec![])),
        (Mode::Polygon, (vec![], vec![], vec![0])),
    ] {
        let mut editor = Editor::default();
        let other = cube(&mut editor);
        let id = cube(&mut editor);
        let mesh = editor.scene.active().unwrap().mesh.clone();
        let other_world = world(&editor, other);
        let s = &mut editor.scene.selection;
        s.also = vec![other].into();
        s.mode = mode;
        s.vertices = components.0.into();
        s.edges = components.1.into();
        s.faces = components.2.into();
        fixed(&mut editor);
        run(&mut editor, POSITION);
        assert_eq!(editor.scene.item(id).unwrap().mesh, mesh);
        close(world(&editor, other), other_world);
        assert_eq!(
            world(&editor, id).w_axis.truncate(),
            editor.scene.workplane.center
        );
    }
}

#[test]
fn empty_selection_and_invalid_target_are_atomic() {
    let mut editor = Editor::default();
    let id = cube(&mut editor);
    fixed(&mut editor);
    let before = editor.scene.clone();
    run(&mut editor, POSITION);
    assert_eq!(editor.scene, before);
    assert!(editor.history.undo.is_empty());
    editor.scene.selection = Default::default();
    let before = editor.scene.clone();
    run(&mut editor, "operandi.workPlane.matchItemPosition");
    assert_eq!(editor.scene, before);
    let child = subject(&mut editor, Some(id), DVec3::X);
    editor.scene.selection.also = vec![child].into();
    editor.scene.selection.item = Some(id);
    editor.scene.selection.mode = Mode::Item;
    editor.scene.item_mut(id).unwrap().transform.scale = DVec3::ZERO;
    let before = editor.scene.clone();
    assert!(
        command_line::run_line(&mut editor, ROTATION)
            .unwrap()
            .is_err()
    );
    assert_eq!(editor.scene, before);
    assert!(editor.history.undo.is_empty());
}

#[test]
fn parent_and_child_match_independently_in_one_undo_step() {
    let mut editor = Editor::default();
    let parent = subject(&mut editor, None, DVec3::splat(2.));
    let follower = subject(&mut editor, Some(parent), DVec3::X);
    let child = subject(&mut editor, Some(parent), DVec3::Y);
    let follower_local = editor.scene.item(follower).unwrap().transform.clone();
    editor.scene.selection.mode = Mode::Item;
    editor.scene.selection.also = vec![parent].into();
    fixed(&mut editor);
    let before = persistence::encode(&editor.scene).unwrap();
    let locations = [world(&editor, parent).w_axis, world(&editor, child).w_axis];
    run(&mut editor, ROTATION);
    for (id, position) in [parent, child].into_iter().zip(locations) {
        let actual = world(&editor, id);
        assert!(actual.w_axis.abs_diff_eq(position, EPSILON));
        assert!(DMat3::from_mat4(actual).abs_diff_eq(editor.scene.workplane.frame(), EPSILON));
    }
    run(&mut editor, POSITION);
    assert!(
        editor
            .scene
            .item(child)
            .unwrap()
            .transform
            .translation
            .abs_diff_eq(DVec3::ZERO, EPSILON)
    );
    let center = editor.scene.workplane.center;
    for id in [parent, child] {
        assert!(
            world(&editor, id)
                .w_axis
                .truncate()
                .abs_diff_eq(center, EPSILON)
        );
    }
    assert_eq!(
        editor.scene.item(follower).unwrap().transform,
        follower_local
    );
    assert_eq!(editor.history.undo.len(), 2);
    let after = persistence::encode(&editor.scene).unwrap();
    assert_eq!(
        persistence::encode(&persistence::decode(&after).unwrap()).unwrap(),
        after
    );
    editor.dispatch(Command::Undo).unwrap();
    editor.dispatch(Command::Undo).unwrap();
    assert_eq!(persistence::encode(&editor.scene).unwrap(), before);
    editor.dispatch(Command::Redo).unwrap();
    editor.dispatch(Command::Redo).unwrap();
    assert_eq!(persistence::encode(&editor.scene).unwrap(), after);
}

#[test]
fn center_and_pivot_variants_keep_points_and_children_in_place() {
    let mut editor = Editor::default();
    let id = cube(&mut editor);
    let child = subject(&mut editor, Some(id), DVec3::Y);
    editor.scene.selection.item = Some(id);
    fixed(&mut editor);
    let initial_mesh = editor.scene.item(id).unwrap().mesh.clone();
    let initial_world = world(&editor, id);
    let child_world = world(&editor, child);
    for command in [
        "operandi.workPlane.matchCenterPosition",
        "operandi.workPlane.matchCenterRotation",
        "operandi.workPlane.matchPivotPosition",
        "operandi.workPlane.matchPivotRotation",
    ] {
        run(&mut editor, command);
        let item = editor.scene.item(id).unwrap();
        for (&initial, &now) in initial_mesh.vertices.iter().zip(item.mesh.vertices.iter()) {
            assert!(
                initial_world
                    .transform_point3(initial)
                    .abs_diff_eq(world(&editor, id).transform_point3(now), EPSILON)
            );
        }
        close(world(&editor, child), child_world);
    }
    assert!(
        world(&editor, id)
            .w_axis
            .truncate()
            .abs_diff_eq(editor.scene.workplane.center, EPSILON)
    );
    assert!(
        editor
            .scene
            .item_pivot(id)
            .unwrap()
            .abs_diff_eq(editor.scene.workplane.center, EPSILON)
    );
}

#[test]
fn matching_an_offset_pivot_keeps_the_item_matrix_and_round_trips() {
    let mut editor = Editor::default();
    let parent = subject(&mut editor, None, DVec3::new(3., 2., 1.));
    let id = subject(&mut editor, Some(parent), DVec3::Y);
    let before = world(&editor, id);
    fixed(&mut editor);
    let target = editor.scene.workplane.center;
    run(&mut editor, "operandi.workPlane.matchPivotPosition");
    assert!(
        editor
            .scene
            .item_pivot(id)
            .unwrap()
            .abs_diff_eq(target, EPSILON)
    );
    close(world(&editor, id), before);
    run(&mut editor, "operandi.workPlane.matchPivotRotation");
    assert!(
        editor
            .scene
            .item_pivot(id)
            .unwrap()
            .abs_diff_eq(target, EPSILON)
    );
    close(world(&editor, id), before);
    let turn = editor.scene.pivot_of(id).unwrap().turn();
    let axes =
        operandi_core::item_pivots::own_axes(world(&editor, parent)) * DMat3::from_quat(turn);
    assert!(axes.abs_diff_eq(editor.scene.workplane.frame(), EPSILON));
    let reopened = persistence::decode(&persistence::encode(&editor.scene).unwrap()).unwrap();
    assert!(
        reopened
            .item_pivot(id)
            .unwrap()
            .abs_diff_eq(target, EPSILON)
    );
    close(reopened.world_matrix(id).unwrap(), before);
}

#[test]
fn position_uses_normal_auto_key_rules() {
    let mut editor = Editor::default();
    subject(&mut editor, None, DVec3::splat(2.));
    editor.scene.selection.mode = Mode::Item;
    editor.scene.animation.settings.auto_key = animation::AutoKey::All;
    run(&mut editor, POSITION);
    assert_eq!(editor.scene.animation.channels.len(), 3);
    assert!(
        editor
            .scene
            .animation
            .channels
            .keys()
            .all(|key| key.channel.starts_with("pos."))
    );
}
