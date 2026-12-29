//! Symmetry with a fixed work plane (#2306; measured rules WPT-18 to
//! WPT-19h): new geometry mirrors across the plane's axes whatever the Work
//! Plane option says, and edits of existing points follow the option.
use glam::{DMat4, DVec3};
use operandi_core::workplane_edit::from_edit_values;
use operandi_core::*;

const CENTER: DVec3 = DVec3::new(1.5, 0.7, -2.2);
const TILT: DVec3 = DVec3::new(25., 40., -15.);
const TYPED: DVec3 = DVec3::new(0.5, 0.25, 1.);
const CLOSE: f64 = 1e-9;

fn editor(center: DVec3, degrees: DVec3, work_plane: bool) -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let plane = from_edit_values(center, degrees).unwrap();
    e.dispatch(Command::Workplane(plane)).unwrap();
    e.dispatch(Command::Symmetry(Symmetry {
        work_plane,
        ..Symmetry::x()
    }))
    .unwrap();
    e
}

fn points(e: &Editor) -> Vec<DVec3> {
    e.scene.active().unwrap().mesh.vertices.to_vec()
}

/// The middles of the first and second half of the points.
fn middles(points: &[DVec3]) -> [DVec3; 2] {
    let (a, b) = points.split_at(points.len() / 2);
    [a, b].map(|half| half.iter().sum::<DVec3>() / half.len() as f64)
}

fn across_plane(e: &Editor, p: DVec3) -> DVec3 {
    let plane = e.scene.workplane_origin_frame();
    let mut q = plane.inverse().transform_point3(p);
    q.x = -q.x;
    plane.transform_point3(q)
}

