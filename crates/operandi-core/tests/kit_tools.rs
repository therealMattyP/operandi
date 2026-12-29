//! `[[tool]]`: a kit's tool as an ordinary live tool. The kit here is Rust
//! that speaks the packet; a real one's Python is tested with the
//! interpreter.
use operandi_core::haul::{self, Axis, Button};
use operandi_core::kit_tool_background::{Background, Progress};
use operandi_core::kit_tools::{self, Call, KitTool, KitTools, ToolRunner};
use operandi_core::kits::kit_contract::KitContract;
use operandi_core::{Command, Editor, Mode, Symmetry, Tool};
use operandi_kit_api::mesh_packet::{Label, MAIN, NONE, Packet, Writer, domain, stream};
use serde_json::{Value, json};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Longer than any thread here needs, for a test that would hang.
const PATIENCE: Duration = Duration::from_secs(20);

fn manifest(kit: &str, tool: &str) -> String {
    format!(
        r#"
[kit]
id = "{kit}"
name = "Test Kit"
version = "1.0.0"
api_version = 4
licence = "MIT"
[[tool]]
id = "lift"
label = "Loom Lift"
evaluate = "lift"
{tool}
[[tool.field]]
key = "height"
kind = "distance"
default = 0.5
haul = "left-x"
[[tool.field]]
key = "times"
label = "Times"
kind = "count"
default = 1
min = 1
max = 9
"#
    )
}

fn contract(kit: &str, tool: &str) -> KitContract {
    KitContract::parse(&manifest(kit, tool)).unwrap()
}

fn refusal(tool: &str) -> String {
    KitContract::parse(&manifest("refused", tool)).unwrap_err()
}

const POLYGONS: &str =
    "takes = \"polygons\"\nlayers = [\"action_center\", \"falloff\", \"symmetry\"]";

type Bytes = Box<dyn AsRef<[u8]>>;

/// Raises the points the tool works on by height x times x falloff.
fn lift(call: &Call) -> Result<Bytes, String> {
    assert_eq!(call.callback, "lift");
    let height = call.values["height"].as_f64().unwrap() * call.values["times"].as_f64().unwrap();
    if height > 100. {
        return Err("too high".into());
    }
    let bytes = call.input.packet()?;
    let packet = Packet::read(&bytes)?;
    let find = |kind| packet.find(MAIN, kind);
    let mut points: Vec<[f64; 3]> = packet.rows(find(stream::POSITIONS).unwrap())?.collect();
    let falloff: Option<Vec<[f64; 1]>> = find(stream::FALLOFF)
        .map(|s| packet.rows(s).map(Iterator::collect))
        .transpose()?;
    let picked: Option<Vec<[u32; 1]>> = find(stream::SELECTED)
        .map(|s| packet.rows(s).map(Iterator::collect))
        .transpose()?;
    let ends: Vec<[u32; 1]> = packet.rows(find(stream::FACE_OFFSETS).unwrap())?.collect();
    let corners: Vec<[u32; 1]> = packet.rows(find(stream::CORNER_POINTS).unwrap())?.collect();
    let mut on = vec![picked.is_none(); points.len()];
    for [f] in picked.into_iter().flatten() {
        let range = ends[f as usize][0] as usize..ends[f as usize + 1][0] as usize;
        corners[range].iter().for_each(|[p]| on[*p as usize] = true);
    }
    for (i, point) in points.iter_mut().enumerate().filter(|(i, _)| on[*i]) {
        point[1] += height * falloff.as_ref().map_or(1., |w| w[i][0]);
    }
    let mut out = Writer::new(packet.basis, 1);
    out.write(Label::new(MAIN, stream::POSITIONS, domain::POINT), points);
    keep_the_rest(&packet, &mut out, &[stream::POSITIONS])?;
    Ok(Box::new(out.finish()))
}

fn keep_the_rest(packet: &Packet, out: &mut Writer, written: &[u32]) -> Result<(), String> {
    let told = [
        stream::STRING_ENDS,
        stream::STRING_BYTES,
        stream::SELECTED,
        stream::FALLOFF,
        stream::MIRROR_POINTS,
        stream::ITEM_ID,
        stream::ITEM_WORLD,
    ];
    for entry in &packet.streams {
        if !told.contains(&entry.kind) && !written.contains(&entry.kind) {
            let mut label = Label::new(MAIN, entry.kind, entry.domain);
            if entry.name != NONE {
                label = label.named(out.string(packet.name(entry))?);
            }
            out.keep(label);
        }
    }
    Ok(())
}

