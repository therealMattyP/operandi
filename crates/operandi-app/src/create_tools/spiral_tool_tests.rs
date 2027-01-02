//! The Spiral tool and its step's handles through the view (Jason,
//! 2027-01-01).
use super::spiral_tool::ShownSpiral;
use crate::draw_tools::{DrawFields, DrawKind, DrawMode};
use crate::spiral_drag::SpiralPart;
use crate::tool_form::ToolFields as _;
use crate::*;
use operandi_core::mesh_stack::OpStatus;

const SIZE: Vec2 = vec2(1440., 900.);
const CTRL: Modifiers = Modifiers {
    ctrl: true,
    ..Modifiers::NONE
};

fn frame(a: &mut Operandi, ctx: &Context, time: f64, modifiers: Modifiers, events: Vec<Event>) {
    ctx.options_mut(|o| o.max_passes = std::num::NonZeroUsize::MIN);
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
        focused: true,
        time: Some(time),
        modifiers,
        events,
        ..Default::default()
    };
    let _ = ctx.run(input, |ctx| {
        a.begin_input(ctx);
        a.compose(ctx);
        a.keep_utility_exclusive();
        a.keep_draw_valid();
        a.keyboard(ctx);
    });
}

/// The app with its clock, which moves on between presses.
struct Bench {
    a: Operandi,
    ctx: Context,
    time: f64,
    held: Modifiers,
}
impl Bench {
    /// The front view of an empty mesh.
    fn new() -> Self {
        let mut a = Operandi::empty();
        a.run(Command::NewMesh);
        a.editor.history.undo.clear();
        a.camera.view = View::Front;
        let ctx = Context::default();
        theme::install(&ctx);
        let mut b = Self {
            a,
            ctx,
            time: 0.,
            held: Modifiers::NONE,
        };
        b.frame(vec![]);
        b
    }
    fn with(kind: DrawKind) -> Self {
        let mut b = Self::new();
        b.a.activate_draw(kind);
        b.frame(vec![]);
        b
    }
    fn frame(&mut self, events: Vec<Event>) {
        self.time += 0.02;
        frame(&mut self.a, &self.ctx, self.time, self.held, events);
    }
    fn press(&mut self, from: Pos2, to: Pos2, button: PointerButton, modifiers: Modifiers) {
        let event = |pos, pressed| Event::PointerButton {
            pos,
            pressed,
            modifiers,
            button,
        };
        self.held = modifiers;
        self.frame(vec![Event::PointerMoved(from)]);
        self.frame(vec![event(from, true)]);
        for step in 1..=3 {
            if to != from {
                let at = from + (to - from) * (step as f32 / 3.);
                self.frame(vec![Event::PointerMoved(at)]);
            }
        }
        self.frame(vec![event(to, false)]);
        self.held = Modifiers::NONE;
        self.frame(vec![]);
    }
    fn click(&mut self, p: Pos2) {
        self.time += 2.;
        self.press(p, p, PointerButton::Primary, Modifiers::NONE);
    }
    fn drag(&mut self, from: Pos2, by: Vec2) {
        self.time += 2.;
        self.press(from, from + by, PointerButton::Primary, Modifiers::NONE);
    }
    fn spot(&self, x: f32, y: f32) -> Pos2 {
        self.a.viewport_rect.center() + vec2(x, y)
    }
    fn screen(&self, p: DVec3) -> Pos2 {
        self.a.camera.project(p, self.a.viewport_rect).unwrap().0
    }
    fn spiral(&self) -> ShownSpiral {
        self.a
            .shown_spiral()
            .unwrap_or_else(|| panic!("{}", self.a.status))
    }
    fn undo_steps(&self) -> usize {
        self.a.editor.history.undo.len()
    }
    fn curve(&self) -> Vec<DVec3> {
        let item = self.a.editor.scene.active().unwrap();
        let r = self.a.editor.mesh_stack.current(&self.a.editor.scene, item);
        let r = r.unwrap();
        assert!(r.statuses.iter().all(|s| !matches!(s, OpStatus::Failed(_))));
        r.mesh.vertices.clone()
    }
    /// A spiral up the middle of the view.
    fn drawn() -> Self {
        let mut b = Self::with(DrawKind::Spiral);
        b.click(b.spot(0., 150.));
        b.click(b.spot(0., -150.));
        b
    }
}
fn near(a: DVec3, b: DVec3) {
    assert!(a.distance(b) < 1e-6, "{a} {b}");
}

