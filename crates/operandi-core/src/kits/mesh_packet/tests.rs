//! The packet and what a reply does to the input's data.
use super::*;
use crate::Face;
use crate::geometry::mesh_carry::test_meshes::{Random, valid_mesh};
use glam::{DVec2, DVec4};

const BASIS: u64 = 7;
/// Every map kind, seam and set turns up well within this many meshes.
const ROUNDS: u64 = 300;

fn at(kind: u32, domain: u32) -> Label {
    Label::new(MAIN, kind, domain)
}

/// Two quads side by side: points 0-5, the shared edge (1, 4).
fn quads() -> Mesh {
    let face = |vertices: [u32; 4], material: &str| Face {
        vertices: vertices.to_vec(),
        uv: None,
        material: material.into(),
        smooth: true,
        part: None,
        material_label: None,
    };
    let mut mesh = Mesh {
        vertices: (0..6)
            .map(|i| DVec3::new(f64::from(i % 3), f64::from(i / 3), 0.0))
            .collect(),
        faces: vec![face([0, 1, 4, 3], "Red"), face([1, 2, 5, 4], "Blue")].into(),
        ..Default::default()
    };
    mesh.uv_maps.insert(
        "Texture".into(),
        mesh.faces
            .iter()
            .map(|f| {
                f.vertices
                    .iter()
                    .map(|&p| Some(mesh.vertices[p as usize].truncate()))
                    .collect()
            })
            .collect::<Vec<_>>(),
    );
    let a = &mut *mesh.attributes;
    a.point_weights
        .insert("Bend".into(), [(1, 0.25), (5, 1.0)].into());
    a.creases = vec![crate::MeshCrease {
        a: 1,
        b: 4,
        weight: 0.5,
    }];
    a.vertex_sets.insert("Right".into(), [2, 5].into());
    a.polygon_sets.insert("Second".into(), [1].into());
    a.edge_sets.insert("Middle".into(), [(1, 4)].into());
    mesh.validate().unwrap();
    mesh
}

/// A reply that keeps every map of `mesh`; the caller adds the elements.
fn keeping(mesh: &Mesh) -> Writer {
    let mut w = Writer::new(BASIS, 1);
    for kind in [
        stream::FACE_MATERIAL,
        stream::FACE_PART,
        stream::FACE_KIND,
        stream::FACE_FLAGS,
    ] {
        w.keep(at(kind, domain::POLYGON));
    }
    let a = &mesh.attributes;
    let maps = [
        (
            stream::MAP_UV,
            domain::CORNER,
            mesh.uv_maps.keys().collect::<Vec<_>>(),
        ),
        (
            stream::MAP_WEIGHT,
            domain::POINT,
            a.point_weights.keys().collect(),
        ),
        (
            stream::MAP_WEIGHT,
            domain::CORNER,
            a.corner_weights.keys().collect(),
        ),
        (
            stream::MAP_COLOR,
            domain::POINT,
            a.point_colors.keys().collect(),
        ),
        (
            stream::MAP_COLOR,
            domain::CORNER,
            a.corner_colors.keys().collect(),
        ),
        (
            stream::MAP_MORPH,
            domain::POINT,
            a.relative_morphs.keys().collect(),
        ),
    ];
    for (kind, domain, names) in maps {
        for name in names {
            let name = w.string(name).unwrap();
            w.keep(at(kind, domain).named(name));
        }
    }
    if !a.creases.is_empty() {
        w.keep(at(stream::CREASE_EDGES, domain::EDGE));
        w.keep(at(stream::CREASE_WEIGHTS, domain::EDGE));
    }
    w
}

fn put_points(w: &mut Writer, points: &[DVec3]) {
    w.write(
        at(stream::POSITIONS, domain::POINT),
        points.iter().map(|p| p.to_array()),
    );
}

fn put_loops(w: &mut Writer, loops: &[Vec<u32>]) {
    let mut end = 0;
    w.write(
        at(stream::FACE_OFFSETS, domain::POLYGON),
        std::iter::once([0]).chain(loops.iter().map(|l| {
            end += l.len() as u32;
            [end]
        })),
    );
    w.write(
        at(stream::CORNER_POINTS, domain::CORNER),
        loops.iter().flatten().map(|&p| [p]),
    );
}

