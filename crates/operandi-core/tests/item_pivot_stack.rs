//! An item's pivot as rows of its transform stack (#1074, ITS-10..25,
//! ITS-42): moving or turning it keeps the item still through the
//! Compensation rows, against the measured numbers.
use glam::{DMat4, DVec3, EulerRot};
use operandi_core::animation::{self, ChannelKey, pose};
use operandi_core::rig::{Pivot, PivotRow};
use operandi_core::transform_stack::{StackKind, StackSlot};
use operandi_core::*;

/// The measured numbers have this many digits.
const MEASURED: f64 = 1e-3;
const EXACT: f64 = 1e-9;

fn line(e: &mut Editor, text: &str) {
    command_line::run_line(e, text)
        .expect("a headless command line")
        .unwrap_or_else(|why| panic!("{text}: {why}"));
}

fn near(a: DVec3, b: DVec3, tolerance: f64) {
    assert!(a.abs_diff_eq(b, tolerance), "{a} is not {b}");
}

/// A selected mesh item in Pivot mode.
fn pivot_mode() -> (Editor, u64) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap().into();
    let id = item.id;
    e.dispatch(Command::Mode(Mode::Pivot)).unwrap();
    (e, id)
}

fn move_pivot(e: &mut Editor, x: f64, y: f64, z: f64) {
    line(
        e,
        &format!("operandi.transform.setPosition mode:world x:{x} y:{y} z:{z}"),
    );
}

fn turn_pivot(e: &mut Editor, x: f64, y: f64, z: f64) {
    let [x, y, z] = [x, y, z].map(f64::to_radians);
    line(
        e,
        &format!("operandi.transform.setRotation mode:world x:{x} y:{y} z:{z}"),
    );
}

fn rotate_item(e: &mut Editor, id: u64, x: f64, y: f64, z: f64) {
    let t = &mut e.scene.item_mut(id).unwrap().transform;
    t.set_rotation_order(RotationOrder::Zxy);
    t.rotation = DVec3::new(x, y, z).map(f64::to_radians);
}

fn origin(e: &Editor, id: u64) -> DVec3 {
    e.scene.world_matrix(id).unwrap().w_axis.truncate()
}

fn pivot(e: &Editor, id: u64) -> Pivot {
    e.scene.pivot_of(id).unwrap()
}

fn set_channel(e: &mut Editor, id: u64, name: &str, value: f64) {
    animation::write(&mut e.scene, &ChannelKey::new(id, name), value).unwrap();
}

#[test]
fn its20_21_a_moved_pivot_goes_into_the_compensation_not_position() {
    let (mut e, id) = pivot_mode();
    move_pivot(&mut e, 1., 0., 0.);
    assert_eq!(pivot(&e, id).position_compensation, DVec3::ZERO);
    rotate_item(&mut e, id, 0., 90., 0.);
    let before = e.scene.world_matrix(id).unwrap();
    // ITS-15: the turn happened about the pivot.
    near(origin(&e, id), DVec3::new(1., 0., 1.), EXACT);
    move_pivot(&mut e, 0., 0., 1.);
    let p = pivot(&e, id);
    near(p.position, DVec3::new(0., 0., -1.), EXACT);
    near(p.position_compensation, DVec3::new(0., 0., 2.), EXACT);
    let t = &e.scene.item(id).unwrap().transform;
    assert_eq!(t.translation, DVec3::ZERO);
    near(t.rotation, DVec3::Y * 90f64.to_radians(), EXACT);
    assert!(e.scene.world_matrix(id).unwrap().abs_diff_eq(before, EXACT));
    near(e.scene.item_pivot(id).unwrap(), DVec3::Z, EXACT);
    e.dispatch(Command::Undo).unwrap();
    near(pivot(&e, id).position, DVec3::X, EXACT);
}

