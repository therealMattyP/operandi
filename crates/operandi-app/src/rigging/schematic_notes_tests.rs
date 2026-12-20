//! Notes on the rig Schematic (node graph 1.8, NG-135b, NG-184c): drawn
//! on the page, moved, resized, typed in, deleted, added from the menu,
//! and turned with the flow.
use super::schematic_canvas_tests::{FIRST_STEP, Rig, button, key};
use eframe::egui::{Event, Key, Modifiers, PointerButton, Pos2, Vec2, vec2};
use operandi_core::rigging::schematic_notes::Note;

const LEFT: PointerButton = PointerButton::Primary;
const TEXT: &str = "Arm IK";
/// Where a note's text starts inside it, in page units (paint_note.rs).
const PAD: f32 = 8.;

impl Rig {
    /// The page's notes.
    fn notes(&self) -> Vec<Note> {
        self.s.a.editor.scene.animation.rig.workspaces[0]
            .notes
            .clone()
    }

    /// A note under the page's nodes, run as its command; its id.
    fn add_note(&mut self) -> u64 {
        let w = &self.s.a.editor.scene.animation.rig.workspaces[0];
        let (ws, below) = (w.id, w.nodes.iter().map(|n| n.y).fold(0., f32::max));
        self.s.a.execute(&format!(
            "operandi.graph.noteAdd workspace:{ws} at:0/{} size:160/80 text:\"{TEXT}\"",
            below + 120.
        ));
        self.frame(vec![]);
        self.notes().last().expect("a note").id
    }

    /// The note's top-left corner on screen and the zoom, read from its
    /// text (drawn `PAD` in from the corner, 13 points times the zoom).
    fn note_corner(&mut self, text: &str) -> (Pos2, f32) {
        let (shapes, _) = self.frame(vec![]);
        shapes
            .iter()
            .find_map(|s| match s {
                eframe::egui::Shape::Text(t) if t.galley.text() == text => {
                    let zoom = t.galley.job.sections[0].format.font_id.size / 13.;
                    Some((t.pos - vec2(PAD, PAD) * zoom, zoom))
                }
                _ => None,
            })
            .expect("the note's text")
    }

    fn drag(&mut self, from: Pos2, by: Vec2) -> Vec<String> {
        let to = from + by;
        let first = from + by.normalized() * FIRST_STEP;
        let mut lines = vec![];
        for events in [
            vec![Event::PointerMoved(from)],
            vec![button(from, LEFT, true, Modifiers::NONE)],
            vec![Event::PointerMoved(first)],
            vec![Event::PointerMoved(to)],
            vec![button(to, LEFT, false, Modifiers::NONE)],
            vec![],
        ] {
            lines.extend(self.frame(events).1);
        }
        lines
    }

    fn click(&mut self, p: Pos2, which: PointerButton) -> Vec<String> {
        let mut lines = vec![];
        for events in [
            vec![Event::PointerMoved(p)],
            vec![button(p, which, true, Modifiers::NONE)],
            vec![button(p, which, false, Modifiers::NONE)],
        ] {
            lines.extend(self.frame(events).1);
        }
        lines
    }
}

#[test]
fn ng184c_dragging_a_note_moves_it_in_one_undo_step() {
    let mut rig = Rig::new();
    let id = rig.add_note();
    let before = rig.notes()[0].clone();
    let (corner, zoom) = rig.note_corner(TEXT);
    let undo = rig.s.a.editor.history.undo.len();
    let lines = rig.drag(corner + vec2(40., 30.) * zoom, vec2(50., 20.));
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with(&format!("operandi.graph.noteSet note:{id} at:"))),
        "{lines:?}"
    );
    let now = rig.notes()[0].clone();
    assert!((now.x - before.x - 50. / zoom).abs() < 1.5, "{now:?}");
    assert!((now.y - before.y - 20. / zoom).abs() < 1.5, "{now:?}");
    assert_eq!((now.w, now.h), (before.w, before.h));
    assert_eq!(rig.s.a.editor.history.undo.len(), undo + 1);
}

