//! Per-instance time on an Instancer (RP2-Q09, provisional). Acceptance
//! criteria:
//!
//! 1. By default every copy shows the prototype's animation at the scene's
//!    time.
//! 2. Time Offset makes every copy run that far behind; Speed scales the
//!    time since the range's start.
//! 3. Random Time Offset spreads copies over different poses, the same on
//!    every evaluation.
//! 4. Loop and Ping-Pong wrap copies' times into the scene's range.
//! 5. Saves (version 99 only when used), reopens, undoes and redoes; bad
//!    values are refused.
use glam::DVec3;
use operandi_core::anim_curve::Curve;
use operandi_core::animation::{self, AnimChannel, ChannelKey};
use operandi_core::camera_light::LightKind;
use operandi_core::duplication::instance_time::{InstanceTime, TimeLoop};
use operandi_core::evaluate::Purpose;
use operandi_core::item_list::AddItemKind;
use operandi_core::replicator::{self, Replicator};
use operandi_core::*;

fn add(e: &mut Editor, kind: AddItemKind) -> u64 {
    e.dispatch(Command::AddItem(kind)).unwrap();
    e.scene.selection.item.unwrap()
}

/// `n` points along X, a point light whose intensity is keyed 0, 5, 10,
/// 15, 20 at frames 0, 12, 24, 36, 48, and an Instancer copying the light
/// (Any Item Type). The range is frames 0..48.
fn scene(n: usize) -> (Editor, u64, u64) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let cloud = e.scene.active().unwrap().id;
    e.scene.item_mut(cloud).unwrap().mesh = Mesh {
        vertices: (0..n).map(|k| DVec3::new(k as f64, 0., 0.)).collect(),
        ..Default::default()
    }
    .into();
    let light = add(&mut e, AddItemKind::Light(LightKind::Point));
    let rate = e.scene.time.rate;
    let mut curve = Curve::default();
    for (f, v) in [(0., 0.), (12., 5.), (24., 10.), (36., 15.), (48., 20.)] {
        curve.set(animation::at_frames(rate, f), v);
    }
    e.scene.animation.channels.insert(
        ChannelKey::new(light, "intensity"),
        AnimChannel { curve, rest: 0. },
    );
    e.scene.time.start = animation::at_frames(rate, 0.);
    e.scene.time.end = animation::at_frames(rate, 48.);
    animation::repose(&mut e.scene);
    let rep = add(&mut e, AddItemKind::Replicator);
    e.dispatch(Command::SetReplicator {
        item: rep,
        settings: Box::new(Replicator {
            point_source: cloud,
            prototype: light,
            any_item: true,
            ..Default::default()
        }),
    })
    .unwrap();
    e.history.undo.clear();
    (e, light, rep)
}

fn at_frame(e: &mut Editor, frame: f64) {
    e.scene.time.current = animation::at_frames(e.scene.time.rate, frame);
    animation::repose(&mut e.scene);
}

fn set_time(e: &mut Editor, rep: u64, time: InstanceTime) -> Result<()> {
    let mut s = e
        .scene
        .item(rep)
        .unwrap()
        .replicator
        .as_deref()
        .unwrap()
        .clone();
    s.time = time;
    e.dispatch(Command::SetReplicator {
        item: rep,
        settings: Box::new(s),
    })
}

