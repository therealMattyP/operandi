//! Auto Rig's ACS3 Biped (phase 1 of the ACS3 port, `acs3_biped.rs`):
//! ACS3's Biped guides and proportions, its bind skeleton (module plugs
//! and sockets, twist joints as leaves of their limb joint), its joint
//! counts and its guide symmetry (right leads, alignment mirrored).
use glam::{DQuat, DVec3};
use operandi_core::character_rig::{self, CharacterRig};
use operandi_core::*;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn err(e: &mut Editor, text: &str) -> String {
    command_line::run_line(e, text)
        .expect("headless")
        .expect_err("should be refused")
}

fn pos(e: &Editor, id: u64) -> DVec3 {
    e.scene.world_matrix(id).unwrap().w_axis.truncate()
}

fn rot(e: &Editor, id: u64) -> DQuat {
    e.scene
        .world_matrix(id)
        .unwrap()
        .to_scale_rotation_translation()
        .1
}

fn near(a: DVec3, b: DVec3) {
    assert!(a.distance(b) < 1e-6, "{a} vs {b}");
}

fn rig(e: &Editor) -> CharacterRig {
    e.scene.character_rigs().last().expect("a rig").clone()
}

fn guide(e: &Editor, role: &str) -> u64 {
    rig(e)
        .guide(role)
        .unwrap_or_else(|| panic!("no guide {role}"))
}

fn joint(e: &Editor, role: &str) -> u64 {
    rig(e)
        .joint(role)
        .unwrap_or_else(|| panic!("no joint {role}"))
}

fn parent(e: &Editor, id: u64) -> Option<u64> {
    e.scene.item(id).unwrap().parent
}

fn name(e: &Editor, id: u64) -> String {
    e.scene.item(id).unwrap().name.clone()
}

/// A 2 m ACS3 Biped (the preset's own size).
fn biped() -> Editor {
    let mut e = Editor::default();
    ok(&mut e, "operandi.acs.rigAdd height:2");
    e
}

/// Centre 14, and 35 a side: shoulder, 4 arm, 20 finger, 9 leg, eyeball.
const GUIDES: usize = 84;
/// Centre 16 (root, spine root, 3 vertebrae, chest and tip, neck and tip,
/// head and tip, jaw and tip, eyes, 2 eyeballs), 38 a side.
const JOINTS: usize = 92;

#[test]
fn new_biped_is_acs3s_guides_at_its_proportions() {
    let mut e = biped();
    let r = rig(&e);
    assert_eq!(r.preset, "acs3Biped");
    assert_eq!(r.guides.len(), GUIDES);
    assert_eq!(r.options, operandi_core::acs3_biped::default_options());
    // ACS3's Biped preset at its 2 m reference size.
    near(
        pos(&e, guide(&e, "leg.L.thigh")),
        DVec3::new(0.1519, 1.057874, -0.077036),
    );
    near(
        pos(&e, guide(&e, "arm.L.hand")),
        DVec3::new(0.728736, 1.318278, -0.05182),
    );
    near(pos(&e, guide(&e, "eyes.C.base")), DVec3::new(0., 1.9, 0.));
    // ACS's Standard names; right guides mirror the left.
    assert_eq!(name(&e, guide(&e, "leg.L.thigh")), "Left.Leg_Thigh (Guide)");
    assert_eq!(name(&e, guide(&e, "spine.C.chest")), "Spine_Chest (Guide)");
    assert_eq!(
        name(&e, guide(&e, "leg.R.bankInner")),
        "Right.Leg_BankInnerPivot (Guide)"
    );
    for p in &r.guides {
        let twin = character_rig::twin_role(&p.role);
        let (a, b) = (pos(&e, p.item), pos(&e, guide(&e, &twin)));
        near(a, DVec3::new(-b.x, b.y, b.z));
    }
    // Finger bases and eyeballs hang from the hand and the eyes.
    assert_eq!(
        parent(&e, guide(&e, "index.L.seg1")),
        Some(guide(&e, "arm.L.hand"))
    );
    assert_eq!(
        parent(&e, guide(&e, "eyeball.R.main")),
        Some(guide(&e, "eyes.C.base"))
    );
    // One undo step.
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.character_rigs().is_empty());
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(rig(&e).guides.len(), GUIDES);
}

