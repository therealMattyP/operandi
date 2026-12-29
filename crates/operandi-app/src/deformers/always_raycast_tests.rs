//! Element Move's Always Raycast (EMV-01..09), on a cube of 4 × 4 × 4
//! segments in a perspective view.
use crate::selection_preferences::PolygonSelection;
use crate::tests::{draw, pointer};
use crate::tool_form::ToolFields;
use crate::view_display::Style;
use crate::*;
use operandi_core::{Mesh, TweakElement, TweakMode, TweakOptions};

const SIZE: Vec2 = vec2(1200., 800.);
/// How far, in pixels, every visible wire is from the places pressed.
const CLEAR: f32 = 16.;

fn cube(position: DVec3) -> Mesh {
    operandi_core::segmented_cube(position, DVec3::ONE, [4; 3]).unwrap()
}

/// `mesh` with Element Move live, factory options and `style`.
fn app(mesh: Mesh, style: Style) -> (Operandi, Context) {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.editor.scene.active_mut().unwrap().mesh = mesh.into();
    a.camera.view = View::Perspective;
    a.camera.target = DVec3::ZERO;
    a.camera.distance = 2.2;
    a.camera.yaw = 0.35;
    a.camera.pitch = 0.3;
    a.display.set_style(style, false);
    a.run(Command::Mode(Mode::Vertex));
    let ctx = Context::default();
    theme::install(&ctx);
    draw(&mut a, &ctx, SIZE, vec![]);
    a.activate(Tool::Tweak);
    draw(&mut a, &ctx, SIZE, vec![]);
    (a, ctx)
}

fn options(a: &Operandi) -> TweakOptions {
    a.editor.session.live.as_ref().unwrap().params.tweak_options
}

fn set(a: &mut Operandi, mode: TweakMode, always_raycast: bool) {
    let mut p = a.editor.session.live.as_ref().unwrap().params.clone();
    p.tweak_options.mode = mode;
    p.tweak_options.always_raycast = always_raycast;
    a.run(Command::Preview(p));
}

fn mesh(a: &Operandi) -> Mesh {
    (*a.editor.scene.active().unwrap().mesh).clone()
}

fn screen(a: &Operandi, at: DVec3) -> Pos2 {
    a.camera.project(at, a.viewport_rect).unwrap().0
}

fn grabbed(a: &Operandi, p: Pos2) -> Option<TweakElement> {
    a.tweak_pick(p, a.viewport_rect).map(|p| p.grab.element)
}

/// The far-side vertex, edge middle or polygon middle farthest on screen
/// from every wire that faces the viewer.
fn far_from_near_wires(a: &Operandi, spots: impl IntoIterator<Item = DVec3>) -> (usize, Pos2) {
    let mesh = mesh(a);
    let surface = a.pick_surface();
    let shows = |at| surface.visible(&a.camera, at, a.viewport_rect);
    let near: Vec<(Pos2, Pos2)> = mesh
        .edges()
        .into_iter()
        .map(|(x, y)| (mesh.vertices[x as usize], mesh.vertices[y as usize]))
        .filter(|&(x, y)| shows(x.lerp(y, 0.5)))
        .map(|(x, y)| (screen(a, x), screen(a, y)))
        .collect();
    let clear = |p: Pos2| {
        let distance = |&(x, y): &(Pos2, Pos2)| input::segment_distance(p, x, y);
        near.iter().map(distance).fold(f32::INFINITY, f32::min)
    };
    let (index, p) = spots
        .into_iter()
        .enumerate()
        .filter(|&(_, at)| !shows(at))
        .map(|(i, at)| (i, screen(a, at)))
        .max_by(|x, y| clear(x.1).total_cmp(&clear(y.1)))
        .unwrap();
    assert!(clear(p) > CLEAR, "{} px", clear(p));
    (index, p)
}

fn far_vertex(a: &Operandi) -> (u32, Pos2) {
    let (v, p) = far_from_near_wires(a, mesh(a).vertices);
    (v as u32, p)
}

fn far_edge(a: &Operandi) -> ((u32, u32), Pos2) {
    let mesh = mesh(a);
    let edges = mesh.edges();
    let middle =
        |&(x, y): &(u32, u32)| mesh.vertices[x as usize].lerp(mesh.vertices[y as usize], 0.5);
    let (e, p) = far_from_near_wires(a, edges.iter().map(middle));
    (edges[e], p)
}

fn centre(mesh: &Mesh, f: usize) -> DVec3 {
    let corners = &mesh.faces[f].vertices;
    let sum: DVec3 = corners.iter().map(|&v| mesh.vertices[v as usize]).sum();
    sum / corners.len() as f64
}