/// The evaluated light copies' intensities, in point order (X).
fn intensities(e: &Editor, rep: u64) -> Vec<f64> {
    let s = e.evaluated(Purpose::Final);
    let mut out: Vec<(f64, f64)> = s
        .items
        .iter()
        .filter(|i| replicator::copy_replicator(i.id) == Some(rep))
        .map(|i| {
            (
                s.world_matrix(i.id).unwrap().w_axis.x,
                i.light.as_ref().unwrap().intensity,
            )
        })
        .collect();
    out.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    out.into_iter().map(|(_, v)| v).collect()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

#[test]
fn by_default_copies_show_the_scenes_time() {
    let (mut e, _, rep) = scene(3);
    at_frame(&mut e, 36.);
    let got = intensities(&e, rep);
    assert_eq!(got.len(), 3);
    assert!(got.iter().all(|v| near(*v, 15.)), "{got:?}");
}

#[test]
fn offset_and_speed_move_every_copys_time() {
    let (mut e, _, rep) = scene(3);
    at_frame(&mut e, 48.);
    // One second (24 frames) behind.
    set_time(
        &mut e,
        rep,
        InstanceTime {
            offset: 1.,
            ..Default::default()
        },
    )
    .unwrap();
    let got = intensities(&e, rep);
    assert!(got.iter().all(|v| near(*v, 10.)), "{got:?}");
    // Half speed: frame 48 plays frame 24.
    set_time(
        &mut e,
        rep,
        InstanceTime {
            speed: 50.,
            ..Default::default()
        },
    )
    .unwrap();
    let got = intensities(&e, rep);
    assert!(got.iter().all(|v| near(*v, 10.)), "{got:?}");
    // The prototype itself stays at the scene's time.
    let ev = e.evaluated(Purpose::Final);
    let light = ev
        .items
        .iter()
        .find(|i| i.light.is_some() && replicator::copy_replicator(i.id).is_none())
        .unwrap();
    assert!(near(light.light.as_ref().unwrap().intensity, 20.));
}

#[test]
fn random_offset_spreads_copies_repeatably() {
    let (mut e, _, rep) = scene(40);
    at_frame(&mut e, 48.);
    set_time(
        &mut e,
        rep,
        InstanceTime {
            random_offset: 2.,
            ..Default::default()
        },
    )
    .unwrap();
    let got = intensities(&e, rep);
    let mut distinct: Vec<i64> = got.iter().map(|v| (v * 1000.).round() as i64).collect();
    distinct.sort();
    distinct.dedup();
    assert!(distinct.len() > 10, "{} different poses", distinct.len());
    assert!(got.iter().all(|v| (0. ..=20.).contains(v)));
    assert_eq!(intensities(&e, rep), got);
}

#[test]
fn loop_and_ping_pong_wrap_into_the_range() {
    let (mut e, _, rep) = scene(2);
    // 150 % at frame 40 is frame 60: 12 past the end.
    at_frame(&mut e, 40.);
    let mut t = InstanceTime {
        speed: 150.,
        ..Default::default()
    };
    set_time(&mut e, rep, t.clone()).unwrap();
    assert!(intensities(&e, rep).iter().all(|v| near(*v, 20.)), "Hold");
    t.looping = TimeLoop::Loop;
    set_time(&mut e, rep, t.clone()).unwrap();
    assert!(intensities(&e, rep).iter().all(|v| near(*v, 5.)), "Loop");
    t.looping = TimeLoop::PingPong;
    set_time(&mut e, rep, t).unwrap();
    assert!(
        intensities(&e, rep).iter().all(|v| near(*v, 15.)),
        "Ping-Pong"
    );
}

#[test]
fn time_settings_save_reopen_undo_redo_and_refuse_bad_values() {
    let (mut e, _, rep) = scene(2);
    let t = InstanceTime {
        offset: 0.5,
        random_offset: 1.,
        speed: 80.,
        random_speed: 10.,
        looping: TimeLoop::PingPong,
    };
    set_time(&mut e, rep, t.clone()).unwrap();
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], 99);
    assert_eq!(persistence::decode(&bytes).unwrap(), e.scene);
    e.dispatch(Command::Undo).unwrap();
    let now = |e: &Editor| {
        e.scene
            .item(rep)
            .unwrap()
            .replicator
            .as_deref()
            .unwrap()
            .time
            .clone()
    };
    assert_eq!(now(&e), InstanceTime::default());
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(now(&e), t);
    for bad in [
        InstanceTime {
            speed: -1.,
            ..Default::default()
        },
        InstanceTime {
            random_offset: -1.,
            ..Default::default()
        },
        InstanceTime {
            offset: f64::NAN,
            ..Default::default()
        },
    ] {
        assert!(set_time(&mut e, rep, bad).is_err());
    }
    assert_eq!(now(&e), t);
}

#[test]
fn detached_and_frozen_lights_keep_their_copy_time() {
    let (mut e, light, rep) = scene(3);
    set_time(
        &mut e,
        rep,
        InstanceTime {
            offset: 0.5,
            ..Default::default()
        },
    )
    .unwrap();
    at_frame(&mut e, 36.);
    assert!(intensities(&e, rep).iter().all(|value| near(*value, 10.)));

    e.dispatch(Command::DetachInstances {
        item: rep,
        ids: vec![0],
    })
    .unwrap();
    let detached = e.scene.active().unwrap().id;
    assert!(near(
        e.scene
            .item(detached)
            .unwrap()
            .light
            .as_ref()
            .unwrap()
            .intensity,
        10.
    ));

    e.scene.select_item(Some(rep));
    e.dispatch(Command::FreezeReplicator).unwrap();
    let copied: Vec<_> = e
        .scene
        .items
        .iter()
        .filter(|item| item.id != light)
        .filter_map(|item| item.light.as_ref().map(|light| light.intensity))
        .collect();
    assert_eq!(copied.len(), 3);
    assert!(copied.into_iter().all(|value| near(value, 10.)));
}

