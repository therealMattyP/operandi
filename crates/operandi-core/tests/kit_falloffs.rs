//! `[[falloff]]`: a kit's falloff under the live tools. The kit here is Rust
//! that speaks the packet; a real one's Python is tested with the
//! interpreter. On Mesh Stack operations: `kit_falloffs_stack.rs`.
//!
//! Acceptance criteria:
//! 1. It weighs a live tool, stacks and mixes like Operandi's own, and is
//!    one step to undo.
//! 2. One call to the kit per mesh, selection and set of values.
//! 3. The kit gets the points in the falloff's own space.
//! 4. A kit that is off leaves its falloff out; one that fails says why,
//!    and nothing changes.
//! 5. A slow kit never holds up a drag, and what is kept is what the values
//!    say.
//! 6. Handles set the values they name.
//! 7. A typed line or a script picks it, sets it and takes it away.
//! 8. A manifest says what is wrong.
use glam::DVec3;
use operandi_core::command_line::SculptLine;
use operandi_core::kit_falloff_line::kit_falloff_line;
use operandi_core::kit_falloff_weights::{
    Weighed, WeightsCall, WeightsInBackground, WeightsRunner,
};
use operandi_core::kit_falloffs::{self, KitFalloff, KitFalloffs};
use operandi_core::kits::kit_contract::KitContract;
use operandi_core::{Command, Editor, Falloff, MixMode, Mode, Parameters, Result, Tool};
use operandi_kit_api::mesh_packet::{MAIN, Packet, stream};
use serde_json::{Value, json};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

/// Longer than any thread here needs, for a test that would hang.
const PATIENCE: Duration = Duration::from_secs(20);

fn manifest(kit: &str, more: &str) -> String {
    format!(
        r#"
[kit]
id = "{kit}"
name = "Test Kit"
version = "1.0.0"
api_version = 4
licence = "MIT"
[[falloff]]
id = "ramp"
label = "Ramp"
weights = "ramp"
{more}
[[falloff.field]]
key = "top"
kind = "distance"
default = 1.0
[[falloff.field]]
key = "most"
kind = "percent"
default = 1.0
[[falloff.field]]
key = "flip"
kind = "check"
"#
    )
}

/// The weight goes from 0 at Y 0 to Most at Y Top.
pub(crate) fn ramp(call: &WeightsCall) -> Result<Vec<u8>> {
    assert_eq!(call.callback, "ramp");
    let (top, most) = (&call.values["top"], &call.values["most"]);
    let (top, most) = (top.as_f64().unwrap(), most.as_f64().unwrap());
    if top > 100. {
        return Err("too high".into());
    }
    let sign = if call.values["flip"] == true { -1. } else { 1. };
    let weights = points(call)?.into_iter();
    let weights = weights.map(|[_, y, _]| sign * most * (y / top).clamp(0., 1.));
    Ok(weights.flat_map(f64::to_le_bytes).collect())
}

fn points(call: &WeightsCall) -> Result<Vec<[f64; 3]>> {
    let bytes = call.input.packet()?;
    let packet = Packet::read(&bytes)?;
    let entry = packet.find(MAIN, stream::POSITIONS).unwrap();
    Ok(packet.rows(entry)?.collect())
}

pub(crate) fn on(kit: &str, more: &str, runner: Box<WeightsRunner>) -> (KitFalloffs, KitFalloff) {
    let contract = KitContract::parse(&manifest(kit, more)).unwrap();
    let falloffs = KitFalloffs::register(&contract.kit, &contract.falloffs, runner);
    let kind = kit_falloffs::named(&format!("falloff.kit.{kit}.ramp")).expect("just registered");
    (falloffs, kind.falloff())
}

/// `falloff` with one value changed.
fn with(mut falloff: KitFalloff, key: &str, value: Value) -> KitFalloff {
    falloff.set(key, &value).unwrap();
    falloff
}