#[test]
fn its22_a_turned_pivot_goes_into_the_rotation_compensation() {
    let degrees = |v: DVec3| v.map(f64::to_degrees);
    for (x, compensation) in [
        (30., DVec3::new(-25.659, 16.102, -33.690)),
        (45., DVec3::new(-30., 35.264, -54.736)),
    ] {
        let (mut e, id) = pivot_mode();
        rotate_item(&mut e, id, 0., 90., 0.);
        e.scene.item_mut(id).unwrap().transform.scale = DVec3::new(2., 1., 0.5);
        let before = e.scene.world_matrix(id).unwrap();
        turn_pivot(&mut e, x, 0., 0.);
        near(degrees(pivot(&e, id).rotation), DVec3::X * x, EXACT);
        near(
            degrees(pivot(&e, id).rotation_compensation),
            compensation,
            MEASURED,
        );
        assert!(e.scene.world_matrix(id).unwrap().abs_diff_eq(before, EXACT));
    }
    // Turning the item changes neither, and doesn't turn the pivot; a
    // second pivot turn starts from the item's whole turn then.
    let (mut e, id) = pivot_mode();
    rotate_item(&mut e, id, 0., 90., 0.);
    turn_pivot(&mut e, 30., 0., 0.);
    let frame = e.scene.item_frame(id, Mode::Pivot).unwrap();
    rotate_item(&mut e, id, 0., 90., 40.);
    let turned = e.scene.item_frame(id, Mode::Pivot).unwrap();
    assert!(turned.abs_diff_eq(frame, EXACT));
    let before = e.scene.world_matrix(id).unwrap();
    turn_pivot(&mut e, 10., 20., 45.);
    let p = pivot(&e, id);
    near(
        degrees(p.rotation),
        DVec3::new(-6.626, 21.308, 41.985),
        MEASURED,
    );
    near(
        degrees(p.rotation_compensation),
        DVec3::new(28.708, -21.549, -42.355),
        MEASURED,
    );
    assert!(e.scene.world_matrix(id).unwrap().abs_diff_eq(before, EXACT));
    // Its rows come without the position ones.
    let rows = &e
        .scene
        .item(id)
        .unwrap()
        .transform_stack
        .as_ref()
        .unwrap()
        .slots;
    use StackSlot::{Pivot as Row, Primary};
    assert_eq!(
        rows[..],
        [
            Primary(StackKind::Position),
            Row(PivotRow::RotationCompensation),
            Row(PivotRow::Rotation),
            Primary(StackKind::Rotation),
            Row(PivotRow::RotationInverse),
            Primary(StackKind::Scale),
        ]
    );
}

/// The measured item: Position (1, 2, 3), Rotation Y 40, its pivot at
/// world (2, 2, 3) turned 30 about X.
fn posed() -> (Editor, u64) {
    let (mut e, id) = pivot_mode();
    e.scene.item_mut(id).unwrap().transform.translation = DVec3::new(1., 2., 3.);
    rotate_item(&mut e, id, 0., 40., 0.);
    move_pivot(&mut e, 2., 2., 3.);
    turn_pivot(&mut e, 30., 0., 0.);
    (e, id)
}

#[test]
fn a_pivot_value_set_directly_moves_the_item() {
    let (e, id) = posed();
    near(
        pivot(&e, id).position,
        DVec3::new(0.766, 0., 0.643),
        MEASURED,
    );
    near(
        pivot(&e, id).position_compensation,
        DVec3::new(0.234, 0., -0.643),
        MEASURED,
    );
    let (mut moved, _) = posed();
    set_channel(&mut moved, id, "pivot.pos.X", 1.5);
    near(
        origin(&moved, id),
        DVec3::new(1.17171, 2., 3.47178),
        MEASURED,
    );
    let (mut turned, _) = posed();
    set_channel(&mut turned, id, "pivot.rot.X", 60f64.to_radians());
    near(
        origin(&turned, id),
        DVec3::new(1.0603, 1.7558, 2.7605),
        MEASURED,
    );
    near(
        turned.scene.item_pivot(id).unwrap(),
        DVec3::new(2., 2., 3.),
        EXACT,
    );
}

#[test]
fn a_moved_center_takes_the_pivot_along() {
    let (mut e, id) = posed();
    let before = pivot(&e, id);
    let world = e.scene.world_matrix(id).unwrap();
    let corner = world.transform_point3(e.scene.item(id).unwrap().mesh.vertices[0]);
    e.dispatch(Command::Mode(Mode::Center)).unwrap();
    line(
        &mut e,
        "operandi.transform.setPosition mode:world x:1.5 y:2 z:4",
    );
    assert_eq!(pivot(&e, id), before);
    near(origin(&e, id), DVec3::new(1.5, 2., 4.), EXACT);
    near(
        e.scene.item_pivot(id).unwrap(),
        DVec3::new(2.5, 2., 4.),
        EXACT,
    );
    let world = e.scene.world_matrix(id).unwrap();
    let after = world.transform_point3(e.scene.item(id).unwrap().mesh.vertices[0]);
    near(after, corner, EXACT);
}

/// The measured item with a child at the world origin and a grandchild, in
/// Center mode; its pivot tilted 30 about X when `tilted`.
fn center_mode(tilted: bool) -> (Editor, u64, [u64; 2]) {
    let (mut e, id) = posed();
    if !tilted {
        turn_pivot(&mut e, 0., 0., 0.);
    }
    let mut parent = id;
    let family = [DVec3::ZERO, DVec3::new(-1., 0., 2.)].map(|at| {
        e.dispatch(Command::NewMesh).unwrap();
        let child = e.scene.active().unwrap().id;
        let world = e.scene.world_matrix(parent).unwrap();
        let (_, turn, place) =
            (world.inverse() * DMat4::from_translation(at)).to_scale_rotation_translation();
        let item = e.scene.item_mut(child).unwrap();
        item.parent = Some(parent);
        item.transform.set_rotation_order(RotationOrder::Zxy);
        item.transform.translation = place;
        item.transform.rotation = RotationOrder::Zxy.angles(turn);
        parent = child;
        child
    });
    e.dispatch(Command::SelectItem(Some(id))).unwrap();
    e.dispatch(Command::Mode(Mode::Center)).unwrap();
    (e, id, family)
}

