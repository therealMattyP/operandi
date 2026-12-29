//! The shot list (shots/): one row per shot on top of render passes. A
//! shot picks passes, a camera and frames and never stores scene changes;
//! renders are named from a template, several picked passes render once
//! per combination, CSV goes both ways with `|` inside cells, and the
//! list survives undo and save/reopen at native version 183.
use glam::DVec3;
use operandi_core::shots::{shot_csv, shot_render};
use operandi_core::*;

fn line(e: &mut Editor, text: &str) -> Result<Option<String>> {
    command_line::run_line(e, text).expect("a headless command line")
}
fn ok(e: &mut Editor, text: &str) {
    line(e, text).unwrap_or_else(|err| panic!("{text}: {err}"));
}
fn fails(e: &mut Editor, text: &str) -> String {
    line(e, text).expect_err(text)
}
fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} vs {b}");
}
fn shot_id(e: &Editor, code: &str) -> u64 {
    operandi_core::shots::shot_args::find_shot(&e.scene, code).unwrap()
}
fn codes(e: &Editor) -> Vec<String> {
    e.scene.shots.shots.iter().map(|s| s.code.clone()).collect()
}

/// A mesh at x = 1 and a pass group Material (Oak: x = 2, Walnut: x = 3)
/// shown as a shot list column.
fn materials() -> (Editor, u64, u64) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let a = e.scene.active().unwrap().id;
    e.scene.item_mut(a).unwrap().transform.translation = DVec3::new(1., 0., 0.);
    ok(
        &mut e,
        &format!("operandi.passGroup.create name:Material channels:{a}:pos.X"),
    );
    let g = e.scene.current_pass_group().unwrap().id;
    for (name, v) in [("Oak", 2), ("Walnut", 3)] {
        ok(&mut e, &format!("operandi.pass.create name:{name}"));
        ok(
            &mut e,
            &format!("operandi.pass.setValue pass:{name} channel:{a}:pos.X value:{v}"),
        );
    }
    ok(&mut e, "operandi.shot.showGroup group:Material");
    (e, a, g)
}

fn x(e: &Editor, a: u64) -> f64 {
    e.scene.item(a).unwrap().transform.translation.x
}

#[test]
fn shots_get_codes_rows_and_one_undo_step_each() {
    let mut e = Editor::default();
    ok(&mut e, "operandi.shot.add name:{Chair reveal} frames:1-120");
    ok(&mut e, "operandi.shot.add");
    assert_eq!(codes(&e), ["SH010", "SH020"]);
    let first = &e.scene.shots.shots[0];
    assert_eq!(
        (first.name.as_str(), first.frames),
        ("Chair reveal", Some((1, 120)))
    );
    assert!(fails(&mut e, "operandi.shot.add code:SH010").contains("already"));
    assert!(fails(&mut e, "operandi.shot.set shot:SH010 frames:9-3").contains("before"));
    ok(&mut e, "operandi.shot.duplicate shot:SH010");
    assert_eq!(codes(&e), ["SH010", "SH010 (2)", "SH020"]);
    ok(&mut e, "operandi.shot.move shot:SH020 index:0");
    assert_eq!(codes(&e), ["SH020", "SH010", "SH010 (2)"]);
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(codes(&e), ["SH010", "SH020"]);
    ok(&mut e, "operandi.shot.delete shot:SH020");
    assert_eq!(codes(&e), ["SH010"]);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(codes(&e), ["SH010", "SH020"]);
}

