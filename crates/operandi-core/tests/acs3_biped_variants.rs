//! Biped variant counts and guide positions from the MIT ACS3 presets at
//! 6805cdf6 (Biped_Game.lxp, Biped_Unreal.lxp and Biped_Adv.lxp).
use glam::{DMat4, DVec3};
use operandi_core::character_rig::CharacterRig;
use operandi_core::*;

fn run(e: &mut Editor, command: &str) -> Result<()> {
    command_line::run_line(e, command)
        .expect("headless")
        .map(|_| ())
}

fn ok(e: &mut Editor, command: &str) {
    run(e, command).unwrap_or_else(|err| panic!("{command}: {err}"));
}

fn rig(e: &Editor) -> &CharacterRig {
    &e.scene.character_rigs()[0]
}

fn at(e: &Editor, id: u64) -> DVec3 {
    e.scene.world_matrix(id).unwrap().w_axis.truncate()
}

fn posed(e: &Editor, id: u64) -> DMat4 {
    rig_commands::evaluated_world(&e.scene, id)
}

const TOLERANCE: f64 = 1e-6;

fn near(a: DVec3, b: DVec3) {
    assert!(a.distance(b) < TOLERANCE, "{a} vs {b}");
}

fn add(preset: &str) -> Editor {
    let mut e = Editor::default();
    ok(
        &mut e,
        &format!("operandi.acs.rigAdd preset:{preset} height:2"),
    );
    e
}

fn built(preset: &str) -> Editor {
    let mut e = add(preset);
    ok(&mut e, "operandi.acs.build");
    e
}

// ACS3's ITEM/RSID inventory, using Operandi's names for EyesController
// (eyes.C) and its assembly (eyesAssembly.C).
fn assert_module_inventory(rig: &CharacterRig, advanced: bool) {
    let mut expected = vec![
        ("base.C", "base"),
        ("root.C", "std.joint"),
        ("spine.C", "std.spine"),
        ("neck.C", "std.fkChain"),
        ("head.C", "std.advJoint"),
    ]
    .into_iter()
    .map(|(id, kind)| (id.to_string(), kind))
    .collect::<Vec<_>>();
    if advanced {
        expected.extend([
            ("jaw.C".into(), "std.joint"),
            ("eyes.C".into(), "std.advJoint"),
            ("eyesAssembly.C".into(), "std.eyes"),
        ]);
    }
    for side in ["L", "R"] {
        for (name, kind) in [
            ("arm", "std.arm.v2"),
            ("leg", "std.bipedLeg.v2"),
            ("shoulder", "std.aimAtJoint"),
            ("thumb", "std.fkChain"),
            ("index", "std.fkChain"),
            ("middle", "std.fkChain"),
            ("ring", "std.fkChain"),
            ("pinky", "std.fkChain"),
        ]
        .into_iter()
        .chain(
            advanced
                .then_some([
                    ("eyeball", "std.joint"),
                    ("pectoralisMajor", "std.muscleJoint"),
                    ("shoulderPad", "std.muscleJoint"),
                ])
                .into_iter()
                .flatten(),
        ) {
            expected.push((format!("{name}.{side}"), kind));
        }
    }
    let modules = rig.module_instances();
    let mut actual: Vec<_> = modules.iter().map(|m| (m.id(), m.kind.as_str())).collect();
    expected.sort();
    actual.sort();
    assert_eq!(actual, expected);
}

#[test]
fn game_and_unreal_build_the_source_module_set_with_head_aim() {
    for preset in ["bipedGame", "bipedUnreal"] {
        let mut e = built(preset);
        assert_module_inventory(rig(&e), false);
        near(
            at(&e, rig(&e).guide("spine.C.vertebra2").unwrap()),
            DVec3::new(0., 1.349469, -0.064016),
        );
        // The source has a separate root-motion bind joint (stage 3).
        assert_eq!(rig(&e).joints.len(), 80);
        assert!(rig(&e).guide("jaw.C.main").is_none());
        assert!(rig(&e).joint("eyes.C.base").is_none());
        assert!(rig(&e).joint("eyeball.L.main").is_none());
        assert!(rig(&e).controller("eyes.C.target").is_none());
        assert!(rig(&e).controller("eyes.C.panel").is_none());
        let head = rig(&e).joint("head.C.base").unwrap();
        ok(&mut e, "operandi.acs.context context:animate");
        let before = posed(&e, head);
        ok(
            &mut e,
            "operandi.acs.panelSet panel:head channel:Targeting value:1",
        );
        ok(
            &mut e,
            "operandi.acs.controllerMove controller:head.C.target offset:0.5,0,0",
        );
        assert!(!posed(&e, head).abs_diff_eq(before, TOLERANCE));
        let before = e.scene.clone();
        assert!(run(&mut e, "operandi.acs.eyelids enabled:true").is_err());
        assert_eq!(e.scene, before);
    }
}

