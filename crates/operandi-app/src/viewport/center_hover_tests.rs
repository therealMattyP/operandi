//! GitHub #1844 (spec ac-snap-memory-1844): what the pointer shows before
//! a click places or picks the Action Center. AS-02: Automatic's snap
//! marker on a vertex on hover; AS-09: Element's polygon highlight on
//! hover, on the active mesh only.
use super::*;
use crate::tests::{draw, pointer};

const SIZE: Vec2 = vec2(1440., 900.);

fn quad(v: [u32; 4]) -> operandi_core::Face {
    operandi_core::Face {
        vertices: v.to_vec(),
        uv: None,
        material: "Default".into(),
        smooth: false,
        part: None,
        material_label: None,
    }
}

/// A quad `size` m wide with its lower left corner at `corner`, facing +z.
fn square(corner: DVec3, size: f64) -> operandi_core::Mesh {
    operandi_core::Mesh {
        vertices: [(0., 0.), (1., 0.), (1., 1.), (0., 1.)]
            .map(|(x, y)| corner + DVec3::new(x, y, 0.) * size)
            .to_vec(),
        faces: vec![quad([0, 1, 2, 3])].into(),
        ..Default::default()
    }
}

/// Box B's stand-in, a separate unselected item: corner point 2 at
/// (16, 4, 2).
const OTHER_CORNER: DVec3 = DVec3::new(16., 4., 2.);

struct Rig {
    a: Operandi,
    ctx: Context,
    /// The active mesh (its polygon selected) and the other item.
    mesh: u64,
    other: u64,
}

impl Rig {
    /// The Front view; an 8 m quad at the origin, active, its polygon
    /// selected; a 4 m quad to its right and 2 m nearer the eye; `center`
    /// in force (`None`: Element) and `tool` on.
    fn new(center: Option<CenterMode>, tool: Tool) -> Self {
        let ctx = Context::default();
        theme::install(&ctx);
        let mut a = Operandi::empty();
        a.run(Command::NewMesh);
        let other = a.editor.scene.active().unwrap().id;
        a.editor.scene.active_mut().unwrap().mesh = square(DVec3::new(12., 0., 2.), 4.).into();
        a.run(Command::NewMesh);
        let mesh = a.editor.scene.active().unwrap().id;
        a.editor.scene.active_mut().unwrap().mesh = square(DVec3::ZERO, 8.).into();
        a.camera.view = View::Front;
        a.camera.target = DVec3::new(8., 4., 0.);
        a.camera.distance = 40.;
        a.run(Command::Mode(Mode::Polygon));
        a.editor.scene.selection.faces = vec![0].into();
        a.editor.history.undo.clear();
        match center {
            Some(center) => assert!(a.run_ok(Command::ActionContext(ActionContext {
                center,
                axis: AxisOrientation::World,
            }))),
            None => a.choose_element_center(),
        }
        let mut rig = Rig {
            a,
            ctx,
            mesh,
            other,
        };
        rig.frame(vec![]);
        rig.a.activate(tool);
        assert_eq!(
            rig.a.editor.session.live.as_ref().map(|l| l.tool),
            Some(tool)
        );
        rig.frame(vec![]);
        rig
    }
    fn frame(&mut self, events: Vec<Event>) {
        draw(&mut self.a, &self.ctx, SIZE, events);
    }
    fn screen(&self, p: DVec3) -> Pos2 {
        self.a.camera.project(p, self.a.viewport_rect).unwrap().0
    }
    /// The pointer resting at `at`, no button down.
    fn hover(&mut self, at: Pos2) {
        assert_eq!(self.a.handle_hit(at, self.a.viewport_rect), None);
        self.frame(vec![Event::PointerMoved(at)]);
        self.frame(vec![]);
    }
    fn center(&self) -> DVec3 {
        self.a
            .editor
            .session
            .live
            .as_ref()
            .unwrap()
            .action_frame
            .unwrap()
            .center
    }
    fn click(&mut self, at: Pos2) {
        self.frame(vec![pointer(at, true, Modifiers::NONE)]);
        self.frame(vec![pointer(at, false, Modifiers::NONE)]);
    }
}

/// A few pixels off a point, inside snapping's range.
const NUDGE: Vec2 = vec2(5., -4.);

