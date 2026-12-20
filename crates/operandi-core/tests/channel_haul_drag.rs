//! Channel Haul's drag (FreeHaul stage 1): `operandi.channel.setValues`
//! is one undo step through the single-edit checks, and a drag previews
//! with no history at all, records ONE line on release, nothing when the
//! values end where they started, and leaves the scene and history as
//! they were on cancel or when anything else arrives mid-drag.
use operandi_core::animation::{self, ChannelKey, HaulRate};
use operandi_core::haul::Button;
use operandi_core::*;

/// One pixel moves a channel by this much in these tests.
const PER_PX: f64 = 0.01;
const SMOOTH: HaulRate = HaulRate {
    per_px: PER_PX,
    whole: false,
};

fn rate(_: &Scene, _: &ChannelKey) -> HaulRate {
    SMOOTH
}
fn ok(e: &mut Editor, text: &str) {
    command_line::run_line(e, text)
        .expect("a headless command line")
        .unwrap_or_else(|err| panic!("{text}: {err}"));
}
fn err(e: &mut Editor, text: &str) -> String {
    command_line::run_line(e, text)
        .expect("a headless command line")
        .expect_err(text)
}
fn value(e: &Editor, k: &ChannelKey) -> f64 {
    animation::read(&e.scene, k).unwrap()
}

/// A mesh with pos.X and pos.Y selected as channels and Channel Haul on.
fn hauling() -> (Editor, ChannelKey, ChannelKey) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let id = e.scene.active().unwrap().id;
    let (x, y) = (ChannelKey::new(id, "pos.X"), ChannelKey::new(id, "pos.Y"));
    e.select_channels(&[x.clone(), y.clone()], false);
    e.dispatch(Command::ArmChannelHaul).unwrap();
    (e, x, y)
}

#[test]
fn set_values_is_one_step_and_nothing_when_unchanged() {
    let (mut e, x, y) = hauling();
    let steps = e.history.undo.len();
    let text = format!(
        "operandi.channel.setValues channels:{},{} values:0.5,-2",
        x.text(),
        y.text()
    );
    ok(&mut e, &text);
    assert_eq!((value(&e, &x), value(&e, &y)), (0.5, -2.));
    assert_eq!(e.history.undo.len(), steps + 1, "one step");
    ok(&mut e, &text);
    assert_eq!(e.history.undo.len(), steps + 1, "no step when unchanged");
    e.dispatch(Command::Undo).unwrap();
    assert_eq!((value(&e, &x), value(&e, &y)), (0., 0.));
}

#[test]
fn set_values_refuses_locked_channels_and_bad_lists() {
    let (mut e, x, y) = hauling();
    ok(
        &mut e,
        &format!("operandi.channel.lock channels:{} lock:true", y.text()),
    );
    let steps = e.history.undo.len();
    let why = err(
        &mut e,
        &format!(
            "operandi.channel.setValues channels:{},{} values:1,1",
            x.text(),
            y.text()
        ),
    );
    assert!(why.contains("locked"), "{why}");
    assert_eq!(value(&e, &x), 0., "the whole command is refused");
    let why = err(
        &mut e,
        &format!(
            "operandi.channel.setValues channels:{} values:1,2",
            x.text()
        ),
    );
    assert!(why.contains("one value per channel"), "{why}");
    assert_eq!(e.history.undo.len(), steps);
}

#[test]
fn a_drag_previews_without_history_and_records_one_line() {
    let (mut e, x, y) = hauling();
    // Something to redo: a drag's preview must not clear it.
    ok(
        &mut e,
        &format!("operandi.channel.setValues channels:{} values:3", y.text()),
    );
    e.dispatch(Command::Undo).unwrap();
    let (steps, redo) = (e.history.undo.len(), e.history.redo.len());
    assert!(redo > 0);
    assert!(e.channel_haul_press(Button::Left, [100., 100.], &rate));
    assert!(!e.backup_ready(), "a held drag isn't committed work");
    for px in [110., 150., 200.] {
        assert!(e.channel_haul_motion([px, 101.], 1., &operandi_core::haul::Feel::EVEN));
        assert_eq!(e.history.undo.len(), steps, "no checkpoint mid-drag");
        assert_eq!(e.history.redo.len(), redo, "redo kept mid-drag");
    }
    assert!((value(&e, &x) - 100. * PER_PX).abs() < 1e-9);
    assert!(
        (value(&e, &y) - 100. * PER_PX).abs() < 1e-9,
        "both channels"
    );
    let line = e.channel_haul_release().expect("a change to record");
    assert_eq!(value(&e, &x), 0., "release hands back the start scene");
    assert!(line.starts_with("operandi.channel.setValues "), "{line}");
    ok(&mut e, &line);
    assert_eq!(e.history.undo.len(), steps + 1, "ONE step for the drag");
    assert!((value(&e, &x) - 1.).abs() < 1e-9);
    assert!(e.backup_ready());
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(value(&e, &x), 0.);
}

#[test]
fn a_drag_back_to_the_start_records_nothing() {
    let (mut e, x, _) = hauling();
    assert!(e.channel_haul_press(Button::Left, [100., 100.], &rate));
    e.channel_haul_motion([160., 100.], 1., &operandi_core::haul::Feel::EVEN);
    e.channel_haul_motion([100., 100.], 1., &operandi_core::haul::Feel::EVEN);
    assert_eq!(value(&e, &x), 0.);
    assert_eq!(e.channel_haul_release(), None);
}

