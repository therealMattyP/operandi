//! Clicks in a Wireframe view reach the far side (WFP-01..08).
use super::*;
use crate::selection_preferences::PolygonSelection;
use crate::tests::{draw, face, pointer};
use crate::view_display::Style;

const SIZE: Vec2 = vec2(1440., 900.);
const NEAR: u32 = 0;
const FAR: u32 = 4;

/// A front view of a large square and, behind it, the same square moved
/// `apart` pixels to the right. Points 0..4 are near, 4..8 far; the left
/// edges are (0, 3) and (4, 7).
fn squares(mode: Mode, style: Style, apart: f32) -> (Operandi, Context) {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.camera.view = View::Front;
    a.camera.distance = 6.;
    a.display.set_style(style, false);
    a.selection_preferences.hit_size = 8;
    let ctx = Context::default();
    theme::install(&ctx);
    draw(&mut a, &ctx, SIZE, vec![]);
    draw(&mut a, &ctx, SIZE, vec![]);
    let r = a.viewport_rect;
    let at = |x: f64| a.camera.project(DVec3::new(x, 0., 0.), r).unwrap().0.x;
    let shift = f64::from(apart) / f64::from(at(1.) - at(0.));
    let square = |z: f64, x: f64| {
        [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)].map(|(u, v)| DVec3::new(u + x, v, z))
    };
    a.editor.scene.active_mut().unwrap().mesh = operandi_core::Mesh {
        vertices: [square(1., 0.), square(-1., shift)].concat(),
        faces: vec![face(vec![0, 1, 2, 3]), face(vec![4, 5, 6, 7])].into(),
        ..Default::default()
    }
    .into();
    a.run(Command::Mode(mode));
    draw(&mut a, &ctx, SIZE, vec![]);
    (a, ctx)
}

/// Where `x`, `y` on the near square shows, moved right by `right` pixels.
fn spot(a: &Operandi, x: f64, y: f64, right: f32) -> Pos2 {
    let at = DVec3::new(x, y, 1.);
    a.camera.project(at, a.viewport_rect).unwrap().0 + vec2(right, 0.)
}

fn click_with(a: &mut Operandi, ctx: &Context, p: Pos2, keys: Modifiers) {
    draw(a, ctx, SIZE, vec![Event::PointerMoved(p)]);
    draw(a, ctx, SIZE, vec![pointer(p, true, keys)]);
    draw(a, ctx, SIZE, vec![pointer(p, false, keys)]);
}

/// Long enough that the next click is no second press of a double-click.
fn pause(a: &mut Operandi, ctx: &Context) {
    for _ in 0..30 {
        draw(a, ctx, SIZE, vec![]);
    }
}

fn points(a: &Operandi) -> Vec<u32> {
    let mut points = a.editor.scene.selection.vertices.to_vec();
    points.sort_unstable();
    points
}

fn edges(a: &Operandi) -> Vec<(u32, u32)> {
    let mut edges = a.editor.scene.selection.edges.to_vec();
    edges.sort_unstable();
    edges
}

#[test]
fn a_click_takes_every_point_in_reach_near_and_far() {
    // (pixels right of the near corner, what is selected); far is at 10.
    for (right, expected) in [
        (3.6, vec![NEAR, FAR]),
        (0.4, vec![NEAR]),
        (10.4, vec![FAR]),
        (19., vec![]),
    ] {
        let (mut a, ctx) = squares(Mode::Vertex, Style::Wireframe, 10.);
        let p = spot(&a, -1., -1., right);
        click_with(&mut a, &ctx, p, Modifiers::NONE);
        assert_eq!(points(&a), expected, "{right} px");
    }
}

#[test]
fn a_click_takes_the_closest_edge_on_screen_near_or_far() {
    for (right, expected) in [(4., vec![(0, 3)]), (6., vec![(4, 7)])] {
        let (mut a, ctx) = squares(Mode::Edge, Style::Wireframe, 10.);
        let p = spot(&a, -1., 0., right);
        click_with(&mut a, &ctx, p, Modifiers::NONE);
        assert_eq!(edges(&a), expected, "{right} px");
    }
}

