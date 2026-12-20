//! Automatic's axis handle through the real pointer path (spec
//! ac-axis-fields-2026-12-12 AAX-08/10/11/12, issue #1166).
use crate::tests::draw;
use crate::*;
use glam::DMat3;
use operandi_core::auto_axis::AxisHandle;
use operandi_core::{ActionContext, AxisOrientation, CenterMode};

const SIZE: Vec2 = vec2(1440., 900.);

struct Rig {
    a: Operandi,
    ctx: Context,
}

impl Rig {
    /// A unit cube, one polygon selected, Move under Automatic, Front view,
    /// Handle set to `handle`.
    fn new(handle: AxisHandle) -> Self {
        let ctx = Context::default();
        theme::install(&ctx);
        let mut a = Operandi::empty();
        a.run(Command::NewMesh);
        a.editor.scene.active_mut().unwrap().mesh =
            operandi_core::CubeShape::default().mesh().unwrap().into();
        a.camera.view = View::Front;
        a.camera.target = DVec3::ZERO;
        a.camera.distance = 10.;
        a.run(Command::Mode(Mode::Polygon));
        a.editor.scene.selection.faces = vec![0].into();
        assert!(a.run_ok(Command::ActionContext(ActionContext {
            center: CenterMode::Automatic,
            axis: AxisOrientation::World,
        })));
        let mut rig = Self { a, ctx };
        rig.frame(vec![]);
        rig.a.activate(Tool::Move);
        assert!(rig.a.run_ok(Command::ActionAxisHandle(handle)));
        rig.frame(vec![]);
        rig
    }
    fn frame(&mut self, events: Vec<Event>) {
        draw(&mut self.a, &self.ctx, SIZE, events);
    }
    fn r(&self) -> Rect {
        self.a.viewport_rect
    }
    fn screen(&self, p: DVec3) -> Pos2 {
        self.a.camera.project(p, self.r()).unwrap().0
    }
    fn basis(&self) -> DMat3 {
        let live = self.a.editor.session.live.as_ref().unwrap();
        live.action_frame.unwrap().basis
    }
    fn drag(&mut self, from: Pos2, to: Pos2) {
        let button = |pos, pressed| Event::PointerButton {
            pos,
            pressed,
            modifiers: Modifiers::NONE,
            button: PointerButton::Primary,
        };
        self.frame(vec![Event::PointerMoved(from)]);
        self.frame(vec![button(from, true)]);
        let mid = from + (to - from) * 0.5;
        self.frame(vec![Event::PointerMoved(mid)]);
        self.frame(vec![Event::PointerMoved(to)]);
        self.frame(vec![button(to, false)]);
        self.frame(vec![]);
    }
}

/// AAX-06/08: no handle by default; Single draws one square along the
/// negative main axis, Two one along each other axis.
#[test]
fn the_handle_setting_chooses_the_squares() {
    let rig = Rig::new(AxisHandle::None);
    assert!(rig.a.axis_handle_squares(rig.r()).is_empty());
    let rig = Rig::new(AxisHandle::Single);
    let centre = rig
        .a
        .editor
        .session
        .live
        .as_ref()
        .unwrap()
        .action_frame
        .unwrap()
        .center;
    let squares = rig.a.axis_handle_squares(rig.r());
    assert_eq!(squares.len(), 1);
    assert_eq!(squares[0].axis, 0, "main axis X by default (AAX-Q3)");
    assert!(
        (squares[0].at - centre)
            .normalize()
            .abs_diff_eq(-DVec3::X, 1e-9)
    );
    let rig = Rig::new(AxisHandle::Two);
    let axes: Vec<usize> = rig
        .a
        .axis_handle_squares(rig.r())
        .iter()
        .map(|s| s.axis)
        .collect();
    assert_eq!(axes, vec![1, 2]);
}

/// AAX-10: dragging the Single square in the Front view turns the frame
/// in the view plane: main axis X ends up pointing from the square
/// (dragged to straight below the centre) through the centre, i.e. up.
#[test]
fn single_handle_drag_turns_the_frame() {
    let mut rig = Rig::new(AxisHandle::Single);
    let square = rig.a.axis_handle_squares(rig.r())[0];
    let centre = rig
        .a
        .editor
        .session
        .live
        .as_ref()
        .unwrap()
        .action_frame
        .unwrap()
        .center;
    let from = rig.screen(square.at);
    let steps = rig.a.editor.history.undo.len();
    let points = rig.a.editor.scene.active().unwrap().mesh.vertices.clone();
    let below = rig.screen(centre) + vec2(0., (rig.screen(centre) - from).length());
    rig.drag(from, below);
    let b = rig.basis();
    assert!(b.x_axis.abs_diff_eq(DVec3::Y, 1e-3), "X now {}", b.x_axis);
    assert!(
        b.z_axis.abs_diff_eq(DVec3::Z, 1e-3),
        "shortest turn keeps Z"
    );
    assert_eq!(rig.a.editor.auto_axis.lit(), None, "no button lit (AAX-10)");
    // The mesh didn't move, and the turn is no undo step (AAX-15).
    assert_eq!(rig.a.editor.scene.active().unwrap().mesh.vertices, points);
    assert_eq!(
        rig.a.editor.history.undo.len(),
        steps,
        "no undo step (AAX-15)"
    );
}

/// AAX-11: with Two Handles and main axis Z (square to the Front view),
/// dragging X's square to 45° up spins the frame about Z only.
#[test]
fn two_handles_spin_about_the_main_axis() {
    let mut rig = Rig::new(AxisHandle::Two);
    assert!(rig.a.run_ok(Command::SetActionAxis(2)));
    rig.frame(vec![]);
    let squares = rig.a.axis_handle_squares(rig.r());
    let x = squares.iter().find(|s| s.axis == 0).copied().unwrap();
    let centre = rig.screen(
        rig.a
            .editor
            .session
            .live
            .as_ref()
            .unwrap()
            .action_frame
            .unwrap()
            .center,
    );
    let from = rig.screen(x.at);
    let reach = (from - centre).length();
    let to = centre + vec2(reach, -reach) / 2_f32.sqrt();
    rig.drag(from, to);
    let b = rig.basis();
    assert!(
        b.z_axis.abs_diff_eq(DVec3::Z, 1e-9),
        "main axis kept: {}",
        b.z_axis
    );
    let diagonal = DVec3::new(1., 1., 0.).normalize();
    assert!(b.x_axis.abs_diff_eq(diagonal, 1e-3), "X now {}", b.x_axis);
}
