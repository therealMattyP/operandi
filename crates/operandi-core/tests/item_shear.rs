//! Item shear (docs/ITEM_SHEAR.md).
//!
//! Step 1: an item holds a lean. It is part of the item's own matrix, so
//! parents and children compose; the script commands set and read it;
//! undo, redo and save/reopen agree; a scene that uses it saves as version
//! 82; Reset All and Freeze know it; an aimed item keeps it.
//!
//! Step 2: nothing is refused for want of a lean. Parent keeping position
//! and the drop actions put it into the item's shear, and a leaning item
//! keeps its lean through Match, Insert and Place. (Item-mode edits are in
//! `ac_rules_step4.rs`, Freeze's children in `freeze_transforms.rs`,
//! Delete and Group Locators in `group_locators.rs`.)
//!
//! Step 3a: the three shear channels key, pose and Auto Key like any
//! other channel.
//!
//! Step 6: a leaning item's handle shows square axes (X as it is, Y made
//! square to it), in Item mode and for the Pivot and Parent centres.
use glam::{DMat3, DMat4, DVec3};
use operandi_core::camera_props::TransformReset;
use operandi_core::*;

fn line(e: &mut Editor, text: &str) -> Result<Option<String>> {
    command_line::run_line(e, text).expect("a headless command line")
}

fn editor() -> Editor {
    let mut e = Editor::default();
    e.next_item_id = e.scene.next_id;
    e
}

/// A new 1 m cube mesh item with transform `t`, under `parent`.
fn add_cube(e: &mut Editor, t: scene::Transform, parent: Option<u64>) -> u64 {
    e.scene.new_mesh().unwrap();
    e.next_item_id = e.scene.next_id;
    let item = e.scene.items.last_mut().unwrap();
    item.mesh = Mesh::box_mesh(DVec3::new(0.25, 0.5, -0.1), DVec3::ONE, 0)
        .unwrap()
        .into();
    item.transform = t;
    item.parent = parent;
    item.id
}

fn select(e: &mut Editor, ids: &[u64]) {
    e.scene.selection.mode = Mode::Item;
    e.scene.selection.item = ids.first().copied();
    e.scene.selection.also = ids[1..].to_vec().into();
}

fn world_points(e: &Editor, id: u64) -> Vec<DVec3> {
    let w = e.scene.world_matrix(id).unwrap();
    let item = e.scene.item(id).unwrap();
    item.mesh
        .vertices
        .iter()
        .map(|p| w.transform_point3(*p))
        .collect()
}

fn same_points(a: &[DVec3], b: &[DVec3]) {
    assert_eq!(a.len(), b.len());
    for (p, q) in a.iter().zip(b) {
        assert!(p.abs_diff_eq(*q, 1e-9), "{p} vs {q}");
    }
}

fn leaning() -> scene::Transform {
    scene::Transform {
        translation: DVec3::new(1., 2., 3.),
        rotation: DVec3::new(0.3, -0.7, 1.1),
        scale: DVec3::new(2., 0.5, 1.5),
        shear: DVec3::new(0.5, -0.25, 0.75),
        ..Default::default()
    }
}

fn version(bytes: &[u8]) -> u64 {
    let doc: serde_json::Value = serde_json::from_slice(bytes).unwrap();
    doc["version"].as_u64().unwrap()
}

#[test]
fn a_child_follows_its_parents_lean_and_adds_its_own() {
    let mut e = editor();
    let parent = add_cube(&mut e, leaning(), None);
    let child_t = scene::Transform {
        translation: DVec3::new(0., 1., 0.),
        shear: DVec3::new(0., 0., 2.),
        ..Default::default()
    };
    let child = add_cube(&mut e, child_t.clone(), Some(parent));
    let world = e.scene.world_matrix(child).unwrap();
    assert!(world.abs_diff_eq(leaning().matrix() * child_t.matrix(), 1e-12));
    // The parent's matrix is move · turn · shear · scale.
    let t = leaning();
    let by_hand = DMat4::from_translation(t.translation)
        * DMat4::from_quat(t.rotation_quat())
        * DMat4::from_mat3(DMat3::from_cols(
            DVec3::X,
            DVec3::new(0.5, 1., 0.),
            DVec3::new(-0.25, 0.75, 1.),
        ))
        * DMat4::from_scale(t.scale);
    assert!(
        e.scene
            .world_matrix(parent)
            .unwrap()
            .abs_diff_eq(by_hand, 1e-12)
    );
    e.scene.validate().unwrap();
}

