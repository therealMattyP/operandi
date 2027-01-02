//! Tap Space for Tool Properties, hold it for the Dynamic Toolbox
//! (tap_hold.rs).
use super::tap_hold::HOLD_SECONDS;
use crate::form_editor::dynamic::OPEN_LINE;
use crate::panel_popover::{PopPanel, line_panel};
use crate::tests::{draw, pointer};
use crate::*;

const SIZE: Vec2 = vec2(1440., 900.);
/// egui's own step when a frame carries no time.
const FRAME: f64 = 1. / 60.;

struct Rig {
    a: Operandi,
    ctx: Context,
}

impl Rig {
    /// The Model layout with a box, the tool bar in `mode` and the pointer
    /// over the view.
    fn new(mode: &str) -> Self {
        let root = crate::layouts_tests::data_root();
        let ctx = Context::default();
        let mut a = crate::layouts_tests::launch(&root, &ctx);
        a.activate(Tool::Box);
        a.run(Command::Preview(Parameters {
            size: DVec3::splat(2.),
            ..Default::default()
        }));
        a.run(Command::Apply);
        a.run(Command::Drop);
        a.input_preferences.space_offered = true;
        a.execute(&format!("operandi.toolbox.mode {mode}"));
        let mut r = Rig { a, ctx };
        r.idle();
        let at = r.a.viewport_rect.center() - vec2(200., 200.);
        r.frame(vec![Event::PointerMoved(at)]);
        r
    }

    fn frame(&mut self, events: Vec<Event>) {
        draw(&mut self.a, &self.ctx, SIZE, events);
    }

    fn idle(&mut self) {
        for _ in 0..3 {
            self.frame(vec![]);
        }
    }

    fn space(&mut self, pressed: bool) {
        self.frame(vec![space_event(pressed)]);
    }

    /// Keeps Space down past the hold time, with the system's repeats.
    fn hold(&mut self) {
        self.space(true);
        for _ in 0..(HOLD_SECONDS / FRAME) as usize + 3 {
            self.space(true);
        }
    }

    fn release(&mut self) {
        self.space(false);
        self.idle();
    }

    fn tap(&mut self) {
        self.space(true);
        self.release();
    }

    fn click(&mut self, at: Pos2) {
        self.frame(vec![Event::PointerMoved(at)]);
        self.frame(vec![pointer(at, true, Modifiers::NONE)]);
        self.frame(vec![pointer(at, false, Modifiers::NONE)]);
        self.frame(vec![]);
    }

    fn toolbox(&self) -> bool {
        self.a.panel_popover_open(&panel())
    }

    fn toolbox_rect(&self) -> Rect {
        let open = self.a.panel_popovers.active.as_ref().expect("open");
        open.rect.expect("drawn")
    }

    fn props(&self) -> bool {
        self.a.toolbar.popout_rect.is_some()
    }

    fn tool(&self) -> Option<Tool> {
        self.a.editor.session.live.as_ref().map(|l| l.tool)
    }
}

fn panel() -> PopPanel {
    line_panel(OPEN_LINE).unwrap()
}

