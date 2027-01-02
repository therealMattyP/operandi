//! Sticky Drop key (drop_hold.rs): tap Q to drop the tool; hold it to
//! suspend the tool, pick, and let go to bring the tool back.
use crate::tests::{box_app, draw, pointer};
use crate::*;

const SIZE: Vec2 = vec2(1440., 900.);

pub(super) struct Rig {
    pub(super) a: Operandi,
    ctx: Context,
}

pub(super) fn key_event(key: Key, pressed: bool, repeat: bool) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat,
        modifiers: Modifiers::NONE,
    }
}

impl Rig {
    /// Polygon mode, one face selected, Move live.
    pub(super) fn new() -> Self {
        let ctx = Context::default();
        theme::install(&ctx);
        let mut a = box_app();
        a.run(Command::Mode(Mode::Polygon));
        a.editor.scene.selection.faces = vec![0].into();
        a.editor.history.undo.clear();
        let mut rig = Self { a, ctx };
        rig.frame(vec![]);
        rig.a.activate(Tool::Move);
        rig.frame(vec![]);
        rig
    }
    pub(super) fn frame(&mut self, events: Vec<Event>) {
        draw(&mut self.a, &self.ctx, SIZE, events);
    }
    pub(super) fn press(&mut self, key: Key) {
        let at = self.corner();
        self.frame(vec![Event::PointerMoved(at), key_event(key, true, false)]);
    }
    pub(super) fn release(&mut self, key: Key) {
        self.frame(vec![key_event(key, false, false)]);
        self.frame(vec![]);
    }
    /// Away from the mesh and every handle.
    pub(super) fn corner(&self) -> Pos2 {
        self.a.viewport_rect.left_top() + vec2(80., 80.)
    }
    pub(super) fn click_corner(&mut self) {
        let at = self.corner();
        self.frame(vec![pointer(at, true, Modifiers::NONE)]);
        self.frame(vec![pointer(at, false, Modifiers::NONE)]);
        self.frame(vec![]);
    }
    fn drag_held(&mut self) {
        let from = self.corner();
        self.frame(vec![pointer(from, true, Modifiers::NONE)]);
        for step in 1..=4 {
            self.frame(vec![Event::PointerMoved(
                from + vec2(15. * step as f32, 15. * step as f32),
            )]);
        }
    }
    fn drag_release(&mut self) {
        let to = self.corner() + vec2(60., 60.);
        self.frame(vec![pointer(to, false, Modifiers::NONE)]);
        self.frame(vec![]);
    }
    pub(super) fn tool(&self) -> Option<Tool> {
        self.a.editor.session.live.as_ref().map(|l| l.tool)
    }
}

#[test]
fn a_tap_drops_the_tool() {
    let mut r = Rig::new();
    assert_eq!(r.tool(), Some(Tool::Move));
    r.press(Key::Q);
    assert_eq!(r.tool(), None, "{}", r.a.status);
    r.release(Key::Q);
    assert_eq!(r.tool(), None, "a tap leaves the tool dropped");
}

#[test]
fn a_slow_tap_with_nothing_picked_still_drops() {
    let mut r = Rig::new();
    r.press(Key::Q);
    for _ in 0..30 {
        r.frame(vec![key_event(Key::Q, true, true)]);
    }
    r.release(Key::Q);
    assert_eq!(r.tool(), None);
}

#[test]
fn holding_suspends_the_tool_and_release_brings_it_back() {
    let mut r = Rig::new();
    r.press(Key::Q);
    assert_eq!(r.tool(), None, "suspended while held");
    r.click_corner();
    assert_eq!(r.tool(), None, "clicks select while the key is down");
    r.release(Key::Q);
    assert_eq!(r.tool(), Some(Tool::Move), "back on release");
}

#[test]
fn a_click_inside_one_slow_frame_counts() {
    let mut r = Rig::new();
    r.press(Key::Q);
    let at = r.corner();
    r.frame(vec![
        pointer(at, true, Modifiers::NONE),
        pointer(at, false, Modifiers::NONE),
    ]);
    r.release(Key::Q);
    assert_eq!(r.tool(), Some(Tool::Move), "back on release");
}

#[test]
fn the_tool_comes_back_on_the_new_selection() {
    let mut r = Rig::new();
    r.press(Key::Q);
    // A selection shortcut while held (Shift+Up grows the selection).
    r.a.drop_hold_key_used();
    r.a.editor.scene.selection.faces = vec![1].into();
    r.release(Key::Q);
    assert_eq!(r.tool(), Some(Tool::Move));
    let expected: Vec<u32> = vec![1];
    assert_eq!(
        r.a.editor
            .scene
            .selection
            .faces
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        expected
    );
}

#[test]
fn releasing_mid_drag_waits_for_the_drag() {
    let mut r = Rig::new();
    r.press(Key::Q);
    r.drag_held();
    r.release(Key::Q);
    assert_eq!(r.tool(), None, "the drag is still going");
    r.drag_release();
    assert_eq!(r.tool(), Some(Tool::Move));
}

#[test]
fn another_tool_picked_during_the_hold_stays() {
    let mut r = Rig::new();
    r.press(Key::Q);
    r.click_corner();
    r.a.activate(Tool::Rotate);
    r.frame(vec![]);
    r.release(Key::Q);
    assert_eq!(r.tool(), Some(Tool::Rotate));
}

#[test]
fn escape_is_a_plain_drop() {
    let mut r = Rig::new();
    r.press(Key::Escape);
    assert_eq!(r.tool(), None, "{}", r.a.status);
    r.click_corner();
    r.release(Key::Escape);
    assert_eq!(r.tool(), None, "Esc doesn't suspend");
}

#[test]
fn the_key_toggles_preference_turns_it_off() {
    let mut r = Rig::new();
    r.a.input_preferences.key_toggles = false;
    r.press(Key::Q);
    r.click_corner();
    r.release(Key::Q);
    assert_eq!(r.tool(), None, "off: Q only drops");
}
