//! `[[tool]]` with `events`: a kit's tool that hears presses, drags and keys.
//! The kits here are Rust functions; a real one's Python is tested with the
//! interpreter.
use operandi_core::command_line::run_line;
use operandi_core::kit_tool_background::{Background, Progress};
use operandi_core::kit_tool_events::{EventAnswer, EventCall, EventRunner};
use operandi_core::kit_tools::{self, KitTool, KitTools, Runners};
use operandi_core::kits::kit_contract::KitContract;
use operandi_core::{Command, Editor, Mode, Tool};
use operandi_kit_api::mesh_packet::{Label, MAIN, Packet, Writer, domain, stream};
use operandi_kit_api::tool_event::{EventKind, ToolEvent};
use serde_json::{Value, json};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Longer than any thread here needs, for a test that would hang.
const PATIENCE: Duration = Duration::from_secs(20);

fn manifest(tool: &str) -> String {
    format!(
        r#"
[kit]
id = "events"
name = "Test Kit"
version = "1.0.0"
api_version = 4
licence = "MIT"
[[tool]]
id = "place"
label = "Loom Place"
{tool}
[[tool.field]]
key = "height"
kind = "distance"
default = 0.0
"#
    )
}

const PLACE: &str = "events = \"place\"\nkeys = [\"backspace\"]";

struct Kit {
    _tools: KitTools,
    tool: KitTool,
}

/// Every test has a kit of its own: they run at the same time.
fn kit(id: &str, tool: &str, event: Box<EventRunner>) -> Kit {
    register(id, tool, event, false, false)
}

fn register(
    id: &str,
    tool: &str,
    event: Box<EventRunner>,
    edits_channels: bool,
    in_background: bool,
) -> Kit {
    let text = manifest(tool).replace("id = \"events\"", &format!("id = \"{id}\""));
    let contract = KitContract::parse(&text).unwrap();
    let runners = Runners {
        evaluate: Box::new(|_| panic!("an event tool makes no mesh from values")),
        event,
        edits_channels,
    };
    let tools = KitTools::register_all(&contract.kit, &contract.tools, runners, in_background);
    let tool = kit_tools::named(&format!("kit.{id}.place")).expect("just registered");
    Kit {
        _tools: tools,
        tool,
    }
}

fn answer(step: Value, meshes: Vec<u8>) -> Result<EventAnswer, String> {
    Ok(EventAnswer {
        step: serde_json::from_value(step).map_err(|e| e.to_string())?,
        bytes: Box::new(meshes),
    })
}

/// A press adds a locator, a drag moves it, Backspace takes the last one
/// back. The state is the list of points.
fn place(call: &EventCall) -> Result<EventAnswer, String> {
    assert_eq!(call.callback, "place");
    let mut points = call.last.state.as_array().cloned().unwrap_or_default();
    let at = call.event.position.map(|p| json!(p));
    match call.event.kind {
        EventKind::Press => points.push(at.ok_or("click on something")?),
        EventKind::Drag => *points.last_mut().unwrap() = at.ok_or("lost it")?,
        EventKind::Key => drop(points.pop()),
        EventKind::Release => return answer(json!({}), Vec::new()),
        EventKind::Start | EventKind::Values | EventKind::Move => {}
    }
    let height = call.values["height"].as_f64().unwrap();
    let plan: Vec<Value> = points
        .iter()
        .enumerate()
        .map(|(n, p)| {
            let y = p[1].as_f64().unwrap() + height;
            json!({
                "kind": "item", "key": format!("p{n}"), "type": "locator",
                "name": format!("Pin {n}"), "position": [p[0], y, p[2]],
            })
        })
        .collect();
    answer(json!({"plan": plan, "state": points}), Vec::new())
}

fn at(kind: EventKind, x: f64) -> ToolEvent {
    ToolEvent {
        position: Some([x, 0., 0.]),
        ..ToolEvent::new(kind)
    }
}

fn click(e: &mut Editor, x: f64) -> Result<(), String> {
    e.kit_event(at(EventKind::Press, x))?;
    e.kit_event(at(EventKind::Release, x))
}

