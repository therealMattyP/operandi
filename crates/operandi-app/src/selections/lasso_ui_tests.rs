//! Right-drag lasso in Vertex mode through the viewport's own events, on
//! geometry the tools make (Jason's QA, 2026-11-10).
use crate::draw_tools::DrawKind;
use crate::tests::{draw, pointer};
use crate::*;

const SIZE: Vec2 = vec2(1440., 900.);

fn right(pos: Pos2, pressed: bool, modifiers: Modifiers) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Secondary,
        pressed,
        modifiers,
    }
}

/// Right-drag a closed loop through `path`, a frame per point.
fn lasso(a: &mut Operandi, ctx: &Context, path: &[Pos2], modifiers: Modifiers) {
    draw(a, ctx, SIZE, vec![Event::PointerMoved(path[0])]);
    draw(a, ctx, SIZE, vec![right(path[0], true, modifiers)]);
    for &p in &path[1..] {
        draw(a, ctx, SIZE, vec![Event::PointerMoved(p)]);
    }
    draw(a, ctx, SIZE, vec![Event::PointerMoved(path[0])]);
    draw(a, ctx, SIZE, vec![right(path[0], false, modifiers)]);
    draw(a, ctx, SIZE, vec![]);
}

/// A rectangle loop around the screen box from `lo` to `hi`, padded.
fn around(lo: Pos2, hi: Pos2, pad: f32) -> Vec<Pos2> {
    vec![
        pos2(lo.x - pad, lo.y - pad),
        pos2(hi.x + pad, lo.y - pad),
        pos2(hi.x + pad, hi.y + pad),
        pos2(lo.x - pad, hi.y + pad),
    ]
}

fn front_app() -> (Operandi, Context) {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.editor.history.undo.clear();
    a.camera.view = View::Front;
    a.camera.distance = 12.;
    let ctx = Context::default();
    theme::install(&ctx);
    draw(&mut a, &ctx, SIZE, vec![]);
    draw(&mut a, &ctx, SIZE, vec![]);
    (a, ctx)
}

fn click(a: &mut Operandi, ctx: &Context, p: Pos2) {
    draw(a, ctx, SIZE, vec![Event::PointerMoved(p)]);
    draw(a, ctx, SIZE, vec![pointer(p, true, Modifiers::NONE)]);
    draw(a, ctx, SIZE, vec![pointer(p, false, Modifiers::NONE)]);
    draw(a, ctx, SIZE, vec![]);
}

fn to_vertex_mode(a: &mut Operandi, ctx: &Context) {
    a.run(Command::Mode(Mode::Vertex));
    draw(a, ctx, SIZE, vec![]);
}

fn screen_bounds(a: &Operandi) -> (Pos2, Pos2) {
    let item = a.editor.scene.active().unwrap();
    let r = a.viewport_rect;
    let points: Vec<Pos2> = item
        .mesh
        .vertices
        .iter()
        .map(|&v| {
            a.camera
                .project(a.editor.scene.world_point(item.id, v), r)
                .unwrap()
                .0
        })
        .collect();
    let b = Rect::from_points(&points);
    (b.min, b.max)
}

fn selected(a: &Operandi) -> Vec<u32> {
    let mut v = a.editor.scene.selection.vertices.clone();
    v.sort_unstable();
    v.to_vec()
}

#[test]
fn front_view_lasso_takes_a_drawn_curves_points() {
    let (mut a, ctx) = front_app();
    a.category = toolbox::Category::Create;
    a.activate_draw(DrawKind::Curve);
    draw(&mut a, &ctx, SIZE, vec![]);
    let c = a.viewport_rect.center();
    for d in [vec2(-120., 0.), vec2(0., -80.), vec2(120., 0.)] {
        click(&mut a, &ctx, c + d);
    }
    a.drop_draw();
    draw(&mut a, &ctx, SIZE, vec![]);
    to_vertex_mode(&mut a, &ctx);
    let n = a.editor.scene.active().unwrap().mesh.vertices.len() as u32;
    assert_eq!(n, 3, "curve points: {}", a.status);
    let (lo, hi) = screen_bounds(&a);
    lasso(&mut a, &ctx, &around(lo, hi, 30.), Modifiers::NONE);
    assert_eq!(selected(&a), (0..n).collect::<Vec<_>>(), "{}", a.status);
    // Part of the curve: only the left point.
    lasso(
        &mut a,
        &ctx,
        &around(c + vec2(-150., -30.), c + vec2(-90., 30.), 0.),
        Modifiers::NONE,
    );
    assert_eq!(selected(&a).len(), 1, "{}", a.status);
    // Edges are the curve's spans; the curve is one element.
    a.run(Command::Mode(Mode::Edge));
    lasso(&mut a, &ctx, &around(lo, hi, 30.), Modifiers::NONE);
    assert_eq!(a.editor.scene.selection.edges.len(), 2, "{}", a.status);
    a.run(Command::Mode(Mode::Polygon));
    lasso(&mut a, &ctx, &around(lo, hi, 30.), Modifiers::NONE);
    assert_eq!(a.editor.scene.selection.faces.len(), 1, "{}", a.status);
}