#[test]
fn ng184c_dragging_a_notes_corner_resizes_it() {
    let mut rig = Rig::new();
    let id = rig.add_note();
    let before = rig.notes()[0].clone();
    let (corner, zoom) = rig.note_corner(TEXT);
    let grip = corner + vec2(before.w, before.h) * zoom - vec2(3., 3.);
    let lines = rig.drag(grip, vec2(40., 30.));
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with(&format!("operandi.graph.noteSet note:{id} size:"))),
        "{lines:?}"
    );
    let now = rig.notes()[0].clone();
    assert_eq!((now.x, now.y), (before.x, before.y), "the corner stays");
    assert!((now.w - before.w - 40. / zoom).abs() < 1.5, "{now:?}");
    assert!((now.h - before.h - 30. / zoom).abs() < 1.5, "{now:?}");
}

#[test]
fn ng184c_double_click_types_the_text_and_a_click_elsewhere_keeps_it() {
    let mut rig = Rig::new();
    let id = rig.add_note();
    let (corner, zoom) = rig.note_corner(TEXT);
    rig.double_click(corner + vec2(40., 30.) * zoom);
    assert_eq!(rig.s.a.schematic.note_edit.as_ref().map(|e| e.id), Some(id));
    rig.frame(vec![Event::Text(" left".into())]);
    let away = rig.canvas().max - vec2(30., 30.);
    let lines = rig.click(away, LEFT);
    assert!(
        lines
            .iter()
            .any(|l| l == &format!("operandi.graph.noteSet note:{id} text:\"Arm IK left\"")),
        "{lines:?}"
    );
    assert_eq!(rig.notes()[0].text, "Arm IK left");
    assert!(rig.s.a.schematic.note_edit.is_none());
}

#[test]
fn ng184c_escape_puts_the_text_back() {
    let mut rig = Rig::new();
    rig.add_note();
    let (corner, zoom) = rig.note_corner(TEXT);
    rig.double_click(corner + vec2(40., 30.) * zoom);
    rig.frame(vec![Event::Text("x".into())]);
    let (_, lines) = rig.frame(vec![key(Key::Escape)]);
    rig.frame(vec![]);
    assert!(!lines.iter().any(|l| l.contains("noteSet")), "{lines:?}");
    assert_eq!(rig.notes()[0].text, TEXT);
    assert!(rig.s.a.schematic.note_edit.is_none());
}

#[test]
fn ng184c_a_selected_note_is_deleted_with_delete() {
    let mut rig = Rig::new();
    let id = rig.add_note();
    let (corner, zoom) = rig.note_corner(TEXT);
    rig.click(corner + vec2(40., 30.) * zoom, LEFT);
    assert!(
        rig.s
            .a
            .schematic
            .selected_nodes
            .contains(&format!("note:{id}"))
    );
    let on = corner + vec2(40., 30.) * zoom;
    rig.frame(vec![Event::PointerMoved(on)]);
    let (_, lines) = rig.frame(vec![key(Key::Delete)]);
    assert!(
        lines.contains(&format!("operandi.graph.noteRemove note:{id}")),
        "{lines:?}"
    );
    assert!(rig.notes().is_empty());
    assert!(
        rig.s.a.editor.scene.animation.rig.workspaces[0].nodes.len() > 1,
        "nodes kept"
    );
}

#[test]
fn ng184c_add_note_in_the_page_menu_places_one_and_types_in_it() {
    let mut rig = Rig::new();
    let away = rig.canvas().max - vec2(220., 140.);
    rig.click(away, PointerButton::Secondary);
    let add = rig
        .texts()
        .into_iter()
        .find(|(t, _)| t == "Add Note")
        .expect("Add Note in the page's menu")
        .1
        .center();
    let lines = rig.click(add, LEFT);
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("operandi.graph.noteAdd ")),
        "{lines:?}"
    );
    rig.frame(vec![]);
    let note = rig.notes()[0].clone();
    assert_eq!(
        rig.s.a.schematic.note_edit.as_ref().map(|e| e.id),
        Some(note.id)
    );
}

#[test]
fn ng44_the_flow_switch_turns_notes_with_the_nodes() {
    let mut rig = Rig::new();
    rig.add_note();
    let before = rig.notes()[0].clone();
    rig.s.a.execute("operandi.graph.orientation value:vertical");
    rig.frame(vec![]);
    let now = rig.notes()[0].clone();
    assert_eq!((now.x, now.y), (before.y, before.x));
    rig.s
        .a
        .execute("operandi.graph.orientation value:horizontal");
    rig.frame(vec![]);
    assert_eq!(rig.notes()[0], before);
}
