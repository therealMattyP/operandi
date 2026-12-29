//! A double-click on a point selects its whole piece.
use super::*;
use crate::tests::{draw, face, pointer};

const SIZE: Vec2 = vec2(1440., 900.);
/// Longer than the double-click delay at the tests' 1/60 s per frame.
const SLOW_FRAMES: usize = 30;

/// One mesh with two separate squares side by side, seen from the front:
/// points 0..4 on the left, 4..8 on the right.
fn two_pieces() -> (Operandi, Context) {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.camera.view = View::Front;
    a.camera.distance = 8.;
    let square = |x: f64| {
        [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)].map(|(u, v)| DVec3::new(u + x, v, 0.))
    };
    a.editor.scene.active_mut().unwrap().mesh = operandi_core::Mesh {
        vertices: [square(-1.5), square(1.5)].concat(),
        faces: vec![face(vec![0, 1, 2, 3]), face(vec![4, 5, 6, 7])].into(),
        ..Default::default()
    }
    .into();
    a.run(Command::Mode(Mode::Vertex));
    let ctx = Context::default();
    theme::install(&ctx);
    for _ in 0..2 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    (a, ctx)
}

fn at(a: &Operandi, vertex: usize) -> Pos2 {
    let point = a.editor.scene.active().unwrap().mesh.vertices[vertex];
    a.camera.project(point, a.viewport_rect).unwrap().0
}

fn click(a: &mut Operandi, ctx: &Context, vertex: usize, keys: Modifiers) {
    let p = at(a, vertex);
    draw(a, ctx, SIZE, vec![Event::PointerMoved(p)]);
    draw(a, ctx, SIZE, vec![pointer(p, true, keys)]);
    draw(a, ctx, SIZE, vec![pointer(p, false, keys)]);
}

fn pause(a: &mut Operandi, ctx: &Context) {
    for _ in 0..SLOW_FRAMES {
        draw(a, ctx, SIZE, vec![]);
    }
}

fn points(a: &Operandi) -> Vec<u32> {
    let mut points = a.editor.scene.selection.vertices.to_vec();
    points.sort_unstable();
    points
}

#[test]
fn a_double_click_selects_the_whole_piece_as_one_more_step() {
    let (mut a, ctx) = two_pieces();
    let steps = a.editor.history.undo.len();
    click(&mut a, &ctx, 4, Modifiers::NONE);
    assert_eq!(points(&a), [4]);
    click(&mut a, &ctx, 4, Modifiers::NONE);
    assert_eq!(points(&a), [4, 5, 6, 7], "{}", a.status);
    assert_eq!(a.status, "Select Connected: 4 selected Vertices");
    assert_eq!(a.editor.history.undo.len(), steps + 2);
    a.run(Command::Undo);
    assert_eq!(points(&a), [4]);
    a.run(Command::Redo);
    assert_eq!(points(&a), [4, 5, 6, 7]);
    // A third press is an ordinary click again.
    click(&mut a, &ctx, 4, Modifiers::NONE);
    assert_eq!(points(&a), [4]);
}

#[test]
fn a_slow_or_distant_second_click_picks_one_point() {
    let (mut a, ctx) = two_pieces();
    click(&mut a, &ctx, 0, Modifiers::NONE);
    pause(&mut a, &ctx);
    click(&mut a, &ctx, 0, Modifiers::NONE);
    assert_eq!(points(&a), [0]);
    pause(&mut a, &ctx);
    click(&mut a, &ctx, 0, Modifiers::NONE);
    click(&mut a, &ctx, 5, Modifiers::NONE);
    assert_eq!(points(&a), [5]);
}

/// DCL-03: the piece that wasn't clicked grows too.
#[test]
fn a_shift_double_click_grows_every_piece_with_a_selected_point() {
    let (mut a, ctx) = two_pieces();
    click(&mut a, &ctx, 0, Modifiers::NONE);
    click(&mut a, &ctx, 4, Modifiers::SHIFT);
    assert_eq!(points(&a), [0, 4]);
    click(&mut a, &ctx, 4, Modifiers::SHIFT);
    assert_eq!(points(&a), [0, 1, 2, 3, 4, 5, 6, 7], "{}", a.status);
    a.run(Command::Undo);
    assert_eq!(points(&a), [0, 4]);
}