#[test]
fn entering_picks_passes_camera_and_frames_and_leaving_restores() {
    let (mut e, a, _) = materials();
    e.dispatch(Command::NewCamera).unwrap();
    let cam = e.scene.active().unwrap().id;
    let before_cam = e.scene.render_camera();
    let (start, end) = (e.scene.time.start, e.scene.time.end);
    ok(
        &mut e,
        &format!("operandi.shot.add code:SH010 frames:10-20 camera:{cam}"),
    );
    ok(
        &mut e,
        "operandi.shot.set shot:SH010 group:Material passes:Walnut",
    );
    ok(&mut e, "operandi.shot.add code:SH020");
    ok(
        &mut e,
        "operandi.shot.set shot:SH020 group:Material passes:Oak",
    );
    ok(&mut e, "operandi.shot.enter shot:SH010");
    near(x(&e, a), 3.);
    assert_eq!(e.scene.render_camera(), Some(cam));
    assert_eq!(e.scene.time.start, e.scene.time.rate.tick_of(10));
    // Switching shot to shot keeps the range from before the first.
    ok(&mut e, "operandi.shot.enter shot:SH020");
    near(x(&e, a), 2.);
    ok(&mut e, "operandi.shot.leave");
    assert!(e.scene.shots.active.is_none());
    assert_eq!((e.scene.time.start, e.scene.time.end), (start, end));
    assert_eq!(e.scene.render_camera(), before_cam);
    // One undo step takes the leave back.
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(
        e.scene.shots.active.as_ref().map(|x| x.shot),
        Some(shot_id(&e, "SH020"))
    );
}

#[test]
fn a_shot_only_picks_so_pass_edits_reach_every_shot() {
    let (mut e, a, g) = materials();
    ok(&mut e, "operandi.shot.add code:SH010");
    ok(
        &mut e,
        "operandi.shot.set shot:SH010 group:Material passes:Walnut",
    );
    ok(&mut e, "operandi.shot.add code:SH020");
    ok(
        &mut e,
        "operandi.shot.set shot:SH020 group:Material passes:Walnut",
    );
    ok(&mut e, "operandi.shot.enter shot:SH010");
    let before = e.scene.shots.shots.clone();
    ok(
        &mut e,
        &format!("operandi.pass.setValue pass:Walnut channel:{a}:pos.X value:7"),
    );
    assert_eq!(e.scene.shots.shots, before, "the shot stored nothing");
    ok(&mut e, "operandi.shot.enter shot:SH020");
    near(x(&e, a), 7.);
    // A deleted pass drops out of the picks.
    let walnut = e
        .scene
        .pass_group(g)
        .unwrap()
        .passes
        .iter()
        .find(|p| p.name == "Walnut")
        .unwrap()
        .id;
    ok(&mut e, &format!("operandi.pass.delete pass:{walnut}"));
    assert!(e.scene.shots.shots.iter().all(|s| s.passes.is_empty()));
}

#[test]
fn several_passes_render_once_per_combination_with_template_names() {
    let (mut e, _, _) = materials();
    ok(&mut e, "operandi.passGroup.create name:Lighting");
    ok(&mut e, "operandi.pass.create name:Studio");
    ok(&mut e, "operandi.pass.create name:Daylight");
    ok(&mut e, "operandi.shot.showGroup group:Lighting");
    ok(&mut e, "operandi.shot.add code:PS100 frames:1");
    ok(
        &mut e,
        "operandi.shot.set shot:PS100 group:Material passes:{Oak|Walnut}",
    );
    ok(
        &mut e,
        "operandi.shot.set shot:PS100 group:Lighting passes:{Studio|Daylight}",
    );
    let runs = shot_render::runs(&e.scene, None, true).unwrap();
    let names: Vec<&str> = runs.iter().map(|r| r.label.as_str()).collect();
    assert_eq!(
        names,
        [
            "PS100_Oak_Studio",
            "PS100_Oak_Daylight",
            "PS100_Walnut_Studio",
            "PS100_Walnut_Daylight"
        ]
    );
    ok(
        &mut e,
        "operandi.shot.skip shot:PS100 combo:{Walnut|Daylight}",
    );
    assert_eq!(shot_render::runs(&e.scene, None, true).unwrap().len(), 3);
    ok(
        &mut e,
        "operandi.shot.set shot:PS100 column:client value:ACME",
    );
    ok(
        &mut e,
        "operandi.shot.template template:{{client}-{code}-{lighting}-{material}-v001}",
    );
    let runs = shot_render::runs(&e.scene, None, true).unwrap();
    assert_eq!(runs[0].label, "ACME-PS100-Studio-Oak-v001");
    assert_eq!(runs[0].frames.as_deref(), Some(&[1][..]));
    // A template that names two renders alike is refused.
    ok(&mut e, "operandi.shot.template template:{{code}}");
    assert!(
        shot_render::runs(&e.scene, None, true)
            .unwrap_err()
            .contains("Two renders")
    );
    ok(&mut e, "operandi.shot.set shot:PS100 render:false");
    assert!(shot_render::runs(&e.scene, None, true).unwrap().is_empty());
    assert!(fails(&mut e, "operandi.shot.render").contains("Nothing to render"));
}

