//! Shift + right-click fills from the last pick to the element clicked
//! (#2822, SRB-01..08).
use super::*;
use crate::tests::{draw, face};

const SIZE: Vec2 = vec2(1440., 900.);
/// Points along one side of the grid; polygons are one fewer.
const POINTS: u32 = 5;

/// A flat grid of 4 × 4 polygons seen from the front. Point (x, y) is
/// `y * 5 + x`, polygon (x, y) is `y * 4 + x`.
fn grid(mode: Mode) -> (Operandi, Context) {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.camera.view = View::Front;
    a.camera.distance = 8.;
    let vertices = (0..POINTS * POINTS)
        .map(|i| DVec3::new((i % POINTS) as f64 - 2., (i / POINTS) as f64 - 2., 0.))
        .collect();
    let faces: Vec<_> = (0..(POINTS - 1) * (POINTS - 1))
        .map(|f| {
            let v = f / (POINTS - 1) * POINTS + f % (POINTS - 1);
            face(vec![v, v + 1, v + POINTS + 1, v + POINTS])
        })
        .collect();
    a.editor.scene.active_mut().unwrap().mesh = operandi_core::Mesh {
        vertices,
        faces: faces.into(),
        ..Default::default()
    }
    .into();
    a.run(Command::Mode(mode));
    let ctx = Context::default();
    theme::install(&ctx);
    for _ in 0..2 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    (a, ctx)
}

fn on_screen(a: &Operandi, x: f64, y: f64) -> Pos2 {
    let point = DVec3::new(x - 2., y - 2., 0.);
    a.camera.project(point, a.viewport_rect).unwrap().0
}

/// The middle of polygon (x, y).
fn polygon(a: &Operandi, x: u32, y: u32) -> Pos2 {
    on_screen(a, f64::from(x) + 0.5, f64::from(y) + 0.5)
}

fn right(a: &mut Operandi, ctx: &Context, from: Pos2, to: Pos2, keys: Modifiers) {
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Secondary,
        pressed,
        modifiers: keys,
    };
    draw(a, ctx, SIZE, vec![Event::PointerMoved(from)]);
    draw(a, ctx, SIZE, vec![button(from, true)]);
    if to != from {
        draw(a, ctx, SIZE, vec![Event::PointerMoved(to)]);
    }
    draw(a, ctx, SIZE, vec![button(to, false)]);
}

fn fill(a: &mut Operandi, ctx: &Context, at: Pos2) {
    right(a, ctx, at, at, Modifiers::SHIFT);
}

fn menu_open(ctx: &Context) -> bool {
    egui::Popup::is_id_open(ctx, Id::new("selection-context"))
}

fn sorted<T: Ord + Clone>(picked: &[T]) -> Vec<T> {
    let mut picked = picked.to_vec();
    picked.sort_unstable();
    picked
}

#[test]
fn polygons_fill_the_row_or_the_rectangle_in_one_undo_step() {
    let (mut a, ctx) = grid(Mode::Polygon);
    a.editor.scene.selection.faces = vec![0].into();
    let steps = a.editor.history.undo.len();
    let at = polygon(&a, 2, 1);
    fill(&mut a, &ctx, at);
    assert_eq!(
        sorted(&a.editor.scene.selection.faces),
        [0, 1, 2, 4, 5, 6],
        "{}",
        a.status
    );
    assert!(!menu_open(&ctx));
    assert_eq!(a.editor.history.undo.len(), steps + 1);
    a.run(Command::Undo);
    assert_eq!(a.editor.scene.selection.faces, vec![0]);
    let at = polygon(&a, 3, 0);
    fill(&mut a, &ctx, at);
    assert_eq!(sorted(&a.editor.scene.selection.faces), [0, 1, 2, 3]);
}

#[test]
fn edges_fill_the_line_or_the_ring_and_points_the_row() {
    let (mut a, ctx) = grid(Mode::Edge);
    a.editor.scene.selection.edges = vec![(5, 6)].into();
    let at = on_screen(&a, 3.5, 1.);
    fill(&mut a, &ctx, at);
    assert_eq!(
        sorted(&a.editor.scene.selection.edges),
        [(5, 6), (6, 7), (7, 8), (8, 9)]
    );
    a.editor.scene.selection.edges = vec![(5, 6)].into();
    let at = on_screen(&a, 0.5, 3.);
    fill(&mut a, &ctx, at);
    assert_eq!(
        sorted(&a.editor.scene.selection.edges),
        [(5, 6), (10, 11), (15, 16)]
    );

    let (mut a, ctx) = grid(Mode::Vertex);
    a.editor.scene.selection.vertices = vec![5].into();
    let at = on_screen(&a, 3., 1.);
    fill(&mut a, &ctx, at);
    assert_eq!(sorted(&a.editor.scene.selection.vertices), [5, 6, 7, 8]);
}

#[test]
fn nothing_opens_over_empty_space_and_a_plain_click_keeps_the_menu() {
    let (mut a, ctx) = grid(Mode::Polygon);
    a.editor.scene.selection.faces = vec![0].into();
    let steps = a.editor.history.undo.len();
    let empty = a.viewport_rect.left_top() + vec2(60., 60.);
    fill(&mut a, &ctx, empty);
    assert!(!menu_open(&ctx));
    assert_eq!(a.editor.scene.selection.faces, vec![0]);
    assert_eq!(a.editor.history.undo.len(), steps);

    let at = polygon(&a, 2, 2);
    right(&mut a, &ctx, at, at, Modifiers::NONE);
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(menu_open(&ctx), "SRB-08");
    assert_eq!(a.editor.scene.selection.faces, vec![0]);
}

#[test]
fn a_drag_stays_the_adding_lasso() {
    let (mut a, ctx) = grid(Mode::Polygon);
    a.editor.scene.selection.faces = vec![0].into();
    a.lasso_style = lasso::Style::Rectangle;
    let (from, to) = (on_screen(&a, 1.8, 1.8), on_screen(&a, 4.2, 4.2));
    right(&mut a, &ctx, from, to, Modifiers::SHIFT);
    let faces = sorted(&a.editor.scene.selection.faces);
    // The four polygons inside join; a lasso fills nothing.
    assert_eq!(faces, [0, 10, 11, 14, 15]);
}

#[test]
fn a_tool_that_is_on_and_items_mode_keep_todays_click() {
    let (mut a, ctx) = grid(Mode::Polygon);
    a.editor.scene.selection.faces = vec![0].into();
    a.activate(Tool::Move);
    let at = polygon(&a, 2, 0);
    fill(&mut a, &ctx, at);
    assert_eq!(a.editor.scene.selection.faces, vec![0]);

    let (mut a, ctx) = grid(Mode::Item);
    let before = a.editor.scene.selection.clone();
    let at = polygon(&a, 2, 0);
    fill(&mut a, &ctx, at);
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(menu_open(&ctx), "SRB-07");
    assert_eq!(a.editor.scene.selection, before);
}