fn pick(e: &mut Editor, falloff: KitFalloff) -> Result<()> {
    e.dispatch(Command::SpatialFalloff(Some(Falloff::Kit(falloff))))
}

/// A cube from 0 to 1 in Polygon mode with nothing selected, so tools move
/// all of it.
fn cube() -> (Editor, u64) {
    let (mut e, id) = crate::mesh_stack_tools::with_base(
        operandi_core::cube_geometry(DVec3::ZERO, DVec3::ONE).unwrap(),
    );
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    let lowest = heights(&e, id).into_iter().fold(f64::MAX, f64::min);
    let mesh = e.scene.item(id).unwrap().mesh.open().clone();
    let raised = mesh.vertices.iter().map(|p| *p + DVec3::Y * -lowest);
    let raised = raised.map(|p| p.to_array()).collect();
    e.set_mesh_data(None, raised, None).unwrap();
    (e, id)
}

fn heights(e: &Editor, id: u64) -> Vec<f64> {
    let mesh = e.scene.item(id).unwrap().mesh.open();
    mesh.vertices.iter().map(|p| p.y).collect()
}

/// The lowest and the highest point.
fn span(e: &Editor, id: u64) -> (f64, f64) {
    let heights = heights(e, id);
    let least = heights.iter().copied().fold(f64::MAX, f64::min);
    (least, heights.into_iter().fold(f64::MIN, f64::max))
}

fn raise(e: &mut Editor, by: f64) -> Result<()> {
    e.dispatch(Command::Preview(Parameters {
        delta: DVec3::Y * by,
        ..Default::default()
    }))
}

#[test]
fn a_live_tool_is_weighed_and_undone_as_one_step() {
    let (_kit, falloff) = on("live_ramp", "", Box::new(ramp));
    let (mut e, id) = cube();
    pick(&mut e, falloff).unwrap();
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    raise(&mut e, 2.).unwrap();
    assert_eq!(span(&e, id), (0., 3.));
    // Its values are edited while the tool is live.
    pick(&mut e, with(falloff, "top", json!(2.))).unwrap();
    assert_eq!(span(&e, id), (0., 2.));
    e.dispatch(Command::Drop).unwrap();
    assert_eq!(span(&e, id), (0., 2.));
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(span(&e, id), (0., 1.));
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(span(&e, id), (0., 2.));
}

#[test]
fn it_stacks_and_mixes_with_other_falloffs() {
    let (_kit, falloff) = on("mixed_ramp", "", Box::new(ramp));
    let half = with(falloff, "most", json!(0.5));
    let (mut e, id) = cube();
    pick(&mut e, half).unwrap();
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    raise(&mut e, 4.).unwrap();
    assert_eq!(span(&e, id), (0., 3.));
    for (mix, highest) in [(MixMode::Multiply, 2.), (MixMode::Add, 5.)] {
        let added = vec![(Falloff::Kit(half), mix)];
        e.dispatch(Command::AddedFalloffs(added)).unwrap();
        assert_eq!(span(&e, id), (0., highest), "{}", mix.label());
    }
    e.dispatch(Command::Cancel).unwrap();
    assert_eq!(span(&e, id), (0., 1.));
}

#[test]
fn a_signed_one_moves_points_the_other_way() {
    let (_kit, falloff) = on("signed_ramp", "signed = true", Box::new(ramp));
    let (_plain, plain) = on("unsigned_ramp", "", Box::new(ramp));
    let (mut e, id) = cube();
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    raise(&mut e, 0.25).unwrap();
    pick(&mut e, with(falloff, "flip", json!(true))).unwrap();
    assert_eq!(span(&e, id), (0., 0.75));
    let refused = pick(&mut e, with(plain, "flip", json!(true))).unwrap_err();
    assert!(refused.contains("weights go from 0 to 1"), "{refused}");
    assert_eq!(span(&e, id), (0., 0.75), "the falloff before stays");
}

