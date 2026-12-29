//! Forum report 2026-11-28: with Cube and Cylinder the base could be drawn
//! but the second drag (the depth handle, or a drag anywhere) did nothing.
//! These drive real frames, the way the pointer does.
use crate::tests::{draw, pointer};
use crate::*;

const SIZE: Vec2 = vec2(1440., 900.);

fn setup(tool: Tool) -> (Operandi, Context) {
    let root = crate::layouts_tests::data_root();
    let ctx = Context::default();
    let mut a = crate::layouts_tests::launch(&root, &ctx);
    a.execute("layout.restore Model");
    for _ in 0..3 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    a.activate(tool);
    draw(&mut a, &ctx, SIZE, vec![]);
    (a, ctx)
}

/// Hover, press, drag to `to` over two frames, release.
fn drag(a: &mut Operandi, ctx: &Context, from: Pos2, to: Pos2) {
    let mid = from + (to - from) / 2.;
    for events in [
        vec![Event::PointerMoved(from)],
        vec![pointer(from, true, Modifiers::NONE)],
        vec![Event::PointerMoved(mid)],
        vec![Event::PointerMoved(to)],
        vec![pointer(to, false, Modifiers::NONE)],
        vec![],
    ] {
        draw(a, ctx, SIZE, events);
    }
}

fn live_tool(a: &Operandi) -> Option<Tool> {
    a.editor.session.live.as_ref().map(|l| l.tool)
}

fn base_then_depth(tool: Tool) {
    let (mut a, ctx) = setup(tool);
    let c = a.viewport_rect.center();
    drag(&mut a, &ctx, c, c + vec2(80., 60.));
    assert_eq!(live_tool(&a), Some(tool), "the tool stays after the base");
    let base = a.editor.scene.clone();
    assert_ne!(
        base,
        a.editor.session.live.as_ref().unwrap().base,
        "drew a base"
    );
    // The second drag: from where the base ended, straight up the screen.
    let from = c + vec2(40., 30.);
    drag(&mut a, &ctx, from, from - vec2(0., 80.));
    assert_eq!(
        live_tool(&a),
        Some(tool),
        "the tool stays after the depth drag"
    );
    assert_ne!(
        a.editor.scene,
        base,
        "{}: the second drag changed the shape ({})",
        tool.label(),
        a.status
    );
}

#[test]
fn cube_second_drag_gives_the_base_depth() {
    base_then_depth(Tool::Box);
}

#[test]
fn cylinder_second_drag_gives_the_base_depth() {
    base_then_depth(Tool::Cylinder);
}

/// #42: a Cylinder drawn on the XY plane (a Front view's) stands along Z,
/// the base's normal, and keeps that axis when the depth drag gives it
/// height: it no longer flips to stand along Y.
#[test]
fn cylinder_drawn_on_a_side_plane_keeps_facing_it() {
    let (mut a, ctx) = setup(Tool::Cylinder);
    // The plane can't change while a tool is on: fix it, then start.
    a.run(Command::Cancel);
    a.run(Command::Workplane(operandi_core::scene::Workplane {
        rotation: None,
        fixed: true,
        plane: 2,
        center: DVec3::ZERO,
    }));
    a.activate(Tool::Cylinder);
    draw(&mut a, &ctx, SIZE, vec![]);
    let c = a.viewport_rect.center();
    drag(&mut a, &ctx, c, c + vec2(80., 60.));
    let live = a.editor.session.live.clone().expect("the tool stays");
    let radius = live.params.radial.expect("a radial shape").radius;
    let flat = (0..3).find(|&k| radius[k] == 0.);
    let Some(flat) = flat else {
        panic!("the base is flat: {radius:?} ({})", a.status);
    };
    // The radius runs along the plane's axes (WPT-15): its Y is world Z.
    assert_eq!(flat, 1, "drawn on the XY plane: {radius:?}");
    assert_eq!(a.shape_axis(flat).abs(), DVec3::Z);
    assert_eq!(
        live.params.radial_axis, flat,
        "the axis is the base's normal"
    );
}

/// Every handle on a drawn base takes a drag: the depth one most of all.
fn each_handle_drags(tool: Tool) {
    let (mut a, ctx) = setup(tool);
    let c = a.viewport_rect.center();
    drag(&mut a, &ctx, c, c + vec2(80., 60.));
    let r = a.viewport_rect;
    let ids: Vec<usize> = a.handles(r).iter().map(|h| h.0).collect();
    assert!(!ids.is_empty(), "{}: the base shows handles", tool.label());
    for id in ids {
        // Positions move as earlier handles move the shape: ask again.
        let Some((_, _, end, label)) = a.handles(r).into_iter().find(|h| h.0 == id) else {
            continue;
        };
        let centre = a
            .camera
            .project(a.editor.session.live.as_ref().unwrap().params.position, r);
        let away = match centre {
            Some((c, _)) if c.distance(end) > 1. => (end - c).normalized(),
            _ => vec2(0., -1.),
        };
        let before = a.editor.scene.clone();
        drag(&mut a, &ctx, end, end + away * 40.);
        assert_eq!(
            live_tool(&a),
            Some(tool),
            "handle {id} {label}: the tool stays"
        );
        assert_ne!(
            a.editor.scene,
            before,
            "{}: handle {id} {label} at {end:?} moved nothing ({})",
            tool.label(),
            a.status
        );
    }
}

#[test]
fn cube_handles_drag() {
    each_handle_drags(Tool::Box);
}

#[test]
fn cylinder_handles_drag() {
    each_handle_drags(Tool::Cylinder);
}