#[test]
fn two_clicks_make_a_spiral_in_one_undo_step() {
    let mut b = Bench::drawn();
    let o = b.spiral().options;
    assert_eq!(
        (o.rings.len(), o.rings[0].turns, b.undo_steps()),
        (2, 12., 1)
    );
    let length = o.rings[0].at.distance(o.rings[1].at);
    assert!((o.rings[1].radius - length / 4.).abs() < 1e-9);
    let curve = b.curve();
    assert_eq!(curve.len(), 145);
    // A third click goes on from there, as tightly wound.
    b.click(b.spot(100., -250.));
    assert_eq!((b.spiral().options.rings.len(), b.undo_steps()), (3, 2));
    // Undo, and redo brings all of it back with its handles.
    b.a.run(Command::Undo);
    assert_eq!(b.curve(), curve);
    b.a.run(Command::Undo);
    assert!(b.a.shown_spiral().is_none());
    assert!(b.a.pending_spiral_point().is_some());
    b.a.run(Command::Redo);
    b.a.run(Command::Redo);
    assert_eq!(b.spiral().options.rings.len(), 3);
}

/// Jason's first finding in the test app (2027-01-01): every click stayed
/// an undo step of its own after the tool was dropped.
#[test]
fn a_dropped_spiral_is_one_undo_step() {
    let mut b = Bench::drawn();
    b.click(b.spot(100., -250.));
    b.click(b.spot(200., -100.));
    assert_eq!(b.undo_steps(), 3);
    let curve = b.curve();
    b.a.drop_draw();
    assert_eq!(b.undo_steps(), 1);
    assert_eq!(b.curve(), curve);
    b.a.run(Command::Undo);
    let bare = |b: &Bench| {
        let stack = &b.a.editor.scene.active().unwrap().mesh_stack;
        stack.as_ref().is_none_or(|s| s.ops.is_empty())
    };
    assert!(bare(&b));
    b.a.run(Command::Redo);
    assert_eq!(b.curve(), curve);
    // Taken up again, the edits of that go make one step too.
    b.a.activate_draw(DrawKind::Spiral);
    b.click(b.spot(300., -50.));
    b.click(b.spot(300., 50.));
    b.a.drop_draw();
    assert_eq!(b.undo_steps(), 2);
    b.a.run(Command::Undo);
    assert_eq!(b.curve(), curve);
}

#[test]
fn each_spiral_and_anything_in_between_keeps_its_own_undo_step() {
    let mut b = Bench::drawn();
    b.click(b.spot(100., -250.));
    // Shift-click: another spiral, in two more clicks.
    b.time += 2.;
    let p = b.spot(300., 200.);
    b.press(p, p, PointerButton::Primary, Modifiers::SHIFT);
    b.click(b.spot(300., 150.));
    b.click(b.spot(300., -50.));
    b.a.run(Command::NewMesh);
    b.a.drop_draw();
    let labels: Vec<_> =
        b.a.editor
            .history
            .undo
            .iter()
            .map(|s| s.label.as_str())
            .collect();
    assert_eq!(labels.len(), 3, "{labels:?}");
    assert_eq!(&labels[..2], ["Spiral", "Spiral"]);
}

#[test]
fn without_a_mesh_it_makes_one() {
    let mut b = Bench::with(DrawKind::Spiral);
    b.a.editor.scene.select_item(None);
    let items = b.a.editor.scene.items.len();
    b.click(b.spot(0., 100.));
    b.click(b.spot(0., -100.));
    assert_eq!(b.a.editor.scene.items.len(), items + 1, "{}", b.a.status);
    b.a.run(Command::Undo);
    assert_eq!(b.a.editor.scene.items.len(), items);
}