/// A runner that keeps every call.
fn kept() -> (Box<WeightsRunner>, Arc<Mutex<Vec<WeightsCall>>>) {
    let calls: Arc<Mutex<Vec<WeightsCall>>> = Arc::default();
    let keep = calls.clone();
    let runner = move |call: &WeightsCall| {
        keep.lock().unwrap().push(call.clone());
        ramp(call)
    };
    (Box::new(runner), calls)
}

#[test]
fn the_kit_is_asked_once_for_the_same_weights() {
    // An idle background worker makes every kit forget its weights.
    let _alone = alone();
    let (runner, calls) = kept();
    let (_kit, falloff) = on("counted_ramp", "", runner);
    let (mut e, id) = cube();
    pick(&mut e, falloff).unwrap();
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    for by in 1..=30 {
        raise(&mut e, f64::from(by)).unwrap();
    }
    assert_eq!(span(&e, id), (0., 31.));
    assert_eq!(calls.lock().unwrap().len(), 1, "a drag asks once");
    pick(&mut e, with(falloff, "most", json!(0.5))).unwrap();
    raise(&mut e, 2.).unwrap();
    assert_eq!(calls.lock().unwrap().len(), 2, "new values, one more");
    let call = calls.lock().unwrap().last().unwrap().clone();
    assert_eq!(call.context, json!({"mode": "polygon"}));
    assert_eq!(call.values, json!({"top": 1.0, "most": 0.5, "flip": false}));
}

/// The item's place counts and its scale doesn't, as for Operandi's own;
/// with Use World Transforms both do.
#[test]
fn the_kit_gets_points_in_the_falloffs_own_space() {
    let (runner, calls) = kept();
    let (_kit, falloff) = on("placed_ramp", "", runner);
    let (_flat, placeless) = on("placeless_ramp", "space = \"none\"", {
        let calls = calls.clone();
        Box::new(move |call: &WeightsCall| {
            calls.lock().unwrap().push(call.clone());
            ramp(call)
        })
    });
    let (mut e, id) = cube();
    let item = e.scene.item_mut(id).unwrap();
    item.transform.translation = DVec3::new(0., 10., 0.);
    item.transform.scale = DVec3::splat(3.);
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    raise(&mut e, 1.).unwrap();
    let mut world = falloff;
    world.set_world(true);
    for (falloff, highest) in [(falloff, 11.), (world, 13.), (placeless, 1.)] {
        pick(&mut e, falloff).unwrap();
        let call = calls.lock().unwrap().last().unwrap().clone();
        let heights = points(&call).unwrap().into_iter().map(|p| p[1]);
        let space = falloff.space();
        assert_eq!(heights.fold(f64::MIN, f64::max), highest, "{space:?}");
    }
    // Without places there is no such switch.
    let mut still = placeless;
    still.set_world(true);
    assert_eq!(still, placeless);
}

#[test]
fn a_kit_that_is_off_leaves_its_falloff_out() {
    let (kit, falloff) = on("off_ramp", "", Box::new(ramp));
    let (mut e, id) = cube();
    pick(&mut e, falloff).unwrap();
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    raise(&mut e, 1.).unwrap();
    assert_eq!(span(&e, id), (0., 2.));
    drop(kit);
    raise(&mut e, 2.).unwrap();
    assert_eq!(span(&e, id), (2., 3.), "everything moves");
    // On again, with a value it hadn't before: the falloff goes on.
    let (_kit, now) = on("off_ramp", "hint = \"Newer\"", Box::new(ramp));
    raise(&mut e, 1.).unwrap();
    assert_eq!(span(&e, id), (0., 2.));
    assert!(now.same_kind(&falloff));
    e.dispatch(Command::Drop).unwrap();
}

#[test]
fn a_failing_function_changes_nothing() {
    let (_kit, falloff) = on("failing_ramp", "", Box::new(ramp));
    let (mut e, id) = cube();
    let before = e.scene.clone();
    pick(&mut e, falloff).unwrap();
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    raise(&mut e, 1.).unwrap();
    let refused = pick(&mut e, with(falloff, "top", json!(1000.))).unwrap_err();
    assert_eq!(refused, "Ramp: too high");
    assert_eq!(span(&e, id), (0., 2.), "the last good result stays");
    e.dispatch(Command::Cancel).unwrap();
    assert!(e.scene == before);
}

