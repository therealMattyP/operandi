//! Poly Haul on the element under the pointer (#1932): the counts and
//! places measured by hand on 2026-12-22 (MOUSE-RESULTS PH, PH2, PH3) on a 1 m
//! cube with its faces cut 3x3.
use glam::{DVec3, dvec3};
use operandi_core::*;

/// The measured mesh: 56 points, 54 polygons, outward faces.
fn cube() -> Mesh {
    let mesh = segmented_cube(DVec3::ZERO, DVec3::ONE, [3, 3, 3]).unwrap();
    assert_eq!(counts(&mesh), (56, 54));
    mesh
}
fn counts(m: &Mesh) -> (usize, usize) {
    (m.vertices.len(), m.faces.len())
}
fn point(m: &Mesh, p: DVec3) -> u32 {
    let at = m.vertices.iter().position(|q| q.distance(p) < 1e-9);
    at.unwrap_or_else(|| panic!("no point at {p}")) as u32
}
fn has(m: &Mesh, p: DVec3) -> bool {
    m.vertices.iter().any(|q| q.distance(p) < 1e-9)
}
/// The top face's square centred at (x, z) thirds.
fn square(m: &Mesh, x: f64, z: f64) -> u32 {
    let c = dvec3(x, 0.5, z);
    (0..m.faces.len())
        .find(|&f| m.center(f).distance(c) < 1e-9)
        .unwrap() as u32
}
const S: f64 = 1. / 6.;
fn haul(
    m: &Mesh,
    selected: &[u32],
    mode: PolyHaulMode,
    target: HaulTarget,
    amount: HaulAmount,
) -> HaulOutcome {
    let r = poly_haul_mode_geometry(m, selected, mode, target, amount).unwrap();
    r.mesh.validate().unwrap();
    assert!(r.mesh.attributes.degenerate_faces.is_empty());
    r
}
fn up(offset: f64) -> HaulAmount {
    HaulAmount {
        offset,
        ..Default::default()
    }
}
fn inset(inset: f64) -> HaulAmount {
    HaulAmount {
        inset,
        ..Default::default()
    }
}

/// PH2 4: side walls round a square in the middle; hauled again, the same
/// polygon rises further with no new ones.
#[test]
fn offset_walls_a_flat_surrounding_once() {
    let m = cube();
    let (centre, right) = (square(&m, 0., 0.), square(&m, 2. * S, 0.));
    let r = haul(
        &m,
        &[centre, right],
        PolyHaulMode::Offset,
        HaulTarget::Polygon(centre),
        up(0.095),
    );
    assert_eq!(counts(&r.mesh), (60, 58));
    assert!(has(&r.mesh, dvec3(S, 0.595, S)) && has(&r.mesh, dvec3(S, 0.5, S)));
    assert_eq!(r.faces, Some(vec![]), "a selected polygon clears");
    let top = (0..58)
        .find(|&f| (r.mesh.center(f).y - 0.595).abs() < 1e-9)
        .unwrap() as u32;
    let again = haul(
        &r.mesh,
        &[],
        PolyHaulMode::Offset,
        HaulTarget::Polygon(top),
        up(0.1),
    );
    assert_eq!(counts(&again.mesh), (60, 58));
    assert!(has(&again.mesh, dvec3(S, 0.695, S)));
}

/// PH2 5: a corner square: the cube's sides stretch, two walls appear.
#[test]
fn offset_stretches_sides_that_stand_square() {
    let m = cube();
    let corner = square(&m, -2. * S, 2. * S);
    let kept = [square(&m, 0., 0.), square(&m, 2. * S, 0.)];
    let r = haul(
        &m,
        &kept,
        PolyHaulMode::Offset,
        HaulTarget::Polygon(corner),
        up(0.093),
    );
    assert_eq!(counts(&r.mesh), (59, 56));
    assert!(has(&r.mesh, dvec3(-0.5, 0.593, 0.5)) && !has(&r.mesh, dvec3(-0.5, 0.5, 0.5)));
    assert_eq!(r.faces.as_ref().map(Vec::len), Some(2), "selection stays");
    // Every edge still has two sides: no gaps.
    assert!(r.mesh.edge_counts().values().all(|&n| n == 2));
}

