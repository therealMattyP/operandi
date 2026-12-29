//! R2 preset builds, guide hierarchy, spline poses, and hock IK.
use glam::DVec3;
use operandi_core::character_rig::{CharacterRig, acs3_modules::QUAD_LEG};
use operandi_core::*;

const EPS: f64 = 1e-6;

fn run(e: &mut Editor, line: &str) {
    command_line::run_line(e, line)
        .expect("headless command")
        .unwrap_or_else(|err| panic!("{line}: {err}"));
}

fn rig(e: &Editor) -> &CharacterRig {
    &e.scene.character_rigs()[0]
}

fn built(preset: &str) -> Editor {
    let mut e = Editor::default();
    run(&mut e, &format!("operandi.acs.rigAdd preset:{preset}"));
    run(&mut e, "operandi.acs.build");
    e
}

fn point(e: &Editor, id: u64) -> DVec3 {
    e.scene.world_matrix(id).unwrap().w_axis.truncate()
}

fn near(a: DVec3, b: DVec3) {
    assert!(a.distance(b) < EPS, "{a} versus {b}");
}

#[test]
fn preset_reference_sizes_restore_the_authored_guide_places() {
    for (preset, size, root, hip) in [
        (
            "quadruped",
            1.2,
            DVec3::new(0., 0.622, -0.236),
            "backLeg.R.upLeg",
        ),
        ("rex", 3.0, DVec3::new(0., 1.83, 0.021), "leg.R.upLeg"),
    ] {
        let mut e = Editor::default();
        run(
            &mut e,
            &format!("operandi.acs.rigAdd preset:{preset} height:{size}"),
        );
        near(point(&e, rig(&e).guide("root.C.main").unwrap()), root);
        let right = point(&e, rig(&e).guide(hip).unwrap());
        assert!(right.x < 0.);
    }
}

#[test]
fn quadruped_and_rex_build_their_module_lists_and_chains() {
    for (preset, modules, joints, legs, neck) in
        [("quadruped", 15, 65, 4, 3), ("rex", 20, 63, 2, 1)]
    {
        let e = built(preset);
        let r = rig(&e);
        assert_eq!(r.module_instances().len(), modules);
        assert_eq!(r.joints.len(), joints);
        assert_eq!(r.modules_of_kind(QUAD_LEG).len(), legs);
        assert_eq!(
            e.scene
                .item(r.joint("head.C.base").unwrap())
                .unwrap()
                .parent,
            r.joint(&format!("neck.C.seg{neck}"))
        );
        for leg in r.modules_of_kind(QUAD_LEG) {
            for piece in [
                "spaceOffset",
                "upLeg",
                "lowLeg",
                "ankle",
                "toeBase",
                "toe",
                "ikMain",
                "revTipPivot",
                "revToe",
                "revToeBase",
                "revFoot",
                "ikOrientation",
                "poleVector",
                "quadStretch",
                "panel",
                "quadSwitcher",
            ] {
                assert!(
                    r.controller(&leg.role(piece)).is_some(),
                    "{}",
                    leg.role(piece)
                );
            }
            assert_eq!(
                r.joints
                    .iter()
                    .filter(|p| p.role.starts_with(&format!("{}.", leg.id())))
                    .count(),
                if preset == "quadruped" { 9 } else { 6 }
            );
        }
        assert!(
            !r.joints
                .iter()
                .any(|p| p.role.starts_with("eyes") || p.role.starts_with("eyeball"))
        );
    }
    let e = built("rex");
    let r = rig(&e);
    for name in ["thumb", "index", "middle"] {
        assert!(r.joint(&format!("{name}.R.seg2")).is_some());
        assert!(r.joint(&format!("{name}.R.seg3")).is_none());
    }
    for piece in [
        "ring.R.seg1",
        "pinky.R.seg1",
        "arm.R.armTwist1",
        "arm.R.forearmTwist1",
    ] {
        assert!(r.joint(piece).is_none());
    }
    let tail = r.joint("tail2.C.seg1").unwrap();
    assert_eq!(e.scene.item(tail).unwrap().parent, r.joint("tail1.C.seg3"));
}

#[test]
fn quadruped_guides_reflect_and_front_and_back_poles_follow_the_bend() {
    let e = built("quadruped");
    let r = rig(&e);
    for module in ["backLeg", "frontLeg"] {
        for piece in [
            "upLeg", "lowLeg", "foot", "toeBase", "toe", "toeTip", "heel", "tipPivot",
        ] {
            let right = point(&e, r.guide(&format!("{module}.R.{piece}")).unwrap());
            let left = point(&e, r.guide(&format!("{module}.L.{piece}")).unwrap());
            near(left, right * DVec3::new(-1., 1., 1.));
        }
        let foot = r.guide(&format!("{module}.R.foot"));
        let toe = r.guide(&format!("{module}.R.toe")).unwrap();
        assert_eq!(e.scene.item(toe).unwrap().parent, foot);
        let pole = point(&e, r.controller(&format!("{module}.R.poleVector")).unwrap());
        let knee = point(&e, r.joint(&format!("{module}.R.lowLeg")).unwrap());
        assert_eq!(pole.z > knee.z, module == "backLeg");
    }
}

