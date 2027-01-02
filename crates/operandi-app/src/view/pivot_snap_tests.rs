//! #1905: snapping while a pivot or centre is moved (spec
//! pivot-snap-1905-v2-2027-01-01, PS-01..08; Layers: center-snap-3160
//! CS-08). Top view; A is a 1 m cube
//! standing on the origin, selected; B a 0.5 m cube off to the side.
use crate::snapping::{Layers, SnappingPreferences, Targets};
use crate::tests::draw;
use crate::*;

const SIZE: Vec2 = vec2(1440., 900.);
const VERTEX: Targets = Targets {
    vertex: true,
    grid: false,
    ..Targets::NONE
};
const A_CORNER_TOP: DVec3 = DVec3::new(0.5, 1., 0.5);
const B_CORNER_TOP: DVec3 = DVec3::new(2.25, 0.5, 0.25);

struct Rig {
    a: Operandi,
    ctx: Context,
    item_a: u64,
}

impl Rig {
    /// The fixture in `mode`, Move active, snapping on with `items` ticked
    /// in the Items group and `component` in the Component group.
    fn new(mode: Mode, items: Targets, component: Targets, layers: Layers) -> Self {
        let ctx = Context::default();
        theme::install(&ctx);
        let mut a = Operandi::empty();
        a.run(Command::NewMesh);
        a.editor.scene.active_mut().unwrap().mesh =
            operandi_core::cube_geometry(DVec3::new(2.5, 0.25, 0.), DVec3::splat(0.5))
                .unwrap()
                .into();
        a.run(Command::NewMesh);
        let item_a = a.editor.scene.active().unwrap().id;
        a.editor.scene.active_mut().unwrap().mesh =
            operandi_core::cube_geometry(DVec3::new(0., 0.5, 0.), DVec3::ONE)
                .unwrap()
                .into();
        a.camera.view = View::Top;
        a.camera.target = DVec3::new(1., 0., 0.);
        a.camera.distance = 8.;
        a.run(Command::Mode(mode));
        a.run(Command::SelectItem(Some(item_a)));
        draw(&mut a, &ctx, SIZE, vec![]);
        a.activate(Tool::Move);
        a.snapping = SnappingPreferences {
            enabled: true,
            global: Targets::NONE,
            items,
            component,
            layers,
            ..Default::default()
        };
        draw(&mut a, &ctx, SIZE, vec![]);
        Self { a, ctx, item_a }
    }

    /// Drag from the origin (A's pivot and centre) to a few pixels off
    /// `target` on screen, and drop.
    fn drag_near(&mut self, target: DVec3) {
        let r = self.a.viewport_rect;
        let from = self.a.camera.project(DVec3::ZERO, r).unwrap().0;
        let to = self.a.camera.project(target, r).unwrap().0 + vec2(3., -2.);
        let left = |pos: Pos2, pressed: bool| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let a = &mut self.a;
        draw(a, &self.ctx, SIZE, vec![Event::PointerMoved(from)]);
        draw(a, &self.ctx, SIZE, vec![left(from, true)]);
        for step in 1..=6 {
            let p = from + (to - from) * (step as f32 / 6.);
            draw(a, &self.ctx, SIZE, vec![Event::PointerMoved(p)]);
        }
        draw(a, &self.ctx, SIZE, vec![left(to, false)]);
        a.run(Command::Drop);
    }

    fn frame(&self, mode: Mode) -> DVec3 {
        let frame = self.a.editor.scene.item_frame(self.item_a, mode).unwrap();
        frame.w_axis.truncate()
    }

    fn world_points(&self) -> Vec<DVec3> {
        let scene = &self.a.editor.scene;
        let world = scene.world_matrix(self.item_a).unwrap();
        let item = scene.item(self.item_a).unwrap();
        item.mesh
            .vertices
            .iter()
            .map(|&v| world.transform_point3(v))
            .collect()
    }
}

fn close(got: DVec3, want: DVec3, what: &str) {
    assert!(got.distance(want) < 1e-6, "{what}: {got} vs {want}");
}

/// PS-01: the pivot lands on A's own corner, the one nearest the viewer;
/// the item and its points stay where they were.
#[test]
fn ps_01_a_pivot_snaps_to_its_own_items_corner() {
    let mut rig = Rig::new(Mode::Pivot, VERTEX, Targets::NONE, Layers::Both);
    let before = rig.world_points();
    rig.drag_near(A_CORNER_TOP);
    close(rig.frame(Mode::Pivot), A_CORNER_TOP, "pivot");
    for (got, want) in rig.world_points().into_iter().zip(before) {
        close(got, want, "A's points stay put");
    }
}