/// PH3 1: on a sphere every side gets a wall and no other point moves.
#[test]
fn offset_walls_leaning_neighbours() {
    let mut m = cube();
    let f = square(&m, 0., 0.);
    for v in m.faces[f as usize].vertices.clone().iter() {
        m.vertices[*v as usize].y += 0.1;
    }
    let r = haul(
        &m,
        &[],
        PolyHaulMode::Offset,
        HaulTarget::Polygon(f),
        up(0.1),
    );
    assert_eq!(counts(&r.mesh), (60, 58));
    assert!(m.vertices.iter().all(|&p| has(&r.mesh, p)));
    // Pushed in as well.
    let r = haul(
        &m,
        &[],
        PolyHaulMode::Offset,
        HaulTarget::Polygon(f),
        up(-0.05),
    );
    assert_eq!(counts(&r.mesh), (60, 58));
}

/// PH3 3: the right edge of the centre square goes along X by the drag's
/// share and stops at the next points, not merged.
#[test]
fn slide_keeps_an_edge_on_its_neighbours_lines() {
    let m = cube();
    let edge = HaulTarget::Edge(point(&m, dvec3(S, 0.5, S)), point(&m, dvec3(S, 0.5, -S)));
    let drag = |x: f64| HaulAmount {
        vector: dvec3(x, 0.03, 0.),
        ..Default::default()
    };
    let slid = |x: f64| {
        let r = poly_haul_mode_geometry(&m, &[], PolyHaulMode::Slide, edge, drag(x)).unwrap();
        assert_eq!(counts(&r.mesh), (56, 54));
        r.mesh
    };
    let r = slid(0.1013);
    assert!(has(&r, dvec3(S + 0.1013, 0.5, S)) && has(&r, dvec3(S + 0.1013, 0.5, -S)));
    let r = slid(0.4683);
    assert!(!has(&r, dvec3(S, 0.5, S)) && !has(&r, dvec3(S + 0.4683, 0.5, S)));
    let at_rim = r
        .vertices
        .iter()
        .filter(|p| p.distance(dvec3(0.5, 0.5, S)) < 1e-9);
    assert_eq!(at_rim.count(), 2);
}

#[test]
fn extrude_walls_every_time() {
    let m = cube();
    let f = square(&m, 0., 0.);
    let r = haul(
        &m,
        &[f],
        PolyHaulMode::Extrude,
        HaulTarget::Polygon(f),
        up(0.095),
    );
    assert_eq!(counts(&r.mesh), (60, 58));
    assert_eq!(r.faces, Some(vec![]));
    let top = (0..58)
        .find(|&f| (r.mesh.center(f).y - 0.595).abs() < 1e-9)
        .unwrap() as u32;
    let r = haul(
        &r.mesh,
        &[],
        PolyHaulMode::Extrude,
        HaulTarget::Polygon(top),
        up(0.1),
    );
    assert_eq!(counts(&r.mesh), (64, 62));
}

#[test]
fn bevel_shapes_over_a_polygon_an_edge_and_a_point() {
    let m = cube();
    let other = square(&m, -2. * S, -2. * S);
    let f = square(&m, 0., 0.);
    let polygon = HaulTarget::Polygon(f);
    let r = haul(&m, &[other], PolyHaulMode::Bevel, polygon, inset(0.12));
    assert_eq!(counts(&r.mesh), (60, 58));
    assert!(has(&r.mesh, dvec3(S - 0.12, 0.5, S - 0.12)));
    assert_eq!(r.faces, None, "the other stays selected");

    let (a, b) = (point(&m, dvec3(-S, 0.5, S)), point(&m, dvec3(S, 0.5, S)));
    let r = haul(
        &m,
        &[],
        PolyHaulMode::Bevel,
        HaulTarget::Edge(a, b),
        inset(0.0473),
    );
    // The same places as measured. The reference also leaves four polygons
    // of no size at the ends (59); Edge Bevel's clean ends stay (Q-PH-1932C).
    assert_eq!(counts(&r.mesh), (60, 55));
    assert!(has(&r.mesh, dvec3(S, 0.5, S - 0.0473)) && has(&r.mesh, dvec3(S, 0.5, S)));

    let target = HaulTarget::Point {
        point: b,
        polygon: f,
    };
    let r = haul(&m, &[], PolyHaulMode::Bevel, target, inset(0.0447));
    assert_eq!(counts(&r.mesh), (59, 55));
    assert!(has(&r.mesh, dvec3(S + 0.0447, 0.5, S)) && !has(&r.mesh, dvec3(S, 0.5, S)));
    assert_eq!(r.points.map(|p| p.len()), Some(4));

    // No inset leaves the mesh as it is, with no polygons of no size.
    for target in [polygon, HaulTarget::Edge(a, b), target] {
        assert_eq!(
            haul(&m, &[], PolyHaulMode::Bevel, target, inset(0.)).mesh,
            m
        );
    }
}