fn world_corners(scene: &Scene, id: u64) -> Vec<DVec3> {
    let world = scene.world_matrix(id).unwrap();
    let points = &scene.item(id).unwrap().mesh.vertices;
    points.iter().map(|&p| world.transform_point3(p)).collect()
}

/// PIV-D01, measured: only Rotation changes, the pivot stays, and the
/// geometry and the children jump along with the center, unturned.
#[test]
fn a_turned_center_swings_around_its_offset_pivot() {
    let jump = DVec3::new(0.13397, 0., 0.5);
    for (tilted, rotation) in [
        (false, DVec3::new(0., 70., 0.)),
        (true, DVec3::new(3.32575, 65.70535, -14.50247)),
    ] {
        let (mut e, id, [child, grandchild]) = center_mode(tilted);
        let before = e.scene.clone();
        turn_pivot(&mut e, 0., 70., 0.);
        let item = e.scene.item(id).unwrap();
        assert_eq!(item.transform.translation, DVec3::new(1., 2., 3.));
        near(item.transform.rotation.map(f64::to_degrees), rotation, 1e-4);
        assert_eq!(e.scene.pivot_of(id), before.pivot_of(id));
        near(
            e.scene.item_pivot(id).unwrap(),
            DVec3::new(2., 2., 3.),
            EXACT,
        );
        near(origin(&e, id), DVec3::new(1., 2., 3.) + jump, 1e-4);
        for (a, b) in world_corners(&before, id)
            .into_iter()
            .zip(world_corners(&e.scene, id))
        {
            near(b, a + jump, 1e-4);
        }
        near(origin(&e, child), jump, 1e-4);
        near(origin(&e, grandchild), DVec3::new(-1., 0., 2.) + jump, 1e-4);
        let moved = &e.scene.item(child).unwrap().transform;
        near(moved.translation, DVec3::new(2.47706, -2., -1.96575), 1e-4);
        near(
            moved.rotation.map(f64::to_degrees),
            DVec3::new(0., -70., 0.),
            1e-4,
        );
        assert_eq!(e.scene.item(grandchild), before.item(grandchild));
        let after = e.scene.clone();
        e.dispatch(Command::Undo).unwrap();
        assert_eq!(e.scene, before);
        e.dispatch(Command::Redo).unwrap();
        assert_eq!(e.scene, after);
    }
}

/// Measured: a pivot that is only tilted doesn't make the geometry jump.
#[test]
fn a_turned_center_with_only_a_tilted_pivot_keeps_the_geometry() {
    let (mut e, id) = pivot_mode();
    e.scene.item_mut(id).unwrap().transform.translation = DVec3::new(1., 2., 3.);
    rotate_item(&mut e, id, 0., 40., 0.);
    turn_pivot(&mut e, 30., 0., 0.);
    let (corners, tilt) = (world_corners(&e.scene, id), pivot(&e, id));
    e.dispatch(Command::Mode(Mode::Center)).unwrap();
    turn_pivot(&mut e, 0., 70., 0.);
    let rotation = e.scene.item(id).unwrap().transform.rotation;
    near(
        rotation.map(f64::to_degrees),
        DVec3::new(3.32575, 65.70535, -14.50247),
        1e-4,
    );
    assert_eq!(pivot(&e, id), tilt);
    for (a, b) in corners.into_iter().zip(world_corners(&e.scene, id)) {
        near(a, b, EXACT);
    }
}

fn drag_turn(e: &mut Editor, degrees: f64, about: DVec3) {
    drag_turn_by(e, DVec3::Y * degrees, about);
}

fn drag_turn_by(e: &mut Editor, degrees: DVec3, about: DVec3) {
    e.dispatch(Command::Activate(Tool::Rotate)).unwrap();
    e.dispatch(Command::SetActionCenter(about)).unwrap();
    let mut params = e.session.live.as_ref().unwrap().params.clone();
    params.delta = degrees;
    e.dispatch(Command::Preview(params)).unwrap();
}

