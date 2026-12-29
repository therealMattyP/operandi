//! Select Through (`select_through.rs`): with the switch on and Move live,
//! a press on the working mesh's geometry selects as with no tool (click
//! picks, drag paints, nothing moves); a drag that starts off it moves the
//! selection and keeps it. Item mode picks an item and moves it.
use super::*;
use crate::tests::{box_app, draw};

const SIZE: Vec2 = vec2(1440., 900.);

/// The box from above, Polygons mode, nothing selected, Move live.
fn app(select_through: bool) -> Operandi {
    let mut a = box_app();
    a.run(Command::Mode(Mode::Polygon));
    a.selection_preferences.select_through = select_through;
    a.activate(Tool::Move);
    assert_eq!(
        a.editor.session.live.as_ref().map(|l| l.tool),
        Some(Tool::Move)
    );
    a
}

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        pressed,
        modifiers: Modifiers::NONE,
        button: PointerButton::Primary,
    }
}

/// Presses at `at`, drags 40 px up in steps and lets go.
fn press_drag(a: &mut Operandi, ctx: &Context, at: Pos2) {
    draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    draw(a, ctx, SIZE, vec![button(at, true)]);
    for step in 1..=4 {
        let to = at + vec2(0., -10. * step as f32);
        draw(a, ctx, SIZE, vec![Event::PointerMoved(to)]);
    }
    draw(a, ctx, SIZE, vec![button(at + vec2(0., -40.), false)]);
}

fn points(a: &Operandi) -> Vec<DVec3> {
    a.editor.scene.active().unwrap().mesh.vertices.clone()
}

fn moved(before: &[DVec3], after: &[DVec3]) -> usize {
    before.iter().zip(after).filter(|(b, a)| b != a).count()
}

fn selected_faces(a: &Operandi) -> Vec<u32> {
    let id = a.editor.scene.active().unwrap().id;
    a.editor.scene.selection.faces_of(id).to_vec()
}

/// Over the top polygon, off the Move handle in the middle.
fn on_top(a: &Operandi) -> Pos2 {
    a.viewport_rect.center() + vec2(25., 25.)
}

/// Jason, 2026-12-21: on the working mesh a drag selects, it never moves.
#[test]
fn press_on_an_unselected_polygon_selects_it_and_moves_nothing() {
    let ctx = Context::default();
    let mut a = app(true);
    draw(&mut a, &ctx, SIZE, vec![]);
    let at = on_top(&a);
    let Some((_, Component::Polygon(top))) = a.pick_component(at, a.viewport_rect) else {
        panic!("no polygon under the press");
    };
    let before = points(&a);
    press_drag(&mut a, &ctx, at);
    assert!(selected_faces(&a).contains(&top), "{}", a.status);
    assert_eq!(moved(&before, &points(&a)), 0, "{}", a.status);
    assert_eq!(
        a.editor.session.live.as_ref().map(|l| l.tool),
        Some(Tool::Move)
    );
}

/// A press on a polygon that is already selected selects too (Jason,
/// 2026-12-21: "I think that is ok"); the selection doesn't move.
#[test]
fn press_on_a_selected_polygon_selects_and_moves_nothing() {
    let ctx = Context::default();
    let mut a = app(true);
    draw(&mut a, &ctx, SIZE, vec![]);
    let at = on_top(&a);
    click_held(&mut a, &ctx, at, Modifiers::NONE);
    let picked = selected_faces(&a);
    assert_eq!(picked.len(), 1, "{}", a.status);
    let before = points(&a);
    press_drag(&mut a, &ctx, at);
    assert_eq!(moved(&before, &points(&a)), 0, "{}", a.status);
    assert!(selected_faces(&a).contains(&picked[0]), "{}", a.status);
}

#[test]
fn press_on_empty_space_keeps_the_selection_and_drags_it() {
    let ctx = Context::default();
    let mut a = app(true);
    draw(&mut a, &ctx, SIZE, vec![]);
    let at = on_top(&a);
    click_held(&mut a, &ctx, at, Modifiers::NONE);
    let picked = selected_faces(&a);
    assert_eq!(picked.len(), 1);
    let before = points(&a);
    let empty = a.viewport_rect.min + vec2(60., 120.);
    assert!(a.pick_component(empty, a.viewport_rect).is_none());
    press_drag(&mut a, &ctx, empty);
    assert_eq!(selected_faces(&a), picked, "{}", a.status);
    assert_eq!(moved(&before, &points(&a)), 4, "{}", a.status);
}