#[test]
fn front_view_lasso_works_after_a_curve_then_a_box() {
    // Jason's steps one after the other: the box lands beside the curve,
    // and the curve used to make the whole lasso refuse.
    let (mut a, ctx) = front_app();
    a.category = toolbox::Category::Create;
    a.activate_draw(DrawKind::Curve);
    draw(&mut a, &ctx, SIZE, vec![]);
    let c = a.viewport_rect.center();
    for d in [vec2(-300., 200.), vec2(-250., 150.), vec2(-200., 200.)] {
        click(&mut a, &ctx, c + d);
    }
    a.drop_draw();
    a.activate(Tool::Box);
    draw(&mut a, &ctx, SIZE, vec![]);
    let (from, to) = (c + vec2(-100., -80.), c + vec2(100., 80.));
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![
            Event::PointerMoved(from),
            pointer(from, true, Modifiers::NONE),
        ],
    );
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(to)]);
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![pointer(to, false, Modifiers::NONE)],
    );
    a.run(Command::Drop);
    draw(&mut a, &ctx, SIZE, vec![]);
    to_vertex_mode(&mut a, &ctx);
    lasso(&mut a, &ctx, &around(from, to, 20.), Modifiers::NONE);
    let got = a.editor.scene.selection.component_count();
    assert!(got >= 4, "plane corners: {got}, {}", a.status);
    // Around nothing: deselects.
    lasso(
        &mut a,
        &ctx,
        &around(c + vec2(250., 150.), c + vec2(320., 220.), 0.),
        Modifiers::NONE,
    );
    assert_eq!(
        a.editor.scene.selection.component_count(),
        0,
        "{}",
        a.status
    );
}

#[test]
fn front_view_lasso_takes_a_flat_box_tool_planes_points() {
    let (mut a, ctx) = front_app();
    a.activate(Tool::Box);
    draw(&mut a, &ctx, SIZE, vec![]);
    let c = a.viewport_rect.center();
    let (from, to) = (c + vec2(-100., -80.), c + vec2(100., 80.));
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![
            Event::PointerMoved(from),
            pointer(from, true, Modifiers::NONE),
        ],
    );
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(to)]);
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![pointer(to, false, Modifiers::NONE)],
    );
    a.run(Command::Drop);
    draw(&mut a, &ctx, SIZE, vec![]);
    to_vertex_mode(&mut a, &ctx);
    let n = a.editor.scene.active().unwrap().mesh.vertices.len() as u32;
    assert!(n >= 4, "plane points: {n}, {}", a.status);
    let (lo, hi) = screen_bounds(&a);
    lasso(&mut a, &ctx, &around(lo, hi, 30.), Modifiers::NONE);
    assert_eq!(selected(&a), (0..n).collect::<Vec<_>>(), "{}", a.status);
}

