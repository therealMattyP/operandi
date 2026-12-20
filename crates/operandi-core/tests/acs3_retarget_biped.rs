//! Auto Rig's Retarget Biped (lane 2a of ACS3 parity, spec RB-xx;
//! `acs3_preset_retarget_biped.rs`, `acs3_retarget_root.rs`): its
//! presets, guides, module list, bind skeleton and Root controllers.
use glam::{DMat4, DVec3};
use operandi_core::character_rig::CharacterRig;
use operandi_core::character_rig::acs3_modules::{BIPED_RETARGET, FK_CHAIN, JOINT, RETARGET_ROOT};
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

fn rig(e: &Editor) -> CharacterRig {
    e.scene.character_rigs().last().expect("a rig").clone()
}

fn posed(e: &Editor, id: u64) -> DMat4 {
    rig_commands::evaluated_world(&e.scene, id)
}

fn at(e: &Editor, id: u64) -> DVec3 {
    e.scene.world_matrix(id).unwrap().w_axis.truncate()
}

fn near(a: DVec3, b: DVec3) {
    assert!(a.distance(b) < 1e-6, "{a} vs {b}");
}

/// A built rig of `preset`, 1.72 tall (the presets' reference size).
fn built(preset: &str) -> Editor {
    let mut e = Editor::default();
    ok(
        &mut e,
        &format!("operandi.acs.rigAdd preset:{preset} height:1.72"),
    );
    ok(&mut e, "operandi.acs.build");
    e
}

fn joint_parent(e: &Editor, role: &str) -> String {
    let r = rig(e);
    let j = r.joint(role).unwrap_or_else(|| panic!("no joint {role}"));
    let p = e.scene.item(j).unwrap().parent.unwrap();
    r.role_of(p).unwrap_or("?").to_string()
}

fn ctrl_parent(e: &Editor, role: &str) -> String {
    let r = rig(e);
    let c = r
        .controller(role)
        .unwrap_or_else(|| panic!("no controller {role}"));
    let p = e.scene.item(c).unwrap().parent.unwrap();
    r.controllers
        .iter()
        .find(|q| q.item == p)
        .map_or("?".into(), |q| q.role.clone())
}

#[test]
fn the_three_presets_have_their_modules() {
    let mut e = Editor::default();
    ok(&mut e, "operandi.acs.rigAdd preset:retargetBiped");
    let r = rig(&e);
    assert_eq!(r.preset, "acs3RetargetBiped");
    let full = r.module_instances();
    // ACS3's 28 modules less its Base (our Base controller), with its
    // Eyes and EyesController as one module, as in our Biped.
    assert_eq!(full.len(), 26);
    assert_eq!(r.modules_of_kind(RETARGET_ROOT).len(), 1);
    assert_eq!(r.modules_of_kind(BIPED_RETARGET).len(), 1);
    let spine = &r.modules_of_kind(FK_CHAIN)[0];
    assert_eq!((spine.name.as_str(), r.options.spine), ("spine", 3));
    let joints: Vec<String> = r.modules_of_kind(JOINT).iter().map(|m| m.id()).collect();
    for id in ["chest.C", "shoulder.L", "shoulder.R", "jaw.C"] {
        assert!(joints.contains(&id.to_string()), "{id} in {joints:?}");
    }
    for preset in ["retargetBipedGame", "retarget biped unreal"] {
        let mut e = Editor::default();
        ok(&mut e, &format!("operandi.acs.rigAdd preset:\"{preset}\""));
        let r = rig(&e);
        // No Jaw, Eyes, EyesController or Eyeballs.
        assert_eq!(r.module_instances().len(), 22, "{preset}");
        assert!(r.guide("jaw.C.main").is_none());
        assert!(r.guide("spine.C.seg3").is_none());
        assert_eq!(r.options.spine, 2);
    }
    assert!(err(&mut e, "operandi.acs.rigAdd preset:unknown").contains("retargetBiped"));
}

#[test]
fn guides_sit_where_the_preset_puts_them() {
    let mut e = Editor::default();
    ok(
        &mut e,
        "operandi.acs.rigAdd preset:retargetBiped height:1.72",
    );
    let r = rig(&e);
    // `Retarget_Biped.lxp`'s setup places, its reference size 1.72.
    let g = |role: &str| at(&e, r.guide(role).unwrap());
    near(g("root.C.baseEdit"), DVec3::new(0., 0.892033, 0.));
    near(g("chest.C.main"), DVec3::new(0., 1.260034, 0.000488));
    assert!((g("arm.L.hand").x - 0.676175).abs() < 1e-5);
    // Mirrored to the right.
    assert!((g("arm.R.hand").x + 0.676175).abs() < 1e-5);
    // The Game preset's spine second segment sits higher.
    let mut e = Editor::default();
    ok(
        &mut e,
        "operandi.acs.rigAdd preset:retargetBipedGame height:1.72",
    );
    let seg2 = at(&e, rig(&e).guide("spine.C.seg2").unwrap());
    assert!((seg2.y - 1.105501).abs() < 1e-5, "{seg2}");
}