fn keep_elements(w: &mut Writer) {
    w.keep(at(stream::POSITIONS, domain::POINT));
    w.keep(at(stream::FACE_OFFSETS, domain::POLYGON));
    w.keep(at(stream::CORNER_POINTS, domain::CORNER));
}

fn sources(w: &mut Writer, kind: u32, domain: u32, list: impl IntoIterator<Item = u32>) {
    w.write(at(kind, domain), list.into_iter().map(|i| [i]));
}

fn applied(w: Writer, input: &Mesh) -> Applied {
    let out = apply(&w.finish(), input, BASIS).unwrap();
    out.mesh.validate().unwrap();
    out
}

fn refused(w: Writer, input: &Mesh) -> String {
    apply(&w.finish(), input, BASIS).err().expect("refused")
}

#[test]
fn a_mesh_left_alone_comes_back_the_same() {
    for seed in 0..ROUNDS {
        let mesh = valid_mesh(&mut Random(seed));
        let mut w = keeping(&mesh);
        keep_elements(&mut w);
        let out = applied(w, &mesh);
        assert!(out.same_elements);
        assert_eq!(out.mesh, mesh, "seed {seed}");
        assert!(crate::Shared::same(&out.mesh.faces, &mesh.faces));
        assert!(crate::Shared::same(&out.mesh.attributes, &mesh.attributes));
    }
}

/// The packet a kit gets is also a valid reply, with every value written
/// out: whatever it has a stream for arrives bit for bit.
#[test]
fn every_value_survives_the_round_trip() {
    for seed in 0..ROUNDS {
        let mesh = valid_mesh(&mut Random(seed));
        let bytes = Outgoing::new(&mesh, BASIS).encode().unwrap();
        let out = apply(&bytes, &mesh, BASIS).unwrap().mesh;
        out.validate().unwrap();
        let mut expected = mesh.clone();
        // New UV values have no assignment ids or per-point twin yet, and
        // an RGB colour map stores alpha 1.
        let a = &mut *expected.attributes;
        a.uv_records.clear();
        a.point_uvs.clear();
        for (name, map) in &mut a.point_colors {
            if !a.rgba_colors.contains(name) {
                map.values_mut().for_each(|c| c.w = 1.0);
            }
        }
        for (name, rows) in &mut a.corner_colors {
            if !a.rgba_colors.contains(name) {
                rows.iter_mut().flatten().flatten().for_each(|c| c.w = 1.0);
            }
        }
        // Names of colour maps that aren't there mean nothing.
        a.rgba_colors
            .retain(|n| a.point_colors.contains_key(n) || a.corner_colors.contains_key(n));
        let mut out = out;
        out.attributes
            .rgba_colors
            .retain(|n| expected.attributes.rgba_colors.contains(n));
        if expected
            .attributes
            .representations
            .iter()
            .all(|k| *k == PolygonRepresentation::Face)
        {
            expected.attributes.representations.clear();
        }
        assert_eq!(out, expected, "seed {seed}");
    }
}