/// Points land where the Curve tool's do: in the view, on a turned work
/// plane, on a mesh point under the pointer, and dragged with Ctrl.
#[test]
fn points_land_and_move_as_a_curves_do() {
    let place = |kind: DrawKind, set_up: fn(&mut Bench)| {
        let mut b = Bench::new();
        set_up(&mut b);
        b.a.activate_draw(kind);
        b.frame(vec![]);
        for (x, y) in [(-120., 90.), (40., -130.), (180., -60.)] {
            b.click(b.spot(x, y));
        }
        let from = b.spot(180., -60.);
        b.time += 2.;
        b.press(from, from + vec2(40., -12.), PointerButton::Primary, CTRL);
        if kind == DrawKind::Spiral {
            b.spiral().points()
        } else {
            let tool = b.a.draw.clone().unwrap();
            b.a.curve_points(&tool)
        }
    };
    let set_ups: [fn(&mut Bench); 4] = [
        |_| {},
        |b| b.a.camera.view = View::Perspective,
        |b| {
            b.a.camera.view = View::Perspective;
            let w = &mut b.a.editor.scene.workplane;
            w.fixed = true;
            w.center = DVec3::new(0.2, 0.4, 0.1);
            w.rotation = Some(glam::DQuat::from_rotation_x(0.5));
        },
        |b| {
            // A mesh point a few pixels from the second click.
            let p = b.a.camera.ray(b.spot(43., -128.), b.a.viewport_rect).0;
            b.a.run(Command::NewMesh);
            let item = b.a.editor.scene.active().unwrap().id;
            let mesh = operandi_core::Mesh {
                vertices: std::iter::once(DVec3::new(p.x, p.y, 0.3)).collect(),
                ..Default::default()
            };
            b.a.editor.scene.item_mut(item).unwrap().mesh = mesh.into();
            b.a.run(Command::NewMesh);
        },
    ];
    for (n, set_up) in set_ups.into_iter().enumerate() {
        let curve = place(DrawKind::Curve, set_up);
        let spiral = place(DrawKind::Spiral, set_up);
        assert_eq!((curve.len(), spiral.len()), (3, 3), "set-up {n}");
        for (p, q) in curve.iter().zip(&spiral) {
            assert!(p.distance(*q) < 1e-6, "set-up {n}: {p} {q}");
        }
    }
}

#[test]
fn dragging_out_the_second_point_sizes_the_spiral_with_it() {
    let mut b = Bench::with(DrawKind::Spiral);
    b.click(b.spot(0., 150.));
    b.drag(b.spot(0., 100.), vec2(0., -200.));
    let o = b.spiral().options;
    near(b.spiral().point(1), {
        let (origin, _) = b.a.camera.ray(b.spot(0., -100.), b.a.viewport_rect);
        DVec3::new(origin.x, origin.y, o.rings[1].at.z)
    });
    let length = o.rings[0].at.distance(o.rings[1].at);
    assert!((o.rings[0].radius - length / 4.).abs() < 1e-9);
    assert_eq!(b.undo_steps(), 1);
}

#[test]
fn the_handles_drag_radius_start_angle_and_points() {
    let mut b = Bench::drawn();
    let r = b.a.viewport_rect;
    let was = b.spiral();
    let square = b.a.spiral_radius_square(&was, 1, r).unwrap();
    let from = b.screen(square);
    assert_eq!(b.a.spiral_hit(from, r), Some(SpiralPart::Radius(1)));
    let out = (from - b.screen(was.point(1))).normalized();
    b.drag(from, out * 40.);
    let now = b.spiral();
    let square = b.a.spiral_radius_square(&now, 1, r).unwrap();
    assert!(b.screen(square).distance(from + out * 40.) < 1.5);
    assert_eq!(now.options.rings[0], was.options.rings[0]);
    assert_eq!(b.undo_steps(), 2);
    // Round the first ring: where the coil starts.
    let ring = b.a.spiral_ring(&now, 0, r);
    let on = (ring.iter().copied())
        .find(|&p| b.a.spiral_hit(p, r) == Some(SpiralPart::StartAngle))
        .unwrap();
    let way = (ring.windows(2).find(|p| p[0] == on).map(|p| p[1] - p[0])).unwrap();
    b.drag(on, way.normalized() * 30.);
    assert!(b.spiral().options.start_angle > 1., "{}", b.a.status);
    // A point, with Ctrl along one axis: turns and radii stay.
    let now = b.spiral();
    let from = b.screen(now.point(0));
    b.time += 2.;
    b.press(from, from + vec2(60., 15.), PointerButton::Primary, CTRL);
    let moved = b.spiral();
    let by = moved.point(0) - now.point(0);
    assert!(by.x > 0.1 && by.y.abs() < 1e-9 && by.z.abs() < 1e-9, "{by}");
    assert_eq!(moved.options.rings[0].turns, now.options.rings[0].turns);
    assert_eq!(moved.options.rings[0].radius, now.options.rings[0].radius);
    assert_eq!(moved.options.current, 0);
}