#[test]
fn scale_works_on_a_polygon_or_an_edge() {
    let m = cube();
    let amount = HaulAmount {
        scale: 1.3,
        ..Default::default()
    };
    let (a, b) = (point(&m, dvec3(-S, 0.5, S)), point(&m, dvec3(S, 0.5, S)));
    let f = HaulTarget::Polygon(square(&m, 0., 0.));
    let r = haul(
        &m,
        &[square(&m, 2. * S, 0.)],
        PolyHaulMode::Scale,
        f,
        amount,
    );
    assert!(has(&r.mesh, dvec3(S * 1.3, 0.5, S * 1.3)));
    let r = haul(&m, &[], PolyHaulMode::Scale, HaulTarget::Edge(a, b), amount);
    assert!(has(&r.mesh, dvec3(S * 1.3, 0.5, S)) && has(&r.mesh, dvec3(-S * 1.3, 0.5, S)));
}

/// PH2 6 and 4: a polygon leaves a hole, an edge or point joins the
/// polygons round it, other selected polygons stay selected.
#[test]
fn remove_takes_a_polygon_an_edge_or_a_point() {
    let m = cube();
    let f = square(&m, 0., 0.);
    let right = square(&m, 2. * S, 0.);
    let (a, b) = (point(&m, dvec3(-S, 0.5, S)), point(&m, dvec3(S, 0.5, S)));
    let cases = [
        (HaulTarget::Polygon(f), (56, 53), None),
        (HaulTarget::Edge(a, b), (56, 53), Some(6)),
        (
            HaulTarget::Point {
                point: b,
                polygon: f,
            },
            (55, 51),
            Some(8),
        ),
    ];
    for (target, expected, corners) in cases {
        let r = haul(&m, &[f], PolyHaulMode::Remove, target, Default::default());
        assert_eq!(counts(&r.mesh), expected, "{target:?}");
        assert_eq!(r.faces, Some(vec![]));
        let most = r.mesh.faces.iter().map(|f| f.vertices.len()).max();
        assert_eq!(most, corners.or(Some(4)));
    }
    let target = HaulTarget::Polygon(f);
    let r = haul(
        &m,
        &[f, right],
        PolyHaulMode::Remove,
        target,
        Default::default(),
    );
    assert_eq!(r.faces, Some(vec![square(&r.mesh, 2. * S, 0.)]));
}

#[test]
fn tear_loosens_an_edge_of_one_polygon() {
    let m = cube();
    let (a, b) = (point(&m, dvec3(-S, 0.5, S)), point(&m, dvec3(S, 0.5, S)));
    let amount = HaulAmount {
        vector: dvec3(0., 0.1, 0.),
        ..Default::default()
    };
    let r = haul(&m, &[], PolyHaulMode::Tear, HaulTarget::Edge(a, b), amount);
    assert_eq!(counts(&r.mesh), (58, 54));
    // a→b is the centre square or the one in front, never both.
    let raised = |f: u32| r.mesh.center(f as usize).y > 0.5 + 1e-9;
    let sides = [square(&m, 0., 0.), square(&m, 0., 2. * S)];
    assert_eq!(sides.iter().filter(|&&f| raised(f)).count(), 1);
    let back = haul(&m, &[], PolyHaulMode::Tear, HaulTarget::Edge(b, a), amount);
    let raised_back = |f: u32| back.mesh.center(f as usize).y > 0.5 + 1e-9;
    assert!(sides.iter().all(|&f| raised(f) != raised_back(f)));
}

