//! Per-instance time for deformation (RP2-Q09 follow-up, provisional).
//! Acceptance criteria:
//!
//! 1. Copies at another time show the prototype's Mesh Stack result at
//!    that time; copies at the scene's time show the prototype's mesh.
//! 2. Without per-instance time every copy shares the prototype's mesh,
//!    as before.
//! 3. Copies at the same time share one mesh.
//! 4. The same in renders (Final) and in the view (Display).
use glam::DVec3;
use operandi_core::anim_curve::Curve;
use operandi_core::animation::{self, AnimChannel, ChannelKey};
use operandi_core::duplication::instance_time::InstanceTime;
use operandi_core::evaluate::Purpose;
use operandi_core::item_list::AddItemKind;
use operandi_core::meshop_types::FieldKind;
use operandi_core::replicator::{self, Replicator};
use operandi_core::*;

/// Three points; a mesh made by a cube op whose first distance value is
/// keyed 0.5 at frame 0 and 2.5 at frame 48; an Instancer copying it.
/// The scene sits at frame 24.
fn scene() -> (Editor, u64, u64) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let cloud = e.scene.active().unwrap().id;
    e.scene.item_mut(cloud).unwrap().mesh = Mesh {
        vertices: (0..3).map(|k| DVec3::new(k as f64 * 5., 0., 0.)).collect(),
        ..Default::default()
    }
    .into();
    e.dispatch(Command::NewMesh).unwrap();
    let proto = e.scene.active().unwrap().id;
    e.dispatch(Command::MeshOpCreate("prim.cube.item".into()))
        .unwrap();
    let stack = e.scene.item(proto).unwrap().mesh_stack.as_ref().unwrap();
    let op = &stack.ops[0];
    let field = op
        .kind
        .def()
        .unwrap()
        .fields()
        .iter()
        .find(|f| f.kind == FieldKind::Distance)
        .expect("a distance value")
        .key
        .to_string();
    let rate = e.scene.time.rate;
    let mut curve = Curve::default();
    curve.set(animation::at_frames(rate, 0.), 0.5);
    curve.set(animation::at_frames(rate, 48.), 2.5);
    let key = ChannelKey::new(proto, &format!("op{}.{field}", op.id));
    e.scene
        .animation
        .channels
        .insert(key, AnimChannel { curve, rest: 0.5 });
    e.scene.time.start = animation::at_frames(rate, 0.);
    e.scene.time.end = animation::at_frames(rate, 48.);
    e.scene.time.current = animation::at_frames(rate, 24.);
    animation::repose(&mut e.scene);
    e.dispatch(Command::AddItem(AddItemKind::Replicator))
        .unwrap();
    let rep = e.scene.selection.item.unwrap();
    e.dispatch(Command::SetReplicator {
        item: rep,
        settings: Box::new(Replicator {
            point_source: cloud,
            prototype: proto,
            ..Default::default()
        }),
    })
    .unwrap();
    (e, proto, rep)
}

fn set_time(e: &mut Editor, rep: u64, time: InstanceTime) {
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
    .unwrap();
}

/// Each copy's mesh in the evaluated scene, by instance id.
fn copy_meshes(e: &Editor, rep: u64, purpose: Purpose) -> Vec<Mesh> {
    let shown = e.evaluated(purpose);
    let mut out: Vec<(u64, Mesh)> = shown
        .items
        .iter()
        .filter(|i| replicator::copy_replicator(i.id) == Some(rep))
        .filter_map(|i| {
            let id = replicator::copy_instance(&shown, i.id, purpose != Purpose::Final)?;
            let mesh = match i.instance_of {
                Some(source) => shown.item(source)?.mesh.clone(),
                None => i.mesh.clone(),
            };
            Some((id, (*mesh).clone()))
        })
        .collect();
    out.sort_by_key(|c| c.0);
    out.into_iter().map(|c| c.1).collect()
}

/// A number that changes with the cube op's size or place: the sum of its
/// bounding box corners' coordinates plus its extent.
fn width(m: &Mesh) -> f64 {
    let lo = m.vertices.iter().fold(DVec3::MAX, |a, v| a.min(*v));
    let hi = m.vertices.iter().fold(DVec3::MIN, |a, v| a.max(*v));
    (hi - lo).element_sum() * 10. + (hi + lo).element_sum()
}

#[test]
fn copies_without_time_offset_share_the_prototypes_mesh() {
    let (e, proto, rep) = scene();
    let shown = e.evaluated(Purpose::Final);
    let at_now = width(&shown.item(proto).unwrap().mesh);
    // The keyed value reaches the prototype: frame 24 isn't frame 0.
    let mut at_start = e.scene.clone();
    at_start.time.current = at_start.time.start;
    animation::repose(&mut at_start);
    let first = e
        .mesh_stack
        .current(&at_start, at_start.item(proto).unwrap())
        .unwrap();
    assert!(
        (width(&first.mesh) - at_now).abs() > 1e-6,
        "the key moves nothing"
    );
    for m in copy_meshes(&e, rep, Purpose::Final) {
        assert!((width(&m) - at_now).abs() < 1e-9);
    }
}

#[test]
fn a_time_offset_deforms_each_copy_at_its_own_time() {
    for purpose in [Purpose::Final, Purpose::Display { base_edit: None }] {
        let (mut e, proto, rep) = scene();
        let now = width(&e.evaluated(Purpose::Final).item(proto).unwrap().mesh);
        set_time(
            &mut e,
            rep,
            InstanceTime {
                offset: 0.5,
                ..Default::default()
            },
        );
        let meshes = copy_meshes(&e, rep, purpose);
        assert_eq!(meshes.len(), 3);
        // Half a second behind frame 24 (at 24 fps: frame 12): the value
        // grew less far, so every copy is a different size than the
        // prototype now, and all three alike (one shared time).
        let behind = width(&meshes[0]);
        assert!(
            (behind - now).abs() > 1e-6,
            "{behind} vs {now} ({purpose:?})"
        );
        for m in &meshes {
            assert!((width(m) - behind).abs() < 1e-9);
        }
    }
}

#[test]
fn copies_at_different_times_differ() {
    let (mut e, _, rep) = scene();
    set_time(
        &mut e,
        rep,
        InstanceTime {
            random_offset: 1.0,
            ..Default::default()
        },
    );
    let widths: Vec<f64> = copy_meshes(&e, rep, Purpose::Final)
        .iter()
        .map(width)
        .collect();
    assert!(
        widths.windows(2).any(|w| (w[0] - w[1]).abs() > 1e-6),
        "{widths:?}"
    );
}