#[test]
fn the_channel_command_sets_and_reads_it_in_one_undo_step() {
    let mut e = editor();
    let id = add_cube(&mut e, scene::Transform::default(), None);
    select(&mut e, &[id]);
    let steps = e.history.undo.len();
    line(
        &mut e,
        &format!("transform.channel name:shearXY value:0.5 item:{id}"),
    )
    .unwrap();
    assert_eq!(
        e.scene.item(id).unwrap().transform.shear,
        DVec3::new(0.5, 0., 0.)
    );
    assert_eq!(e.history.undo.len(), steps + 1);
    let read = line(
        &mut e,
        &format!("transform.channel name:shearXY value:? item:{id}"),
    )
    .unwrap()
    .unwrap();
    assert!(read.ends_with("shearXY = 0.5"), "{read}");
    // The top of the cube leans half its height toward +X.
    let top = e.scene.world_matrix(id).unwrap().transform_point3(DVec3::Y);
    assert!(top.abs_diff_eq(DVec3::new(0.5, 1., 0.), 1e-12));
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.item(id).unwrap().transform.shear, DVec3::ZERO);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(
        e.scene.item(id).unwrap().transform.shear,
        DVec3::new(0.5, 0., 0.)
    );
    // item.transform takes all three at once and leaves the rest alone.
    line(&mut e, &format!("item.transform item:{id} shear:0,1,2")).unwrap();
    let t = &e.scene.item(id).unwrap().transform;
    assert_eq!(t.shear, DVec3::new(0., 1., 2.));
    assert_eq!(t.scale, DVec3::ONE);
    // Not a number, or no such channel: nothing changes.
    assert!(
        line(
            &mut e,
            &format!("transform.channel name:shearXY value:lots item:{id}")
        )
        .is_err()
    );
    assert!(
        line(
            &mut e,
            &format!("transform.channel name:shearYX value:1 item:{id}")
        )
        .is_err()
    );
    assert_eq!(
        e.scene.item(id).unwrap().transform.shear,
        DVec3::new(0., 1., 2.)
    );
}

#[test]
fn a_skewed_scene_saves_as_version_82_and_reopens_the_same() {
    let mut e = editor();
    let id = add_cube(&mut e, scene::Transform::default(), None);
    let plain = persistence::encode(&e.scene).unwrap();
    assert!(version(&plain) < 82, "no skew, no new number");
    assert!(!String::from_utf8_lossy(&plain).contains("\"shear\""));
    e.scene.item_mut(id).unwrap().transform = leaning();
    let bytes = persistence::encode(&e.scene).unwrap();
    assert_eq!(version(&bytes), 82);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(back.item(id).unwrap().transform, leaning());
    assert_eq!(
        back.world_matrix(id).unwrap(),
        e.scene.world_matrix(id).unwrap()
    );
    // An older number on a file that holds a skew is refused.
    let mut doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    doc["version"] = 81.into();
    let err = persistence::decode(&serde_json::to_vec(&doc).unwrap()).unwrap_err();
    assert!(err.contains("82"), "{err}");
}

#[test]
fn a_lean_that_is_not_a_number_is_not_a_scene() {
    let mut e = editor();
    let id = add_cube(&mut e, scene::Transform::default(), None);
    e.scene.item_mut(id).unwrap().transform.shear.y = f64::NAN;
    assert!(e.scene.validate().is_err());
}

#[test]
fn reset_all_clears_the_lean_and_a_part_leaves_it() {
    let mut e = editor();
    let id = add_cube(&mut e, leaning(), None);
    select(&mut e, &[id]);
    e.dispatch(Command::ResetTransform {
        items: vec![id],
        part: TransformReset::Scale,
    })
    .unwrap();
    let t = e.scene.item(id).unwrap().transform.clone();
    assert_eq!(t.scale, DVec3::ONE);
    assert_eq!(t.shear, leaning().shear);
    // Reset Shear, as the typed command: only the lean goes.
    line(&mut e, "transform.reset shear").unwrap();
    let t = e.scene.item(id).unwrap().transform.clone();
    assert_eq!(t.shear, DVec3::ZERO);
    assert_eq!(t.rotation, leaning().rotation);
    assert_eq!(e.history.undo.last().unwrap().label, "Reset Shear");
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::ResetTransform {
        items: vec![id],
        part: TransformReset::All,
    })
    .unwrap();
    let t = e.scene.item(id).unwrap().transform.clone();
    assert_eq!(t.shear, DVec3::ZERO);
    assert_eq!(e.scene.world_matrix(id).unwrap(), DMat4::IDENTITY);
}