fn backspace() -> ToolEvent {
    ToolEvent {
        key: Some("backspace".into()),
        ..ToolEvent::new(EventKind::Key)
    }
}

/// The pins in the scene: id, x and y.
fn pins(e: &Editor) -> Vec<(u64, f64, f64)> {
    let pins = e.scene.items.iter().filter(|i| i.name.starts_with("Pin "));
    pins.map(|i| {
        let at = i.transform.translation;
        (i.id, at.x, at.y)
    })
    .collect()
}

fn xs(e: &Editor) -> Vec<f64> {
    pins(e).iter().map(|p| p.1).collect()
}

fn set_height(e: &mut Editor, height: f64) -> Result<(), String> {
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.kit.insert("height".into(), json!(height));
    e.dispatch(Command::Preview(p))
}

fn start(e: &mut Editor, kit: &Kit) {
    e.dispatch(Command::Activate(Tool::Kit(kit.tool))).unwrap();
}

#[test]
fn a_press_and_its_drag_are_one_step_and_the_whole_use_another() {
    let kit = kit("steps", PLACE, Box::new(place));
    let mut e = Editor::default();
    let before = e.scene.clone();
    start(&mut e, &kit);
    click(&mut e, 1.).unwrap();
    let first = pins(&e)[0].0;
    e.kit_event(at(EventKind::Press, 2.)).unwrap();
    e.kit_event(at(EventKind::Drag, 3.)).unwrap();
    e.kit_event(at(EventKind::Drag, 4.)).unwrap();
    e.kit_event(at(EventKind::Release, 4.)).unwrap();
    assert_eq!(xs(&e), [1., 4.]);
    assert_eq!(pins(&e)[0].0, first, "items keep their ids");

    e.dispatch(Command::Undo).unwrap();
    assert_eq!(xs(&e), [1.], "the press went with its drag");
    // The kit is back at one point too.
    click(&mut e, 7.).unwrap();
    assert_eq!(xs(&e), [1., 7.]);
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(xs(&e), [1., 7.]);
    assert!(e.live_event_tool().is_some(), "undo left the tool on");

    e.dispatch(Command::Drop).unwrap();
    assert!(e.session.live.is_none());
    assert_eq!(e.history.undo.last().unwrap().label, "Loom Place");
    assert_eq!(xs(&e), [1., 7.]);
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.items == before.items);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(xs(&e), [1., 7.]);
}

#[test]
fn values_and_keys_ask_the_kit_again() {
    let kit = kit("values", PLACE, Box::new(place));
    let mut e = Editor::default();
    start(&mut e, &kit);
    click(&mut e, 1.).unwrap();
    click(&mut e, 2.).unwrap();
    set_height(&mut e, 5.).unwrap();
    assert!(pins(&e).iter().all(|p| p.2 == 5.));
    e.dispatch(Command::Undo).unwrap();
    assert!(pins(&e).iter().all(|p| p.2 == 0.), "one step of its own");
    assert_eq!(xs(&e), [1., 2.]);
    e.kit_event(backspace()).unwrap();
    assert_eq!(xs(&e), [1.]);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(xs(&e), [1., 2.]);
}

#[test]
fn cancel_takes_everything_and_apply_starts_again() {
    let kit = kit("ends", PLACE, Box::new(place));
    let mut e = Editor::default();
    let before = e.scene.clone();
    start(&mut e, &kit);
    click(&mut e, 1.).unwrap();
    e.dispatch(Command::Cancel).unwrap();
    assert!(e.scene.items == before.items && e.session.live.is_none());

    start(&mut e, &kit);
    click(&mut e, 1.).unwrap();
    e.dispatch(Command::Apply).unwrap();
    assert!(e.live_event_tool().is_some());
    // The kit starts from nothing, on what it made.
    click(&mut e, 2.).unwrap();
    assert_eq!(xs(&e), [1., 2.]);
    let ids: Vec<u64> = pins(&e).iter().map(|p| p.0).collect();
    assert_ne!(ids[0], ids[1]);
    e.kit_event(backspace()).unwrap();
    e.kit_event(backspace()).unwrap();
    assert_eq!(xs(&e), [1.], "what was applied isn't the tool's any more");
    e.dispatch(Command::Drop).unwrap();
    assert_eq!(xs(&e), [1.]);
}

