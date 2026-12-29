//! LXO vertex maps (spec lxo-vmaps-2026-12-22): acceptance cases
//! LXV-CASE-01 and 02 on the spec's test cube. Export is checked by meaning
//! (LXV-04: effective corner values, edge records as unordered pairs, set
//! members), not byte order; import by reading back the spec's own records
//! through both the LXE profile and the format 16/17 reader.
use super::*;
use crate::{Face, MeshCrease};
use glam::{DVec3, DVec4};
use std::collections::{BTreeMap, BTreeSet};

/// The spec's cube in the reference app's (and Operandi's) space. Faces are
/// the spec's file polygons 0..5 with corners in Operandi order, so the
/// writer's LXE-06 reversal gives the spec's file order back.
fn cube() -> Mesh {
    let p = |x: f64, y: f64, z: f64| DVec3::new(x, y, z);
    let face = |v: &[u32]| Face {
        vertices: v.to_vec(),
        uv: None,
        material: Default::default(),
        smooth: false,
        part: None,
        material_label: None,
    };
    Mesh {
        vertices: vec![
            p(-0.5, -0.5, -0.5),
            p(0.5, -0.5, -0.5),
            p(0.5, -0.5, 0.5),
            p(-0.5, -0.5, 0.5),
            p(-0.5, 0.5, -0.5),
            p(0.5, 0.5, -0.5),
            p(0.5, 0.5, 0.5),
            p(-0.5, 0.5, 0.5),
        ],
        faces: vec![
            face(&[0, 1, 2, 3]),
            face(&[0, 4, 5, 1]),
            face(&[1, 5, 6, 2]),
            face(&[2, 6, 7, 3]),
            face(&[3, 7, 4, 0]),
            face(&[4, 7, 6, 5]),
        ]
        .into(),
        ..Default::default()
    }
}

/// LXV-CASE-01's maps, built in Operandi.
fn case_01() -> Mesh {
    let mut m = cube();
    let a = &mut m.attributes;
    a.point_weights.insert(
        "W".into(),
        BTreeMap::from([(1, 0.25), (2, 0.25), (6, -0.5)]),
    );
    a.relative_morphs
        .insert("M".into(), BTreeMap::from([(6, DVec3::new(0., 0.25, 0.))]));
    let green = DVec4::new(0., 1., 0., 1.);
    a.point_colors.insert(
        "C3".into(),
        BTreeMap::from([(0, DVec4::new(1., 0., 0., 1.)), (6, green), (7, green)]),
    );
    let mut corners = vec![vec![None; 4]; 6];
    // Polygon 5 is 4 7 6 5: corners at points 4 and 5.
    corners[5][0] = Some(green);
    corners[5][3] = Some(green);
    a.corner_colors.insert("C3".into(), corners);
    a.point_colors.insert(
        "C4".into(),
        BTreeMap::from([(3, DVec4::new(0., 0., 0., 0.5))]),
    );
    let k = 0.577_35;
    let rows = m
        .faces
        .iter()
        .map(|f| {
            f.vertices
                .iter()
                .map(|&v| Some(m.vertices[v as usize].signum() * k))
                .collect::<Vec<_>>()
                .into()
        })
        .collect();
    let a = &mut m.attributes;
    a.corner_normals.insert("N".into(), rows);
    a.vertex_sets.insert("P".into(), BTreeSet::from([4, 5]));
    a.edge_sets.insert("E".into(), BTreeSet::from([(4, 5)]));
    a.polygon_sets.insert("F".into(), BTreeSet::from([5]));
    a.creases.push(MeshCrease {
        a: 4,
        b: 5,
        weight: 0.5,
    });
    super::super::vmap_storage::put_absolute_morph(
        &mut m,
        "A",
        BTreeMap::from([(7, DVec3::new(-0.4, 0.5, 0.5))]),
    );
    m
}