#[test]
fn freezing_a_skewed_item_moves_nothing() {
    for part in TransformReset::ALL {
        let mut e = editor();
        let id = add_cube(&mut e, leaning(), None);
        select(&mut e, &[id]);
        let before = world_points(&e, id);
        let scene_before = e.scene.clone();
        e.dispatch(Command::FreezeTransform {
            items: vec![id],
            part,
        })
        .unwrap();
        same_points(&before, &world_points(&e, id));
        let t = &e.scene.item(id).unwrap().transform;
        match part {
            TransformReset::Position => assert_eq!(t.translation, DVec3::ZERO),
            TransformReset::Rotation => assert_eq!(t.rotation, DVec3::ZERO),
            TransformReset::Scale => assert_eq!(t.scale, DVec3::ONE),
            TransformReset::Shear => {
                assert_eq!(t.shear, DVec3::ZERO);
                assert_eq!(
                    (t.translation, t.rotation, t.scale),
                    (leaning().translation, leaning().rotation, leaning().scale)
                );
            }
            TransformReset::All => assert_eq!(*t, scene::Transform::default()),
        }
        if !matches!(part, TransformReset::All | TransformReset::Shear) {
            assert_eq!(t.shear, leaning().shear, "{part:?} leaves the lean");
        }
        e.scene.validate().unwrap();
        e.dispatch(Command::Undo).unwrap();
        assert_eq!(e.scene.items, scene_before.items);
    }
}

#[test]
fn an_aimed_item_keeps_its_lean() {
    let mut e = editor();
    let target = add_cube(
        &mut e,
        scene::Transform {
            translation: DVec3::new(0., 0., -5.),
            ..Default::default()
        },
        None,
    );
    let id = add_cube(
        &mut e,
        scene::Transform {
            scale: DVec3::new(1., 2., 1.),
            shear: DVec3::new(0.5, 0., 0.),
            ..Default::default()
        },
        None,
    );
    let plain = e.scene.world_matrix(id).unwrap();
    e.scene.item_mut(id).unwrap().common.target = Some(item_target::ItemTarget {
        item: target,
        enable: true,
        roll: 0.,
    });
    let aimed = e.scene.world_matrix(id).unwrap();
    // Whatever way the aim turns it, the shape is the same: the lengths of
    // its axes and the angles between them.
    let gram = |m: DMat4| {
        let m = DMat3::from_mat4(m);
        m.transpose() * m
    };
    assert!(gram(aimed).abs_diff_eq(gram(plain), 1e-12));
    assert!(gram(aimed).y_axis.x.abs() > 0.5, "Y still leans toward X");
}

/// The lengths of a matrix's axes and the angles between them: what a
/// turn or a move leaves alone.
fn shape_of(m: DMat4) -> DMat3 {
    let m = DMat3::from_mat4(m);
    m.transpose() * m
}

/// A parent turned and unevenly scaled, and a turned item beside it.
fn uneven_parent_and_item(e: &mut Editor) -> (u64, u64) {
    let parent = add_cube(
        e,
        scene::Transform {
            translation: DVec3::new(1., 0., 2.),
            rotation: DVec3::new(0.2, 0.9, -0.4),
            scale: DVec3::new(3., 1., 0.5),
            ..Default::default()
        },
        None,
    );
    let item = add_cube(
        e,
        scene::Transform {
            translation: DVec3::new(-2., 1., 0.),
            rotation: DVec3::new(0.5, 0., 0.7),
            scale: DVec3::new(1., 2., 1.),
            ..Default::default()
        },
        None,
    );
    (parent, item)
}

