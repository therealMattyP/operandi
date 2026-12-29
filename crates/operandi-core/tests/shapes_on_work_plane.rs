//! New shapes on a fixed work plane (#2306; measured rules WPT-10..16):
//! their points run along the plane's axes from its centre, typed or drawn,
//! and the item is never turned.
use glam::{DMat4, DVec3};
use operandi_core::workplane_edit::from_edit_values;
use operandi_core::*;

const CENTER: DVec3 = DVec3::new(1.5, 0.7, -2.2);
/// The measured test plane's rotation, in degrees, and its X axis.
const TILT: DVec3 = DVec3::new(25., 40., -15.);
const TILTED_X: DVec3 = DVec3::new(0.81025, 0.06413, -0.58256);
/// The measurements are written to five decimals.
const MEASURED: f64 = 2e-5;

fn editor(center: DVec3, degrees: DVec3) -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let plane = from_edit_values(center, degrees).unwrap();
    e.dispatch(Command::Workplane(plane)).unwrap();
    e
}

fn world_points(e: &Editor) -> Vec<DVec3> {
    let item = e.scene.active().unwrap();
    let m = e.scene.world_matrix(item.id).unwrap();
    let points = item.mesh.vertices.iter();
    points.map(|&v| m.transform_point3(v)).collect()
}

fn bounds(points: impl IntoIterator<Item = DVec3>) -> (DVec3, DVec3) {
    points
        .into_iter()
        .fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p), hi.max(p))
        })
}

#[track_caller]
fn close(a: DVec3, b: DVec3, tolerance: f64, what: &str) {
    assert!(a.abs_diff_eq(b, tolerance), "{what}: {a} is not {b}");
}

fn typed(tool: Tool, position: DVec3) -> impl Fn(&mut Editor) {
    move |e| {
        e.dispatch(Command::Activate(tool)).unwrap();
        let mut p = e.session.live.as_ref().unwrap().params.clone();
        p.position = position;
        p.size = DVec3::new(1., 2., 3.);
        if let Some(r) = p.radial.as_mut() {
            r.radius = DVec3::new(0.6, 0.9, 0.3);
        }
        e.dispatch(Command::Preview(p)).unwrap();
        e.dispatch(Command::Drop).unwrap();
    }
}

fn numeric(kind: ShapeKind) -> impl Fn(&mut Editor) {
    move |e| {
        e.dispatch(Command::ArmShape(kind)).unwrap();
        let mut p = e.session.shape.as_ref().unwrap().requested.clone();
        let at = DVec3::new(0.25, 0.5, -1.);
        match &mut p {
            ShapeParameters::Torus(t) => t.position = at,
            ShapeParameters::Capsule(c) => c.position = at,
            ShapeParameters::Arc(a) => a.center = at,
            ShapeParameters::Tube(t) => t.points = vec![DVec3::ZERO, at, DVec3::ONE],
            ShapeParameters::Text(t) => t.position = at,
            ShapeParameters::Teapot(t) => t.position = at,
        }
        e.dispatch(Command::ConfigureShape(p)).unwrap();
        e.dispatch(Command::Drop).unwrap();
    }
}

#[test]
fn a_typed_cube_measures_its_size_along_a_tilted_planes_axes() {
    let mut e = editor(CENTER, TILT);
    let plane = e.scene.workplane_origin_frame();
    close(
        plane.x_axis.truncate(),
        TILTED_X,
        MEASURED,
        "the test plane",
    );
    typed(Tool::Box, DVec3::ZERO)(&mut e);
    let own = world_points(&e)
        .into_iter()
        .map(|p| plane.inverse().transform_point3(p));
    let (lo, hi) = bounds(own);
    close(hi - lo, DVec3::new(1., 2., 3.), 1e-9, "size");
    close((lo + hi) / 2., DVec3::ZERO, 1e-9, "centre");
    assert_eq!(e.scene.active().unwrap().transform, Transform::default());
}

