//! UIC-320 (RB-01..RB-11): a right press with a transform tool places the
//! Action Center like a left press off the handle, through the real
//! pointer path, and never moves geometry, the selection or the mode.
use crate::tests::draw;
use crate::*;
use operandi_core::{LinearFalloff, RadialFalloff};

const SIZE: Vec2 = vec2(1440., 900.);

/// 3×3 quads in z = 0 facing +z, each 4 m wide; point `r * 4 + c` at
/// (4c, 4r, 0), polygon `r * 3 + c` (as in `ac_press_tests`).
fn grid() -> operandi_core::Mesh {
    let quad = |v: [u32; 4]| operandi_core::Face {
        vertices: v.to_vec(),
        uv: None,
        material: "Default".into(),
        smooth: false,
        part: None,
        material_label: None,
    };
    let mut m = operandi_core::Mesh {
        vertices: (0..16)
            .map(|i| DVec3::new((i % 4) as f64 * 4., (i / 4) as f64 * 4., 0.))
            .collect(),
        ..Default::default()
    };
    for r in 0..3u32 {
        for c in 0..3u32 {
            let i = r * 4 + c;
            m.faces.push(quad([i, i + 1, i + 5, i + 4]));
        }
    }
    m
}

struct Rig {
    a: Operandi,
    ctx: Context,
}
impl Rig {
    /// The Front view over the grid, its middle polygon selected.
    fn new() -> Self {
        let ctx = Context::default();
        theme::install(&ctx);
        let mut a = Operandi::empty();
        a.run(Command::NewMesh);
        a.editor.scene.active_mut().unwrap().mesh = grid().into();
        a.camera.view = View::Front;
        a.camera.target = DVec3::new(6., 6., 0.);
        a.camera.distance = 40.;
        a.run(Command::Mode(Mode::Polygon));
        a.editor.scene.selection.faces = vec![4].into();
        a.editor.history.undo.clear();
        let mut rig = Self { a, ctx };
        rig.frame(vec![]);
        rig
    }
    fn frame(&mut self, events: Vec<Event>) {
        draw(&mut self.a, &self.ctx, SIZE, events);
    }
    fn context(&mut self, center: CenterMode, axis: AxisOrientation) {
        assert!(
            self.a
                .run_ok(Command::ActionContext(ActionContext { center, axis })),
            "{}",
            self.a.status
        );
    }
    fn activate(&mut self, tool: Tool) {
        self.a.activate(tool);
        assert_eq!(
            self.a.editor.session.live.as_ref().map(|l| l.tool),
            Some(tool)
        );
        self.frame(vec![]);
    }
    fn screen(&self, p: DVec3) -> Pos2 {
        self.a.camera.project(p, self.a.viewport_rect).unwrap().0
    }
    /// A right press at world point `p` (off the handles), dragged by `by`
    /// pixels before the release.
    fn right(&mut self, p: DVec3, by: Vec2) {
        let at = self.screen(p);
        assert_eq!(self.a.handle_hit(at, self.a.viewport_rect), None);
        self.right_at(at, by);
    }
    fn right_at(&mut self, at: Pos2, by: Vec2) {
        let button = |pos, pressed| Event::PointerButton {
            pos,
            pressed,
            modifiers: Modifiers::NONE,
            button: PointerButton::Secondary,
        };
        self.frame(vec![Event::PointerMoved(at)]);
        self.frame(vec![button(at, true)]);
        for step in 1..=4 {
            self.frame(vec![Event::PointerMoved(at + by * (step as f32 / 4.))]);
        }
        self.frame(vec![button(at + by, false)]);
        self.frame(vec![]);
    }
    fn center(&self) -> DVec3 {
        let live = self.a.editor.session.live.as_ref().unwrap();
        live.action_frame.unwrap().center
    }
    fn vertices(&self) -> Vec<DVec3> {
        self.a.editor.scene.active().unwrap().mesh.vertices.to_vec()
    }
    fn menu_open(&self) -> bool {
        egui::Popup::is_id_open(&self.ctx, Id::new("selection-context"))
    }
}

/// Equal within what a press at a screen position (32-bit) can say.
fn close(a: DVec3, b: DVec3, what: &str) {
    assert!(a.distance(b) < 1e-4, "{what}: {a} != {b}");
}

