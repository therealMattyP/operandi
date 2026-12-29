//! `operandi.action.query`: a kit reads the keys and values of an action
//! that isn't playing. What it answers is what the action shows once it
//! plays, and asking changes nothing.
use operandi_core::*;
use serde_json::Value;

fn run(e: &mut Editor, text: &str) -> Result<Option<String>> {
    command_line::run_line(e, text).expect("a headless command line")
}

fn ok(e: &mut Editor, text: &str) -> Option<String> {
    run(e, text).unwrap_or_else(|err| panic!("{text}: {err}"))
}

fn ask(e: &mut Editor, text: &str) -> Value {
    let answer = ok(e, text).expect("a query answers");
    serde_json::from_str(&answer).unwrap()
}

fn set_x(e: &mut Editor, item: u64, value: f64) {
    let mut transform = e.scene.item(item).unwrap().transform.clone();
    transform.translation.x = value;
    e.dispatch(Command::ItemTransform { item, transform })
        .unwrap();
}

fn key(e: &mut Editor, item: u64, frame: i64, value: f64) {
    ok(e, &format!("operandi.time.set frame:{frame}"));
    set_x(e, item, value);
    ok(e, &format!("operandi.key.set channels:{item}:pos.X"));
}

/// Position X of one item: setup 5, keys 5 to 9 outside every action, Walk
/// with keys 0, 30, 24 and Still, a plain 7. Nothing plays.
struct Rig {
    e: Editor,
    item: u64,
    walk: u64,
    still: u64,
}

fn rig() -> Rig {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    let item = e.scene.items[0].id;
    e.scene.selection.mode = Mode::Item;
    key(&mut e, item, 0, 5.);
    key(&mut e, item, 24, 9.);
    e.new_actor("Robot", &[item], &[]).unwrap();
    let walk = e.new_action("Walk", false).unwrap();
    for (frame, value) in [(0, 0.), (12, 30.), (24, 24.)] {
        key(&mut e, item, frame, value);
    }
    let still = e.new_action("Still", false).unwrap();
    key(&mut e, item, 0, 7.);
    ok(
        &mut e,
        &format!("operandi.key.removeAnimation channels:{item}:pos.X"),
    );
    ok(&mut e, "operandi.action.activate action:none");
    Rig {
        e,
        item,
        walk,
        still,
    }
}

#[test]
fn a_resting_action_answers_what_it_shows_when_it_plays() {
    let Rig {
        mut e, walk, item, ..
    } = rig();
    for kind in ["curve", "linear", "stepped"] {
        ok(
            &mut e,
            &format!("operandi.action.interpolation action:{walk} type:{kind}"),
        );
        let before = e.scene.clone();
        let steps = e.history.undo.len();
        let asked = format!("operandi.action.query action:{walk} frames:0,5,12,18.5,24,30");
        let resting = ask(&mut e, &asked);
        assert_eq!(e.scene, before);
        assert_eq!(e.history.undo.len(), steps);
        assert_eq!(
            (&resting["active"], &resting["name"]),
            (&false.into(), &"Walk".into())
        );
        assert_eq!(resting["interpolation"], kind);
        assert_eq!(resting["keyRange"], serde_json::json!([0., 24.]));
        ok(&mut e, &format!("operandi.action.activate action:{walk}"));
        let playing = ask(
            &mut e,
            &format!("operandi.anim.query item:{item} frames:0,5,12,18.5,24,30"),
        );
        let (was, now) = (&resting["channels"][0], &playing["channels"][0]);
        assert_eq!(was["from"], "action");
        for field in [
            "channel", "rest", "stepped", "pre", "post", "cycle", "keys", "values",
        ] {
            assert_eq!(was[field], now[field], "{kind} {field}");
        }
        assert_eq!(was["keys"].as_array().unwrap().len(), 3);
        // The same answer while it plays.
        let mut again = ask(&mut e, &asked);
        assert_eq!(again["active"], true);
        again["active"] = false.into();
        assert_eq!(again, resting);
        ok(&mut e, "operandi.action.activate action:none");
    }
}