#[test]
fn build_joins_modules_as_acs_plugs_and_sockets_do() {
    let mut e = biped();
    ok(&mut e, "operandi.acs.build");
    let r = rig(&e);
    assert_eq!(r.joints.len(), JOINTS);
    let j = |role: &str| joint(&e, role);
    // Each module's first joint goes under the joint its plug's socket
    // belongs to.
    for (child, parent_role) in [
        ("spine.C.root", "root.C.main"),
        ("leg.L.thigh", "spine.C.root"),
        ("neck.C.seg1", "spine.C.chest"),
        ("shoulder.R.base", "spine.C.chest"),
        ("arm.R.arm", "shoulder.R.base"),
        ("head.C.base", "neck.C.seg1"),
        ("jaw.C.main", "head.C.base"),
        ("eyeball.L.main", "head.C.base"),
        ("thumb.L.seg1", "arm.L.hand"),
        ("pinky.R.seg1", "arm.R.hand"),
    ] {
        assert_eq!(parent(&e, j(child)), Some(j(parent_role)), "{child}");
    }
    assert_eq!(parent(&e, j("root.C.main")), r.skeleton_group);
    // Joints sit on their guides; tips that follow another guide sit on it.
    near(pos(&e, j("leg.L.shin")), pos(&e, guide(&e, "leg.L.shin")));
    near(pos(&e, j("neck.C.tip")), pos(&e, guide(&e, "head.C.base")));
    near(
        pos(&e, j("shoulder.L.tip")),
        pos(&e, guide(&e, "arm.L.arm")),
    );
    assert_eq!(name(&e, j("leg.L.thigh")), "Left.Leg_Thigh");
    assert_eq!(
        name(&e, j("arm.R.forearmTwist2")),
        "Right.Arm_ForearmTwist2"
    );
    // Twist joints are leaves of their limb joint, `i / n` along the bone
    // and turned like it; the bone (first child) is the next limb joint.
    let (thigh, shin) = (j("leg.L.thigh"), j("leg.L.shin"));
    let kids: Vec<u64> = e
        .scene
        .items
        .iter()
        .filter(|i| i.parent == Some(thigh))
        .map(|i| i.id)
        .collect();
    assert_eq!(kids[0], shin);
    assert_eq!(kids.len(), 3);
    for i in 1..=2 {
        let t = j(&format!("leg.L.thighTwist{i}"));
        assert_eq!(parent(&e, t), Some(thigh));
        near(
            pos(&e, t),
            pos(&e, thigh).lerp(pos(&e, shin), f64::from(i) / 3.),
        );
        assert!(rot(&e, t).angle_between(rot(&e, thigh)) < 1e-9);
    }
    // The thigh aims down the leg.
    let down = (pos(&e, shin) - pos(&e, thigh)).normalize();
    let z = rot(&e, thigh) * DVec3::Z;
    assert!(z.dot(down) > 0.999_999, "{z} vs {down}");
    // One undo step.
    e.dispatch(Command::Undo).unwrap();
    assert!(rig(&e).joints.is_empty());
}