/// Measured (PIVOT-ANSWERS 25): with the Rotate tool the geometry slides by
/// the same step whatever the tool turns about, the center goes where the
/// tool puts it, and the children stay.
#[test]
fn the_rotate_tool_slides_the_geometry_of_a_center_with_an_offset_pivot() {
    let place = DVec3::new(1., 2., 3.);
    let far = DVec3::new(2.36603, 2., 2.09808);
    for (degrees, about, slide, position, center, local) in [
        (
            30.,
            place,
            DVec3::new(0.13397, 0., 0.5),
            DVec3::new(0.86603, 2., 2.5),
            place,
            DVec3::new(-0.42402, 0., 0.29691),
        ),
        (
            30.,
            DVec3::ZERO,
            DVec3::new(0.13397, 0., 0.5),
            DVec3::new(2.23205, 2., 1.59808),
            far,
            DVec3::new(-1.73876, 0., -0.67826),
        ),
        (
            20.5,
            place,
            DVec3::new(0.06333, 0., 0.35021),
            DVec3::new(0.93667, 2., 2.64979),
            place,
            DVec3::new(-0.27362, 0., 0.22757),
        ),
    ] {
        let (mut e, id, family) = center_mode(false);
        let before = e.scene.clone();
        let old = before.world_matrix(id).unwrap();
        let first = before.item(id).unwrap().mesh.vertices[0];
        drag_turn(&mut e, degrees, about);
        let shown = e.evaluated_display().unwrap();
        e.dispatch(Command::Drop).unwrap();
        let item = e.scene.item(id).unwrap();
        near(item.transform.translation, position, 1e-4);
        near(
            item.transform.rotation.map(f64::to_degrees),
            DVec3::Y * (40. + degrees),
            1e-6,
        );
        near(origin(&e, id), center, 1e-4);
        assert_eq!(e.scene.pivot_of(id), before.pivot_of(id));
        // The measured local point is the one that was at the old center.
        let world = e.scene.world_matrix(id).unwrap();
        near(
            item.mesh.vertices[0]
                - world
                    .inverse()
                    .transform_vector3(old.transform_vector3(first)),
            local,
            1e-4,
        );
        for scene in [&shown, &e.scene] {
            for (a, b) in world_corners(&before, id)
                .into_iter()
                .zip(world_corners(scene, id))
            {
                near(b, a + slide, 1e-4);
            }
            for child in family {
                assert!(
                    scene
                        .world_matrix(child)
                        .unwrap()
                        .abs_diff_eq(before.world_matrix(child).unwrap(), EXACT)
                );
            }
        }
        for (a, b) in world_corners(&shown, id)
            .into_iter()
            .zip(world_corners(&e.scene, id))
        {
            near(a, b, EXACT);
        }
    }
}

/// Measured (PIVOT-ANSWERS 26): the same rule about any axis, with a tilted
/// pivot and on a scaled item, whose Scale and size stay (the measured app
/// drops the scale from the mesh; ours doesn't, on purpose).
#[test]
fn the_rotate_tool_slides_tilted_and_scaled_items_by_the_same_rule() {
    let still = DVec3::new(0., 40., 0.);
    let about_y = (DVec3::new(0.13397, 0., 0.5), DVec3::new(0.86603, 2., 2.5));
    let [x, y, z] = DVec3::AXES.map(|axis| axis * 30.);
    let whole = DVec3::ONE;
    let cases = [
        (
            still,
            0.,
            whole,
            x,
            (DVec3::new(0., 0.13397, -0.5), DVec3::new(1., 1.86603, 3.5)),
            DVec3::new(22.521, 44.0953, 20.3606),
        ),
        (
            still,
            0.,
            whole,
            z,
            (
                DVec3::new(0.63397, -0.36603, 0.),
                DVec3::new(0.36603, 2.36603, 3.),
            ),
            DVec3::new(-18.7472, 36.0052, 23.8587),
        ),
        (
            DVec3::new(10., 40., 20.),
            0.,
            whole,
            y,
            about_y,
            DVec3::new(10., 70., 20.),
        ),
        (
            still,
            30.,
            whole,
            y,
            about_y,
            DVec3::new(3.3258, 65.7053, -14.5025),
        ),
        (
            still,
            0.,
            DVec3::splat(2.),
            y,
            about_y,
            DVec3::new(0., 70., 0.),
        ),
        (
            still,
            0.,
            DVec3::new(1., 2., 1.),
            y,
            about_y,
            DVec3::new(0., 70., 0.),
        ),
    ];
    for (rotation, tilt, scale, turn, (slide, position), after) in cases {
        let (mut e, id) = pivot_mode();
        let t = &mut e.scene.item_mut(id).unwrap().transform;
        t.translation = DVec3::new(1., 2., 3.);
        t.scale = scale;
        rotate_item(&mut e, id, rotation.x, rotation.y, rotation.z);
        move_pivot(&mut e, 2., 3., 3.);
        turn_pivot(&mut e, tilt, 0., 0.);
        e.dispatch(Command::Mode(Mode::Center)).unwrap();
        let (corners, before) = (world_corners(&e.scene, id), pivot(&e, id));
        drag_turn_by(&mut e, turn, DVec3::new(1., 2., 3.));
        let shown = e.evaluated_display().unwrap();
        e.dispatch(Command::Drop).unwrap();
        let t = &e.scene.item(id).unwrap().transform;
        near(t.translation, position, 1e-4);
        near(t.rotation.map(f64::to_degrees), after, 1e-3);
        near(t.scale, scale, EXACT);
        assert_eq!(pivot(&e, id), before);
        for scene in [&shown, &e.scene] {
            for (a, b) in corners.iter().zip(world_corners(scene, id)) {
                near(b, *a + slide, 1e-4);
            }
        }
    }
}