/// Test 1 (RB-01..03): Automatic, Move, polygon mode: the centre goes to
/// the work-plane hit under the pointer; the selection, the geometry and
/// the Action Center stay, the tool stays live and no menu opens.
#[test]
fn automatic_right_press_places_the_centre_and_nothing_else() {
    let mut rig = Rig::new();
    rig.context(CenterMode::Automatic, AxisOrientation::World);
    rig.activate(Tool::Move);
    let (selection, vertices) = (rig.a.editor.scene.selection.clone(), rig.vertices());
    let context = rig.a.editor.action_context;
    rig.right(DVec3::new(-5., 13., 7.), Vec2::ZERO);
    close(rig.center(), DVec3::new(-5., 13., 0.), "the work-plane hit");
    assert_eq!(rig.a.editor.scene.selection, selection);
    assert_eq!(rig.vertices(), vertices);
    assert_eq!(rig.a.editor.action_context, context);
    assert_eq!(
        rig.a.editor.session.live.as_ref().map(|l| l.tool),
        Some(Tool::Move)
    );
    assert!(!rig.menu_open());
    // RB-07: the handle sits at the new centre and still works the tool.
    let handle = rig.screen(rig.a.transform_handle_center());
    close(
        rig.a.transform_handle_center(),
        DVec3::new(-5., 13., 0.),
        "handle",
    );
    assert!(rig.a.handle_hit(handle, rig.a.viewport_rect).is_some());
}

/// Test 2 (RB-04): with Snapping on, the press snaps to the point near it.
#[test]
fn right_press_snaps_on_the_press() {
    for center in [CenterMode::Automatic, CenterMode::None] {
        let mut rig = Rig::new();
        rig.context(center, AxisOrientation::World);
        rig.activate(Tool::Rotate);
        rig.a.snapping.enabled = true;
        let at = rig.screen(DVec3::new(0., 12., 0.)) + vec2(5., -4.);
        rig.right_at(at, Vec2::ZERO);
        assert_eq!(rig.center(), DVec3::new(0., 12., 0.), "{center:?}");
    }
}

/// Test 3 (RB-05): a 200 px right drag after the press leaves the centre
/// at the press point and moves nothing.
#[test]
fn right_drag_does_not_move_the_centre() {
    for center in [CenterMode::Automatic, CenterMode::None] {
        let mut rig = Rig::new();
        rig.context(center, AxisOrientation::World);
        rig.activate(Tool::Move);
        let vertices = rig.vertices();
        rig.right(DVec3::new(-5., 13., 0.), vec2(200., 0.));
        close(rig.center(), DVec3::new(-5., 13., 0.), "the press point");
        assert_eq!(rig.vertices(), vertices, "{center:?}");
    }
}

/// Test 4 (RB-01): the centres a left press leaves alone ignore a right
/// press entirely: no centre change, no drag, no menu.
#[test]
fn other_centres_ignore_a_right_press() {
    for (center, axis) in [
        (CenterMode::Selection, AxisOrientation::Selection),
        (CenterMode::SelectionAutoAxis, AxisOrientation::World),
        (CenterMode::SelectionBorder, AxisOrientation::Selection),
        (CenterMode::Local, AxisOrientation::Local),
        (CenterMode::Pivot, AxisOrientation::Item),
        (CenterMode::Origin, AxisOrientation::World),
    ] {
        let mut rig = Rig::new();
        rig.context(center, axis);
        rig.activate(Tool::Move);
        let frame = rig.a.editor.session.live.as_ref().unwrap().action_frame;
        let vertices = rig.vertices();
        rig.right(DVec3::new(-5., 13., 0.), vec2(60., 0.));
        let live = rig.a.editor.session.live.as_ref().unwrap();
        assert_eq!(live.action_frame, frame, "{center:?}");
        assert_eq!(rig.vertices(), vertices, "{center:?}");
        assert_eq!(rig.a.editor.action_context, ActionContext { center, axis });
        assert!(!rig.menu_open(), "{center:?}");
    }
}

/// Test 5 (RB-02): Element: a right press on an edge picks it (its middle);
/// the selection stays.
#[test]
fn element_right_press_picks_the_edge() {
    let mut rig = Rig::new();
    rig.a.choose_element_center();
    rig.activate(Tool::Rotate);
    let selection = rig.a.editor.scene.selection.clone();
    rig.right(DVec3::new(4., 2., 0.), Vec2::ZERO);
    close(rig.center(), DVec3::new(4., 2., 0.), "edge 1-5");
    assert_eq!(rig.a.editor.scene.selection, selection);
    assert!(matches!(
        rig.a.editor.action_context.center,
        CenterMode::Element(_)
    ));
}