#[test]
fn csv_lists_use_a_bar_so_comma_rows_split_right() {
    let (mut e, _, g) = materials();
    let text = "code,name,frames,Material,client,note\n\
                SH010,Chair reveal,1-120,Oak,ACME,\"Slow push-in, low\"\n\
                PS100,Catalogue,1,Oak|Cherry,ACME,\n";
    let report = shot_csv::import(&mut e, text, false, true).unwrap();
    assert!(report.contains("Would add 2"), "{report}");
    assert!(report.contains("Cherry"), "{report}");
    assert!(e.scene.shots.shots.is_empty(), "a dry run changes nothing");
    shot_csv::import(&mut e, text, true, false).unwrap();
    let ps = e.scene.shots.shot(shot_id(&e, "PS100")).unwrap();
    assert_eq!(ps.passes[&g].len(), 2);
    assert_eq!(ps.extra["client"], "ACME");
    let sh = e.scene.shots.shot(shot_id(&e, "SH010")).unwrap();
    assert_eq!(sh.note, "Slow push-in, low");
    // A second import updates rows by code instead of adding them.
    shot_csv::import(&mut e, "code;status\nSH010;approved\n", false, false).unwrap();
    assert_eq!(codes(&e), ["SH010", "PS100"]);
    let sh = e.scene.shots.shot(shot_id(&e, "SH010")).unwrap();
    assert_eq!(
        (sh.status.as_str(), sh.name.as_str()),
        ("approved", "Chair reveal")
    );
    // Export and import again, both separators: the same list.
    for semicolon in [false, true] {
        let out = shot_csv::export(&e.scene, semicolon);
        assert!(out.contains("Oak|Cherry"), "{out}");
        let before = e.scene.shots.clone();
        shot_csv::import(&mut e, &out, false, false).unwrap();
        assert_eq!(e.scene.shots, before);
    }
    // One undo step per import; the unchanged round trips record none.
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.shots.shot(shot_id(&e, "SH010")).unwrap().status, "");
}

#[test]
fn csv_group_columns_can_make_a_pass_group() {
    let mut e = Editor::default();
    let text = "code,group:Lighting\nSH010,Studio|Night\n";
    assert!(
        shot_csv::import(&mut e, text, false, false)
            .unwrap()
            .contains("not found")
    );
    let mut e = Editor::default();
    shot_csv::import(&mut e, text, true, false).unwrap();
    let g = e
        .scene
        .render_passes
        .groups
        .iter()
        .find(|g| g.name == "Lighting")
        .unwrap();
    assert_eq!(g.passes.len(), 2);
    assert_eq!(e.scene.shots.groups, [g.id]);
}

#[test]
fn shots_save_and_reopen_at_version_183() {
    let (mut e, _, _) = materials();
    ok(&mut e, "operandi.shot.add code:SH010 note:{Check DOF}");
    ok(
        &mut e,
        "operandi.shot.set shot:SH010 group:Material passes:Oak",
    );
    ok(&mut e, "operandi.shot.enter shot:SH010");
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"].as_u64(), Some(183));
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(back.shots, e.scene.shots);
    let mut old = doc.clone();
    old["version"] = 181.into();
    assert!(persistence::decode(&serde_json::to_vec(&old).unwrap()).is_err());
    let plain = Editor::default();
    let v: serde_json::Value =
        serde_json::from_slice(&persistence::encode(&plain.scene).unwrap()).unwrap();
    assert!(v["version"].as_u64().unwrap() < 182);
}

#[test]
fn deleting_the_entered_shot_leaves_it_first() {
    let mut e = Editor::default();
    let (start, end) = (e.scene.time.start, e.scene.time.end);
    ok(&mut e, "operandi.shot.add code:SH010 frames:5-6");
    ok(&mut e, "operandi.shot.enter shot:SH010");
    ok(&mut e, "operandi.shot.delete shot:SH010");
    assert!(e.scene.shots.active.is_none());
    assert_eq!((e.scene.time.start, e.scene.time.end), (start, end));
}