#[test]
fn a_value_without_keys_and_the_scene_level_answer_too() {
    let Rig {
        mut e,
        walk,
        still,
        item,
    } = rig();
    let q = ask(
        &mut e,
        &format!("operandi.action.query action:{still} frames:0,24"),
    );
    let row = &q["channels"][0];
    assert_eq!(q["keyRange"], Value::Null);
    assert_eq!(
        (&row["from"], &row["value"]),
        (&"action".into(), &7.0.into())
    );
    assert_eq!(row["rest"], 5.);
    assert_eq!(row["values"], serde_json::json!({"0": 7., "24": 7.}));
    // The keys outside every action, hidden by Walk or not.
    let outside = |e: &mut Editor| ask(e, "operandi.action.query action:none frames:0,24");
    let shown = outside(&mut e);
    assert_eq!(shown["active"], true);
    assert_eq!(shown["channels"][0]["from"], "scene");
    assert_eq!(
        shown["channels"][0]["values"],
        serde_json::json!({"0": 5., "24": 9.})
    );
    ok(&mut e, &format!("operandi.action.activate action:{walk}"));
    let hidden = outside(&mut e);
    assert_eq!(hidden["active"], false);
    assert_eq!(hidden["channels"], shown["channels"]);
    // The default is what plays.
    assert_eq!(ask(&mut e, "operandi.action.query")["id"], walk);
    // A named channel the action doesn't hold shows what comes through.
    let q = ask(
        &mut e,
        &format!("operandi.action.query channels:{item}:pos.Y,{item}:pos.X frames:12"),
    );
    let rows = q["channels"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    let y = rows.iter().find(|r| r["from"] == "setup").unwrap();
    assert_eq!(
        (&y["value"], &y["keys"]),
        (&0.0.into(), &serde_json::json!([]))
    );
    let empty = e.new_action("Empty", false).unwrap();
    let q = ask(
        &mut e,
        &format!("operandi.action.query action:{empty} channels:{item}:pos.X frames:24"),
    );
    assert_eq!(q["channels"][0]["from"], "scene");
    assert_eq!(q["channels"][0]["values"]["24"], 9.);
    assert!(
        ask(&mut e, "operandi.action.query")["channels"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

/// Walk with an additive layer that adds 1 at frame 0 and 3 at 24.
#[test]
fn layers_are_in_the_values_and_can_be_asked_for_alone() {
    let Rig {
        mut e, walk, item, ..
    } = rig();
    ok(&mut e, &format!("operandi.action.activate action:{walk}"));
    ok(&mut e, "operandi.actionLayer.new type:additive");
    let layer = e.scene.action_or_active(None).unwrap().1.layers[0].id;
    key(&mut e, item, 0, 1.);
    key(&mut e, item, 24, 27.);
    let frames = "frames:0,12,24";
    let playing = ask(&mut e, &format!("operandi.anim.query item:{item} {frames}"));
    ok(&mut e, "operandi.action.activate action:none");
    let asked = format!("operandi.action.query action:{walk} {frames}");
    let resting = ask(&mut e, &asked);
    let row = &resting["channels"][0];
    assert_eq!(resting["layer"], layer);
    assert_eq!(row["from"], "layer");
    for field in ["rest", "keys", "values"] {
        assert_eq!(row[field], playing["channels"][0][field], "{field}");
    }
    assert_eq!(row["values"]["24"], 27.);
    // The action alone, and the layer's share alone.
    let own = ask(&mut e, &format!("{asked} layer:none"));
    assert_eq!(own["layer"], Value::Null);
    let row = &own["channels"][0];
    assert_eq!(row["from"], "action");
    assert_eq!(row["keys"].as_array().unwrap().len(), 3);
    assert_eq!(row["values"]["24"], 24.);
    let share = ask(
        &mut e,
        &format!("{asked} layer:{layer} channels:{item}:pos.X,{item}:pos.Y"),
    );
    let rows = share["channels"].as_array().unwrap();
    let x = rows.iter().find(|r| r["from"] == "layer").unwrap();
    assert_eq!(
        (&x["values"]["0"], &x["values"]["24"]),
        (&1.0.into(), &3.0.into())
    );
    let y = rows.iter().find(|r| r["from"] == "none").unwrap();
    assert_eq!(y["values"], serde_json::json!({}));
}

/// An override layer puts a channel the action doesn't hold at its setup
/// value (AL-04), and hides the keys outside every action.
#[test]
fn an_override_layer_answers_for_what_it_hides() {
    let Rig { mut e, item, .. } = rig();
    let empty = e.new_action("Empty", false).unwrap();
    ok(&mut e, "operandi.actionLayer.new type:override");
    let playing = ask(
        &mut e,
        &format!("operandi.anim.query item:{item} frames:24"),
    );
    let asked = format!("operandi.action.query action:{empty} frames:24");
    let outside = "operandi.action.query action:none frames:24";
    for active in [empty.to_string(), "none".into()] {
        ok(&mut e, &format!("operandi.action.activate action:{active}"));
        let q = ask(&mut e, &asked);
        assert_eq!(q["channels"][0]["values"]["24"], 5.);
        assert_eq!(q["channels"][0]["values"], playing["channels"][0]["values"]);
        assert_eq!(ask(&mut e, outside)["channels"][0]["values"]["24"], 9.);
    }
}

#[test]
fn a_wrong_question_says_why() {
    let Rig { mut e, walk, .. } = rig();
    e.scene.new_mesh().unwrap();
    let other = e.scene.items[1].id;
    for (text, why) in [
        (
            "operandi.action.query action:999".to_owned(),
            "No action 999",
        ),
        ("operandi.action.query".into(), "no active action"),
        (
            format!("operandi.action.query action:{walk} channels:{other}:pos.X"),
            "is no channel of Robot",
        ),
        (
            format!("operandi.action.query action:{walk} frames:1,x"),
            "frames is a list of numbers",
        ),
        (
            format!("operandi.action.query action:{walk} layer:999"),
            "Walk has no layer 999",
        ),
    ] {
        let err = run(&mut e, &text).expect_err(&text);
        assert!(err.contains(why), "{text}: {err}");
    }
}
