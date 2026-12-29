//! A kit's event tool in a 3D view: what reaches it, and what stays with
//! the view. The kit here is a Rust closure that notes what it hears.
use crate::drag_anywhere_tests::Rig;
use crate::tests::pointer;
use crate::*;
use operandi_core::kit_tool_events::{EventAnswer, EventCall};
use operandi_core::kit_tools::{KitTools, Runners};
use operandi_core::kits::kit_contract::KitContract;
use operandi_kit_worker::api::tool_event::{EventKind, ToolEvent};
use serde_json::json;
use std::sync::{Arc, Mutex};

type Heard = Arc<Mutex<Vec<ToolEvent>>>;

const TOOL: &str = r#"
[[tool]]
id = "pin"
label = "Pin"
events = "pin"
keys = ["backspace"]
"#;

/// Pins: the last press or drag is where the newest one stands.
fn pin(call: &EventCall) -> Result<EventAnswer> {
    let mut pins = call.last.state.as_array().cloned().unwrap_or_default();
    let event = &call.event;
    match (event.kind, event.position) {
        (EventKind::Press, Some(at)) if event.handle.is_none() => pins.push(json!(at)),
        (EventKind::Drag, Some(at)) => {
            let n = event.handle.map_or(pins.len() - 1, |id| id as usize);
            pins[n] = json!(at);
        }
        (EventKind::Key, _) => drop(pins.pop()),
        _ => {}
    }
    let plan: Vec<_> = pins
        .iter()
        .enumerate()
        .map(|(n, at)| {
            json!({"kind": "item", "key": format!("{n}"), "type": "locator",
                "name": format!("Pin {n}"), "position": at})
        })
        .collect();
    let draw: Vec<_> = pins
        .iter()
        .enumerate()
        .map(|(n, at)| {
            json!({"space": "world_metres", "depth": "overlay", "role": "handle", "handle": n,
                "primitive": {"kind": "point", "position": at}})
        })
        .collect();
    let step = if event.kind == EventKind::Move {
        json!({ "draw": draw })
    } else {
        json!({"plan": plan, "draw": draw, "state": pins})
    };
    Ok(EventAnswer {
        step: serde_json::from_value(step).unwrap(),
        bytes: Box::new(Vec::new()),
    })
}

fn started(kit: &str, more: &str) -> (Rig, KitTools, Heard) {
    let manifest = format!(
        "[kit]\nid = \"{kit}\"\nname = \"Pins\"\nversion = \"1.0.0\"\napi_version = 4\nlicence = \"MIT\"\n{TOOL}{more}"
    );
    let contract = KitContract::parse(&manifest).unwrap();
    let heard = Heard::default();
    let keep = heard.clone();
    let runners = Runners {
        evaluate: Box::new(|_| Err("it has events".into())),
        event: Box::new(move |call| {
            keep.lock().unwrap().push(call.event.clone());
            pin(call)
        }),
        edits_channels: false,
    };
    let tools = KitTools::register_all(&contract.kit, &contract.tools, runners, false);
    let mut rig = Rig::new(Mode::Polygon);
    rig.a.execute(&format!("tool.set kit.{kit}.pin on"));
    assert!(rig.a.editor.live_event_tool().is_some(), "{}", rig.a.status);
    rig.frame(vec![]);
    heard.lock().unwrap().clear();
    (rig, tools, heard)
}

fn click(rig: &mut Rig, at: Pos2) {
    rig.frame(vec![Event::PointerMoved(at)]);
    rig.frame(vec![pointer(at, true, Modifiers::NONE)]);
    rig.frame(vec![pointer(at, false, Modifiers::NONE)]);
}

fn pins(rig: &Rig) -> Vec<DVec3> {
    let items = &rig.a.editor.scene.items;
    let pins = items.iter().filter(|i| i.name.starts_with("Pin "));
    pins.map(|i| i.transform.translation).collect()
}

fn kinds(heard: &Heard) -> Vec<EventKind> {
    let kinds = heard.lock().unwrap().iter().map(|e| e.kind).collect();
    heard.lock().unwrap().clear();
    kinds
}

fn key(key: Key) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

#[test]
fn a_click_on_a_mesh_says_what_was_hit_and_selects_nothing() {
    let (mut rig, _kit, heard) = started("pin_click", "");
    let mesh = rig.a.editor.scene.selection.item;
    let at = rig.face_0();
    click(&mut rig, at);
    let press = heard.lock().unwrap()[0].clone();
    let hit = press.hit.expect("polygon 0 is there");
    assert_eq!((Some(hit.item), hit.polygon), (mesh, Some(0)));
    let there = DVec3::new(0.5, 0.5, 0.);
    assert!(DVec3::from(hit.position).distance(there) < 1e-6);
    assert_eq!(hit.normal, [0., 0., 1.]);
    assert_eq!(press.position, Some(hit.position));
    assert_eq!(kinds(&heard), [EventKind::Press, EventKind::Release]);
    assert!(pins(&rig)[0].distance(there) < 1e-6);

    rig.a.run(Command::Undo);
    assert!(pins(&rig).is_empty());
    rig.a.run(Command::Cancel);
    assert_eq!(*rig.a.editor.scene.selection.faces, [4]);
}