/// AS-02: with Automatic, a transform tool and vertex snapping on, the
/// vertex a click would snap to is marked on hover, before any click,
/// also on an item that isn't selected; nothing is placed yet. The click
/// then puts the centre on the marked point (AS-01).
#[test]
fn automatic_marks_the_vertex_a_click_would_snap_to() {
    let mut rig = Rig::new(Some(CenterMode::Automatic), Tool::Move);
    rig.a.snapping.enabled = true;
    let before = rig.center();
    let at = rig.screen(OTHER_CORNER) + NUDGE;
    rig.hover(at);
    assert_eq!(rig.a.snap_marker, Some((OTHER_CORNER, true)));
    assert_eq!(rig.center(), before, "hovering places nothing");
    assert_eq!(rig.a.snap_reticle, None, "no drag reticle on hover");
    rig.click(at);
    assert_eq!(rig.center(), OTHER_CORNER, "the click lands on the marker");
    let _ = rig.other;
}

/// AS-02: no marker with Snapping off, far from every vertex, or over
/// the tool's handle.
#[test]
fn no_marker_without_snapping_or_away_from_vertices() {
    let mut rig = Rig::new(Some(CenterMode::Automatic), Tool::Rotate);
    let near = rig.screen(OTHER_CORNER) + NUDGE;
    rig.hover(near);
    assert_eq!(rig.a.snap_marker, None, "Snapping off");
    rig.a.snapping.enabled = true;
    rig.hover(near);
    assert!(rig.a.snap_marker.is_some());
    // Far from every point: the marker goes.
    rig.hover(rig.screen(DVec3::new(-10., 14., 0.)));
    assert_eq!(rig.a.snap_marker, None, "nothing in range");
    // Back near, then off the view: it goes again.
    rig.hover(near);
    assert!(rig.a.snap_marker.is_some());
    rig.frame(vec![Event::PointerGone]);
    rig.frame(vec![]);
    assert_eq!(rig.a.snap_marker, None, "pointer gone");
}

/// AS-02: polygon snapping shows nothing on hover; the marker is for
/// vertices only (edge and grid targets: AS-Q1).
#[test]
fn polygon_targets_show_no_marker() {
    let mut rig = Rig::new(Some(CenterMode::Automatic), Tool::Move);
    rig.a.snapping.enabled = true;
    rig.a.snapping.global.polygon = true;
    rig.hover(rig.screen(DVec3::new(14., 2., 2.)));
    assert_eq!(rig.a.snap_marker, None, "inside the other quad");
}

/// Under an Action Center whose click doesn't place the centre, hovering
/// marks nothing.
#[test]
fn selection_marks_nothing() {
    let mut rig = Rig::new(Some(CenterMode::Selection), Tool::Move);
    rig.a.snapping.enabled = true;
    rig.hover(rig.screen(OTHER_CORNER) + NUDGE);
    assert_eq!(rig.a.snap_marker, None);
}

/// AS-09: under Element, with a transform tool live in Polygons mode,
/// the active mesh's polygon under the pointer is the rollover, with
/// Snapping on or off. Another item or empty space shows nothing.
#[test]
fn element_highlights_the_active_meshs_polygon_on_hover() {
    let mut rig = Rig::new(None, Tool::Move);
    let r = rig.a.viewport_rect;
    for snapping in [false, true] {
        rig.a.snapping.enabled = snapping;
        assert!(rig.a.element_hover_shows());
        let on_mesh = rig.screen(DVec3::new(6., 6., 0.));
        rig.hover(on_mesh);
        let hover = rig.a.element_hover(Some(on_mesh), r);
        assert_eq!(hover.map(|h| (h.0, h.1)), Some((rig.mesh, 0)), "{snapping}");
        let on_other = rig.screen(DVec3::new(14., 2., 2.));
        assert_eq!(rig.a.element_hover(Some(on_other), r), None, "other item");
        let empty = rig.screen(DVec3::new(-10., 14., 0.));
        assert_eq!(rig.a.element_hover(Some(empty), r), None, "empty space");
    }
    // The selection rollover stays off for other Action Centers.
    let rig = Rig::new(Some(CenterMode::Automatic), Tool::Rotate);
    assert!(!rig.a.element_hover_shows());
}