#[test]
fn elements_on_top_of_each_other_are_all_taken_again_and_again_in_one_undo_step() {
    let (mut a, ctx) = squares(Mode::Vertex, Style::Wireframe, 0.);
    let corner = spot(&a, -1., -1., 0.);
    let steps = a.editor.history.undo.len();
    click_with(&mut a, &ctx, corner, Modifiers::NONE);
    assert_eq!(points(&a), [NEAR, FAR]);
    assert_eq!(a.editor.history.undo.len(), steps + 1);
    pause(&mut a, &ctx);
    click_with(&mut a, &ctx, corner + vec2(1., 0.), Modifiers::NONE);
    assert_eq!(points(&a), [NEAR, FAR]);

    let (mut a, ctx) = squares(Mode::Edge, Style::Wireframe, 0.);
    let side = spot(&a, -1., 0., 0.);
    click_with(&mut a, &ctx, side, Modifiers::NONE);
    assert_eq!(edges(&a), [(0, 3), (4, 7)]);
}

#[test]
fn solid_views_still_pick_only_what_shows() {
    for style in [Style::Shaded, Style::Default] {
        let (mut a, ctx) = squares(Mode::Vertex, style, 0.);
        let corner = spot(&a, -1., -1., 0.);
        click_with(&mut a, &ctx, corner, Modifiers::NONE);
        assert_eq!(points(&a), [NEAR], "{style:?}");
        let (mut a, ctx) = squares(Mode::Vertex, style, 30.);
        let hidden = spot(&a, -1., -1., 30.);
        click_with(&mut a, &ctx, hidden, Modifiers::NONE);
        assert!(points(&a).is_empty(), "{style:?}");
    }
}

/// WFP-11: the far square's right corners stick out from behind the near one.
#[test]
fn a_click_in_a_solid_view_takes_every_visible_point_in_reach() {
    let (near, far) = (1, 5);
    for style in [Style::Shaded, Style::Default] {
        // (pixels right of the near corner, what is selected); far is at 10.
        for (right, expected) in [
            (3.6, vec![near, far]),
            (0.4, vec![near]),
            (10.4, vec![far]),
            (19., vec![]),
        ] {
            let (mut a, ctx) = squares(Mode::Vertex, style, 10.);
            let p = spot(&a, 1., -1., right);
            click_with(&mut a, &ctx, p, Modifiers::NONE);
            assert_eq!(points(&a), expected, "{style:?} {right} px");
        }
        let (mut a, ctx) = squares(Mode::Vertex, style, 10.);
        let p = spot(&a, 1., -1., 3.6);
        click_with(&mut a, &ctx, p, Modifiers::SHIFT);
        assert_eq!(points(&a), [near, far], "{style:?}");
        click_with(&mut a, &ctx, p, Modifiers::CTRL);
        assert!(points(&a).is_empty(), "{style:?}");
        // The edges beside them: still only the closest (WFP-11).
        a.run(Command::Mode(Mode::Edge));
        let side = spot(&a, 1., 0., 3.6);
        click_with(&mut a, &ctx, side, Modifiers::NONE);
        assert_eq!(edges(&a), [(1, 2)], "{style:?}");
    }
}

/// A point of a mesh that isn't active, just beside the clicked one,
/// doesn't take the selection over.
#[test]
fn a_click_stays_on_the_mesh_it_hits_first() {
    for style in [Style::Shaded, Style::Wireframe] {
        let (mut a, ctx) = squares(Mode::Vertex, style, 30.);
        a.selection_preferences.pick_other_meshes = true;
        let clicked = a.editor.scene.selection.item.unwrap();
        let mesh = a.editor.scene.active_mut().unwrap().mesh.clone();
        a.run(Command::NewMesh);
        let other = a.editor.scene.selection.item.unwrap();
        let (from, to) = (spot(&a, -1., -1., 0.), spot(&a, 0., -1., 0.));
        let shift = 5. / f64::from(to.x - from.x);
        let mut beside = (*mesh).clone();
        for v in beside.vertices.iter_mut() {
            v.x -= shift;
        }
        a.editor.scene.active_mut().unwrap().mesh = beside.into();
        for (active, near, far) in [(other, clicked, 1.), (clicked, clicked, 1.)] {
            a.run(Command::SelectItem(Some(active)));
            a.run(Command::Mode(Mode::Vertex));
            pause(&mut a, &ctx);
            click_with(&mut a, &ctx, from + vec2(far, 0.), Modifiers::NONE);
            assert_eq!(a.editor.scene.selection.item, Some(near), "{style:?}");
            assert_eq!(points(&a), [NEAR], "{style:?}");
        }
    }
}