#[test]
fn a_press_the_kit_refuses_changes_nothing() {
    let kit = kit("refuses", PLACE, Box::new(place));
    let mut e = Editor::default();
    start(&mut e, &kit);
    click(&mut e, 1.).unwrap();
    let error = e.kit_event(ToolEvent::new(EventKind::Press)).unwrap_err();
    assert_eq!(error, "Loom Place: click on something");
    // The rest of that press isn't the kit's business.
    e.kit_event(at(EventKind::Drag, 9.)).unwrap();
    e.kit_event(at(EventKind::Release, 9.)).unwrap();
    assert_eq!(xs(&e), [1.]);
    click(&mut e, 2.).unwrap();
    assert_eq!(xs(&e), [1., 2.]);
}

#[test]
fn the_history_line_makes_the_same_again() {
    let kit = kit("lines", PLACE, Box::new(place));
    let mut e = Editor::default();
    start(&mut e, &kit);
    e.kit_event(at(EventKind::Press, 1.)).unwrap();
    for x in 2..40 {
        e.kit_event(at(EventKind::Drag, f64::from(x))).unwrap();
    }
    e.kit_event(at(EventKind::Release, 39.)).unwrap();
    e.kit_event(backspace()).unwrap();
    e.dispatch(Command::Undo).unwrap();
    click(&mut e, 5.).unwrap();
    let lines: Vec<String> = e
        .take_kit_event_lines()
        .into_iter()
        .map(|record| record.line)
        .collect();
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert!(lines[0].starts_with("tool.event kit.lines.place {["));
    assert!(e.take_kit_event_lines().is_empty());
    e.dispatch(Command::Drop).unwrap();
    let records = &e.history.undo.last().unwrap().records;
    assert!(records.fired().contains("tool.event"), "{records:?}");

    let mut again = Editor::default();
    start(&mut again, &kit);
    run_line(&mut again, &lines[0]).unwrap().unwrap();
    run_line(&mut again, &lines[2]).unwrap().unwrap();
    assert_eq!(pins(&again), pins(&e));
    assert!(
        again.take_kit_event_lines().is_empty(),
        "the line itself is what the history has"
    );
    // Each line is a step, as the presses were.
    again.dispatch(Command::Undo).unwrap();
    assert_eq!(xs(&again), [39.]);
}

#[test]
fn events_by_command_say_what_is_wrong() {
    let kit = kit("commands", PLACE, Box::new(place));
    let mut e = Editor::default();
    let mut line = |line: &str| run_line(&mut e, line).unwrap().map(|_| ()).unwrap_err();
    let press = r#"{[{"kind":"press","position":[0,0,0]}]}"#;
    let error = line(&format!("tool.event kit.commands.place {press}"));
    assert_eq!(error, "Start kit.commands.place first");
    let error = line(&format!("tool.event kit.commands.nothing {press}"));
    assert!(error.contains("has a tool kit.commands.nothing"), "{error}");
    let error = line("tool.event kit.commands.place {[{\"kind\":\"poke\"}]}");
    assert!(error.contains("unknown variant"), "{error}");
    start(&mut e, &kit);
    let wrong = r#"tool.event kit.commands.place {[{"kind":"key","key":"enter"}]}"#;
    let error = run_line(&mut e, wrong).unwrap().unwrap_err();
    assert!(error.contains("doesn't take the key enter"), "{error}");
}

/// A cube-less mesh: one square the tool raises a point of with each press.
fn square() -> (Editor, u64) {
    let mut e = Editor::default();
    run_line(&mut e, "mesh.new").unwrap().unwrap();
    let id = e.scene.selection.item.unwrap();
    let points = vec![[0., 0., 0.], [0., 0., 1.], [1., 0., 1.], [1., 0., 0.]];
    e.set_mesh_data(None, points, Some(vec![vec![0, 1, 2, 3]]))
        .unwrap();
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    e.scene.selection.faces = vec![0].into();
    (e, id)
}