/// The middle of the polygon that faces the viewer most squarely, clear of
/// every wire, near and far.
fn front_middle(a: &Operandi) -> (u32, Pos2) {
    let mesh = mesh(a);
    let wires: Vec<(Pos2, Pos2)> = mesh
        .edges()
        .into_iter()
        .map(|(x, y)| (x as usize, y as usize))
        .map(|(x, y)| (screen(a, mesh.vertices[x]), screen(a, mesh.vertices[y])))
        .collect();
    let radius = a.pick_radius();
    let surface = a.pick_surface();
    for f in 0..mesh.faces.len() {
        let mid = centre(&mesh, f);
        if !surface.visible(&a.camera, mid, a.viewport_rect) {
            continue;
        }
        // A far wire may cross the middle itself; the face is wide enough
        // to step off it.
        for dx in -20..=20 {
            for dy in -20..=20 {
                let p = screen(a, mid) + vec2(dx as f32, dy as f32);
                let on = surface.pick_in(&a.camera, p, a.viewport_rect, None);
                if on.is_some_and(|hit| hit.1 as usize == f)
                    && wires
                        .iter()
                        .all(|&(x, y)| input::segment_distance(p, x, y) > radius + 1.)
                {
                    return (f as u32, p);
                }
            }
        }
    }
    panic!("no polygon with a clear middle");
}

fn drag(a: &mut Operandi, ctx: &Context, from: Pos2) {
    let to = from + vec2(40., -24.);
    draw(a, ctx, SIZE, vec![Event::PointerMoved(from)]);
    draw(a, ctx, SIZE, vec![pointer(from, true, Modifiers::NONE)]);
    draw(a, ctx, SIZE, vec![Event::PointerMoved(from.lerp(to, 0.5))]);
    draw(a, ctx, SIZE, vec![Event::PointerMoved(to)]);
    draw(a, ctx, SIZE, vec![pointer(to, false, Modifiers::NONE)]);
}

/// The points a drag from `from` moves.
fn moved(a: &mut Operandi, ctx: &Context, from: Pos2) -> Vec<u32> {
    let before = mesh(a).vertices;
    drag(a, ctx, from);
    let after = mesh(a).vertices;
    (0..before.len())
        .filter(|&v| before[v] != after[v])
        .map(|v| v as u32)
        .collect()
}

fn corners_of(mesh: &Mesh, faces: impl IntoIterator<Item = u32>) -> Vec<u32> {
    let mut points: Vec<u32> = faces
        .into_iter()
        .flat_map(|f| mesh.faces[f as usize].vertices.clone())
        .collect();
    points.sort_unstable();
    points.dedup();
    points
}

#[test]
fn emv01_starts_on_and_emv02_is_remembered() {
    let (mut a, ctx) = app(cube(DVec3::ZERO), Style::Wireframe);
    assert!(options(&a).always_raycast);
    set(&mut a, TweakMode::Auto, false);
    a.run(Command::Drop);
    a.activate(Tool::Tweak);
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(!options(&a).always_raycast);
}

#[test]
fn emv04_on_grabs_the_front_polygon_over_the_far_side() {
    let (a, _) = app(cube(DVec3::ZERO), Style::Wireframe);
    let (front, middle) = front_middle(&a);
    assert_eq!(grabbed(&a, middle), Some(TweakElement::Polygon(front)));
    for p in [far_vertex(&a).1, far_edge(&a).1] {
        assert!(matches!(grabbed(&a, p), Some(TweakElement::Polygon(_))));
    }
}

#[test]
fn emv05_off_grabs_far_points_and_edges_and_no_polygon() {
    let start = || {
        let (mut a, ctx) = app(cube(DVec3::ZERO), Style::Wireframe);
        set(&mut a, TweakMode::Auto, false);
        (a, ctx)
    };
    let (mut a, ctx) = start();
    let (v, p) = far_vertex(&a);
    assert_eq!(moved(&mut a, &ctx, p), [v]);
    a.run(Command::Undo);
    assert_eq!(mesh(&a).vertices, cube(DVec3::ZERO).vertices);

    let (mut a, ctx) = start();
    let ((x, y), p) = far_edge(&a);
    assert_eq!(moved(&mut a, &ctx, p), [x.min(y), x.max(y)]);

    let (mut a, ctx) = start();
    let (_, p) = front_middle(&a);
    assert_eq!(grabbed(&a, p), None);
    assert_eq!(moved(&mut a, &ctx, p), Vec::<u32>::new());
}