/// Measured: without a pivot the geometry stays. Cancel puts all back.
#[test]
fn the_rotate_tool_keeps_the_geometry_of_a_center_without_a_pivot() {
    let (mut e, id) = pivot_mode();
    e.scene.item_mut(id).unwrap().transform.translation = DVec3::new(1., 2., 3.);
    rotate_item(&mut e, id, 0., 40., 0.);
    e.dispatch(Command::Mode(Mode::Center)).unwrap();
    let corners = world_corners(&e.scene, id);
    drag_turn(&mut e, 30., DVec3::ZERO);
    e.dispatch(Command::Drop).unwrap();
    near(origin(&e, id), DVec3::new(2.36603, 2., 2.09808), 1e-4);
    for (a, b) in corners.into_iter().zip(world_corners(&e.scene, id)) {
        near(a, b, EXACT);
    }
    let (mut e, _, _) = center_mode(true);
    let before = e.scene.clone();
    drag_turn(&mut e, 30., DVec3::ZERO);
    assert_ne!(e.scene, before);
    e.dispatch(Command::Cancel).unwrap();
    assert_eq!(e.scene, before);
}

/// Measured: an item without geometry swings the same way.
#[test]
fn a_locator_s_turned_center_swings_too() {
    let mut e = Editor::default();
    let id = e.scene.add_locator().unwrap();
    e.dispatch(Command::SelectItem(Some(id))).unwrap();
    e.scene.item_mut(id).unwrap().transform.translation = DVec3::new(1., 2., 3.);
    rotate_item(&mut e, id, 0., 40., 0.);
    e.dispatch(Command::Mode(Mode::Pivot)).unwrap();
    move_pivot(&mut e, 2., 2., 3.);
    e.dispatch(Command::Mode(Mode::Center)).unwrap();
    turn_pivot(&mut e, 0., 70., 0.);
    near(origin(&e, id), DVec3::new(1.13397, 2., 3.5), 1e-4);
    near(
        e.scene.item_pivot(id).unwrap(),
        DVec3::new(2., 2., 3.),
        EXACT,
    );
}

/// Measured: the item takes the pivot's place and its own turn, the pivot's
/// rows go, and the geometry stays.
#[test]
fn center_to_pivot_takes_the_pivot_s_place_and_turn_and_removes_its_rows() {
    for turned in [false, true] {
        let (mut e, id) = pivot_mode();
        let t = &mut e.scene.item_mut(id).unwrap().transform;
        t.translation = DVec3::new(1., 2., 3.);
        t.scale = DVec3::new(2., 1., 0.5);
        rotate_item(&mut e, id, 0., 40., 0.);
        move_pivot(&mut e, 2., 2., 3.);
        if turned {
            turn_pivot(&mut e, 30., 0., 0.);
        }
        line(
            &mut e,
            &format!("operandi.key.add channel:{id}:pivot.pos.X frame:0 value:0.5"),
        );
        let corner = |e: &Editor| {
            let world = e.scene.world_matrix(id).unwrap();
            world.transform_point3(e.scene.item(id).unwrap().mesh.vertices[0])
        };
        let before = corner(&e);
        let place = e.scene.item_pivot(id).unwrap();
        e.dispatch(Command::Mode(Mode::Item)).unwrap();
        line(&mut e, "operandi.center.toPivot");
        let item = e.scene.item(id).unwrap();
        assert!(item.pivot().is_none() && item.transform_stack.is_none());
        near(item.transform.translation, place, EXACT);
        let turn = if turned { DVec3::X * 30. } else { DVec3::ZERO };
        near(item.transform.rotation.map(f64::to_degrees), turn, 1e-6);
        near(corner(&e), before, EXACT);
        assert!(e.scene.animation.channels.is_empty());
    }
}

/// Measured: the frozen entry becomes 0 and the pivot keeps its values, so
/// Freeze Position moves the pivot by the old Position.
#[test]
fn freeze_keeps_the_pivot_values() {
    for (part, center, place) in [
        ("translation", DVec3::ZERO, DVec3::X),
        (
            "rotation",
            DVec3::new(1.20979, 2.18108, 2.41453),
            DVec3::new(2., 2., 3.),
        ),
    ] {
        let (mut e, id) = posed();
        let before = pivot(&e, id);
        e.dispatch(Command::Mode(Mode::Item)).unwrap();
        line(&mut e, &format!("transform.freeze {part}"));
        assert_eq!(pivot(&e, id), before);
        near(origin(&e, id), center, MEASURED);
        near(e.scene.item_pivot(id).unwrap(), place, MEASURED);
    }
}

fn keyed_at(e: &Editor, at: time_tick::Tick) -> Vec<String> {
    let channels = e.scene.animation.channels.iter();
    channels
        .filter(|(_, c)| c.curve.key_at(at).is_some())
        .map(|(k, _)| k.channel.clone())
        .collect()
}