#[test]
fn switched_off_the_press_drags_the_tool_as_before() {
    let ctx = Context::default();
    let mut a = app(false);
    draw(&mut a, &ctx, SIZE, vec![]);
    let before = points(&a);
    let at = on_top(&a);
    press_drag(&mut a, &ctx, at);
    assert!(selected_faces(&a).is_empty(), "{}", a.status);
    // Nothing selected: Move moves the whole box.
    assert_eq!(moved(&before, &points(&a)), before.len(), "{}", a.status);
}

#[test]
fn undo_takes_back_the_drag_then_the_pick() {
    let ctx = Context::default();
    let mut a = app(true);
    draw(&mut a, &ctx, SIZE, vec![]);
    let before = points(&a);
    let at = on_top(&a);
    click_held(&mut a, &ctx, at, Modifiers::NONE);
    let empty = a.viewport_rect.min + vec2(60., 120.);
    press_drag(&mut a, &ctx, empty);
    assert_eq!(moved(&before, &points(&a)), 4, "{}", a.status);
    a.run(Command::Drop);
    a.run(Command::Undo);
    assert_eq!(points(&a), before);
    assert_eq!(selected_faces(&a).len(), 1);
    a.run(Command::Undo);
    assert!(selected_faces(&a).is_empty());
}

#[test]
fn the_command_toggles_the_switch() {
    let mut a = box_app();
    assert!(!a.selection_preferences.select_through);
    a.execute_line("Select Through");
    assert!(a.selection_preferences.select_through);
    assert_eq!(a.status, "Select Through on");
    a.execute_line("Select Through");
    assert!(!a.selection_preferences.select_through);
}

/// Presses and lets go at `at` with `mods` held, without moving.
fn click_held(a: &mut Operandi, ctx: &Context, at: Pos2, mods: Modifiers) {
    let event = |pressed| Event::PointerButton {
        pos: at,
        pressed,
        modifiers: mods,
        button: PointerButton::Primary,
    };
    crate::tests::draw_held(a, ctx, SIZE, vec![Event::PointerMoved(at)], mods);
    crate::tests::draw_held(a, ctx, SIZE, vec![event(true)], mods);
    crate::tests::draw_held(a, ctx, SIZE, vec![event(false)], mods);
}

/// Spots over two different points of the box, off the Move handle.
fn two_points(a: &Operandi) -> (Pos2, Pos2) {
    let r = a.viewport_rect;
    let mut found: Vec<(Pos2, Component)> = Vec::new();
    let mut y = r.top();
    while y < r.bottom() && found.len() < 2 {
        let mut x = r.left();
        while x < r.right() && found.len() < 2 {
            let p = pos2(x, y);
            if let Some((_, hit @ Component::Vertex(_))) = a.pick_component(p, r)
                && a.handle_hit(p, r).is_none()
                && found.iter().all(|(_, h)| *h != hit)
            {
                found.push((p, hit));
            }
            x += 3.;
        }
        y += 3.;
    }
    assert_eq!(found.len(), 2, "two points in view");
    (found[0].0, found[1].0)
}

fn selected_points(a: &Operandi) -> usize {
    let id = a.editor.scene.active().unwrap().id;
    a.editor.scene.selection.vertices_of(id).len()
}

/// Jason, 2026-12-20: Shift on an element adds it, Ctrl removes it; the
/// tool stays on.
#[test]
fn shift_adds_and_ctrl_removes_on_elements() {
    let ctx = Context::default();
    let mut a = box_app();
    a.run(Command::Mode(Mode::Vertex));
    a.selection_preferences.select_through = true;
    a.activate(Tool::Move);
    draw(&mut a, &ctx, SIZE, vec![]);
    let (first, second) = two_points(&a);
    click_held(&mut a, &ctx, first, Modifiers::NONE);
    assert_eq!(selected_points(&a), 1, "{}", a.status);
    click_held(&mut a, &ctx, second, Modifiers::SHIFT);
    assert_eq!(selected_points(&a), 2, "{}", a.status);
    click_held(&mut a, &ctx, first, Modifiers::CTRL);
    assert_eq!(selected_points(&a), 1, "{}", a.status);
    assert_eq!(
        a.editor.session.live.as_ref().map(|l| l.tool),
        Some(Tool::Move)
    );
}