#[test]
fn right_guides_lead_and_mirror_with_their_alignment() {
    let mut e = biped();
    let (hand_l, hand_r) = (guide(&e, "arm.L.hand"), guide(&e, "arm.R.hand"));
    // Moving the right hand moves the left, mirrored.
    ok(
        &mut e,
        &format!("operandi.acs.guideMove guide:{hand_r} position:-0.8,1.4,0.02"),
    );
    near(pos(&e, hand_l), DVec3::new(0.8, 1.4, 0.02));
    // Turning it turns the left the mirrored way (ACS flips the whole
    // matrix): Y turns flip sign, X turns don't.
    ok(
        &mut e,
        &format!("transform.channel name:rot.Y value:30 item:{hand_r}"),
    );
    let fwd_r = rot(&e, hand_r) * DVec3::Z;
    let fwd_l = rot(&e, hand_l) * DVec3::Z;
    near(fwd_l, DVec3::new(-fwd_r.x, fwd_r.y, fwd_r.z));
    assert!(fwd_r.x.abs() > 0.4);
    // The left still leads when it's the one moved.
    ok(
        &mut e,
        "operandi.acs.guideMove guide:leg.L.foot position:0.2,0.12,-0.1",
    );
    near(
        pos(&e, guide(&e, "leg.R.foot")),
        DVec3::new(-0.2, 0.12, -0.1),
    );
}

#[test]
fn vertebrae_count_adds_and_drops_serial_guides() {
    let mut e = biped();
    ok(&mut e, "operandi.acs.build");
    ok(&mut e, "operandi.acs.options spine:5");
    let r = rig(&e);
    assert_eq!(r.guides.len(), GUIDES + 2);
    // Spread evenly from Vertebra 1 to the Chest, and joints on them.
    let (v1, chest) = (
        pos(&e, guide(&e, "spine.C.vertebra1")),
        pos(&e, guide(&e, "spine.C.chest")),
    );
    for i in 2..=5 {
        let g = guide(&e, &format!("spine.C.vertebra{i}"));
        near(pos(&e, g), v1.lerp(chest, f64::from(i - 1) / 5.));
        near(
            pos(&e, joint(&e, &format!("spine.C.vertebra{i}"))),
            pos(&e, g),
        );
    }
    assert_eq!(
        name(&e, guide(&e, "spine.C.vertebra4")),
        "Spine_Vertebra4 (Guide)"
    );
    assert_eq!(
        parent(&e, joint(&e, "spine.C.chest")),
        Some(joint(&e, "spine.C.vertebra5"))
    );
    assert_eq!(r.joints.len(), JOINTS + 2);
    ok(&mut e, "operandi.acs.options spine:2");
    assert!(rig(&e).guide("spine.C.vertebra3").is_none());
    assert!(rig(&e).joint("spine.C.vertebra3").is_none());
    assert_eq!(rig(&e).joints.len(), JOINTS - 1);
    // ACS's ranges: at least 3 Vertebrae (2 here), 16 joints a section.
    assert!(err(&mut e, "operandi.acs.options spine:1").contains("spine is 2 to 15"));
    ok(&mut e, "operandi.acs.options thighTwist:15");
    assert!(rig(&e).joint("leg.R.thighTwist15").is_some());
    assert!(err(&mut e, "operandi.acs.options thighTwist:16").contains("0 to 15"));
    // Undo brings the guides back as they were.
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(rig(&e).guides.len(), GUIDES + 2);
    assert!(rig(&e).guide("spine.C.vertebra5").is_some());
}

#[test]
fn reset_brings_back_deleted_guides_and_build_names_missing_ones() {
    let mut e = biped();
    let tip = guide(&e, "middle.L.tip");
    e.scene.select_item(Some(tip));
    ok(&mut e, &format!("item.delete item:{tip}"));
    let msg = err(&mut e, "operandi.acs.build");
    assert!(msg.contains("Left.Middle_Tip (Guide) is missing"), "{msg}");
    ok(&mut e, "operandi.acs.guideReset");
    assert_eq!(rig(&e).guides.len(), GUIDES);
    near(
        pos(&e, guide(&e, "middle.L.tip")),
        pos(&e, guide(&e, "middle.R.tip")) * DVec3::new(-1., 1., 1.),
    );
    ok(&mut e, "operandi.acs.build");
}