#[test]
fn an_answer_that_doesnt_fit_is_refused() {
    let few = |_: &WeightsCall| Ok(vec![0; 3 * size_of::<f64>()]);
    let none = |_: &WeightsCall| Ok(f64::NAN.to_le_bytes().repeat(8));
    let runners: [(&str, Box<WeightsRunner>, &str); 2] = [
        ("few_ramp", Box::new(few), "gave 3 weights for 8 points"),
        ("nan_ramp", Box::new(none), "gave point 0 the weight NaN"),
    ];
    for (kit, runner, said) in runners {
        let (_kit, falloff) = on(kit, "", runner);
        let (mut e, _) = cube();
        pick(&mut e, falloff).unwrap();
        e.dispatch(Command::Activate(Tool::Move)).unwrap();
        let refused = raise(&mut e, 1.).unwrap_err();
        assert!(refused.contains(said), "{refused}");
    }
}

/// One background worker at a time: it serves every kit that is on, and
/// clears what they remember when its own editor uses none.
fn alone() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Polls as the app does each frame until no kit owes weights.
fn wait_until_idle(background: &mut WeightsInBackground, e: &mut Editor) -> Vec<Weighed> {
    let mut seen = Vec::new();
    loop {
        let (wake, woken) = channel();
        match background.poll(e, move || {
            let _ = wake.send(());
        }) {
            Weighed::Idle => return seen,
            Weighed::Working => {}
            other => seen.push(other),
        }
        // Dropped without a word when nothing was started.
        let _ = woken.recv_timeout(PATIENCE);
    }
}

/// A runner that waits for a word before each answer.
fn gated() -> (Box<WeightsRunner>, Sender<()>) {
    let (go, gate): (Sender<()>, Receiver<()>) = channel();
    let gate = Mutex::new(gate);
    let runner = move |call: &WeightsCall| {
        gate.lock().unwrap().recv_timeout(PATIENCE).unwrap();
        ramp(call)
    };
    (Box::new(runner), go)
}

#[test]
fn a_slow_kit_never_holds_up_a_drag() {
    let _alone = alone();
    let (runner, go) = gated();
    let (_kit, falloff) = on("slow_ramp", "", runner);
    let (mut e, id) = cube();
    let mut background = WeightsInBackground::default();
    assert_eq!(background.poll(&mut e, || {}), Weighed::Idle);
    pick(&mut e, falloff).unwrap();
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    // None of these waits: the kit hasn't been told to go on.
    for by in [1., 2., 3.] {
        raise(&mut e, by).unwrap();
        assert_eq!(background.poll(&mut e, || {}), Weighed::Working);
        assert_eq!(span(&e, id), (0., 1.), "nothing moves without weights");
    }
    go.send(()).unwrap();
    assert_eq!(wait_until_idle(&mut background, &mut e), [Weighed::Shown]);
    assert_eq!(span(&e, id), (0., 4.));
    // New values: the last weights stay until the new ones are there.
    pick(&mut e, with(falloff, "top", json!(2.))).unwrap();
    assert_eq!(span(&e, id), (0., 4.));
    go.send(()).unwrap();
    assert_eq!(wait_until_idle(&mut background, &mut e), [Weighed::Shown]);
    assert_eq!(span(&e, id), (0., 2.5));
    e.dispatch(Command::Cancel).unwrap();
    assert_eq!(span(&e, id), (0., 1.));
}

#[test]
fn drop_waits_for_the_weights_it_keeps() {
    let _alone = alone();
    let (_kit, falloff) = on("settled_ramp", "", Box::new(ramp));
    let (mut e, id) = cube();
    let mut background = WeightsInBackground::default();
    background.poll(&mut e, || {});
    pick(&mut e, falloff).unwrap();
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    raise(&mut e, 2.).unwrap();
    assert_eq!(span(&e, id), (0., 1.));
    e.dispatch(Command::Drop).unwrap();
    assert_eq!(span(&e, id), (0., 3.));
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(span(&e, id), (0., 1.));
}