/// Renumbers every point and polygon and says so: each record is found on
/// the same place as before, those without a stream included.
#[test]
fn data_follows_renumbered_points_and_polygons() {
    for seed in 0..ROUNDS {
        let mesh = valid_mesh(&mut Random(seed));
        let points = mesh.vertices.len() as u32;
        let polygons = mesh.faces.len();
        // Backwards, and every loop started one corner later.
        let back = |p: u32| points - 1 - p;
        let turned = |f: usize| {
            let mut corners: Vec<u32> = mesh.faces[f].vertices.iter().map(|&p| back(p)).collect();
            corners.rotate_left(1);
            corners
        };
        let loops: Vec<_> = (0..polygons).rev().map(turned).collect();
        let vertices: Vec<_> = mesh.vertices.iter().rev().copied().collect();
        for explicit in [false, true] {
            // Two equal polygons can't be told apart by their points.
            let mut w = keeping(&mesh);
            put_points(&mut w, &vertices);
            put_loops(&mut w, &loops);
            sources(
                &mut w,
                stream::SOURCE_POINTS,
                domain::POINT,
                (0..points).rev(),
            );
            if explicit {
                sources(
                    &mut w,
                    stream::SOURCE_POLYGONS,
                    domain::POLYGON,
                    (0..polygons as u32).rev(),
                );
            }
            let bytes = w.finish();
            let Ok(out) = apply(&bytes, &mesh, BASIS) else {
                panic!("seed {seed}");
            };
            let (a, b) = (&mesh.attributes, &out.mesh.attributes);
            for f in 0..polygons {
                let new = polygons - 1 - f;
                let corners = mesh.faces[f].vertices.len();
                let corner = |c: usize| (c + corners - 1) % corners;
                let mut face = out.mesh.faces[new].clone();
                assert_eq!(face.vertices, turned(f));
                face.vertices = mesh.faces[f].vertices.clone();
                if let Some(uv) = &mut face.uv {
                    uv.rotate_right(1);
                }
                assert_eq!(face, mesh.faces[f], "seed {seed}");
                for (name, rows) in &mesh.uv_maps {
                    for (c, uv) in rows[f].iter().enumerate() {
                        assert_eq!(out.mesh.uv_maps[name][new][corner(c)], *uv);
                    }
                }
                for (name, rows) in &a.corner_normals {
                    for (c, normal) in rows[f].iter().enumerate() {
                        assert_eq!(b.corner_normals[name][new][corner(c)], *normal);
                    }
                }
                for (name, set) in &a.polygon_sets {
                    assert_eq!(
                        set.contains(&(f as u32)),
                        b.polygon_sets[name].contains(&(new as u32))
                    );
                }
                assert_eq!(a.smoothing_labels.get(f), b.smoothing_labels.get(new));
                assert_eq!(
                    a.representations.get(f).copied().unwrap_or_default(),
                    b.representations.get(new).copied().unwrap_or_default()
                );
            }
            for p in 0..points {
                for (name, map) in &a.point_weights {
                    assert_eq!(map.get(&p), b.point_weights[name].get(&back(p)));
                }
                for (name, map) in &a.relative_morphs {
                    assert_eq!(map.get(&p), b.relative_morphs[name].get(&back(p)));
                }
                for (name, map) in &a.typed_maps {
                    assert_eq!(map.points.get(&p), b.typed_maps[name].points.get(&back(p)));
                }
                for (name, set) in &a.vertex_sets {
                    assert_eq!(set.contains(&p), b.vertex_sets[name].contains(&back(p)));
                }
                assert_eq!(a.vertex_weights.get(&p), b.vertex_weights.get(&back(p)));
            }
            assert_eq!(a.creases.len(), b.creases.len(), "seed {seed}");
            let edge = |(p, q): (u32, u32)| crate::topology::edge_key(back(p), back(q));
            for crease in &a.creases {
                let (p, q) = edge((crease.a, crease.b));
                assert!(
                    b.creases
                        .iter()
                        .any(|c| (c.a, c.b, c.weight) == (p, q, crease.weight))
                );
            }
        }
    }
}

#[test]
fn a_deleted_polygon_takes_only_its_own_data() {
    let mesh = quads();
    let mut w = keeping(&mesh);
    // The first quad and its two loose points go; the rest close up.
    let kept = [1u32, 2, 4, 5];
    let points: Vec<_> = kept.iter().map(|&p| mesh.vertices[p as usize]).collect();
    put_points(&mut w, &points);
    put_loops(&mut w, &[vec![0, 1, 3, 2]]);
    sources(&mut w, stream::SOURCE_POINTS, domain::POINT, kept);
    let out = applied(w, &mesh);
    assert!(!out.same_elements && out.notes.is_empty());
    let out = out.mesh;
    assert_eq!(out.faces[0].material, "Blue");
    assert_eq!(out.uv_maps["Texture"][0], mesh.uv_maps["Texture"][1]);
    let a = &out.attributes;
    assert_eq!(a.point_weights["Bend"], [(0, 0.25), (3, 1.0)].into());
    assert_eq!((a.creases[0].a, a.creases[0].b), (0, 2));
    assert_eq!(a.vertex_sets["Right"], [1, 3].into());
    assert_eq!(a.polygon_sets["Second"], [0].into());
    assert_eq!(a.edge_sets["Middle"], [(0, 2)].into());
}