/// #1778: pick Extend's Element frame before starting the extension.
#[test]
fn edge_extend_element_right_press_picks_center() {
    let mut rig = Rig::new();
    rig.a.click_to_start = true;
    rig.a.run(Command::Mode(Mode::Edge));
    rig.a.editor.scene.selection.edges = vec![(13, 14)].into();
    rig.a.choose_element_center();
    rig.activate(Tool::EdgeExtend);
    assert!(rig.a.editor.is_armed());
    let before = rig.a.editor.scene.clone();
    let pick = DVec3::new(4., 2., 0.);
    rig.right(pick, Vec2::ZERO);
    close(rig.center(), pick, "picked edge midpoint");
    assert_eq!(rig.a.editor.scene, before);
    assert!(rig.a.editor.is_armed());

    let at = rig.screen(DVec3::new(6., 12., 0.));
    rig.frame(vec![Event::PointerMoved(at)]);
    rig.frame(vec![crate::tests::pointer(at, true, Modifiers::NONE)]);
    rig.frame(vec![crate::tests::pointer(at, false, Modifiers::NONE)]);
    assert!(!rig.a.editor.is_armed());
    close(
        rig.a.transform_handle_center(),
        pick,
        "Extend handle center",
    );
    assert!(
        rig.a.editor.scene.active().unwrap().mesh.faces.len()
            > before.active().unwrap().mesh.faces.len()
    );

    // A second pick updates the live handles without restarting Extend.
    let extended = rig.a.editor.scene.clone();
    let next = DVec3::new(8., 6., 0.);
    rig.right_at(rig.screen(next), Vec2::ZERO);
    close(
        rig.a.transform_handle_center(),
        next,
        "repicked Extend center",
    );
    assert!(!rig.a.editor.is_armed());
    assert_eq!(rig.a.editor.scene, extended);
}

/// Test 6 (RB-04): Screen places and never snaps.
#[test]
fn screen_right_press_never_snaps() {
    let mut rig = Rig::new();
    rig.a.snapping.enabled = true;
    rig.a.choose_screen_center();
    rig.activate(Tool::Rotate);
    let at = rig.screen(DVec3::new(12., 0., 0.)) + vec2(5., -4.);
    rig.right_at(at, Vec2::ZERO);
    let placed = rig.center();
    assert!(placed.distance(DVec3::new(12., 0., 0.)) > 1e-3, "unsnapped");
    assert!(placed.distance(DVec3::new(12., 0., 0.)) < 0.5, "{placed}");
}

/// Test 7 (UIC-60): with no transform tool a right-click still opens the
/// viewport's context menu.
#[test]
fn without_a_transform_tool_right_click_opens_the_menu() {
    let mut rig = Rig::new();
    rig.right(DVec3::new(-5., 13., 0.), Vec2::ZERO);
    assert!(rig.menu_open());
}

/// Test 8 (RB-06): dropping and picking the tool again forgets the placement.
#[test]
fn the_placement_ends_with_the_tool() {
    let mut rig = Rig::new();
    rig.context(CenterMode::Automatic, AxisOrientation::World);
    rig.activate(Tool::Move);
    let before = rig.center();
    rig.right(DVec3::new(-5., 13., 0.), Vec2::ZERO);
    assert!(rig.center().distance(before) > 1.);
    rig.a.run(Command::Drop);
    rig.activate(Tool::Move);
    close(rig.center(), before, "the selection's centre again");
}