#[test]
fn a_failure_in_the_background_is_told_once() {
    let _alone = alone();
    let (_kit, falloff) = on("late_ramp", "", Box::new(ramp));
    let (mut e, id) = cube();
    let mut background = WeightsInBackground::default();
    background.poll(&mut e, || {});
    pick(&mut e, falloff).unwrap();
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    raise(&mut e, 1.).unwrap();
    wait_until_idle(&mut background, &mut e);
    pick(&mut e, with(falloff, "top", json!(1000.))).unwrap();
    let seen = wait_until_idle(&mut background, &mut e);
    assert_eq!(seen, [Weighed::Failed("Ramp: too high".into())]);
    assert_eq!(span(&e, id), (0., 2.));
    // What can't be weighed isn't kept.
    for _ in 0..2 {
        assert!(e.dispatch(Command::Drop).is_err());
    }
    let seen = wait_until_idle(&mut background, &mut e);
    assert_eq!(seen, [], "and not told again");
    pick(&mut e, falloff).unwrap();
    wait_until_idle(&mut background, &mut e);
    e.dispatch(Command::Drop).unwrap();
    assert_eq!(span(&e, id), (0., 2.));
}

#[test]
fn a_falloff_that_is_gone_says_nothing_more() {
    let _alone = alone();
    let (go, gate) = channel::<()>();
    let gate = Mutex::new(gate);
    let runner = move |_: &WeightsCall| {
        gate.lock().unwrap().recv_timeout(PATIENCE).unwrap();
        Err("too late".to_owned())
    };
    let (_kit, falloff) = on("gone_ramp", "", Box::new(runner));
    let (mut e, _) = cube();
    let (mut other, _) = cube();
    let mut background = WeightsInBackground::default();
    background.poll(&mut e, || {});
    pick(&mut e, falloff).unwrap();
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    raise(&mut e, 1.).unwrap();
    // A window without a kit's falloff takes no part.
    let mut elsewhere = WeightsInBackground::default();
    assert_eq!(elsewhere.poll(&mut other, || {}), Weighed::Idle);
    raise(&mut e, 2.).unwrap();
    assert_eq!(background.poll(&mut e, || {}), Weighed::Working);
    e.dispatch(Command::SpatialFalloff(None)).unwrap();
    go.send(()).unwrap();
    let seen = wait_until_idle(&mut background, &mut e);
    let failed = |w: &Weighed| matches!(w, Weighed::Failed(_));
    assert!(!seen.iter().any(failed), "{seen:?}");
}

/// The example kit's manifest: a middle to move and a side per axis.
#[test]
fn handles_set_the_values_they_name() {
    let text = include_str!("../../../examples/kits/box_falloff/kit.toml");
    let contract =
        KitContract::parse(&text.replace("[runtime]\npython = \"box.py\"\n", "")).unwrap();
    let nothing = |_: &WeightsCall| Err("not asked".to_owned());
    let _kit = KitFalloffs::register(&contract.kit, &contract.falloffs, Box::new(nothing));
    let kind = kit_falloffs::named("falloff.kit.box_falloff.box").unwrap();
    let falloff = kind.falloff();
    let places = |f: &KitFalloff| f.handles().iter().map(|h| h.place).collect::<Vec<_>>();
    let half = DVec3::splat(0.5);
    let sides = [DVec3::X * 0.5, DVec3::Y * 0.5, DVec3::Z * 0.5];
    assert_eq!(places(&falloff)[0], DVec3::ZERO);
    assert_eq!(places(&falloff)[1..], sides);
    // The middle takes the sides along.
    let step = DVec3::new(1., 2., 3.);
    let moved = falloff.moved(0, step).unwrap();
    assert_eq!(places(&moved)[1..], sides.map(|side| side + step));
    assert_eq!(moved.get("sizeX"), Some(json!(0.5)));
    // A side goes along its axis only, and stops at the middle.
    let wide = moved.moved(1, DVec3::ONE).unwrap();
    assert_eq!(wide.get("sizeX"), Some(json!(1.5)));
    assert_eq!(wide.get("sizeY"), Some(json!(0.5)));
    let flat = moved.moved(2, DVec3::Y * -9.).unwrap();
    assert_eq!(flat.get("sizeY"), Some(json!(0.)));
    assert!(falloff.moved(4, step).is_none());
    let outline = operandi_core::kits::kit_falloff_handles::KitOutline::Box(step, half);
    assert_eq!(moved.outlines(), [outline]);
}