#[test]
fn advanced_adds_four_symmetric_muscle_joint_modules_to_biped() {
    let e = built("bipedAdv");
    let biped = built("biped");
    let modules = rig(&e).module_instances();
    assert_module_inventory(rig(&e), true);
    assert_eq!(rig(&e).joints.len(), rig(&biped).joints.len() + 8);
    assert_eq!(rig(&biped).module_instances().len(), 24);
    for m in rig(&biped).module_instances() {
        assert!(modules.contains(&m), "missing {}", m.id());
    }
    let muscles: Vec<_> = modules
        .iter()
        .filter(|m| m.kind == "std.muscleJoint")
        .collect();
    assert_eq!(muscles.len(), 4);
    for m in muscles {
        let tail = rig(&e).joint(&m.role("tail")).unwrap();
        assert_eq!(
            e.scene.item(tail).unwrap().parent,
            rig(&e).joint(&m.role("head"))
        );
        for piece in ["headControl", "tailControl", "extra", "panel"] {
            assert!(rig(&e).controller(&m.role(piece)).is_some());
        }
    }
    near(
        at(&e, rig(&e).guide("pectoralisMajor.R.tail").unwrap()),
        DVec3::new(-0.262980, 1.549005, -0.040402),
    );
}

#[test]
fn muscle_stretches_to_its_endpoint_and_preserves_volume() {
    let mut e = built("bipedAdv");
    let head = rig(&e).joint("pectoralisMajor.L.head").unwrap();
    let tail = rig(&e).joint("pectoralisMajor.L.tail").unwrap();
    let extra = rig(&e).controller("pectoralisMajor.L.extra").unwrap();
    let tail_ctrl = rig(&e).controller("pectoralisMajor.L.tailControl").unwrap();
    let rest = at(&e, head).distance(at(&e, tail));
    ok(&mut e, "operandi.acs.context context:animate");
    near(posed(&e, head).w_axis.truncate(), at(&e, head));
    for (channel, value) in [
        ("KeepVolumeX", 1.),
        ("KeepVolumeY", 1.),
        ("MaximumStretch", 1.2),
    ] {
        ok(
            &mut e,
            &format!(
                "operandi.acs.panelSet panel:pectoralisMajor.L channel:{channel} value:{value}"
            ),
        );
    }
    ok(
        &mut e,
        "operandi.acs.controllerMove controller:pectoralisMajor.L.tailControl offset:1,0,0",
    );
    let w = posed(&e, head);
    let s = w.to_scale_rotation_translation().0;
    assert!((s.z - 1.2).abs() < TOLERANCE, "{s:?}");
    assert!((s.x * s.y * s.z - 1.).abs() < TOLERANCE);
    let t = posed(&e, tail_ctrl).w_axis.truncate();
    near(w.transform_point3(DVec3::Z * rest), t);
    near(posed(&e, tail).w_axis.truncate(), t);
    near(
        posed(&e, extra).w_axis.truncate(),
        w.w_axis.truncate().lerp(t, 0.5),
    );
}

#[test]
fn muscle_deformation_option_preserves_controllers_and_undo() {
    let mut e = add("bipedAdv");
    ok(
        &mut e,
        "operandi.acs.muscleDeform module:shoulderPad.R enabled:false",
    );
    ok(&mut e, "operandi.acs.build");
    assert!(rig(&e).joint("shoulderPad.R.tail").is_none());
    let ctrl = rig(&e).controller("shoulderPad.R.tailControl").unwrap();
    ok(
        &mut e,
        "operandi.acs.muscleDeform module:shoulderPad.R enabled:true",
    );
    assert!(rig(&e).joint("shoulderPad.R.tail").is_some());
    assert_eq!(rig(&e).controller("shoulderPad.R.tailControl"), Some(ctrl));
    e.dispatch(Command::Undo).unwrap();
    assert!(rig(&e).joint("shoulderPad.R.tail").is_none());
    e.dispatch(Command::Redo).unwrap();
    assert!(rig(&e).joint("shoulderPad.R.tail").is_some());
    let head = rig(&e).joint("shoulderPad.R.head").unwrap();
    let root = rig(&e).root_joint().unwrap();
    e.scene.new_mesh().unwrap();
    let mesh = e.scene.selection.item.unwrap();
    let bones = skin_bind::bones(&e.scene, mesh, root, true).unwrap();
    assert!(bones.iter().any(|b| b.joint == head && b.ends.len() == 1));
    let rig_root = rig(&e).root;
    ok(
        &mut e,
        &format!("operandi.acs.muscleDeform rig:{rig_root} module:shoulderPad.R enabled:false"),
    );
    let bones = skin_bind::bones(&e.scene, mesh, root, true).unwrap();
    assert!(!bones.iter().any(|b| b.joint == head));
}