#[test]
fn insert_keeps_the_curve_and_middle_click_deletes() {
    let mut b = Bench::drawn();
    b.click(b.spot(150., -250.));
    let curve = b.curve();
    b.a.draw.as_mut().unwrap().mode = DrawMode::Insert;
    let s = b.spiral();
    let at = b.screen(s.shape.line_at(0, 0.4));
    b.click(at);
    let o = b.spiral().options;
    assert_eq!((o.rings.len(), o.current), (4, 1), "{}", b.a.status);
    for (p, q) in curve.iter().zip(b.curve()) {
        near(*p, q);
    }
    let turns = o.all_turns();
    // Out again by middle-click: its turns go to the stretch before it.
    let at = b.screen(b.spiral().point(1));
    b.press(at, at, PointerButton::Middle, Modifiers::NONE);
    let o = b.spiral().options;
    assert_eq!(o.rings.len(), 3);
    assert!((o.all_turns() - turns).abs() < 1e-9);
    // Down to one point: the step goes, and the point waits.
    for _ in 0..2 {
        let at = b.screen(b.spiral().point(0));
        b.press(at, at, PointerButton::Middle, Modifiers::NONE);
    }
    assert!(b.a.shown_spiral().is_none());
    assert!(b.a.pending_spiral_point().is_some());
    b.a.run(Command::Undo);
    assert_eq!(b.spiral().options.rings.len(), 2);
}

#[test]
fn shift_click_starts_another_with_the_same_settings() {
    let mut b = Bench::drawn();
    let first = b.spiral().op;
    let mut d = DrawFields::params(&b.a).unwrap();
    let o = d.spiral.as_mut().unwrap();
    (o.easing, o.clockwise, o.points_per_turn) = (0.25, true, 20);
    DrawFields::publish(&mut b.a, d).unwrap();
    let empty = b.spot(300., 200.);
    b.press(empty, empty, PointerButton::Primary, Modifiers::SHIFT);
    b.click(b.spot(250., 200.));
    b.click(b.spot(250., 0.));
    let s = b.spiral();
    assert_ne!(s.op, first);
    assert_eq!(s.options.rings.len(), 2);
    let o = &s.options;
    assert_eq!((o.easing, o.clockwise, o.points_per_turn), (0.25, true, 20));
}

#[test]
fn the_panel_edits_the_current_point_in_world_units() {
    let mut b = Bench::drawn();
    let item = b.spiral().op.item;
    b.a.editor.scene.item_mut(item).unwrap().transform.scale = DVec3::splat(2.);
    let mut d = DrawFields::params(&b.a).unwrap();
    let was = b.spiral().options;
    d.points[1].x = 5.;
    let o = d.spiral.as_mut().unwrap();
    assert!((o.rings[1].radius - 2. * was.rings[1].radius).abs() < 1e-9);
    o.rings[1].radius = 3.;
    o.rings[1].bias = 0.5;
    DrawFields::publish(&mut b.a, d).unwrap();
    let now = b.spiral();
    assert!((now.point(1).x - 5.).abs() < 1e-9);
    assert!((now.options.rings[1].radius - 1.5).abs() < 1e-9);
    assert_eq!(now.options.rings[0], was.rings[0]);
    // Flat, and back.
    for flat in [true, false] {
        let mut d = DrawFields::params(&b.a).unwrap();
        d.spiral.as_mut().unwrap().set_flat(flat);
        DrawFields::publish(&mut b.a, d).unwrap();
        assert_eq!(b.spiral().options.flat, flat);
    }
    assert_eq!(b.spiral().options, now.options);
}

/// Wind By (Jason, 2027-01-01): a typed Spacing, in the world's metres.
#[test]
fn the_panel_types_an_exact_spacing() {
    let mut b = Bench::drawn();
    let item = b.spiral().op.item;
    b.a.editor.scene.item_mut(item).unwrap().transform.scale = DVec3::splat(2.);
    let edit = |b: &mut Bench, f: &dyn Fn(&mut operandi_core::spiral::SpiralOptions)| {
        let mut d = DrawFields::params(&b.a).unwrap();
        f(d.spiral.as_mut().unwrap());
        DrawFields::publish(&mut b.a, d).unwrap();
    };
    let curve = b.curve();
    edit(&mut b, &|o| (o.by_spacing, o.current) = (true, 0));
    for (p, q) in curve.iter().zip(b.curve()) {
        near(*p, q);
    }
    edit(&mut b, &|o| o.rings[0].spacing = 0.1);
    let (now, length) = (b.spiral().options, b.spiral().shape.lengths()[0]);
    assert!((now.rings[0].spacing - 0.05).abs() < 1e-12);
    assert!((now.rings[0].turns - length / 0.05).abs() < 1e-9);
    // Dragging the end keeps the spacing, and the turns follow.
    let end = b.screen(b.spiral().point(1));
    b.drag(end, vec2(0., -60.));
    let after = b.spiral().options.rings[0];
    assert_eq!(after.spacing, now.rings[0].spacing);
    assert!(after.turns > now.rings[0].turns + 1.);
}