#[test]
fn parenting_in_place_under_an_uneven_parent_leans_the_item_and_back() {
    let mut e = editor();
    let (parent, item) = uneven_parent_and_item(&mut e);
    let start = e.scene.clone();
    let world = e.scene.world_matrix(item).unwrap();
    e.dispatch(Command::SetParent {
        item,
        parent: Some(parent),
        keep_position: true,
    })
    .unwrap();
    assert!(e.scene.world_matrix(item).unwrap().abs_diff_eq(world, 1e-9));
    let t = e.scene.item(item).unwrap().transform.clone();
    assert!(t.shear.abs().max_element() > 0.1, "{t:?}");
    e.scene.validate().unwrap();
    // Save and reopen: the same lean, the same place.
    let back = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(back.item(item).unwrap().transform, t);
    // Out again, in place: square once more, exactly no lean.
    e.dispatch(Command::SetParent {
        item,
        parent: None,
        keep_position: true,
    })
    .unwrap();
    let t = &e.scene.item(item).unwrap().transform;
    assert_eq!(t.shear, DVec3::ZERO);
    assert!(e.scene.world_matrix(item).unwrap().abs_diff_eq(world, 1e-9));
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.items, start.items);
}

#[test]
fn a_leaning_item_keeps_its_lean_through_the_match_drops() {
    let drop = |e: &mut Editor, action: DropAction, source: u64, destination: u64| {
        e.dispatch(Command::DropAction {
            action,
            sources: vec![source],
            destination,
            ray: None,
        })
        .unwrap();
    };
    let mut e = editor();
    let source = add_cube(&mut e, leaning(), None);
    let destination = add_cube(
        &mut e,
        scene::Transform {
            translation: DVec3::new(-4., 0., 1.),
            rotation: DVec3::new(1., 0.2, 0.),
            scale: DVec3::new(1., 3., 1.),
            ..Default::default()
        },
        None,
    );
    let start = e.scene.clone();
    let (s, d) = (
        start.world_matrix(source).unwrap(),
        start.world_matrix(destination).unwrap(),
    );
    let turn = |m: DMat4| item_shear::turn_and_shape(m).unwrap().0;

    // Match Position: only moved.
    drop(&mut e, DropAction::MatchPosition, source, destination);
    let now = e.scene.world_matrix(source).unwrap();
    assert!(now.w_axis.abs_diff_eq(d.w_axis, 1e-9));
    assert!(DMat3::from_mat4(now).abs_diff_eq(DMat3::from_mat4(s), 1e-9));
    assert_eq!(
        e.scene.item(source).unwrap().transform.shear,
        leaning().shear
    );

    // Match Rotation: the destination's turn, its own shape and place.
    e.scene = start.clone();
    drop(&mut e, DropAction::MatchRotation, source, destination);
    let now = e.scene.world_matrix(source).unwrap();
    assert!(now.w_axis.abs_diff_eq(s.w_axis, 1e-9));
    assert!(turn(now).abs_diff_eq(turn(d), 1e-9));
    assert!(shape_of(now).abs_diff_eq(shape_of(s), 1e-9));

    // Match Scale: the destination's shape (no lean), its own turn.
    e.scene = start.clone();
    drop(&mut e, DropAction::MatchScale, source, destination);
    let now = e.scene.world_matrix(source).unwrap();
    assert!(turn(now).abs_diff_eq(turn(s), 1e-9));
    assert!(shape_of(now).abs_diff_eq(shape_of(d), 1e-9));
    assert_eq!(e.scene.item(source).unwrap().transform.shear, DVec3::ZERO);

    // Match: all of it. And the other way round, a square item takes the
    // leaning one's lean.
    e.scene = start.clone();
    drop(&mut e, DropAction::Match, source, destination);
    assert!(e.scene.world_matrix(source).unwrap().abs_diff_eq(d, 1e-9));
    e.scene = start.clone();
    drop(&mut e, DropAction::Match, destination, source);
    assert!(
        e.scene
            .world_matrix(destination)
            .unwrap()
            .abs_diff_eq(s, 1e-9)
    );
    e.scene.validate().unwrap();
}