/// WPT-14: moved but not turned, everything counts from the centre.
#[test]
fn a_moved_plane_counts_from_its_centre() {
    for (position, middle) in [
        (DVec3::ZERO, CENTER),
        (DVec3::new(0.5, 0.25, 1.), DVec3::new(2., 0.95, -1.2)),
    ] {
        let mut e = editor(CENTER, DVec3::ZERO);
        typed(Tool::Box, position)(&mut e);
        let (lo, hi) = bounds(world_points(&e));
        close((lo + hi) / 2., middle, 1e-9, "middle");
        close(hi - lo, DVec3::new(1., 2., 3.), 1e-9, "size");
    }
}

/// WPT-15: exactly 90 degrees is no special case.
#[test]
fn an_upright_plane_gives_its_own_axes() {
    let at = DVec3::new(0.5, 0.25, 1.);
    for (degrees, size, middle) in [
        (
            DVec3::new(90., 0., 0.),
            DVec3::new(1., 3., 2.),
            DVec3::new(0.5, -1., 0.25),
        ),
        (
            DVec3::new(0., 0., 90.),
            DVec3::new(2., 1., 3.),
            DVec3::new(-0.25, 0.5, 1.),
        ),
    ] {
        let mut e = editor(DVec3::ZERO, degrees);
        typed(Tool::Box, at)(&mut e);
        let (lo, hi) = bounds(world_points(&e));
        close(hi - lo, size, 1e-9, "size");
        close((lo + hi) / 2., middle, 1e-9, "middle");
    }
}

/// Every shape: the plane's turn of what the automatic plane gives, in an
/// unturned and in a turned item, as one undo step.
#[test]
fn every_shape_follows_the_plane_and_leaves_the_item_alone() {
    let unit = |tool| {
        move |e: &mut Editor| {
            let destination = UnitDestination::ExistingMesh;
            e.dispatch(Command::InsertUnit { tool, destination })
                .unwrap();
        }
    };
    let unit_shape = |shape| {
        move |e: &mut Editor| {
            let to = UnitDestination::ExistingMesh;
            e.dispatch(Command::InsertShapeUnit(shape, to)).unwrap();
        }
    };
    let at = DVec3::new(0.4, 1.2, -0.7);
    type Make = Box<dyn Fn(&mut Editor)>;
    let mut makes: Vec<(String, Make)> = Vec::new();
    for tool in [Tool::Box, Tool::Sphere, Tool::Cylinder] {
        makes.push((tool.label().into(), Box::new(typed(tool, at))));
        makes.push((format!("Unit {}", tool.label()), Box::new(unit(tool))));
    }
    for shape in [
        UnitShape::Cone,
        UnitShape::Torus,
        UnitShape::Capsule,
        UnitShape::Plane,
        UnitShape::Teapot,
    ] {
        makes.push((
            format!("Unit {}", shape.label()),
            Box::new(unit_shape(shape)),
        ));
    }
    for kind in [
        ShapeKind::Torus,
        ShapeKind::Capsule,
        ShapeKind::Arc,
        ShapeKind::Tube,
        ShapeKind::Teapot,
    ] {
        makes.push((kind.label().into(), Box::new(numeric(kind))));
    }
    makes.push((
        "Cone".into(),
        Box::new(move |e| {
            e.dispatch(Command::ArmCone).unwrap();
            let p = ConeParameters {
                position: at,
                ..Default::default()
            };
            e.dispatch(Command::ConfigureCone(p)).unwrap();
            e.dispatch(Command::Drop).unwrap();
        }),
    ));
    makes.push((
        "Ellipsoid".into(),
        Box::new(move |e| {
            e.dispatch(Command::ArmEllipsoid).unwrap();
            let p = EllipsoidParameters {
                position: at,
                radius: DVec3::new(2., 3., 4.),
                ..Default::default()
            };
            e.dispatch(Command::ConfigureEllipsoid(p)).unwrap();
            e.dispatch(Command::Drop).unwrap();
        }),
    ));
    makes.push((
        "Unit Ellipsoid".into(),
        Box::new(|e| {
            let to = UnitDestination::ExistingMesh;
            e.dispatch(Command::InsertEllipsoidUnit(to)).unwrap();
        }),
    ));
    let turned = Transform {
        translation: DVec3::new(1.5, -2., 3.),
        rotation: DVec3::new(0.3, -0.7, 1.1),
        ..Default::default()
    };
    for (what, make) in makes {
        let mut plain = Editor::default();
        plain.dispatch(Command::NewMesh).unwrap();
        make(&mut plain);
        for item in [Transform::default(), turned.clone()] {
            let mut e = editor(CENTER, TILT);
            e.scene.active_mut().unwrap().transform = item.clone();
            let plane = e.scene.workplane_origin_frame();
            let steps = e.history.undo.len();
            make(&mut e);
            let expected = world_points(&plain);
            let got = world_points(&e);
            assert!(!got.is_empty(), "{what}");
            assert_eq!(got.len(), expected.len(), "{what}");
            for (a, b) in got.iter().zip(expected) {
                close(*a, plane.transform_point3(b), 1e-9, &what);
            }
            assert_eq!(e.scene.active().unwrap().transform, item, "{what}");
            assert_eq!(e.history.undo.len(), steps + 1, "{what}: one step");
            e.dispatch(Command::Undo).unwrap();
            assert!(e.scene.active().unwrap().mesh.vertices.is_empty(), "{what}");
            e.dispatch(Command::Redo).unwrap();
            close(world_points(&e)[0], got[0], 0., "redo");
        }
    }
}