/// A robot (keys at frames 0 and 24) with the actions Walk (x 0 to 24) and
/// Wave (x 100 to 124), Walk playing: the editor, its item, actor, actions.
fn robot() -> (Editor, u64, u64, [u64; 2]) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let id = e.scene.active().unwrap().id;
    let actor = e.new_actor("Robot", &[id], &[]).unwrap();
    let mut actions = [0; 2];
    for (slot, (name, from)) in actions.iter_mut().zip([("Walk", 0), ("Wave", 100)]) {
        *slot = e.new_action(name, false).unwrap();
        for frame in [0, 24] {
            key(&mut e, id, frame, from + frame);
        }
    }
    ok(
        &mut e,
        &format!("operandi.action.activate action:{}", actions[0]),
    );
    ok(&mut e, "operandi.time.set frame:0");
    (e, id, actor, actions)
}

fn key(e: &mut Editor, id: u64, frame: i64, value: i64) {
    ok(e, &format!("operandi.time.set frame:{frame}"));
    set_x(e, id, value as f64);
    ok(e, &format!("operandi.key.set channels:{id}:pos.X"));
}

fn set_x(e: &mut Editor, item: u64, value: f64) {
    let mut transform = e.scene.item(item).unwrap().transform.clone();
    transform.translation.x = value;
    e.dispatch(Command::ItemTransform { item, transform })
        .unwrap();
}

fn plays(e: &Editor, actor: u64) -> Option<u64> {
    e.scene.animation.actors.actor(actor).unwrap().active
}

fn reopened(e: &Editor) -> Scene {
    persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap()
}

/// What each action holds, to see that shots never write into one.
fn held(e: &Editor) -> Vec<operandi_core::anim::actors::Action> {
    let list = &e.scene.animation.actors.list;
    list.iter().flat_map(|a| a.actions.clone()).collect()
}

#[test]
fn a_shot_plays_its_action_and_leaving_brings_the_old_one_back() {
    let (mut e, id, actor, [walk, wave]) = robot();
    let before = held(&e);
    ok(&mut e, "operandi.shot.add code:SH010 frames:0-24");
    ok(
        &mut e,
        "operandi.shot.set shot:SH010 actor:Robot action:Wave",
    );
    assert_eq!(e.scene.shots.actors, [actor], "picking shows the column");
    ok(&mut e, "operandi.shot.add code:SH020");
    ok(
        &mut e,
        "operandi.shot.set shot:SH020 actor:Robot action:none",
    );
    ok(&mut e, "operandi.shot.add code:SH030");
    let steps = e.history.undo.len();
    let unentered = e.scene.clone();
    ok(&mut e, "operandi.shot.enter shot:SH010");
    assert_eq!(plays(&e, actor), Some(wave));
    near(x(&e, id), 100.);
    assert_eq!(e.history.undo.len(), steps + 1);
    ok(&mut e, "operandi.shot.enter shot:SH020");
    assert_eq!(plays(&e, actor), None);
    // A shot that picks nothing plays what played before the first shot.
    ok(&mut e, "operandi.shot.enter shot:SH010");
    ok(&mut e, "operandi.shot.enter shot:SH030");
    assert_eq!(plays(&e, actor), Some(walk));
    ok(&mut e, "operandi.shot.enter shot:SH010");
    ok(&mut e, "operandi.shot.leave");
    assert_eq!(plays(&e, actor), Some(walk));
    near(x(&e, id), 0.);
    assert_eq!(held(&e), before, "the shots wrote into no action");
    for _ in 0..6 {
        e.dispatch(Command::Undo).unwrap();
    }
    assert_eq!(e.scene.shots, unentered.shots);
    assert_eq!(e.scene.animation, unentered.animation);
    // A hidden column's pick doesn't count.
    ok(&mut e, "operandi.shot.hideActor actor:Robot");
    ok(&mut e, "operandi.shot.enter shot:SH010");
    assert_eq!(plays(&e, actor), Some(walk));
}