#[test]
fn lasso_around_nothing_deselects_but_shift_and_ctrl_keep_the_selection() {
    let (mut a, ctx) = front_app();
    a.editor.scene.active_mut().unwrap().mesh = operandi_core::Mesh {
        vertices: vec![
            DVec3::new(-1., -1., 0.),
            DVec3::new(1., -1., 0.),
            DVec3::new(1., 1., 0.),
            DVec3::new(-1., 1., 0.),
        ],
        faces: vec![operandi_core::Face {
            vertices: vec![0, 1, 2, 3],
            uv: None,
            material: "Default".into(),
            smooth: false,
            part: None,
            material_label: None,
        }]
        .into(),
        ..Default::default()
    }
    .into();
    to_vertex_mode(&mut a, &ctx);
    a.editor.scene.selection.vertices = vec![0, 1].into();
    draw(&mut a, &ctx, SIZE, vec![]);
    let r = a.viewport_rect;
    let empty = around(
        r.left_bottom() + vec2(40., -120.),
        r.left_bottom() + vec2(120., -40.),
        0.,
    );
    for mods in [Modifiers::SHIFT, Modifiers::CTRL] {
        lasso(&mut a, &ctx, &empty, mods);
        assert_eq!(selected(&a), vec![0, 1], "{mods:?}: {}", a.status);
    }
    lasso(&mut a, &ctx, &empty, Modifiers::NONE);
    assert!(selected(&a).is_empty(), "{}", a.status);
    a.run(Command::Undo);
    assert_eq!(selected(&a), vec![0, 1], "one undo step brings it back");
}

/// Two cubes in Item mode with nothing selected (the tester, 2026-11-29):
/// `ahead` side by side, else one straight behind the other.
fn two_cubes(ahead: bool) -> (Operandi, Context, [u64; 2]) {
    let (mut a, ctx) = front_app();
    a.run(Command::NewMesh);
    let ids: Vec<u64> = a
        .editor
        .scene
        .items
        .iter()
        .filter(|i| i.is_mesh())
        .map(|i| i.id)
        .collect();
    let (first, second) = (ids[ids.len() - 2], ids[ids.len() - 1]);
    for (k, id) in [first, second].into_iter().enumerate() {
        let item = a
            .editor
            .scene
            .items
            .iter_mut()
            .find(|i| i.id == id)
            .unwrap();
        *item.mesh =
            operandi_core::primitive::cube_geometry(glam::DVec3::ZERO, glam::DVec3::ONE).unwrap();
        item.transform.translation = if ahead {
            glam::DVec3::new(if k == 0 { -1.5 } else { 1.5 }, 0., 0.)
        } else {
            glam::DVec3::new(0., 0., if k == 0 { 0. } else { -3. })
        };
    }
    a.run(Command::Mode(Mode::Item));
    a.run(Command::SelectItem(None));
    draw(&mut a, &ctx, SIZE, vec![]);
    draw(&mut a, &ctx, SIZE, vec![]);
    (a, ctx, [first, second])
}

fn items_selected(a: &Operandi) -> Vec<u64> {
    let mut v = a.editor.scene.selected_items();
    v.sort_unstable();
    v
}

#[test]
fn item_mode_right_drag_lasso_selects_items_with_nothing_selected() {
    let (mut a, ctx, ids) = two_cubes(true);
    assert!(items_selected(&a).is_empty());
    let c = a.viewport_rect.center();
    lasso(
        &mut a,
        &ctx,
        &around(c - vec2(300., 150.), c + vec2(300., 150.), 0.),
        Modifiers::NONE,
    );
    let mut want = ids.to_vec();
    want.sort_unstable();
    assert_eq!(items_selected(&a), want, "{}", a.status);
}

#[test]
fn item_mode_left_drag_paints_items_from_empty_space() {
    let (mut a, ctx, ids) = two_cubes(true);
    let r = a.viewport_rect;
    let at = |id: u64| {
        a.camera
            .project(a.editor.scene.world_point(id, glam::DVec3::ZERO), r)
            .unwrap()
            .0
    };
    let (p0, p1) = (at(ids[0]), at(ids[1]));
    // From empty space above, down onto the first, across to the second.
    let start = p0 - vec2(0., 200.);
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(start)]);
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![pointer(start, true, Modifiers::NONE)],
    );
    for p in [p0, p0.lerp(p1, 0.5), p1] {
        draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(p)]);
    }
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![pointer(p1, false, Modifiers::NONE)],
    );
    draw(&mut a, &ctx, SIZE, vec![]);
    let mut want = ids.to_vec();
    want.sort_unstable();
    assert_eq!(items_selected(&a), want, "{}", a.status);
}