#[test]
fn moving_the_reverse_foot_reaches_the_hock_goal_and_auto_aim_can_be_disabled() {
    for (preset, module) in [
        ("quadruped", "frontLeg"),
        ("quadruped", "backLeg"),
        ("rex", "leg"),
    ] {
        let mut e = built(preset);
        let r = rig(&e);
        let c = |piece| r.controller(&format!("{module}.R.{piece}")).unwrap();
        let (goal, heel, aim) = (c("hockGoal"), c("ikMain"), c("footAutoAim"));
        let ankle = r.joint(&format!("{module}.R.ankle")).unwrap();
        let rest = point(&e, goal);
        run(&mut e, "operandi.acs.context context:animate");
        run(
            &mut e,
            &format!("operandi.acs.controllerMove controller:{heel} offset:0.01,0.06,0.03"),
        );
        let posed = rig_eval::evaluate(&e.scene);
        let moved = posed.world[&goal].w_axis.truncate();
        assert!(rest.distance(moved) > 0.02);
        near(posed.world[&ankle].w_axis.truncate(), moved);
        let aimed = posed.world[&aim];
        run(
            &mut e,
            &format!("operandi.acs.panelSet panel:{module}.R channel:IKFootAutoAim value:0"),
        );
        let rigid = rig_eval::evaluate(&e.scene).world[&aim];
        assert!(!aimed.abs_diff_eq(rigid, EPS));
    }
}

#[test]
fn horizontal_and_tilted_spines_keep_rest_and_bend_from_upper_control() {
    for preset in ["quadruped", "rex"] {
        let mut e = built(preset);
        let r = rig(&e);
        let hip = r.joint("spine.C.root").unwrap();
        let tweak = r.joint("spine.C.vertebra2").unwrap();
        let chest = r.joint("spine.C.chest").unwrap();
        let upper = r.controller("spine.C.upper").unwrap();
        let delta = point(&e, chest) - point(&e, hip);
        assert!(delta.z > 0.3);
        assert_eq!(delta.y.abs() < EPS, preset == "quadruped");
        let rest = point(&e, tweak);
        run(&mut e, "operandi.acs.context context:animate");
        near(
            rest,
            rig_eval::evaluate(&e.scene).world[&tweak].w_axis.truncate(),
        );
        run(
            &mut e,
            &format!("operandi.acs.controllerMove controller:{upper} offset:0.1,0,0"),
        );
        assert!(rig_eval::evaluate(&e.scene).world[&tweak].w_axis.x > 0.01);
    }
}

#[test]
fn preset_builds_undo_redo_reopen_and_keep_controller_ids_on_rebuild() {
    let mut e = built("rex");
    let r = rig(&e).clone();
    e.dispatch(Command::Undo).unwrap();
    assert!(rig(&e).joints.is_empty());
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(r.joints, rig(&e).joints);
    e.scene = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(r.module_instances(), rig(&e).module_instances());
    assert_eq!(r.controllers, rig(&e).controllers);
    run(&mut e, "operandi.acs.build");
    assert_eq!(r.controllers, rig(&e).controllers);
    assert_eq!(r.joints, rig(&e).joints);
}

#[test]
fn flipping_a_tail_keeps_its_socket_and_bend_curls_both_rex_tails() {
    let mut e = built("rex");
    let r = rig(&e);
    let first = r.guide("tail1.C.seg1").unwrap();
    let tip = r.guide("tail1.C.tip").unwrap();
    let pivot = point(&e, first);
    let delta = point(&e, tip) - pivot;
    let command = "operandi.acs.guideFlip module:tail1.C";
    run(&mut e, command);
    near(point(&e, first), pivot);
    near(point(&e, tip) - pivot, delta * DVec3::new(-1., 1., -1.));
    e.dispatch(Command::Undo).unwrap();
    near(point(&e, tip) - pivot, delta);
    let bend = rig(&e).controller("tail1.C.bend").unwrap();
    let end = rig(&e).joint("tail2.C.tip").unwrap();
    run(&mut e, "operandi.acs.context context:animate");
    let rest = rig_eval::evaluate(&e.scene).world[&end].w_axis.truncate();
    run(
        &mut e,
        &format!("operandi.acs.controllerTurn controller:{bend} axis:1,0,0 angle:0.2"),
    );
    let posed = rig_eval::evaluate(&e.scene).world[&end].w_axis.truncate();
    assert!(posed.distance(rest) > 0.1);
}