/// Lifts the mesh as high as the event points; a release keeps it.
fn lift(call: &EventCall) -> Result<EventAnswer, String> {
    let Some([x, ..]) = call.event.position else {
        return answer(json!({}), Vec::new());
    };
    if call.event.kind == EventKind::Release {
        return answer(json!({"plan": [{"kind": "keep", "key": "up"}]}), Vec::new());
    }
    let bytes = call.input.as_ref().unwrap().packet()?;
    let packet = Packet::read(&bytes)?;
    let positions = packet.find(MAIN, stream::POSITIONS).unwrap();
    let mut points: Vec<[f64; 3]> = packet.rows(positions)?.collect();
    points.iter_mut().for_each(|p| p[1] += x);
    let mut out = Writer::new(packet.basis, 1);
    out.write(Label::new(MAIN, stream::POSITIONS, domain::POINT), points);
    out.keep(Label::new(MAIN, stream::FACE_OFFSETS, domain::POLYGON));
    out.keep(Label::new(MAIN, stream::CORNER_POINTS, domain::CORNER));
    let mesh = out.finish();
    let entry = json!({"kind": "mesh", "key": "up", "packet": [0, mesh.len()]});
    answer(json!({"plan": [entry]}), mesh)
}

fn height(e: &Editor, id: u64) -> f64 {
    e.scene.item(id).unwrap().mesh.open().vertices[0].y
}

#[test]
fn a_tool_with_the_mesh_changes_it_and_keeps_what_it_says() {
    let kit = kit("lifts", "events = \"lift\"\nmesh = true", Box::new(lift));
    let (mut e, id) = square();
    start(&mut e, &kit);
    e.kit_event(at(EventKind::Press, 1.)).unwrap();
    e.kit_event(at(EventKind::Drag, 3.)).unwrap();
    assert_eq!(height(&e, id), 3.);
    e.kit_event(at(EventKind::Release, 3.)).unwrap();
    assert_eq!(height(&e, id), 3.);
    // From the mesh the tool found, not from the last result.
    click(&mut e, 5.).unwrap();
    assert_eq!(height(&e, id), 5.);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(height(&e, id), 3.);
    e.dispatch(Command::Drop).unwrap();
    assert_eq!(e.scene.selection.faces.to_vec(), [0]);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(height(&e, id), 0.);

    run_line(&mut e, "item.create locator").unwrap().unwrap();
    let refused = e.dispatch(Command::Activate(Tool::Kit(kit.tool)));
    assert!(refused.is_err(), "a locator has no mesh to change");
}

/// Answers every press with this plan.
fn plans(plan: Value) -> Box<EventRunner> {
    Box::new(move |call: &EventCall| {
        let pressed = call.event.kind == EventKind::Press;
        let step = if pressed {
            json!({"plan": plan})
        } else {
            json!({})
        };
        answer(step, Vec::new())
    })
}

#[test]
fn a_plan_changes_its_own_items_and_others_only_with_the_right() {
    let own = json!([
        {"kind": "item", "key": "a", "type": "locator"},
        {"kind": "item", "key": "b", "type": "locator", "parent": "a", "scale": [2, 2, 2]},
        {"kind": "channel", "key": "up", "item": "b", "channel": "pos.Y", "value": 4},
    ]);
    let kit = register("own", PLACE, plans(own), false, false);
    let (mut e, square) = square();
    start(&mut e, &kit);
    click(&mut e, 0.).unwrap();
    let child = e.scene.items.iter().find(|i| i.parent.is_some()).unwrap();
    assert_eq!(child.transform.translation.y, 4.);
    assert_eq!(child.transform.scale.x, 2.);
    e.dispatch(Command::Cancel).unwrap();

    let other = json!([
        {"kind": "channel", "key": "up", "item": square, "channel": "pos.Y", "value": 4},
    ]);
    let moved = |e: &Editor| e.scene.item(square).unwrap().transform.translation.y;
    let without = register("without", PLACE, plans(other.clone()), false, false);
    start(&mut e, &without);
    let error = click(&mut e, 0.).unwrap_err();
    assert!(error.contains("only change items it made"), "{error}");
    assert_eq!(moved(&e), 0.);
    let with = register("with", PLACE, plans(other), true, false);
    start(&mut e, &with);
    click(&mut e, 0.).unwrap();
    assert_eq!(moved(&e), 4.);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(moved(&e), 0.);
}

