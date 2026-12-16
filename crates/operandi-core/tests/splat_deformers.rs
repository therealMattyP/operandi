//! Deformers on Gaussian Splats (splat_stack.rs, GS-Q2): the item's own
//! Mesh Stack takes deformer steps only; they move each splat's centre and
//! turn and stretch its axes by the local deformation; a proxy mesh drives
//! the splats for Skin and Wrap; Bake writes the deformed splats; undo,
//! redo and save/reopen keep the steps and the proxy.
use crate::gaussian_splats::{ply, rec};
use crate::mesh_stack_tools::{add, add_effector, add_falloff};
use glam::{DMat3, DVec3, Mat3, Quat, Vec3};
use operandi_core::item_list::AddItemKind;
use operandi_core::mesh_stack::OpStatus;
use operandi_core::splat_cloud::{self, LoadOptions, Splat};
use operandi_core::splat_stack::{self, Deformation, SplatDrive};
use operandi_core::*;
use serde_json::json;
use std::sync::atomic::AtomicBool;

const TWIST: &str = "deform.twist.item";
const TRANSFORM: &str = "deform.transform.item";

fn splat(p: Vec3, u: Vec3, v: Vec3) -> Splat {
    Splat {
        position: p,
        axis_u: u,
        axis_v: v,
        rgb: Vec3::splat(0.5),
        alpha: 1.0,
        max_scale: u.length(),
        sh1: [0.0; 9],
        radius: u.length(),
        index: 0,
    }
}

/// A Gaussian Splats item (no file) in a fresh editor.
fn splats_item() -> (Editor, u64) {
    let mut e = Editor::default();
    e.dispatch(Command::AddItem(AddItemKind::Splats)).unwrap();
    let id = e.scene.selection.item.unwrap();
    (e, id)
}

fn drive(e: &Editor, id: u64) -> SplatDrive {
    let shown = e.evaluated(evaluate::Purpose::Final).into_owned();
    splat_item::drive(&e.scene, &shown, &e.mesh_stack, id, true)
        .unwrap()
        .unwrap()
}

fn run(d: &SplatDrive, splats: &[Splat]) -> (Deformation, Vec<OpStatus>) {
    d.run(splats, None, &AtomicBool::new(false)).unwrap()
}

#[test]
fn a_splat_stack_takes_deformers_only() {
    assert!(splat_stack::takes_op(TWIST));
    assert!(splat_stack::takes_op("deform.bend.item"));
    // Falloffs go in each deformer's Falloffs slot, not a step (MSF-B1).
    assert!(!splat_stack::takes_op("falloff.meshop.item"));
    assert!(!splat_stack::takes_op("poly.bevel.item"));
    let (mut e, id) = splats_item();
    let refused = e.dispatch(Command::MeshOpCreate("poly.bevel.item".into()));
    assert_eq!(refused.unwrap_err(), splat_stack::NOT_A_DEFORMER);
    assert!(e.scene.item(id).unwrap().mesh_stack.is_none());
    add(&mut e, id, TWIST, json!({}));
    assert_eq!(
        e.scene
            .item(id)
            .unwrap()
            .mesh_stack
            .as_ref()
            .unwrap()
            .ops
            .len(),
        1
    );
    // One undo step, and redo brings it back.
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.item(id).unwrap().mesh_stack.is_none());
    e.dispatch(Command::Redo).unwrap();
    assert!(e.scene.item(id).unwrap().mesh_stack.is_some());
}

#[test]
fn no_steps_or_only_disabled_ones_move_nothing() {
    let (mut e, id) = splats_item();
    assert!(drive(&e, id).is_empty());
    let op = add(&mut e, id, TWIST, json!({}));
    e.dispatch(Command::MeshOpEnable { op, on: false }).unwrap();
    let d = drive(&e, id);
    assert!(d.is_empty());
    let s = [splat(Vec3::Y, Vec3::X * 0.1, Vec3::Z * 0.05)];
    let (def, statuses) = run(&d, &s);
    assert_eq!(statuses, vec![OpStatus::Off]);
    assert_eq!(def.apply(&s), s.to_vec());
}