/// WFP-40: the maintainer's hand check on a cube, near and far together.
#[test]
fn shift_adds_and_ctrl_removes_every_point_a_click_takes() {
    let (mut a, ctx) = squares(Mode::Vertex, Style::Wireframe, 0.);
    let (left, right) = (spot(&a, -1., -1., 0.), spot(&a, 1., -1., 0.));
    click_with(&mut a, &ctx, left, Modifiers::NONE);
    assert_eq!(points(&a), [0, 4]);
    let steps = a.editor.history.undo.len();
    click_with(&mut a, &ctx, right, Modifiers::SHIFT);
    assert_eq!(points(&a), [0, 1, 4, 5]);
    assert_eq!(a.editor.history.undo.len(), steps + 1);
    click_with(&mut a, &ctx, left, Modifiers::CTRL);
    assert_eq!(points(&a), [1, 5]);
    assert_eq!(a.editor.history.undo.len(), steps + 2);
    a.run(Command::Undo);
    assert_eq!(points(&a), [0, 1, 4, 5]);
}

/// WFP-41 (our own rule): edges follow the plain click too.
#[test]
fn shift_adds_and_ctrl_removes_the_closest_edge_near_or_far() {
    let (mut a, ctx) = squares(Mode::Edge, Style::Wireframe, 10.);
    let (near, far) = (spot(&a, -1., 0., 0.), spot(&a, -1., 0., 10.));
    click_with(&mut a, &ctx, near, Modifiers::NONE);
    click_with(&mut a, &ctx, far, Modifiers::SHIFT);
    assert_eq!(edges(&a), [(0, 3), (4, 7)]);
    click_with(&mut a, &ctx, far, Modifiers::CTRL);
    assert_eq!(edges(&a), [(0, 3)]);
}

#[test]
fn shift_clicks_in_solid_views_and_polygon_clicks_pick_what_shows() {
    let (mut a, ctx) = squares(Mode::Vertex, Style::Shaded, 30.);
    let hidden = spot(&a, -1., -1., 30.);
    click_with(&mut a, &ctx, hidden, Modifiers::SHIFT);
    assert!(points(&a).is_empty());
    let (mut a, ctx) = squares(Mode::Polygon, Style::Wireframe, 0.);
    let middle = spot(&a, 0., 0., 0.);
    click_with(&mut a, &ctx, middle, Modifiers::NONE);
    assert_eq!(a.editor.scene.selection.faces.to_vec(), [0]);
}

/// The path runs between the last two picks, so a click there must not
/// add a far point after the one that was clicked (WFP-Q07).
#[test]
fn shortest_path_mode_runs_between_the_clicked_points() {
    let (mut a, ctx) = squares(Mode::Vertex, Style::Wireframe, 0.);
    a.selection_preferences.shortest_path_mode = true;
    let (from, to) = (spot(&a, -1., -1., 0.), spot(&a, 1., 1., 0.));
    click_with(&mut a, &ctx, from, Modifiers::NONE);
    assert_eq!(points(&a), [0]);
    click_with(&mut a, &ctx, to, Modifiers::SHIFT);
    let picked = points(&a);
    assert_eq!(picked.len(), 3, "{picked:?}");
    assert!(picked.contains(&2) && picked.iter().all(|&v| v < FAR));
}

#[test]
fn double_clicking_a_far_edge_starts_from_that_edge() {
    let (mut a, ctx) = squares(Mode::Edge, Style::Wireframe, 30.);
    let far = spot(&a, -1., 0., 30.);
    click_with(&mut a, &ctx, far, Modifiers::NONE);
    click_with(&mut a, &ctx, far, Modifiers::NONE);
    let picked = edges(&a);
    assert!(picked.contains(&(4, 7)), "{picked:?}");
    assert!(picked.iter().all(|e| e.0 >= FAR), "{picked:?}");
}

/// Every piece the first click took a point of grows: both in Wireframe,
/// only the front one in a shaded view.
#[test]
fn double_clicking_stacked_points_takes_the_pieces_the_click_reaches() {
    for (style, count) in [(Style::Wireframe, 8), (Style::Shaded, 4)] {
        let (mut a, ctx) = squares(Mode::Vertex, style, 0.);
        let corner = spot(&a, -1., -1., 0.);
        for _ in 0..2 {
            click_with(&mut a, &ctx, corner, Modifiers::NONE);
        }
        assert_eq!(points(&a), (0..count).collect::<Vec<u32>>(), "{style:?}");
    }
}