fn typed_cube(e: &mut Editor) {
    e.dispatch(Command::Activate(Tool::Box)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.position = TYPED;
    p.size = DVec3::splat(0.2);
    e.dispatch(Command::Preview(p)).unwrap();
}

/// WPT-19: on the moved plane the two cubes sit at world x 2.0 and 1.0.
#[test]
fn a_cube_on_a_moved_plane_mirrors_about_its_centre() {
    for option in [false, true] {
        let mut e = editor(CENTER, DVec3::ZERO, option);
        typed_cube(&mut e);
        let live = middles(&points(&e));
        assert!((live[0].x - 2.).abs() < CLOSE, "{live:?}");
        assert!((live[1].x - 1.).abs() < CLOSE, "{live:?}");
        e.dispatch(Command::Drop).unwrap();
        assert_eq!(middles(&points(&e)), live, "the drop keeps the pair");
    }
}

/// WPT-19: on the tilted plane, at 0.5 and -0.5 along the plane's X. All
/// the shapes agree, with the option off and on.
#[test]
fn every_new_shape_mirrors_across_a_tilted_planes_x() {
    for option in [false, true] {
        for tool in [Tool::Box, Tool::Sphere, Tool::Cylinder] {
            let mut e = editor(CENTER, TILT, option);
            e.dispatch(Command::Activate(tool)).unwrap();
            let mut p = e.session.live.as_ref().unwrap().params.clone();
            p.position = TYPED;
            p.size = DVec3::splat(0.2);
            if let Some(r) = p.radial.as_mut() {
                r.radius = DVec3::splat(0.1);
            }
            e.dispatch(Command::Preview(p)).unwrap();
            let all = points(&e);
            let half = all.len() / 2;
            for i in 0..half {
                let twin = across_plane(&e, all[i]);
                assert!(all[half + i].abs_diff_eq(twin, CLOSE), "{tool:?} {i}");
            }
        }
    }
}

#[test]
fn a_shape_centred_on_the_planes_x_is_made_once() {
    let mut e = editor(CENTER, TILT, false);
    e.dispatch(Command::Activate(Tool::Box)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.position = DVec3::new(0., 0.25, 1.);
    p.size = DVec3::ONE;
    e.dispatch(Command::Preview(p)).unwrap();
    assert_eq!(points(&e).len(), 8);
}

/// WPT-18, WPT-19a: a point's copy is the plain mirror image with the
/// option on too (the reference's odd copies are not followed).
#[test]
fn placed_points_mirror_across_the_plane() {
    for option in [false, true] {
        let mut e = editor(CENTER, TILT, option);
        e.dispatch(Command::Mode(Mode::Vertex)).unwrap();
        e.dispatch(Command::Activate(Tool::VertexCreate)).unwrap();
        let mut p = e.session.live.as_ref().unwrap().params.clone();
        p.sketch_path = vec![TYPED];
        e.dispatch(Command::Preview(p)).unwrap();
        let all = points(&e);
        assert_eq!(all.len(), 2);
        assert!(all[1].abs_diff_eq(across_plane(&e, all[0]), CLOSE));
    }
}

#[test]
fn a_pen_polygon_mirrors_across_the_plane() {
    let mut e = editor(CENTER, TILT, false);
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    let plane = e.scene.workplane_origin_frame();
    e.dispatch(Command::PenStart).unwrap();
    for (x, z) in [(0.5, 0.), (1., 0.), (1., 1.)] {
        let at = plane.transform_point3(DVec3::new(x, 0., z));
        e.dispatch(Command::PenCapture(at)).unwrap();
    }
    let preview = e.pen_mirror_preview().unwrap();
    assert_eq!(preview.points.len(), 3);
    e.dispatch(Command::Drop).unwrap();
    let all = points(&e);
    assert_eq!(all.len(), 6);
    for i in 0..3 {
        assert!(all[3 + i].abs_diff_eq(across_plane(&e, all[i]), CLOSE));
        assert!(all[3 + i].abs_diff_eq(preview.points[i], CLOSE));
    }
}

/// How an edit test is set up: the setting, where the mesh item sits, and
/// the axes its pair of points mirrors across.
struct Pair {
    setting: Symmetry,
    moved: DVec3,
    turned: DVec3,
    across_the_plane: bool,
}

impl Default for Pair {
    fn default() -> Self {
        Self {
            setting: Symmetry::x(),
            moved: DVec3::ZERO,
            turned: DVec3::ZERO,
            across_the_plane: false,
        }
    }
}

impl Pair {
    fn on_plane(axis: usize) -> Self {
        Self {
            setting: Symmetry {
                work_plane: true,
                ..along(axis)
            },
            across_the_plane: true,
            ..Self::default()
        }
    }

    /// Two loose points mirrored as asked. The first moves; true when the
    /// second follows as its mirror image, false when it stays.
    fn follows(&self) -> bool {
        let mut e = editor(CENTER, TILT, false);
        e.dispatch(Command::Symmetry(self.setting)).unwrap();
        let item = e.scene.active_mut().unwrap();
        item.transform.translation = self.moved;
        item.transform.rotation = self.turned;
        let id = item.id;
        let world = e.scene.world_matrix(id).unwrap();
        // The mirror's coordinates, in the item's.
        let space = if self.across_the_plane {
            world.inverse() * e.scene.workplane_origin_frame()
        } else {
            DMat4::IDENTITY
        };
        let axis = self.setting.axis.unwrap();
        let mirror = |p: DVec3| {
            let mut q = space.inverse().transform_point3(p);
            q[axis] = 2. * self.setting.offset - q[axis];
            space.transform_point3(q)
        };
        let a = space.transform_point3(TYPED);
        let mesh = Mesh {
            vertices: vec![a, mirror(a)],
            ..Default::default()
        };
        e.scene.active_mut().unwrap().mesh = mesh.into();
        e.dispatch(Command::Mode(Mode::Vertex)).unwrap();
        // As a click does: the point and its partner, when it has one.
        let picked = Component::Vertex(0);
        let partner = e
            .scene
            .symmetric_counterpart(id, picked, e.symmetry_in(id))
            .filter(|&c| c != picked);
        let both = if partner.is_some() { 0..2 } else { 0..1 };
        e.scene.selection.vertices = both.collect();
        e.dispatch(Command::Activate(Tool::Move)).unwrap();
        let mut p = e.session.live.as_ref().unwrap().params.clone();
        p.delta = DVec3::new(0.3, 0.1, 0.2);
        e.dispatch(Command::Preview(p)).unwrap();
        let moved = points(&e);
        assert!(!moved[0].abs_diff_eq(a, 0.1), "the picked point moves");
        if partner.is_none() {
            assert_eq!(moved[1], mirror(a), "a point without a partner moves alone");
            return false;
        }
        assert!(moved[1].abs_diff_eq(mirror(moved[0]), CLOSE), "{moved:?}");
        true
    }
}

/// WPT-19b a: with the option off the item's own axis counts, wherever it
/// sits, and the work plane plays no part (WPT-19c).
#[test]
fn edits_mirror_in_the_item_with_the_option_off() {
    for (moved, turned) in [
        (DVec3::ZERO, DVec3::ZERO),
        (DVec3::new(2., 0., 1.), DVec3::new(0., 30., 20.)),
    ] {
        for axis in 0..3 {
            let pair = Pair {
                setting: along(axis),
                moved,
                turned,
                ..Pair::default()
            };
            assert!(pair.follows());
            let drawn_on_the_plane = Pair {
                across_the_plane: true,
                ..pair
            };
            assert!(!drawn_on_the_plane.follows());
        }
    }
}

/// WPT-19b b and c: with the option on, the plane's axes with its tilt, and
/// the Offset along them.
#[test]
fn edits_mirror_across_the_plane_with_the_option_on() {
    for axis in 0..3 {
        let mut pair = Pair::on_plane(axis);
        assert!(pair.follows());
        pair.setting.offset = 0.3;
        assert!(pair.follows(), "with an Offset");
        pair.across_the_plane = false;
        assert!(!pair.follows(), "a pair across the item's own axis");
    }
}

/// WPT-19b e, our choice: across the plane as drawn, not its numbers read
/// in the item's space.
#[test]
fn edits_use_the_drawn_plane_in_a_moved_or_turned_item() {
    let moved = DVec3::new(2., 0., 1.);
    for axis in 0..3 {
        let pair = Pair {
            moved,
            ..Pair::on_plane(axis)
        };
        assert!(pair.follows());
    }
    let turned = Pair {
        moved,
        turned: DVec3::new(0., 30., 20.),
        ..Pair::on_plane(0)
    };
    assert!(turned.follows());
}

/// Not measured, so as before: the plane's centre, on the item's own axes.
#[test]
fn unmeasured_edits_keep_the_items_axes() {
    let turned = DVec3::new(0., 30., 20.);
    let on = Pair::on_plane;
    let before = |setting: Symmetry, turned: DVec3, scale: DVec3| {
        let mut e = editor(CENTER, TILT, false);
        e.dispatch(Command::Symmetry(setting)).unwrap();
        let item = e.scene.active_mut().unwrap();
        item.transform.rotation = turned;
        item.transform.scale = scale;
        assert_eq!(e.active_symmetry(), setting.through(CENTER));
    };
    before(on(1).setting, turned, DVec3::ONE);
    before(on(0).setting, DVec3::ZERO, DVec3::splat(2.));
    let arbitrary = Symmetry {
        vector: DVec3::new(1., 1., 0.),
        ..on(3).setting
    };
    before(arbitrary, DVec3::ZERO, DVec3::ONE);
}

/// WPT-19h: for new shapes the Arbitrary vector runs along the plane's axes.
#[test]
fn an_arbitrary_axis_runs_along_the_plane_for_new_shapes() {
    let mut e = editor(CENTER, TILT, false);
    let setting = Symmetry {
        vector: DVec3::new(1., 1., 0.),
        ..along(3)
    };
    let copy = copy_of_typed_cube(&mut e, setting);
    let plane = e.scene.workplane_origin_frame();
    let expected = DVec3::new(-TYPED.y, -TYPED.x, TYPED.z);
    assert!(copy.abs_diff_eq(plane.transform_point3(expected), CLOSE));
}

/// The middle of the mirrored cube's copy, in the world.
fn copy_of_typed_cube(e: &mut Editor, setting: Symmetry) -> DVec3 {
    e.dispatch(Command::Symmetry(setting)).unwrap();
    typed_cube(e);
    middles(&points(e))[1]
}

fn along(axis: usize) -> Symmetry {
    Symmetry {
        axis: Some(axis),
        ..Symmetry::x()
    }
}

/// WPT-19e: the measured places for Y and Z on the tilted plane.
#[test]
fn y_and_z_mirror_across_the_planes_own_axes() {
    let measured = [
        (1, DVec3::new(2.38358, 0.03413, -1.90266)),
        (2, DVec3::new(1.42667, 1.43000, -3.07990)),
    ];
    for work_plane in [false, true] {
        for (axis, place) in measured {
            let mut e = editor(CENTER, TILT, false);
            let setting = Symmetry {
                work_plane,
                ..along(axis)
            };
            let copy = copy_of_typed_cube(&mut e, setting);
            assert!(copy.abs_diff_eq(place, 1e-5), "{axis}: {copy}");
        }
    }
}

/// WPT-19g, our choice: every new shape counts the Offset from the plane's
/// centre along its axis, as the vertex does.
#[test]
fn offset_counts_along_the_planes_axis() {
    let mut e = editor(CENTER, TILT, false);
    let setting = Symmetry {
        offset: 0.3,
        ..Symmetry::x()
    };
    let copy = copy_of_typed_cube(&mut e, setting);
    let expected = DVec3::new(0.1, TYPED.y, TYPED.z);
    let plane = e.scene.workplane_origin_frame();
    assert!(copy.abs_diff_eq(plane.transform_point3(expected), CLOSE));
}

/// WPT-19f: a moved and turned item plays no part, on the tilted plane or
/// the automatic one.
#[test]
fn the_item_plays_no_part_for_new_geometry() {
    for tilted in [true, false] {
        for tool in [Tool::Box, Tool::VertexCreate] {
            let mut e = editor(CENTER, TILT, false);
            if !tilted {
                e.dispatch(Command::Workplane(Workplane::default()))
                    .unwrap();
            }
            let item = e.scene.active_mut().unwrap();
            item.transform.translation = DVec3::new(2., 0., 1.);
            item.transform.rotation = DVec3::new(0., 30., 20.);
            let id = item.id;
            if tool == Tool::Box {
                typed_cube(&mut e);
            } else {
                e.dispatch(Command::Mode(Mode::Vertex)).unwrap();
                e.dispatch(Command::Activate(tool)).unwrap();
                let mut p = e.session.live.as_ref().unwrap().params.clone();
                p.sketch_path = vec![TYPED];
                e.dispatch(Command::Preview(p)).unwrap();
            }
            let world = e.scene.world_matrix(id).unwrap();
            let in_world: Vec<_> = points(&e)
                .into_iter()
                .map(|p| world.transform_point3(p))
                .collect();
            let [a, b] = middles(&in_world);
            assert!(b.abs_diff_eq(across_plane(&e, a), CLOSE), "{tool:?}");
        }
    }
}