#[test]
fn the_step_keeps_its_handles_once_the_tool_is_dropped() {
    let mut b = Bench::drawn();
    b.a.drop_draw();
    b.frame(vec![]);
    let s = b.spiral();
    let steps = b.undo_steps();
    let from = b.screen(s.point(1));
    b.drag(from, vec2(70., 0.));
    assert!(b.spiral().point(1).x > s.point(1).x + 0.1, "{}", b.a.status);
    assert_eq!(b.undo_steps(), steps + 1);
    // A double-click on the center line adds a point and keeps the curve.
    let curve = b.curve();
    let s = b.spiral();
    let at = b.screen(s.shape.line_at(0, 0.45));
    assert!(matches!(
        b.a.spiral_hit(at, b.a.viewport_rect),
        Some(SpiralPart::Curve(0, _))
    ));
    b.time += 2.;
    for _ in 0..2 {
        b.press(at, at, PointerButton::Primary, Modifiers::NONE);
    }
    assert_eq!(b.spiral().options.rings.len(), 3, "{}", b.a.status);
    for (p, q) in curve.iter().zip(b.curve()) {
        near(*p, q);
    }
    // The tool opens the picked step to go on with it.
    b.a.activate_draw(DrawKind::Spiral);
    b.frame(vec![]);
    let tool = b.a.draw.as_ref().unwrap();
    assert_eq!((tool.mode, tool.spiral.op), (DrawMode::Edit, Some(s.op)));
}

/// Jason, 2027-01-01: the tool's numbers haul too, each drag one undo step.
/// On the last point, where two clicks leave it, Turns is the turns that
/// lead there.
#[test]
fn drags_off_the_handles_haul_the_spirals_numbers() {
    let mut b = Bench::with(DrawKind::Spiral);
    let empty = b.spot(-300., 150.);
    // Nothing to haul before there is a spiral.
    b.press(
        empty,
        empty + vec2(80., 0.),
        PointerButton::Secondary,
        Modifiers::NONE,
    );
    assert!(b.a.shown_spiral().is_none());
    b.click(b.spot(0., 120.));
    b.click(b.spot(0., -120.));
    let made = b.spiral().options;
    let steps = b.undo_steps();
    let haul = |b: &mut Bench, button, by| {
        b.press(empty, empty + by, button, Modifiers::NONE);
        b.spiral().options
    };

    let wound = haul(&mut b, PointerButton::Secondary, vec2(90., 0.));
    assert!(wound.rings[0].turns > made.rings[0].turns, "{}", b.a.status);
    assert_eq!((wound.current, wound.rings.len()), (1, 2));
    assert_eq!(b.undo_steps(), steps + 1, "one drag, one undo step");
    let biased = haul(&mut b, PointerButton::Secondary, vec2(0., -90.));
    assert!(biased.rings[1].bias > 0., "{}", b.a.status);
    let wide = haul(&mut b, PointerButton::Middle, vec2(0., -90.));
    assert!(
        wide.rings[1].radius > made.rings[1].radius,
        "{}",
        b.a.status
    );
    let first = haul(&mut b, PointerButton::Middle, vec2(-90., 0.));
    assert_eq!(first.current, 0, "{}", b.a.status);
    assert_eq!(first.rings.len(), 2, "a middle drag deletes nothing");

    let mut spaced = b.spiral().options;
    spaced.set_by_spacing(true);
    let op = b.spiral().op;
    assert!(b.a.set_spiral(op, 1, &spaced));
    let spaced = b.spiral().options;
    let apart = haul(&mut b, PointerButton::Secondary, vec2(60., 0.));
    assert!(
        apart.rings[0].spacing > spaced.rings[0].spacing,
        "{}",
        b.a.status
    );
    assert!(apart.rings[0].turns < spaced.rings[0].turns);

    // Dropped, the step takes the same drags, and the tool was one undo.
    b.a.drop_draw();
    assert_eq!(b.undo_steps(), 1);
    b.frame(vec![]);
    let op = b.a.picked_mesh_op().expect("the step stays picked");
    b.a.op_haul_set(op, 9, &[("ringCurrent".into(), 2.)])
        .unwrap();
    let before = b.spiral().options.rings[0].spacing;
    haul(&mut b, PointerButton::Secondary, vec2(60., 0.));
    let after = b.spiral().options.rings[0].spacing;
    assert!(after > before, "{before} to {after}: {}", b.a.status);
}