/// #1957: with Use Source Transforms, the prototype's own keyed scale
/// follows each copy's time too, not only its children's.
#[test]
fn the_prototypes_own_transform_follows_the_copy_time() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let cloud = e.scene.active().unwrap().id;
    e.scene.item_mut(cloud).unwrap().mesh = Mesh {
        vertices: vec![DVec3::ZERO, DVec3::new(3., 0., 0.)],
        ..Default::default()
    }
    .into();
    e.dispatch(Command::NewMesh).unwrap();
    let proto = e.scene.active().unwrap().id;
    e.scene.item_mut(proto).unwrap().mesh = Mesh {
        vertices: vec![DVec3::ZERO, DVec3::X, DVec3::Y],
        ..Default::default()
    }
    .into();
    let rate = e.scene.time.rate;
    for axis in ["scl.X", "scl.Y", "scl.Z"] {
        let mut curve = Curve::default();
        curve.set(animation::at_frames(rate, 0.), 0.001);
        curve.set(animation::at_frames(rate, 30.), 1.);
        e.scene.animation.channels.insert(
            ChannelKey::new(proto, axis),
            AnimChannel { curve, rest: 1. },
        );
    }
    e.scene.time.start = animation::at_frames(rate, 0.);
    e.scene.time.end = animation::at_frames(rate, 100.);
    let rep = add(&mut e, AddItemKind::Replicator);
    e.dispatch(Command::SetReplicator {
        item: rep,
        settings: Box::new(Replicator {
            point_source: cloud,
            prototype: proto,
            use_source_transforms: true,
            ..Default::default()
        }),
    })
    .unwrap();
    at_frame(&mut e, 50.);
    let scales = |e: &Editor| -> Vec<f64> {
        replicator::copies(&e.evaluated(Purpose::Final), rep, false)
            .iter()
            .map(|c| c.world.x_axis.length())
            .collect()
    };
    let now = scales(&e);
    assert_eq!(now.len(), 2);
    assert!(
        now.iter().all(|s| near(*s, 1.)),
        "no offset: grown, {now:?}"
    );
    // Two seconds behind: frame 50 plays frame 2, so the copies are
    // still tiny.
    set_time(
        &mut e,
        rep,
        InstanceTime {
            offset: 2.,
            ..Default::default()
        },
    )
    .unwrap();
    let late = scales(&e);
    assert_eq!(late.len(), 2);
    assert!(late.iter().all(|s| *s < 0.2), "{late:?}");
    // The render's copies agree with the copies list.
    let shown = e.evaluated(Purpose::Final);
    let copy = shown
        .items
        .iter()
        .find(|i| replicator::copy_replicator(i.id) == Some(rep))
        .unwrap();
    assert!(shown.world_matrix(copy.id).unwrap().x_axis.length() < 0.2);
}

/// Instancers share the scene's poses for the frames their copies read
/// (instance_time.rs `Poses::at_times`): each copy still shows its own
/// prototype at its own time, and an animated item no copy reads keeps
/// the scene's time.
#[test]
fn instancers_sharing_poses_each_read_their_own_prototype() {
    let (mut e, light, rep) = scene(3);
    let cloud = e
        .scene
        .item(rep)
        .unwrap()
        .replicator
        .as_ref()
        .unwrap()
        .point_source;
    let other = add(&mut e, AddItemKind::Light(LightKind::Point));
    let rate = e.scene.time.rate;
    let mut curve = Curve::default();
    for (f, v) in [(0., 0.), (48., 200.)] {
        curve.set(animation::at_frames(rate, f), v);
    }
    e.scene.animation.channels.insert(
        ChannelKey::new(other, "intensity"),
        AnimChannel { curve, rest: 0. },
    );
    let rep2 = add(&mut e, AddItemKind::Replicator);
    e.dispatch(Command::SetReplicator {
        item: rep2,
        settings: Box::new(Replicator {
            point_source: cloud,
            prototype: other,
            any_item: true,
            ..Default::default()
        }),
    })
    .unwrap();
    at_frame(&mut e, 48.);
    // Half a second (12 frames) and one second (24 frames) behind.
    let behind = |offset| InstanceTime {
        offset,
        ..Default::default()
    };
    set_time(&mut e, rep, behind(0.5)).unwrap();
    set_time(&mut e, rep2, behind(1.)).unwrap();
    let first = intensities(&e, rep);
    assert!(first.iter().all(|v| near(*v, 15.)), "{first:?}");
    let second = intensities(&e, rep2);
    assert!(second.iter().all(|v| near(*v, 100.)), "{second:?}");
    // The prototypes themselves stay at the scene's time.
    let ev = e.evaluated(Purpose::Final);
    let at = |id| ev.item(id).unwrap().light.as_ref().unwrap().intensity;
    assert!(near(at(light), 20.) && near(at(other), 200.));
}