#[test]
fn new_polygons_leave_the_old_ones_as_they_were() {
    let mut mesh = quads();
    mesh.attributes.representations = vec![PolygonRepresentation::Subdivs; 2];
    let mut w = keeping(&mesh);
    let mut points = mesh.vertices.clone();
    points.extend([DVec3::new(0.0, 2.0, 0.0), DVec3::new(1.0, 2.0, 0.0)]);
    let mut loops: Vec<_> = mesh.faces.iter().map(|f| f.vertices.clone()).collect();
    loops.push(vec![3, 4, 7, 6]);
    put_points(&mut w, &points);
    put_loops(&mut w, &loops);
    w.keep(at(stream::SOURCE_POINTS, domain::POINT));
    let out = applied(w, &mesh);
    assert!(out.notes.is_empty(), "a new polygon is no loss");
    let out = out.mesh;
    assert_eq!(out.faces[..2], mesh.faces[..2]);
    assert_eq!(out.faces[2].material, "Red", "the input's first material");
    assert_eq!(
        out.attributes.representations,
        [PolygonRepresentation::Subdivs; 3]
    );
    assert_eq!(out.uv_maps["Texture"][..2], mesh.uv_maps["Texture"][..]);
    assert_eq!(out.uv_maps["Texture"][2], [None; 4]);
    assert_eq!(out.attributes.creases, mesh.attributes.creases);
}

#[test]
fn a_reply_can_replace_add_and_drop_maps() {
    let mesh = quads();
    let mut w = Writer::new(BASIS, 1);
    keep_elements(&mut w);
    // UVs changed, a colour map and a morph are new, the weight map and the
    // edge weights aren't mentioned.
    let names = ["Texture", "Paint", "Smile"].map(|n| w.string(n).unwrap());
    w.write_sparse(
        at(stream::MAP_UV, domain::CORNER).named(names[0]),
        (0..8).map(|i| (i != 3).then_some([f64::from(i), 0.5])),
    );
    w.write(
        at(stream::MAP_COLOR, domain::POINT).named(names[1]),
        (0..6).map(|_| [1.0, 0.5, 0.0]),
    );
    w.write_sparse(
        at(stream::MAP_MORPH, domain::POINT)
            .named(names[2])
            .flags(flag::ABSOLUTE),
        (0..6).map(|i| (i == 2).then_some([0.0, 0.0, 1.0])),
    );
    let out = applied(w, &mesh).mesh;
    assert_eq!(out.uv_maps["Texture"][0][3], None);
    assert_eq!(out.uv_maps["Texture"][1][0], Some(DVec2::new(4.0, 0.5)));
    let a = &out.attributes;
    assert_eq!(a.point_colors["Paint"][&5], DVec4::new(1.0, 0.5, 0.0, 1.0));
    assert!(a.rgba_colors.is_empty());
    assert_eq!(a.relative_morphs["Smile"], [(2, DVec3::Z)].into());
    assert!(a.absolute_morphs.contains("Smile"));
    assert!(a.point_weights.is_empty() && a.creases.is_empty());
    assert_eq!(a.vertex_sets, mesh.attributes.vertex_sets);
}

#[test]
fn a_new_mesh_has_nothing_of_the_old_one() {
    let mesh = quads();
    let mut w = Writer::new(0, 1);
    put_points(&mut w, &[DVec3::ZERO, DVec3::X, DVec3::Y]);
    put_loops(&mut w, &[vec![0, 1, 2]]);
    let out = applied(w, &mesh).mesh;
    assert_eq!(out.faces[0].material, "Red");
    assert!(out.uv_maps.is_empty());
    assert_eq!(*out.attributes, crate::MeshAttributes::default());
}