/// PS-02: and onto another item's corner.
#[test]
fn ps_02_a_pivot_snaps_to_another_items_corner() {
    let mut rig = Rig::new(Mode::Pivot, VERTEX, Targets::NONE, Layers::Both);
    rig.drag_near(B_CORNER_TOP);
    close(rig.frame(Mode::Pivot), B_CORNER_TOP, "pivot");
}

/// PS-03: Edge snapping pulls the pivot onto A's own top edge.
#[test]
fn ps_03_a_pivot_snaps_onto_its_own_items_edge() {
    let edge = Targets {
        edge: true,
        grid: false,
        ..Targets::NONE
    };
    let mut rig = Rig::new(Mode::Pivot, edge, Targets::NONE, Layers::Both);
    rig.drag_near(DVec3::new(0.1, 1., 0.5));
    let got = rig.frame(Mode::Pivot);
    assert!(
        (got.y - 1.).abs() < 1e-6 && (got.z - 0.5).abs() < 1e-6,
        "on the top edge: {got}"
    );
}

/// CS-08 (corrects PS-04): Layers counts for a pivot. Active snaps only to
/// the selected item, Background only to the others, Both to all.
#[test]
fn cs_08_layers_picks_what_a_pivot_snaps_to() {
    for (layers, own, other) in [
        (Layers::Active, true, false),
        (Layers::Background, false, true),
        (Layers::Both, true, true),
    ] {
        for (corner, snaps) in [(A_CORNER_TOP, own), (B_CORNER_TOP, other)] {
            let mut rig = Rig::new(Mode::Pivot, VERTEX, Targets::NONE, layers);
            rig.drag_near(corner);
            let got = rig.frame(Mode::Pivot);
            assert_eq!(
                got.distance(corner) < 1e-6,
                snaps,
                "{layers:?}, corner {corner}: {got}"
            );
        }
    }
}

/// CS-08: a centre snaps to other items under Background and Both, and to
/// its own item under no setting.
#[test]
fn cs_08_layers_picks_what_a_centre_snaps_to() {
    for (layers, other) in [
        (Layers::Active, false),
        (Layers::Background, true),
        (Layers::Both, true),
    ] {
        for (corner, snaps) in [(A_CORNER_TOP, false), (B_CORNER_TOP, other)] {
            let mut rig = Rig::new(Mode::Center, VERTEX, Targets::NONE, layers);
            rig.drag_near(corner);
            let got = rig.frame(Mode::Center);
            assert_eq!(
                got.distance(corner) < 1e-6,
                snaps,
                "{layers:?}, corner {corner}: {got}"
            );
        }
    }
}

/// PS-05: in Pivot mode Vertex ticked only in the Component group doesn't
/// snap; the pivot lands under the pointer.
#[test]
fn ps_05_component_ticks_do_not_snap_a_pivot() {
    let mut rig = Rig::new(Mode::Pivot, Targets::NONE, VERTEX, Layers::Both);
    rig.drag_near(A_CORNER_TOP);
    let got = rig.frame(Mode::Pivot);
    assert!(got.distance(A_CORNER_TOP) > 1e-3, "not snapped: {got}");
    assert!(got.y.abs() < 1e-6, "on the pointer, at the pivot's height");
}

/// PS-06: a centre doesn't snap to its own item's corner, and A's points
/// stay put in the world.
#[test]
fn ps_06_a_centre_does_not_snap_to_its_own_item() {
    let mut rig = Rig::new(Mode::Center, VERTEX, Targets::NONE, Layers::Both);
    let before = rig.world_points();
    rig.drag_near(A_CORNER_TOP);
    let got = rig.frame(Mode::Center);
    assert!(got.distance(A_CORNER_TOP) > 1e-3, "not snapped: {got}");
    assert!(got.y.abs() < 1e-6, "on the pointer, at the centre's height");
    for (got, want) in rig.world_points().into_iter().zip(before) {
        close(got, want, "A's points stay put");
    }
}

/// PS-07: a centre does snap to another item's corner.
#[test]
fn ps_07_a_centre_snaps_to_another_items_corner() {
    let mut rig = Rig::new(Mode::Center, VERTEX, Targets::NONE, Layers::Both);
    rig.drag_near(B_CORNER_TOP);
    close(rig.frame(Mode::Center), B_CORNER_TOP, "centre");
}