#[test]
fn twist_moves_centres_and_turns_axes_with_the_surface() {
    let (mut e, id) = splats_item();
    // 90° about Y per metre, from the origin.
    add(
        &mut e,
        id,
        TWIST,
        json!({ "twistPerUnit": std::f64::consts::FRAC_PI_2 }),
    );
    let s = [
        splat(Vec3::new(0.5, 1.0, 0.0), Vec3::X * 0.02, Vec3::Z * 0.01),
        splat(Vec3::new(0.5, 0.0, 0.0), Vec3::X * 0.02, Vec3::Z * 0.01),
    ];
    let (def, statuses) = run(&drive(&e, id), &s);
    assert_eq!(statuses, vec![OpStatus::Ok]);
    let out = def.apply(&s);
    // At y = 1 the full 90°: X goes to -Z.
    let turn = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
    assert!(out[0].position.distance(turn * s[0].position) < 1e-5);
    assert!(
        out[0].axis_u.distance(turn * s[0].axis_u) < 2e-3,
        "{}",
        out[0].axis_u
    );
    assert!(
        out[0].axis_v.distance(turn * s[0].axis_v) < 2e-3,
        "{}",
        out[0].axis_v
    );
    // At the Center nothing turns.
    assert!(out[1].position.distance(s[1].position) < 1e-6);
    assert!(out[1].axis_u.distance(s[1].axis_u) < 1e-3);
}

#[test]
fn a_stretch_makes_splats_longer_not_only_turned() {
    let (mut e, id) = splats_item();
    add_effector(&mut e, id, TRANSFORM, json!({ "sclX": 3.0 }));
    let s = [splat(
        Vec3::new(1.0, 0.0, 0.0),
        Vec3::X * 0.02,
        Vec3::Y * 0.01,
    )];
    let (def, _) = run(&drive(&e, id), &s);
    let out = def.apply(&s);
    assert!(
        (out[0].axis_u.length() - 0.06).abs() < 1e-5,
        "{}",
        out[0].axis_u
    );
    assert!((out[0].axis_v.length() - 0.01).abs() < 1e-5);
    assert!((out[0].position.x - 3.0).abs() < 1e-5);
    assert!((out[0].radius - 0.06).abs() < 1e-5);
}

#[test]
fn sh_band_one_turns_with_the_splat() {
    let sh = [0.1, 0.2, 0.3, -0.4, 0.5, 0.05, 0.25, -0.15, 0.35];
    let r = Mat3::from_quat(Quat::from_euler(glam::EulerRot::XYZ, 0.3, -0.7, 1.1));
    let turned = splat_stack::turned_sh1(&sh, r);
    let value = |c: &[f32; 9], d: Vec3, ch: usize| -d.y * c[ch] + d.z * c[3 + ch] - d.x * c[6 + ch];
    for d in [
        Vec3::X,
        Vec3::Y,
        Vec3::Z,
        Vec3::new(0.3, -0.5, 0.8).normalize(),
    ] {
        for ch in 0..3 {
            let a = value(&sh, d, ch);
            let b = value(&turned, r * d, ch);
            assert!((a - b).abs() < 1e-5, "{a} vs {b}");
        }
    }
}

#[test]
fn symmetric_eigen_finds_axes_and_lengths() {
    let r = DMat3::from_quat(glam::DQuat::from_euler(glam::EulerRot::XYZ, 0.4, 1.0, -0.2));
    let d = DMat3::from_diagonal(DVec3::new(9.0, 4.0, 0.25));
    let (v, l) = splat_stack::symmetric_eigen(r * d * r.transpose());
    let back = v * DMat3::from_diagonal(l) * v.transpose();
    let a = r * d * r.transpose();
    for (x, y) in back.to_cols_array().iter().zip(a.to_cols_array()) {
        assert!((x - y).abs() < 1e-9);
    }
    let mut l = l.to_array();
    l.sort_by(f64::total_cmp);
    assert!((l[0] - 0.25).abs() < 1e-9 && (l[2] - 9.0).abs() < 1e-9);
}

/// A capture of five splats along X, with SH band 1.
fn capture(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "operandi-splat-deformers-{tag}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let records: Vec<_> = (0..5)
        .map(|i| rec(Vec3::new(0.2 * i as f32, 0.0, 0.0)))
        .collect();
    let path = dir.join("capture.ply");
    std::fs::write(&path, ply(&records, true)).unwrap();
    path
}

fn with_file(e: &mut Editor, id: u64, path: &std::path::Path) {
    let mut s = e.scene.item(id).unwrap().splats.as_deref().unwrap().clone();
    s.file = path.to_string_lossy().into_owned();
    e.dispatch(Command::EditSplats {
        item: id,
        splats: Box::new(s),
    })
    .unwrap();
}