fn on(kit: &str, tool: &str, runner: Box<ToolRunner>, in_background: bool) -> (KitTools, KitTool) {
    let contract = contract(kit, tool);
    let tools = KitTools::register(&contract.kit, &contract.tools, runner, in_background);
    let tool = kit_tools::named(&format!("kit.{kit}.lift")).expect("just registered");
    (tools, tool)
}

/// A unit cube with its top polygon selected in Polygon mode.
fn cube() -> (Editor, u64) {
    let mut e = Editor::default();
    operandi_core::command_line::run_line(&mut e, "mesh.new")
        .unwrap()
        .unwrap();
    let id = e.scene.selection.item.unwrap();
    let corner = |i: u32| {
        [
            f64::from(i & 1),
            f64::from(i >> 1 & 1),
            f64::from(i >> 2 & 1),
        ]
    };
    let polygons = [
        [2, 6, 7, 3],
        [0, 1, 5, 4],
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    e.set_mesh_data(
        None,
        (0..8).map(corner).collect(),
        Some(polygons.iter().map(|p| p.to_vec()).collect()),
    )
    .unwrap();
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    e.scene.selection.faces = vec![0].into();
    (e, id)
}

fn top(e: &Editor, id: u64) -> f64 {
    let mesh = e.scene.item(id).unwrap().mesh.open();
    mesh.vertices.iter().map(|p| p.y).fold(f64::MIN, f64::max)
}

fn set(e: &mut Editor, key: &str, value: Value) -> Result<(), String> {
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.kit.insert(key.into(), value);
    e.dispatch(Command::Preview(p))
}

fn value(e: &Editor, key: &str) -> Value {
    e.session.live.as_ref().unwrap().params.kit[key].clone()
}

#[test]
fn a_live_tool_shows_drops_and_undoes_like_a_built_in() {
    let (kit, tool) = on("plain", POLYGONS, Box::new(lift), false);
    let (mut e, id) = cube();
    e.dispatch(Command::Activate(Tool::Kit(tool))).unwrap();
    assert_eq!(top(&e, id), 1.5, "live: its starting values show at once");
    set(&mut e, "height", json!(2.0)).unwrap();
    set(&mut e, "times", json!(3)).unwrap();
    assert_eq!(top(&e, id), 7.0);
    // Inside the tool each change is a step of its own.
    e.dispatch(Command::Undo).unwrap();
    assert_eq!((top(&e, id), value(&e, "times")), (3.0, json!(1)));
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(top(&e, id), 7.0);
    e.dispatch(Command::Drop).unwrap();
    assert!(e.session.live.is_none());
    assert_eq!(e.history.undo.last().unwrap().label, "Loom Lift");
    assert_eq!(e.scene.selection.faces.to_vec(), [0]);

    // The step keeps the mesh, not the recipe: it works with the kit off.
    drop(kit);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(top(&e, id), 1.0);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(top(&e, id), 7.0);
    let refused = e.dispatch(Command::Activate(Tool::Kit(tool))).unwrap_err();
    assert!(refused.contains("needs the kit Test Kit on"), "{refused}");
}

#[test]
fn the_next_pick_keeps_settings_and_starts_amounts_again() {
    let (_kit, tool) = on("memory", POLYGONS, Box::new(lift), false);
    let (mut e, _) = cube();
    e.dispatch(Command::Activate(Tool::Kit(tool))).unwrap();
    set(&mut e, "height", json!(2.0)).unwrap();
    set(&mut e, "times", json!(3)).unwrap();
    e.dispatch(Command::Drop).unwrap();
    e.dispatch(Command::Activate(Tool::Kit(tool))).unwrap();
    assert_eq!(
        (value(&e, "height"), value(&e, "times")),
        (json!(0.5), json!(3))
    );
    e.dispatch(Command::ResetToolAttributes).unwrap();
    assert_eq!(
        (value(&e, "height"), value(&e, "times")),
        (json!(0.5), json!(1))
    );
}

#[test]
fn cancel_and_errors_change_nothing() {
    let (_kit, tool) = on("cancel", POLYGONS, Box::new(lift), false);
    let (mut e, id) = cube();
    let before = e.scene.clone();
    e.dispatch(Command::Activate(Tool::Kit(tool))).unwrap();
    let error = set(&mut e, "height", json!(1000.0)).unwrap_err();
    assert_eq!(error, "Loom Lift: too high");
    assert_eq!(top(&e, id), 1.5, "the last good result stays");
    let refused = e.dispatch(Command::Drop).unwrap_err();
    assert!(refused.contains("too high"), "{refused}");
    let error = set(&mut e, "times", json!(40)).unwrap_err();
    assert!(error.contains("whole number 1 to 9"), "{error}");
    assert!(
        set(&mut e, "width", json!(1)).is_err(),
        "not a value of the tool"
    );
    e.dispatch(Command::Cancel).unwrap();
    assert!(e.scene == before);
}

#[test]
fn the_card_comes_from_the_manifest() {
    let (_kit, tool) = on("card", POLYGONS, Box::new(lift), false);
    let tool = Tool::Kit(tool);
    let card = tool.card();
    assert!(card.layers.falloff && card.multi_mesh);
    assert!(
        card.modes.contains(Mode::Vertex),
        "it starts from other modes too"
    );
    assert!(!card.modes.contains(Mode::Item));
    let row = haul::row(tool).unwrap();
    assert_eq!(row.pair(Button::Left).get(Axis::Sideways), Some("height"));
    assert!(!row.claims(Button::Right));
    let (mut e, _) = cube();
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    let refused = e.dispatch(Command::Activate(tool)).unwrap_err();
    assert!(refused.contains("works in"), "{refused}");
}

#[test]
fn the_kit_gets_the_layers_it_asked_for() {
    let seen: Arc<Mutex<Vec<Call>>> = Arc::default();
    let keep = seen.clone();
    let runner = move |call: &Call| {
        keep.lock().unwrap().push(call.clone());
        lift(call)
    };
    let (_kit, tool) = on("layers", POLYGONS, Box::new(runner), false);
    let (mut e, id) = cube();
    e.scene.item_mut(id).unwrap().transform.translation.x = 10.;
    e.symmetry = Symmetry {
        offset: 0.5,
        ..Symmetry::x()
    };
    e.dispatch(Command::Activate(Tool::Kit(tool))).unwrap();
    let calls = seen.lock().unwrap();
    let call = calls.last().unwrap();
    assert_eq!(
        call.context["symmetry"],
        json!({"normal": [1.0, 0.0, 0.0], "offset": 0.5})
    );
    let centre = &call.context["action_center"]["position"];
    assert_eq!(
        centre[1],
        json!(1.0),
        "the selection's, in the mesh's own space: {centre}"
    );
    let bytes = call.input.packet().unwrap();
    let packet = Packet::read(&bytes).unwrap();
    let partners = packet.find(MAIN, stream::MIRROR_POINTS).unwrap();
    let partners: Vec<[u32; 1]> = packet.rows(partners).unwrap().collect();
    assert_eq!(partners.concat(), [1, 0, 3, 2, 5, 4, 7, 6]);
}

#[test]
fn every_selected_mesh_takes_the_tool() {
    let (_kit, tool) = on("several", POLYGONS, Box::new(lift), true);
    let (mut e, first) = cube();
    e.dispatch(Command::SelectItem(Some(first))).unwrap();
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    e.dispatch(Command::DuplicateItem).unwrap();
    let second = e.scene.selection.item.unwrap();
    assert_ne!(first, second);
    e.scene.selection.also = vec![first].into();
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    e.dispatch(Command::ClearSelection).unwrap();
    e.dispatch(Command::Activate(Tool::Kit(tool))).unwrap();
    assert_eq!(e.session.live.as_ref().unwrap().kit_waiting.len(), 2);
    let mut background = Background::new();
    wait_until_idle(&mut background, &mut e);
    assert_eq!((top(&e, first), top(&e, second)), (1.5, 1.5));
    e.dispatch(Command::Drop).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!((top(&e, first), top(&e, second)), (1.0, 1.0));
}

/// Polls as the app does each frame until no kit owes a result.
fn wait_until_idle(background: &mut Background, e: &mut Editor) -> Vec<Progress> {
    let mut seen = Vec::new();
    loop {
        let (wake, woken) = channel();
        match background.poll(e, move || {
            let _ = wake.send(());
        }) {
            Progress::Idle => return seen,
            Progress::Working => {}
            other => seen.push(other),
        }
        // Dropped without a word when nothing was started.
        let _ = woken.recv_timeout(PATIENCE);
    }
}

/// A runner that waits for a word before each answer and counts them.
fn gated() -> (Box<ToolRunner>, Sender<()>, Receiver<f64>) {
    let (go, gate): (Sender<()>, Receiver<()>) = channel();
    let (asked, asks) = channel();
    let (gate, asked) = (Mutex::new(gate), Mutex::new(asked));
    let runner = move |call: &Call| {
        let height = call.values["height"].as_f64().unwrap();
        asked.lock().unwrap().send(height).unwrap();
        gate.lock().unwrap().recv_timeout(PATIENCE).unwrap();
        lift(call)
    };
    (Box::new(runner), go, asks)
}

#[test]
fn a_slow_kit_never_holds_up_the_window() {
    let (runner, go, asks) = gated();
    let (_kit, tool) = on("slow", POLYGONS, runner, true);
    let (mut e, id) = cube();
    let mut background = Background::new();
    // None of these waits: the kit hasn't been told to go on.
    e.dispatch(Command::Activate(Tool::Kit(tool))).unwrap();
    assert_eq!(background.poll(&mut e, || {}), Progress::Working);
    assert_eq!(asks.recv_timeout(PATIENCE).unwrap(), 0.5);
    for height in [1.0, 2.0, 3.0] {
        set(&mut e, "height", json!(height)).unwrap();
        assert_eq!(background.poll(&mut e, || {}), Progress::Working);
        assert_eq!(
            value(&e, "height"),
            json!(height),
            "the values follow at once"
        );
        assert_eq!(top(&e, id), 1.0);
    }
    go.send(()).unwrap();
    go.send(()).unwrap();
    let shown = wait_until_idle(&mut background, &mut e);
    assert_eq!(shown, [Progress::Shown, Progress::Shown]);
    assert_eq!(
        asks.recv_timeout(PATIENCE).unwrap(),
        3.0,
        "straight to the newest"
    );
    assert!(asks.try_recv().is_err());
    assert_eq!(top(&e, id), 4.0);
    // Showing a result isn't an edit of its own.
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(value(&e, "height"), json!(2.0));
}

#[test]
fn drop_waits_for_the_values_it_keeps() {
    let (_kit, tool) = on("settle", POLYGONS, Box::new(lift), true);
    let (mut e, id) = cube();
    e.dispatch(Command::Activate(Tool::Kit(tool))).unwrap();
    set(&mut e, "height", json!(2.0)).unwrap();
    assert_eq!(top(&e, id), 1.0);
    e.dispatch(Command::Drop).unwrap();
    assert_eq!(top(&e, id), 3.0);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(top(&e, id), 1.0);
}

#[test]
fn a_refusal_in_the_background_is_told_once() {
    let (_kit, tool) = on("fails", POLYGONS, Box::new(lift), true);
    let (mut e, id) = cube();
    let mut background = Background::new();
    e.dispatch(Command::Activate(Tool::Kit(tool))).unwrap();
    wait_until_idle(&mut background, &mut e);
    set(&mut e, "height", json!(1000.0)).unwrap();
    let seen = wait_until_idle(&mut background, &mut e);
    assert_eq!(seen, [Progress::Failed("Loom Lift: too high".into())]);
    assert_eq!((top(&e, id), value(&e, "height")), (1.5, json!(1000.0)));
    assert!(e.dispatch(Command::Drop).is_err());
    set(&mut e, "height", json!(1.0)).unwrap();
    wait_until_idle(&mut background, &mut e);
    assert_eq!(top(&e, id), 2.0);
    e.dispatch(Command::Drop).unwrap();
}

#[test]
fn a_click_tool_waits_for_its_click() {
    let click = "start = \"click\"\ntakes = \"polygons\"";
    let (_kit, tool) = on("click", click, Box::new(lift), false);
    let (mut e, id) = cube();
    e.auto_activate_flags = true;
    e.dispatch(Command::Activate(Tool::Kit(tool))).unwrap();
    assert!(e.is_armed());
    assert_eq!(top(&e, id), 1.0);
    e.dispatch(Command::Drop).unwrap();
    assert!(e.history.undo.last().is_none_or(|s| s.label != "Loom Lift"));
}

#[test]
fn the_same_function_is_a_mesh_stack_step() {
    let contract = contract("step", &format!("{POLYGONS}\nmeshop = true"));
    assert_eq!(contract.meshops.len(), 1);
    assert_eq!(contract.meshops[0].callback(), "lift");
}

#[test]
fn a_manifest_says_what_is_wrong() {
    for (tool, said) in [
        ("takes = \"spoons\"", "unknown variant `spoons`"),
        ("colour = 1", "unknown field `colour`"),
        ("folder = \"Loom\"", "folder is for meshop = true"),
        (
            "handle = [{ kind = \"arrow\", field = \"height\" }]",
            "needs layers = [\"action_center\"]",
        ),
        (
            "handle = [{ kind = \"arrow\", field = \"depth\", anchor = \"selection\" }]",
            "depth, which isn't a value",
        ),
        (
            "handle = [{ kind = \"ring\", field = \"height\", anchor = \"selection\" }]",
            "a ring handle sets a angle",
        ),
        (
            "handle = [{ kind = \"point\", field = \"height\", anchor = \"selection\" }]",
            "a point handle sets 3 of the tool's values",
        ),
    ] {
        let error = refusal(tool);
        assert!(error.contains(said), "{tool}: {error}");
    }
}