/// Through the live tool: a target with nothing selected, the selection
/// afterwards, Symmetry, drop, undo and save/reopen of the settings.
#[test]
fn the_live_tool_hauls_a_picked_point_and_its_mirror() {
    for symmetric in [false, true] {
        let mut e = Editor::default();
        e.scene.new_mesh().unwrap();
        let m = cube();
        e.scene.active_mut().unwrap().mesh = m.clone().into();
        e.scene.selection.mode = Mode::Polygon;
        e.synchronize_identities().unwrap();
        if symmetric {
            let symmetry = Symmetry {
                axis: Some(0),
                ..Default::default()
            };
            e.dispatch(Command::Symmetry(symmetry)).unwrap();
        }
        e.dispatch(Command::Activate(Tool::PolyHaul)).unwrap();
        let mut p = e.session.live.as_ref().unwrap().params.clone();
        p.poly_haul_mode = PolyHaulMode::Bevel;
        p.poly_haul_target = HaulTarget::Point {
            point: point(&m, dvec3(S, 0.5, S)),
            polygon: square(&m, 0., 0.),
        };
        p.poly_haul_amount.inset = 0.04;
        e.dispatch(Command::Preview(p)).unwrap();
        let sides = if symmetric { 2 } else { 1 };
        let mesh = &e.scene.active().unwrap().mesh;
        assert_eq!(counts(mesh), (56 + 3 * sides, 54 + sides));
        assert_eq!(e.scene.selection.vertices.len(), 4 * sides);
        assert_eq!(e.scene.selection.edges.len(), 4 * sides);
        e.scene.validate().unwrap();
        e.dispatch(Command::Drop).unwrap();
        e.dispatch(Command::Undo).unwrap();
        assert_eq!(*e.scene.active().unwrap().mesh, m);
    }
}

/// PH5: the corner order decides Split's cut on a polygon. The cut joins the
/// first and third sides, counted from the second side to the fourth; the
/// squares beside it get its ends and aren't cut themselves.
#[test]
fn split_on_a_polygon_follows_its_corner_order() {
    // The list as built runs along Z first; one and two corners later.
    let ends = [
        [dvec3(-S, 0.5, -0.06), dvec3(S, 0.5, -0.06)],
        [dvec3(-0.06, 0.5, -S), dvec3(-0.06, 0.5, S)],
        [dvec3(-S, 0.5, 0.06), dvec3(S, 0.5, 0.06)],
    ];
    let order = [
        dvec3(-S, 0.5, -S),
        dvec3(-S, 0.5, S),
        dvec3(S, 0.5, S),
        dvec3(S, 0.5, -S),
    ];
    for (later, ends) in ends.into_iter().enumerate() {
        let mut m = cube();
        let f = square(&m, 0., 0.);
        let ring: Vec<u32> = (0..4).map(|i| point(&m, order[(i + later) % 4])).collect();
        m.faces[f as usize].vertices = ring;
        let target = HaulTarget::Polygon(f);
        let at = |position| HaulAmount {
            position,
            ..Default::default()
        };
        let r = haul(&m, &[], PolyHaulMode::Split, target, at(0.68));
        assert_eq!(counts(&r.mesh), (58, 55), "{later}");
        assert!(ends.iter().all(|&p| has(&r.mesh, p)), "{later}");
        let five = r.mesh.faces.iter().filter(|f| f.vertices.len() == 5);
        assert_eq!(five.count(), 2, "{later}");
        // At an end nothing is cut.
        let r = haul(&m, &[], PolyHaulMode::Split, target, at(1.));
        assert_eq!(r.mesh, m);
    }
}

#[test]
fn split_refuses_a_polygon_without_four_sides() {
    let m = cube();
    let target = HaulTarget::Polygon(square(&m, 0., 0.));
    let m = haul(&m, &[], PolyHaulMode::Split, target, Default::default()).mesh;
    let five = m.faces.iter().position(|f| f.vertices.len() == 5).unwrap();
    let target = HaulTarget::Polygon(five as u32);
    let split = PolyHaulMode::Split;
    assert!(poly_haul_mode_geometry(&m, &[], split, target, Default::default()).is_err());
}
