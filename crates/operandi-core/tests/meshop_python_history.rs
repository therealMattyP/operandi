//! The Python Mesh Op's `history` header and scene reads, and the state
//! fingerprint inputs, without Python (meshop_python_history.rs). Running
//! scripts with history and state is tested in operandi-python
//! (meshop_history_tests.rs).
use operandi_core::meshop_python::{self as py, PYTHON_MESHOP};
use operandi_core::meshop_python_history::{self as h, ItemRef, Watched};
use operandi_core::{Command, Editor, command_line};
use serde_json::json;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} vs {b}");
}

const HEADER: &str = "# python
# channels:
#   size: distance = 0.5
# history: 1.0
# watch:
#   arm: item = \"Arm\"
#   other: item = 7
#   bend: channel = \"Arm:rot.Z\"
#   lift: channel = \"7:pos.Y\"
def run(mesh, channels):
    pass
";

#[test]
fn the_history_header_reads_seconds_and_watch_lines() {
    let (spec, issues) = h::spec(HEADER);
    assert!(issues.is_empty(), "{issues:?}");
    let spec = spec.unwrap();
    near(spec.seconds, 1.0);
    let got: Vec<(&str, &Watched, u32)> = spec
        .watch
        .iter()
        .map(|w| (w.name.as_str(), &w.what, w.line))
        .collect();
    assert_eq!(
        got,
        [
            ("arm", &Watched::Item(ItemRef::Name("Arm".into())), 6),
            ("other", &Watched::Item(ItemRef::Id(7)), 7),
            (
                "bend",
                &Watched::Channel(ItemRef::Name("Arm".into()), "rot.Z".into()),
                8
            ),
            ("lift", &Watched::Channel(ItemRef::Id(7), "pos.Y".into()), 9),
        ]
    );
    // The history line ends the channels block cleanly.
    let (channels, issues) = py::declared_channels(HEADER);
    assert!(issues.is_empty(), "{issues:?}");
    assert_eq!(channels.len(), 1);
    // No header: no history. A watch list alone looks back 0.5 s.
    assert!(h::spec("def run(mesh, channels):\n    pass\n").0.is_none());
    let (spec, _) = h::spec("# watch:\n#   a: item = 1\n");
    near(spec.unwrap().seconds, h::DEFAULT_SECONDS);
    // Out of range is clamped with a warning; bad lines are warnings.
    let (spec, issues) = h::spec(
        "# history: 9\n# watch:\n#   self: item = 1\n#   a: thing = 1\n#   b item\n#   a: item = 2\n#   a: item = 3\n",
    );
    near(spec.unwrap().seconds, h::MAX_SECONDS);
    let lines: Vec<Option<u32>> = issues.iter().map(|i| i.line).collect();
    assert_eq!(lines, [Some(1), Some(3), Some(4), Some(5), Some(7)]);
    assert!(issues.iter().all(|i| !i.is_error()));
    assert!(issues[1].message.contains("self"));
    // A channel named history is still a channel, not a header.
    let (channels, issues) = py::declared_channels("# channels:\n#   history: float = 2\n");
    assert!(issues.is_empty() && channels[0].name == "history");
}

#[test]
fn the_op_reads_time_with_history_or_state_only() {
    let def = operandi_core::meshop_types::op_def(PYTHON_MESHOP).unwrap();
    let uses = |code: &str| def.uses_time_with(&json!({ "code": code }));
    assert!(!uses("def run(mesh, channels):\n    pass\n"));
    assert!(uses("# history: 0.5\ndef run(mesh, channels):\n    pass\n"));
    assert!(uses(
        "# watch:\n#   a: item = 1\ndef run(m, c):\n    pass\n"
    ));
    assert!(uses("def run(m, c):\n    state['n'] = 1\n"));
    // Neither: no scene reads, as before.
    let e = Editor::default();
    assert!(h::scene_reads("def run(m, c):\n    pass\n", &e.scene, 1).is_empty());
}

/// A locator named Arm keyed from x = 0 at frame 0 to x = 1 at frame 10,
/// and a mesh item; (editor, arm, mesh).
fn keyed_arm() -> (Editor, u64, u64) {
    let mut e = Editor::default();
    ok(&mut e, "mesh.new");
    let mesh = e.scene.selection.item.unwrap();
    ok(&mut e, "operandi.skel.add position:0,0,0");
    let arm = e.scene.items.last().unwrap().id;
    e.scene.item_mut(arm).unwrap().name = "Arm".into();
    ok(&mut e, &format!("operandi.key.set channels:{arm}:pos.X"));
    ok(&mut e, "operandi.time.set frame:10");
    let mut t = e.scene.item(arm).unwrap().transform.clone();
    t.translation.x = 1.0;
    e.dispatch(Command::ItemTransform {
        item: arm,
        transform: t,
    })
    .unwrap();
    ok(&mut e, &format!("operandi.key.set channels:{arm}:pos.X"));
    (e, arm, mesh)
}

const WATCH_ARM: &str = "# history: 0.25
# watch:
#   arm: item = \"Arm\"
#   x: channel = \"Arm:pos.X\"
def run(mesh, channels):
    pass
";