#[test]
fn a_typed_line_picks_sets_and_takes_it_away() {
    let (kit, falloff) = on("typed_ramp", "", Box::new(ramp));
    let name = "falloff.kit.typed_ramp.ramp";
    let line = |text: &str| kit_falloff_line(text).expect("a kit falloff's line");
    let is = |text: &str, falloff: KitFalloff, mix, on| {
        let expected = SculptLine::Falloff {
            falloff: Falloff::Kit(falloff),
            mix,
            on,
        };
        assert_eq!(line(text), expected, "{text}");
    };
    is(
        &format!("tool.set {name} on"),
        falloff,
        MixMode::Multiply,
        Some(true),
    );
    is(
        &format!("tool.set {name} ?"),
        falloff,
        MixMode::Multiply,
        None,
    );
    let mut set = with(with(falloff, "top", json!(2.5)), "flip", json!(true));
    set.set_world(true);
    let typed = format!("{name} top:2.5 flip:on world:true mix:add");
    is(&typed, set, MixMode::Add, Some(true));
    for (text, said) in [
        (format!("{name} top:high"), "top"),
        (format!("{name} width:1"), "has no value width"),
        (format!("{name} 1"), "as key:value"),
        ("falloff.kit.nobody.ramp".into(), "No kit that is on"),
    ] {
        match line(&text) {
            SculptLine::Usage(why) => assert!(why.contains(said), "{text}: {why}"),
            other => panic!("{text}: {other:?}"),
        }
    }
    assert!(kit_falloff_line("falloff.linear").is_none());
    assert!(kit_falloff_line("tool.set falloff.radial on").is_none());
    // One whose kit is off can still be taken away.
    drop(kit);
    is(
        &format!("tool.set {name} off"),
        falloff,
        MixMode::Multiply,
        Some(false),
    );
    assert!(matches!(
        line(&format!("tool.set {name} on")),
        SculptLine::Usage(_)
    ));
}

#[test]
fn a_manifest_says_what_is_wrong() {
    let refusal = |more: &str| KitContract::parse(&manifest("refused", more)).unwrap_err();
    let handle = |inside: &str| format!("handle = [{{ {inside} }}]");
    for (more, said) in [
        ("space = \"moon\"".into(), "unknown variant `moon`"),
        ("colour = 1".into(), "unknown field `colour`"),
        (
            format!(
                "space = \"none\"\n{}",
                handle("kind = \"distance\", field = \"top\"")
            ),
            "has no places",
        ),
        (
            handle("kind = \"point\", field = \"top\""),
            "a point handle sets 3 of the falloff's values",
        ),
        (
            handle("kind = \"distance\", field = \"most\""),
            "most is a percent",
        ),
        (
            handle("kind = \"distance\", field = \"depth\""),
            "depth, which isn't a value",
        ),
    ] {
        let error = refusal(&more);
        assert!(error.contains(said), "{more}: {error}");
    }
    for key in ["type", "mix", "world"] {
        let text = manifest("refused", "").replace("\"top\"", &format!("\"{key}\""));
        let error = KitContract::parse(&text).unwrap_err();
        assert!(error.contains("every falloff has its own"), "{error}");
    }
}
