//! The Capsule's rounded ends (CES-01..11, measured): each is End Size
//! high, or half the length where that is shorter, and the rest is a
//! straight middle. The radius across doesn't limit it.
use glam::DVec3;
use operandi_core::*;

const EPS: f64 = 1e-9;

fn capsule(across: f64, along: f64, end_size: f64) -> CapsuleParameters {
    CapsuleParameters {
        radius: DVec3::new(across, across, along),
        axis: 2,
        end_size,
        ..Default::default()
    }
}

/// Distances of the rings and the pole along +Z, nearest first, with each
/// one's radius.
fn upper_rings(c: &CapsuleParameters) -> Vec<(f64, f64)> {
    let mesh = capsule_geometry(c).unwrap();
    let mut rings: Vec<(f64, f64)> = Vec::new();
    for v in mesh.vertices.iter().filter(|v| v.z > -EPS) {
        if !rings.iter().any(|(h, _)| (h - v.z).abs() < 1e-7) {
            rings.push((v.z, v.x.hypot(v.y)));
        }
    }
    rings.sort_by(|a, b| a.0.total_cmp(&b.0));
    rings
}

#[test]
fn the_straight_middle_is_what_end_size_leaves() {
    // Radius across, along, End Size, straight middle, in millimetres.
    for (across, along, end, middle) in [
        (100., 100., 250., 0.),
        (140.7, 140.7, 250., 0.),
        (250., 250., 250., 0.),
        (300., 300., 250., 100.),
        (455., 455., 250., 410.),
        (250., 250., 1., 498.),
        (250., 250., 100., 300.),
        (250., 250., 1000., 0.),
        (300., 100., 250., 0.),
        (100., 500., 250., 500.),
    ] {
        let c = capsule(across / 1000., along / 1000., end / 1000.);
        let (nearest, radius) = upper_rings(&c)[0];
        let case = format!("{across} / {along}, End Size {end}");
        assert!((nearest * 2000. - middle).abs() < 1e-6, "{case}: {nearest}");
        assert!((radius * 1000. - across).abs() < 1e-6, "{case}: {radius}");
        let mesh = capsule_geometry(&c).unwrap();
        // One ring, not two, where the middle is gone (CES-07, CES-11).
        let counts = if middle > 0. { (242, 264) } else { (218, 240) };
        assert_eq!((mesh.vertices.len(), mesh.faces.len()), counts, "{case}");
    }
}

#[test]
fn rings_group_at_the_ends_and_segments_split_the_middle() {
    let c = capsule(0.455, 0.585, 0.25);
    let ends = [
        (335., 455.),
        (412.3, 432.7),
        (482., 368.1),
        (537.3, 267.4),
        (572.8, 140.6),
        (585., 0.),
    ];
    let close = |got: &[(f64, f64)], want: &[(f64, f64)]| {
        assert_eq!(got.len(), want.len(), "{got:?}");
        for (g, w) in got.iter().zip(want) {
            let off = (g.0 * 1000. - w.0).abs().max((g.1 * 1000. - w.1).abs());
            assert!(off < 0.06, "{g:?} is not {w:?}");
        }
    };
    close(&upper_rings(&c), &ends);
    let three = CapsuleParameters { segments: 3, ..c };
    assert_eq!(capsule_geometry(&three).unwrap().vertices.len(), 290);
    let mut with_middle = vec![(111.7, 455.)];
    with_middle.extend(ends);
    close(&upper_rings(&three), &with_middle);
}

#[test]
fn a_short_capsule_is_an_ellipsoid_without_flat_caps() {
    let c = capsule(0.5, 0.2, 0.25);
    let mesh = capsule_geometry(&c).unwrap();
    for v in &mesh.vertices {
        let e = (v.x.hypot(v.y) / 0.5).powi(2) + (v.z / 0.2).powi(2);
        assert!((e - 1.).abs() < EPS, "{v} off the ellipsoid: {e}");
    }
    let at_pole = |f: &&Face| {
        f.vertices
            .iter()
            .any(|&i| (mesh.vertices[i as usize].z.abs() - 0.2).abs() < EPS)
    };
    let fans: Vec<_> = mesh.faces.iter().filter(at_pole).collect();
    assert_eq!(fans.len(), 2 * c.sides as usize);
    assert!(fans.iter().all(|f| f.vertices.len() == 3));
}