#[test]
fn history_holds_a_keyed_items_poses_one_frame_apart() {
    let (mut e, arm, mesh) = keyed_arm();
    ok(&mut e, "operandi.time.set frame:5");
    let fps = e.scene.time.rate.as_f64();
    let reads = h::scene_reads(WATCH_ARM, &e.scene, mesh);
    let hist = h::history_json(WATCH_ARM, &reads).unwrap();
    let times: Vec<f64> = serde_json::from_value(hist["times"].clone()).unwrap();
    let steps = (0.25 * fps - 1e-9).ceil() as usize;
    assert_eq!(times.len(), steps + 1);
    near(*times.last().unwrap(), 5.0 / fps);
    for pair in times.windows(2) {
        near(pair[1] - pair[0], 1.0 / fps);
    }
    // The item's world x at each time is the keyed channel's value there,
    // and both follow the curve: smaller further back.
    let xs: Vec<f64> = serde_json::from_value(hist["watch"]["x"]["values"].clone()).unwrap();
    let mats = hist["watch"]["arm"]["matrices"].as_array().unwrap();
    assert_eq!((xs.len(), mats.len()), (times.len(), times.len()));
    for (x, m) in xs.iter().zip(mats) {
        near(m[12].as_f64().unwrap(), *x);
    }
    assert!(xs.windows(2).all(|p| p[0] <= p[1]), "{xs:?}");
    assert!(xs[0] < *xs.last().unwrap(), "{xs:?}");
    near(
        *xs.last().unwrap(),
        e.scene.item(arm).unwrap().transform.translation.x,
    );
    // This item's own matrices are there too.
    assert_eq!(hist["self"].as_array().unwrap().len(), times.len());
    // Editing a key changes what the op reads, so it runs again.
    ok(&mut e, "operandi.time.set frame:10");
    let mut t = e.scene.item(arm).unwrap().transform.clone();
    t.translation.x = 2.0;
    e.dispatch(Command::ItemTransform {
        item: arm,
        transform: t,
    })
    .unwrap();
    ok(&mut e, &format!("operandi.key.set channels:{arm}:pos.X"));
    ok(&mut e, "operandi.time.set frame:5");
    let after = h::scene_reads(WATCH_ARM, &e.scene, mesh);
    assert_ne!(after, reads);
}

#[test]
fn a_still_scene_repeats_now_for_every_frame() {
    let mut e = Editor::default();
    ok(&mut e, "mesh.new");
    let mesh = e.scene.selection.item.unwrap();
    ok(&mut e, "operandi.skel.add position:0.5,0,0");
    e.scene.items.last_mut().unwrap().name = "Arm".into();
    let reads = h::scene_reads(WATCH_ARM, &e.scene, mesh);
    let hist = h::history_json(WATCH_ARM, &reads).unwrap();
    let xs: Vec<f64> = serde_json::from_value(hist["watch"]["x"]["values"].clone()).unwrap();
    assert!(
        xs.len() > 1 && xs.iter().all(|&x| (x - 0.5).abs() < 1e-9),
        "{xs:?}"
    );
}

#[test]
fn an_unknown_or_doubled_name_is_an_error_naming_its_line() {
    let (mut e, _, mesh) = keyed_arm();
    let missing = "# watch:\n#   leg: item = \"Leg\"\ndef run(m, c):\n    pass\n";
    let reads = h::scene_reads(missing, &e.scene, mesh);
    let why = h::history_json(missing, &reads).unwrap_err();
    assert!(why.contains("line 2") && why.contains("Leg"), "{why}");
    let no_channel = "# watch:\n#   q: channel = \"Arm:bogus\"\ndef run(m, c):\n    pass\n";
    let reads = h::scene_reads(no_channel, &e.scene, mesh);
    let why = h::history_json(no_channel, &reads).unwrap_err();
    assert!(why.contains("line 2") && why.contains("bogus"), "{why}");
    ok(&mut e, "operandi.skel.add position:0,1,0");
    e.scene.items.last_mut().unwrap().name = "Arm".into();
    let reads = h::scene_reads(WATCH_ARM, &e.scene, mesh);
    let why = h::history_json(WATCH_ARM, &reads).unwrap_err();
    assert!(
        why.contains("line 3") && why.contains("more than one"),
        "{why}"
    );
}

#[test]
fn the_shared_window_samples_and_decodes_without_a_script() {
    use operandi_core::history_window::{self as w, Missing, Request, Sample};
    let (mut e, arm, mesh) = keyed_arm();
    ok(&mut e, "operandi.time.set frame:6");
    let watch = [
        Watched::Item(ItemRef::Id(arm)),
        Watched::Channel(ItemRef::Name("Arm".into()), "pos.X".into()),
        Watched::Item(ItemRef::Name("Nobody".into())),
    ];
    let request = Request {
        seconds: 0.1,
        watch: &watch,
    };
    let reads = w::reads(&e.scene, mesh, Some(&request));
    let s = w::decode(&reads, watch.len()).unwrap();
    assert_eq!(s.item, mesh);
    assert_eq!(s.frame_ticks, e.scene.time.rate.frame_duration().0);
    assert!(s.times.len() >= 2);
    assert_eq!(s.own.len(), s.times.len());
    let (Ok(Sample::Item(ms)), Ok(Sample::Channel(xs))) = (&s.watched[0], &s.watched[1]) else {
        panic!("{:?}", s.watched)
    };
    for (m, x) in ms.iter().zip(xs) {
        near(m[12], *x);
    }
    assert_eq!(s.watched[2], Err(Missing::NoItem));
    // Without a request only the head: enough to keep state.
    let head = w::reads(&e.scene, mesh, None);
    assert_eq!(head.len(), 4);
    assert_eq!(w::op_frame(&head), (mesh, s.frame_ticks));
    assert!(w::decode(&head[..2], 0).is_err());
}
