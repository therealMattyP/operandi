//! Preferences > Input > Keys > Space Bar: Drop Tool and Change Mode
//! (space_tap.rs, issue #2653).
use super::space_tap::SpaceTap;
use crate::tests::{box_app, draw};
use crate::*;

const SIZE: Vec2 = vec2(1440., 900.);

struct Rig {
    a: Operandi,
    ctx: Context,
}

impl Rig {
    /// Polygon mode with one face selected, no tool on.
    fn new(tap: SpaceTap) -> Self {
        let ctx = Context::default();
        theme::install(&ctx);
        let mut a = box_app();
        a.input_preferences.space_offered = true;
        a.input_preferences.space_tap = tap;
        a.run(Command::Mode(Mode::Polygon));
        a.editor.scene.selection.faces = vec![0].into();
        let mut r = Self { a, ctx };
        r.frame(vec![]);
        r
    }
    fn frame(&mut self, events: Vec<Event>) {
        draw(&mut self.a, &self.ctx, SIZE, events);
    }
    fn tap(&mut self) {
        self.press(Modifiers::NONE);
    }
    fn press(&mut self, modifiers: Modifiers) {
        for pressed in [true, false] {
            self.frame(vec![Event::Key {
                key: Key::Space,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            }]);
        }
        self.frame(vec![]);
    }
    fn mode(&self) -> Mode {
        self.a.editor.scene.selection.mode
    }
    fn faces(&self) -> Vec<u32> {
        self.a
            .editor
            .scene
            .selection
            .faces
            .iter()
            .copied()
            .collect()
    }
}

#[test]
fn by_default_a_tap_is_mini_properties() {
    assert_eq!(
        preferences::InputPreferences::default().space_tap,
        SpaceTap::MiniProperties
    );
    let mut r = Rig::new(SpaceTap::default());
    r.a.activate(Tool::Move);
    r.tap();
    assert!(r.a.tool_is_active());
    assert_eq!(r.mode(), Mode::Polygon);
}

#[test]
fn with_a_tool_on_a_tap_only_drops_it() {
    let mut r = Rig::new(SpaceTap::DropAndNextMode);
    r.a.activate(Tool::Move);
    r.frame(vec![]);
    r.tap();
    assert!(!r.a.tool_is_active(), "{}", r.a.status);
    assert_eq!(r.mode(), Mode::Polygon, "the mode stays");
    assert_eq!(r.faces(), [0], "so does the selection");
    assert!(!r.a.floating_props_shown());
    r.tap();
    assert_eq!(r.mode(), Mode::Vertex, "the next tap changes it");
}

#[test]
fn a_tap_keeps_the_dropped_tools_edit_as_one_undo_step() {
    let mut r = Rig::new(SpaceTap::DropAndNextMode);
    let before = r.a.editor.history.undo.len();
    r.a.activate(Tool::Bevel);
    r.a.run(Command::Preview(Parameters {
        inset: 0.25,
        ..Default::default()
    }));
    r.tap();
    assert!(!r.a.tool_is_active());
    assert_eq!(r.a.editor.history.undo.len(), before + 1);
    assert_eq!(r.a.editor.scene.active().unwrap().mesh.faces.len(), 10);
}

#[test]
fn with_no_tool_taps_go_round_the_three_modes() {
    let mut r = Rig::new(SpaceTap::DropAndNextMode);
    for mode in [Mode::Vertex, Mode::Edge, Mode::Polygon, Mode::Vertex] {
        r.tap();
        assert_eq!(r.mode(), mode);
    }
    assert!(!r.a.floating_props_shown());
}

#[test]
fn in_items_a_tap_drops_the_tool_then_goes_to_vertices() {
    let mut r = Rig::new(SpaceTap::DropAndNextMode);
    r.a.run(Command::Mode(Mode::Item));
    r.a.activate(Tool::Move);
    r.tap();
    assert!(!r.a.tool_is_active(), "{}", r.a.status);
    assert_eq!(r.mode(), Mode::Item);
    r.tap();
    assert_eq!(r.mode(), Mode::Vertex);
}

#[test]
fn shift_space_drops_the_tool_before_it_changes_mode() {
    let mut r = Rig::new(SpaceTap::DropAndNextMode);
    r.a.activate(Tool::Move);
    r.press(Modifiers::SHIFT);
    assert!(!r.a.tool_is_active(), "{}", r.a.status);
    assert_eq!(r.mode(), Mode::Polygon);
    r.press(Modifiers::SHIFT);
    assert_eq!(r.mode(), Mode::Item);
    r.press(Modifiers::SHIFT);
    assert_eq!(r.mode(), Mode::Polygon);

    let mut r = Rig::new(SpaceTap::MiniProperties);
    r.a.activate(Tool::Move);
    r.press(Modifiers::SHIFT);
    assert_eq!(r.mode(), Mode::Item, "without the option, as before");
}

#[test]
fn every_kind_of_tool_drops_first() {
    type Start = fn(&mut Operandi);
    let kinds: [(&str, Start); 6] = [
        ("draw", |a| {
            a.activate_draw(crate::draw_tools::DrawKind::Curve)
        }),
        ("primitive", |a| a.activate(Tool::Box)),
        ("weld", |a| a.vertex_weld = true),
        ("sculpt", |a| {
            a.activate_sculpt(operandi_core::SculptBrush::Push)
        }),
        ("paint", |a| {
            a.painting.brush.tool = Some(operandi_core::paint_stroke::PaintTool::Airbrush)
        }),
        ("guides", |a| {
            a.utility = Some(a.guides_utility());
        }),
    ];
    for (name, start) in kinds {
        let mut r = Rig::new(SpaceTap::DropAndNextMode);
        start(&mut r.a);
        r.frame(vec![]);
        let on = |a: &Operandi| a.tool_is_active() || a.vertex_weld;
        assert!(on(&r.a), "{name}: {}", r.a.status);
        let mode = r.mode();
        r.tap();
        assert!(!on(&r.a), "{name}: {}", r.a.status);
        assert_eq!(r.mode(), mode, "{name}");
    }
}

#[test]
fn dimensions_alone_does_not_stop_the_round() {
    let mut r = Rig::new(SpaceTap::DropAndNextMode);
    r.a.toggle_dimensions();
    r.tap();
    assert_eq!(r.mode(), Mode::Vertex);
    assert!(r.a.dimensions.on, "it stays on beside the tools (DMN-01)");
}

#[test]
fn files_from_before_it_load_mini_properties() {
    let old: preferences::InputPreferences =
        serde_json::from_str(r#"{"version":1,"navigation":"Maya"}"#).unwrap();
    assert_eq!(old.space_tap, SpaceTap::MiniProperties);
    let mut new = old;
    new.space_tap = SpaceTap::DropAndNextMode;
    let text = serde_json::to_string(&new).unwrap();
    let back: preferences::InputPreferences = serde_json::from_str(&text).unwrap();
    assert_eq!(back, new);
}
