//! Ctrl constrains tool drags (HM rules, Jason 2026-11-07): the press
//! decides the modifiers for the whole drag (HM-01); a Ctrl haul with Move
//! or Transform locks to one work-plane axis (HM-10/11/12, HM-40); Rotate
//! snaps to Rotation Snap Angle (HM-20/21); Ctrl on a Scale axis handle
//! scales uniformly (HM-30), in empty space one axis (CSC-02); Ctrl drags out a uniform primitive (HM-50);
//! Alt combinations navigate and never reach the tool (HM-08).
use crate::tests::{draw, pointer};
use crate::*;

/// 3×3 quads in z = 0 facing +z; point `r * 4 + c` at (c, r, 0).
fn grid() -> operandi_core::Mesh {
    let mut m = operandi_core::Mesh {
        vertices: (0..16)
            .map(|i| DVec3::new((i % 4) as f64, (i / 4) as f64, 0.))
            .collect(),
        ..Default::default()
    };
    for r in 0..3u32 {
        for c in 0..3u32 {
            let i = r * 4 + c;
            m.faces.push(operandi_core::Face {
                vertices: vec![i, i + 1, i + 5, i + 4],
                uv: None,
                material: "Default".into(),
                smooth: false,
                part: None,
                material_label: None,
            });
        }
    }
    m
}

struct Rig {
    a: Operandi,
    ctx: Context,
    size: Vec2,
    held: Option<Parameters>,
}
impl Rig {
    /// Front view: the work plane follows the view, so it is XY.
    fn new() -> Self {
        let ctx = Context::default();
        theme::install(&ctx);
        let size = vec2(1440., 900.);
        let mut a = Operandi::empty();
        a.run(Command::NewMesh);
        a.editor.scene.active_mut().unwrap().mesh = grid().into();
        a.camera.view = View::Front;
        a.run(Command::Mode(Mode::Polygon));
        a.editor.scene.selection.faces = vec![4].into();
        a.editor.history.undo.clear();
        let mut rig = Self {
            a,
            ctx,
            size,
            held: None,
        };
        rig.frame(vec![]);
        rig
    }
    fn frame(&mut self, events: Vec<Event>) {
        draw(&mut self.a, &self.ctx, self.size, events);
    }
    /// A corner of the viewport, away from the mesh and every handle.
    fn corner(&self) -> Pos2 {
        self.a.viewport_rect.left_top() + vec2(80., 80.)
    }
    fn activate(&mut self, tool: Tool) {
        self.a.activate(tool);
        assert_eq!(
            self.a.editor.session.live.as_ref().map(|l| l.tool),
            Some(tool),
            "{}",
            self.a.status
        );
        self.frame(vec![]);
    }
    /// Press at `from`, move through each offset in turn, release at the
    /// last. `self.held` keeps the tool's values just before the release
    /// (transform tools start each drag fresh, so they reset after it).
    fn drag_path(&mut self, from: Pos2, path: &[Vec2], modifiers: Modifiers) {
        self.frame(vec![Event::PointerMoved(from)]);
        self.frame(vec![pointer(from, true, modifiers)]);
        for &by in path {
            self.frame(vec![Event::PointerMoved(from + by)]);
        }
        self.held = self
            .a
            .editor
            .session
            .live
            .as_ref()
            .map(|l| l.params.clone());
        let end = from + *path.last().unwrap();
        self.frame(vec![pointer(end, false, modifiers)]);
    }
    fn drag(&mut self, from: Pos2, by: Vec2, modifiers: Modifiers) {
        let path: Vec<Vec2> = (1..=4).map(|s| by * (s as f32 / 4.)).collect();
        self.drag_path(from, &path, modifiers);
    }
    fn params(&self) -> Parameters {
        self.a.editor.session.live.as_ref().unwrap().params.clone()
    }
    /// The values the last drag reached before its release.
    fn held(&self) -> Parameters {
        self.held.clone().expect("a drag ran")
    }
    fn handle_tip(&self, id: usize) -> Pos2 {
        self.a
            .handles(self.a.viewport_rect)
            .into_iter()
            .find(|h| h.0 == id)
            .unwrap_or_else(|| panic!("no handle {id}"))
            .2
    }
}

#[test]
fn hm10_ctrl_haul_move_rightward_on_xy_changes_only_x() {
    let mut rig = Rig::new();
    rig.activate(Tool::Move);
    let corner = rig.corner();
    rig.drag(corner, vec2(80., 6.), Modifiers::CTRL);
    let d = rig.held().delta;
    assert!(d.x > 0., "moved right: {d} ({})", rig.a.status);
    assert_eq!((d.y, d.z), (0., 0.), "locked to X: {d}");
}

#[test]
fn hm11_hm12_the_axis_stays_locked_when_the_pointer_turns() {
    let mut rig = Rig::new();
    rig.activate(Tool::Move);
    let corner = rig.corner();
    // Picks Y on the first upward travel, then swings far to the right.
    rig.drag_path(
        corner,
        &[vec2(1., -8.), vec2(40., -12.), vec2(160., -14.)],
        Modifiers::CTRL,
    );
    let d = rig.held().delta;
    assert!(d.y > 0., "moved up: {d}");
    assert_eq!((d.x, d.z), (0., 0.), "still locked to Y: {d}");
}

#[test]
fn hm01_a_plain_drag_after_a_ctrl_drag_is_free() {
    let mut rig = Rig::new();
    rig.activate(Tool::Move);
    let corner = rig.corner();
    rig.drag(corner, vec2(60., 0.), Modifiers::CTRL);
    let locked = rig.held().delta;
    rig.drag(corner, vec2(40., -40.), Modifiers::NONE);
    let d = rig.held().delta;
    assert!(locked.y == 0. && d.x > 0. && d.y > 0., "free again: {d}");
}

#[test]
fn hm20_ctrl_haul_rotate_steps_by_the_snap_angle() {
    let mut rig = Rig::new();
    assert_eq!(rig.a.handle_preferences.rotation_snap, 15., "HM-21 default");
    rig.activate(Tool::Rotate);
    let corner = rig.corner();
    rig.drag(corner, vec2(47., 0.), Modifiers::CTRL);
    let d = rig.held().delta;
    assert!(d.length() > 0., "turned: {d} ({})", rig.a.status);
    for a in d.to_array() {
        assert!((a / 15. - (a / 15.).round()).abs() < 1e-9, "15° steps: {d}");
    }
    // Without Ctrl the same haul isn't snapped.
    let mut rig = Rig::new();
    rig.activate(Tool::Rotate);
    rig.drag(corner, vec2(47., 0.), Modifiers::NONE);
    let free = rig.held().delta;
    assert!(
        free.to_array()
            .iter()
            .any(|a| (a / 15.).fract().abs() > 1e-6)
    );
}

#[test]
fn hm40_transform_ctrl_haul_locks_to_one_axis() {
    let mut rig = Rig::new();
    rig.activate(Tool::Transform);
    let corner = rig.corner();
    rig.drag(corner, vec2(80., 6.), Modifiers::CTRL);
    let d = rig.held().delta;
    assert!(d.x > 0., "{d} ({})", rig.a.status);
    assert_eq!((d.y, d.z), (0., 0.));
}

#[test]
fn hm30_ctrl_on_a_scale_axis_handle_scales_all_three_equally() {
    let mut rig = Rig::new();
    rig.activate(Tool::Scale);
    let tip = rig.handle_tip(0);
    rig.drag(tip, vec2(50., 0.), Modifiers::CTRL);
    let d = rig.held().delta;
    assert!(d.x > 1., "grew: {d} ({})", rig.a.status);
    assert!(
        (d.x - d.y).abs() < 1e-12 && (d.x - d.z).abs() < 1e-12,
        "{d}"
    );
    // A plain axis drag still scales just that axis.
    let mut rig = Rig::new();
    rig.activate(Tool::Scale);
    let tip = rig.handle_tip(0);
    rig.drag(tip, vec2(50., 0.), Modifiers::NONE);
    let d = rig.held().delta;
    assert!(d.x > 1. && d.y == 1. && d.z == 1., "{d}");
}