/// Top, Front and Right views look straight down the base's depth axis,
/// so there is no handle to see: a drag anywhere up the screen gives the
/// flat base depth toward the viewer (PRIM-Q05, provisional).
fn end_on_depth(tool: Tool) {
    use crate::camera::View;
    for (view, axis) in [(View::Top, 1), (View::Front, 2), (View::Right, 0)] {
        let (mut a, ctx) = setup(tool);
        a.camera.view = view;
        draw(&mut a, &ctx, SIZE, vec![]);
        let c = a.viewport_rect.center();
        drag(&mut a, &ctx, c, c + vec2(80., 60.));
        let depth = |a: &Operandi| {
            let p = &a.editor.session.live.as_ref().unwrap().params;
            match p.radial {
                Some(radial) => radial.radius[axis],
                None => p.size[axis],
            }
        };
        assert_eq!(depth(&a), 0., "{view:?}: the base is flat");
        let from = c + vec2(40., 30.);
        drag(&mut a, &ctx, from, from - vec2(0., 50.));
        let label = tool.label();
        assert!(
            depth(&a) > 0.05,
            "{label} {view:?}: the drag gave depth ({})",
            a.status
        );
        // Toward the viewer: the base's far side stays where it was drawn.
        let p = &a.editor.session.live.as_ref().unwrap().params;
        assert!(
            p.position[axis] > 0.,
            "{label} {view:?}: grew toward the viewer"
        );
        assert_eq!(live_tool(&a), Some(tool));
    }
}

#[test]
fn cube_end_on_views_take_a_depth_drag() {
    end_on_depth(Tool::Box);
}

#[test]
fn cylinder_end_on_views_take_a_depth_drag() {
    end_on_depth(Tool::Cylinder);
}

/// The forum's recording: zoomed far out (a 200 m grid), the base is
/// hundreds of metres across and one metre is under a pixel. The depth
/// handle must still show and drag, in perspective.
fn zoomed_out_depth(tool: Tool) {
    let (mut a, ctx) = setup(tool);
    a.camera.distance *= 300.;
    draw(&mut a, &ctx, SIZE, vec![]);
    let c = a.viewport_rect.center();
    drag(&mut a, &ctx, c, c + vec2(80., 60.));
    let r = a.viewport_rect;
    let extent = |a: &Operandi| {
        let p = &a.editor.session.live.as_ref().unwrap().params;
        p.radial.map_or(p.size, |radial| radial.radius)
    };
    let label = tool.label();
    // The construction plane follows the view: the flat axis is the depth.
    let axis = (0..3)
        .find(|&i| extent(&a)[i] == 0.)
        .unwrap_or_else(|| panic!("{label}: the base is flat: {}", extent(&a)));
    assert!(
        extent(&a).max_element() > 50.,
        "{label}: a big base: {}",
        extent(&a)
    );
    let id = 4 + axis * 2;
    let (_, _, end, _) = a
        .handles(r)
        .into_iter()
        .find(|h| h.0 == id)
        .unwrap_or_else(|| panic!("{label}: the depth handle {id} shows: {:?}", a.handles(r)));
    let along = a
        .axis_per_unit(
            a.editor.session.live.as_ref().unwrap().params.position,
            [DVec3::X, DVec3::Y, DVec3::Z][axis],
            r,
        )
        .unwrap()
        .0;
    drag(&mut a, &ctx, end, end + along.normalized() * 50.);
    assert!(
        extent(&a)[axis] > 1.,
        "{label}: the depth handle dragged ({})",
        a.status
    );
}

#[test]
fn cube_depth_drags_zoomed_far_out() {
    zoomed_out_depth(Tool::Box);
}

#[test]
fn cylinder_depth_drags_zoomed_far_out() {
    zoomed_out_depth(Tool::Cylinder);
}

/// Jason 2026-12-18: a flat Sphere or Cylinder base draws as its one disc
/// polygon. A leftover stand-in disc (from before the flat base was real
/// geometry) used to be painted over it as well, so the two fought: a
/// speckled mess from above, a solid disc from below where the real
/// one-sided polygon shows nothing.
fn flat_base_draws_once(tool: Tool) {
    let (mut a, ctx) = setup(tool);
    let faces = a.editor.scene.active().map_or(0, |i| i.mesh.faces.len());
    let c = a.viewport_rect.center();
    drag(&mut a, &ctx, c, c + vec2(80., 60.));
    let mesh = &a.editor.scene.active().expect("a mesh").mesh;
    assert_eq!(mesh.faces.len(), faces + 1, "{}: one disc", tool.label());
    let sides = mesh.faces[faces].vertices.len();
    crate::viewport::PROJECTED_VERTEX_COUNTS.set(Some([0, 0]));
    draw(&mut a, &ctx, SIZE, vec![]);
    let [triangles, _] = crate::viewport::PROJECTED_VERTEX_COUNTS
        .take()
        .expect("the view drew");
    crate::viewport::PROJECTED_VERTEX_COUNTS.set(None);
    // The disc's own fill: at most a triangle per side, three corners each.
    assert!(
        triangles <= 3 * sides,
        "{}: {triangles} fill corners for one {sides}-sided disc",
        tool.label()
    );
    // Dropping the tool keeps the disc (drag-creation-2026-11-06 rule 4).
    a.run(Command::Drop);
    assert_eq!(live_tool(&a), None, "{}: dropped", tool.label());
    let mesh = &a.editor.scene.active().expect("a mesh").mesh;
    assert_eq!(
        mesh.faces.len(),
        faces + 1,
        "{}: Drop keeps the disc",
        tool.label()
    );
}

#[test]
fn flat_sphere_base_draws_once() {
    flat_base_draws_once(Tool::Sphere);
}

#[test]
fn flat_cylinder_base_draws_once() {
    flat_base_draws_once(Tool::Cylinder);
}