#[test]
fn bake_writes_the_deformed_splats() {
    let path = capture("bake");
    let (mut e, id) = splats_item();
    with_file(&mut e, id, &path);
    add_effector(&mut e, id, TRANSFORM, json!({ "posY": 2.0, "sclX": 2.0 }));
    let item = e.scene.item(id).unwrap().splats.as_deref().unwrap().clone();
    let (bytes, kept) = splat_item::bake(&item, &drive(&e, id)).unwrap();
    assert_eq!(kept, 5);
    let options = LoadOptions {
        max_points: 0,
        ..item.source_key().options()
    };
    let read = splat_cloud::load(&std::fs::read(&path).unwrap(), options).unwrap();
    let baked = splat_cloud::load(&bytes, options).unwrap();
    for (a, b) in read.splats.iter().zip(&baked.splats) {
        let want = Vec3::new(a.position.x * 2.0, a.position.y + 2.0, a.position.z);
        assert!(b.position.distance(want) < 1e-4, "{} vs {want}", b.position);
        // sigma 0.03 along X doubles; the others stay.
        assert!((b.axis_u.length() - 0.06).abs() < 1e-4, "{}", b.axis_u);
        assert!((b.axis_v.length() - 0.02).abs() < 1e-4, "{}", b.axis_v);
        assert_eq!(a.rgb, b.rgb);
        assert_eq!(a.alpha, b.alpha);
    }
    // Nothing to move: byte copies, as before.
    let plain = SplatDrive::default();
    let (copy, _) = splat_item::bake(&item, &plain).unwrap();
    let source = std::fs::read(&path).unwrap();
    assert_eq!(copy[copy.len() - 100..], source[source.len() - 100..]);
}

#[test]
fn a_proxy_drives_the_splats_and_survives_undo_and_save() {
    let path = capture("proxy");
    let (mut e, id) = splats_item();
    with_file(&mut e, id, &path);
    let item = e.scene.item(id).unwrap().splats.as_deref().unwrap().clone();
    let cloud = splat_item::read(&item).unwrap();
    let points = splat_stack::proxy_points(&cloud.splats, 3);
    assert_eq!(points.len(), 3);
    let before = e.scene.items.len();
    e.dispatch(Command::MakeSplatProxy { item: id, points })
        .unwrap();
    let proxy = e.scene.item(id).unwrap().splats.as_deref().unwrap().proxy;
    let p = e.scene.item(proxy).unwrap();
    assert!(p.is_mesh() && p.parent == Some(id) && p.mesh.faces.is_empty());
    assert_eq!(e.scene.items.len(), before + 1);
    // As made, the proxy moves nothing.
    let d = drive(&e, id);
    let (def, _) = run(&d, &cloud.splats);
    for (a, b) in def.apply(&cloud.splats).iter().zip(&cloud.splats) {
        assert!(a.position.distance(b.position) < 1e-5);
    }
    // A step on the proxy (a skin or Wrap in real use) moves them along.
    add_effector(&mut e, proxy, TRANSFORM, json!({ "posZ": 1.0 }));
    let (def, _) = run(&drive(&e, id), &cloud.splats);
    for (a, b) in def.apply(&cloud.splats).iter().zip(&cloud.splats) {
        assert!(
            a.position.distance(b.position + Vec3::Z) < 1e-4,
            "{}",
            a.position
        );
    }
    // Save and reopen keep the link and the proxy's stack.
    let back = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(
        back.item(id).unwrap().splats.as_deref().unwrap().proxy,
        proxy
    );
    assert!(back.item(proxy).unwrap().mesh_stack.is_some());
    // Undo the step (made and set: two steps) and the proxy: the link
    // goes with it.
    for _ in 0..3 {
        e.dispatch(Command::Undo).unwrap();
    }
    assert_eq!(e.scene.items.len(), before);
    assert_eq!(
        e.scene.item(id).unwrap().splats.as_deref().unwrap().proxy,
        0
    );
}

#[test]
fn a_missing_proxy_is_an_error_not_a_crash() {
    let (mut e, id) = splats_item();
    let mut s = e.scene.item(id).unwrap().splats.as_deref().unwrap().clone();
    s.proxy = 999;
    e.dispatch(Command::EditSplats {
        item: id,
        splats: Box::new(s),
    })
    .unwrap();
    let shown = e.evaluated(evaluate::Purpose::Final).into_owned();
    let err = splat_item::drive(&e.scene, &shown, &e.mesh_stack, id, true).unwrap_err();
    assert!(err.contains("proxy"), "{err}");
    let no_points = e.dispatch(Command::MakeSplatProxy {
        item: id,
        points: Vec::new(),
    });
    assert!(no_points.is_err());
}