#[test]
fn hm40_transform_scale_handle_follows_hm30() {
    let mut rig = Rig::new();
    rig.activate(Tool::Transform);
    // Transform's scale family is handles 6..8.
    let tip = rig.handle_tip(6);
    rig.drag(tip, vec2(50., 0.), Modifiers::CTRL);
    let s = rig.held().scale_delta;
    assert!(s.x > 1., "{s} ({})", rig.a.status);
    assert!(
        (s.x - s.y).abs() < 1e-12 && (s.x - s.z).abs() < 1e-12,
        "{s}"
    );
}

#[test]
fn hm50_ctrl_drag_out_cube_is_equal_sided() {
    let mut rig = Rig::new();
    rig.activate(Tool::Box);
    let corner = rig.corner();
    rig.drag(corner, vec2(90., -30.), Modifiers::CTRL);
    let s = rig.held().size;
    assert!(s.x > 0., "{s} ({})", rig.a.status);
    assert!(
        (s.x - s.y).abs() < 1e-12 && (s.x - s.z).abs() < 1e-12,
        "{s}"
    );
}

#[test]
fn hm08_alt_combinations_navigate_and_never_edit() {
    for modifiers in [
        Modifiers::ALT,
        Modifiers::ALT | Modifiers::SHIFT,
        Modifiers::ALT | Modifiers::CTRL,
    ] {
        let mut rig = Rig::new();
        rig.activate(Tool::Move);
        let base = rig.params();
        let scene = rig.a.editor.scene.clone();
        let corner = rig.corner();
        rig.drag(corner, vec2(60., -40.), modifiers);
        assert_eq!(rig.params(), base, "{modifiers:?}");
        assert_eq!(rig.a.editor.scene, scene, "{modifiers:?}");
        assert!(rig.a.editor.history.undo.is_empty(), "{modifiers:?}");
    }
}

/// Scale's values after an empty-space drag through `path`.
fn scale_haul(rig: &mut Rig, path: &[Vec2], modifiers: Modifiers) -> DVec3 {
    rig.activate(Tool::Scale);
    let corner = rig.corner();
    rig.drag_path(corner, path, modifiers);
    rig.held().delta
}

fn assert_scaled(got: DVec3, want: [f64; 3], what: &str) {
    assert!(
        got.abs_diff_eq(DVec3::from_array(want), 1e-6),
        "{what}: {got} vs {want:?}"
    );
}

/// The measured view set-ups: which axis sideways and up/down drive.
#[test]
fn csc01_csc03_a_plain_scale_haul_scales_each_direction_on_its_own() {
    for (by, want) in [
        (vec2(100., 0.), [1.32, 1., 1.]),
        (vec2(-100., 0.), [0.68, 1., 1.]),
        (vec2(0., -100.), [1., 1.32, 1.]),
        (vec2(0., 100.), [1., 0.68, 1.]),
        (vec2(60., -40.), [1.192, 1.128, 1.]),
    ] {
        let got = scale_haul(&mut Rig::new(), &[by], Modifiers::NONE);
        assert_scaled(got, want, &format!("Front, {by:?}"));
    }
    let mut rig = Rig::new();
    rig.a.camera.view = View::Top;
    let got = scale_haul(&mut rig, &[vec2(60., -40.)], Modifiers::NONE);
    assert_scaled(got, [1.192, 1., 1.128], "Top");
}

#[test]
fn csc02_a_ctrl_scale_haul_scales_one_axis() {
    for (by, want) in [
        (vec2(60., -40.), [1.192, 1., 1.]),
        (vec2(40., -60.), [1., 1.192, 1.]),
        (vec2(-100., 0.), [0.68, 1., 1.]),
        // CSC-04: an exact diagonal takes the up/down axis.
        (vec2(50., -50.), [1., 1.16, 1.]),
    ] {
        let got = scale_haul(&mut Rig::new(), &[by], Modifiers::CTRL);
        assert_scaled(got, want, &format!("Front, {by:?}"));
    }
    let mut rig = Rig::new();
    rig.a.camera.view = View::Top;
    let got = scale_haul(&mut rig, &[vec2(10., -100.)], Modifiers::CTRL);
    assert_scaled(got, [1., 1., 1.32], "Top");
}

#[test]
fn csc04_two_pixels_pick_the_scale_axis_and_it_stays() {
    let path = [vec2(2., 0.), vec2(2., -50.), vec2(2., -100.)];
    let got = scale_haul(&mut Rig::new(), &path, Modifiers::CTRL);
    assert_scaled(got, [1.0064, 1., 1.], "right, then up");
    let path = [vec2(0., -2.), vec2(50., -2.), vec2(100., -2.)];
    let got = scale_haul(&mut Rig::new(), &path, Modifiers::CTRL);
    assert_scaled(got, [1., 1.0064, 1.], "up, then right");
    // The next press picks again.
    let mut rig = Rig::new();
    scale_haul(&mut rig, &[vec2(100., 0.)], Modifiers::CTRL);
    // Away from the first press, where the centre handle now is.
    let corner = rig.corner() + vec2(0., 200.);
    rig.drag_path(corner, &[vec2(0., -100.)], Modifiers::CTRL);
    assert_scaled(rig.held().delta, [1., 1.32, 1.], "a new press");
}

/// CSC-10: under Local a polygon turned 30 degrees scales along its own
/// side with a sideways drag and across it with an upward one.
#[test]
fn csc10_a_ctrl_scale_haul_follows_a_turned_polygon_under_local() {
    let turn = glam::DQuat::from_rotation_z(30_f64.to_radians());
    for (by, scaled) in [(vec2(100., 0.), [1.32, 1.]), (vec2(0., -100.), [1., 1.32])] {
        let mut rig = Rig::new();
        let mut mesh = grid();
        for v in &mut mesh.vertices {
            // Twice as long as high: Local's X runs along the long side.
            *v = turn * (*v * DVec3::new(2., 1., 1.));
        }
        rig.a.editor.scene.active_mut().unwrap().mesh = mesh.into();
        rig.a.editor.action_context = operandi_core::ActionContext::LOCAL;
        rig.frame(vec![]);
        scale_haul(&mut rig, &[by], Modifiers::CTRL);
        // Polygon 4 is 2 x 1 with its sides along the turned axes.
        let v = rig.points();
        let (side, up) = (v[6] - v[5], v[9] - v[5]);
        let along = turn * DVec3::X * 2. * scaled[0];
        let across = turn * DVec3::Y * scaled[1];
        assert!(side.abs_diff_eq(along, 1e-6), "{by:?}: {side} vs {along}");
        assert!(up.abs_diff_eq(across, 1e-6), "{by:?}: {up} vs {across}");
    }
}

/// CSC-12: with Selection, an item turned 30 degrees scales along its own
/// axes.
#[test]
fn csc12_a_ctrl_scale_haul_uses_the_items_own_axes() {
    for (by, want) in [
        (vec2(100., 0.), [1.32, 1., 1.]),
        (vec2(0., -100.), [1., 1.32, 1.]),
    ] {
        let mut rig = Rig::new();
        let id = rig.a.editor.scene.active().unwrap().id;
        rig.a.run(Command::Mode(Mode::Item));
        rig.a.run(Command::SelectItem(Some(id)));
        let item = rig.a.editor.scene.active_mut().unwrap();
        item.transform.rotation.z = 30_f64.to_radians();
        rig.a.editor.action_context = operandi_core::ActionContext {
            center: operandi_core::CenterMode::Selection,
            axis: operandi_core::AxisOrientation::Selection,
        };
        rig.frame(vec![]);
        let got = scale_haul(&mut rig, &[by], Modifiers::CTRL);
        assert_scaled(got, want, &format!("turned item, {by:?}"));
        let item = rig.a.editor.scene.active().unwrap();
        assert_scaled(item.transform.scale, want, "the item's own scale");
    }
}

/// CSC-21: the centre handle still scales all three, with Ctrl too.
#[test]
fn csc21_the_scale_centre_handle_stays_uniform() {
    for modifiers in [Modifiers::NONE, Modifiers::CTRL] {
        let mut rig = Rig::new();
        rig.activate(Tool::Scale);
        let centre = rig.handle_tip(crate::viewport::SCALE_UNIFORM_HANDLE);
        rig.drag(centre, vec2(100., 0.), modifiers);
        assert_scaled(rig.held().delta, [1.32; 3], &format!("{modifiers:?}"));
    }
}