#[test]
fn switching_a_posed_quadruped_leg_to_fk_matches_its_hock() {
    let mut e = built("quadruped");
    let r = rig(&e);
    let heel = r.controller("frontLeg.L.ikMain").unwrap();
    let hock = r.joint("frontLeg.L.ankle").unwrap();
    let fk = r.controller("frontLeg.L.upLeg").unwrap();
    run(&mut e, "operandi.acs.context context:animate");
    assert!(character_rig::hidden_by_context(&e.scene, fk));
    run(
        &mut e,
        &format!("operandi.acs.controllerMove controller:{heel} offset:0,0.05,0.02"),
    );
    let posed = rig_eval::evaluate(&e.scene).world[&hock].w_axis.truncate();
    run(&mut e, "operandi.acs.ikfk limb:frontLeg.L to:fk");
    near(
        rig_eval::evaluate(&e.scene).world[&hock].w_axis.truncate(),
        posed,
    );
    assert!(character_rig::hidden_by_context(&e.scene, heel));
    assert!(!character_rig::hidden_by_context(&e.scene, fk));
}

#[test]
fn missing_required_guide_refuses_build_and_reset_restores_it() {
    let mut e = Editor::default();
    run(&mut e, "operandi.acs.rigAdd preset:rex");
    let heel = rig(&e).guide("leg.R.heel").unwrap();
    e.scene.select_item(Some(heel));
    run(&mut e, &format!("item.delete item:{heel}"));
    let before = e.scene.clone();
    let error = command_line::run_line(&mut e, "operandi.acs.build")
        .expect("headless")
        .unwrap_err();
    assert!(error.contains("Missing leg.R.heel guide"), "{error}");
    assert_eq!(e.scene.items, before.items);
    assert!(rig(&e).joints.is_empty());
    run(&mut e, "operandi.acs.guideReset");
    run(&mut e, "operandi.acs.build");
    assert_ne!(rig(&e).guide("leg.R.heel"), Some(heel));
}

/// Every joint whose evaluated pose differs from where the build put it.
fn moved_from_rest(e: &Editor) -> Vec<String> {
    let posed = rig_eval::evaluate(&e.scene);
    rig(e)
        .joints
        .iter()
        .filter(|p| {
            let rest = e.scene.world_matrix(p.item).unwrap();
            !posed
                .world
                .get(&p.item)
                .unwrap_or(&rest)
                .abs_diff_eq(rest, EPS)
        })
        .map(|p| p.role.clone())
        .collect()
}

#[test]
fn an_untouched_rig_holds_every_joint_at_rest() {
    for template in operandi_core::rigging::acs3_templates::TEMPLATES {
        let preset = template.names[0];
        let mut e = built(preset);
        assert_eq!(moved_from_rest(&e), [""; 0], "{preset} built");
        run(&mut e, "operandi.acs.context context:animate");
        assert_eq!(moved_from_rest(&e), [""; 0], "{preset} in Animate");
        run(&mut e, "operandi.acs.build");
        assert_eq!(moved_from_rest(&e), [""; 0], "{preset} built again");
        e.scene = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
        assert_eq!(moved_from_rest(&e), [""; 0], "{preset} reopened");
    }
}

#[test]
fn building_again_repairs_a_chain_whose_bend_control_carried_its_rest_turn() {
    let mut e = built("quadruped");
    // Rigs built before the fix had Bend directly under the chain's
    // parent, so its rest turn was added to every segment.
    for chain in ["neck.C", "tail.C"] {
        let r = rig(&e);
        let bend = r.controller(&format!("{chain}.bend")).unwrap();
        let offset = r.controller(&format!("{chain}.bendOffset1")).unwrap();
        let parent = e.scene.item(offset).unwrap().parent;
        e.scene.set_parent(bend, parent, true).unwrap();
    }
    let broken = moved_from_rest(&e);
    assert!(broken.contains(&"head.C.base".to_string()), "{broken:?}");
    let controllers = rig(&e).controllers.clone();
    run(&mut e, "operandi.acs.build");
    assert_eq!(moved_from_rest(&e), [""; 0]);
    assert_eq!(rig(&e).controllers, controllers);
}

#[test]
fn a_bend_control_curls_the_neck_and_tail_from_a_zero_start() {
    for chain in ["neck.C", "tail.C"] {
        let mut e = built("quadruped");
        let r = rig(&e);
        let bend = r.controller(&format!("{chain}.bend")).unwrap();
        let joints: Vec<u64> = (1..=3)
            .map(|i| r.joint(&format!("{chain}.seg{i}")).unwrap())
            .collect();
        let turn = |e: &Editor, id| {
            rig_eval::evaluate(&e.scene).world[&id]
                .to_scale_rotation_translation()
                .1
        };
        run(&mut e, "operandi.acs.context context:animate");
        assert!(e.scene.item(bend).unwrap().transform.rotation.length() < EPS);
        let rest: Vec<_> = joints.iter().map(|&j| turn(&e, j)).collect();
        run(
            &mut e,
            &format!("operandi.acs.controllerTurn controller:{bend} axis:1,0,0 angle:0.2"),
        );
        // Each segment adds the same turn to the one before it.
        for (i, (&joint, rest)) in joints.iter().zip(&rest).enumerate() {
            let angle = turn(&e, joint).angle_between(*rest);
            assert!(
                (angle - 0.2 * (i + 1) as f64).abs() < 1e-4,
                "{chain} {i}: {angle}"
            );
        }
    }
}