#[test]
fn unkeyed_edits_are_kept_in_the_action_they_were_made_in() {
    let (mut e, id, _, [walk, wave]) = robot();
    ok(&mut e, "operandi.shot.add code:SH010 frames:30-40");
    ok(
        &mut e,
        "operandi.shot.set shot:SH010 actor:Robot action:Wave",
    );
    ok(&mut e, "operandi.time.set frame:12");
    set_x(&mut e, id, 50.);
    ok(&mut e, "operandi.shot.enter shot:SH010");
    // Frame 30 now, past the last key.
    near(x(&e, id), 124.);
    ok(&mut e, "operandi.shot.enter shot:SH010");
    ok(&mut e, "operandi.shot.leave");
    let keys = |action| {
        let actors = &e.scene.animation.actors;
        let held = actors.find_action(action).unwrap().1.values.values();
        held.map(|h| h.curve().map_or(0, |c| c.keys.len()))
            .sum::<usize>()
    };
    assert_eq!((keys(walk), keys(wave)), (3, 2));
}

#[test]
fn a_pass_on_a_channel_of_an_action_keeps_its_value() {
    let (mut e, id, _, _) = robot();
    ok(
        &mut e,
        &format!("operandi.passGroup.create name:Place channels:{id}:pos.X"),
    );
    ok(&mut e, "operandi.pass.create name:Far");
    ok(
        &mut e,
        &format!("operandi.pass.setValue pass:Far channel:{id}:pos.X value:500"),
    );
    let actions = held(&e);
    ok(&mut e, "operandi.shot.add code:SH010 frames:10-20");
    ok(
        &mut e,
        "operandi.shot.set shot:SH010 actor:Robot action:Wave",
    );
    ok(&mut e, "operandi.pass.activate pass:Far");
    let passes = |e: &Editor| e.scene.render_passes.groups[0].passes.clone();
    let stored = passes(&e);
    ok(&mut e, "operandi.shot.enter shot:SH010");
    near(x(&e, id), 500.);
    assert_eq!(passes(&e), stored);
    ok(&mut e, "operandi.shot.leave");
    near(x(&e, id), 500.);
    assert_eq!(passes(&e), stored);
    assert_eq!(held(&e), actions);
}

#[test]
fn plain_values_survive_shots_and_passes() {
    let (mut e, id, actor, _) = robot();
    let still = e.new_action("Still", false).unwrap();
    set_x(&mut e, id, 7.);
    ok(
        &mut e,
        &format!("operandi.passGroup.create name:Place channels:{id}:pos.X"),
    );
    ok(&mut e, "operandi.pass.create name:Far");
    ok(
        &mut e,
        &format!("operandi.pass.setValue pass:Far channel:{id}:pos.X value:500"),
    );
    ok(&mut e, "operandi.shot.showGroup group:Place");
    ok(&mut e, "operandi.shot.add code:SH010");
    ok(
        &mut e,
        "operandi.shot.set shot:SH010 actor:Robot action:Wave group:Place passes:Far",
    );
    let actions = held(&e);
    ok(&mut e, "operandi.shot.enter shot:SH010");
    near(x(&e, id), 500.);
    ok(&mut e, "operandi.shot.leave");
    assert_eq!(plays(&e, actor), Some(still));
    assert_eq!(held(&e), actions);
}

#[test]
fn deleted_actions_and_actors_leave_the_shots() {
    let (mut e, _, actor, [walk, wave]) = robot();
    for code in ["SH010", "SH020"] {
        ok(&mut e, &format!("operandi.shot.add code:{code}"));
    }
    ok(
        &mut e,
        "operandi.shot.set shot:SH010 actor:Robot action:Wave",
    );
    ok(
        &mut e,
        "operandi.shot.set shot:SH020 actor:Robot action:Walk",
    );
    ok(&mut e, "operandi.shot.enter shot:SH010");
    ok(&mut e, &format!("operandi.action.delete action:{walk}"));
    let picks = |e: &Editor, code| {
        let sh = e.scene.shots.shot(shot_id(e, code)).unwrap();
        sh.actions.clone().into_iter().collect::<Vec<_>>()
    };
    assert_eq!(picks(&e, "SH010"), [(actor, Some(wave))]);
    assert_eq!(picks(&e, "SH020"), []);
    ok(&mut e, "operandi.shot.leave");
    assert_eq!(plays(&e, actor), None, "Walk is gone");
    ok(&mut e, "operandi.shot.enter shot:SH010");
    ok(&mut e, &format!("operandi.actor.delete actor:{actor}"));
    assert!(e.scene.shots.actors.is_empty());
    assert_eq!(picks(&e, "SH010"), []);
    ok(&mut e, "operandi.shot.leave");
}