#[test]
fn a_back_polygon_seen_through_a_hole_is_never_grabbed() {
    // The cube without the side facing the viewer, straight on.
    let mut open = cube(DVec3::ZERO);
    let front = |f: &operandi_core::Face, m: &Mesh| {
        f.vertices.iter().all(|&v| m.vertices[v as usize].z > 0.49)
    };
    let kept: Vec<_> = open
        .faces
        .iter()
        .filter(|f| !front(f, &open))
        .cloned()
        .collect();
    open.faces = kept.into();
    let (mut a, ctx) = app(open, Style::Wireframe);
    a.camera.yaw = 0.;
    a.camera.pitch = 0.;
    draw(&mut a, &ctx, SIZE, vec![]);
    let p = screen(&a, DVec3::new(0.125, 0.125, -0.5));
    for on in [true, false] {
        set(&mut a, TweakMode::Auto, on);
        assert_eq!(grabbed(&a, p), None, "box {on}");
    }
}

#[test]
fn emv06_vertex_mode_reaches_far_points_only_with_the_box_off() {
    let (mut a, _) = app(cube(DVec3::ZERO), Style::Wireframe);
    let (v, p) = far_vertex(&a);
    let (_, middle) = front_middle(&a);
    for (on, expected) in [(true, None), (false, Some(TweakElement::Vertex(v)))] {
        set(&mut a, TweakMode::Vertex, on);
        assert_eq!(grabbed(&a, p), expected, "box {on}");
        assert_eq!(grabbed(&a, middle), None, "box {on}");
    }
}

#[test]
fn emv07_polygon_mode_grabs_every_polygon_on_a_far_wire() {
    let (mut a, ctx) = app(cube(DVec3::ZERO), Style::Wireframe);
    let (front, middle) = front_middle(&a);
    set(&mut a, TweakMode::Polygon, true);
    assert_eq!(grabbed(&a, middle), Some(TweakElement::Polygon(front)));
    set(&mut a, TweakMode::Polygon, false);
    assert_eq!(grabbed(&a, middle), None);

    let before = mesh(&a);
    let (v, p) = far_vertex(&a);
    let round: Vec<u32> = before.point_faces().of(v).to_vec();
    assert_eq!(round.len(), 4);
    assert_eq!(moved(&mut a, &ctx, p), corners_of(&before, round));
    a.run(Command::Undo);

    let ((x, y), p) = far_edge(&a);
    let sides: Vec<u32> = before.edge_faces()[&(x.min(y), x.max(y))]
        .iter()
        .map(|&f| f as u32)
        .collect();
    assert_eq!(sides.len(), 2);
    assert_eq!(moved(&mut a, &ctx, p), corners_of(&before, sides));
}

#[test]
fn emv03_solid_views_ignore_the_box() {
    for style in Style::ALL {
        if style == Style::Wireframe {
            continue;
        }
        let (mut a, _) = app(cube(DVec3::ZERO), style);
        let spots = [far_vertex(&a).1, far_edge(&a).1, front_middle(&a).1];
        for mode in TweakMode::ALL {
            set(&mut a, mode, true);
            let on = spots.map(|p| grabbed(&a, p));
            set(&mut a, mode, false);
            assert_eq!(spots.map(|p| grabbed(&a, p)), on, "{style:?} {mode:?}");
        }
    }
}

/// Front view: `cube`'s near and far sides line up exactly.
fn front_app(mode: TweakMode) -> (Operandi, Context) {
    let (mut a, ctx) = app(cube(DVec3::ZERO), Style::Wireframe);
    a.camera.view = View::Front;
    draw(&mut a, &ctx, SIZE, vec![]);
    set(&mut a, mode, false);
    (a, ctx)
}

/// Points whose x and y are one of `spots`, at any depth `z` accepts.
fn column(mesh: &Mesh, spots: &[(f64, f64)], z: impl Fn(f64) -> bool) -> Vec<u32> {
    let on = |v: &DVec3| {
        let near = |&(x, y): &(f64, f64)| (v.x - x).abs() < 1e-9 && (v.y - y).abs() < 1e-9;
        spots.iter().any(near) && z(v.z)
    };
    (0..mesh.vertices.len() as u32)
        .filter(|&v| on(&mesh.vertices[v as usize]))
        .collect()
}