/// CSD-02: Ctrl+Shift drags a copy by the plain drag's amounts, not
/// Ctrl's one axis.
#[test]
fn ctrl_shift_scale_haul_is_not_locked_to_one_axis() {
    let got = scale_haul(
        &mut Rig::new(),
        &[vec2(60., -40.)],
        Modifiers::CTRL | Modifiers::SHIFT,
    );
    assert_scaled(got, [1.192, 1.128, 1.], "the copy");
}

#[test]
fn a_ctrl_scale_haul_undoes_in_one_step() {
    let mut rig = Rig::new();
    let before = rig.points();
    scale_haul(&mut rig, &[vec2(100., 0.)], Modifiers::CTRL);
    assert!(!same_points(&rig.points(), &before, 1e-9));
    rig.a.run(Command::Undo);
    assert!(same_points(&rig.points(), &before, 1e-9));
}

/// `draw` with modifier keys held in the frame's input (as when Ctrl goes
/// down partway through a drag).
fn frame_with(rig: &mut Rig, events: Vec<Event>, modifiers: Modifiers) {
    let mut raw = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, rig.size)),
        events,
        modifiers,
        focused: true,
        ..Default::default()
    };
    raw.viewports
        .entry(ViewportId::ROOT)
        .or_default()
        .native_pixels_per_point = Some(1.);
    let a = &mut rig.a;
    a.hold_bound_tab(&rig.ctx, &mut raw);
    let _ = rig.ctx.run(raw, |ctx| {
        a.begin_input(ctx);
        a.compose(ctx);
        a.keyboard(ctx);
    });
}

#[test]
fn hm12a_ctrl_pressed_mid_drag_does_nothing() {
    let mut rig = Rig::new();
    rig.activate(Tool::Move);
    let corner = rig.corner();
    rig.frame(vec![Event::PointerMoved(corner)]);
    rig.frame(vec![pointer(corner, true, Modifiers::NONE)]);
    for step in 1..=4 {
        let at = corner + vec2(15., -15.) * step as f32;
        frame_with(&mut rig, vec![Event::PointerMoved(at)], Modifiers::CTRL);
    }
    let d = rig.params().delta;
    assert!(d.x > 0. && d.y > 0., "still a free drag: {d}");
    let end = corner + vec2(60., -60.);
    frame_with(
        &mut rig,
        vec![pointer(end, false, Modifiers::CTRL)],
        Modifiers::CTRL,
    );
}

#[test]
fn hm21_rotate_steps_follow_the_preference_live() {
    let mut rig = Rig::new();
    rig.a.handle_preferences.rotation_snap = 30.;
    rig.activate(Tool::Rotate);
    let corner = rig.corner();
    rig.drag(corner, vec2(50., 0.), Modifiers::CTRL);
    let d = rig.held().delta;
    assert!(d.length() > 0., "{d}");
    for a in d.to_array() {
        assert!((a / 30. - (a / 30.).round()).abs() < 1e-9, "30° steps: {d}");
    }
}

#[test]
fn hm71_ctrl_tweak_keeps_to_the_first_axis() {
    let mut rig = Rig::new();
    rig.activate(Tool::Tweak);
    let r = rig.a.viewport_rect;
    let item = rig.a.editor.scene.active().unwrap().id;
    let center = rig
        .a
        .editor
        .scene
        .world_point(item, DVec3::new(1.5, 1.5, 0.));
    let press = rig.a.camera.project(center, r).unwrap().0;
    // Heads right first, then goes diagonal.
    rig.drag_path(
        press,
        &[vec2(8., -1.), vec2(30., -25.), vec2(50., -45.)],
        Modifiers::CTRL,
    );
    let d = rig.held().delta;
    assert!(d.x > 0., "{d} ({})", rig.a.status);
    assert_eq!((d.y, d.z), (0., 0.), "not diagonal: {d}");
}

#[test]
fn ctrl_drag_away_from_a_drawn_cube_makes_all_sides_equal() {
    // #1451, measured on the handles; away from them the nearest side is
    // the one dragged (BOX-Q02). Replaces HM-52, which had it move.
    let mut rig = Rig::new();
    rig.activate(Tool::Box);
    let corner = rig.corner();
    rig.drag(corner, vec2(90., -60.), Modifiers::NONE);
    let drawn = rig.params();
    rig.drag(corner + vec2(300., 200.), vec2(40., 0.), Modifiers::CTRL);
    let grown = rig.params();
    let (size, status) = (grown.size, &rig.a.status);
    let by = drawn.size - size.x;
    // The dragged side only moved a little: no jump to the pointer.
    assert!(
        by.abs().min_element() < 2. && size.x > 1e-3,
        "{by} ({status})"
    );
    assert!(
        size.abs_diff_eq(DVec3::splat(size.x), 1e-9),
        "{size} ({status})"
    );
    assert!(grown.position.abs_diff_eq(drawn.position, 1e-9), "{status}");
}

// ---- ctrl-extras: Shift continues (HM-02), middle repeats (HM-04),
// ---- Ctrl+Shift copies selected polygons (HM-06).

fn middle(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        pressed,
        modifiers: Modifiers::NONE,
        button: PointerButton::Middle,
    }
}

/// Point 5 is a corner of the selected polygon 4.
fn point5(rig: &Rig) -> DVec3 {
    rig.a.editor.scene.active().unwrap().mesh.vertices[5]
}

#[test]
fn hm02_shift_haul_continues_the_last_drag_and_plain_starts_fresh() {
    let mut rig = Rig::new();
    rig.activate(Tool::Move);
    let corner = rig.corner();
    rig.drag(corner, vec2(60., 0.), Modifiers::NONE);
    let first = rig.held().delta.x;
    assert!(first > 0.);
    rig.drag(corner, vec2(60., 0.), Modifiers::SHIFT);
    let continued = rig.held().delta.x;
    assert!(
        (continued - 2. * first).abs() < 1e-9,
        "values keep growing: {continued} vs {first} ({})",
        rig.a.status
    );
    assert!((point5(&rig).x - (1. + 2. * first)).abs() < 1e-9);
    rig.drag(corner, vec2(60., 0.), Modifiers::NONE);
    assert!((rig.held().delta.x - first).abs() < 1e-9, "fresh again");
    assert!((point5(&rig).x - (1. + 3. * first)).abs() < 1e-9);
}

#[test]
fn hm02_shift_on_a_handle_continues_too() {
    let mut rig = Rig::new();
    rig.activate(Tool::Move);
    let tip = rig.handle_tip(0);
    rig.drag(tip, vec2(50., 0.), Modifiers::NONE);
    let first = rig.held().delta.x;
    let tip = rig.handle_tip(0);
    rig.drag(tip, vec2(50., 0.), Modifiers::SHIFT);
    assert!(
        (rig.held().delta.x - 2. * first).abs() < 1e-9,
        "{}",
        rig.a.status
    );
}

#[test]
fn hm02_shift_with_nothing_to_continue_starts_fresh() {
    let mut rig = Rig::new();
    rig.activate(Tool::Rotate);
    let corner = rig.corner();
    rig.drag(corner, vec2(40., 0.), Modifiers::SHIFT);
    assert!(rig.held().delta.length() > 0., "{}", rig.a.status);
}

#[test]
fn hm04_middle_click_repeats_the_previous_drag_once() {
    let mut rig = Rig::new();
    rig.activate(Tool::Move);
    let corner = rig.corner();
    rig.drag(corner, vec2(60., 0.), Modifiers::NONE);
    let step = point5(&rig).x - 1.;
    assert!(step > 0.);
    rig.frame(vec![Event::PointerMoved(corner)]);
    rig.frame(vec![middle(corner, true)]);
    rig.frame(vec![middle(corner, false)]);
    assert!(
        (point5(&rig).x - (1. + 2. * step)).abs() < 1e-9,
        "{} ({})",
        point5(&rig),
        rig.a.status
    );
    // The repeat is its own step: one Undo takes back just it.
    rig.a.run(Command::Undo);
    assert!(
        (point5(&rig).x - (1. + step)).abs() < 1e-9,
        "{} step {step} ({}) tweaks {}",
        point5(&rig),
        rig.a.status,
        rig.a.editor.session.tweaks.undo_steps()
    );
}

