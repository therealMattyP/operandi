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
