use super::*;

/// Two points mirrored across X: 0 at -X, 1 at +X, and 2 on the plane.
fn pair() -> Mesh {
    let mut m = Mesh {
        vertices: vec![DVec3::new(-1., 0., 0.), DVec3::new(1., 0., 0.), DVec3::ZERO],
        ..Mesh::default()
    };
    morph_maps::new_morph(&mut m, "M", MorphKind::Relative, true).unwrap();
    m
}

#[test]
fn off_symmetry_is_refused() {
    let mut m = pair();
    assert!(mirror_morph(&mut m, Symmetry::OFF, "M", "M", &[]).is_err());
}

#[test]
fn plane_points_write_nothing() {
    let mut m = pair();
    morph_maps::write_points(&mut m, "M", &[(2, DVec3::new(0.1, 0.2, 0.))]);
    mirror_morph(&mut m, Symmetry::x(), "M", "M", &[]).unwrap();
    assert_eq!(m.attributes.relative_morphs["M"].len(), 1);
}

#[test]
fn a_weight_map_name_is_refused() {
    let mut m = pair();
    m.attributes
        .point_weights
        .insert("W".into(), Default::default());
    assert!(mirror_morph(&mut m, Symmetry::x(), "M", "W", &[]).is_err());
}