#[test]
fn a_plan_that_makes_no_sense_is_refused() {
    let item = json!({"kind": "item", "key": "a", "type": "locator"});
    let cases = [
        (json!([item, item]), "a key of its own"),
        (
            json!([{"kind": "keep", "key": "z"}]),
            "the last plan didn't have",
        ),
        (
            json!([{"kind": "item", "key": "b", "type": "locator", "parent": "a"}, item]),
            "no earlier entry",
        ),
        (
            json!([{"kind": "item", "key": "b", "type": "no.such.thing"}]),
            "\"b\"",
        ),
        (
            json!([item, {"kind": "channel", "key": "c", "item": "a", "channel": "pos.X", "value": "left"}]),
            "pos.X can't be \"left\"",
        ),
        (
            json!([{"kind": "mesh", "key": "m", "packet": [0, 8]}]),
            "missing its data",
        ),
    ];
    for (n, (plan, expected)) in cases.into_iter().enumerate() {
        let kit = register(&format!("wrong{n}"), PLACE, plans(plan), false, false);
        let mut e = Editor::default();
        let before = e.scene.clone();
        start(&mut e, &kit);
        let error = click(&mut e, 0.).unwrap_err();
        assert!(error.contains(expected), "{error}");
        assert!(e.scene.items == before.items);
        // Nothing of it is left behind for the next command.
        e.dispatch(Command::Drop).unwrap();
        assert!(e.scene.items == before.items);
    }
}

#[test]
fn hovering_only_draws() {
    let runner = |call: &EventCall| {
        let x = call.event.position.map_or(0., |p| p[0]);
        let step = if call.event.kind == EventKind::Move && x > 100. {
            json!({"state": 1})
        } else {
            json!({"draw": [{
                "space": "world_metres", "depth": "overlay", "role": "handle", "handle": 1,
                "primitive": {"kind": "point", "position": [x, 0., 0.]},
            }]})
        };
        answer(step, Vec::new())
    };
    let hover = "events = \"place\"\nhover = true";
    let kit = kit("hover", hover, Box::new(runner));
    let mut e = Editor::default();
    start(&mut e, &kit);
    let undo = e.session.tweaks.undo_steps();
    e.kit_event(at(EventKind::Move, 5.)).unwrap();
    let live = e.session.live.as_ref().unwrap();
    assert_eq!(live.params.kit_event.as_ref().unwrap().draw.len(), 1);
    assert_eq!(e.session.tweaks.undo_steps(), undo);
    let error = e.kit_event(at(EventKind::Move, 500.)).unwrap_err();
    assert!(error.contains("only change what the tool draws"), "{error}");
}

fn wait_until_idle(background: &mut Background, e: &mut Editor) {
    loop {
        let (wake, woken) = channel();
        let progress = background.poll(e, move || {
            let _ = wake.send(());
        });
        match progress {
            Progress::Idle => return,
            Progress::Failed(e) => panic!("{e}"),
            Progress::Working | Progress::Shown => {}
        }
        // Dropped without a word when nothing was started.
        let _ = woken.recv_timeout(PATIENCE);
    }
}

type Heard = Arc<Mutex<Vec<(EventKind, Option<f64>)>>>;

/// `place`, waiting for a word before each answer.
fn gated() -> (Box<EventRunner>, Sender<()>, Heard) {
    let (go, gate): (Sender<()>, Receiver<()>) = channel();
    let (gate, heard) = (Mutex::new(gate), Heard::default());
    let keep = heard.clone();
    let runner = move |call: &EventCall| {
        let x = call.event.position.map(|p| p[0]);
        keep.lock().unwrap().push((call.event.kind, x));
        gate.lock().unwrap().recv_timeout(PATIENCE).unwrap();
        place(call)
    };
    (Box::new(runner), go, heard)
}