fn space_event(pressed: bool) -> Event {
    Event::Key {
        key: Key::Space,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

#[test]
fn a_tap_shows_and_hides_tool_properties_only() {
    let mut r = Rig::new("compact");
    r.tap();
    assert!(r.props(), "the item's, with no tool on");
    assert!(!r.toolbox());
    r.tap();
    assert!(!r.props());
    // Both halves in one slow frame.
    r.frame(vec![space_event(true), space_event(false)]);
    r.idle();
    assert!(r.props());
    assert!(!r.toolbox());
}

#[test]
fn a_tap_reported_late_by_a_slow_frame_is_still_a_tap() {
    let mut r = Rig::new("compact");
    r.space(true);
    r.a.tap_hold.as_mut().unwrap().since -= 2. * HOLD_SECONDS;
    r.release();
    assert!(r.props());
    assert!(!r.toolbox());
}

#[test]
fn a_hold_shows_the_toolbox_until_release_with_or_without_a_tool() {
    let mut r = Rig::new("compact");
    for tool in [None, Some(Tool::Move)] {
        if let Some(tool) = tool {
            r.a.activate(tool);
            r.idle();
        }
        let props = r.props();
        r.space(true);
        assert!(!r.toolbox(), "not yet");
        r.hold();
        assert!(r.toolbox(), "{tool:?}");
        assert_eq!(r.props(), props, "{tool:?}: as it was");
        r.release();
        assert!(!r.toolbox(), "{tool:?}");
        assert_eq!(r.props(), props, "{tool:?}: a hold is not a tap");
        assert_eq!(r.tool(), tool);
    }
}

#[test]
fn a_tool_clicked_while_holding_starts_and_its_properties_wait() {
    let mut r = Rig::new("compact");
    r.hold();
    r.idle();
    let inside = r.toolbox_rect();
    let button = r.a.toolbox_rects["Bevel"];
    assert!(inside.contains_rect(button), "{inside:?} {button:?}");
    r.click(button.center());
    assert_eq!(r.tool(), Some(Tool::Bevel), "{}", r.a.status);
    r.idle();
    assert!(r.toolbox(), "stays until the release");
    assert!(!r.props(), "wait for the release");
    r.release();
    assert!(!r.toolbox());
    assert!(r.props(), "then they show");
    r.idle();
    assert!(r.props(), "and stay");
    r.tap();
    assert!(!r.props(), "a tap still hides them");
    r.tap();
    r.a.run(Command::Drop);
    r.idle();
    assert!(!r.props(), "gone with the tool");
}

#[test]
fn a_click_still_down_at_the_release_finishes() {
    let mut r = Rig::new("compact");
    r.hold();
    r.idle();
    let at = r.a.toolbox_rects["Bevel"].center();
    r.frame(vec![Event::PointerMoved(at)]);
    r.frame(vec![pointer(at, true, Modifiers::NONE)]);
    r.space(false);
    r.frame(vec![]);
    assert!(r.toolbox(), "the click is still going");
    r.frame(vec![pointer(at, false, Modifiers::NONE)]);
    r.idle();
    assert_eq!(r.tool(), Some(Tool::Bevel));
    assert!(!r.toolbox());
}

#[test]
fn a_toolbox_that_was_open_is_left_alone() {
    let mut r = Rig::new("compact");
    r.a.execute(OPEN_LINE);
    r.idle();
    r.hold();
    assert!(r.toolbox());
    r.release();
    assert!(r.toolbox());
    assert!(!r.props(), "nor does the hold count as a tap");
}

#[test]
fn its_own_key_during_the_hold_keeps_it_open() {
    let mut r = Rig::new("compact");
    r.hold();
    r.a.execute(OPEN_LINE);
    r.release();
    assert!(r.toolbox());
    r.a.execute(OPEN_LINE);
    assert!(!r.toolbox(), "and then closes it as always");
}

#[test]
fn clicks_outside_leave_it_and_dragging_it_does_not_pin_it() {
    let mut r = Rig::new("compact");
    r.hold();
    r.idle();
    let rect = r.toolbox_rect();
    r.click(pos2(rect.left() - 60., rect.top() + 40.));
    assert!(r.toolbox(), "a click in the view");
    let strip = pos2(rect.center().x, rect.top() + 14.);
    r.frame(vec![Event::PointerMoved(strip)]);
    r.frame(vec![pointer(strip, true, Modifiers::NONE)]);
    for step in 1..=4 {
        let by = vec2(10. * step as f32, 0.);
        r.frame(vec![Event::PointerMoved(strip + by)]);
    }
    r.frame(vec![pointer(strip + vec2(40., 0.), false, Modifiers::NONE)]);
    r.idle();
    assert!(r.toolbox_rect().left() > rect.left() + 20., "it moved");
    r.release();
    assert!(!r.toolbox());
}

#[test]
fn its_circle_keeps_it_open() {
    let mut r = Rig::new("compact");
    r.hold();
    r.idle();
    let rect = r.toolbox_rect();
    r.click(pos2(rect.right() - 15., rect.top() + 16.));
    r.release();
    assert!(r.toolbox());
}

#[test]
fn leaving_the_window_ends_the_hold() {
    let mut r = Rig::new("compact");
    r.hold();
    r.frame(vec![Event::WindowFocused(false)]);
    r.idle();
    assert!(!r.toolbox());
    r.space(true);
    r.frame(vec![Event::WindowFocused(false)]);
    r.idle();
    assert!(!r.toolbox() && !r.props(), "not a tap either");
}

#[test]
fn a_text_field_gets_the_space() {
    let mut r = Rig::new("compact");
    r.a.activate(Tool::Move);
    r.idle();
    let field = r.a.field_rects["delta0"];
    r.click(pos2(field.left() + 12., field.center().y));
    assert!(r.a.text_editor_focused(&r.ctx));
    r.hold();
    assert!(!r.toolbox());
    r.release();
    assert!(r.props(), "not a tap either");
}

#[test]
fn key_toggles_off_leaves_only_the_tap() {
    let mut r = Rig::new("compact");
    r.a.input_preferences.key_toggles = false;
    r.hold();
    assert!(r.props(), "on the press");
    assert!(!r.toolbox());
    r.release();
    assert!(r.props());
}

/// The hold stays on Space when Mini Properties moves to another key
/// (the maintainer, 2026-12-29).
#[test]
fn the_hold_stays_on_space_when_mini_properties_moves() {
    use super::space_mode_keys::{NEXT_MODE_ACTION, SpaceAnswer};
    for next_mode_on_space in [true, false] {
        let mut r = Rig::new("compact");
        if next_mode_on_space {
            r.a.answer_space_offer(SpaceAnswer::SelectionModes);
        } else {
            r.a.bindings
                .insert(mini_properties::ACTION.into(), "Ctrl+Shift+M".into());
        }
        r.a.run(Command::Mode(Mode::Polygon));
        r.a.activate(Tool::Move);
        r.idle();
        r.hold();
        assert!(r.toolbox(), "{next_mode_on_space}");
        r.release();
        assert!(!r.toolbox());
        assert_eq!(r.tool(), Some(Tool::Move), "a hold is not a tap");
        assert_eq!(r.a.editor.scene.selection.mode, Mode::Polygon);
        assert_eq!(
            r.a.bindings[NEXT_MODE_ACTION] == "Space",
            next_mode_on_space
        );
    }
}

#[test]
fn another_command_on_space_keeps_its_tap_and_the_hold() {
    let mut r = Rig::new("compact");
    r.a.bindings
        .insert(mini_properties::ACTION.into(), String::new());
    r.a.bindings.insert("Edges".into(), "Space".into());
    r.a.run(Command::Mode(Mode::Polygon));
    r.idle();
    r.hold();
    assert!(r.toolbox());
    r.release();
    assert!(!r.toolbox());
    assert_eq!(r.a.editor.scene.selection.mode, Mode::Polygon, "not a tap");
    r.tap();
    assert_eq!(r.a.editor.scene.selection.mode, Mode::Edge);
    // With no hold on Space the command acts on the press again.
    r.a.bindings
        .insert(super::hold_keys::SHOW_TOOLBOX.into(), String::new());
    r.a.run(Command::Mode(Mode::Polygon));
    r.idle();
    r.space(true);
    assert_eq!(r.a.editor.scene.selection.mode, Mode::Edge);
    r.hold();
    assert!(!r.toolbox());
}