#[test]
fn emv23_everything_exactly_lined_up_moves_together() {
    let before = cube(DVec3::ZERO);
    for mode in [TweakMode::Auto, TweakMode::AutoCenter, TweakMode::Vertex] {
        // (pressed at, how many points move): a corner, an inner point.
        for (x, y, count) in [(0.5, 0.5, 5), (0.25, 0.25, 2)] {
            let (mut a, ctx) = front_app(mode);
            let p = screen(&a, DVec3::new(x, y, 0.5));
            let points = column(&before, &[(x, y)], |_| true);
            assert_eq!(points.len(), count);
            assert_eq!(moved(&mut a, &ctx, p), points, "{mode:?} {x}");
            a.run(Command::Undo);
            assert_eq!(mesh(&a).vertices, before.vertices, "one undo step");
        }
    }
    // An inner edge: front and back.
    for mode in [TweakMode::Auto, TweakMode::Edge, TweakMode::EdgeCenter] {
        let (mut a, ctx) = front_app(mode);
        let p = screen(&a, DVec3::new(0.125, 0.25, 0.5));
        let points = column(&before, &[(0., 0.25), (0.25, 0.25)], |_| true);
        assert_eq!(points.len(), 4);
        assert_eq!(moved(&mut a, &ctx, p), points, "{mode:?}");
    }
}

/// Two loose squares, near and far, `apart` pixels from each other on
/// screen: points 0..4 near, 4..8 far, left edges (0, 3) and (4, 7).
fn squares(mode: TweakMode, apart: f32) -> (Operandi, Context) {
    let (mut a, ctx) = front_app(mode);
    let at = |x: f64| screen(&a, DVec3::new(x, 0., 0.)).x;
    let shift = f64::from(apart) / f64::from(at(1.) - at(0.));
    let square = |z: f64, x: f64| {
        [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)].map(|(u, v)| DVec3::new(u + x, v, z))
    };
    let mesh = Mesh {
        vertices: [square(0.5, 0.), square(-0.5, shift)].concat(),
        faces: vec![
            crate::tests::face(vec![0, 1, 2, 3]),
            crate::tests::face(vec![4, 5, 6, 7]),
        ]
        .into(),
        ..Default::default()
    };
    a.run(Command::Drop);
    a.editor.scene.active_mut().unwrap().mesh = mesh.into();
    a.activate(Tool::Tweak);
    set(&mut a, mode, false);
    draw(&mut a, &ctx, SIZE, vec![]);
    (a, ctx)
}

#[test]
fn emv20_and_21_auto_takes_the_closest_point_and_vertex_mode_all_in_reach() {
    for (mode, right, expected) in [
        (TweakMode::Auto, 1.5, vec![0]),
        (TweakMode::Auto, 3.5, vec![4]),
        (TweakMode::Vertex, 1.5, vec![0, 4]),
        (TweakMode::Vertex, 3.5, vec![0, 4]),
    ] {
        let (mut a, ctx) = squares(mode, 5.);
        let p = screen(&a, DVec3::new(-0.5, -0.5, 0.5)) + vec2(right, 0.);
        assert_eq!(moved(&mut a, &ctx, p), expected, "{mode:?} {right} px");
    }
}

#[test]
fn emv22_edges_take_the_closest_and_those_equally_close() {
    for mode in [TweakMode::Auto, TweakMode::Edge] {
        for (apart, right, expected) in [
            (7.4, 2., vec![0, 3]),
            (7.4, 5.4, vec![4, 7]),
            (2.4, 1.2, vec![0, 3, 4, 7]),
        ] {
            let (mut a, ctx) = squares(mode, apart);
            let p = screen(&a, DVec3::new(-0.5, 0., 0.5)) + vec2(right, 0.);
            assert_eq!(moved(&mut a, &ctx, p), expected, "{mode:?} {right} px");
        }
    }
}

#[test]
fn emv25_edge_and_polygon_modes_take_all_that_meets_at_a_point() {
    for (mode, points) in [
        (TweakMode::Edge, 5),
        (TweakMode::EdgeCenter, 5),
        (TweakMode::Polygon, 9),
        (TweakMode::PolygonCenter, 9),
    ] {
        let (mut a, ctx) = app(cube(DVec3::ZERO), Style::Wireframe);
        set(&mut a, mode, false);
        let p = far_vertex(&a).1;
        assert_eq!(moved(&mut a, &ctx, p).len(), points, "{mode:?}");
    }
    // The near side does the same.
    let (mut a, ctx) = app(cube(DVec3::ZERO), Style::Wireframe);
    set(&mut a, TweakMode::Polygon, false);
    let before = mesh(&a);
    let surface = a.pick_surface();
    let shows = |v: &u32| {
        surface.visible(&a.camera, before.vertices[*v as usize], a.viewport_rect)
            && before.point_faces().of(*v).len() == 4
    };
    let v = (0..before.vertices.len() as u32).find(shows).unwrap();
    let p = screen(&a, before.vertices[v as usize]);
    let got = moved(&mut a, &ctx, p);
    let round = corners_of(&before, before.point_faces().of(v).to_vec());
    assert!(round.iter().all(|c| got.contains(c)));
}