#[test]
fn a_reply_that_does_not_add_up_is_refused() {
    let mesh = quads();
    let kept = || {
        let mut w = Writer::new(BASIS, 1);
        keep_elements(&mut w);
        w
    };

    let mut fewer = keeping(&mesh);
    put_points(&mut fewer, &mesh.vertices[..4]);
    put_loops(&mut fewer, &[vec![0, 1, 2]]);
    fewer.keep(at(stream::SOURCE_POINTS, domain::POINT));
    assert!(refused(fewer, &mesh).contains("source_points"));

    let mut unsaid = keeping(&mesh);
    put_points(&mut unsaid, &mesh.vertices);
    put_loops(&mut unsaid, &[vec![0, 1, 2]]);
    assert!(refused(unsaid, &mesh).contains("source_points"));

    let mut short = Writer::new(BASIS, 1);
    put_points(&mut short, &mesh.vertices[..5]);
    short.keep(at(stream::FACE_OFFSETS, domain::POLYGON));
    short.keep(at(stream::CORNER_POINTS, domain::CORNER));
    assert!(refused(short, &mesh).contains("point 5"));

    let mut not_a_number = Writer::new(BASIS, 1);
    put_points(&mut not_a_number, &[DVec3::NAN]);
    put_loops(&mut not_a_number, &[]);
    assert!(refused(not_a_number, &mesh).contains("finite"));

    let mut no_edge = kept();
    no_edge.write(at(stream::CREASE_EDGES, domain::EDGE), [[0u32, 5]]);
    no_edge.write(at(stream::CREASE_WEIGHTS, domain::EDGE), [[1.0]]);
    assert!(refused(no_edge, &mesh).contains("0 and 5"));

    let mut no_map = kept();
    let name = no_map.string("Other").unwrap();
    no_map.keep(at(stream::MAP_UV, domain::CORNER).named(name));
    assert!(refused(no_map, &mesh).contains("“Other”"));

    let mut wrong_rows = kept();
    let name = wrong_rows.string("Bend").unwrap();
    wrong_rows.write(at(stream::MAP_WEIGHT, domain::POINT).named(name), [[1.0]]);
    assert!(refused(wrong_rows, &mesh).contains("needs 6"));

    let mut unknown = kept();
    unknown.write(at(9999, domain::NONE), [[0u32]]);
    assert!(refused(unknown, &mesh).contains("9999"));

    let mut twice = kept();
    twice.keep(at(stream::POSITIONS, domain::POINT));
    assert!(refused(twice, &mesh).contains("twice"));

    let old = apply(&kept().finish(), &mesh, BASIS + 1).err().unwrap();
    assert!(old.contains("read it again"));
}

#[test]
fn polygons_that_lose_kept_uvs_are_told() {
    let mesh = quads();
    let mut w = keeping(&mesh);
    // The first quad became two triangles and nobody said so.
    put_points(&mut w, &mesh.vertices);
    put_loops(&mut w, &[vec![0, 1, 4], vec![0, 4, 3], vec![1, 2, 5, 4]]);
    w.keep(at(stream::SOURCE_POINTS, domain::POINT));
    let out = applied(w, &mesh);
    assert_eq!(out.notes.len(), 1);
    assert!(out.notes[0].starts_with("2 polygons"));

    let mut w = keeping(&mesh);
    put_points(&mut w, &mesh.vertices);
    put_loops(&mut w, &[vec![0, 1, 4], vec![0, 4, 3], vec![1, 2, 5, 4]]);
    w.keep(at(stream::SOURCE_POINTS, domain::POINT));
    sources(&mut w, stream::SOURCE_POLYGONS, domain::POLYGON, [0, 0, 1]);
    let out = applied(w, &mesh);
    assert!(out.notes.is_empty());
    let uvs = &out.mesh.uv_maps["Texture"];
    assert!(uvs.iter().flatten().all(Option::is_some));
    assert_eq!(uvs[1][1], mesh.uv_maps["Texture"][0][2]);
}
