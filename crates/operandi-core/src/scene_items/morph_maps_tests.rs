use super::*;

/// Two points; an absolute morph moves point 1 and leaves point 0 unset.
fn two_points() -> Mesh {
    let mut m = Mesh {
        vertices: vec![DVec3::ZERO, DVec3::X],
        ..Mesh::default()
    };
    new_morph(&mut m, "A", MorphKind::Absolute, true).unwrap();
    m.attributes
        .relative_morphs
        .get_mut("A")
        .unwrap()
        .remove(&0);
    write_points(&mut m, "A", &[(1, DVec3::new(1., 2., 0.))]);
    m
}

#[test]
fn absolute_offsets_are_value_minus_base() {
    let m = two_points();
    let o = offsets(&m, "A").unwrap();
    assert_eq!(o.get(&1), Some(&DVec3::new(0., 2., 0.)));
    assert_eq!(o.get(&0), None);
    assert!(offsets(&m, "missing").is_none());
}

#[test]
fn unset_point_reads_as_base() {
    let m = two_points();
    assert_eq!(morphed_point(&m, "A", 0), DVec3::ZERO);
    assert_eq!(morphed_points(&m, "A").unwrap()[1], DVec3::new(1., 2., 0.));
}

#[test]
fn morph_lines_are_not_sculpt_lines() {
    use crate::command_line::morph_map_line;
    assert!(morph_map_line("vertMap.new M type:morf"));
    assert!(morph_map_line("vertMap.new M spot"));
    assert!(morph_map_line("select.vertexMap M morf set"));
    assert!(!morph_map_line("vertMap.new W weight"));
    assert!(!morph_map_line("select.vertexMap W type:weight"));
    assert!(!morph_map_line("sculpt.push"));
}

#[test]
fn with_offsets_turns_absolute_into_relative() {
    let m = two_points();
    let r = with_offsets(&m);
    assert!(r.attributes.absolute_morphs.is_empty());
    assert_eq!(
        r.attributes.relative_morphs["A"][&1],
        DVec3::new(0., 2., 0.)
    );
}