/// The evaluated points of mesh `mesh`, as the snapshot command gives them.
fn posed_points(e: &mut Editor, mesh: u64) -> Vec<DVec3> {
    let out = command_line::run_line(e, "operandi.scene.snapshot geometry:1")
        .expect("headless")
        .expect("answered")
        .expect("a value");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    let found = v["meshes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == mesh || m["item"] == mesh)
        .unwrap_or_else(|| panic!("mesh {mesh} not in the snapshot"));
    serde_json::from_value::<Vec<[f64; 3]>>(found["points"].clone())
        .unwrap()
        .into_iter()
        .map(DVec3::from_array)
        .collect()
}

#[test]
fn a_cube_bound_to_the_head_stays_put_until_the_head_turns() {
    for preset in ["quadruped", "biped"] {
        let mut e = Editor::default();
        e.scene.new_mesh().unwrap();
        let cube = e.scene.items.last().unwrap().id;
        e.scene.item_mut(cube).unwrap().mesh =
            primitive::segmented_cube(DVec3::new(0., 0.959, 0.614), DVec3::splat(0.1), [1, 1, 1])
                .unwrap()
                .into();
        run(
            &mut e,
            &format!("operandi.acs.rigAdd preset:{preset} height:1.4"),
        );
        run(&mut e, "operandi.acs.build");
        let start = posed_points(&mut e, cube);
        run(
            &mut e,
            &format!(
                "operandi.weight.set item:{cube} map:head.C.base points:0,1,2,3,4,5,6,7 value:1"
            ),
        );
        run(&mut e, &format!("operandi.acs.bindFromMap items:{cube}"));
        run(&mut e, "operandi.acs.context context:animate");
        let still = |e: &mut Editor| {
            for (a, b) in posed_points(e, cube).into_iter().zip(&start) {
                assert!(a.distance(*b) < 1e-5, "{preset}: {a} versus {b}");
            }
        };
        still(&mut e);

        // A turn swings the cube about the head joint, not some other place.
        let r = rig(&e);
        let pivot = point(&e, r.joint("head.C.base").unwrap());
        let head = r.controller("head.C.base").unwrap();
        run(
            &mut e,
            &format!("operandi.acs.controllerTurn controller:{head} axis:0,1,0 angle:0.5"),
        );
        let turned = posed_points(&mut e, cube);
        assert!(turned[0].distance(start[0]) > 0.01, "{preset}");
        for (a, b) in turned.iter().zip(&start) {
            assert!((a.distance(pivot) - b.distance(pivot)).abs() < 1e-5);
        }
        e.scene = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
        for (a, b) in posed_points(&mut e, cube).into_iter().zip(&turned) {
            assert!(a.distance(*b) < 1e-5, "{preset} reopened");
        }
        e.dispatch(Command::Undo).unwrap();
        still(&mut e);
    }
}

#[test]
fn isolating_a_chain_at_rest_moves_nothing_and_stretch_lengthens_it() {
    for (preset, panel, chain) in [
        ("quadruped", "neck", "neck.C"),
        ("rex", "index.R", "index.R"),
    ] {
        let mut e = built(preset);
        run(&mut e, "operandi.acs.context context:animate");
        let channel = "channel:IsolateOrientation";
        run(
            &mut e,
            &format!("operandi.acs.panelSet panel:{panel} {channel} value:1"),
        );
        assert_eq!(moved_from_rest(&e), [""; 0], "{preset} isolated");
        run(
            &mut e,
            &format!("operandi.acs.panelSet panel:{panel} {channel} value:0"),
        );
        let r = rig(&e);
        let stretch = r.controller(&format!("{chain}.stretch")).unwrap();
        let [first, second] = ["seg1", "seg2"].map(|p| r.joint(&format!("{chain}.{p}")).unwrap());
        let length = |e: &Editor| {
            let world = rig_eval::evaluate(&e.scene).world;
            world[&first].w_axis.distance(world[&second].w_axis)
        };
        let rest = length(&e);
        e.scene.item_mut(stretch).unwrap().transform.scale.z = 2.;
        assert!((length(&e) - 2. * rest).abs() < EPS, "{preset} stretched");
    }
}