#[test]
fn hm04_middle_drag_starts_from_the_previous_values() {
    let mut rig = Rig::new();
    rig.activate(Tool::Move);
    let corner = rig.corner();
    rig.drag(corner, vec2(60., 0.), Modifiers::NONE);
    let first = rig.held().delta.x;
    rig.frame(vec![Event::PointerMoved(corner)]);
    rig.frame(vec![middle(corner, true)]);
    rig.frame(vec![Event::PointerMoved(corner + vec2(30., 0.))]);
    let d = rig.params().delta;
    assert!(d.x > first * 1.4, "repeat plus the drag: {d} vs {first}");
    rig.frame(vec![middle(corner + vec2(30., 0.), false)]);
}

#[test]
fn hm04_middle_with_nothing_to_repeat_changes_nothing() {
    let mut rig = Rig::new();
    rig.activate(Tool::Scale);
    let scene = rig.a.editor.scene.clone();
    let corner = rig.corner();
    rig.frame(vec![middle(corner, true)]);
    rig.frame(vec![middle(corner, false)]);
    assert_eq!(rig.a.editor.scene, scene);
    assert!(
        rig.a.status.contains("Nothing to repeat"),
        "{}",
        rig.a.status
    );
}

// ---- SPEC-REPEAT-TRANSFORM: middle-click re-applies the last amount.

impl Rig {
    fn middle_click(&mut self) {
        let corner = self.corner();
        self.frame(vec![Event::PointerMoved(corner)]);
        self.frame(vec![middle(corner, true)]);
        self.frame(vec![middle(corner, false)]);
    }
    /// A typed tool value: the live tool previews it, nothing recorded yet.
    fn type_amount(&mut self, delta: DVec3) {
        let mut p = self.params();
        p.delta = delta;
        assert!(self.a.run_ok(Command::Preview(p)), "{}", self.a.status);
        self.frame(vec![]);
    }
    fn points(&self) -> Vec<DVec3> {
        self.a.editor.scene.active().unwrap().mesh.vertices.clone()
    }
    /// Centre of the selected polygon 4 (points 5, 6, 9, 10).
    fn face4_centre(&self) -> DVec3 {
        let v = self.points();
        (v[5] + v[6] + v[9] + v[10]) / 4.
    }
}

fn same_points(a: &[DVec3], b: &[DVec3], eps: f64) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(p, q)| p.abs_diff_eq(*q, eps))
}

#[test]
fn rpt_t01_typed_angle_then_middle_click_doubles_it_in_two_steps() {
    let mut rig = Rig::new();
    let start = rig.points();
    rig.activate(Tool::Rotate);
    rig.type_amount(DVec3::new(0., 0., 15.));
    let once = rig.points();
    assert!(!same_points(&once, &start, 1e-9), "typed 15° turned it");
    rig.middle_click();
    let twice = rig.points();
    // Compare with a single typed 30° turn from the start.
    let mut reference = Rig::new();
    reference.activate(Tool::Rotate);
    reference.type_amount(DVec3::new(0., 0., 30.));
    assert!(
        same_points(&twice, &reference.points(), 1e-9),
        "15° + repeat = 30° ({})",
        rig.a.status
    );
    // Two undo steps: the repeat, then the typed apply.
    rig.a.run(Command::Undo);
    assert!(same_points(&rig.points(), &once, 1e-9), "{}", rig.a.status);
    rig.a.run(Command::Undo);
    assert!(same_points(&rig.points(), &start, 1e-9), "{}", rig.a.status);
    assert!(rig.a.editor.session.live.is_some(), "the tool stays on");
}

#[test]
fn rpt_t02_twenty_four_repeats_of_15_degrees_come_full_circle() {
    let mut rig = Rig::new();
    // The whole grid turns, so no neighbouring polygon folds over.
    rig.a.editor.scene.selection.faces = (0..9).collect();
    rig.frame(vec![]);
    let start = rig.points();
    rig.activate(Tool::Rotate);
    rig.type_amount(DVec3::new(0., 0., 15.));
    for _ in 0..23 {
        rig.middle_click();
    }
    assert!(
        same_points(&rig.points(), &start, 1e-5),
        "360° in all ({})",
        rig.a.status
    );
}

#[test]
fn rpt_t04_dropping_the_tool_forgets_the_amount() {
    let mut rig = Rig::new();
    rig.activate(Tool::Rotate);
    rig.type_amount(DVec3::new(0., 0., 15.));
    rig.a.run(Command::Drop);
    rig.frame(vec![]);
    rig.activate(Tool::Rotate);
    let scene = rig.a.editor.scene.clone();
    let steps = rig.a.editor.history.undo.len();
    rig.middle_click();
    assert_eq!(rig.a.editor.scene, scene, "{}", rig.a.status);
    assert_eq!(rig.a.editor.history.undo.len(), steps, "no undo step");
}

#[test]
fn rpt_t05_move_repeats_add_up() {
    let mut rig = Rig::new();
    let start = rig.points();
    rig.activate(Tool::Move);
    rig.type_amount(DVec3::new(0.1, 0., 0.));
    for _ in 0..3 {
        rig.middle_click();
    }
    assert!(
        (rig.points()[5].x - (start[5].x + 0.4)).abs() < 1e-9,
        "{} ({})",
        rig.points()[5],
        rig.a.status
    );
}

#[test]
fn rpt_t06_scale_200_percent_repeated_is_400() {
    let mut rig = Rig::new();
    let start = rig.points();
    rig.activate(Tool::Scale);
    rig.type_amount(DVec3::splat(2.));
    rig.middle_click();
    let v = rig.points();
    let was = start[6].x - start[5].x;
    assert!(
        ((v[6].x - v[5].x) - 4. * was).abs() < 1e-9,
        "{} ({})",
        v[6].x - v[5].x,
        rig.a.status
    );
}

#[test]
fn rpt_t07_selection_centre_stays_put_while_spinning() {
    let mut rig = Rig::new();
    let centre = rig.face4_centre();
    rig.activate(Tool::Rotate);
    rig.type_amount(DVec3::new(0., 0., 15.));
    rig.middle_click();
    rig.middle_click();
    assert!(
        rig.face4_centre().abs_diff_eq(centre, 1e-9),
        "{} vs {centre}",
        rig.face4_centre()
    );
}

#[test]
fn hm06_ctrl_shift_in_polygon_mode_drags_a_copy() {
    let mut rig = Rig::new();
    rig.activate(Tool::Move);
    let before = rig.a.editor.scene.active().unwrap().mesh.clone();
    let tip = rig.handle_tip(0);
    rig.drag(tip, vec2(50., 0.), Modifiers::CTRL | Modifiers::SHIFT);
    let mesh = rig.a.editor.scene.active().unwrap().mesh.clone();
    assert_eq!(mesh.faces.len(), before.faces.len() + 1, "{}", rig.a.status);
    assert_eq!(mesh.vertices[..16], before.vertices[..16], "original stays");
    let copy = &mesh.faces[9].vertices;
    let moved = mesh.vertices[copy[0] as usize];
    assert!(moved.x > 1., "the copy moved: {moved}");
    assert_eq!(rig.a.editor.scene.selection.faces, vec![9]);
}

/// DT-08 (measured): Ctrl+Shift drag in empty space, off every handle,
/// copies the face and moves the copy 1:1 with the pointer, as on a
/// handle; the original stays.
#[test]
fn dt08_ctrl_shift_drag_off_the_handles_copies() {
    let mut rig = Rig::new();
    rig.activate(Tool::Move);
    let before = rig.a.editor.scene.active().unwrap().mesh.clone();
    let corner = rig.corner();
    assert_eq!(rig.a.handle_hit(corner, rig.a.viewport_rect), None);
    rig.drag(corner, vec2(0., -100.), Modifiers::CTRL | Modifiers::SHIFT);
    let mesh = rig.a.editor.scene.active().unwrap().mesh.clone();
    assert_eq!(mesh.faces.len(), before.faces.len() + 1, "{}", rig.a.status);
    assert_eq!(mesh.vertices[..16], before.vertices[..16], "original stays");
    let copy = &mesh.faces[9].vertices;
    let moved = mesh.vertices[copy[0] as usize];
    let was = before.vertices[before.faces[4].vertices[0] as usize];
    assert!(moved.y > was.y, "the copy moved up: {moved} from {was}");
    assert_eq!(rig.a.editor.scene.selection.faces, vec![9]);
}