#[test]
fn item_mode_middle_drag_lasso_selects_through() {
    let middle = |pos: Pos2, pressed: bool| Event::PointerButton {
        pos,
        button: PointerButton::Middle,
        pressed,
        modifiers: Modifiers::NONE,
    };
    // One cube hides the other: the plain lasso takes the front one, the
    // middle-button lasso both.
    let (mut a, ctx, ids) = two_cubes(false);
    let c = a.viewport_rect.center();
    let path = around(c - vec2(200., 200.), c + vec2(200., 200.), 0.);
    lasso(&mut a, &ctx, &path, Modifiers::NONE);
    assert_eq!(items_selected(&a).len(), 1, "plain: {}", a.status);
    a.run(Command::SelectItem(None));
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(path[0])]);
    draw(&mut a, &ctx, SIZE, vec![middle(path[0], true)]);
    for &p in &path[1..] {
        draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(p)]);
    }
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(path[0])]);
    draw(&mut a, &ctx, SIZE, vec![middle(path[0], false)]);
    draw(&mut a, &ctx, SIZE, vec![]);
    let mut want = ids.to_vec();
    want.sort_unstable();
    assert_eq!(items_selected(&a), want, "through: {}", a.status);
}

/// Two quads with the same screen outline and opposite winding.
fn overlapping_quads(a: &mut Operandi) {
    use crate::tests::face;

    a.editor.scene.active_mut().unwrap().mesh = operandi_core::Mesh {
        vertices: [1., -1.]
            .into_iter()
            .flat_map(|z| {
                [
                    DVec3::new(-1., -1., z),
                    DVec3::new(1., -1., z),
                    DVec3::new(1., 1., z),
                    DVec3::new(-1., 1., z),
                ]
            })
            .collect(),
        faces: vec![face(vec![0, 1, 2, 3]), face(vec![7, 6, 5, 4])].into(),
        ..Default::default()
    }
    .into();
}

#[test]
fn wireframe_selection_paint_reaches_both_sides() {
    use crate::view_display::Style;

    for (mode, target) in [
        (Mode::Vertex, DVec3::new(-1., -1., 0.)),
        (Mode::Edge, DVec3::new(-1., 0., 0.)),
        (Mode::Polygon, DVec3::ZERO),
    ] {
        for (style, expected) in [(Style::Shaded, 1), (Style::Wireframe, 2)] {
            let (mut a, ctx) = front_app();
            overlapping_quads(&mut a);
            a.run(Command::Mode(mode));
            a.display.set_style(style, false);
            draw(&mut a, &ctx, SIZE, vec![]);
            let end = a.camera.project(target, a.viewport_rect).unwrap().0;
            let start = end - vec2(180., 0.);
            draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(start)]);
            draw(
                &mut a,
                &ctx,
                SIZE,
                vec![pointer(start, true, Modifiers::NONE)],
            );
            draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(end)]);
            draw(
                &mut a,
                &ctx,
                SIZE,
                vec![pointer(end, false, Modifiers::NONE)],
            );
            assert_eq!(
                a.editor.scene.selection.component_count(),
                expected,
                "{mode:?}"
            );
        }
    }
}

/// The right button reaches through in Wireframe (#2318), the middle one
/// takes what is visible (LSH-50, LSH-51).
#[test]
fn wireframe_lasso_reaches_both_sides_with_the_right_button_only() {
    let (mut a, ctx) = front_app();
    overlapping_quads(&mut a);
    a.display
        .set_style(crate::view_display::Style::Wireframe, false);
    draw(&mut a, &ctx, SIZE, vec![]);
    let (lo, hi) = screen_bounds(&a);
    let region = around(lo, hi, 20.);
    for (mode, all, visible) in [
        (Mode::Vertex, 8, 4),
        (Mode::Edge, 8, 4),
        (Mode::Polygon, 2, 1),
    ] {
        a.run(Command::Mode(mode));
        for (middle, expected) in [(false, all), (true, visible)] {
            let hits = a.lasso_hits(&region, middle, a.viewport_rect).unwrap();
            assert_eq!(hits[0].1.len(), expected, "{mode:?}, middle = {middle}");
        }
    }

    // A cube seen at an angle shows 9 of its 12 edges.
    a.editor.scene.active_mut().unwrap().mesh =
        operandi_core::primitive::cube_geometry(DVec3::ZERO, DVec3::ONE)
            .unwrap()
            .into();
    a.camera.view = View::Perspective;
    a.run(Command::Mode(Mode::Edge));
    draw(&mut a, &ctx, SIZE, vec![]);
    let (lo, hi) = screen_bounds(&a);
    let region = around(lo, hi, 20.);
    for (middle, expected) in [(false, 12), (true, 9)] {
        let hits = a.lasso_hits(&region, middle, a.viewport_rect).unwrap();
        assert_eq!(hits[0].1.len(), expected, "cube, middle = {middle}");
    }
}

