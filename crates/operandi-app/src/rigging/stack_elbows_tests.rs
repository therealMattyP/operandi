//! Wire elbows on a Mesh Stack's graph (NG-130c, NG-135c): on its own
//! level, and unfolded on a rig page through real egui input.
use super::schematic_canvas_tests::{Rig, key};
use super::stack_frames_tests::{click, drag, rig, unfold};
use crate::node_canvas::events::CanvasEvent;
use crate::node_canvas::geometry::Hits;
use eframe::egui::{Key, Pos2, pos2, vec2};
use operandi_core::rigging::schematic_elbows::stack_elbows_line;
use operandi_core::stack_level;

/// The elbow key of the wire into Result.
fn wire(rig: &Rig, item: u64) -> String {
    let g = stack_level::build(&rig.s.a.editor, item).unwrap();
    let w = g.wires.iter().find(|w| w.to == "result");
    w.expect("a wire into Result").elbow_key()
}

fn elbows(rig: &Rig, item: u64) -> Vec<[f32; 2]> {
    let stack = rig.s.a.editor.scene.item(item).unwrap().mesh_stack.as_ref();
    let list = &stack.unwrap().elbows;
    list.first().map(|w| w.points.clone()).unwrap_or_default()
}

/// Sets two elbows by command, on one row below the nodes.
fn two_elbows(rig: &mut Rig, item: u64) -> [[f32; 2]; 2] {
    let two = [[100., 260.], [300., 260.]];
    let line = stack_elbows_line(item, &wire(rig, item), &two);
    rig.s.a.execute(&line);
    rig.frame(vec![]);
    assert_eq!(elbows(rig, item), two, "{}", rig.s.a.status);
    two
}

/// Stack point `p` of the unfolded frame, on screen.
fn screen(rig: &Rig, p: [f32; 2]) -> Pos2 {
    let f = &rig.s.a.schematic.frames[0];
    let t = rig.s.a.schematic.transform.expect("drawn");
    t.to_screen(f.flow.turn(pos2(p[0], p[1])) + f.offset)
}

fn near(a: [f32; 2], b: [f32; 2]) -> bool {
    (a[0] - b[0]).abs() < 2. && (a[1] - b[1]).abs() < 2.
}

#[test]
fn ng130c_a_double_click_on_a_frames_wire_adds_an_elbow_to_the_stack() {
    let (mut rig, id) = rig();
    unfold(&mut rig, id);
    let [a, b] = two_elbows(&mut rig, id);
    let undo = rig.s.a.editor.history.undo.len();
    let mid = [200., 260.];
    let at = screen(&rig, mid);
    rig.double_click(at);
    let now = elbows(&rig, id);
    assert_eq!(now.len(), 3, "{now:?}");
    assert!(now[0] == a && near(now[1], mid) && now[2] == b, "{now:?}");
    assert_eq!(rig.s.a.editor.history.undo.len(), undo + 1);
    let ws = &rig.s.a.editor.scene.animation.rig.workspaces[0];
    assert!(ws.elbows.is_empty(), "none on the page itself");
    // And one on an elbow removes it.
    let at = screen(&rig, a);
    rig.double_click(at);
    assert_eq!(elbows(&rig, id).len(), 2);
}

#[test]
fn ng130c_a_frames_elbow_drags_and_goes_with_delete() {
    let (mut rig, id) = rig();
    unfold(&mut rig, id);
    let [a, b] = two_elbows(&mut rig, id);
    let undo = rig.s.a.editor.history.undo.len();
    let at = screen(&rig, a);
    drag(&mut rig, at, at + vec2(30., 40.));
    let now = elbows(&rig, id);
    assert_eq!(now.len(), 2);
    assert!(now[0] != a && now[1] == b, "{now:?}");
    assert_eq!(rig.s.a.editor.history.undo.len(), undo + 1);
    let at = screen(&rig, b);
    click(&mut rig, at);
    let picked = Some((wire(&rig, id), 1));
    assert_eq!(rig.s.a.schematic.frame.shell.selected_elbow, picked);
    rig.frame(vec![key(Key::Delete)]);
    rig.frame(vec![]);
    assert_eq!(elbows(&rig, id), vec![now[0]]);
}

/// Runs one event on the stack's own level.
fn level_event(rig: &mut Rig, id: u64, event: CanvasEvent) {
    let a = &mut rig.s.a;
    let g = stack_level::build(&a.editor, id).unwrap();
    let mut lines = vec![];
    a.stack_event(&g, &stack_level::address(id), id, event, &mut lines);
    a.stack_run(lines);
}

#[test]
fn ng130c_the_stack_level_adds_moves_and_clears_elbows_with_their_wire() {
    let (mut rig, id) = rig();
    let g = stack_level::build(&rig.s.a.editor, id).unwrap();
    let w = g.wires.iter().find(|w| w.to == "result").unwrap();
    let canvas_id = super::stack_add::wire_id(w);
    let on_wire = Hits {
        wire: Some(canvas_id.clone()),
        segment: Some(0),
        ..Hits::default()
    };
    rig.s.a.schematic.stack.shell.pointer_page = pos2(40., 50.);
    level_event(&mut rig, id, CanvasEvent::DoubleClicked(on_wire));
    assert_eq!(elbows(&rig, id), [[40., 50.]]);
    let moved = CanvasEvent::ElbowMoved {
        wire: canvas_id.clone(),
        index: 0,
        to: [60., 70.],
    };
    level_event(&mut rig, id, moved);
    assert_eq!(elbows(&rig, id), [[60., 70.]]);
    // Deleting the wire takes its elbows along, one undo step.
    rig.s.a.schematic.stack.shell.selected_wires = [canvas_id].into();
    let undo = rig.s.a.editor.history.undo.len();
    level_event(&mut rig, id, CanvasEvent::DeleteKey { backspace: true });
    assert!(elbows(&rig, id).is_empty());
    assert_eq!(rig.s.a.editor.history.undo.len(), undo + 1);
    rig.s.a.run(operandi_core::Command::Undo);
    assert_eq!(elbows(&rig, id), [[60., 70.]]);
}