fn panel(e: &mut Editor, panel: &str, channel: &str, value: f64) {
    ok(
        e,
        &format!("operandi.acs.panelSet panel:{panel} channel:{channel} value:{value}"),
    );
}

#[test]
fn eyelids_close_individually_and_follow_the_eyeball() {
    let mut e = built("biped");
    ok(&mut e, "operandi.acs.eyelids enabled:true");
    assert_eq!(rig(&e).modules_of_kind("std.eyelids").len(), 2);
    ok(&mut e, "operandi.acs.context context:animate");
    let center = rig(&e).guide("eyelids.L.eyeCenter").unwrap();
    let closed = rig(&e).guide("eyelids.L.closedEyePoint").unwrap();
    let closed_ray = (at(&e, closed) - at(&e, center)).normalize();
    let upper = rig(&e).joint("eyelids.L.upperEyelid").unwrap();
    let lower = rig(&e).joint("eyelids.L.lowerEyelid").unwrap();
    let right = rig(&e).joint("eyelids.R.upperEyelid").unwrap();
    let forward = |e: &Editor, id| posed(e, id).z_axis.truncate().normalize();
    let (up, down, other) = (forward(&e, upper), forward(&e, lower), forward(&e, right));
    panel(&mut e, "eyelids.L", "UpperEyelid", 0.);
    near(forward(&e, upper), closed_ray);
    near(forward(&e, lower), down);
    near(forward(&e, right), other);
    panel(&mut e, "eyes", "EyesOpen", 0.);
    near(forward(&e, lower), closed_ray);
    panel(&mut e, "eyes", "EyesOpen", 1.);
    panel(&mut e, "eyelids.L", "EyeOpen", 0.);
    near(forward(&e, lower), closed_ray);
    near(forward(&e, right), other);
    panel(&mut e, "eyelids.L", "EyeOpen", 1.);
    panel(&mut e, "eyelids.L", "UpperEyelid", 1.5);
    assert!(forward(&e, upper).y > up.y);
    let before = forward(&e, upper);
    ok(
        &mut e,
        "operandi.acs.controllerTurn controller:eyeball.L.main axis:0,1,0 angle:0.25",
    );
    near(forward(&e, upper), before);
    panel(&mut e, "eyes", "EyelidsFollow", 1.);
    assert!(forward(&e, upper).distance(before) > 0.1);
}

#[test]
fn eyelid_property_and_panel_ids_survive_save_reopen_and_rebuild() {
    let mut e = add("biped");
    ok(&mut e, "operandi.acs.eyelids enabled:true");
    ok(&mut e, "operandi.acs.build");
    let panel_id = rig(&e).controller("eyelids.L.panel").unwrap();
    panel(&mut e, "eyelids.L", "EyeOpen", 0.4);
    let path = std::env::temp_dir().join(format!(
        "operandi-acs3-eyelids-{}.opscene",
        std::process::id()
    ));
    persistence::save(&path, &e.scene).unwrap();
    let loaded = persistence::load(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(loaded.character_rigs()[0].modules, rig(&e).modules);
    e.scene = loaded;
    ok(&mut e, "operandi.acs.build");
    assert_eq!(rig(&e).controller("eyelids.L.panel"), Some(panel_id));
    assert_eq!(
        e.scene
            .animation
            .rig
            .user_channel(panel_id, "EyeOpen")
            .unwrap()
            .get("EyeOpen"),
        Some(0.4)
    );
    ok(&mut e, "operandi.acs.eyelids enabled:false");
    assert!(rig(&e).guide("eyelids.L.eyeCenter").is_none());
    assert!(rig(&e).joint("eyelids.L.upperEyelid").is_none());
    assert!(e.scene.item(panel_id).is_none());
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(rig(&e).controller("eyelids.L.panel"), Some(panel_id));
}
