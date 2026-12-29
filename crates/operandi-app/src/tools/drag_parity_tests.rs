//! Drag-tool parity v0.2 (spec drag-tool-parity-2026-12-04, DT-03..15):
//! bevel haul rate, Ctrl fine drags, Shift new steps, middle drags after a
//! step, Edge Bevel's vertical Mitering drag, Edge-mode Ctrl+Shift
//! extrude, the Cube's right drag and Pen Merge. Original test scenes.
use crate::tests::pointer;
use crate::tools::drag_anywhere_tests::{ONE, Rig, TWO, counts};
use crate::viewport::BEVEL_HAUL_RATE;
use crate::*;

/// Metres per view point at the rig's framing (the drags' view scale).
fn per_px(rig: &Rig) -> f64 {
    rig.a.camera.distance / (rig.a.viewport_rect.height() as f64 * 0.9)
}

/// A left drag with `mods` held, in four steps.
fn drag_with(rig: &mut Rig, from: Pos2, by: Vec2, mods: Modifiers) {
    rig.frame(vec![Event::PointerMoved(from)]);
    rig.frame(vec![pointer(from, true, mods)]);
    for step in 1..=4 {
        rig.frame(vec![Event::PointerMoved(from + by * (step as f32 / 4.))]);
    }
    rig.frame(vec![pointer(from + by, false, mods)]);
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

/// DT-03 (measured): Polygon Bevel's Inset moves 0.28 of the pointer.
#[test]
fn dt03_bevel_inset_hauls_at_028_of_the_pointer() {
    let mut rig = Rig::new(Mode::Polygon);
    rig.activate(Tool::Bevel);
    let corner = rig.corner();
    rig.drag(corner, vec2(100., 0.));
    let want = BEVEL_HAUL_RATE * 100. * per_px(&rig);
    assert!(
        close(rig.params().inset, want),
        "{} vs {want}",
        rig.params().inset
    );
}

/// DT-03 and DT-12 (measured): Edge Bevel's Width sideways and Mitering
/// Offset up/down, at the bevel rate (both together, DT-Q19).
#[test]
fn dt12_edge_bevel_up_drives_mitering() {
    let mut rig = Rig::new(Mode::Edge);
    rig.activate(Tool::EdgeBevel);
    let corner = rig.corner();
    rig.drag(corner, vec2(0., -100.));
    let want = BEVEL_HAUL_RATE * 100. * per_px(&rig);
    let p = rig.params();
    assert!(
        close(p.edge_bevel.support, want),
        "{}",
        p.edge_bevel.support
    );
    assert_eq!(p.chamfer.offset, 0.);
    rig.drag(corner, vec2(100., 0.));
    let p = rig.params();
    assert!(close(p.chamfer.offset, want), "{}", p.chamfer.offset);
    assert!(close(p.edge_bevel.support, want), "up/down kept");
}

/// DT-17 (measured): Smooth Shift and Thicken drive one value, Shift,
/// sideways at the bevel rate; up/down drives nothing. A drag that starts
/// upward still follows its sideways part (no lock, DT-Q19).
#[test]
fn dt17_smooth_shift_and_thicken_drive_shift_sideways_only() {
    for tool in [Tool::SmoothShift, Tool::Thicken] {
        let mut rig = Rig::new(Mode::Polygon);
        rig.activate(tool);
        let corner = rig.corner();
        // The first click starts it.
        rig.drag(corner, vec2(0., 0.));
        let start = rig.params().smooth_shift.offset;
        drag_with(&mut rig, corner, vec2(100., -30.), Modifiers::NONE);
        let want = start + BEVEL_HAUL_RATE * 100. * per_px(&rig);
        let got = rig.params().smooth_shift.offset;
        assert!(
            close(got, want),
            "{tool:?}: {got} vs {want}: {}",
            rig.a.status
        );

        let mut rig = Rig::new(Mode::Polygon);
        rig.activate(tool);
        let corner = rig.corner();
        rig.drag(corner, vec2(0., 0.));
        let before = rig.params().smooth_shift;
        drag_with(&mut rig, corner, vec2(20., -100.), Modifiers::NONE);
        let want = before.offset + BEVEL_HAUL_RATE * 20. * per_px(&rig);
        let got = rig.params().smooth_shift.offset;
        assert!(close(got, want), "{tool:?}: upward first: {got} vs {want}");
    }
}

/// DT-17 rates, DT-Q19 (lock corrected 2026-12-07): Edge and Vertex
/// Extrude drive Inset sideways and Shift up, both together, at the bevel
/// rate.
#[test]
fn dt17_edge_and_vertex_extrude_drive_both_values() {
    for (mode, tool) in [
        (Mode::Edge, Tool::EdgeExtrude),
        (Mode::Vertex, Tool::VertexExtrude),
    ] {
        let mut rig = Rig::new(mode);
        rig.activate(tool);
        let corner = rig.corner();
        drag_with(&mut rig, corner, vec2(100., -30.), Modifiers::NONE);
        let rate = BEVEL_HAUL_RATE * per_px(&rig);
        let p = rig.params();
        assert!(close(p.inset, rate * 100.), "{tool:?}: inset {}", p.inset);
        assert!(close(p.shift, rate * 30.), "{tool:?}: shift {}", p.shift);
    }
}

/// DT-18 (measured): the Inset tool's drag right insets more, left goes
/// negative, at the bevel rate.
#[test]
fn dt18_inset_drag_right_insets_more() {
    for dx in [100., -100.] {
        let mut rig = Rig::new(Mode::Polygon);
        rig.activate(Tool::Inset);
        let corner = rig.corner();
        rig.drag(corner, vec2(dx, 0.));
        let want = BEVEL_HAUL_RATE * dx as f64 * per_px(&rig);
        let got = rig.params().inset;
        assert!(close(got, want), "{dx}: {got} vs {want}: {}", rig.a.status);
    }
}

/// Smart Inset drags off its handle like Inset: right insets more, left
/// less, at the bevel rate. Its Offset stops at 0.
#[test]
fn smart_inset_drag_right_insets_more() {
    let mut rig = Rig::new(Mode::Polygon);
    rig.activate(Tool::SmartInset);
    let corner = rig.corner();
    let rate = BEVEL_HAUL_RATE * per_px(&rig);
    let points = |rig: &Rig| rig.a.editor.scene.active().unwrap().mesh.vertices.len();
    let before = points(&rig);
    for (dx, want) in [(100., rate * 100.), (-40., rate * 60.), (-200., 0.)] {
        rig.drag(corner, vec2(dx, 0.));
        let got = rig.params().smart_inset.offset;
        assert!(close(got, want), "{dx}: {got} vs {want}: {}", rig.a.status);
        assert_eq!(points(&rig) > before, want > 0., "{dx}: the mesh follows");
    }
}

/// DT-09 (measured): Ctrl + drag off the handles is ten times finer, on
/// both values (DT-Q19).
#[test]
fn dt09_ctrl_drag_off_the_handles_is_ten_times_finer() {
    let mut rig = Rig::new(Mode::Polygon);
    rig.activate(Tool::Bevel);
    let corner = rig.corner();
    drag_with(&mut rig, corner, vec2(100., -60.), Modifiers::CTRL);
    let want = 0.1 * BEVEL_HAUL_RATE * 100. * per_px(&rig);
    let p = rig.params();
    assert!(
        close(p.inset, want),
        "{} vs {want}: {}",
        p.inset,
        rig.a.status
    );
    let want = 0.1 * BEVEL_HAUL_RATE * 60. * per_px(&rig);
    assert!(close(p.shift, want), "{} vs {want}", p.shift);
}

/// DT-10 (measured, one case): Shift + drag after a step keeps it, starts
/// a new step from zero and hauls ten times faster.
#[test]
fn dt10_shift_drag_starts_a_new_step_from_zero_ten_times_faster() {
    let mut rig = Rig::new(Mode::Polygon);
    rig.activate(Tool::Bevel);
    let corner = rig.corner();
    rig.drag(corner, vec2(50., 0.));
    assert_eq!(counts(&rig), ONE, "{}", rig.a.status);
    drag_with(&mut rig, corner, vec2(50., 0.), Modifiers::SHIFT);
    assert_eq!(counts(&rig), TWO, "{}", rig.a.status);
    let want = 10. * BEVEL_HAUL_RATE * 50. * per_px(&rig);
    let p = rig.params();
    assert!(close(p.inset, want), "{} vs {want}", p.inset);
    assert_eq!(p.shift, 0.);
}

/// DT-07 (measured): a middle drag after a Bevel step repeats it and adds
/// the drag to the value it started along, at 0.64 of the plain rate.
#[test]
fn dt07_bevel_middle_drag_adds_to_the_repeat() {
    let mut rig = Rig::new(Mode::Polygon);
    rig.activate(Tool::Bevel);
    let corner = rig.corner();
    rig.drag(corner, vec2(50., 0.));
    let first = rig.params().inset;
    rig.middle_drag(corner, vec2(100., 0.));
    assert_eq!(counts(&rig), TWO, "{}", rig.a.status);
    let want = first + 0.64 * BEVEL_HAUL_RATE * 100. * per_px(&rig);
    let p = rig.params();
    assert!((p.inset - want).abs() < 1e-6, "{} vs {want}", p.inset);
    assert_eq!(p.shift, 0.);
}

/// DT-05 (measured): after a step, Edge Bevel's middle drag changes
/// Depth on that step (one step, the Width kept).
#[test]
fn dt05_edge_bevel_middle_drag_after_a_step_keeps_one_step() {
    let mut rig = Rig::new(Mode::Edge);
    rig.activate(Tool::EdgeBevel);
    let corner = rig.corner();
    rig.drag(corner, vec2(50., 0.));
    let one = counts(&rig);
    let width = rig.params().chamfer.offset;
    assert!(width > 0., "{}", rig.a.status);
    rig.middle_drag(corner, vec2(100., 0.));
    let p = rig.params();
    assert!(
        close(p.chamfer.depth, 132.),
        "{}: {}",
        p.chamfer.depth,
        rig.a.status
    );
    assert_eq!(p.chamfer.offset, width);
    assert_eq!(counts(&rig), one);
}

/// DT-11 (measured): Ctrl+Shift drag with Move in Edge mode, off the
/// handles, extrudes the edge: a new edge moved with the pointer, joined
/// to the old one by a new quad; Move is back afterwards.
#[test]
fn dt11_ctrl_shift_drag_in_edge_mode_extrudes_the_edge() {
    let mut rig = Rig::new(Mode::Edge);
    rig.a.editor.scene.selection.edges = vec![(0, 1)].into();
    rig.frame(vec![]);
    rig.activate(Tool::Move);
    let (points, faces) = counts(&rig);
    let corner = rig.corner();
    assert_eq!(rig.a.handle_hit(corner, rig.a.viewport_rect), None);
    drag_with(
        &mut rig,
        corner,
        vec2(0., 100.),
        Modifiers::CTRL | Modifiers::SHIFT,
    );
    assert_eq!(counts(&rig), (points + 2, faces + 1), "{}", rig.a.status);
    assert_eq!(rig.tool(), Some(Tool::Move));
    let m = &rig.a.editor.scene.active().unwrap().mesh;
    let low = m.vertices.iter().map(|v| v.y).fold(f64::MAX, f64::min);
    let want = -100. * per_px(&rig);
    assert!(
        (low - want).abs() < 1e-6,
        "the new edge moved 1:1: {low} vs {want}"
    );
}

#[test]
fn ctrl_shift_move_extends_edges_with_click_to_start_enabled() {
    for on_center_handle in [false, true] {
        let mut rig = Rig::new(Mode::Edge);
        rig.a.click_to_start = true;
        rig.a.editor.scene.selection.edges = vec![(0, 1)].into();
        rig.activate(Tool::Move);
        let (points, faces) = counts(&rig);
        let rect = rig.a.viewport_rect;
        let from = if on_center_handle {
            let center = rig.a.transform_handle_center();
            let at = rig.a.camera.project(center, rect).unwrap().0;
            assert_eq!(
                rig.a.handle_hit(at, rect),
                Some(crate::viewport::FREE_HANDLE)
            );
            at
        } else {
            rig.corner()
        };

        drag_with(
            &mut rig,
            from,
            vec2(0., 100.),
            Modifiers::CTRL | Modifiers::SHIFT,
        );

        assert_eq!(counts(&rig), (points + 2, faces + 1), "{}", rig.a.status);
        assert_eq!(rig.tool(), Some(Tool::Move));
        let edges = &rig.a.editor.scene.selection.edges;
        assert_eq!(edges.as_slice(), &[(points as u32, points as u32 + 1)]);
    }
}

/// A right drag with no modifiers, in four steps.
fn right_drag(rig: &mut Rig, from: Pos2, by: Vec2) {
    let press = |pos, pressed| Event::PointerButton {
        pos,
        pressed,
        modifiers: Modifiers::NONE,
        button: PointerButton::Secondary,
    };
    rig.frame(vec![Event::PointerMoved(from)]);
    rig.frame(vec![press(from, true)]);
    for step in 1..=4 {
        rig.frame(vec![Event::PointerMoved(from + by * (step as f32 / 4.))]);
    }
    rig.frame(vec![press(from + by, false)]);
}

/// A Cube drawn by a left drag around the view's centre, still live.
fn drawn_cube(rig: &mut Rig) {
    rig.activate(Tool::Box);
    let centre = rig.a.viewport_rect.center();
    rig.drag(centre - vec2(60., 60.), vec2(120., 120.));
    let live = rig.a.editor.session.live.as_ref().unwrap();
    assert!(rig.a.editor.scene != live.base, "{}", rig.a.status);
}

/// DT-13 (measured): after drawing, a right drag off the shape sets all
/// three counts together at the whole-step rate; vertical does nothing.
#[test]
fn dt13_cube_right_drag_off_the_shape_sets_every_count() {
    let mut rig = Rig::new(Mode::Polygon);
    drawn_cube(&mut rig);
    let base = rig.params().segments;
    let corner = rig.corner();
    right_drag(&mut rig, corner, vec2(100., 0.));
    let steps = (100. / operandi_core::haul::feel::WHOLE_STEP_PX) as u32;
    assert_eq!(
        rig.params().segments,
        base.map(|n| n + steps),
        "{}",
        rig.a.status
    );
    let after = rig.params().segments;
    right_drag(&mut rig, corner, vec2(0., -100.));
    assert_eq!(rig.params().segments, after, "vertical does nothing");
}

/// DT-13 / DT-24: starting on the shape, or with nothing drawn, only X
/// changes, one step per 66.7 px (200 px = 3 steps).
#[test]
fn dt13_cube_right_drag_on_the_shape_or_undrawn_is_slow_x_only() {
    let steps = 3;
    let mut rig = Rig::new(Mode::Polygon);
    drawn_cube(&mut rig);
    let base = rig.params().segments;
    let centre = rig.a.viewport_rect.center();
    right_drag(&mut rig, centre, vec2(200., 0.));
    assert_eq!(rig.params().segments, [base[0] + steps, base[1], base[2]]);

    let mut rig = Rig::new(Mode::Polygon);
    rig.activate(Tool::Box);
    let base = rig.params().segments;
    let corner = rig.corner();
    right_drag(&mut rig, corner, vec2(200., 0.));
    assert_eq!(rig.params().segments, [base[0] + steps, base[1], base[2]]);
}

/// DT-24 (measured): with nothing drawn, 100 px adds one X segment,
/// 200 px three and 300 px four (X = 1 + floor(px / 66.7) from 1).
#[test]
fn dt24_cube_slow_steps_follow_the_measured_samples() {
    for (px, added) in [(100., 1), (200., 3), (300., 4)] {
        let mut rig = Rig::new(Mode::Polygon);
        rig.activate(Tool::Box);
        let base = rig.params().segments;
        let corner = rig.corner();
        right_drag(&mut rig, corner, vec2(px, 0.));
        assert_eq!(rig.params().segments[0], base[0] + added, "{px} px");
    }
}

/// The Pen's draft points after a click at `at`.
fn pen_click(rig: &mut Rig, at: Pos2) -> Vec<DVec3> {
    rig.frame(vec![Event::PointerMoved(at)]);
    rig.frame(vec![pointer(at, true, Modifiers::NONE)]);
    rig.frame(vec![pointer(at, false, Modifiers::NONE)]);
    let draft = rig.a.editor.session.pen_draft.as_ref().expect("Pen draft");
    draft.points().to_vec()
}

/// DT-15 / DT-25 (measured): with Merge on, a click within about 25 px of a mesh point
/// lands exactly on it; off, or farther away, the click lands where it is.
#[test]
fn dt15_pen_merge_puts_a_near_click_on_the_mesh_point() {
    use crate::viewport::pen_merge::PEN_MERGE_PX;
    for (merge, off, lands) in [
        (true, PEN_MERGE_PX - 2., true),
        (true, PEN_MERGE_PX + 3., false),
        (false, 2., false),
    ] {
        let mut rig = Rig::new(Mode::Polygon);
        rig.a.execute("tool.set prim.pen on");
        rig.a.run(Command::PenOptions(PenOptions {
            merge,
            ..rig.a.editor.session.pen_draft.as_ref().unwrap().options()
        }));
        rig.frame(vec![]);
        let point = rig.a.editor.scene.active().unwrap().mesh.vertices[0];
        let world = rig
            .a
            .editor
            .scene
            .world_matrix(rig.a.editor.scene.active().unwrap().id)
            .unwrap()
            .transform_point3(point);
        let (at, _) = rig.a.camera.project(world, rig.a.viewport_rect).unwrap();
        let points = pen_click(&mut rig, at + vec2(off, 0.));
        let last = *points.last().unwrap();
        assert_eq!(
            last == world,
            lands,
            "merge {merge}, {off} px: {last} vs {world}"
        );
    }
}

/// DT-20 (measured): Ctrl+Shift drag off the handles with Rotate, Scale or
/// Transform in Edge mode extrudes the edge too, and the tool is back
/// afterwards.
#[test]
fn dt20_ctrl_shift_rotate_scale_transform_extrude_in_edge_mode() {
    for tool in [Tool::Rotate, Tool::Scale, Tool::Transform] {
        let mut rig = Rig::new(Mode::Edge);
        // Two edges, so the turn's centre is off each of them (turning one
        // edge about its own middle makes a self-crossing quad, which
        // Edge Extend refuses).
        rig.a.editor.scene.selection.edges = vec![(5, 6), (9, 10)].into();
        rig.frame(vec![]);
        rig.activate(tool);
        let (points, faces) = counts(&rig);
        let corner = rig.corner();
        // Rotate turns them about the axis across the view and Transform
        // moves them down (an up/down drag), so each new edge leaves its
        // old line.
        let by = if tool != Tool::Scale {
            vec2(0., 100.)
        } else {
            vec2(100., 0.)
        };
        drag_with(&mut rig, corner, by, Modifiers::CTRL | Modifiers::SHIFT);
        assert_eq!(
            counts(&rig),
            (points + 4, faces + 2),
            "{tool:?}: {}",
            rig.a.status
        );
        assert_eq!(rig.tool(), Some(tool));
        assert_eq!(rig.a.editor.session.extend_drag_return, None);
        // The new edge was transformed: it isn't where the old one is.
        let m = &rig.a.editor.scene.active().unwrap().mesh;
        let old = [5, 6, 9, 10].map(|v| m.vertices[v]);
        let moved = m.vertices[points..]
            .iter()
            .all(|v| old.iter().all(|o| v.distance(*o) > 1e-6));
        assert!(moved, "{tool:?}");
    }
}

/// DT-23 (measured): Ctrl+Shift drag with Move in Vertex mode copies
/// nothing; the point moves along its edge closest to the drag on screen,
/// by the whole drag length.
#[test]
fn dt23_ctrl_shift_move_in_vertex_mode_slides_along_an_edge() {
    for (by, along) in [
        (vec2(100., 0.), DVec3::X),
        (vec2(0., -100.), DVec3::Y),
        (vec2(100., -50.), DVec3::X),
        (vec2(-100., 30.), -DVec3::X),
    ] {
        let mut rig = Rig::new(Mode::Vertex);
        rig.activate(Tool::Move);
        let before = counts(&rig);
        let start = rig.a.editor.scene.active().unwrap().mesh.vertices[5];
        let corner = rig.corner();
        drag_with(&mut rig, corner, by, Modifiers::CTRL | Modifiers::SHIFT);
        assert_eq!(counts(&rig), before, "{by:?}: nothing copied");
        assert_eq!(rig.tool(), Some(Tool::Move));
        let at = rig.a.editor.scene.active().unwrap().mesh.vertices[5];
        let want = start + along * by.length() as f64 * per_px(&rig);
        assert!(
            at.distance(want) < 1e-6,
            "{by:?}: {at} vs {want}: {}",
            rig.a.status
        );
    }
}

/// DT-20 (measured, DT-Q18): Rotate's plain free drag turns 30 degrees
/// per 100 px, and Scale's uniform drag grows 100 % to 132 %.
#[test]
fn dt20_rotate_and_scale_plain_drags_match_the_measured_rates() {
    let start = pos2(400., 300.);
    let mut rig = Rig::new(Mode::Polygon);
    rig.activate(Tool::Rotate);
    let (base, r) = (rig.params(), rig.a.viewport_rect);
    rig.a.update_handle(
        crate::viewport::FREE_HANDLE,
        base,
        start,
        start + vec2(100., 0.),
        Tool::Rotate,
        r,
    );
    let turned = rig.params().delta.abs().max_element();
    assert!((turned - 30.).abs() < 1e-6, "{turned}: {}", rig.a.status);

    let mut rig = Rig::new(Mode::Polygon);
    rig.activate(Tool::Scale);
    let (base, r) = (rig.params(), rig.a.viewport_rect);
    rig.a.update_handle(
        crate::viewport::SCALE_UNIFORM_HANDLE,
        base,
        start,
        start + vec2(100., 0.),
        Tool::Scale,
        r,
    );
    let scaled = rig.params().delta;
    assert!(
        (scaled - DVec3::splat(1.32)).abs().max_element() < 1e-6,
        "{scaled}: {}",
        rig.a.status
    );
}

/// PF-04 (tester video): Radial Align's left drag off the handles sets
/// Radius sideways, from the measured radius when Radius is 0 (DP-11), and
/// Start Angle up and down; Weight is left to the middle drag.
#[test]
fn pf04_radial_align_left_drag_sets_radius_and_start_angle() {
    let mut rig = Rig::new(Mode::Polygon);
    rig.activate(Tool::RadialAlign);
    let measured = {
        let live = rig.a.editor.session.live.as_ref().unwrap();
        let mesh = &live.base.active().unwrap().mesh;
        operandi_core::deform_finish::radial_measured_radius(mesh, &live.base.selection).unwrap()
    };
    let weight = rig.params().radial_align.weight;
    let corner = rig.corner();
    rig.drag(corner, vec2(100., 0.));
    let o = rig.params().radial_align;
    let want = measured + 100. * per_px(&rig);
    assert!((o.radius - want).abs() < 1e-6, "{} vs {want}", o.radius);
    assert_eq!(o.start_angle, 0.);
    assert_eq!(o.weight, weight, "the left drag leaves Weight alone");
    rig.drag(corner, vec2(0., -40.));
    let o = rig.params().radial_align;
    let want = 40. * operandi_core::haul::feel::DEGREES_PER_PX;
    assert!((o.start_angle - want).abs() < 1e-9, "{}", o.start_angle);
}

/// PF-11c (probed 2026-12-14): Push shows one arrow along the selection's
/// normal, labelled Distance; dragging it out pushes out.
#[test]
fn pf11_push_arrow_sets_distance() {
    let mut rig = Rig::new(Mode::Polygon);
    // Seen from the front the arrow points straight at the camera.
    rig.a.camera.view = View::Perspective;
    rig.activate(Tool::Push);
    rig.frame(vec![]);
    let r = rig.a.viewport_rect;
    let before = rig.params().shift;
    let handles = rig.a.handles(r);
    assert_eq!(handles.len(), 1, "{handles:?}");
    let (id, base, tip, label) = handles[0].clone();
    assert_eq!((id, label.as_str()), (0, "Distance"));
    let out = (tip - base).normalized() * 40.;
    rig.drag(tip, out);
    assert!(rig.params().shift > before, "{}", rig.params().shift);
}

/// PF-11a (probed 2026-12-14): a click places Radial Align's centre
/// handle; then a centre gizmo and an edge point show. The edge point
/// changes Radius only; the X arrow moves the centre along X (it steers
/// the handles only, TX-07).
#[test]
fn pf11a_radial_align_click_sets_the_centre_and_handles_drag() {
    let mut rig = Rig::new(Mode::Polygon);
    rig.a.camera.view = View::Perspective;
    rig.activate(Tool::RadialAlign);
    rig.frame(vec![]);
    let r = rig.a.viewport_rect;
    let ids = |rig: &Rig| -> Vec<usize> { rig.a.handles(r).iter().map(|h| h.0).collect() };
    assert!(ids(&rig).is_empty(), "no handles before the click");
    let corner = rig.corner();
    rig.drag(corner, vec2(0., 0.));
    rig.frame(vec![]);
    let o = rig.params().radial_align;
    let center = rig
        .params()
        .hands_on
        .radial_center
        .expect("the click places the centre");
    assert!(
        ids(&rig).contains(&100) && ids(&rig).contains(&104),
        "{:?}",
        ids(&rig)
    );
    // The edge point: Radius changes, Start Angle and the centre don't.
    let edge = rig.a.handles(r).into_iter().find(|h| h.0 == 104).unwrap();
    let out = (edge.2 - edge.1).normalized() * 30.;
    rig.drag(edge.2, out);
    let after = rig.params().radial_align;
    assert!(after.radius > 0., "{}", after.radius);
    assert_eq!(after.start_angle, o.start_angle);
    assert_eq!(rig.params().hands_on.radial_center, Some(center));
    // The X arrow moves the centre along X only.
    rig.frame(vec![]);
    let x = rig.a.handles(r).into_iter().find(|h| h.0 == 101).unwrap();
    let along = (x.2 - x.1).normalized() * 30.;
    rig.drag(x.2, along);
    let moved = rig.params().hands_on.radial_center.unwrap();
    assert!(moved.x > center.x, "{moved} vs {center}");
    assert!((moved.y - center.y).abs() < 1e-9 && (moved.z - center.z).abs() < 1e-9);
}

#[test]
fn radial_align_click_centers_widget_on_selected_polygon() {
    let mut rig = Rig::new(Mode::Polygon);
    rig.a.editor.scene.selection.faces = vec![0].into();
    rig.activate(Tool::RadialAlign);
    let corner = rig.corner();
    rig.drag(corner, Vec2::ZERO);
    assert_eq!(
        rig.params().hands_on.radial_center,
        Some(DVec3::new(0.5, 0.5, 0.))
    );
}

/// An L of one-polygon width: its border points average to (7/6, 11/6),
/// while the middle of its box is (1.5, 1.5).
const L_SHAPE: [u32; 5] = [0, 3, 6, 7, 8];
const L_CENTER: DVec3 = DVec3::new(7. / 6., 11. / 6., 0.);

fn radial_center(rig: &Rig) -> Option<DVec3> {
    rig.params().hands_on.radial_center
}

/// RAC-02, RAC-03, RAC-05: the first click puts the centre on the average
/// of the border points wherever it lands, and a second changes nothing.
#[test]
fn radial_align_first_click_centers_on_the_border_points() {
    for on_mesh in [false, true] {
        let mut rig = Rig::new(Mode::Polygon);
        rig.a.editor.scene.selection.faces = L_SHAPE.to_vec().into();
        rig.activate(Tool::RadialAlign);
        let (corner, middle) = (rig.corner(), rig.a.viewport_rect.center());
        let (first, second) = if on_mesh {
            (middle, corner)
        } else {
            (corner, middle)
        };
        rig.drag(first, Vec2::ZERO);
        let center = radial_center(&rig).expect("the click places the handles");
        assert!(center.distance(L_CENTER) < 1e-9, "{center}");
        let before = rig.params();
        rig.drag(second + vec2(150., 90.), Vec2::ZERO);
        assert_eq!(radial_center(&rig), Some(center));
        assert_eq!(rig.params().radial_align, before.radial_align);
    }
}

/// RAC-03, RAC-10: the loop of edges round the polygons gives the same
/// centre, and it is a world position when the item is moved and turned.
#[test]
fn radial_align_centers_an_edge_loop_in_the_world() {
    let mut rig = Rig::new(Mode::Edge);
    let border = [
        (0, 1),
        (0, 4),
        (1, 5),
        (4, 8),
        (5, 9),
        (8, 12),
        (9, 10),
        (10, 11),
        (11, 15),
        (12, 13),
        (13, 14),
        (14, 15),
    ];
    rig.a.editor.scene.selection.edges = border.to_vec().into();
    let item = rig.a.editor.scene.active_mut().unwrap();
    item.transform.translation = DVec3::new(2., -1., 0.5);
    item.transform.rotation = DVec3::new(0., 0., 90.);
    let id = item.id;
    let want = rig
        .a
        .editor
        .scene
        .world_matrix(id)
        .unwrap()
        .transform_point3(L_CENTER);
    rig.activate(Tool::RadialAlign);
    let corner = rig.corner();
    rig.drag(corner, Vec2::ZERO);
    let center = radial_center(&rig).unwrap();
    assert!(center.distance(want) < 1e-9, "{center} vs {want}");
    assert!(center.distance(L_CENTER) > 0.1, "the item did move");
}

/// RAC-06: a drag in empty space as the very first action places the
/// handles too, and ends at the same Radius as a click and then the drag.
#[test]
fn radial_align_first_drag_places_the_handles() {
    let run = |click: bool| {
        let mut rig = Rig::new(Mode::Polygon);
        rig.a.editor.scene.selection.faces = L_SHAPE.to_vec().into();
        rig.activate(Tool::RadialAlign);
        let corner = rig.corner();
        if click {
            rig.drag(corner, Vec2::ZERO);
        }
        rig.drag(corner, vec2(98., 0.));
        (radial_center(&rig).unwrap(), rig.params().radial_align)
    };
    let (center, options) = run(false);
    assert!(center.distance(L_CENTER) < 1e-9, "{center}");
    assert_eq!(run(true), (center, options));
}

/// RAC-18: loose points centre on their plain average, not at the click.
#[test]
fn radial_align_centers_loose_points_on_their_average() {
    let mut rig = Rig::new(Mode::Vertex);
    rig.a.editor.scene.selection.vertices = vec![0, 3, 13].into();
    rig.activate(Tool::RadialAlign);
    let corner = rig.corner();
    rig.drag(corner, Vec2::ZERO);
    let center = radial_center(&rig).unwrap();
    assert!(
        center.distance(DVec3::new(4. / 3., 1., 0.)) < 1e-9,
        "{center}"
    );
}

/// RAC-14: with several patches the handles stand on the one that holds
/// the lowest polygon number, whatever was picked first and whatever its
/// points' numbers are.
#[test]
fn radial_align_handles_stand_on_the_lowest_polygons_patch() {
    for order in [vec![0, 8], vec![8, 0]] {
        let mut rig = Rig::new(Mode::Polygon);
        // Polygon 0 becomes the top right one, with the highest points.
        let mut mesh = (*rig.a.editor.scene.active().unwrap().mesh).clone();
        let mut faces = mesh.faces.to_vec();
        faces.reverse();
        mesh.faces = faces.into();
        rig.a.editor.scene.active_mut().unwrap().mesh = mesh.into();
        rig.a.editor.scene.selection.faces = order.into();
        rig.activate(Tool::RadialAlign);
        let corner = rig.corner();
        rig.drag(corner, Vec2::ZERO);
        let center = radial_center(&rig).unwrap();
        assert!(center.distance(DVec3::new(2.5, 2.5, 0.)) < 1e-9, "{center}");
    }
}

/// RAC-07, RAC-08: dragging the centre handle moves the circle with it,
/// Radius unchanged, and the edge point stays on the circle.
#[test]
fn radial_align_center_drag_moves_the_circle() {
    let mut rig = Rig::new(Mode::Polygon);
    rig.a.editor.scene.selection.faces = L_SHAPE.to_vec().into();
    rig.activate(Tool::RadialAlign);
    let corner = rig.corner();
    rig.drag(corner, Vec2::ZERO);
    rig.frame(vec![]);
    let shape = |rig: &Rig| rig.a.editor.scene.active().unwrap().mesh.vertices.clone();
    let r = rig.a.viewport_rect;
    let handle = |rig: &Rig, id: usize| rig.a.handles(r).into_iter().find(|h| h.0 == id).unwrap();
    let (before, start, radius) = (
        shape(&rig),
        radial_center(&rig).unwrap(),
        rig.params().radial_align.radius,
    );
    let (dot, edge) = (handle(&rig, 100).1, handle(&rig, 104).2);
    rig.drag(dot, vec2(40., -25.));
    let by = radial_center(&rig).unwrap() - start;
    assert!(by.length() > 0.01, "the handle moved: {}", rig.a.status);
    assert_eq!(rig.params().radial_align.radius, radius);
    // The four points that aren't in the L stay.
    for (i, (now, was)) in shape(&rig).iter().zip(&before).enumerate() {
        let want = if [2, 3, 6, 7].contains(&i) {
            *was
        } else {
            *was + by
        };
        assert!(now.distance(want) < 1e-9, "point {i}: {now} vs {want}");
    }
    let moved = handle(&rig, 104).2 - edge;
    assert!((moved - vec2(40., -25.)).length() < 0.5, "{moved:?}");
}

/// RAC-02, RAC-09: the first click aligns each patch to its own size, as
/// the tool measures it; it doesn't give them all the lead patch's Radius.
#[test]
fn radial_align_click_keeps_each_patchs_size() {
    let mut rig = Rig::new(Mode::Polygon);
    // The grid's bottom row, and one polygon of the top row.
    rig.a.editor.scene.selection.faces = vec![0, 1, 2, 7].into();
    rig.activate(Tool::RadialAlign);
    let corner = rig.corner();
    rig.drag(corner, Vec2::ZERO);
    let v = rig.a.editor.scene.active().unwrap().mesh.vertices.clone();
    let c = DVec3::new(1.5, 2.5, 0.);
    for i in [9, 10, 13, 14] {
        let r = v[i].distance(c);
        assert!((r - 0.5f64.sqrt()).abs() < 1e-9, "point {i}: {r}");
    }
}