/// MSF-08 on splats: a falloff linked into a deformer's Falloffs slot
/// weights each splat's move, as on a mesh.
#[test]
fn a_deformers_falloff_weights_the_splats_it_moves() {
    let (mut e, id) = splats_item();
    let op = add_effector(&mut e, id, TRANSFORM, json!({ "posY": 1.0 }));
    // Full at y = 0.5, nothing at y = -0.5.
    add_falloff(
        &mut e,
        op,
        Falloff::Linear(LinearFalloff {
            start: DVec3::new(0., 0.5, 0.),
            end: DVec3::new(0., -0.5, 0.),
            ..Default::default()
        }),
    );
    let s = [
        splat(Vec3::new(0.0, 0.5, 0.0), Vec3::X * 0.02, Vec3::Z * 0.01),
        splat(Vec3::new(0.0, -0.5, 0.0), Vec3::X * 0.02, Vec3::Z * 0.01),
    ];
    let (def, statuses) = run(&drive(&e, id), &s);
    assert_eq!(statuses, vec![OpStatus::Ok]);
    let out = def.apply(&s);
    assert!(
        (out[0].position.y - 1.5).abs() < 1e-5,
        "{}",
        out[0].position
    );
    assert!(
        (out[1].position.y + 0.5).abs() < 1e-5,
        "{}",
        out[1].position
    );
}

/// Bake Deform Sequence (GSplatKit `gsplat.bakeSequence`): one PLY per
/// frame, each posed at its time; the document and the source stay.
#[test]
fn bake_sequence_writes_one_posed_file_per_frame() {
    use operandi_core::splat_bake_sequence::{bake_sequence, frame_path};
    let path = capture("sequence");
    let (mut e, id) = splats_item();
    with_file(&mut e, id, &path);
    let op = add_effector(&mut e, id, TRANSFORM, json!({ "posY": 1.0 }));
    // Half weight at y = 0 (the capture's height) at frame 0 ...
    let f = add_falloff(
        &mut e,
        op,
        Falloff::Linear(LinearFalloff {
            start: DVec3::new(0., 0.5, 0.),
            end: DVec3::new(0., -0.5, 0.),
            ..Default::default()
        }),
    );
    // ... and the falloff moved down a whole unit by frame 10, so the
    // capture is past its full end.
    let line = |e: &mut Editor, text: &str| {
        command_line::run_line(e, text)
            .expect("a headless command line")
            .unwrap_or_else(|err| panic!("{text}: {err}"));
    };
    line(
        &mut e,
        &format!("transform.channel name:pos.Y value:0 item:{f}"),
    );
    line(&mut e, &format!("operandi.key.set channels:{f}:pos.Y"));
    line(&mut e, "operandi.time.set frame:10");
    line(
        &mut e,
        &format!("transform.channel name:pos.Y value:-1 item:{f}"),
    );
    line(&mut e, "operandi.time.set frame:0");
    let before = persistence::encode(&e.scene).unwrap();
    let base = path.with_file_name("walk.ply");
    let mut asked = Vec::new();
    let frames = bake_sequence(&e, id, 0, 10, &base, |f| {
        asked.push(f);
        true
    })
    .unwrap();
    assert_eq!(frames.len(), 11);
    assert_eq!(asked, (0..=10).collect::<Vec<_>>());
    let item = e.scene.item(id).unwrap().splats.as_deref().unwrap().clone();
    let options = LoadOptions {
        max_points: 0,
        ..item.source_key().options()
    };
    let lift = |frame: i64| {
        let bytes = std::fs::read(frame_path(&base, frame)).unwrap();
        let cloud = splat_cloud::load(&bytes, options).unwrap();
        assert_eq!(cloud.splats.len(), 5);
        cloud.splats[2].position.y
    };
    assert!((lift(0) - 0.5).abs() < 1e-3, "{}", lift(0));
    assert!((lift(10) - 1.0).abs() < 1e-3, "{}", lift(10));
    assert!(
        lift(2) > lift(0) + 1e-3 && lift(2) < lift(10) - 1e-3,
        "{}",
        lift(2)
    );
    // Nothing in the scene changed; stopping keeps what was written.
    assert_eq!(persistence::encode(&e.scene).unwrap(), before);
    let stopped = bake_sequence(&e, id, 20, 30, &base, |f| f < 22).unwrap();
    assert_eq!(stopped.len(), 2);
    assert!(bake_sequence(&e, id, 5, 4, &base, |_| true).is_err());
}
