//! GitHub #1844 (spec ac-snap-memory-1844): what the pointer shows before
//! a click places or picks the Action Center. AS-02: Automatic's snap
//! marker on a vertex on hover; AS-09, ELP-15: Element's point, edge or
//! polygon highlight on hover, on the active mesh only.
use super::center_hover::ElementHover;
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

/// AS-09, ELP-15: under Element, with a transform tool live, what a click
/// would pick is the rollover in every selection mode, with Snapping on or
/// off: the point, the edge or the polygon, and only that. The click then
/// picks it. Another item or empty space shows nothing.
#[test]
fn element_highlights_what_a_click_would_pick_in_every_mode() {
    for mode in [Mode::Vertex, Mode::Edge, Mode::Polygon, Mode::Item] {
        for snapping in [false, true] {
            let mut rig = Rig::new(None, Tool::Move);
            rig.a.editor.scene.selection.mode = mode;
            rig.a.snapping.enabled = snapping;
            let r = rig.a.viewport_rect;
            assert!(rig.a.element_hover_shows(), "{mode:?}");
            let shown = |rig: &mut Rig, p: DVec3| {
                let at = rig.screen(p);
                rig.hover(at);
                rig.a.element_hover(Some(at), r)
            };
            let point = shown(&mut rig, DVec3::new(8., 8., 0.));
            let vertex = ElementHover::Wire(rig.mesh, Component::Vertex(2));
            assert_eq!(point, Some(vertex), "{mode:?}");
            let edge = shown(&mut rig, DVec3::new(8., 3., 0.));
            let Some(ElementHover::Wire(_, Component::Edge(a, b))) = edge else {
                panic!("{mode:?}: {edge:?}");
            };
            assert_eq!((a.min(b), a.max(b)), (1, 2), "{mode:?}");
            let face = shown(&mut rig, DVec3::new(6., 6., 0.)).and_then(|e| e.polygon());
            assert_eq!(face.map(|f| (f.0, f.1)), Some((rig.mesh, 0)), "{mode:?}");
            assert_eq!(shown(&mut rig, DVec3::new(14., 2., 2.)), None, "other item");
            assert_eq!(shown(&mut rig, DVec3::new(-10., 14., 0.)), None, "empty");
            rig.click(rig.screen(DVec3::new(8., 8., 0.)));
            assert_eq!(rig.center(), DVec3::new(8., 8., 0.), "{mode:?}");
        }
    }
    // The rollover stays off for other Action Centers.
    let rig = Rig::new(Some(CenterMode::Automatic), Tool::Rotate);
    assert!(!rig.a.element_hover_shows());
}

/// ELP-15/16: the point and the edge draw in the rollover colour, also in
/// Polygons mode, where the ordinary rollover lights only polygons.
#[test]
fn element_draws_the_hovered_point_and_edge_in_polygons_mode() {
    let mut rig = Rig::new(None, Tool::Move);
    let rollover = palette::rollover();
    let marks = |rig: &mut Rig, p: DVec3| {
        let at = rig.screen(p);
        rig.hover(at);
        let out = draw(&mut rig.a, &rig.ctx, SIZE, vec![]);
        let (mut points, mut lines) = (0, 0);
        for clipped in &out.shapes {
            match &clipped.shape {
                Shape::Circle(c) if c.fill == rollover => points += 1,
                Shape::LineSegment { stroke, .. } if stroke.color == rollover => lines += 1,
                _ => {}
            }
        }
        (points, lines)
    };
    assert_eq!(marks(&mut rig, DVec3::new(8., 8., 0.)), (1, 0), "point");
    assert_eq!(marks(&mut rig, DVec3::new(8., 3., 0.)), (0, 1), "edge");
    assert_eq!(marks(&mut rig, DVec3::new(6., 6., 0.)), (0, 0), "polygon");
}

/// ELP-20, ELP-21: a solid view picks only what shows. A Wireframe view
/// also reaches points at the back, picks nothing in the middle of a
/// polygon, and takes the front one of two lined-up points.
#[test]
fn element_reaches_the_back_in_a_wireframe_view_only() {
    let mut rig = Rig::new(None, Tool::Move);
    // An 8 m quad in front, and one behind it, 4 m across, whose lower left
    // corner is right behind the front one's.
    let mut mesh = square(DVec3::ZERO, 8.);
    let back = square(DVec3::new(0., 0., -3.), 4.);
    mesh.vertices.extend(back.vertices.iter().copied());
    mesh.faces.push(quad([4, 5, 6, 7]));
    rig.a.editor.scene.active_mut().unwrap().mesh = mesh.into();
    rig.a.editor.revision += 1;
    let r = rig.a.viewport_rect;
    let behind = rig.screen(DVec3::new(4., 4., -3.));
    let middle = rig.screen(DVec3::new(6., 6., 0.));
    let corner = rig.screen(DVec3::ZERO);
    let picked = |rig: &Rig, at| rig.a.element_pick_active(at, r).map(|p| p.grab.element);
    assert_eq!(
        picked(&rig, behind),
        Some(TweakElement::Polygon(0)),
        "solid"
    );
    rig.a.display.settings.active.style = view_display::Style::Wireframe;
    assert!(rig.a.wireframe_view());
    assert_eq!(picked(&rig, behind), Some(TweakElement::Vertex(6)));
    assert_eq!(picked(&rig, middle), None, "inside a polygon");
    let front = rig.a.element_pick_active(corner, r).unwrap();
    assert_eq!(front.grab.element, TweakElement::Vertex(0), "front point");
    assert!(front.more.is_empty(), "one element");
}