/// Test 9 (RB-08): with a Linear falloff, End is the press and Start the
/// release; in Automatic the centre goes to the press too. A plain right
/// click leaves the falloff (provisional, RB-Q01).
#[test]
fn linear_falloff_right_drag_sets_end_then_start() {
    let mut rig = Rig::new();
    rig.context(CenterMode::Automatic, AxisOrientation::World);
    rig.activate(Tool::Move);
    let base = LinearFalloff::default();
    rig.a
        .run(Command::SpatialFalloff(Some(Falloff::Linear(base))));
    let (press, release) = (DVec3::new(-4., 12., 0.), DVec3::new(16., 4., 0.));
    let by = rig.screen(release) - rig.screen(press);
    rig.right(press, by);
    let Some(Falloff::Linear(f)) = rig.a.editor.spatial_falloff else {
        panic!("{:?}", rig.a.editor.spatial_falloff)
    };
    close(f.end, press, "End at the press");
    close(f.start, release, "Start at the release");
    close(rig.center(), press, "Automatic places the centre");
    rig.right(DVec3::new(0., 0., 0.), Vec2::ZERO);
    assert_eq!(rig.a.editor.spatial_falloff, Some(Falloff::Linear(f)));
}

/// RB-08 outside Automatic: the falloff is set, the centre stays.
#[test]
fn linear_falloff_right_drag_leaves_other_centres() {
    let mut rig = Rig::new();
    rig.context(CenterMode::None, AxisOrientation::World);
    rig.activate(Tool::Move);
    let before = rig.center();
    rig.a.run(Command::SpatialFalloff(Some(Falloff::Linear(
        LinearFalloff::default(),
    ))));
    rig.right(DVec3::new(-4., 12., 0.), vec2(120., 0.));
    close(rig.center(), before, "the centre stays");
}

/// RB-09: a Radial falloff centres on the placed centre; the drag's
/// extent across and up the Front view sets the X and Y radii, Z none. A
/// plain right click sets them all to 0.
#[test]
fn radial_falloff_right_drag_sets_the_radii() {
    let mut rig = Rig::new();
    rig.context(CenterMode::Automatic, AxisOrientation::World);
    rig.activate(Tool::Move);
    rig.a.run(Command::SpatialFalloff(Some(Falloff::Radial(
        RadialFalloff::default(),
    ))));
    let press = DVec3::new(-4., 12., 0.);
    let corner = DVec3::new(2., 9., 0.);
    let by = rig.screen(corner) - rig.screen(press);
    rig.right(press, by);
    let Some(Falloff::Radial(f)) = rig.a.editor.spatial_falloff else {
        panic!("{:?}", rig.a.editor.spatial_falloff)
    };
    close(f.center, press, "the placed centre");
    close(f.size, DVec3::new(6., 3., 0.), "radii from the drag");
    // (The handle now sits at the press point, so click beside it.)
    rig.right(DVec3::new(16., 14., 0.), Vec2::ZERO);
    let Some(Falloff::Radial(f)) = rig.a.editor.spatial_falloff else {
        panic!()
    };
    assert_eq!(f.size, DVec3::ZERO);
}

/// RB-10: Shift + right press places nothing.
#[test]
fn shift_right_press_places_nothing() {
    let mut rig = Rig::new();
    rig.context(CenterMode::Automatic, AxisOrientation::World);
    rig.activate(Tool::Move);
    let before = rig.center();
    let at = rig.screen(DVec3::new(-5., 13., 0.));
    let button = |pressed| Event::PointerButton {
        pos: at,
        pressed,
        modifiers: Modifiers::SHIFT,
        button: PointerButton::Secondary,
    };
    rig.frame(vec![Event::PointerMoved(at)]);
    rig.frame(vec![button(true)]);
    rig.frame(vec![button(false)]);
    close(rig.center(), before, "unchanged");
}

/// ACR-Q41: under Symmetry the falloff is measured on the + side, so a
/// right drag on the − side sets the + side's mirror image.
#[test]
fn linear_falloff_under_symmetry_is_set_on_the_plus_side() {
    let mut rig = Rig::new();
    rig.context(CenterMode::None, AxisOrientation::World);
    rig.a.editor.symmetry = operandi_core::Symmetry::x();
    rig.activate(Tool::Move);
    rig.a.run(Command::SpatialFalloff(Some(Falloff::Linear(
        LinearFalloff::default(),
    ))));
    let (press, release) = (DVec3::new(-4., 12., 0.), DVec3::new(-10., 4., 0.));
    let by = rig.screen(release) - rig.screen(press);
    rig.right(press, by);
    let Some(Falloff::Linear(f)) = rig.a.editor.spatial_falloff else {
        panic!("{:?}", rig.a.editor.spatial_falloff)
    };
    close(f.end, DVec3::new(4., 12., 0.), "End mirrored");
    close(f.start, DVec3::new(10., 4., 0.), "Start mirrored");
}