#[test]
fn insert_and_parent_in_place_keep_leaning_items_where_they_are() {
    let mut e = editor();
    let (parent, item) = uneven_parent_and_item(&mut e);
    let child = add_cube(
        &mut e,
        scene::Transform {
            translation: DVec3::new(0., 1., 0.),
            rotation: DVec3::new(0., 0.3, 0.6),
            ..Default::default()
        },
        Some(parent),
    );
    let worlds = |e: &Editor| [parent, item, child].map(|id| e.scene.world_matrix(id).unwrap());
    let before = worlds(&e);
    // Parent in Place: the item goes under the uneven parent and leans.
    e.dispatch(Command::DropAction {
        action: DropAction::ParentInPlace,
        sources: vec![item],
        destination: parent,
        ray: None,
    })
    .unwrap();
    assert_eq!(e.scene.item(item).unwrap().parent, Some(parent));
    for (now, was) in worlds(&e).iter().zip(&before) {
        assert!(now.abs_diff_eq(*was, 1e-9));
    }
    // Insert in Place: the leaning item goes between the parent and its
    // child; nothing moves.
    e.dispatch(Command::DropAction {
        action: DropAction::InsertInPlace,
        sources: vec![item],
        destination: child,
        ray: None,
    })
    .unwrap();
    assert_eq!(e.scene.item(child).unwrap().parent, Some(item));
    for (now, was) in worlds(&e).iter().zip(&before) {
        assert!(now.abs_diff_eq(*was, 1e-9));
    }
    e.scene.validate().unwrap();
}

#[test]
fn place_moves_a_leaning_item_without_changing_its_shape() {
    let mut e = editor();
    let ground = add_cube(&mut e, scene::Transform::default(), None);
    e.scene.item_mut(ground).unwrap().mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::new(4., 2., 4.), 0)
        .unwrap()
        .into();
    let source = add_cube(&mut e, leaning(), None);
    let before = e.scene.world_matrix(source).unwrap();
    // Straight down onto the ground's top face at (0.5, 1, 0.5).
    let down = drop_action::Ray {
        origin: DVec3::new(0.5, 10., 0.5),
        direction: -DVec3::Y,
    };
    e.dispatch(Command::DropAction {
        action: DropAction::Place,
        sources: vec![source],
        destination: ground,
        ray: Some(down),
    })
    .unwrap();
    let now = e.scene.world_matrix(source).unwrap();
    assert!(
        now.w_axis
            .truncate()
            .abs_diff_eq(DVec3::new(0.5, 1., 0.5), 1e-9)
    );
    assert!(DMat3::from_mat4(now).abs_diff_eq(DMat3::from_mat4(before), 1e-9));
    // Place and Align turns it whole: its up goes onto the normal, its
    // shape stays.
    e.dispatch(Command::DropAction {
        action: DropAction::PlaceAndAlign,
        sources: vec![source],
        destination: ground,
        ray: Some(down),
    })
    .unwrap();
    let now = e.scene.world_matrix(source).unwrap();
    let (turn, _) = item_shear::turn_and_shape(now).unwrap();
    assert!((turn * DVec3::Y).abs_diff_eq(DVec3::Y, 1e-9));
    assert!(shape_of(now).abs_diff_eq(shape_of(before), 1e-9));
}

#[test]
fn a_leaning_items_handle_axes_are_square() {
    let mut e = editor();
    let id = add_cube(&mut e, leaning(), None);
    select(&mut e, &[id]);
    let world = DMat3::from_mat4(e.scene.world_matrix(id).unwrap());
    let square = |b: DMat3| {
        assert!(
            (b.transpose() * b).abs_diff_eq(DMat3::IDENTITY, 1e-12),
            "{b}"
        );
        // X is the item's own X; Y is in the plane of its X and Y.
        assert!(b.x_axis.abs_diff_eq(world.x_axis.normalize(), 1e-12));
        assert!(b.z_axis.dot(world.y_axis).abs() < 1e-12);
    };
    // Item mode, the item's own axes.
    let own = ActionContext {
        center: CenterMode::Pivot,
        axis: AxisOrientation::Item,
    };
    square(
        item_pivots::item_frame(own, &e.scene, id, None)
            .unwrap()
            .basis,
    );
    // Component modes, Pivot centre with the item's axes.
    e.scene.selection.mode = Mode::Polygon;
    let frame = pivot_service::item_pivot_frame(own, &e.scene)
        .unwrap()
        .unwrap();
    square(frame.basis);
    assert!(
        frame
            .center
            .abs_diff_eq(e.scene.item_pivot(id).unwrap(), 1e-12)
    );
}