#[test]
fn its25_a_pivot_command_keys_the_pivot_channels_that_have_keys() {
    let at = |e: &Editor, frame: f64| animation::at_frames(e.scene.time.rate, frame);
    for auto_key in [animation::AutoKey::Off, animation::AutoKey::Animated] {
        for keyed in [&[][..], &["pivot.pos.X"], &rig::PIVOT_CHANNELS] {
            let (mut e, id) = pivot_mode();
            e.scene.animation.settings.auto_key = auto_key;
            for name in keyed {
                line(
                    &mut e,
                    &format!("operandi.key.add channel:{id}:{name} frame:0 value:0"),
                );
            }
            line(&mut e, "operandi.time.set frame:12");
            move_pivot(&mut e, 1., 0., 0.);
            turn_pivot(&mut e, 0., 30., 0.);
            let then = keyed_at(&e, at(&e, 12.));
            assert_eq!(then.len(), keyed.len(), "{then:?}");
            assert!(keyed.iter().all(|n| then.iter().any(|k| k == n)));
        }
    }
}

/// Measured: with Auto Key set to All it keys the edited part and its
/// compensation, there and nowhere else.
#[test]
fn its25_a_pivot_command_with_auto_key_all_keys_all_axes() {
    let (mut e, _) = pivot_mode();
    e.scene.animation.settings.auto_key = animation::AutoKey::All;
    line(&mut e, "operandi.time.set frame:12");
    move_pivot(&mut e, 1., 0., 0.);
    let channels = &e.scene.animation.channels;
    assert_eq!(channels.len(), 6, "{:?}", channels.keys());
    assert!(channels.values().all(|c| c.curve.keys.len() == 1));
}

/// Measured: with only Pivot Position X keyed, the rest of the edit holds at
/// every time, so the item is off its place at the first key.
#[test]
fn its25_a_pivot_with_one_keyed_channel_drifts_as_measured() {
    let (mut e, id) = posed();
    let x = pivot(&e, id).position.x;
    line(
        &mut e,
        &format!("operandi.key.add channel:{id}:pivot.pos.X frame:0 value:{x}"),
    );
    line(&mut e, "operandi.time.set frame:12");
    move_pivot(&mut e, 2.5, 2., 3.);
    for (frame, at) in [
        (0., DVec3::new(0.91039, 2., 2.7538)),
        (6., DVec3::new(0.95519, 2., 2.8769)),
        (12., DVec3::new(1., 2., 3.)),
    ] {
        let mut scene = e.scene.clone();
        pose(&mut scene, animation::at_frames(e.scene.time.rate, frame));
        let origin = scene.world_matrix(id).unwrap().w_axis.truncate();
        near(origin, at, MEASURED);
    }
}

/// Dragging a pivot that has keys keys all its axes and the compensation,
/// so the item stays put at every time (ours; the measured app leaves the
/// compensation unkeyed there and the item shifts at the other times).
#[test]
fn a_dragged_pivot_with_keys_holds_the_item_still_at_every_time() {
    for auto_key in [
        animation::AutoKey::Off,
        animation::AutoKey::Animated,
        animation::AutoKey::All,
    ] {
        let (mut e, id) = posed();
        e.scene.animation.settings.auto_key = auto_key;
        let x = pivot(&e, id).position.x;
        line(
            &mut e,
            &format!("operandi.key.add channel:{id}:pivot.pos.X frame:0 value:{x}"),
        );
        line(&mut e, "operandi.time.set frame:12");
        drag_pivot(&mut e, DVec3::new(0.5, 0.25, 0.));
        for frame in [0., 3., 6., 12., 20.] {
            let mut scene = e.scene.clone();
            pose(&mut scene, animation::at_frames(e.scene.time.rate, frame));
            let origin = scene.world_matrix(id).unwrap().w_axis.truncate();
            near(origin, DVec3::new(1., 2., 3.), EXACT);
        }
        let then = keyed_at(&e, animation::at_frames(e.scene.time.rate, 12.));
        assert_eq!(then.len(), 6, "{auto_key:?}: {then:?}");
    }
}

/// Measured: a drag of a pivot without keys makes them only with Auto Key
/// set to All, for the edited part and its compensation.
#[test]
fn a_dragged_pivot_without_keys_follows_auto_key() {
    for (auto_key, keys) in [
        (animation::AutoKey::Off, 0),
        (animation::AutoKey::Animated, 0),
        (animation::AutoKey::All, 6),
    ] {
        let (mut e, _) = posed();
        e.scene.animation.settings.auto_key = auto_key;
        line(&mut e, "operandi.time.set frame:12");
        drag_pivot(&mut e, DVec3::X);
        assert_eq!(e.scene.animation.channels.len(), keys, "{auto_key:?}");
    }
}

fn drag_pivot(e: &mut Editor, by: DVec3) {
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    let mut params = e.session.live.as_ref().unwrap().params.clone();
    params.delta = by;
    e.dispatch(Command::Preview(params)).unwrap();
    e.dispatch(Command::Drop).unwrap();
}