/// DCL-06: with two whole pieces selected, both go.
#[test]
fn a_ctrl_double_click_on_a_selected_point_deselects_everything() {
    let (mut a, ctx) = two_pieces();
    a.run(Command::Selection(SelectionOperation::All));
    click(&mut a, &ctx, 4, Modifiers::CTRL);
    assert_eq!(points(&a), [0, 1, 2, 3, 5, 6, 7]);
    click(&mut a, &ctx, 4, Modifiers::CTRL);
    assert!(points(&a).is_empty(), "{:?}", points(&a));
    a.run(Command::Undo);
    assert_eq!(points(&a), [0, 1, 2, 3, 5, 6, 7]);
}

/// Undo between the two clicks: the second is an ordinary click again. The
/// keys may come with `command` set or not (off the Mac Ctrl is both).
#[test]
fn a_ctrl_click_after_undoing_one_takes_out_one_point() {
    let ctrl_and_command = Modifiers {
        command: true,
        ..Modifiers::CTRL
    };
    for second in [Modifiers::CTRL, ctrl_and_command] {
        let (mut a, ctx) = two_pieces();
        a.run(Command::Selection(SelectionOperation::All));
        click(&mut a, &ctx, 4, Modifiers::CTRL);
        a.run(Command::Undo);
        click(&mut a, &ctx, 4, second);
        assert_eq!(points(&a), [0, 1, 2, 3, 5, 6, 7]);
        click(&mut a, &ctx, 4, Modifiers::CTRL);
        assert!(points(&a).is_empty(), "{:?}", points(&a));
    }
}

/// VDC-Q03: nothing was taken away, so nothing else goes.
#[test]
fn a_ctrl_double_click_on_an_unselected_point_keeps_the_rest() {
    let (mut a, ctx) = two_pieces();
    click(&mut a, &ctx, 0, Modifiers::NONE);
    for _ in 0..2 {
        click(&mut a, &ctx, 4, Modifiers::CTRL);
    }
    assert_eq!(points(&a), [0]);
}

#[test]
fn a_shift_press_is_no_first_press_of_a_plain_double_click() {
    let (mut a, ctx) = two_pieces();
    click(&mut a, &ctx, 0, Modifiers::NONE);
    click(&mut a, &ctx, 4, Modifiers::SHIFT);
    click(&mut a, &ctx, 4, Modifiers::NONE);
    assert_eq!(points(&a), [4]);
}

#[test]
fn a_double_click_on_empty_space_selects_nothing() {
    let (mut a, ctx) = two_pieces();
    click(&mut a, &ctx, 0, Modifiers::NONE);
    let empty = at(&a, 1).lerp(at(&a, 4), 0.5) - vec2(0., 150.);
    pause(&mut a, &ctx);
    let steps = a.editor.history.undo.len();
    for _ in 0..2 {
        draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(empty)]);
        draw(
            &mut a,
            &ctx,
            SIZE,
            vec![pointer(empty, true, Modifiers::NONE)],
        );
        draw(
            &mut a,
            &ctx,
            SIZE,
            vec![pointer(empty, false, Modifiers::NONE)],
        );
    }
    assert!(points(&a).is_empty(), "{:?}", points(&a));
    assert_eq!(a.editor.history.undo.len(), steps + 1, "one undo step");
}

/// Measured: the presses go to the tool, which moves nothing.
#[test]
fn a_double_click_with_move_on_selects_nothing() {
    let (mut a, ctx) = two_pieces();
    click(&mut a, &ctx, 0, Modifiers::NONE);
    a.run(Command::Activate(Tool::Move));
    let mesh = a.editor.scene.active().unwrap().mesh.vertices.to_vec();
    for _ in 0..2 {
        click(&mut a, &ctx, 4, Modifiers::NONE);
    }
    assert_eq!(points(&a), [0]);
    assert!(a.editor.session.live.is_some());
    assert_eq!(
        a.editor.scene.active().unwrap().mesh.vertices.to_vec(),
        mesh
    );
}