#[test]
fn hm06_ctrl_shift_with_no_whole_polygon_is_refused() {
    let mut rig = Rig::new();
    rig.a.run(Command::Mode(Mode::Vertex));
    rig.a.editor.scene.selection.vertices = vec![5].into();
    rig.a.editor.history.undo.clear();
    rig.frame(vec![]);
    // DT-23: Move's Ctrl+Shift in Vertex mode slides the points
    // instead; Scale (and Rotate) still copy whole polygons.
    rig.activate(Tool::Scale);
    let faces = rig.a.editor.scene.active().unwrap().mesh.faces.len();
    let tip = rig.handle_tip(0);
    rig.drag(tip, vec2(50., 0.), Modifiers::CTRL | Modifiers::SHIFT);
    assert_eq!(rig.a.editor.scene.active().unwrap().mesh.faces.len(), faces);
    assert!(rig.a.status.contains("Nothing whole"), "{}", rig.a.status);
    assert_eq!(point5(&rig), DVec3::new(1., 1., 0.), "nothing moved");
}

#[test]
fn hm06_ctrl_shift_in_vertex_mode_copies_fully_selected_polygons() {
    let mut rig = Rig::new();
    rig.a.run(Command::Mode(Mode::Vertex));
    // Points of polygon 4 (5, 6, 10, 9) and one stray point.
    rig.a.editor.scene.selection.vertices = vec![0, 5, 6, 9, 10].into();
    rig.frame(vec![]);
    // DT-23: Move's Ctrl+Shift in Vertex mode slides the points
    // instead; Scale (and Rotate) still copy whole polygons.
    rig.activate(Tool::Scale);
    let tip = rig.handle_tip(0);
    rig.drag(tip, vec2(50., 0.), Modifiers::CTRL | Modifiers::SHIFT);
    let mesh = &rig.a.editor.scene.active().unwrap().mesh;
    assert_eq!(mesh.faces.len(), 10, "{}", rig.a.status);
    assert_eq!(mesh.vertices.len(), 20);
    assert_eq!(rig.a.editor.scene.selection.vertices, vec![16, 17, 18, 19]);
}

/// #799: a points-only mesh (an Instancer's point cloud) with points 0
/// and 1 selected in Vertex mode.
fn cloud_rig() -> Rig {
    let mut rig = Rig::new();
    rig.a.editor.scene.selection.faces.clear();
    rig.a.editor.scene.active_mut().unwrap().mesh = operandi_core::Mesh {
        vertices: vec![DVec3::new(1., 1., 0.), DVec3::new(2., 2., 0.)],
        ..Default::default()
    }
    .into();
    rig.a.run(Command::Mode(Mode::Vertex));
    rig.a.editor.scene.selection.vertices = vec![0, 1].into();
    rig.a.editor.history.undo.clear();
    rig.frame(vec![]);
    rig
}

/// #799: Ctrl+Shift Move on loose points copies them and drags the copies
/// (no edge slide, DT-23: they have no edges); one undo takes it back.
#[test]
fn ctrl_shift_move_copies_point_cloud_points() {
    let mut rig = cloud_rig();
    rig.activate(Tool::Move);
    let tip = rig.handle_tip(0);
    rig.drag(tip, vec2(50., 0.), Modifiers::CTRL | Modifiers::SHIFT);
    let before_undo = rig.a.editor.scene.clone();
    let mesh = rig.a.editor.scene.active().unwrap().mesh.clone();
    assert_eq!(mesh.vertices.len(), 4, "{}", rig.a.status);
    assert_eq!(mesh.vertices[0], DVec3::new(1., 1., 0.), "original stays");
    assert_eq!(mesh.vertices[1], DVec3::new(2., 2., 0.), "original stays");
    assert!(
        mesh.vertices[2].x > 1.1,
        "the copy moved: {}",
        mesh.vertices[2]
    );
    assert!(
        (mesh.vertices[3] - mesh.vertices[2]).abs_diff_eq(DVec3::new(1., 1., 0.), 1e-9),
        "the copies moved together"
    );
    assert_eq!(rig.a.editor.scene.selection.vertices, vec![2, 3]);
    rig.a.run(Command::Undo);
    assert_eq!(rig.a.editor.scene.active().unwrap().mesh.vertices.len(), 2);
    assert_eq!(rig.a.editor.scene.selection.vertices, vec![0, 1]);
    let has_copy_record = |records: &operandi_core::StepRecords| {
        records.0.iter().any(|record| {
            record
                .line
                .to_ascii_lowercase()
                .contains("duplicateselection")
        })
    };
    assert!(!has_copy_record(&rig.a.editor.history.pending_records));

    rig.a.run(Command::Redo);
    assert_eq!(rig.a.editor.scene, before_undo);
    rig.a.run(Command::Drop);
    assert_eq!(rig.a.editor.history.undo.len(), 1);
    assert!(has_copy_record(
        &rig.a.editor.history.undo.last().unwrap().records
    ));
    rig.a.run(Command::Undo);
    assert_eq!(rig.a.editor.scene.active().unwrap().mesh.vertices.len(), 2);
    rig.a.run(Command::Redo);
    assert_eq!(rig.a.editor.scene, before_undo);
    let reopened = operandi_core::persistence::decode(
        &operandi_core::persistence::encode(&rig.a.editor.scene).unwrap(),
    )
    .unwrap();
    assert_eq!(reopened.active().unwrap().mesh.vertices, mesh.vertices);
}

/// #799: Scale (and Rotate, Transform) copy loose points too, where they
/// used to refuse with "Nothing whole to copy".
#[test]
fn ctrl_shift_scale_copies_point_cloud_points() {
    let mut rig = cloud_rig();
    rig.activate(Tool::Scale);
    let tip = rig.handle_tip(0);
    rig.drag(tip, vec2(50., 0.), Modifiers::CTRL | Modifiers::SHIFT);
    let mesh = rig.a.editor.scene.active().unwrap().mesh.clone();
    assert_eq!(mesh.vertices.len(), 4, "{}", rig.a.status);
    assert_eq!(mesh.vertices[0], DVec3::new(1., 1., 0.), "original stays");
    assert_ne!(mesh.vertices[2].x, mesh.vertices[0].x);
    assert_eq!(mesh.vertices[2].y, mesh.vertices[0].y);
    assert_eq!(mesh.vertices[3].y, mesh.vertices[1].y);
    assert_eq!(rig.a.editor.scene.selection.vertices, vec![2, 3]);
}

#[test]
fn ctrl_shift_vertex_move_slides_when_the_last_selected_point_is_loose() {
    let mut rig = Rig::new();
    rig.a.run(Command::Mode(Mode::Vertex));
    let mesh = &mut rig.a.editor.scene.active_mut().unwrap().mesh;
    mesh.vertices.push(DVec3::new(8., 4., 0.));
    let before = mesh.vertices.clone();
    rig.a.editor.scene.selection.vertices = vec![0, 16].into();
    rig.activate(Tool::Move);
    rig.drag(
        rig.corner(),
        vec2(50., 0.),
        Modifiers::CTRL | Modifiers::SHIFT,
    );
    let after = &rig.a.editor.scene.active().unwrap().mesh.vertices;
    assert_eq!(after.len(), before.len());
    assert!(after[0].x > before[0].x, "{}", rig.a.status);
    assert_eq!(after[0].y, before[0].y);
}