#[test]
fn a_slow_kit_hears_every_press_and_only_the_last_drag() {
    let (runner, go, heard) = gated();
    let kit = register("slow", PLACE, runner, false, true);
    let mut e = Editor::default();
    let mut background = Background::new();
    start(&mut e, &kit);
    // None of these waits: the kit hasn't been told to go on.
    assert_eq!(background.poll(&mut e, || {}), Progress::Working);
    for x in [1., 2.] {
        e.kit_event(at(EventKind::Press, x)).unwrap();
        for n in 1..5 {
            e.kit_event(at(EventKind::Drag, x + 10. * f64::from(n)))
                .unwrap();
        }
        e.kit_event(at(EventKind::Release, x + 40.)).unwrap();
        assert_eq!(background.poll(&mut e, || {}), Progress::Working);
    }
    assert!(xs(&e).is_empty());
    (0..7).for_each(|_| go.send(()).unwrap());
    wait_until_idle(&mut background, &mut e);
    assert_eq!(xs(&e), [41., 42.]);
    use EventKind::{Drag, Press, Release, Start};
    let expected = [
        (Start, None),
        (Press, Some(1.)),
        (Drag, Some(41.)),
        (Release, Some(41.)),
        (Press, Some(2.)),
        (Drag, Some(42.)),
        (Release, Some(42.)),
    ];
    assert_eq!(*heard.lock().unwrap(), expected);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(xs(&e), [41.]);
}

#[test]
fn undo_and_drop_wait_for_what_was_clicked() {
    let kit = register("settles", PLACE, Box::new(place), false, true);
    let mut e = Editor::default();
    start(&mut e, &kit);
    click(&mut e, 1.).unwrap();
    click(&mut e, 2.).unwrap();
    assert!(xs(&e).is_empty());
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(xs(&e), [1.]);
    click(&mut e, 3.).unwrap();
    e.dispatch(Command::Drop).unwrap();
    assert_eq!(xs(&e), [1., 3.]);
}

#[test]
fn a_manifest_says_what_an_event_tool_cannot_have() {
    let refusal = |tool: &str| KitContract::parse(&manifest(tool)).unwrap_err();
    let cases = [
        ("", "evaluate (or events)"),
        ("events = \"a\"\nevaluate = \"b\"", "can't have evaluate"),
        ("events = \"a\"\nmeshop = true", "can't have meshop"),
        (
            "events = \"a\"\nkeys = [\"w\"]",
            "isn't a key a tool can have",
        ),
        ("events = \"a\"\nkeys = [\"up\", \"up\"]", "listed twice"),
        (
            "events = \"a\"\nlayers = [\"falloff\"]",
            "needs mesh = true",
        ),
        ("evaluate = \"a\"\nhover = true", "for a tool with events"),
        ("evaluate = \"a\"\nmesh = true", "for a tool with events"),
    ];
    for (tool, expected) in cases {
        let error = refusal(tool);
        assert!(error.contains(expected), "{tool}: {error}");
    }
}

/// Selects what the values ask for, once for every press so far.
fn picker(select: Value) -> Box<EventRunner> {
    Box::new(move |call: &EventCall| match call.event.kind {
        EventKind::Press => {
            let mut plan = select.as_array().unwrap().clone();
            for (n, entry) in plan.iter_mut().enumerate() {
                if entry.get("key").is_none() {
                    entry["key"] = json!(format!("s{n}"));
                }
            }
            answer(json!({ "plan": plan }), Vec::new())
        }
        _ => answer(json!({}), Vec::new()),
    })
}

const PICKS: &str = "events = \"pick\"\nmesh = true";