#[test]
fn the_skeleton_follows_the_module_plugs() {
    let e = built("retargetBiped");
    // RB-02 plugs: Spine and Legs on the Root's Hips socket (the Root
    // joint), Chest on the Spine's last segment, Neck and Shoulders on
    // the Chest, Arms on the Shoulders.
    assert_eq!(joint_parent(&e, "spine.C.seg1"), "root.C.main");
    assert_eq!(joint_parent(&e, "leg.L.thigh"), "root.C.main");
    assert_eq!(joint_parent(&e, "root.C.tip"), "root.C.main");
    assert_eq!(joint_parent(&e, "chest.C.main"), "spine.C.seg3");
    assert_eq!(joint_parent(&e, "neck.C.seg1"), "chest.C.main");
    assert_eq!(joint_parent(&e, "shoulder.R.main"), "chest.C.main");
    assert_eq!(joint_parent(&e, "arm.L.arm"), "shoulder.L.main");
    assert_eq!(joint_parent(&e, "index.L.seg1"), "arm.L.hand");
    let r = rig(&e);
    // The Root's tip sits on the spine's first segment, the spine's tip
    // on the Chest.
    near(
        at(&e, r.joint("root.C.tip").unwrap()),
        at(&e, r.guide("spine.C.seg1").unwrap()),
    );
    near(
        at(&e, r.joint("spine.C.tip").unwrap()),
        at(&e, r.guide("chest.C.main").unwrap()),
    );
    assert_eq!(r.joints.len(), 93);
    // The Game preset: no face, two spine segments, the Chest on the
    // second.
    let g = built("retargetBipedGame");
    assert_eq!(joint_parent(&g, "chest.C.main"), "spine.C.seg2");
    assert!(rig(&g).joint("spine.C.seg3").is_none());
    assert_eq!(rig(&g).joints.len(), 93 - 6);
}

#[test]
fn hips_turn_the_root_about_the_spine_start() {
    let mut e = built("retargetBiped");
    let r = rig(&e);
    // Root Main at the pelvis (not on the ground), the Hips under it;
    // the spine and legs hang from the Hips.
    let main = r.controller("root.C.main").unwrap();
    near(at(&e, main), at(&e, r.joint("root.C.main").unwrap()));
    assert_eq!(ctrl_parent(&e, "root.C.hips"), "root.C.main");
    assert_eq!(ctrl_parent(&e, "spine.C.seg1"), "root.C.hips");
    assert_eq!(ctrl_parent(&e, "leg.L.thigh"), "root.C.hips");
    assert_eq!(ctrl_parent(&e, "chest.C.main"), "spine.C.seg3");
    ok(&mut e, "operandi.acs.context context:animate");
    let (pelvis, tip) = (
        r.joint("root.C.main").unwrap(),
        r.joint("root.C.tip").unwrap(),
    );
    let (pelvis0, tip0) = (
        posed(&e, pelvis).w_axis.truncate(),
        posed(&e, tip).w_axis.truncate(),
    );
    ok(
        &mut e,
        "operandi.acs.controllerTurn controller:root.C.hips axis:1,0,0 angle:0.5",
    );
    // The pelvis swings about the tip; the tip stays.
    near(posed(&e, tip).w_axis.truncate(), tip0);
    let swung = posed(&e, pelvis).w_axis.truncate();
    assert!(swung.distance(pelvis0) > 1e-3, "{swung} vs {pelvis0}");
    near(
        glam::DQuat::from_rotation_x(0.5) * (pelvis0 - tip0),
        swung - tip0,
    );
    // Moving Main carries the whole body.
    let hand = r.joint("arm.L.hand").unwrap();
    let before = posed(&e, hand).w_axis.truncate();
    ok(
        &mut e,
        "operandi.acs.controllerMove controller:root.C.main offset:0,0.1,0",
    );
    near(
        posed(&e, hand).w_axis.truncate(),
        before + DVec3::new(0., 0.1, 0.),
    );
}

#[test]
fn options_rebuild_and_reopen() {
    let mut e = built("retargetBiped");
    assert!(err(&mut e, "operandi.acs.options spine:4").contains("spine is 2 to 3"));
    ok(&mut e, "operandi.acs.options spine:2");
    let r = rig(&e);
    assert!(r.joint("spine.C.seg3").is_none());
    assert_eq!(joint_parent(&e, "chest.C.main"), "spine.C.seg2");
    e.dispatch(Command::Undo).unwrap();
    assert!(rig(&e).joint("spine.C.seg3").is_some());
    // Save and reopen: same rig, and it still rebuilds the same.
    let back = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    let before = rig(&e);
    e.scene = back;
    assert_eq!(rig(&e), before);
    ok(&mut e, "operandi.acs.build");
    assert_eq!(rig(&e).joints, before.joints);
}

#[test]
fn feet_stay_planted_when_the_body_moves() {
    // The IK feet hang from the Base, not from Root Main at the pelvis
    // (ACSF-Q62).
    let mut e = built("retargetBiped");
    ok(&mut e, "operandi.acs.context context:animate");
    let r = rig(&e);
    let ankle = r.joint("leg.L.foot").unwrap();
    let before = posed(&e, ankle).w_axis.truncate();
    ok(
        &mut e,
        "operandi.acs.controllerMove controller:root.C.main offset:0,-0.05,0",
    );
    near(posed(&e, ankle).w_axis.truncate(), before);
    let heel = r.controller("leg.L.ikHeel").unwrap();
    assert_eq!(
        e.scene.item(heel).unwrap().parent,
        r.controller("base.C.main")
    );
}