/// LXV-CASE-02's maps: hard normals, two overlapping polygon sets, an edge
/// set and weight on the +Z side's edge 0-3, Z-only morphs.
fn case_02() -> Mesh {
    let mut m = cube();
    let rows = (0..m.faces.len())
        .map(|f| {
            let n = m.normal(f);
            vec![Some(n); 4].into()
        })
        .collect();
    let a = &mut m.attributes;
    a.corner_normals.insert("N".into(), rows);
    a.relative_morphs
        .insert("M".into(), BTreeMap::from([(6, DVec3::new(0., 0., 0.3))]));
    a.edge_sets.insert("E2".into(), BTreeSet::from([(0, 3)]));
    a.polygon_sets.insert("F".into(), BTreeSet::from([5]));
    a.polygon_sets.insert("G".into(), BTreeSet::from([0, 5]));
    a.creases.push(MeshCrease {
        a: 0,
        b: 3,
        weight: 0.25,
    });
    super::super::vmap_storage::put_absolute_morph(
        &mut m,
        "A",
        BTreeMap::from([(6, DVec3::new(0.5, 0.5, 0.7))]),
    );
    m
}

fn scene_with(mesh: Mesh) -> Scene {
    let mut scene = Scene::default();
    scene.new_mesh().unwrap();
    let item = scene.items.last_mut().unwrap();
    item.name = "Cube".into();
    item.mesh = mesh.into();
    scene
}

fn export(mesh: Mesh) -> (Vec<u8>, Vec<String>) {
    let mut notes = Vec::new();
    let bytes = write(&scene_with(mesh), &mut notes).unwrap();
    (bytes, notes)
}

fn import(bytes: &[u8]) -> crate::lxo::Candidate {
    let mut go = |_: &str| true;
    crate::lxo::parse(bytes, &mut crate::lxo::Control::new(&mut go))
        .and_then(|c| c.strict())
        .unwrap_or_else(|e| panic!("{e}"))
}

/// Top-level chunks of a written file.
fn chunks(bytes: &[u8]) -> Vec<([u8; 4], Vec<u8>)> {
    let mut out = Vec::new();
    let mut at = 12;
    while at < bytes.len() {
        let id: [u8; 4] = bytes[at..at + 4].try_into().unwrap();
        let len = u32::from_be_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
        out.push((id, bytes[at + 8..at + 8 + len].to_vec()));
        at += 8 + len + len % 2;
    }
    out
}