/// #3226, measured (LSH-01, LSH-20, LSH-30): a box around one corner of a cube
/// seen straight on holds just the edge that runs away from the viewer, and
/// its two points. A wireframe view takes them all, a shaded one only the
/// near point.
#[test]
fn lasso_takes_an_edge_seen_end_on_only_in_wireframe() {
    use crate::view_display::Style;
    for view in [View::Front, View::Top] {
        for (style, edges, points) in [(Style::Wireframe, 1, 2), (Style::Shaded, 0, 1)] {
            let (mut a, ctx) = front_app();
            a.editor.scene.active_mut().unwrap().mesh =
                operandi_core::primitive::cube_geometry(DVec3::ZERO, DVec3::ONE)
                    .unwrap()
                    .into();
            a.camera.view = view;
            a.display.set_style(style, false);
            draw(&mut a, &ctx, SIZE, vec![]);
            let (lo, _) = screen_bounds(&a);
            let corner = around(lo, lo, 20.);
            for (mode, expected) in [(Mode::Edge, edges), (Mode::Vertex, points)] {
                a.run(Command::Mode(mode));
                a.run(Command::ClearSelection);
                lasso(&mut a, &ctx, &corner, Modifiers::NONE);
                let taken = a.editor.scene.selection.component_count();
                assert_eq!(taken, expected, "{view:?} {style:?} {mode:?}");
            }
        }
    }
}

/// Ours (LSH-15): a point exactly behind another point or an outline of its
/// own mesh is hidden, every time, wherever the cube is in the view. In the
/// reference some of a cube's far corners now and then count as visible.
#[test]
fn what_lies_exactly_behind_a_cubes_outline_is_always_hidden() {
    use crate::view_display::Style;
    let (mut a, ctx) = front_app();
    let views = [
        View::Front,
        View::Back,
        View::Top,
        View::Bottom,
        View::Left,
        View::Right,
    ];
    let mut wrong = Vec::new();
    for (at, size) in [
        (DVec3::ZERO, DVec3::ONE),
        (DVec3::new(0.137, -0.291, 0.713), DVec3::ONE),
        (DVec3::new(-1.1, 0.7, 0.3), DVec3::new(0.3, 1.7, 0.9)),
    ] {
        a.editor.scene.active_mut().unwrap().mesh =
            operandi_core::primitive::cube_geometry(at, size)
                .unwrap()
                .into();
        // The last one is turned about Y, and still straight from Top.
        for (shift, turn) in [
            (DVec3::ZERO, 0.),
            (DVec3::new(0.1, 0.2, -0.3), 0.),
            (DVec3::new(0.1, 0.2, -0.3), 0.37),
        ] {
            let placed = &mut a.editor.scene.active_mut().unwrap().transform;
            placed.translation = shift;
            placed.rotation = DVec3::Y * turn;
            for (view, distance) in views.into_iter().flat_map(|v| [(v, 12.), (v, 7.3)]) {
                if turn != 0. && !matches!(view, View::Top | View::Bottom) {
                    continue;
                }
                a.camera.view = view;
                a.camera.distance = distance;
                // Wireframe's middle button and Shaded's right one.
                for (style, middle) in [(Style::Wireframe, true), (Style::Shaded, false)] {
                    a.display.set_style(style, false);
                    for mode in [Mode::Edge, Mode::Vertex] {
                        a.run(Command::Mode(mode));
                        draw(&mut a, &ctx, SIZE, vec![]);
                        let (lo, hi) = screen_bounds(&a);
                        let region = around(lo, hi, 20.);
                        let hits = a.lasso_hits(&region, middle, a.viewport_rect).unwrap();
                        let taken = hits[0].1.len();
                        if taken != 4 {
                            wrong.push((at, shift, turn, view, distance, mode, taken));
                        }
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} wrong: {wrong:?}", wrong.len());
}