#[test]
fn emv26_center_modes_hold_the_middle_of_a_far_edge() {
    let (mut a, _) = app(cube(DVec3::ZERO), Style::Wireframe);
    set(&mut a, TweakMode::EdgeCenter, false);
    let ((x, y), p) = far_edge(&a);
    let mesh = mesh(&a);
    let pick = a.tweak_pick(p, a.viewport_rect).unwrap();
    assert_eq!(pick.grab.element, TweakElement::Edge(x, y));
    let middle = mesh.vertices[x as usize].lerp(mesh.vertices[y as usize], 0.5);
    assert!((pick.at - middle).length() < 1e-9);
}

#[test]
fn the_polygon_selection_preference_decides_too() {
    use PolygonSelection::*;
    for (preference, style, through) in [
        (FrontfaceAndWireframe, Style::Wireframe, true),
        (AlwaysRaycast, Style::Wireframe, false),
        (NoRaycast, Style::Wireframe, true),
        (FrontfaceAndWireframe, Style::Shaded, false),
        (AlwaysRaycast, Style::Shaded, false),
        (NoRaycast, Style::Shaded, true),
    ] {
        let (mut a, _) = app(cube(DVec3::ZERO), style);
        a.selection_preferences.polygon_selection = preference;
        set(&mut a, TweakMode::Auto, false);
        let (v, p) = far_vertex(&a);
        let far = Some(TweakElement::Vertex(v));
        assert_eq!(grabbed(&a, p) == far, through, "{preference:?} {style:?}");
        // The box on keeps the far side out of reach.
        set(&mut a, TweakMode::Auto, true);
        assert!(matches!(grabbed(&a, p), Some(TweakElement::Polygon(_))));
    }
}

#[test]
fn symmetry_mirrors_everything_grabbed_together() {
    let (mut a, ctx) = front_app(TweakMode::Auto);
    a.run(Command::Drop);
    a.run(Command::Symmetry(operandi_core::Symmetry::x()));
    a.activate(Tool::Tweak);
    set(&mut a, TweakMode::Auto, false);
    let before = mesh(&a);
    let p = screen(&a, DVec3::new(0.25, 0.25, 0.5));
    let both = column(&before, &[(0.25, 0.25), (-0.25, 0.25)], |_| true);
    assert_eq!(moved(&mut a, &ctx, p), both);
}

#[test]
fn emv09_an_unselected_mesh_in_front_never_blocks() {
    for style in [Style::Wireframe, Style::Shaded] {
        for on in [true, false] {
            let (mut a, ctx) = app(cube(DVec3::ZERO), style);
            a.selection_preferences.pick_other_meshes = true;
            set(&mut a, TweakMode::Auto, on);
            let expected = front_middle(&a);
            let target = a.editor.scene.selection.item;
            let alone = grabbed(&a, expected.1);

            a.run(Command::Drop);
            a.run(Command::NewMesh);
            // Halfway to the camera, larger on screen than the cube.
            let eye = a.camera.ray(expected.1, a.viewport_rect).0;
            a.editor.scene.active_mut().unwrap().mesh = cube(eye * 0.6).into();
            a.run(Command::SelectItem(target));
            a.run(Command::Mode(Mode::Vertex));
            a.activate(Tool::Tweak);
            draw(&mut a, &ctx, SIZE, vec![]);
            assert_eq!(options(&a).always_raycast, on);
            assert_eq!(grabbed(&a, expected.1), alone, "{style:?}, box {on}");
        }
    }
}

#[test]
fn the_panel_shows_the_box_between_connected_elements_and_shape() {
    let (a, _) = app(cube(DVec3::ZERO), Style::Wireframe);
    let p = crate::live_fields::LiveFields::params(&a).unwrap();
    let form = crate::live_fields::LiveFields::form(&a, &p);
    let labels: Vec<String> = form.fields().iter().map(|f| f.row.label.clone()).collect();
    let at = |name: &str| labels.iter().position(|l| l == name).unwrap();
    assert_eq!(at("Always Raycast"), at("Connected Elements") + 1);
    assert_eq!(at("Shape"), at("Always Raycast") + 1);
}