#[test]
fn polygon_selection_decides_whether_a_click_reaches_through() {
    use PolygonSelection as P;
    for (choice, wireframe, shaded) in [
        (P::FrontfaceAndWireframe, true, false),
        (P::FrontfaceAndBackface, true, false),
        (P::FrontfaceOnly, false, false),
        (P::AlwaysRaycast, false, false),
        (P::NoRaycast, true, true),
    ] {
        for (style, reaches) in [(Style::Wireframe, wireframe), (Style::Shaded, shaded)] {
            for (mode, y) in [(Mode::Vertex, -1.), (Mode::Edge, 0.)] {
                let (mut a, ctx) = squares(mode, style, 30.);
                a.selection_preferences.polygon_selection = choice;
                let far = spot(&a, -1., y, 30.);
                click_with(&mut a, &ctx, far, Modifiers::NONE);
                let count = a.editor.scene.selection.component_count();
                assert_eq!(count, usize::from(reaches), "{choice:?} {style:?} {mode:?}");
            }
        }
    }
}

#[test]
fn the_highlight_shows_what_the_click_takes() {
    for (mode, y) in [(Mode::Vertex, -1.), (Mode::Edge, 0.)] {
        for right in [0., 3.6, 6., 10.4, 25.] {
            for style in [Style::Wireframe, Style::Shaded] {
                let (a, _) = squares(mode, style, 10.);
                let (p, r) = (spot(&a, -1., y, right), a.viewport_rect);
                let lit = a.rollover_hits(p, r, &a.pick_surface());
                let taken = a.click_hits(p, r);
                assert_eq!(lit, taken, "{mode:?} {style:?} {right} px");
            }
        }
    }
}

#[test]
fn another_mesh_in_front_does_not_block() {
    let (mut a, ctx) = squares(Mode::Vertex, Style::Wireframe, 30.);
    let far = spot(&a, -1., -1., 30.);
    let target = a.editor.scene.selection.item.unwrap();
    a.run(Command::NewMesh);
    let wall = [(-3., -3.), (3., -3.), (3., 3.), (-3., 3.)];
    a.editor.scene.active_mut().unwrap().mesh = operandi_core::Mesh {
        vertices: wall.map(|(x, y)| DVec3::new(x, y, 2.)).to_vec(),
        faces: vec![face(vec![0, 1, 2, 3])].into(),
        ..Default::default()
    }
    .into();
    for others in [false, true] {
        a.selection_preferences.pick_other_meshes = others;
        a.run(Command::SelectItem(Some(target)));
        a.run(Command::Mode(Mode::Vertex));
        click_with(&mut a, &ctx, far, Modifiers::NONE);
        assert_eq!(a.editor.scene.selection.item, Some(target));
        assert_eq!(points(&a), [FAR], "pick other meshes: {others}");
        a.run(Command::ClearSelection);
    }
}

/// Presses at `from`, moves to `to` and releases there.
fn stroke(a: &mut Operandi, ctx: &Context, from: Pos2, to: Pos2) {
    draw(a, ctx, SIZE, vec![Event::PointerMoved(from)]);
    draw(a, ctx, SIZE, vec![pointer(from, true, Modifiers::NONE)]);
    draw(a, ctx, SIZE, vec![Event::PointerMoved(to)]);
    draw(a, ctx, SIZE, vec![pointer(to, false, Modifiers::NONE)]);
}

/// WFP-32: a slip while clicking doesn't pick up the edges around it.
#[test]
fn a_stroke_takes_only_the_closest_edge_at_each_spot() {
    let (near, far) = ((0, 3), (4, 7));
    // (pixels right of the near edge at the press, slip, what it takes).
    for (right, slip, expected) in [
        (0., 1., vec![near]),
        (0., 2., vec![near]),
        (0., 4.2, vec![near, far]),
    ] {
        let (mut a, ctx) = squares(Mode::Edge, Style::Wireframe, 7.4);
        let from = spot(&a, -1., 0., right);
        stroke(&mut a, &ctx, from, from + vec2(slip, 0.));
        assert_eq!(edges(&a), expected, "{slip} px");
    }
    // Along both edges, 3 px from the far one and 4.4 from the near one.
    let (mut a, ctx) = squares(Mode::Edge, Style::Wireframe, 7.4);
    let from = spot(&a, -1., 0., 4.4);
    stroke(&mut a, &ctx, from, from + vec2(0., 60.));
    assert_eq!(edges(&a), [far]);
}