/// ITS-24: Rotation X keyed 0, -90, -180, -270 and the pivot moved to the
/// next edge at each of those keys (stepped) rolls a cube along the ground.
#[test]
fn its24_a_cube_rolls_edge_over_edge_with_position_untouched() {
    const TURN_FRAMES: i64 = 24;
    const TURNS: i64 = 3;
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap().into();
    item.transform.translation = DVec3::Y * 0.5;
    let id = item.id;
    for turn in 0..=TURNS {
        let angle = (-90. * turn as f64).to_radians();
        let frame = turn * TURN_FRAMES;
        line(
            &mut e,
            &format!("operandi.key.add channel:{id}:rot.X frame:{frame} value:{angle}"),
        );
    }
    for name in rig::PIVOT_CHANNELS {
        line(
            &mut e,
            &format!("operandi.key.add channel:{id}:{name} frame:0 value:0"),
        );
        let key = ChannelKey::new(id, name);
        let channel = e.scene.animation.channels.get_mut(&key).unwrap();
        channel.curve.stepped = true;
    }
    e.dispatch(Command::Mode(Mode::Pivot)).unwrap();
    for turn in 0..TURNS {
        line(
            &mut e,
            &format!("operandi.time.set frame:{}", turn * TURN_FRAMES),
        );
        move_pivot(&mut e, 0., 0., -0.5 - turn as f64);
    }
    for frame in 0..=TURNS * TURN_FRAMES {
        let mut scene = e.scene.clone();
        pose(
            &mut scene,
            animation::at_frames(e.scene.time.rate, frame as f64),
        );
        let item = scene.item(id).unwrap();
        near(item.transform.translation, DVec3::Y * 0.5, EXACT);
        let world = scene.world_matrix(id).unwrap();
        let low = (item.mesh.vertices.iter())
            .map(|&p| world.transform_point3(p).y)
            .fold(f64::INFINITY, f64::min);
        assert!(low.abs() < 1e-6, "frame {frame}: the cube is at {low}");
        if frame % TURN_FRAMES == 0 {
            let along = -(frame / TURN_FRAMES) as f64;
            near(world.w_axis.truncate(), DVec3::new(0., 0.5, along), 1e-6);
        }
    }
}

#[test]
fn its42_reset_all_zeroes_the_pivot_and_keeps_its_rows() {
    let (mut e, id) = posed();
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    let rows = |e: &Editor| {
        let item = e.scene.item(id).unwrap();
        item.transform_stack.as_ref().unwrap().slots.clone()
    };
    let before = rows(&e);
    line(&mut e, "transform.reset rotation");
    assert_ne!(pivot(&e, id), Pivot::default());
    line(&mut e, "transform.reset all");
    assert_eq!(pivot(&e, id), Pivot::default());
    assert_eq!(rows(&e), before);
    near(origin(&e, id), DVec3::ZERO, EXACT);
}

#[test]
fn freeze_keeps_the_geometry_of_an_item_with_a_pivot() {
    for part in ["translation", "rotation", "scale", "all"] {
        let (mut e, id) = posed();
        e.scene.item_mut(id).unwrap().transform.scale = DVec3::new(2., 1., 0.5);
        e.dispatch(Command::Mode(Mode::Item)).unwrap();
        let corners = |e: &Editor| {
            let world = e.scene.world_matrix(id).unwrap();
            let mesh = &e.scene.item(id).unwrap().mesh;
            let points = mesh.vertices.iter();
            points
                .map(|&p| world.transform_point3(p))
                .collect::<Vec<_>>()
        };
        let before = corners(&e);
        line(&mut e, &format!("transform.freeze {part}"));
        for (a, b) in before.into_iter().zip(corners(&e)) {
            near(a, b, EXACT);
        }
    }
}

#[test]
fn reparenting_keeps_an_item_with_a_pivot_in_place() {
    let (mut e, id) = posed();
    let parent = e.scene.add_locator().unwrap();
    let t = &mut e.scene.item_mut(parent).unwrap().transform;
    t.translation = DVec3::new(-3., 1., 0.5);
    t.rotation = DVec3::new(0.4, 0.2, -0.9);
    let before = e.scene.world_matrix(id).unwrap();
    line(
        &mut e,
        &format!("operandi.rig.parent items:{id} parent:{parent} compensate:true"),
    );
    assert_eq!(e.scene.item(id).unwrap().parent, Some(parent));
    assert!(e.scene.world_matrix(id).unwrap().abs_diff_eq(before, EXACT));
}

#[test]
fn pivot_rows_save_and_reopen() {
    let (e, id) = posed();
    let bytes = persistence::encode(&e.scene).unwrap();
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(back.item(id), e.scene.item(id));
    // An older version number can't claim them.
    let mut doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], 180);
    doc["version"] = 178.into();
    let why = persistence::decode(&serde_json::to_vec(&doc).unwrap()).unwrap_err();
    assert!(why.contains("180"), "{why}");
}