#[test]
fn a_tool_selects_in_the_mode_of_what_it_selects() {
    let select = json!([{"kind": "select", "edges": [[1, 0], [2, 3], [0, 1]]}]);
    let kit = kit("selects", PICKS, picker(select));
    let (mut e, id) = square();
    let before = e.scene.clone();
    let stamp = e.scene.item(id).unwrap().mesh.stamp();
    start(&mut e, &kit);
    click(&mut e, 0.).unwrap();
    assert_eq!(e.scene.selection.mode, Mode::Edge);
    assert_eq!(e.scene.selection.edges.to_vec(), [(0, 1), (2, 3)]);
    assert_eq!(
        e.scene.item(id).unwrap().mesh.stamp(),
        stamp,
        "the mesh isn't touched"
    );
    // The tool stays on although its mode isn't the one it was picked in.
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.selection, before.selection);
    assert!(e.live_event_tool().is_some());
    click(&mut e, 0.).unwrap();
    e.dispatch(Command::Apply).unwrap();
    click(&mut e, 0.).unwrap();
    e.dispatch(Command::Drop).unwrap();
    assert_eq!(e.scene.selection.edges.len(), 2);
    while e.scene.selection != before.selection {
        e.dispatch(Command::Undo).unwrap();
    }
    assert!(e.scene.items == before.items);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(e.scene.selection.mode, Mode::Edge);

    e.dispatch(Command::Undo).unwrap();
    start(&mut e, &kit);
    click(&mut e, 0.).unwrap();
    e.dispatch(Command::Cancel).unwrap();
    assert_eq!(e.scene.selection, before.selection);
}

#[test]
fn a_tool_selects_items_it_made_and_others() {
    let select = json!([
        {"kind": "item", "key": "pin", "type": "locator", "name": "Pin 0"},
        {"kind": "select", "items": ["pin"]},
    ]);
    let kit = kit("picksitems", "events = \"pick\"", picker(select));
    let (mut e, id) = square();
    start(&mut e, &kit);
    click(&mut e, 0.).unwrap();
    e.dispatch(Command::Drop).unwrap();
    assert_eq!(e.scene.selection.item, Some(pins(&e)[0].0));
    assert_eq!(e.scene.selection.mode, Mode::Item);

    let kit = register(
        "picksothers",
        "events = \"pick\"",
        picker(json!([{"kind": "select", "items": [id]}])),
        false,
        false,
    );
    start(&mut e, &kit);
    click(&mut e, 0.).unwrap();
    assert_eq!(e.scene.selection.item, Some(id));
}

#[test]
fn the_active_mesh_is_still_the_same_after_a_new_item() {
    let select = json!([
        {"kind": "item", "key": "pin", "type": "locator", "name": "Pin 0"},
        {"kind": "select", "points": [2]},
    ]);
    let kit = kit("staysactive", PICKS, picker(select));
    let (mut e, id) = square();
    start(&mut e, &kit);
    click(&mut e, 0.).unwrap();
    assert_eq!(e.scene.selection.item, Some(id));
    assert_eq!(e.scene.selection.vertices.to_vec(), [2]);
}

#[test]
fn a_selection_that_makes_no_sense_changes_nothing() {
    let cases = [
        (json!({"polygons": [1]}), "polygon 1, but the mesh has 1"),
        (json!({"points": [4]}), "point 4, but the mesh has 4"),
        (json!({"edges": [[0, 2]]}), "points 0 and 2"),
        (json!({"points": [0], "polygons": [0]}), "one of points"),
        (json!({}), "one of points"),
        (json!({"items": [9999]}), "no item 9999"),
        (json!({"items": ["lamp"]}), "no earlier entry"),
    ];
    for (n, (mut entry, expected)) in cases.into_iter().enumerate() {
        entry["kind"] = json!("select");
        let kit = kit(&format!("wrongpick{n}"), PICKS, picker(json!([entry])));
        let (mut e, _) = square();
        let before = e.scene.selection.clone();
        start(&mut e, &kit);
        let error = click(&mut e, 0.).unwrap_err();
        assert!(error.contains(expected), "{error}");
        assert_eq!(e.scene.selection, before);
    }
    let kit = kit(
        "nomesh",
        "events = \"pick\"",
        picker(json!([{"kind": "select", "points": [0]}])),
    );
    let (mut e, _) = square();
    start(&mut e, &kit);
    let error = click(&mut e, 0.).unwrap_err();
    assert!(error.contains("mesh = true"), "{error}");
}

#[test]
fn hidden_and_locked_polygons_stay_unselected() {
    let select = json!([{"kind": "select", "polygons": [0]}]);
    let kit = kit("hides", PICKS, picker(select));
    let (mut e, _) = square();
    run_line(&mut e, "hide.sel").unwrap().unwrap();
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    start(&mut e, &kit);
    click(&mut e, 0.).unwrap();
    assert!(e.scene.selection.faces.is_empty());
}