fn form(chunks: &[([u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut body = Bytes::default();
    for (id, payload) in chunks {
        body.chunk(id, &Bytes(payload.clone())).unwrap();
    }
    let mut out = b"FORM".to_vec();
    out.extend_from_slice(&(body.0.len() as u32 + 4).to_be_bytes());
    out.extend_from_slice(b"LXOB");
    out.extend_from_slice(&body.0);
    out
}

/// One decoded map chunk: (chunk, kind, name) and its records as (first
/// index, second index, values).
type Records = Vec<(u32, Option<u32>, Vec<f32>)>;

fn maps(bytes: &[u8]) -> BTreeMap<([u8; 4], [u8; 4], String), Records> {
    let mut out: BTreeMap<_, Records> = BTreeMap::new();
    let mut ignore = |_: &str| true;
    let mut c = crate::lxo::Control::new(&mut ignore);
    for (id, data) in chunks(bytes) {
        if !matches!(&id, b"VMAP" | b"VMAD" | b"VMED") {
            continue;
        }
        let mut r = crate::lxo::wire::Reader::new(&data, 0);
        let kind = r.id().unwrap();
        let dim = r.u16().unwrap();
        let name = r.string(&mut c).unwrap();
        let records = out.entry((id, kind, name)).or_default();
        while !r.done() {
            let a = r.vx().unwrap();
            let b = (&id != b"VMAP").then(|| r.vx().unwrap());
            let v = (0..dim).map(|_| r.f32().unwrap() as f32).collect();
            records.push((a, b, v));
        }
    }
    out
}

/// LXV-04: each file corner's value (VMAD record, else the point's VMAP
/// record) for one map, by (file polygon, point).
fn corner_values(bytes: &[u8], kind: &[u8; 4], name: &str) -> BTreeMap<(u32, u32), Vec<f32>> {
    let m = maps(bytes);
    let key = |id: &[u8; 4]| (*id, *kind, name.to_owned());
    let points: BTreeMap<u32, Vec<f32>> = (m.get(&key(b"VMAP")).into_iter().flatten())
        .map(|(a, _, v)| (*a, v.clone()))
        .collect();
    let corners: BTreeMap<(u32, u32), Vec<f32>> = (m.get(&key(b"VMAD")).into_iter().flatten())
        .map(|(a, b, v)| ((b.unwrap(), *a), v.clone()))
        .collect();
    let mut out = BTreeMap::new();
    for (f, face) in cube().faces.iter().enumerate() {
        for &v in &face.vertices {
            let value = corners.get(&(f as u32, v)).or_else(|| points.get(&v));
            if let Some(value) = value {
                out.insert((f as u32, v), value.clone());
            }
        }
    }
    out
}

fn point_records(bytes: &[u8], kind: &[u8; 4], name: &str) -> BTreeMap<u32, Vec<f32>> {
    maps(bytes)
        .get(&(*b"VMAP", *kind, name.to_owned()))
        .unwrap_or_else(|| panic!("no VMAP {} {name}", String::from_utf8_lossy(kind)))
        .iter()
        .map(|(a, _, v)| (*a, v.clone()))
        .collect()
}

fn edge_records(bytes: &[u8], kind: &[u8; 4], name: &str) -> BTreeMap<(u32, u32), Vec<f32>> {
    maps(bytes)
        .get(&(*b"VMED", *kind, name.to_owned()))
        .unwrap()
        .iter()
        .map(|(a, b, v)| {
            let b = b.unwrap();
            (((*a).min(b), (*a).max(b)), v.clone())
        })
        .collect()
}

/// PTAG PICK tags by file polygon, resolved through TAGS.
fn polygon_tags(bytes: &[u8]) -> BTreeMap<u32, String> {
    let all = chunks(bytes);
    let mut ignore = |_: &str| true;
    let mut c = crate::lxo::Control::new(&mut ignore);
    let tags: Vec<String> = all
        .iter()
        .find(|(id, _)| id == b"TAGS")
        .map(|(_, d)| {
            let mut r = crate::lxo::wire::Reader::new(d, 0);
            let mut out = Vec::new();
            while !r.done() {
                out.push(r.string(&mut c).unwrap());
            }
            out
        })
        .unwrap_or_default();
    let mut out = BTreeMap::new();
    for (_, d) in all
        .iter()
        .filter(|(id, d)| id == b"PTAG" && &d[..4] == b"PICK")
    {
        let mut r = crate::lxo::wire::Reader::new(&d[4..], 0);
        while !r.done() {
            let f = r.vx().unwrap();
            out.insert(f, tags[r.u16().unwrap() as usize].clone());
        }
    }
    out
}

fn near(a: &[f32], b: &[f32]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-4)
}

fn assert_values<K: Ord + std::fmt::Debug>(got: &BTreeMap<K, Vec<f32>>, want: &[(K, Vec<f32>)]) {
    assert_eq!(got.len(), want.len(), "{got:?}");
    for (k, v) in want {
        assert!(near(&got[k], v), "{k:?}: {:?} vs {v:?}", got[k]);
    }
}

#[test]
fn lxv_case_01_every_kind_is_written_with_the_measured_values() {
    let (bytes, notes) = export(case_01());
    // LXV-20: no blanket note any more.
    assert!(
        notes.iter().all(|n| !n.contains("not exported")),
        "{notes:?}"
    );
    assert_values(
        &point_records(&bytes, b"WGHT", "W"),
        &[(1, vec![0.25]), (2, vec![0.25]), (6, vec![-0.5])],
    );
    // LXV-11: morph Z negated (0 written as -0).
    assert_values(
        &point_records(&bytes, b"MORF", "M"),
        &[(6, vec![0., 0.25, 0.])],
    );
    assert_values(
        &point_records(&bytes, b"SPOT", "A"),
        &[(7, vec![-0.4, 0.5, -0.5])],
    );
    // RGB with no alpha; polygon 5's corners at 4 and 5 are green, the
    // other corners of 4 and 5 have none, so they can't be in the VMAP.
    let c3 = corner_values(&bytes, b"RGB ", "C3");
    assert!(near(&c3[&(5, 4)], &[0., 1., 0.]) && near(&c3[&(5, 5)], &[0., 1., 0.]));
    assert!(near(&c3[&(0, 0)], &[1., 0., 0.]) && near(&c3[&(3, 6)], &[0., 1., 0.]));
    assert!(
        !c3.contains_key(&(1, 4)) && !c3.contains_key(&(0, 1)),
        "{c3:?}"
    );
    assert_values(
        &point_records(&bytes, b"RGBA", "C4"),
        &[(3, vec![0., 0., 0., 0.5])],
    );
    // LXV-10: normals as stored, Z not negated.
    let n = corner_values(&bytes, b"NORM", "N");
    assert_eq!(n.len(), 24);
    assert!(near(&n[&(3, 6)], &[0.57735, 0.57735, 0.57735]));
    assert!(near(&n[&(0, 0)], &[-0.57735, -0.57735, -0.57735]));
    assert_values(
        &point_records(&bytes, b"PICK", "P"),
        &[(4, vec![]), (5, vec![])],
    );
    // EPCK: an empty VMAP declares the set, VMED holds the edge.
    assert!(point_records(&bytes, b"EPCK", "E").is_empty());
    assert_values(&edge_records(&bytes, b"EPCK", "E"), &[((4, 5), vec![])]);
    assert_values(
        &edge_records(&bytes, b"SUBV", "Subdivision"),
        &[((4, 5), vec![0.5])],
    );
    assert_eq!(polygon_tags(&bytes), BTreeMap::from([(5, "F".to_owned())]));
    // LXV-02, LXV-16: no VMPA, no B-spline map.
    let ids: Vec<[u8; 4]> = chunks(&bytes).iter().map(|c| c.0).collect();
    assert!(!ids.contains(b"VMPA"));
    assert!(!maps(&bytes).keys().any(|k| &k.1 == b"BSPL"));
}

#[test]
fn lxv_case_02_hard_normals_and_joined_polygon_set_tags() {
    let (bytes, _) = export(case_02());
    // Each corner holds its polygon's face normal; +Z side (polygon 3) is
    // (0, 0, 1) in the file (LXV-10).
    let n = corner_values(&bytes, b"NORM", "N");
    assert_eq!(n.len(), 24);
    for v in [2, 3, 7, 6] {
        assert!(near(&n[&(3, v)], &[0., 0., 1.]), "{v}: {:?}", n[&(3, v)]);
    }
    assert!(near(&n[&(0, 0)], &[0., -1., 0.]));
    assert_values(
        &point_records(&bytes, b"MORF", "M"),
        &[(6, vec![0., 0., -0.3])],
    );
    assert_values(
        &point_records(&bytes, b"SPOT", "A"),
        &[(6, vec![0.5, 0.5, -0.7])],
    );
    assert_values(&edge_records(&bytes, b"EPCK", "E2"), &[((0, 3), vec![])]);
    assert_values(
        &edge_records(&bytes, b"SUBV", "Subdivision"),
        &[((0, 3), vec![0.25])],
    );
    // LXV-12: a polygon in F and G is tagged "F;G".
    assert_eq!(
        polygon_tags(&bytes),
        BTreeMap::from([(0, "G".to_owned()), (5, "F;G".to_owned())])
    );
}

/// The parts of a mesh's attributes the LXO maps carry.
fn carried(m: &Mesh) -> String {
    let a = &m.attributes;
    let normals: BTreeMap<_, _> = (a.corner_normals.iter())
        .map(|(k, rows)| (k, crate::normal_rows_to_options(rows)))
        .collect();
    let round = |x: f64| (x * 1e5).round() / 1e5;
    let text = format!(
        "{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}",
        a.point_weights,
        a.corner_weights,
        a.point_colors,
        a.corner_colors,
        normals,
        a.relative_morphs,
        super::super::vmap_storage::absolute_morph(m, "A"),
        a.vertex_sets,
        a.edge_sets,
        a.polygon_sets,
        a.creases,
    );
    // Values went through single precision.
    let mut out = String::new();
    let mut num = String::new();
    for ch in text.chars().chain([' ']) {
        if ch.is_ascii_digit() || ch == '.' || (ch == '-' && num.is_empty()) || ch == 'e' {
            num.push(ch);
            continue;
        }
        if !num.is_empty() {
            match num.parse::<f64>() {
                Ok(x) if num.contains('.') => out += &format!("{}", round(x)),
                _ => out += &num,
            }
            num.clear();
        }
        out.push(ch);
    }
    out
}

/// LXV-30: export then import gives the maps back, through the LXE profile
/// and, with the header no longer Operandi's, the format 16/17 reader.
#[test]
fn lxv_30_both_cases_round_trip_through_both_readers() {
    for mesh in [case_01(), case_02()] {
        let want = carried(&mesh);
        let (bytes, _) = export(mesh);
        let lxe = import(&bytes);
        assert!(lxe.report.producer.contains("export profile"));
        assert_eq!(carried(&lxe.scene.items[0].mesh), want);
        // APPV 17.4000 is outside the LXE profile (LXE-IMP-01).
        let mut all = chunks(&bytes);
        let appv = all.iter_mut().find(|c| &c.0 == b"APPV").unwrap();
        appv.1[4..8].copy_from_slice(&4000u32.to_be_bytes());
        let modo = import(&form(&all));
        assert!(!modo.report.producer.contains("export profile"));
        assert_eq!(carried(&modo.scene.items[0].mesh), want);
    }
}

/// The reference app's own layout for LXV-CASE-01 (its VMAP/VMAD split,
/// VMPA before each VMAP, an empty B-spline map) reads the same.
#[test]
fn lxv_case_01_reference_records_import() {
    let (bare, _) = export(cube());
    let mut all = chunks(&bare);
    let pols = all.iter().position(|c| &c.0 == b"POLS").unwrap();
    let rec = |kind: &[u8; 4], dim: u16, name: &str, rows: &[(u32, Option<u32>, &[f32])]| {
        let mut p = Bytes::default();
        p.id(kind);
        p.u16(dim);
        p.s0(name);
        for (a, b, v) in rows {
            p.vx(*a);
            if let Some(b) = b {
                p.vx(*b);
            }
            v.iter().for_each(|x| p.f32(f64::from(*x)));
        }
        p.0
    };
    let vmpa = || (*b"VMPA", vec![0, 0, 0, 1, 0, 0, 0, 6]);
    let k = 0.5774f32;
    let normal = |v: u32| -> Vec<f32> {
        let x = if matches!(v, 1 | 2 | 5 | 6) { k } else { -k };
        let y = if v >= 4 { k } else { -k };
        let z = if matches!(v, 2 | 3 | 6 | 7) { k } else { -k };
        vec![x, y, z]
    };
    let normals: Vec<(u32, Vec<f32>)> = (0..8).map(|v| (v, normal(v))).collect();
    let normal_rows: Vec<(u32, Option<u32>, &[f32])> = normals
        .iter()
        .map(|(v, n)| (*v, None, n.as_slice()))
        .collect();
    let before = vec![
        vmpa(),
        (
            *b"VMAP",
            rec(
                b"WGHT",
                1,
                "W",
                &[(1, None, &[0.25]), (2, None, &[0.25]), (6, None, &[-0.5])],
            ),
        ),
        vmpa(),
        (
            *b"VMAP",
            rec(b"MORF", 3, "M", &[(6, None, &[0., 0.25, -0.])]),
        ),
        vmpa(),
        (
            *b"VMAP",
            rec(b"SPOT", 3, "A", &[(7, None, &[-0.4, 0.5, -0.5])]),
        ),
        vmpa(),
        (
            *b"VMAP",
            rec(
                b"RGB ",
                3,
                "C3",
                &[
                    (0, None, &[1., 0., 0.]),
                    (6, None, &[0., 1., 0.]),
                    (7, None, &[0., 1., 0.]),
                ],
            ),
        ),
        vmpa(),
        (
            *b"VMAP",
            rec(b"RGBA", 4, "C4", &[(3, None, &[0., 0., 0., 0.5])]),
        ),
        vmpa(),
        (*b"VMAP", rec(b"NORM", 3, "N", &normal_rows)),
        vmpa(),
        (
            *b"VMAP",
            rec(b"PICK", 0, "P", &[(4, None, &[]), (5, None, &[])]),
        ),
        vmpa(),
        (*b"VMAP", rec(b"EPCK", 0, "E", &[])),
        vmpa(),
        (*b"VMAP", rec(b"BSPL", 1, "B-Spline", &[])),
    ];
    let after = vec![
        (
            *b"VMAD",
            rec(
                b"RGB ",
                3,
                "C3",
                &[(4, Some(5), &[0., 1., 0.]), (5, Some(5), &[0., 1., 0.])],
            ),
        ),
        (*b"PTAG", {
            let mut p = b"PICK".to_vec();
            p.extend_from_slice(&[0, 5, 0, 0]);
            p
        }),
        (
            *b"VMED",
            rec(b"SUBV", 1, "Subdivision", &[(4, Some(5), &[0.5])]),
        ),
        (*b"VMED", rec(b"EPCK", 0, "E", &[(4, Some(5), &[])])),
    ];
    for (i, c) in after.into_iter().enumerate() {
        all.insert(pols + 1 + i, c);
    }
    for (i, c) in before.into_iter().enumerate() {
        all.insert(pols + i, c);
    }
    // TAGS: "F" (the reference also writes it).
    all.insert(4, (*b"TAGS", b"F\0".to_vec()));
    // Not the LXE profile (VMPA, BSPL): the format 16/17 reader.
    let c = import(&form(&all));
    let m = &c.scene.items[0].mesh;
    let mut want = case_01();
    // The reference's normals are rounded to four places.
    want.attributes.corner_normals = m.attributes.corner_normals.clone();
    assert_eq!(carried(m), carried(&want));
    let n = &m.attributes.corner_normals["N"];
    // Polygon 3 is 2 6 7 3: corner 1 is point 6.
    assert!((n[3][1].get().unwrap() - DVec3::splat(0.5774)).length() < 1e-6);
}

#[test]
fn kinds_lxo_cannot_hold_are_named_in_the_notes() {
    let mut m = cube();
    let a = &mut m.attributes;
    a.typed_maps.insert(
        "Tangents".into(),
        crate::TypedMap {
            kind: "vector3".into(),
            dimension: 3,
            zero_default: false,
            points: BTreeMap::from([(0, vec![1., 0., 0.])]),
            corners: Vec::new(),
        },
    );
    a.polygon_sets.insert("A;B".into(), BTreeSet::from([0]));
    let (bytes, notes) = export(m);
    assert!(notes.iter().any(|n| n.contains("'Tangents'")), "{notes:?}");
    assert!(
        notes
            .iter()
            .any(|n| n.contains("'A;B' will reopen as the sets 'A', 'B'")),
        "{notes:?}"
    );
    // LXV-12: written as is, so the polygon keeps its set.
    assert_eq!(
        polygon_tags(&bytes),
        BTreeMap::from([(0, "A;B".to_owned())])
    );
}

/// KC-68: the Hard Edge map is written as `HARD`, not as a selection set,
/// and comes back through both readers.
#[test]
fn hard_edges_are_a_hard_map_and_round_trip() {
    use crate::hard_edge_map::{hard_edges, set_hard_edges};
    let mut mesh = cube();
    let want = BTreeSet::from([(0, 3), (4, 5)]);
    set_hard_edges(&mut mesh, want.clone());
    let (bytes, _) = export(mesh);
    assert!(point_records(&bytes, b"HARD", "Hard Edge").is_empty());
    assert_values(
        &edge_records(&bytes, b"HARD", "Hard Edge"),
        &[((0, 3), vec![]), ((4, 5), vec![])],
    );
    assert!(!maps(&bytes).keys().any(|k| &k.1 == b"EPCK"));
    let mut all = chunks(&bytes);
    let appv = all.iter_mut().find(|c| &c.0 == b"APPV").unwrap();
    appv.1[4..8].copy_from_slice(&4000u32.to_be_bytes());
    for file in [bytes, form(&all)] {
        let read = import(&file);
        assert_eq!(hard_edges(&read.scene.items[0].mesh), Some(&want));
    }
}

/// LXV-14 case 03: a 0.4 vertex SubD weight on point 6 and a 0.25 edge
/// weight on edge (0, 3) of the cube.
fn case_03() -> Mesh {
    let mut m = cube();
    m.attributes.vertex_weights.insert(6, 0.4);
    m.attributes.creases.push(MeshCrease {
        a: 0,
        b: 3,
        weight: 0.25,
    });
    m
}

/// LXV-14: a vertex SubD weight is written as a record from the point to
/// itself, next to the edge weights in the `Subdivision` map.
#[test]
fn lxv_14_vertex_subdivision_weights_are_written_as_self_records() {
    let (bytes, notes) = export(case_03());
    assert!(notes.is_empty(), "{notes:?}");
    assert_values(
        &edge_records(&bytes, b"SUBV", "Subdivision"),
        &[((0, 3), vec![0.25]), ((6, 6), vec![0.4])],
    );
}

/// LXV-14: on reading, a record from a point to itself is that point's
/// vertex SubD weight, not an edge, in both readers; zero is no weight.
#[test]
fn lxv_14_vertex_subdivision_weights_import_as_vertex_weights() {
    let (bare, _) = export(cube());
    let mut all = chunks(&bare);
    let pols = all.iter().position(|c| &c.0 == b"POLS").unwrap();
    let mut p = Bytes::default();
    p.id(b"SUBV");
    p.u16(1);
    p.s0("Subdivision");
    for (a, b, w) in [(6u32, 6u32, 0.4), (0, 3, 0.25), (2, 2, 0.)] {
        p.vx(a);
        p.vx(b);
        p.f32(w);
    }
    all.insert(pols + 1, (*b"VMED", p.0));
    for header in [false, true] {
        if header {
            let appv = all.iter_mut().find(|c| &c.0 == b"APPV").unwrap();
            appv.1[4..8].copy_from_slice(&4000u32.to_be_bytes());
        }
        let c = import(&form(&all));
        let m = &c.scene.items[0].mesh;
        assert_eq!(m.attributes.creases.len(), 1);
        assert_eq!(
            (m.attributes.creases[0].a, m.attributes.creases[0].b),
            (0, 3)
        );
        let weights: Vec<(u32, f32)> = (m.attributes.vertex_weights.iter())
            .map(|(&v, &w)| (v, w as f32))
            .collect();
        assert_eq!(weights, vec![(6, 0.4)]);
        let notes = &c.report.notes;
        assert!(
            !notes.iter().any(|n| n.contains("subdivision")),
            "{notes:?}"
        );
    }
}

/// LXV-30: vertex SubD weights survive export and import.
#[test]
fn lxv_30_vertex_subdivision_weights_round_trip() {
    let (bytes, _) = export(case_03());
    let c = import(&bytes);
    let m = &c.scene.items[0].mesh;
    assert_eq!(m.attributes.vertex_weights.len(), 1);
    assert!((m.attributes.vertex_weights[&6] - 0.4).abs() < 1e-6);
    assert_eq!(m.attributes.creases.len(), 1);
}

/// LXV-06/07: an absolute morph comes back as an absolute morph map
/// (MRF-01 storage) and a relative one as relative, through both readers.
#[test]
fn lxv_30_morph_kinds_survive_the_round_trip() {
    use crate::scene_items::morph_maps::{MorphKind, kind_of};
    let (bytes, _) = export(case_02());
    let mut all = chunks(&bytes);
    for header in [false, true] {
        if header {
            let appv = all.iter_mut().find(|c| &c.0 == b"APPV").unwrap();
            appv.1[4..8].copy_from_slice(&4000u32.to_be_bytes());
        }
        let c = import(&form(&all));
        let m = &c.scene.items[0].mesh;
        assert_eq!(kind_of(m, "A"), Some(MorphKind::Absolute));
        assert_eq!(kind_of(m, "M"), Some(MorphKind::Relative));
        let a = m.attributes.relative_morphs["A"][&6];
        assert!(a.distance(DVec3::new(0.5, 0.5, 0.7)) < 1e-6, "{a}");
        assert!(m.attributes.typed_maps.is_empty());
    }
}

/// LXV-00: writes the three cases' exports for research to open in the
/// reference app. Run with `LXV_EXPORT_DIR=<folder> cargo test -- --ignored
/// write_research_files`.
#[test]
#[ignore = "writes files for a hand check"]
fn write_research_files() {
    let dir = std::path::PathBuf::from(std::env::var("LXV_EXPORT_DIR").unwrap());
    for (file, mesh) in [
        ("lxv-case-01.lxo", case_01()),
        ("lxv-case-02.lxo", case_02()),
        ("lxv-case-03.lxo", case_03()),
    ] {
        let (bytes, notes) = export(mesh);
        assert!(notes.is_empty(), "{notes:?}");
        std::fs::write(dir.join(file), bytes).unwrap();
    }
}