#[test]
fn cancel_and_interruptions_leave_scene_and_history_as_they_were() {
    let (mut e, x, _) = hauling();
    let steps = e.history.undo.len();
    let drag = |e: &mut Editor| {
        assert!(e.channel_haul_press(Button::Left, [0., 0.], &rate));
        e.channel_haul_motion([80., 0.], 1., &operandi_core::haul::Feel::EVEN);
        assert!(value(e, &x) > 0.);
    };
    drag(&mut e);
    e.cancel_channel_haul_drag();
    assert_eq!(value(&e, &x), 0.);
    // A command arriving mid-drag cancels the drag first.
    drag(&mut e);
    let id = x.item;
    ok(&mut e, &format!("select.item item:{id}"));
    assert_eq!(value(&e, &x), 0.);
    assert_eq!(e.channel_haul_release(), None, "no drag left");
    let steps = e.history.undo.len().max(steps);
    // So does a time change.
    drag(&mut e);
    e.set_current_time(e.scene.time.current, false).unwrap();
    assert_eq!(value(&e, &x), 0.);
    assert_eq!(e.history.undo.len(), steps, "the drag left no step");
    assert!(e.session.channel_haul.is_some(), "the tool stays on");
}

#[test]
fn drop_mid_drag_cancels_it_and_turns_the_tool_off() {
    let (mut e, x, _) = hauling();
    assert!(e.channel_haul_press(Button::Left, [0., 0.], &rate));
    e.channel_haul_motion([80., 0.], 1., &operandi_core::haul::Feel::EVEN);
    e.dispatch(Command::Drop).unwrap();
    assert_eq!(value(&e, &x), 0.);
    assert!(e.session.channel_haul.is_none());
}

#[test]
fn an_unassigned_button_or_a_locked_channel_starts_nothing() {
    let (mut e, x, y) = hauling();
    assert!(!e.channel_haul_press(Button::Middle, [0., 0.], &rate));
    ok(
        &mut e,
        &format!(
            "operandi.channel.lock channels:{},{} lock:true",
            x.text(),
            y.text()
        ),
    );
    assert!(!e.channel_haul_press(Button::Left, [0., 0.], &rate));
}

#[test]
fn assigned_axes_move_only_their_channels() {
    let (mut e, x, y) = hauling();
    ok(
        &mut e,
        &format!(
            "operandi.channel.haulAssign channels:{} button:left axis:up",
            y.text()
        ),
    );
    assert!(e.channel_haul_press(Button::Left, [0., 0.], &rate));
    // Up is negative screen y: 50 px up.
    e.channel_haul_motion([1., -50.], 1., &operandi_core::haul::Feel::EVEN);
    assert_eq!(value(&e, &x), 0., "sideways channel stays");
    assert!((value(&e, &y) - 50. * PER_PX).abs() < 1e-9);
}

#[test]
fn a_speed_change_applies_from_then_on_without_a_jump() {
    let (mut e, x, _) = hauling();
    assert!(e.channel_haul_press(Button::Left, [0., 0.], &rate));
    e.channel_haul_motion([10., 0.], 1., &operandi_core::haul::Feel::EVEN);
    let before = value(&e, &x);
    // Shift goes down: the value doesn't move until the pointer does.
    e.channel_haul_motion([10., 0.], 10., &operandi_core::haul::Feel::EVEN);
    assert_eq!(value(&e, &x), before, "no jump");
    e.channel_haul_motion([20., 0.], 10., &operandi_core::haul::Feel::EVEN);
    assert!((value(&e, &x) - (10. + 100.) * PER_PX).abs() < 1e-9);
}

#[test]
fn whole_rates_round() {
    let (mut e, x, _) = hauling();
    let whole = |_: &Scene, _: &ChannelKey| HaulRate {
        per_px: 0.1,
        whole: true,
    };
    assert!(e.channel_haul_press(Button::Left, [0., 0.], &whole));
    e.channel_haul_motion([24., 0.], 1., &operandi_core::haul::Feel::EVEN);
    assert_eq!(value(&e, &x), 2.);
}

/// Opt-in timing for 1, 10, 100 and 1,000 hauled channels: one preview
/// frame and the release's one command. Run with
/// `cargo test --release --workspace -- channel_haul_drag::speed_probe --ignored --nocapture`.
#[test]
#[ignore]
fn speed_probe() {
    for n in [1usize, 10, 100, 1000] {
        let mut e = Editor::default();
        let mut keys = Vec::new();
        while keys.len() < n {
            e.dispatch(Command::NewMesh).unwrap();
            let id = e.scene.active().unwrap().id;
            for c in ["pos.X", "pos.Y", "pos.Z", "rot.X", "rot.Y", "rot.Z"] {
                keys.push(ChannelKey::new(id, c));
            }
        }
        keys.truncate(n);
        e.select_channels(&keys, false);
        e.dispatch(Command::ArmChannelHaul).unwrap();
        assert!(e.channel_haul_press(Button::Left, [0., 0.], &rate));
        let frames = 20;
        let start = std::time::Instant::now();
        for f in 1..=frames {
            e.channel_haul_motion([f as f32 * 5., 0.], 1., &operandi_core::haul::Feel::EVEN);
        }
        let frame = start.elapsed() / frames;
        let start = std::time::Instant::now();
        let line = e.channel_haul_release().unwrap();
        command_line::run_line(&mut e, &line).unwrap().unwrap();
        let commit = start.elapsed();
        println!("{n:>5} channels: {frame:?} per preview frame, {commit:?} release");
    }
}