/// Keys `item`'s `channel` from 0 at frame 0 to `end` at frame 48.
fn key(e: &mut Editor, item: u64, channel: &str, end: f64) {
    let rate = e.scene.time.rate;
    let mut curve = Curve::default();
    curve.set(animation::at_frames(rate, 0.), 0.);
    curve.set(animation::at_frames(rate, 48.), end);
    e.scene.animation.channels.insert(
        ChannelKey::new(item, channel),
        AnimChannel { curve, rest: 0. },
    );
}

/// One Instancer's prototype sits under the item another Instancer copies
/// with its children: the other children still play at that Instancer's
/// time.
#[test]
fn a_parent_of_another_prototype_is_copied_with_all_its_children_in_time() {
    let (mut e, light, rep) = scene(1);
    let cloud = (e.scene.item(rep).unwrap().replicator.as_ref().unwrap()).point_source;
    let parent = add(&mut e, AddItemKind::Light(LightKind::Point));
    let sibling = add(&mut e, AddItemKind::Light(LightKind::Point));
    for child in [light, sibling] {
        e.scene.item_mut(child).unwrap().parent = Some(parent);
    }
    key(&mut e, sibling, "intensity", 200.);
    let whole = add(&mut e, AddItemKind::Replicator);
    e.scene.item_mut(whole).unwrap().parent = None;
    e.dispatch(Command::SetReplicator {
        item: whole,
        settings: Box::new(Replicator {
            point_source: cloud,
            prototype: parent,
            any_item: true,
            hierarchy: true,
            ..Default::default()
        }),
    })
    .unwrap();
    at_frame(&mut e, 48.);
    for r in [rep, whole] {
        let behind = InstanceTime {
            offset: 1.,
            ..Default::default()
        };
        set_time(&mut e, r, behind).unwrap();
    }
    let shown = e.evaluated(Purpose::Final);
    let mut seen: Vec<f64> = (shown.items.iter())
        .filter(|i| replicator::copy_replicator(i.id) == Some(whole))
        .filter(|i| i.parent.is_some())
        .filter_map(|i| Some(i.light.as_ref()?.intensity))
        .collect();
    seen.sort_by(f64::total_cmp);
    assert_eq!(seen.len(), 2, "{seen:?}");
    assert!(near(seen[0], 10.) && near(seen[1], 100.), "{seen:?}");
}

/// With Use Source Transforms, a prototype aimed at a moving target turns
/// to where the target is at the copy's own time.
#[test]
fn a_prototype_aims_at_its_target_at_the_copy_time() {
    let (mut e, light, rep) = scene(1);
    let target = add(&mut e, AddItemKind::Locator);
    e.scene.item_mut(target).unwrap().transform.translation = DVec3::new(0., 0., -1.);
    key(&mut e, target, "pos.X", 100.);
    e.scene.item_mut(light).unwrap().common.target = Some(item_target::ItemTarget {
        item: target,
        enable: true,
        ..Default::default()
    });
    let mut settings = (e.scene.item(rep).unwrap().replicator.as_deref().unwrap()).clone();
    settings.use_source_transforms = true;
    e.dispatch(Command::SetReplicator {
        item: rep,
        settings: Box::new(settings),
    })
    .unwrap();
    at_frame(&mut e, 0.);
    let turn = |e: &Editor| replicator::copies(&e.evaluated(Purpose::Final), rep, false)[0].world;
    let straight = turn(&e);
    at_frame(&mut e, 48.);
    let turned = turn(&e);
    assert!(!turned.abs_diff_eq(straight, 0.1), "the target moved");
    let behind = InstanceTime {
        offset: 2.,
        ..Default::default()
    };
    set_time(&mut e, rep, behind).unwrap();
    assert!(turn(&e).abs_diff_eq(straight, 1e-6), "{:?}", turn(&e));
}