#[test]
fn scaling_a_leaning_item_along_its_own_axes_stretches_it_as_its_polygons_would() {
    let mut e = editor();
    let id = add_cube(&mut e, leaning(), None);
    select(&mut e, &[id]);
    e.dispatch(Command::ActionContext(ActionContext {
        center: CenterMode::Pivot,
        axis: AxisOrientation::Item,
    }))
    .unwrap();
    let before = e.scene.world_matrix(id).unwrap();
    let basis = item_pivots::own_axes(before);
    e.dispatch(Command::Activate(Tool::Scale)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.delta = DVec3::new(1., 3., 1.);
    e.dispatch(Command::Preview(p)).unwrap();
    e.dispatch(Command::Drop).unwrap();
    let pivot = before.w_axis.truncate();
    let stretch = DMat4::from_translation(pivot)
        * DMat4::from_mat3(
            basis * DMat3::from_diagonal(DVec3::new(1., 3., 1.)) * basis.transpose(),
        )
        * DMat4::from_translation(-pivot);
    let after = e.scene.world_matrix(id).unwrap();
    assert!(after.abs_diff_eq(stretch * before, 1e-9));
    // Stretched along its square Y, the item leans a third as far per unit.
    let t = &e.scene.item(id).unwrap().transform;
    assert!((t.shear.x - leaning().shear.x / 3.).abs() < 1e-9, "{t:?}");
    assert_eq!(t.rotation, leaning().rotation);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.item(id).unwrap().transform, leaning());
}

#[test]
fn shear_channels_key_pose_and_auto_key() {
    use operandi_core::animation::{self, ChannelKey};
    let mut e = editor();
    let id = add_cube(&mut e, scene::Transform::default(), None);
    select(&mut e, &[id]);
    // Listed with the item's keyable channels, after the nine transforms.
    let names = animation::keyable_channels(&e.scene, id);
    let at = |n: &str| names.iter().position(|c| c == n).unwrap();
    assert!(at("scl.Z") < at("shearXY") && at("shearXY") < at("shearXZ"));
    assert!(animation::keyable(&e.scene, id, "shearYZ"));
    // A key at frame 0 with no lean; at frame 24 the top leans a metre.
    line(&mut e, &format!("operandi.key.set channels:{id}:shearXY")).unwrap();
    line(&mut e, "operandi.time.set frame:24").unwrap();
    line(
        &mut e,
        &format!("transform.channel name:shearXY value:1 item:{id}"),
    )
    .unwrap();
    let key = ChannelKey::new(id, "shearXY");
    let curve = &e.scene.animation.channels[&key].curve;
    assert_eq!(
        curve.keys.len(),
        2,
        "the edit keyed itself (Auto Key Animated)"
    );
    // Posed in between, the item leans part of the way; at the ends, none
    // and all of it.
    let rate = e.scene.time.rate;
    let top = |frame: f64| {
        let posed = animation::evaluate_at(&e.scene, animation::at_frames(rate, frame));
        posed.world_matrix(id).unwrap().transform_point3(DVec3::Y).x
    };
    assert_eq!(top(0.), 0.);
    assert!((top(24.) - 1.).abs() < 1e-12);
    assert!(top(12.) > 0.2 && top(12.) < 0.8);
    // item.channel reads and sets it too.
    let read = line(
        &mut e,
        &format!("item.channel name:shearXY value:? item:{id}"),
    )
    .unwrap()
    .unwrap();
    assert!(read.contains('1'), "{read}");
    // Save and reopen: the keys and the lean come back.
    let back = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(back.animation.channels[&key].curve.keys.len(), 2);
    assert_eq!(back.item(id).unwrap().transform.shear.x, 1.);
    // Undo takes the edit and its key away together.
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.animation.channels[&key].curve.keys.len(), 1);
}

/// A name the item doesn't have (as scripts guess it, after "pos.X") says
/// so and names the real ones, instead of "can't hold keys".
#[test]
fn keying_a_shear_name_that_isnt_there_names_the_real_ones() {
    let mut e = editor();
    let id = add_cube(&mut e, scene::Transform::default(), None);
    for wrong in ["shear.X", "shear.XY", "shear"] {
        let error = line(&mut e, &format!("operandi.key.set channels:{id}:{wrong}")).unwrap_err();
        assert_eq!(
            error,
            format!("There is no channel {wrong} on that item. It has shearXY, shearXZ, shearYZ")
        );
    }
    for right in ["shearXY", "shearXZ", "shearYZ"] {
        line(&mut e, &format!("operandi.key.set channels:{id}:{right}")).unwrap();
    }
    // A name like none of them.
    let error = line(&mut e, &format!("operandi.key.set channels:{id}:wobble")).unwrap_err();
    assert_eq!(error, "There is no channel wobble on that item");
}