#[test]
fn csv_carries_actions_both_ways() {
    let (mut e, _, actor, [walk, _]) = robot();
    // Names a cell can't tell apart go out as ids.
    let odd = e.new_action("None", false).unwrap();
    for (code, action) in [
        ("SH010", walk.to_string()),
        ("SH020", "none".into()),
        ("SH030", odd.to_string()),
        ("SH040", String::new()),
    ] {
        ok(&mut e, &format!("operandi.shot.add code:{code}"));
        ok(
            &mut e,
            &format!("operandi.shot.set shot:{code} actor:{actor} action:{{{action}}}"),
        );
    }
    for semicolon in [false, true] {
        let out = shot_csv::export(&e.scene, semicolon);
        assert!(
            out.lines().next().unwrap().ends_with("action:Robot"),
            "{out}"
        );
        assert!(out.contains("Walk"), "{out}");
        let before = e.scene.shots.clone();
        ok(&mut e, "operandi.shot.hideActor actor:Robot");
        for code in ["SH010", "SH020", "SH030"] {
            ok(
                &mut e,
                &format!("operandi.shot.set shot:{code} actor:Robot action:{{}}"),
            );
        }
        shot_csv::import(&mut e, &out, false, false).unwrap();
        assert_eq!(e.scene.shots.shots, before.shots);
        assert_eq!(e.scene.shots.actors, before.actors);
    }
    let text = "code,action:Robot,action:Dog\nSH010,Fly,Sit\n";
    let report = shot_csv::import(&mut e, text, true, false).unwrap();
    assert!(
        report.contains("not in the scene: actor Dog, action Robot Fly"),
        "{report}"
    );
    let sh = e.scene.shots.shot(shot_id(&e, "SH010")).unwrap();
    assert!(sh.actions.is_empty());
}

#[test]
fn an_actors_name_is_a_word_of_the_name_template() {
    let (mut e, ..) = robot();
    ok(&mut e, "operandi.shot.add code:SH010 frames:1");
    ok(
        &mut e,
        "operandi.shot.set shot:SH010 actor:Robot action:Wave",
    );
    ok(&mut e, "operandi.shot.template template:{{code}_{robot}}");
    let runs = shot_render::runs(&e.scene, None, true).unwrap();
    assert_eq!(runs[0].label, "SH010_Wave");
}

#[test]
fn picked_actions_save_with_their_own_file_version() {
    let (mut e, _, actor, [walk, wave]) = robot();
    ok(&mut e, "operandi.shot.add code:SH010");
    let version = |e: &Editor| {
        let doc: serde_json::Value =
            serde_json::from_slice(&persistence::encode(&e.scene).unwrap()).unwrap();
        doc["version"].as_u64().unwrap() as u32
    };
    let wanted = scene_features::version_of("shot_actions").unwrap();
    assert!(version(&e) < wanted, "a list without actions stays older");
    ok(
        &mut e,
        "operandi.shot.set shot:SH010 actor:Robot action:Wave",
    );
    ok(&mut e, "operandi.shot.enter shot:SH010");
    assert_eq!(version(&e), wanted);
    let back = reopened(&e);
    assert_eq!(back.shots, e.scene.shots);
    // Leaving still works after reopening.
    let mut e = Editor {
        scene: back,
        ..Editor::default()
    };
    assert_eq!(plays(&e, actor), Some(wave));
    ok(&mut e, "operandi.shot.leave");
    assert_eq!(plays(&e, actor), Some(walk));
}

#[test]
fn refused_picks_change_nothing() {
    let (mut e, ..) = robot();
    ok(&mut e, "operandi.shot.add code:SH010");
    let before = e.scene.clone();
    for (text, why) in [
        ("operandi.shot.set actor:Dog action:Sit", "No actor Dog"),
        (
            "operandi.shot.set actor:Robot action:Fly",
            "Robot has no action Fly",
        ),
        ("operandi.shot.set actor:Robot", "action is required"),
        ("operandi.shot.showActor actor:Dog", "No actor Dog"),
    ] {
        assert!(fails(&mut e, text).contains(why), "{text}");
        assert_eq!(e.scene, before);
    }
}