#[test]
fn a_drag_goes_on_to_its_release_and_a_mark_can_be_taken_hold_of() {
    let (mut rig, _kit, heard) = started("pin_drag", "");
    let corner = rig.corner();
    rig.drag(corner, vec2(60., 0.));
    let press = heard.lock().unwrap()[0].clone();
    assert!(press.hit.is_none() && press.plane.is_some());
    assert_eq!(press.position, press.plane, "nothing there but the plane");
    let kinds_seen = kinds(&heard);
    assert_eq!(kinds_seen.first(), Some(&EventKind::Press));
    assert_eq!(kinds_seen.last(), Some(&EventKind::Release));
    assert_eq!(kinds_seen.len(), 6, "{kinds_seen:?}");
    let first = pins(&rig)[0];

    // Its mark is where the drag left it.
    rig.drag(corner + vec2(60., 0.), vec2(0., 50.));
    let taken = heard.lock().unwrap().iter().all(|e| e.handle == Some(0));
    assert!(taken);
    let moved = pins(&rig);
    assert_eq!(moved.len(), 1);
    assert!(moved[0].y < first.y && (moved[0].x - first.x).abs() < 1e-6);
    rig.a.run(Command::Undo);
    assert_eq!(pins(&rig), [first], "a drag is one step");

    // Alt is the camera's with any tool.
    heard.lock().unwrap().clear();
    rig.drag_with(corner, vec2(30., 0.), Modifiers::ALT);
    assert!(kinds(&heard).is_empty());
}

#[test]
fn a_press_ends_when_its_release_never_comes() {
    let (mut rig, _kit, heard) = started("pin_lost", "");
    let corner = rig.corner();
    rig.frame(vec![Event::PointerMoved(corner)]);
    rig.frame(vec![pointer(corner, true, Modifiers::NONE)]);
    rig.a.show_about = true;
    rig.frame(vec![Event::PointerMoved(corner + vec2(5., 5.))]);
    rig.a.show_about = false;
    assert_eq!(kinds(&heard), [EventKind::Press, EventKind::Release]);
    assert_eq!(pins(&rig).len(), 1);
}

#[test]
fn it_hears_its_own_keys_over_a_view_only() {
    let (mut rig, _kit, heard) = started("pin_keys", "");
    let corner = rig.corner();
    click(&mut rig, corner);
    kinds(&heard);
    rig.frame(vec![key(Key::ArrowUp)]);
    assert!(kinds(&heard).is_empty(), "not one of its keys");
    rig.frame(vec![key(Key::Backspace)]);
    assert_eq!(kinds(&heard), [EventKind::Key]);
    assert!(pins(&rig).is_empty());
    // With no pin left the selection is what it was, and Backspace has not
    // deleted it.
    assert_eq!(*rig.a.editor.scene.selection.faces, [4]);
    rig.frame(vec![Event::PointerMoved(pos2(2., 2.))]);
    rig.frame(vec![key(Key::Backspace)]);
    assert!(kinds(&heard).is_empty(), "not over a view");
}

#[test]
fn hovering_is_only_for_a_tool_that_asks() {
    let (mut rig, _kit, heard) = started("pin_still", "");
    let at = rig.face_0();
    rig.frame(vec![Event::PointerMoved(at)]);
    assert!(kinds(&heard).is_empty());
    let (mut rig, _kit, heard) = started("pin_hover", "hover = true\n");
    rig.frame(vec![Event::PointerMoved(at)]);
    let polygon = heard.lock().unwrap()[0].hit.unwrap().polygon;
    assert_eq!(polygon, Some(0));
    assert_eq!(kinds(&heard), [EventKind::Move]);
    rig.frame(vec![]);
    assert!(kinds(&heard).is_empty(), "a still pointer says nothing");
}

#[test]
fn the_history_has_a_line_for_each_press() {
    let (mut rig, _kit, _) = started("pin_lines", "");
    let corner = rig.corner();
    click(&mut rig, corner);
    click(&mut rig, corner + vec2(90., 0.));
    rig.frame(vec![]);
    let events = |rig: &Rig| {
        let lines = rig.a.history.log.records.iter().map(|r| r.line.clone());
        let mine = "tool.event kit.pin_lines.pin";
        lines.filter(|l| l.starts_with(mine)).collect::<Vec<_>>()
    };
    let lines = events(&rig);
    assert_eq!(lines.len(), 2);
    let placed = pins(&rig);
    rig.a.execute("tool.set kit.pin_lines.pin off");
    rig.a.execute("app.undo");
    assert!(pins(&rig).is_empty());

    // The same lines, run by hand, make the same.
    rig.a.execute("tool.set kit.pin_lines.pin on");
    lines.iter().for_each(|line| rig.a.execute(line));
    assert_eq!(pins(&rig), placed, "{}", rig.a.status);
}