#[test]
fn ctrl_shift_point_cloud_cancel_discards_the_copy_and_move() {
    let mut rig = cloud_rig();
    rig.activate(Tool::Move);
    let before = rig.a.editor.scene.clone();
    let tip = rig.handle_tip(0);
    let chord = Modifiers::CTRL | Modifiers::SHIFT;
    rig.frame(vec![Event::PointerMoved(tip)]);
    rig.frame(vec![pointer(tip, true, chord)]);
    rig.frame(vec![Event::PointerMoved(tip + vec2(50., 0.))]);
    assert_eq!(rig.a.editor.scene.active().unwrap().mesh.vertices.len(), 4);
    rig.a.run(Command::Cancel);
    rig.frame(vec![pointer(tip + vec2(50., 0.), false, chord)]);
    assert_eq!(rig.a.editor.scene, before);
    assert!(rig.a.editor.history.undo.is_empty());
}

#[test]
fn ctrl_shift_point_cloud_free_move_and_history_replay_agree() {
    let mut rig = cloud_rig();
    rig.activate(Tool::Move);
    let from = rig.corner();
    let chord = Modifiers::CTRL | Modifiers::SHIFT;
    rig.frame(vec![Event::PointerMoved(from)]);
    rig.frame(vec![pointer(from, true, chord)]);
    rig.frame(vec![Event::PointerMoved(from + vec2(50., -20.))]);
    rig.frame(vec![pointer(from + vec2(70., -30.), false, chord)]);
    let mesh = &rig.a.editor.scene.active().unwrap().mesh;
    let delta = mesh.vertices[2] - mesh.vertices[0];
    assert!(delta.x > 0. && delta.y > 0., "{delta}");
    let lines: Vec<_> = rig.a.history.log.records.iter().map(|r| &r.line).collect();
    assert!(
        lines
            .iter()
            .any(|line| line.to_ascii_lowercase().contains("duplicateselection")),
        "{lines:?}"
    );
    let mut replay = cloud_rig();
    replay.activate(Tool::Move);
    for line in lines
        .into_iter()
        .filter(|line| line.starts_with("tool.attr "))
    {
        replay
            .a
            .execute_reporting(operandi_core::Source::Script, line)
            .unwrap();
    }
    replay.a.run(Command::Drop);
    assert_eq!(
        replay.a.editor.scene.selection,
        rig.a.editor.scene.selection
    );
    let actual = &replay.a.editor.scene.active().unwrap().mesh.vertices;
    assert_eq!(actual.len(), mesh.vertices.len());
    for (actual, expected) in actual.iter().zip(&mesh.vertices) {
        assert!(
            actual.abs_diff_eq(*expected, 1e-6),
            "{actual} vs {expected}"
        );
    }
    assert_eq!(replay.a.editor.history.undo.len(), 1);
}

#[test]
fn hm02_one_undo_takes_back_the_shift_drag() {
    let mut rig = Rig::new();
    rig.activate(Tool::Move);
    let corner = rig.corner();
    rig.drag(corner, vec2(60., 0.), Modifiers::NONE);
    let after_first = point5(&rig);
    rig.drag(corner, vec2(60., 0.), Modifiers::SHIFT);
    rig.a.run(Command::Undo);
    assert!(
        point5(&rig).abs_diff_eq(after_first, 1e-9),
        "{}",
        point5(&rig)
    );
    rig.a.run(Command::Undo);
    assert_eq!(point5(&rig), DVec3::new(1., 1., 0.));
}

#[test]
fn hm04_a_preset_that_orbits_with_middle_wins() {
    let mut rig = Rig::new();
    rig.a.input_preferences.navigation = crate::preferences::NavigationPreset::Blender;
    rig.activate(Tool::Move);
    let corner = rig.corner();
    rig.drag(corner, vec2(60., 0.), Modifiers::NONE);
    let moved = point5(&rig);
    rig.frame(vec![middle(corner, true)]);
    rig.frame(vec![Event::PointerMoved(corner + vec2(30., 10.))]);
    rig.frame(vec![middle(corner + vec2(30., 10.), false)]);
    assert_eq!(point5(&rig), moved, "orbit, no repeat");
}

// ---- FSD (Jason and Greg, 2026-12-29): with a falloff on, the drags of one
// ---- tool session add up to one total, worked out from the original points.

/// Move's Y arrow.
const UP_HANDLE: usize = 1;
/// Half the way back down the first drag.
const HALF_BACK: Vec2 = vec2(0., 30.);
const UP: Vec2 = vec2(0., -60.);
/// Pointer positions are single precision.
const CLOSE: f64 = 1e-5;

/// Full weight along the bottom of the grid, none along its top.
fn ramp() -> operandi_core::Falloff {
    const TOP: DVec3 = DVec3::new(0., 3., 0.);
    operandi_core::LinearFalloff {
        start: DVec3::ZERO,
        end: TOP,
        ..Default::default()
    }
    .into()
}

/// Jason's pictures: a radial falloff in the middle of a flat grid.
fn dome() -> operandi_core::Falloff {
    const MIDDLE: DVec3 = DVec3::new(1.5, 1.5, 0.);
    const REACH: DVec3 = DVec3::splat(2.);
    operandi_core::RadialFalloff {
        center: MIDDLE,
        size: REACH,
        ..Default::default()
    }
    .into()
}

impl Rig {
    fn with_linear_falloff() -> Self {
        Self::with_falloff(Tool::Move, ramp())
    }
    fn with_falloff(tool: Tool, falloff: operandi_core::Falloff) -> Self {
        let mut rig = Self::new();
        rig.a.run(Command::Selection(SelectionOperation::All));
        rig.a.run(Command::SpatialFalloff(Some(falloff)));
        rig.activate(tool);
        rig
    }
    fn drag_handle(&mut self, id: usize, by: Vec2) {
        let tip = self.handle_tip(id);
        self.drag(tip, by, Modifiers::NONE);
    }
    /// The mesh is what one application of `total` to the untouched grid
    /// gives (FSD-02).
    fn assert_one_total(&self, tool: Tool, total: &Parameters, what: &str) {
        let falloff = self.a.editor.spatial_falloff.expect("a falloff is on");
        let mut once = Self::with_falloff(tool, falloff);
        assert!(once.a.run_ok(Command::Preview(total.clone())), "{what}");
        self.assert_points(&once.points(), what);
    }
    /// Empty space with room for the handle that lands there.
    fn beside(&self) -> Pos2 {
        self.a.viewport_rect.left_center() + vec2(120., 0.)
    }
    fn click(&mut self, at: Pos2) {
        self.drag_path(at, &[Vec2::ZERO], Modifiers::NONE);
    }
    fn drag_up_handle(&mut self, by: Vec2) {
        let tip = self.handle_tip(UP_HANDLE);
        self.drag(tip, by, Modifiers::NONE);
    }
    fn assert_points(&self, want: &[DVec3], what: &str) {
        for (i, (got, want)) in self.points().iter().zip(want).enumerate() {
            assert!(
                got.distance(*want) < CLOSE,
                "{what}: point {i} at {got}, not {want} ({})",
                self.a.status
            );
        }
    }
}

#[test]
fn fsd_dragging_back_with_a_falloff_returns_to_the_start() {
    let mut rig = Rig::with_linear_falloff();
    let start = rig.points();
    let falloff = rig.a.editor.spatial_falloff;
    rig.drag_up_handle(UP);
    let total = rig.held().delta;
    let up = rig.points();
    let Some(operandi_core::Falloff::Linear(ramp)) = falloff else {
        panic!("the linear falloff is on");
    };
    let placed = |total: DVec3| -> Vec<DVec3> {
        start.iter().map(|p| *p + total * ramp.weight(*p)).collect()
    };
    assert!(total.y > 0.1);
    rig.assert_points(&placed(total), "up");

    rig.drag_up_handle(HALF_BACK);
    let half = rig.held().delta;
    assert!((half.y - total.y / 2.).abs() < CLOSE, "{half} of {total}");
    rig.assert_points(&placed(half), "half back");

    rig.drag_up_handle(HALF_BACK);
    assert!(rig.held().delta.length() < CLOSE);
    rig.assert_points(&start, "back");
    assert_eq!(rig.a.editor.spatial_falloff, falloff, "FSD-05");

    rig.a.run(Command::Undo);
    rig.assert_points(&placed(half), "one Undo per drag");
    rig.a.run(Command::Undo);
    rig.assert_points(&up, "second Undo");
    rig.a.run(Command::Redo);
    rig.assert_points(&placed(half), "Redo");
    rig.drag_up_handle(HALF_BACK);
    rig.assert_points(&start, "back after Redo");
}

