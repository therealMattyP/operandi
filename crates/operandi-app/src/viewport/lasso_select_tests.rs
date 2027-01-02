//! Lasso selection (`lasso_select.rs`) on spheres whose four-sided
//! polygons aren't flat (Greg's video, 2026-12-21: a lasso over a Quad Ball
//! left a checkerboard of polygons unselected).
use super::*;
use operandi_core::{RadialParameters, SphereShape};

/// The polygons facing the camera, and the ones facing away, of `mesh`
/// seen from the front, against what a lasso around the whole view picks.
fn lasso_front(mesh: operandi_core::Mesh, scale: f64) -> (usize, usize, usize) {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    let mut mesh = mesh;
    for v in &mut mesh.vertices {
        *v *= scale;
    }
    a.editor.scene.items[0].mesh = mesh.into();
    a.run(Command::Mode(Mode::Polygon));
    a.camera.view = View::Front;
    a.camera.distance = 4. * scale;
    let r = Rect::from_min_size(Pos2::ZERO, vec2(700., 700.));
    let region = [
        pos2(1., 1.),
        pos2(699., 1.),
        pos2(699., 699.),
        pos2(1., 699.),
    ];
    let hits = a.lasso_hits(&region, false, r).unwrap();
    let picked: Vec<u32> = hits[0]
        .1
        .iter()
        .filter_map(|c| match c {
            Component::Polygon(f) => Some(*f),
            _ => None,
        })
        .collect();
    let mesh = &a.editor.scene.active().unwrap().mesh;
    let forward = a.camera.basis().3;
    let facing = |f: usize| mesh.normal(f).dot(-forward);
    let front: Vec<usize> = (0..mesh.faces.len()).filter(|&f| facing(f) > 0.3).collect();
    let missed = front
        .iter()
        .filter(|&&f| !picked.contains(&(f as u32)))
        .count();
    let back_taken = picked
        .iter()
        .filter(|&&f| facing(f as usize) < -0.3)
        .count();
    (front.len(), missed, back_taken)
}

fn quad_ball(level: u32) -> operandi_core::Mesh {
    SphereShape {
        radius: DVec3::ONE,
        level: Some(level),
        quad_ball: true,
        ..Default::default()
    }
    .mesh()
    .unwrap()
}

#[test]
fn a_lasso_takes_every_front_polygon_of_a_quad_ball() {
    for level in [2, 5] {
        for scale in [1., 100.] {
            let (front, missed, back_taken) = lasso_front(quad_ball(level), scale);
            assert!(front > 0);
            assert_eq!(
                missed, 0,
                "level {level}, scale {scale}: {missed} of {front} missed"
            );
            // The far side stays hidden behind the near one.
            assert_eq!(back_taken, 0, "level {level}, scale {scale}");
        }
    }
}

#[test]
fn a_globe_still_lassos_its_front_and_not_its_back() {
    let globe = operandi_core::radial::globe_geometry(
        DVec3::ZERO,
        RadialParameters {
            radius: DVec3::ONE,
            sides: 24,
            segments: 12,
        },
    )
    .unwrap();
    let (front, missed, back_taken) = lasso_front(globe, 1.);
    assert!(front > 0);
    assert_eq!((missed, back_taken), (0, 0));
}

/// Whether a lasso around the view takes an edge whose stretches `covers`
/// (0 to 1 along it) lie behind polygons, which are `own` or another mesh's.
fn takes_covered_edge(covers: &[(f64, f64)], own: bool, partial: bool) -> bool {
    use crate::tests::face;
    let quad = |x: (f64, f64), y: (f64, f64), z: f64| {
        [(x.0, y.0), (x.1, y.0), (x.1, y.1), (x.0, y.1)].map(|(x, y)| DVec3::new(x, y, z))
    };
    let mesh_of = |quads: &[[DVec3; 4]]| operandi_core::Mesh {
        vertices: quads.concat(),
        faces: (0..quads.len() as u32)
            .map(|k| face((4 * k..4 * k + 4).collect()))
            .collect::<Vec<_>>()
            .into(),
        ..Default::default()
    };
    // The edge is the top of the first polygon, points 2 and 3.
    let mut mine = vec![quad((-2., 2.), (-1., 0.), 0.)];
    let along = |t: f64| 4. * t - 2.;
    let covers = covers
        .iter()
        .map(|&(from, to)| quad((along(from), along(to)), (-0.5, 0.5), 1.));
    let mut a = Operandi::empty();
    if own {
        mine.extend(covers);
    } else {
        a.run(Command::NewMesh);
        a.editor.scene.active_mut().unwrap().mesh = mesh_of(&covers.collect::<Vec<_>>()).into();
    }
    a.run(Command::NewMesh);
    let item = a.editor.scene.active_mut().unwrap();
    item.mesh = mesh_of(&mine).into();
    let id = item.id;
    a.run(Command::Mode(Mode::Edge));
    a.lasso_partial = partial;
    a.camera.view = View::Front;
    a.camera.distance = 12.;
    let r = Rect::from_min_size(Pos2::ZERO, vec2(700., 700.));
    let region = r.shrink(1.);
    let region = [
        region.left_top(),
        region.right_top(),
        region.right_bottom(),
        region.left_bottom(),
    ];
    let hits = a.lasso_hits(&region, false, r).unwrap();
    let (_, mine) = hits.iter().find(|(item, _)| *item == id).unwrap();
    mine.contains(&Component::Edge(2, 3))
}

/// Measured (LSH-10, LSH-42, LSH-60): a plain lasso wants both ends of an
/// edge free, whatever covers its middle; Partial wants the middle free.
#[test]
fn a_lasso_sees_an_edge_by_its_ends_and_partial_by_its_middle() {
    for (covers, plain, partial) in [
        (&[][..], true, true),
        (&[(0.45, 0.55)], true, false),
        (&[(0.05, 0.95)], true, false),
        (&[(-0.1, 0.03)], false, true),
        (&[(-0.1, 0.48)], false, true),
        (&[(-0.1, 0.52)], false, false),
        (&[(-0.1, 0.45), (0.55, 1.1)], false, true),
    ] {
        assert_eq!(takes_covered_edge(covers, true, false), plain, "{covers:?}");
        assert_eq!(
            takes_covered_edge(covers, true, true),
            partial,
            "partial {covers:?}"
        );
    }
}

/// Another mesh still hides an edge by covering its middle (LSH-43).
#[test]
fn another_mesh_hides_an_edge_from_the_lasso_by_its_middle() {
    for partial in [false, true] {
        assert!(!takes_covered_edge(&[(0.45, 0.55)], false, partial));
        assert!(takes_covered_edge(&[(-0.1, 0.45)], false, partial));
    }
}