#[test]
fn an_older_file_s_rig_pivot_becomes_rows_that_place_the_item_as_before() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.transform.translation = DVec3::new(1., 2., 3.);
    item.transform.rotation = DVec3::new(0.3, -0.7, 1.1);
    let id = item.id;
    let own = item.transform.matrix();
    let bytes = persistence::encode(&e.scene).unwrap();
    let mut doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    doc["version"] = 178.into();
    let (at, turn) = (DVec3::new(0.5, -0.25, 1.), DVec3::new(0.3, 0.8, -0.4));
    doc["scene"]["animation"]["rig"]["pivots"] = serde_json::json!([
        { "item": id, "position": at, "rotation": turn }
    ]);
    let back = persistence::decode(&serde_json::to_vec(&doc).unwrap()).unwrap();
    // Before version 180: move · P · Rp · turn · Rp⁻¹ · P⁻¹, X outermost.
    let tilt = glam::DMat4::from_euler(EulerRot::XYZ, turn.x, turn.y, turn.z);
    let to = glam::DMat4::from_translation;
    let turned = glam::DMat4::from_mat3(glam::DMat3::from_mat4(own));
    let was = to(DVec3::new(1., 2., 3.)) * to(at) * tilt * turned * tilt.inverse() * to(-at);
    assert!(back.world_matrix(id).unwrap().abs_diff_eq(was, EXACT));
    near(back.pivot_of(id).unwrap().position, at, EXACT);
    // It saves as rows from then on.
    let again = persistence::decode(&persistence::encode(&back).unwrap()).unwrap();
    assert_eq!(again.item(id), back.item(id));
}

/// The scene written as LXO and opened again, with the export's notes.
fn through_lxo(scene: &Scene, name: &str) -> (Scene, Vec<String>) {
    use operandi_core::{interchange, lxo};
    let file = format!("operandi-{name}-{}.lxo", std::process::id());
    let path = std::env::temp_dir().join(file);
    let report = interchange::export(&path, scene, interchange::ExportFormat::Lxo).unwrap();
    let loaded = lxo::load(&path, &mut lxo::Control::new(&mut |_| true)).unwrap();
    std::fs::remove_file(path).unwrap();
    (loaded.scene, report.notes)
}

/// The posed item with an added Position and
/// a zeroed Rotation.
fn every_kind_of_row() -> (Editor, u64) {
    let (mut e, id) = posed();
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    line(&mut e, "operandi.transform.zero rotation");
    line(&mut e, "operandi.transform.addEntry position");
    let stack = e.scene.item_mut(id).unwrap().transform_stack.as_mut();
    for slot in &mut stack.unwrap().slots {
        if let StackSlot::Extra(entry) = slot
            && !entry.zero
        {
            entry.name = "Lift".into();
            entry.value = DVec3::new(0., 5., 0.);
        }
    }
    (e, id)
}

/// LXO files keep a mesh's pivot, added and Zero rows (ITS-61).
#[test]
fn lxo_export_keeps_every_row() {
    let (e, id) = every_kind_of_row();
    let (loaded, notes) = through_lxo(&e.scene, "transform-rows");
    let back = loaded.active().unwrap().id;
    let (want, got) = (e.scene.world_matrix(id), loaded.world_matrix(back));
    assert!(got.unwrap().abs_diff_eq(want.unwrap(), 1e-5));
    let (want, got) = (e.scene.item_pivot(id), loaded.item_pivot(back));
    near(got.unwrap(), want.unwrap(), 1e-5);
    let names = |scene: &Scene, id| -> Vec<String> {
        let stack = scene.item(id).unwrap().transform_stack.clone().unwrap();
        let name = |s: &StackSlot| match s {
            StackSlot::Extra(x) => format!("{} {:?} {}", x.name, x.kind, x.zero),
            other => format!("{other:?}"),
        };
        stack.slots.iter().map(name).collect()
    };
    assert_eq!(names(&loaded, back), names(&e.scene, id));
    assert!(names(&loaded, back).contains(&"Lift Position false".to_string()));
    assert!(!notes.iter().any(|n| n.contains("transform")), "{notes:?}");
}

/// A mesh with shear can't have its rows written yet: its Position,
/// Rotation and Scale carry the added transforms, so it lands where it is.
#[test]
fn lxo_export_places_a_leaning_mesh_with_added_transforms() {
    let (mut e, id) = every_kind_of_row();
    let lean = &mut e.scene.item_mut(id).unwrap().transform.shear;
    *lean = DVec3::new(0.3, 0., 0.);
    let corner = |scene: &Scene, id| {
        let item = scene.item(id).unwrap();
        let point = item.mesh.vertices[0];
        scene.world_matrix(id).unwrap().transform_point3(point)
    };
    let want = corner(&e.scene, id);
    let (loaded, notes) = through_lxo(&e.scene, "leaning-rows");
    near(corner(&loaded, loaded.active().unwrap().id), want, 1e-5);
    let told = |n: &String| n.contains("added transforms combined");
    assert!(notes.iter().any(told), "{notes:?}");
}