/// In empty space Ctrl keeps its drag job: the selection stays.
#[test]
fn ctrl_in_empty_space_keeps_the_selection() {
    let ctx = Context::default();
    let mut a = app(true);
    draw(&mut a, &ctx, SIZE, vec![]);
    let at = on_top(&a);
    press_drag(&mut a, &ctx, at);
    let picked = selected_faces(&a);
    let empty = a.viewport_rect.min + vec2(60., 120.);
    click_held(&mut a, &ctx, empty, Modifiers::CTRL);
    assert_eq!(selected_faces(&a), picked, "{}", a.status);
}

/// Two 1 m boxes at x = -1 and x = 1, seen from above; the second is the
/// working (active) mesh.
fn two_boxes(a: &mut Operandi) -> (u64, u64) {
    let mut ids = Vec::new();
    for x in [-1., 1.] {
        a.run(Command::NewMesh);
        let mut mesh = operandi_core::Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap();
        for v in &mut mesh.vertices {
            v.x += x;
        }
        let item = a.editor.scene.active_mut().unwrap();
        item.mesh = mesh.into();
        ids.push(item.id);
    }
    a.camera.view = View::Top;
    (ids[0], ids[1])
}

fn points_of(a: &Operandi, id: u64) -> Vec<DVec3> {
    a.editor.scene.item(id).unwrap().mesh.vertices.clone()
}

/// Over the top of the box at `x`, a little off its centre.
fn over_box(a: &Operandi, x: f64) -> Pos2 {
    let r = a.viewport_rect;
    a.camera
        .project(DVec3::new(x + 0.2, 0.5, 0.2), r)
        .unwrap()
        .0
}

/// A drag that starts on another mesh is off the working mesh: the tool
/// moves the selection and keeps it.
#[test]
fn a_drag_from_another_mesh_moves_the_selection() {
    let ctx = Context::default();
    let mut a = Operandi::empty();
    let (other, working) = two_boxes(&mut a);
    a.run(Command::Mode(Mode::Polygon));
    a.selection_preferences.select_through = true;
    a.activate(Tool::Move);
    draw(&mut a, &ctx, SIZE, vec![]);
    let at = over_box(&a, 1.);
    click_held(&mut a, &ctx, at, Modifiers::NONE);
    let picked = a.editor.scene.selection.faces_of(working).to_vec();
    assert_eq!(picked.len(), 1, "{}", a.status);
    let (before, other_before) = (points_of(&a, working), points_of(&a, other));
    let at = over_box(&a, -1.);
    press_drag(&mut a, &ctx, at);
    assert_eq!(moved(&before, &points_of(&a, working)), 4, "{}", a.status);
    assert_eq!(points_of(&a, other), other_before);
    assert_eq!(a.editor.scene.selection.faces_of(working), picked);
}

/// Item mode keeps the first version: a press on another item picks it
/// and the same drag moves it.
#[test]
fn item_mode_picks_another_item_and_moves_it() {
    let ctx = Context::default();
    let mut a = Operandi::empty();
    let (other, working) = two_boxes(&mut a);
    a.run(Command::Mode(Mode::Item));
    a.selection_preferences.select_through = true;
    a.activate(Tool::Move);
    draw(&mut a, &ctx, SIZE, vec![]);
    let (other_before, working_before) = (points_of(&a, other), points_of(&a, working));
    let before = a.editor.scene.item(other).unwrap().transform.clone();
    let at = over_box(&a, -1.);
    press_drag(&mut a, &ctx, at);
    assert_eq!(a.editor.scene.selection.item, Some(other), "{}", a.status);
    assert_ne!(a.editor.scene.item(other).unwrap().transform, before);
    assert_eq!(points_of(&a, other), other_before);
    assert_eq!(points_of(&a, working), working_before);
}
