//! Heat-method geodesics (heat_geodesic.rs, from Taz' heat_weight kit).
use glam::DVec3;
use operandi_core::heat_geodesic::heat_distances;
use operandi_core::*;

fn face(v: &[u32]) -> Face {
    Face {
        vertices: v.to_vec(),
        uv: None,
        material: Default::default(),
        smooth: false,
        part: None,
        material_label: None,
    }
}

/// An `n`×`n` quad grid of side 2 in the XY plane, centred on the origin.
fn grid(n: u32) -> Mesh {
    let mut vertices = Vec::new();
    for j in 0..=n {
        for i in 0..=n {
            let s = 2. / n as f64;
            vertices.push(DVec3::new(i as f64 * s - 1., j as f64 * s - 1., 0.));
        }
    }
    let row = n + 1;
    let mut faces = Vec::new();
    for j in 0..n {
        for i in 0..n {
            let a = j * row + i;
            faces.push(face(&[a, a + 1, a + row + 1, a + row]));
        }
    }
    Mesh {
        vertices,
        faces: faces.into(),
        ..Default::default()
    }
}

#[test]
fn distances_on_a_plane_follow_the_straight_line() {
    let n = 30;
    let m = grid(n);
    let centre = (n / 2) * (n + 1) + n / 2;
    let d = heat_distances(&m, &[centre]).unwrap();
    assert!(d[centre as usize].unwrap() < 1e-9);
    let mut worst: f64 = 0.;
    for (v, p) in m.vertices.iter().enumerate() {
        let truth = p.truncate().length();
        // Away from the source and the border the heat method is close.
        if truth > 0.3 && p.x.abs() < 0.8 && p.y.abs() < 0.8 {
            let got = d[v].unwrap();
            worst = worst.max((got - truth).abs() / truth);
        }
    }
    // Edge paths are up to 41% long on the diagonals; heat is far closer.
    assert!(worst < 0.08, "worst relative error {worst}");
}

#[test]
fn only_pieces_with_a_start_point_get_distances() {
    let mut m = grid(4);
    let offset = m.vertices.len() as u32;
    let far: Vec<DVec3> = m.vertices.iter().map(|p| *p + DVec3::X * 10.).collect();
    m.vertices.extend(far);
    let copies: Vec<Face> = m
        .faces
        .iter()
        .map(|f| face(&f.vertices.iter().map(|v| v + offset).collect::<Vec<_>>()))
        .collect();
    let mut faces = m.faces.to_vec();
    faces.extend(copies);
    m.faces = faces.into();
    let d = heat_distances(&m, &[0]).unwrap();
    assert!(d[..offset as usize].iter().all(|x| x.is_some()));
    assert!(d[offset as usize..].iter().all(|x| x.is_none()));
    assert!(heat_distances(&m, &[9999]).is_err());
    assert!(heat_distances(&m, &[]).unwrap().iter().all(|x| x.is_none()));
}

#[test]
fn several_start_points_take_the_nearest() {
    let n = 20;
    let m = grid(n);
    let left = (n / 2) * (n + 1);
    let right = left + n;
    let d = heat_distances(&m, &[left, right]).unwrap();
    let middle = (left + n / 2) as usize;
    let l = d[left as usize].unwrap();
    let r = d[right as usize].unwrap();
    assert!(l < 1e-6 && r < 1e-6, "{l} {r}");
    assert!((d[middle].unwrap() - 1.).abs() < 0.08, "{:?}", d[middle]);
}