#[test]
fn fit_bind_save_and_reopen() {
    let mut e = biped();
    e.scene.new_mesh().unwrap();
    let mesh = e.scene.items.last().unwrap().id;
    e.scene.item_mut(mesh).unwrap().mesh = primitive::segmented_cube(
        DVec3::new(0., 0.9, 0.),
        DVec3::new(1.2, 1.8, 0.3),
        [6, 18, 2],
    )
    .unwrap()
    .into();
    ok(&mut e, &format!("operandi.acs.guideFit mesh:{mesh}"));
    let r = rig(&e);
    assert!((r.reference_size - 1.8).abs() < 1e-9);
    // Fitted guides stay mirrored, and inside the box front to back.
    for p in &r.guides {
        let (a, b) = (
            pos(&e, p.item),
            pos(&e, guide(&e, &character_rig::twin_role(&p.role))),
        );
        near(a, DVec3::new(-b.x, b.y, b.z));
    }
    assert!(pos(&e, guide(&e, "spine.C.chest")).z.abs() < 1e-9);
    ok(&mut e, "operandi.acs.build");
    ok(
        &mut e,
        &format!("operandi.acs.bind items:{mesh} type:distance"),
    );
    assert_eq!(character_rig::bound_meshes(&e.scene, &rig(&e)), vec![mesh]);
    let back = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(back.character_rigs(), e.scene.character_rigs());
}

/// Regression (muscle QA, 2026-11-29): on a character whose legs meet a
/// pelvis box, Fit put the thigh guides at the centre (a ray across at
/// hip height hits the pelvis), making the thigh bones diagonal.
#[test]
fn fit_keeps_the_thighs_apart_under_a_pelvis() {
    let mut e = biped();
    // A pelvis and chest box from hip height up, two legs below it, as one
    // mesh.
    let mut mesh = Mesh::default();
    let mut faces = Vec::new();
    for (centre, size) in [
        (DVec3::new(0., 1.4, 0.), DVec3::new(0.34, 0.9, 0.2)),
        (DVec3::new(-0.14, 0.5, 0.), DVec3::new(0.13, 1.0, 0.13)),
        (DVec3::new(0.14, 0.5, 0.), DVec3::new(0.13, 1.0, 0.13)),
    ] {
        let part = primitive::segmented_cube(centre, size, [2, 4, 2]).unwrap();
        let base = mesh.vertices.len() as u32;
        mesh.vertices.extend(part.vertices.iter().copied());
        for f in part.faces.iter() {
            let mut f = f.clone();
            f.vertices.iter_mut().for_each(|v| *v += base);
            f.uv = None;
            faces.push(f);
        }
    }
    mesh.faces = faces.into();
    e.scene.new_mesh().unwrap();
    let mesh_id = e.scene.items.last().unwrap().id;
    e.scene.item_mut(mesh_id).unwrap().mesh = mesh.into();
    let mesh = mesh_id;
    ok(&mut e, &format!("operandi.acs.guideFit mesh:{mesh}"));
    for side in ["L", "R"] {
        let thigh = pos(&e, guide(&e, &format!("leg.{side}.thigh")));
        let shin = pos(&e, guide(&e, &format!("leg.{side}.shin")));
        assert!(thigh.x.abs() > 0.1, "{side} thigh at {thigh}");
        assert!((shin.x.abs() - 0.14).abs() < 5e-3, "{side} shin at {shin}");
    }
}

#[test]
fn older_scenes_keep_their_simple_biped() {
    // A rig saved before the port (preset "biped") keeps its own guides
    // and skeleton.
    let mut e = Editor::default();
    ok(&mut e, "operandi.acs.rigAdd preset:simpleBiped");
    e.scene.animation.rig.characters[0].preset = "biped".into();
    let back = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    e.scene = back;
    ok(&mut e, "operandi.acs.guideReset");
    ok(&mut e, "operandi.acs.build");
    let r = rig(&e);
    assert_eq!((r.guides.len(), r.joints.len()), (25, 28));
    assert!(err(&mut e, "operandi.acs.options spine:9").contains("spine is 1 to 8"));
    assert!(
        err(&mut e, "operandi.acs.rigAdd preset:unknown").contains("or simpleBiped, not unknown")
    );
}