#[test]
fn fsd_a_still_click_on_the_handle_changes_nothing() {
    let mut rig = Rig::with_linear_falloff();
    rig.drag_up_handle(UP);
    let up = rig.points();
    let steps = rig.a.editor.session.tweaks.undo_steps();
    let tip = rig.handle_tip(UP_HANDLE);
    rig.drag_path(tip, &[Vec2::ZERO], Modifiers::NONE);
    rig.assert_points(&up, "FSD-04");
    assert_eq!(rig.a.editor.session.tweaks.undo_steps(), steps);
    rig.drag_up_handle(-UP);
    assert!(rig.held().delta.length() < CLOSE, "the total is kept");
}

#[test]
fn fsd_drop_after_several_drags_is_one_step() {
    let mut rig = Rig::with_linear_falloff();
    let start = rig.points();
    rig.drag_up_handle(UP);
    rig.drag_up_handle(HALF_BACK);
    let done = rig.points();
    let before = rig.a.editor.history.undo.len();
    rig.a.run(Command::Drop);
    rig.assert_points(&done, "Drop");
    assert_eq!(rig.a.editor.history.undo.len(), before + 1);
    rig.a.run(Command::Undo);
    rig.assert_points(&start, "Undo of the dropped tool");
}

#[test]
fn fsd_a_radial_falloff_adds_up_too() {
    let mut rig = Rig::with_falloff(Tool::Move, dome());
    let start = rig.points();
    rig.drag_up_handle(UP);
    assert!(rig.points()[5].distance(start[5]) > 0.05);
    rig.drag_up_handle(HALF_BACK);
    rig.assert_one_total(Tool::Move, &rig.held(), "half back");
    rig.drag_up_handle(HALF_BACK);
    rig.assert_points(&start, "back");
}

#[test]
fn fsd_a_second_axis_is_held_together_with_the_first() {
    const SIDE: Vec2 = vec2(50., 0.);
    let mut rig = Rig::with_linear_falloff();
    let start = rig.points();
    rig.drag_up_handle(UP);
    let up = rig.held().delta.y;
    rig.drag_handle(0, SIDE);
    let both = rig.held();
    assert!(both.delta.x > 0.1 && (both.delta.y - up).abs() < CLOSE);
    rig.assert_one_total(Tool::Move, &both, "both axes");
    rig.drag_handle(0, -SIDE);
    rig.drag_up_handle(-UP);
    rig.assert_points(&start, "both back");
}

#[test]
fn fsd_rotate_scale_and_transform_work_from_the_original_points() {
    // Transform's Z ring follows its three arrows; Rotate's is its third.
    for (tool, handle) in [
        (Tool::Rotate, 2),
        (Tool::Scale, crate::viewport::SCALE_UNIFORM_HANDLE),
        (Tool::Transform, 5),
    ] {
        const DRAG: Vec2 = vec2(24., -30.);
        let mut rig = Rig::with_falloff(tool, ramp());
        let start = rig.points();
        rig.drag_handle(handle, DRAG);
        let first = rig.points();
        assert!(first[0].distance(start[0]) > 0.01, "{tool:?} did something");
        let one = rig.held();
        rig.drag_handle(handle, DRAG);
        let two = rig.held();
        assert_ne!(
            (one.delta, one.rotation_delta),
            (two.delta, two.rotation_delta),
            "{tool:?} goes on from the first drag"
        );
        rig.assert_one_total(tool, &two, &format!("{tool:?} twice"));
        rig.a.run(Command::Undo);
        rig.assert_points(&first, "one Undo per drag");
    }
}

#[test]
fn fsd_transform_holds_its_move_and_turn_together() {
    const RING_Z: usize = 5;
    const TURN: Vec2 = vec2(24., -30.);
    let mut rig = Rig::with_falloff(Tool::Transform, ramp());
    rig.drag_up_handle(UP);
    let moved = rig.held().delta;
    rig.drag_handle(RING_Z, TURN);
    let both = rig.held();
    assert!((both.delta - moved).length() < CLOSE);
    assert!(both.rotation_delta.z.abs() > 1.);
    rig.assert_one_total(Tool::Transform, &both, "move and turn");
}

#[test]
fn fsd_editing_the_falloff_keeps_the_total() {
    let mut rig = Rig::with_linear_falloff();
    let start = rig.points();
    rig.drag_up_handle(UP);
    let total = rig.held();
    let mut edited = ramp();
    *edited.shape_mut().unwrap() = operandi_core::FalloffShape::Smooth;
    rig.a.run(Command::SpatialFalloff(Some(edited)));
    rig.frame(vec![]);
    rig.assert_one_total(Tool::Move, &total, "FSD-10 follows the shape");
    rig.drag_up_handle(HALF_BACK);
    rig.assert_one_total(Tool::Move, &rig.held(), "half back");
    rig.drag_up_handle(HALF_BACK);
    rig.assert_points(&start, "back");
}

const RESET_FALLOFF: &str = "Reset Falloff";

/// Dragged to the right twice and half back once, so the falloff's own fit
/// differs before and after: the grid is 3 m across, then wider.
fn dragged_sideways() -> (Rig, Vec<DVec3>) {
    let mut rig = Rig::with_linear_falloff();
    let start = rig.points();
    for by in [60., 60., -30.] {
        rig.drag_handle(0, vec2(by, 0.));
    }
    (rig, start)
}

fn right_side(points: &[DVec3]) -> f64 {
    points.iter().map(|p| p.x).fold(f64::MIN, f64::max)
}

fn full_weight_at(rig: &Rig) -> f64 {
    match rig.a.editor.spatial_falloff {
        Some(operandi_core::Falloff::Linear(f)) => f.start.x,
        other => panic!("{other:?}, {}", rig.a.status),
    }
}

/// FRS-14/22 with several drags in one total: fitted to the points the first
/// one began at, the total kept, and one Undo back.
#[test]
fn fsd_resetting_the_falloff_keeps_the_total() {
    let (mut rig, start) = dragged_sideways();
    let (total, dragged) = (rig.held(), rig.points());
    let placed = rig.a.editor.spatial_falloff;
    assert!(right_side(&dragged) > right_side(&start) + 0.1);
    rig.a.execute(RESET_FALLOFF);
    assert!((full_weight_at(&rig) - right_side(&start)).abs() < CLOSE);
    rig.assert_one_total(Tool::Move, &total, "after the reset");

    rig.a.run(Command::Undo);
    assert_eq!(rig.a.editor.spatial_falloff, placed);
    rig.assert_points(&dragged, "one Undo");
    rig.a.run(Command::Redo);

    rig.drag_handle(0, vec2(-90., 0.));
    assert!(rig.held().delta.length() < CLOSE);
    rig.assert_points(&start, "back");
}

/// FSD-20 then a reset: the drags before the empty click are done, so the
/// mesh stays and the falloff is fitted to it as it is now.
#[test]
fn fsd_resetting_the_falloff_after_the_total_ended_leaves_the_mesh() {
    let (mut rig, start) = dragged_sideways();
    let dragged = rig.points();
    let beside = rig.beside();
    rig.click(beside);
    rig.a.execute(RESET_FALLOFF);
    rig.assert_points(&dragged, "the mesh stays");
    assert!(right_side(&dragged) > right_side(&start) + 0.1);
    assert!((full_weight_at(&rig) - right_side(&dragged)).abs() < CLOSE);
}