/// WPT-10: the vertex tool's points too; Cancel leaves the mesh alone.
#[test]
fn placed_points_follow_the_plane() {
    let mut e = editor(CENTER, TILT);
    e.dispatch(Command::Mode(Mode::Vertex)).unwrap();
    let before = e.scene.clone();
    e.dispatch(Command::Activate(Tool::VertexCreate)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.sketch_path = vec![DVec3::X, DVec3::ZERO];
    e.dispatch(Command::Preview(p)).unwrap();
    let points = world_points(&e);
    close(points[0], CENTER + TILTED_X, MEASURED, "one along X");
    close(points[1], CENTER, 1e-9, "the centre");
    e.dispatch(Command::Cancel).unwrap();
    assert_eq!(e.scene, before);
}

/// Every plane's frame is a turn, never a mirror, so a shape's polygons
/// keep facing outward.
#[test]
fn polygons_still_face_outward() {
    let turns = [
        TILT,
        DVec3::ZERO,
        DVec3::new(90., 0., 0.),
        DVec3::new(0., 0., 90.),
    ];
    for degrees in turns {
        let mut e = editor(CENTER, degrees);
        assert!(e.scene.workplane_origin_frame().determinant() > 0.999);
        typed(Tool::Box, DVec3::ZERO)(&mut e);
        let mesh = &e.scene.active().unwrap().mesh;
        for f in 0..mesh.faces.len() {
            let outward = mesh.center(f) - CENTER;
            assert!(mesh.normal(f).dot(outward) > 0., "{degrees}: polygon {f}");
        }
    }
}

/// Fit Falloff to Shape lands on the shape, not where it would be without
/// the plane.
#[test]
fn a_fitted_falloff_spans_the_shape() {
    let mut e = editor(CENTER, TILT);
    let plane: DMat4 = e.scene.workplane_origin_frame();
    e.dispatch(Command::Activate(Tool::Box)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.size = DVec3::new(1., 2., 3.);
    p.radial_axis = 1;
    e.dispatch(Command::Preview(p)).unwrap();
    let Falloff::Linear(fit) = e.primitive_fit_falloff().unwrap() else {
        panic!("a Linear falloff");
    };
    let end = |y| plane.transform_point3(DVec3::new(0., y, 0.));
    close(fit.start, end(1.), 1e-9, "top");
    close(fit.end, end(-1.), 1e-9, "base");
}
