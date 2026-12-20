//! Auto Rig's Retarget Biped Retargeting module (spec RB-06,
//! `acs3_retarget_skeleton.rs`): the retarget skeleton, Attach/Detach and
//! the Retargeting panel.
use glam::{DMat4, DQuat, DVec3};
use operandi_core::character_rig::CharacterRig;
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

fn turn(m: DMat4) -> DQuat {
    m.to_scale_rotation_translation().1
}

fn built(preset: &str) -> Editor {
    let mut e = Editor::default();
    ok(
        &mut e,
        &format!("operandi.acs.rigAdd preset:{preset} height:1.72"),
    );
    ok(&mut e, "operandi.acs.build");
    e
}

fn skeleton(r: &CharacterRig) -> Vec<&str> {
    r.controllers
        .iter()
        .filter(|p| p.role.starts_with("retargeting.") && p.role != "retargeting.C.panel")
        .map(|p| p.role.as_str())
        .collect()
}

/// Turns retarget joint `role` about world `axis` by `angle`.
fn turn_source(e: &mut Editor, role: &str, angle: f64) {
    ok(
        e,
        &format!("operandi.acs.controllerTurn controller:{role} axis:0,1,0 angle:{angle}"),
    );
}

#[test]
fn the_skeleton_sits_on_the_controllers() {
    let e = built("retargetBiped");
    let r = rig(&e);
    assert_eq!(skeleton(&r).len(), 53);
    for (role, drives) in [
        ("retargeting.L.arm", "arm.L.arm"),
        ("retargeting.C.vertebra4", "chest.C.main"),
        ("retargeting.R.pinky3", "pinky.R.seg3"),
    ] {
        let a = e.scene.world_matrix(r.controller(role).unwrap()).unwrap();
        let b = e.scene.world_matrix(r.controller(drives).unwrap()).unwrap();
        assert!(a.abs_diff_eq(b, 1e-6), "{role}");
    }
    let root = r.controller("retargeting.C.root").unwrap();
    assert_eq!(
        e.scene.item(root).unwrap().parent,
        r.controller("base.C.main")
    );
    assert!(r.controller("retargeting.C.panel").is_some());
    // Two spine segments: no Vertebra 3.
    let g = built("retargetBipedGame");
    assert_eq!(skeleton(&rig(&g)).len(), 52);
    // The plain Biped has none, and refuses Attach.
    let mut b = built("biped");
    assert!(skeleton(&rig(&b)).is_empty());
    assert!(err(&mut b, "operandi.acs.retargetSkeletonAttach").contains("no retarget skeleton"));
}

#[test]
fn attached_controllers_follow_the_skeleton_by_the_panel() {
    let mut e = built("retargetBiped");
    assert!(err(&mut e, "operandi.acs.retargetSkeletonDetach").contains("isn't attached"));
    ok(&mut e, "operandi.acs.retargetSkeletonAttach");
    ok(&mut e, "operandi.acs.context context:animate");
    let r = rig(&e);
    let arm = r.controller("arm.L.arm").unwrap();
    let rest = turn(posed(&e, arm));
    // At rest, attaching changes nothing.
    assert!(rest.angle_between(turn(e.scene.world_matrix(arm).unwrap())) < 1e-6);
    turn_source(&mut e, "retargeting.L.arm", 0.5);
    let now = turn(posed(&e, arm));
    assert!((now.angle_between(rest) - 0.5).abs() < 1e-6);
    let source = turn(posed(&e, r.controller("retargeting.L.arm").unwrap()));
    assert!(
        now.angle_between(source) < 1e-6,
        "the arm takes the joint's turn"
    );
    // Blending 0, or the part's weight 0: no effect.
    ok(
        &mut e,
        "operandi.acs.panelSet panel:retargeting channel:LeftArm value:0",
    );
    assert!(turn(posed(&e, arm)).angle_between(rest) < 1e-6);
    ok(
        &mut e,
        "operandi.acs.panelSet panel:retargeting channel:LeftArm value:1",
    );
    ok(
        &mut e,
        "operandi.acs.panelSet panel:retargeting channel:Blending value:0.5",
    );
    assert!((turn(posed(&e, arm)).angle_between(rest) - 0.25).abs() < 1e-6);
    ok(
        &mut e,
        "operandi.acs.panelSet panel:retargeting channel:Blending value:1",
    );
    // The Root moves with its joint.
    let main = r.controller("root.C.main").unwrap();
    let at = posed(&e, main).w_axis.truncate();
    ok(
        &mut e,
        "operandi.acs.controllerMove controller:retargeting.C.root offset:0,-0.1,0",
    );
    let moved = posed(&e, main).w_axis.truncate();
    assert!(
        moved.distance(at + DVec3::new(0., -0.1, 0.)) < 1e-6,
        "{moved} vs {at}"
    );
    // Detach: back to the controllers' own pose; undo attaches again.
    ok(&mut e, "operandi.acs.retargetSkeletonDetach");
    assert!(turn(posed(&e, arm)).angle_between(rest) < 1e-6);
    e.dispatch(Command::Undo).unwrap();
    assert!((turn(posed(&e, arm)).angle_between(rest) - 0.5).abs() < 1e-6);
}

#[test]
fn rebuild_and_reopen_keep_the_attachment() {
    let mut e = built("retargetBiped");
    ok(&mut e, "operandi.acs.retargetSkeletonAttach");
    ok(&mut e, "operandi.acs.build");
    let drives = |e: &Editor| {
        e.scene
            .animation
            .rig
            .pieces
            .iter()
            .filter(|p| p.kind == "retargetDrive")
            .count()
    };
    // 53 controllers, the Root twice.
    assert_eq!(drives(&e), 54);
    let back = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    e.scene = back;
    assert_eq!(drives(&e), 54);
    ok(&mut e, "operandi.acs.context context:animate");
    let r = rig(&e);
    let arm = r.controller("neck.C.seg1").unwrap();
    let rest = turn(posed(&e, arm));
    turn_source(&mut e, "retargeting.C.neck1", 0.3);
    assert!((turn(posed(&e, arm)).angle_between(rest) - 0.3).abs() < 1e-6);
}