#[test]
fn fsd_editing_the_curve_graph_keeps_the_total() {
    use crate::window_layout::falloff_curve_ui::Edit;
    use operandi_core::deformers::falloff_curve::FalloffCurve;
    let mut rig = Rig::with_linear_falloff();
    let start = rig.points();
    rig.drag_up_handle(UP);
    let total = rig.held();
    for middle in [0.8, 0.3] {
        let ctx = rig.ctx.clone();
        let curve = FalloffCurve::new(&[[0., 1.], [0.5, middle], [1., 0.]]).unwrap();
        rig.a.edit_tool_falloff_curve(&ctx, 0, Edit::Click(curve));
        rig.frame(vec![]);
        rig.assert_one_total(Tool::Move, &total, "the graph edit is live");
    }
    let saved = rig.a.editor.scene.tool_curve_stack.clone();
    assert!(saved.is_some());
    rig.drag_up_handle(HALF_BACK);
    assert_eq!(
        rig.a.editor.scene.tool_curve_stack, saved,
        "newest curve saved"
    );
    rig.assert_one_total(Tool::Move, &rig.held(), "half back");
    rig.a.run(Command::Undo);
    assert_eq!(rig.a.editor.scene.tool_curve_stack, saved, "after Undo");
    rig.assert_one_total(Tool::Move, &total, "Undo");
    rig.a.run(Command::Redo);
    rig.drag_up_handle(HALF_BACK);
    rig.assert_points(&start, "back");
    assert_eq!(rig.a.editor.scene.tool_curve_stack, saved, "still saved");
}

#[test]
fn fsd_what_ends_the_total() {
    type End = fn(&mut Rig);
    let ends: [(&str, End); 5] = [
        ("empty click", |rig| {
            let beside = rig.beside();
            rig.click(beside);
        }),
        ("empty click, Selection", |rig| {
            let context = operandi_core::ActionContext {
                center: operandi_core::CenterMode::Selection,
                ..rig.a.editor.action_context
            };
            rig.a.run(Command::ActionContext(context));
            let beside = rig.beside();
            rig.click(beside);
        }),
        ("drop and pick again", |rig| {
            rig.a.run(Command::Drop);
            rig.activate(Tool::Move);
        }),
        ("another tool and back", |rig| {
            rig.activate(Tool::Rotate);
            rig.activate(Tool::Move);
        }),
        ("a new selection", |rig| {
            for _ in 0..2 {
                rig.a.run(Command::Selection(SelectionOperation::Invert));
                rig.frame(vec![]);
            }
        }),
    ];
    for (what, end) in ends {
        let mut rig = Rig::with_linear_falloff();
        rig.drag_up_handle(UP);
        let up = rig.points();
        let first = rig.held().delta.y;
        end(&mut rig);
        rig.frame(vec![]);
        rig.assert_points(&up, what);
        let falloff = rig.a.editor.spatial_falloff;
        // The mesh stays put under a falloff edit now, too.
        let mut edited = ramp();
        *edited.shape_mut().unwrap() = operandi_core::FalloffShape::Smooth;
        rig.a.run(Command::SpatialFalloff(Some(edited)));
        rig.assert_points(&up, what);
        rig.a.run(Command::SpatialFalloff(falloff));
        rig.assert_points(&up, what);

        rig.drag_up_handle(HALF_BACK);
        let fresh = rig.held().delta.y;
        assert!(fresh < 0. && first > 0., "{what}: {fresh} starts at 0");
        let Some(operandi_core::Falloff::Linear(field)) = falloff else {
            panic!("{what}: the falloff is still on");
        };
        let want: Vec<_> = up
            .iter()
            .map(|p| *p + DVec3::Y * fresh * field.weight(*p))
            .collect();
        rig.assert_points(&want, what);
    }
}

#[test]
fn fsd_switching_the_falloff_off_leaves_the_mesh() {
    let mut rig = Rig::with_linear_falloff();
    rig.drag_up_handle(UP);
    let up = rig.points();
    rig.a.run(Command::SpatialFalloff(None));
    rig.frame(vec![]);
    rig.assert_points(&up, "FSD-23");
    rig.drag_up_handle(HALF_BACK);
    let down = rig.held().delta;
    let want: Vec<_> = up.iter().map(|p| *p + down).collect();
    rig.assert_points(&want, "everything moves alike");
}

#[test]
fn fsd_undo_of_an_off_handle_drag_shows_no_old_total() {
    let mut rig = Rig::with_linear_falloff();
    let beside = rig.beside();
    rig.drag(beside, UP, Modifiers::NONE);
    let up = rig.points();
    rig.drag(beside, UP, Modifiers::NONE);
    rig.a.run(Command::Undo);
    rig.assert_points(&up, "the second drag is undone");
    assert!(rig.a.editor.transform_field_params().is_none(), "FSD-33");
    rig.drag_up_handle(-UP);
    assert!(rig.held().delta.length() > 0.01, "a new amount, from 0");
}

#[test]
fn fsd_undo_past_an_ended_step_shows_no_old_total() {
    let mut rig = Rig::with_linear_falloff();
    rig.drag_up_handle(UP);
    let up = rig.points();
    let beside = rig.beside();
    rig.click(beside);
    rig.drag_up_handle(HALF_BACK);
    rig.a.run(Command::Undo);
    rig.assert_points(&up, "the second drag is undone");
    assert!(rig.a.editor.transform_field_params().is_none(), "FSD-33");
    assert!(rig.a.editor.session.live.is_some(), "the tool stays on");
}

#[test]
fn fsd_push_adds_up() {
    let mut rig = Rig::with_falloff(Tool::Push, ramp());
    let start = rig.points();
    let beside = rig.beside();
    rig.drag(beside, UP, Modifiers::NONE);
    assert!(rig.points()[0].distance(start[0]) > 0.01);
    rig.drag(beside, -UP, Modifiers::NONE);
    rig.assert_points(&start, "Push back");
}

#[test]
fn fsd_off_the_handle_starts_fresh_and_the_handle_goes_on_from_it() {
    let mut rig = Rig::with_linear_falloff();
    let beside = rig.beside();
    rig.drag(beside, UP, Modifiers::NONE);
    let first = rig.held().delta;
    let up = rig.points();
    rig.drag(beside, UP, Modifiers::NONE);
    assert!(
        (rig.held().delta - first).length() < CLOSE,
        "FSD-27: from 0"
    );
    assert_ne!(rig.points(), up);
    rig.drag_up_handle(-UP);
    rig.assert_points(&up, "FSD-28: the handle takes back the last one");
    rig.a.run(Command::Undo);
    rig.a.run(Command::Undo);
    rig.assert_points(&up, "one Undo per drag");
}

/// FSD-08: the Z ring, then the X ring, then Z again.
/// Each ring turns about its fixed axis, on top of the turn so far.
#[test]
fn fsd_a_second_ring_turns_about_its_first_direction() {
    use glam::DQuat;
    const TURN_Z: Vec2 = vec2(24., -30.);
    const TURN_X: Vec2 = vec2(10., -25.);
    let turn = |d: DVec3| {
        let [x, y, z] = d.to_array().map(f64::to_radians);
        DQuat::from_euler(glam::EulerRot::XYZ, x, y, z)
    };
    let mut rig = Rig::with_falloff(Tool::Rotate, ramp());
    // From an angle, so every ring can be dragged.
    rig.a.camera.view = View::Perspective;
    rig.frame(vec![]);
    let start = rig.points();
    rig.drag_handle(2, TURN_Z);
    let first = rig.held().delta;
    assert!(first.z.abs() > 1. && first.x == 0. && first.y == 0.);
    rig.drag_handle(0, TURN_X);
    let second = turn(rig.held().delta) * turn(first).inverse();
    let (axis, angle) = second.to_axis_angle();
    assert!(angle.to_degrees() > 1.);
    assert!(axis.x.abs() > 1. - 1e-9, "about fixed X: {axis}");
    rig.drag_handle(2, TURN_Z);
    rig.assert_one_total(Tool::Rotate, &rig.held(), "three turns, one total");
    for _ in 0..3 {
        rig.a.run(Command::Undo);
    }
    rig.assert_points(&start, "three Undos");
}

#[test]
fn fsd_a_second_scale_axis_keeps_its_own_total() {
    const WIDER: Vec2 = vec2(38., 0.);
    const TALLER: Vec2 = vec2(0., -34.);
    let mut rig = Rig::with_falloff(Tool::Scale, ramp());
    let start = rig.points();
    rig.drag_handle(0, WIDER);
    let x = rig.held().delta.x;
    rig.drag_handle(1, TALLER);
    let both = rig.held();
    assert!(both.delta.x == x && x > 1. && both.delta.y > 1.);
    rig.assert_one_total(Tool::Scale, &both, "two axes");
    rig.drag_handle(0, -WIDER);
    rig.drag_handle(1, -TALLER);
    rig.assert_points(&start, "both back");
}
