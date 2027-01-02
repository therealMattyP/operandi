//! `help_point` and `lesson` (mcp_help.rs): an AI points at a button, hands
//! over a lesson and reads how far the person got. A lesson from outside is
//! refused, with a reason its writer can use, before any of it runs.
use super::mcp_pointer_tests::{SIZE, call, call_later};
use crate::tests::{box_app, draw, key};
use crate::*;
use serde_json::{Value, json};

const LESSONS: &str = include_str!("../../assets/lessons/bevel.json");

fn app() -> (Operandi, Context) {
    let mut a = box_app();
    a.native_panels = true;
    a.execute("operandi.panel.show kind:{Tips}");
    (a, Context::default())
}

/// A lesson as an AI would write it: the one that ships, renamed.
fn lesson() -> Value {
    let mut lesson: Value = serde_json::from_str(LESSONS).unwrap();
    lesson["title"] = json!("Raise the top");
    lesson
}

fn play(a: &mut Operandi, lesson: Value) -> std::result::Result<Value, String> {
    call(a, "lesson", json!({"action": "play", "lesson": lesson}))
}

fn status(a: &mut Operandi) -> Value {
    call(a, "lesson", json!({"action": "status"})).unwrap()
}

#[test]
fn it_points_at_a_button_and_says_where_it_is() {
    let (mut a, ctx) = app();
    a.execute("Polygons");
    a.execute("Bevel");
    let point = |a: &mut Operandi, command: &str| {
        call_later(a, &ctx, "help_point", json!({ "command": command }))
    };
    let found = point(&mut a, "Edge Bevel").unwrap();
    assert_eq!(found["ringed"], true, "{found}");
    assert_eq!(found["tool_bar_tab"], "Edge", "{found}");
    assert!(a.editor.session.has_active_task(), "the open tool stays");
    let found = point(&mut a, "operandi.help.tips").unwrap();
    assert_eq!(found["ringed"], false);
    let said = found["said"].as_str().unwrap();
    assert!(said.contains("Help > Tips"), "{said}");
    a.camera.view = View::Perspective;
    let mut mark = |args: Value| call_later(&mut a, &ctx, "help_point", args);
    let found = mark(json!({"mark": {"handle": "Inset"}})).unwrap();
    assert_eq!(found["marked"], true, "{found}");
    let no = mark(json!({"mark": {"handle": "Lever"}})).unwrap_err();
    assert!(no.contains("Inset"), "it says which there are: {no}");
    let no = mark(json!({"mark": {"polygon": 0}, "command": "Bevel"})).unwrap_err();
    assert!(no.contains("3D View"), "{no}");
    let no = mark(json!({"mark": {"colour": 1}})).unwrap_err();
    assert!(no.contains("doesn't read"), "{no}");
    let no = point(&mut a, "Brew Coffee").unwrap_err();
    assert!(no.contains("isn't a command"), "{no}");
    let _ = draw(&mut a, &ctx, SIZE, vec![key(Key::F12)]);
    assert!(!a.show_where_on());
}

#[test]
fn a_lesson_handed_over_plays_and_says_how_far_it_got() {
    let (mut a, ctx) = app();
    let own = a.editor.scene.clone();
    assert_eq!(status(&mut a), json!({"playing": false, "last": null}));
    let started = play(&mut a, lesson()).unwrap();
    assert_eq!(started["written_by_ai"], true);
    assert_eq!(
        (
            &started["steps_done"],
            started["steps"].as_array().unwrap().len()
        ),
        (&json!(0), 5)
    );
    let lacks = started["not_so_yet"].as_str().unwrap();
    assert!(lacks.contains("not Polygons"), "{lacks}");
    let _ = draw(&mut a, &ctx, SIZE, vec![]);
    a.execute("Polygons");
    a.execute("Select All");
    let _ = draw(&mut a, &ctx, SIZE, vec![]);
    let now = status(&mut a);
    assert_eq!(now["steps_done"], 1, "{now}");
    let step = &now["step"];
    assert_eq!(
        (&step["number"], &step["at"]),
        (&json!(2), &json!("3D View"))
    );
    assert!(step["text"].as_str().unwrap().contains("top"), "{now}");
    assert!(!step["why"].as_str().unwrap().is_empty(), "{now}");
    let first = now["steps"][0].as_str().unwrap();
    assert!(!first.contains("{key:"), "their own key: {first}");
    assert!(
        now["hint"].as_str().unwrap().contains("only the top"),
        "{now}"
    );
    // One somebody is in the middle of isn't taken away.
    let no = play(&mut a, lesson()).unwrap_err();
    assert!(no.contains("step 2 of 5"), "{no}");
    call(&mut a, "lesson", json!({"action": "stop"})).unwrap();
    let last = &status(&mut a)["last"];
    assert_eq!(
        (&last["steps_done"], &last["finished"]),
        (&json!(1), &json!(false))
    );
    assert!(a.editor.scene == own, "the person's scene is as it was");
    assert_eq!(a.scenes.tabs.len(), 1);
    let own = call(
        &mut a,
        "lesson",
        json!({"action": "play", "about": "Bevel"}),
    )
    .unwrap();
    assert_eq!(own["written_by_ai"], false);
}

#[test]
fn a_lesson_that_reaches_past_the_scene_is_refused_before_it_runs() {
    let (mut a, _) = app();
    let cases = [
        ("scene.closeAll", "does more"),
        ("operandi.python.run code:{1}", "does more"),
        ("cmds.batch c1:{scene.closeAll}", "does more"),
        ("scene.saveAs filename:{x.opscene}", "does more"),
        ("macro.runFile filename:{x}", "names a file"),
        ("operandi.clip.replace filename:{x.png}", "names a file"),
        ("poly.pcrCommand {scene.closeAll}", "something else"),
        ("item.name ../x", "names a file"),
        ("Brew Coffee", "isn't a command"),
    ];
    for (line, why) in cases {
        for (part, of) in [("scene", None), ("show", Some(1))] {
            let mut bad = lesson();
            match of {
                Some(step) => bad["steps"][step][part][0] = json!(line),
                None => bad[part][0] = json!(line),
            }
            let said = play(&mut a, bad).unwrap_err();
            assert!(said.contains(line) && said.contains(why), "{line}: {said}");
            assert_eq!(a.scenes.tabs.len(), 1, "nothing ran");
        }
    }
}

#[test]
fn a_lesson_that_is_badly_written_says_what_to_mend() {
    let (mut a, _) = app();
    type Change = fn(&mut Value);
    let cases: [(Change, &str); 9] = [
        (|l| l["steps"] = json!([]), "0 steps"),
        (|l| l["colour"] = json!("red"), "unknown field"),
        (|l| l["title"] = json!("a\nb"), "line break"),
        (|l| l["goal"] = json!("x".repeat(401)), "longer than 400"),
        (
            |l| l["steps"][0]["text"] = json!("{key:Nope}"),
            "{key:Nope}",
        ),
        (|l| l["steps"][0]["at"] = json!("Nope"), "isn't a command"),
        (|l| l["steps"][4]["short"] = Value::Null, "short line"),
        (|l| l["steps"][2]["show"] = json!(["Extrude"]), "step 3"),
        (
            |l| l["scene"] = json!(["Cube Unit", "item.name"]),
            "item.name",
        ),
    ];
    for (change, why) in cases {
        let mut bad = lesson();
        change(&mut bad);
        let said = play(&mut a, bad).unwrap_err();
        assert!(said.contains(why), "{why}: {said}");
        assert_eq!(a.scenes.tabs.len(), 1, "{why}: its scene closed again");
        assert_eq!(status(&mut a)["playing"], false);
    }
}
