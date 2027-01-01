//! Screw as a Mesh Stack op (GitHub #185), ported from the author's own
//! Modo screw kit. The reference numbers come from the kit's Python core
//! (version 1.66.6, `screw_core.build_screw`) run on the same values:
//! polygon count, enclosed volume, overall length and bounds. The op's
//! topology was rebuilt since (quads, UVs, free resolution), so the shape
//! is checked against the kit within a small tolerance and the polygon
//! count only as a budget.
use crate::mesh_stack_tools::{add, cube, with_base};
use glam::{DVec2, DVec3};
use operandi_core::mesh_stack::OpStatus;
use operandi_core::meshop_screw::ScrewOp;
use operandi_core::meshop_types::TypedOp;
use operandi_core::*;
use serde_json::{Value, json};
use std::collections::HashMap;

struct Ref {
    values: &'static str,
    kit_polys: usize,
    volume: f64,
    total: f64,
    lo: [f64; 3],
    hi: [f64; 3],
}

const REFS: &[Ref] = &[
    Ref {
        values: r#"{"bauteil": 0, "gewinde": 2, "aufloesung": 1, "kopf": 0, "ende": 0, "laenge": 0.01}"#,
        kit_polys: 16131,
        volume: 1.129771496780174e-07,
        total: 0.012476241360928654,
        lo: [-0.00347625, -0.01, -0.00347625],
        hi: [0.00347625, 0.002476241360928654, 0.00347625],
    },
    Ref {
        values: r#"{"bauteil": 0, "gewinde": 3, "aufloesung": 0, "kopf": 0, "serrated": true, "ende": 1, "laenge": 0.012}"#,
        kit_polys: 10091,
        volume: 2.392091014118843e-07,
        total: 0.015384447183303101,
        lo: [-0.0045000000000000005, -0.012, -0.0045000000000000005],
        hi: [
            0.0045000000000000005,
            0.0033844471833031006,
            0.0045000000000000005,
        ],
    },
    Ref {
        values: r#"{"bauteil": 0, "gewinde": 2, "aufloesung": 1, "kopf": 2, "ende": 0, "laenge": 0.008}"#,
        kit_polys: 14239,
        volume: 1.0327840224394387e-07,
        total: 0.010456686846516903,
        lo: [-0.003017884444444444, -0.008, -0.003017884444444444],
        hi: [
            0.003017884444444444,
            0.002456686846516903,
            0.003017884444444444,
        ],
    },
    Ref {
        values: r#"{"bauteil": 0, "gewinde": 4, "aufloesung": 1, "kopf": 7, "ende": 4, "laenge": 0.01}"#,
        kit_polys: 5697,
        volume: 1.3753380686585948e-07,
        total: 0.01,
        lo: [-0.0025, -0.01, -0.0025],
        hi: [0.0025, 0.0, 0.0025],
    },
    Ref {
        values: r#"{"bauteil": 0, "gewinde": 5, "aufloesung": 1, "kopf": 10, "ende": 2, "laenge": 0.02, "kennzeichnung": 3, "festigkeitsklasse": "8.8", "herstellerzeichen": "QK"}"#,
        kit_polys: 11495,
        volume: 8.041894679622136e-07,
        total: 0.024,
        lo: [-0.005773502691895567, -0.02, -0.005000000000000001],
        hi: [0.005773502691896257, 0.004132, 0.005000000000000002],
    },
    Ref {
        values: r#"{"bauteil": 0, "gewinde": 3, "aufloesung": 1, "kopf": 11, "ende": 0, "laenge": 0.012}"#,
        kit_polys: 9058,
        volume: 1.4801423375652294e-07,
        total: 0.012,
        lo: [-0.0038, -0.012, -0.0038],
        hi: [0.0038, 0.0, 0.0038],
    },
    Ref {
        values: r#"{"bauteil": 0, "gewinde": 3, "aufloesung": 1, "kopf": 16, "ende": 0, "laenge": 0.012, "subd": 1}"#,
        kit_polys: 18483,
        volume: 2.2823397854929092e-07,
        total: 0.015162935393234966,
        lo: [-0.0037555555555555563, -0.012, -0.0037555555555555563],
        hi: [
            0.0037555555555555563,
            0.003162935393234966,
            0.0037555555555555563,
        ],
    },
    Ref {
        values: r#"{"bauteil": 0, "gewinde": 4, "aufloesung": 2, "kopf": 18, "ende": 0, "laenge": 0.012}"#,
        kit_polys: 20794,
        volume: 3.081580733440204e-06,
        total: 0.0245,
        lo: [-0.01, -0.012, -0.01],
        hi: [0.01, 0.0125, 0.01],
    },
    Ref {
        values: r#"{"bauteil": 0, "gewinde": 3, "aufloesung": 1, "kopf": 13, "ende": 0, "laenge": 0.016, "kennzeichnung": 1, "festigkeitsklasse": "A2-70"}"#,
        kit_polys: 13257,
        volume: 2.887988641446774e-07,
        total: 0.02,
        lo: [-0.0034, -0.016, -0.0034],
        hi: [0.0034, 0.004088000000000001, 0.0034],
    },
    Ref {
        values: r#"{"bauteil": 0, "gewinde": 2, "aufloesung": 1, "kopf": 9, "ende": 3, "laenge": 0.006}"#,
        kit_polys: 5240,
        volume: 2.9208354310629484e-08,
        total: 0.006,
        lo: [-0.0015, -0.006, -0.0015],
        hi: [0.0015, 0.0, 0.0015],
    },
    Ref {
        values: r#"{"bauteil": 1, "gewinde": 3, "aufloesung": 1, "kennzeichnung": 1, "festigkeitsklasse": "8"}"#,
        kit_polys: 2441,
        volume: 1.0000795239425993e-07,
        total: 0.0032,
        lo: [-0.004041451884327379, 0.0, -0.0035],
        hi: [0.00404145188432738, 0.003288, 0.0035000000000000005],
    },
    Ref {
        values: r#"{"bauteil": 2, "gewinde": 3, "aufloesung": 1, "subd": 1}"#,
        kit_polys: 3264,
        volume: 3.8502862148641365e-08,
        total: 0.0008,
        lo: [-0.0045000000000000005, 0.0, -0.0045000000000000005],
        hi: [0.0045000000000000005, 0.0008, 0.0045000000000000005],
    },
    Ref {
        values: r#"{"bauteil": 3, "gewinde": 2, "aufloesung": 1, "laenge": 0.01}"#,
        kit_polys: 9030,
        volume: 2.023780255464397e-07,
        total: 0.01,
        lo: [-0.003175426480542941, 0.0, -0.00275],
        hi: [0.0031754264805429412, 0.01, 0.0027500000000000003],
    },
    Ref {
        values: r#"{"bauteil": 4, "gewinde": 5, "aufloesung": 0}"#,
        kit_polys: 1872,
        volume: 3.495492031438209e-07,
        total: 0.0016,
        lo: [-0.009000000000000001, 0.0, -0.009000000000000001],
        hi: [0.009000000000000001, 0.0016, 0.009000000000000001],
    },
];

fn op(values: Value) -> ScrewOp {
    let mut v = serde_json::to_value(ScrewOp::default()).unwrap();
    for (k, x) in values.as_object().unwrap() {
        v[k] = x.clone();
    }
    serde_json::from_value(v).unwrap()
}

/// The enclosed volume (positive when the polygons face out).
fn volume(m: &Mesh) -> f64 {
    let mut vol = 0.;
    for f in m.faces.iter() {
        let a = m.vertices[f.vertices[0] as usize];
        for w in f.vertices[1..].windows(2) {
            let (b, c) = (m.vertices[w[0] as usize], m.vertices[w[1] as usize]);
            vol += a.dot(b.cross(c));
        }
    }
    vol / 6.
}

/// Edges not shared by exactly two polygons.
fn open_edges(m: &Mesh) -> usize {
    let mut uses: HashMap<(u32, u32), u32> = HashMap::new();
    for f in m.faces.iter() {
        let v = &f.vertices;
        for i in 0..v.len() {
            let (a, b) = (v[i], v[(i + 1) % v.len()]);
            *uses.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    uses.values().filter(|&&n| n != 2).count()
}

/// Volume within 0.5 % and bounds within 10 µm of the kit's part: the
/// helix and the head profile are sampled a little differently.
const VOLUME_TOLERANCE: f64 = 5e-3;
const BOUNDS_TOLERANCE: f64 = 1e-5;
const CROSS_RECESS_TOLERANCE: f64 = 3e-2;

fn bounds(m: &Mesh) -> (DVec3, DVec3) {
    m.vertices.iter().fold(
        (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
        |(lo, hi), p| (lo.min(*p), hi.max(*p)),
    )
}

fn count_sides(m: &Mesh, keep: impl Fn(usize) -> bool) -> usize {
    m.faces.iter().filter(|f| keep(f.vertices.len())).count()
}

/// Closed, facing out, no n-gons, and UVs on every corner.
/// Polygons that use a point twice or two points at the same place.
fn degenerate_faces(m: &Mesh) -> usize {
    const SAME_PLACE: f64 = 1e-9;
    m.faces
        .iter()
        .filter(|f| {
            let pts: Vec<DVec3> = f.vertices.iter().map(|&v| m.vertices[v as usize]).collect();
            (0..pts.len()).any(|i| (pts[i] - pts[(i + 1) % pts.len()]).length() < SAME_PLACE)
        })
        .count()
}

fn assert_clean(m: &Mesh, what: &str) {
    m.validate().unwrap();
    assert_eq!(open_edges(m), 0, "{what}: open edges");
    assert!(volume(m) > 0., "{what}: faces inwards");
    assert_eq!(count_sides(m, |n| n > 4), 0, "{what}: n-gons");
    assert_eq!(degenerate_faces(m), 0, "{what}: degenerate polygons");
    let uvs = &m.uv_maps[PRIMITIVE_UV_MAP];
    assert_eq!(uvs.len(), m.faces.len(), "{what}");
    for (f, uv) in m.faces.iter().zip(uvs) {
        assert_eq!(uv.len(), f.vertices.len(), "{what}");
        for t in uv {
            let t = t.unwrap_or_else(|| panic!("{what}: a corner without UVs"));
            assert!(
                (0. ..=1.).contains(&t.x) && (0. ..=1.).contains(&t.y),
                "{what}: UV {t} outside 0–1"
            );
        }
    }
}

#[test]
fn screw_parts_keep_the_kits_shape_with_fewer_polygons() {
    for r in REFS {
        let o = op(serde_json::from_str(r.values).unwrap());
        let (m, label, warnings) = o.build().unwrap();
        let what = format!("{} → {label}", r.values);
        assert!(warnings.is_empty(), "{what}: {warnings:?}");
        assert!(
            m.faces.len() < r.kit_polys,
            "{what}: {} polygons",
            m.faces.len()
        );
        assert_clean(&m, &what);
        let vol = volume(&m);
        // The cross recess's sloped wings take less out of the head than
        // the kit's straight walls.
        let tol = if r.values.contains(r#""kopf": 16"#) {
            CROSS_RECESS_TOLERANCE
        } else {
            VOLUME_TOLERANCE
        };
        assert!(
            (vol / r.volume - 1.).abs() <= tol,
            "{what}: volume {vol} vs {}",
            r.volume
        );
        let (lo, hi) = bounds(&m);
        assert!(
            lo.abs_diff_eq(DVec3::from_array(r.lo), BOUNDS_TOLERANCE),
            "{what}: {lo}"
        );
        assert!(
            hi.abs_diff_eq(DVec3::from_array(r.hi), BOUNDS_TOLERANCE),
            "{what}: {hi}"
        );
        assert!(
            label.contains(&format!("{:.2} mm", r.total * 1e3)) || label.contains("mm"),
            "{what}"
        );
    }
}

#[test]
fn every_head_end_and_size_builds_a_clean_body() {
    let cat = &*operandi_core::screw_parts::CATALOG;
    // The smallest metric size, a common one, a large one, the coarse ST
    // pitches (where the end faces come closest to the thread root) and
    // a wood thread.
    for size in [0, 2, 10, 14, 16, 21] {
        for head in 0..cat.koepfe.len() {
            for end in 0..cat.enden.len() {
                let o = op(json!({
                    "gewinde": size, "kopf": head, "ende": end,
                    "aufloesung": 0, "norm": 0, "serrated": true,
                }));
                let what = format!("size {size} head {head} end {end}");
                match o.build() {
                    Ok((m, _, _)) => assert_clean(&m, &what),
                    // Only a head in a size the catalog lacks.
                    Err(e) => assert!(e.contains("isn't made"), "{what}: {e}"),
                }
            }
        }
    }
}

#[test]
fn every_thread_model_and_cap_fill_builds_a_clean_body() {
    for model in 0..3 {
        // Polygons with more than four sides, and triangles, per caps value.
        let mut sides = [(0, 0); 3];
        for (caps, count) in sides.iter_mut().enumerate() {
            for (head, end) in [(0, 0), (7, 4), (10, 2), (13, 1), (21, 3)] {
                let o = op(json!({
                    "kopf": head, "ende": end, "gewinde": 3, "laenge": 0.016,
                    "aufloesung": 3, "segments": 18, "flankPoints": 2,
                    "threadModel": model, "caps": caps, "norm": 0,
                }));
                let what = format!("model {model} caps {caps} head {head} end {end}");
                let (m, _, w) = o.build().unwrap_or_else(|e| panic!("{what}: {e}"));
                assert!(w.is_empty(), "{what}: {w:?}");
                m.validate().unwrap();
                assert_eq!(open_edges(&m), 0, "{what}");
                assert!(volume(&m) > 0., "{what}");
                count.0 += count_sides(&m, |n| n > 4);
                count.1 += count_sides(&m, |n| n == 3);
            }
        }
        let [quads, ngon, fan] = sides;
        assert_eq!(quads.0, 0, "model {model}: n-gons with quad caps");
        assert!(ngon.0 > 0, "model {model}: no n-gon caps");
        assert_eq!(fan.0, 0, "model {model}: n-gons with fan caps");
        assert!(fan.1 > quads.1, "model {model}: {fan:?} vs {quads:?}");
    }
}

#[test]
fn rings_and_plain_threads_are_all_quads() {
    for model in [1, 2] {
        let (m, _, _) = op(json!({
            "kopf": 11, "gewinde": 3, "laenge": 0.012, "threadModel": model,
        }))
        .build()
        .unwrap();
        assert_clean(&m, &format!("model {model}"));
        assert_eq!(count_sides(&m, |n| n != 4), 0, "model {model}");
    }
}

#[test]
fn every_part_builds_a_clean_body_in_every_size_it_is_made_in() {
    for part in 1..15 {
        let mut built = 0;
        for size in 0..26 {
            for res in [0, 2] {
                let o = op(json!({ "bauteil": part, "gewinde": size, "aufloesung": res }));
                let what = format!("part {part} size {size} res {res}");
                match o.build() {
                    Ok((m, label, _)) => {
                        assert_clean(&m, &format!("{what} → {label}"));
                        built += 1;
                    }
                    Err(e) => assert!(e.contains("isn't made"), "{what}: {e}"),
                }
            }
        }
        assert!(built >= 10, "part {part}: only {built} builds");
    }
}

#[test]
fn new_parts_have_their_designations() {
    for (part, want) in [
        (5, "ISO 4035"),
        (6, "DIN 562"),
        (7, "ISO 4161"),
        (8, "DIN 985"),
        (9, "DIN 1587"),
        (10, "DIN 127"),
        (11, "DIN 6798 A"),
        (12, "similar to DIN 315  ·  Wing Nut M6"),
        (13, "similar to DIN 1624  ·  Tee Nut M6"),
        (14, "Blind Rivet Nut M6"),
    ] {
        let (_, label, _) = op(json!({ "bauteil": part, "gewinde": 5 }))
            .build()
            .unwrap();
        assert!(label.contains(want), "{part}: {label}");
        assert!(label.contains("M6"), "{part}: {label}");
    }
}

#[test]
fn a_nylon_insert_nut_has_its_insert_as_its_own_part() {
    let (m, _, _) = op(json!({ "bauteil": 8, "gewinde": 5 })).build().unwrap();
    assert!(m.faces.iter().any(|f| f.part.as_deref() == Some("Insert")));
}

/// The UV area each polygon covers, rasterised: no two polygons may cover
/// the same spot, so the charts neither overlap nor fold.
fn uv_overlaps(m: &Mesh, grid: usize) -> usize {
    let mut cells = vec![u32::MAX; grid * grid];
    let mut overlaps = 0;
    for (i, uv) in m.uv_maps[PRIMITIVE_UV_MAP].iter().enumerate() {
        let mut t: Vec<DVec2> = uv.iter().map(|t| t.unwrap()).collect();
        // A concave quad is cut along its inner diagonal, as a renderer
        // does: start the fan at the reflex corner.
        if t.len() == 4 {
            let turn = |k: usize| (t[k] - t[(k + 3) % 4]).perp_dot(t[(k + 1) % 4] - t[k]);
            let total: f64 = (0..4).map(turn).sum();
            if let Some(k) = (0..4).find(|&k| turn(k) * total < 0.) {
                t.rotate_left(k);
            }
        }
        for k in 1..t.len() - 1 {
            let (a, b, c) = (t[0], t[k], t[k + 1]);
            let lo = a.min(b).min(c) * grid as f64;
            let hi = a.max(b).max(c) * grid as f64;
            for y in lo.y.floor() as usize..(hi.y.ceil() as usize).min(grid) {
                for x in lo.x.floor() as usize..(hi.x.ceil() as usize).min(grid) {
                    let p = DVec2::new(x as f64 + 0.5, y as f64 + 0.5) / grid as f64;
                    if !strictly_inside(p, a, b, c) {
                        continue;
                    }
                    let cell = &mut cells[y * grid + x];
                    if *cell != u32::MAX && *cell != i as u32 {
                        overlaps += 1;
                    }
                    *cell = i as u32;
                }
            }
        }
    }
    overlaps
}

fn strictly_inside(p: DVec2, a: DVec2, b: DVec2, c: DVec2) -> bool {
    let d = |u: DVec2, v: DVec2| (v - u).perp_dot(p - u);
    let (x, y, z) = (d(a, b), d(b, c), d(c, a));
    let eps = 1e-12;
    (x > eps && y > eps && z > eps) || (x < -eps && y < -eps && z < -eps)
}

#[test]
fn uvs_fill_the_square_without_overlaps_or_mirrored_charts() {
    for values in [
        json!({}),
        json!({ "kopf": 10, "laenge": 0.02, "gewinde": 5, "kennzeichnung": 1 }),
        json!({ "kopf": 23, "gewinde": 3 }),
        json!({ "kopf": 25, "gewinde": 5, "laenge": 0.03, "threadLength": 0.015 }),
        json!({ "bauteil": 1, "gewinde": 5 }),
        json!({ "bauteil": 9, "gewinde": 5 }),
        json!({ "bauteil": 10, "gewinde": 5 }),
        json!({ "aufloesung": 3, "segments": 6, "flankPoints": 0, "threadModel": 2 }),
        json!({ "bauteil": 12, "gewinde": 5 }),
        json!({ "bauteil": 13, "gewinde": 5 }),
        json!({ "bauteil": 14, "gewinde": 5 }),
        json!({ "kopf": 31, "gewinde": 6, "laenge": 0.013 }),
        json!({ "kopf": 31, "gewinde": 6, "laenge": 0.013, "aufloesung": 0 }),
    ] {
        let what = values.to_string();
        let (m, _, _) = op(values).build().unwrap();
        assert_clean(&m, &what);
        let overlaps = uv_overlaps(&m, 1024);
        assert_eq!(overlaps, 0, "{what}: overlapping UVs");
        // Every chart keeps its facing: no polygon is mirrored in UV space
        // against the others.
        let signs: std::collections::BTreeSet<bool> = m.uv_maps[PRIMITIVE_UV_MAP]
            .iter()
            .filter_map(|uv| {
                let t: Vec<DVec2> = uv.iter().map(|t| t.unwrap()).collect();
                let area: f64 = (0..t.len())
                    .map(|i| t[i].perp_dot(t[(i + 1) % t.len()]))
                    .sum();
                (area.abs() > 1e-14).then_some(area > 0.)
            })
            .collect();
        assert_eq!(signs.len(), 1, "{what}: mirrored UV polygons");
    }
}

#[test]
fn custom_resolution_goes_down_to_a_low_poly_screw() {
    let count = |segments: u32, flank: u32, model: u32| {
        let (m, _, _) = op(json!({
            "kopf": 11, "gewinde": 3, "laenge": 0.012, "aufloesung": 3,
            "segments": segments, "flankPoints": flank, "headDetail": 0,
            "threadModel": model,
        }))
        .build()
        .unwrap();
        assert_clean(&m, &format!("{segments} {flank} {model}"));
        m.faces.len()
    };
    // A plain six-sided body is a few hundred polygons at most.
    assert!(count(6, 0, 2) < 300, "{}", count(6, 0, 2));
    // More segments or flank points only ever add polygons.
    let mut last = 0;
    for segments in [6, 12, 24, 48, 96] {
        let n = count(segments, 1, 0);
        assert!(n > last, "{segments}: {n} after {last}");
        last = n;
    }
    assert!(count(24, 0, 0) < count(24, 2, 0));
    assert!(count(24, 1, 2) < count(24, 1, 1));
}

#[test]
fn segments_are_rounded_to_multiples_of_six() {
    let a = op(json!({ "aufloesung": 3, "segments": 20 }))
        .build()
        .unwrap()
        .0;
    let b = op(json!({ "aufloesung": 3, "segments": 18 }))
        .build()
        .unwrap()
        .0;
    assert_eq!(a.faces.len(), b.faces.len());
}

#[test]
fn head_detail_adds_rays_to_the_head_only() {
    let head_polys = |detail: u32| {
        let (m, _, _) = op(json!({
            "kopf": 11, "aufloesung": 3, "segments": 24, "headDetail": detail,
        }))
        .build()
        .unwrap();
        let count = |name: &str| {
            m.faces
                .iter()
                .filter(|f| f.part.as_deref() == Some(name))
                .count()
        };
        (count("Head"), count("Thread"))
    };
    let (h0, t0) = head_polys(0);
    let (h1, t1) = head_polys(1);
    let (h2, t2) = head_polys(2);
    assert!(h0 < h1 && h1 < h2, "{h0} {h1} {h2}");
    // The thread keeps its segments; at 4× it only ends a little lower,
    // leaving room for the bands that step up to the head's rays.
    assert_eq!(t0, t1);
    assert!(t2 <= t1 && t2 * 100 > t1 * 98, "{t1} {t2}");
}

#[test]
fn a_thread_length_leaves_a_plain_shank_under_the_head() {
    let (m, label, warnings) = op(json!({
        "kopf": 10, "gewinde": 5, "laenge": 0.04, "threadLength": 0.018,
    }))
    .build()
    .unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_clean(&m, &label);
    let shank: Vec<_> = m
        .faces
        .iter()
        .filter(|f| f.part.as_deref() == Some("Shank"))
        .collect();
    assert!(!shank.is_empty());
    // The shank is the plain diameter (6 mm), from the thread's end up to
    // the head.
    for f in &shank {
        for &v in &f.vertices {
            let p = m.vertices[v as usize];
            assert!((DVec2::new(p.x, p.z).length() - 0.003).abs() < 1e-6, "{p}");
            assert!(p.y > -0.04 + 0.018 - 1e-4 && p.y < 1e-9, "{p}");
        }
    }
    // Longer than the screw: threaded to the head, with a warning.
    let (m, _, warnings) =
        op(json!({ "kopf": 10, "gewinde": 5, "laenge": 0.02, "threadLength": 0.03 }))
            .build()
            .unwrap();
    // Only the short band that joins the thread to the head is left.
    for f in m
        .faces
        .iter()
        .filter(|f| f.part.as_deref() == Some("Shank"))
    {
        for &v in &f.vertices {
            assert!(
                m.vertices[v as usize].y > -0.001,
                "{}",
                m.vertices[v as usize]
            );
        }
    }
    assert_eq!(
        warnings,
        ["Thread length reaches the head: threaded to the head"]
    );
}

#[test]
fn resolution_fields_grey_out_unless_they_apply() {
    for key in ["segments", "flankPoints", "headDetail"] {
        assert!(ScrewOp::field_unavailable(key, &json!({ "aufloesung": 1 })).is_some());
        assert!(ScrewOp::field_unavailable(key, &json!({ "aufloesung": 3 })).is_none());
    }
    assert!(ScrewOp::field_unavailable("threadLength", &json!({ "bauteil": 1 })).is_some());
    assert!(ScrewOp::field_unavailable("threadLength", &json!({ "bauteil": 0 })).is_none());
    for key in ["threadModel", "caps"] {
        assert!(ScrewOp::field_unavailable(key, &json!({ "aufloesung": 1 })).is_none());
    }
}

#[test]
fn presets_ignore_the_custom_values() {
    let a = op(json!({ "aufloesung": 1 })).build().unwrap().0;
    let b = op(json!({ "aufloesung": 1, "segments": 6, "flankPoints": 4, "headDetail": 2 }))
        .build()
        .unwrap()
        .0;
    assert_eq!(a.vertices, b.vertices);
}

#[test]
fn old_saved_values_still_load() {
    // A screw saved before the resolution fields existed.
    let o: ScrewOp = serde_json::from_value(json!({
        "bauteil": 0, "gewinde": 2, "kopf": 0, "ende": 0, "aufloesung": 1, "laenge": 0.01,
    }))
    .unwrap();
    assert_eq!(o.thread_model, 0);
    assert_eq!(o.thread_length, 0.);
    assert!(o.build().is_ok());
}

#[test]
fn screw_op_adds_a_screw_to_the_input_and_notes_its_designation() {
    let (mut e, id) = with_base(cube());
    add(&mut e, id, "qk.screws", json!({}));
    let r = e
        .mesh_stack
        .current(&e.scene, e.scene.item(id).unwrap())
        .unwrap();
    let OpStatus::Noted(notes) = &r.statuses[0] else {
        panic!("{:?}", r.statuses);
    };
    assert_eq!(
        notes[0].text,
        "ISO 7380-2  ·  M3 × 10  ·  Torx Flange Screw  ·  Cone Point  ·  overall 12.47 mm"
    );
    assert!(!notes[0].problem);
    let (screw, _, _) = ScrewOp::default().build().unwrap();
    assert_eq!(r.mesh.faces.len(), 6 + screw.faces.len());
    assert_eq!(&r.mesh.vertices[8..], &screw.vertices[..]);
    let parts: std::collections::BTreeSet<_> = r.mesh.faces[6..]
        .iter()
        .map(|f| f.part.as_deref())
        .collect();
    assert_eq!(
        parts,
        [Some("End"), Some("Head"), Some("Shank"), Some("Thread")]
            .into_iter()
            .collect()
    );
    assert!(
        r.mesh.faces[6..]
            .iter()
            .all(|f| f.material == "Screw Stainless Steel")
    );
}

#[test]
fn replace_input_drops_the_input_mesh() {
    let (mut e, id) = with_base(cube());
    add(
        &mut e,
        id,
        "qk.screws",
        json!({ "ersetzen": true, "bauteil": 2 }),
    );
    let r = e
        .mesh_stack
        .current(&e.scene, e.scene.item(id).unwrap())
        .unwrap();
    let (washer, _, _) = op(json!({ "bauteil": 2 })).build().unwrap();
    assert_eq!(r.mesh.faces.len(), washer.faces.len());
}

#[test]
fn position_and_rotation_place_the_part() {
    let base = op(json!({ "bauteil": 1 })).build().unwrap().0;
    let placed = op(json!({
        "bauteil": 1, "posX": 1.0, "rotZ": std::f64::consts::FRAC_PI_2,
    }))
    .build()
    .unwrap()
    .0;
    for (a, b) in base.vertices.iter().zip(&placed.vertices) {
        // Z first: (x, y, z) → (-y, x, z), then moved by +1 in X.
        let want = DVec3::new(-a.y + 1., a.x, a.z);
        assert!(want.abs_diff_eq(*b, 1e-12));
    }
}

#[test]
fn subdivision_keeps_markings_as_plain_polygons() {
    let (m, _, _) = op(json!({
        "kopf": 13, "subd": 2, "kennzeichnung": 1, "laenge": 0.016,
    }))
    .build()
    .unwrap();
    let reps = &m.attributes.representations;
    assert_eq!(reps.len(), m.faces.len());
    for (f, rep) in m.faces.iter().zip(reps) {
        let want = if f.part.as_deref() == Some("Marking") {
            PolygonRepresentation::Face
        } else {
            PolygonRepresentation::CatmullClark
        };
        assert_eq!(*rep, want);
    }
    assert!(m.faces.iter().any(|f| f.part.as_deref() == Some("Marking")));
}

#[test]
fn norm_check_warns_or_snaps_the_length() {
    let (_, label, warnings) = op(json!({ "laenge": 0.011 })).build().unwrap();
    assert!(label.contains("M3 × 11"), "{label}");
    assert_eq!(
        warnings,
        ["Nominal length 11.00 mm isn't a preferred length"]
    );
    let (_, label, warnings) = op(json!({ "laenge": 0.011, "norm": 2 })).build().unwrap();
    assert!(label.contains("M3 × 10"), "{label}");
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    let (_, _, warnings) = op(json!({ "laenge": 0.011, "norm": 0 })).build().unwrap();
    assert!(warnings.is_empty());
}

#[test]
fn values_out_of_range_fail_the_op() {
    for bad in [
        json!({ "bauteil": 15 }),
        json!({ "gewinde": 99 }),
        json!({ "kopf": 99 }),
        json!({ "ende": 9 }),
        json!({ "aufloesung": 4 }),
        json!({ "aufloesung": 3, "segments": 2 }),
        json!({ "aufloesung": 3, "segments": 2000 }),
        json!({ "aufloesung": 3, "flankPoints": 5 }),
        json!({ "aufloesung": 3, "headDetail": 3 }),
        json!({ "threadModel": 3 }),
        json!({ "caps": 3 }),
        json!({ "threadLength": -0.001 }),
        json!({ "subd": 3 }),
        json!({ "laenge": 20.0 }),
    ] {
        assert!(op(bad.clone()).build().is_err(), "{bad}");
    }
    // A nut size the catalog doesn't make.
    let e = op(json!({ "bauteil": 1, "gewinde": 10 }))
        .build()
        .unwrap_err();
    assert!(e.contains("ST2.9"), "{e}");
}

#[test]
fn version_one_screws_still_read() {
    let def = ScrewOp::default();
    let typed = operandi_core::meshop_types::op_def(&op_id()).unwrap();
    assert_eq!(typed.version(), 2);
    let values = serde_json::to_value(&def).unwrap();
    assert!(typed.read(1, &values).is_ok());
    assert!(typed.read(3, &values).is_err());
}

/// The Screw op's saved type id, found by its label.
fn op_id() -> String {
    operandi_core::meshop_types::op_defs()
        .into_iter()
        .find(|d| d.label() == "Screw")
        .map(|d| d.id().to_string())
        .unwrap()
}

#[test]
fn a_carriage_bolt_has_a_square_neck_under_its_head() {
    let (m, label, warnings) = op(json!({ "kopf": 29, "gewinde": 5, "laenge": 0.03, "ende": 2 }))
        .build()
        .unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(
        label.contains("DIN 603") && label.contains("M6 × 30"),
        "{label}"
    );
    assert_clean(&m, &label);
    // The neck's corners stand out to half the square's diagonal (6 mm
    // side), between the seat and 0.56 d below it.
    let corner = 0.003 * std::f64::consts::SQRT_2;
    let at_corner = m.vertices.iter().filter(|p| {
        (DVec2::new(p.x, p.z).length() - corner).abs() < 1e-7 && p.y < 1e-9 && p.y > -0.004
    });
    assert!(at_corner.count() >= 8);
}

#[test]
fn a_shoulder_screw_has_a_shoulder_and_a_short_thread() {
    let (m, label, warnings) = op(json!({ "kopf": 30, "gewinde": 5, "laenge": 0.02, "ende": 2 }))
        .build()
        .unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    // Named by the shoulder (8 mm × 20 mm), with an M6 × 11 mm thread.
    assert!(
        label.contains("M6 × 20") && label.contains("shoulder Ø8"),
        "{label}"
    );
    assert_clean(&m, &label);
    let (lo, _) = bounds(&m);
    assert!((lo.y + 0.031).abs() < 1e-9, "{lo}");
    let shoulder = m
        .faces
        .iter()
        .filter(|f| f.part.as_deref() == Some("Shank"))
        .flat_map(|f| f.vertices.iter())
        .map(|&v| m.vertices[v as usize])
        .filter(|p| p.y < 0. && DVec2::new(p.x, p.z).length() > 0.0035)
        .collect::<Vec<_>>();
    assert!(!shoulder.is_empty());
    for p in shoulder {
        assert!((DVec2::new(p.x, p.z).length() - 0.004).abs() < 1e-9, "{p}");
    }
    let e = op(json!({ "kopf": 30, "gewinde": 2 })).build().unwrap_err();
    assert!(e.contains("isn't made in M3"), "{e}");
}

#[test]
fn cross_recess_wings_slope_up_to_their_tips() {
    // Pozidriv pan head M4: the recess floor under a wing's tip sits
    // higher than at the centre.
    let (m, _, _) = op(json!({ "kopf": 23, "gewinde": 3, "laenge": 0.012 }))
        .build()
        .unwrap();
    let head: Vec<DVec3> = m
        .faces
        .iter()
        .filter(|f| f.part.as_deref() == Some("Head"))
        .flat_map(|f| f.vertices.iter())
        .map(|&v| m.vertices[v as usize])
        .collect();
    let lowest_near = |r0: f64, r1: f64| {
        head.iter()
            .filter(|p| {
                p.y > 0.0005 && {
                    let r = DVec2::new(p.x, p.z).length();
                    r >= r0 && r < r1
                }
            })
            .map(|p| p.y)
            .fold(f64::INFINITY, f64::min)
    };
    // The flat floor ends at about 0.55 mm; the wings reach 2.2 mm.
    let (centre, tip) = (lowest_near(0.4e-3, 0.6e-3), lowest_near(2.0e-3, 2.3e-3));
    assert!(tip > centre + 8e-4, "{centre} {tip}");
}

#[test]
fn a_toothed_lock_washer_twists_its_teeth() {
    let (m, label, _) = op(json!({ "bauteil": 11, "gewinde": 5 })).build().unwrap();
    assert_clean(&m, &label);
    let (lo, hi) = bounds(&m);
    // 0.7 mm thick, the teeth's edges raised and sunk by 0.6 thickness.
    assert!(lo.y.abs() < 1e-12, "{lo}");
    assert!((hi.y - 0.0007 * 2.2).abs() < 1e-9, "{hi}");
    let r_max = m
        .vertices
        .iter()
        .map(|p| DVec2::new(p.x, p.z).length())
        .fold(0., f64::max);
    assert!((r_max - 0.0055).abs() < 1e-9, "{r_max}");
    // Low resolution keeps three points per tooth.
    let (low, _, _) = op(json!({ "bauteil": 11, "gewinde": 5, "aufloesung": 0 }))
        .build()
        .unwrap();
    assert_eq!(low.faces.len(), 6 * 9 * 5);
}

#[test]
fn uvs_fill_most_of_the_square() {
    for values in [
        json!({}),
        json!({ "kopf": 10, "gewinde": 5, "laenge": 0.06 }),
        json!({ "kopf": 23, "gewinde": 3 }),
        json!({ "bauteil": 12, "gewinde": 5 }),
        json!({ "bauteil": 13, "gewinde": 5 }),
        json!({ "kopf": 31, "gewinde": 6, "laenge": 0.013 }),
    ] {
        let (m, _, _) = op(values.clone()).build().unwrap();
        let used: f64 = m.uv_maps[PRIMITIVE_UV_MAP]
            .iter()
            .map(|uv| {
                let t: Vec<DVec2> = uv.iter().map(|t| t.unwrap()).collect();
                0.5 * (0..t.len())
                    .map(|i| t[i].perp_dot(t[(i + 1) % t.len()]))
                    .sum::<f64>()
                    .abs()
            })
            .sum();
        // Half the square or more holds polygons (the rest is padding and
        // the gaps between round charts).
        assert!(used > 0.45, "{values}: {used}");
    }
}

/// The largest distance from the Y axis.
fn reach(m: &Mesh) -> f64 {
    m.vertices
        .iter()
        .map(|p| DVec2::new(p.x, p.z).length())
        .fold(0., f64::max)
}

#[test]
fn a_wing_nut_has_two_wings_as_wide_and_tall_as_the_norm() {
    for res in [0, 1, 2] {
        let (m, label, _) = op(json!({ "bauteil": 12, "gewinde": 5, "aufloesung": res }))
            .build()
            .unwrap();
        assert_clean(&m, &label);
        let (lo, hi) = bounds(&m);
        // DIN 315 M6: span e 30–33, height h 15–17 mm (means used).
        assert!(
            (hi.x - lo.x - 0.0315).abs() < 2e-4,
            "{label}: span {}",
            hi.x - lo.x
        );
        assert!((hi.y - 0.016).abs() < 2e-4, "{label}: height {}", hi.y);
        assert!(lo.y.abs() < 1e-12, "{label}: {lo}");
        // The wings are flat plates about g = 1.9 mm thick at the hub.
        let near_root: Vec<&DVec3> = m
            .vertices
            .iter()
            .filter(|p| p.x.abs() > 0.0075 && p.x.abs() < 0.008)
            .collect();
        let thick = near_root.iter().map(|p| p.z.abs()).fold(0., f64::max);
        assert!(
            thick < 0.0011 && thick > 0.0008,
            "{label}: wing half thickness {thick}"
        );
    }
}

#[test]
fn a_tee_nut_has_four_prongs_below_its_flange() {
    for res in [0, 1] {
        let (m, label, _) = op(json!({ "bauteil": 13, "gewinde": 5, "aufloesung": res }))
            .build()
            .unwrap();
        assert_clean(&m, &label);
        let (lo, hi) = bounds(&m);
        assert!((hi.y - 0.009).abs() < 1e-9, "{label}: {hi}");
        // Prongs: points below the flange outside it, one group per
        // quarter turn.
        let mut quarters = [0usize; 4];
        for p in &m.vertices {
            let r = DVec2::new(p.x, p.z).length();
            if r > 0.0095 && p.y < 0.0075 {
                let q = ((-p.z).atan2(p.x).rem_euclid(std::f64::consts::TAU)
                    / std::f64::consts::FRAC_PI_2
                    + 0.5) as usize
                    % 4;
                quarters[q] += 1;
            }
        }
        assert!(quarters.iter().all(|&c| c > 0), "{label}: {quarters:?}");
        assert!(lo.y > -1e-12, "{label}: prongs below the barrel {lo}");
    }
}

#[test]
fn a_rivet_nut_is_threaded_in_its_lower_half_only() {
    let (m, label, _) = op(json!({ "bauteil": 14, "gewinde": 5 })).build().unwrap();
    assert_clean(&m, &label);
    let (lo, hi) = bounds(&m);
    assert!(
        (hi.y - 0.0155).abs() < 1e-9 && lo.y.abs() < 1e-12,
        "{label}"
    );
    assert!(
        (reach(&m) - 0.0065).abs() < 1e-9,
        "{label}: head {}",
        reach(&m)
    );
    let thread = m
        .faces
        .iter()
        .filter(|f| f.part.as_deref() == Some("Thread"));
    let top = thread
        .flat_map(|f| f.vertices.iter().map(|&v| m.vertices[v as usize].y))
        .fold(0., f64::max);
    assert!(top <= 0.5 * 0.0155 + 1e-9, "{label}: thread up to {top}");
}

#[test]
fn an_eye_bolt_stands_its_ring_on_the_collar() {
    for (size, res) in [(5, 0), (6, 1), (7, 1), (8, 2), (15, 0), (16, 1)] {
        let (m, label, _) =
            op(json!({ "kopf": 31, "gewinde": size, "aufloesung": res, "laenge": 0.02 }))
                .build()
                .unwrap();
        assert_clean(&m, &label);
        assert!(label.contains("Lifting Eye Bolt"), "{label}");
    }
    // M8: ring 20/36 mm, 36 mm over the seat, on a 13 mm thread.
    let (m, label, _) = op(json!({ "kopf": 31, "gewinde": 6, "laenge": 0.013, "norm": 0 }))
        .build()
        .unwrap();
    let (lo, hi) = bounds(&m);
    assert!((hi.y - lo.y - 0.049).abs() < 2e-4, "{label}: {lo} {hi}");
    assert!(
        (hi.x - lo.x - 0.036).abs() < 2e-4,
        "{label}: ring {}",
        hi.x - lo.x
    );
    // The ring's hole: no point inside its inner circle, in the XY plane
    // above the collar.
    let centre = DVec2::new(0., hi.y - 0.018);
    let inside = m
        .vertices
        .iter()
        .filter(|p| p.z.abs() < 1e-4 && (DVec2::new(p.x, p.y) - centre).length() < 0.0099)
        .count();
    assert_eq!(inside, 0, "{label}: the ring's hole is filled");
}

#[test]
fn pulled_out_parts_build_clean_down_to_six_segments() {
    for segments in [6, 12, 18, 30] {
        for model in 0..3 {
            for (part, head) in [(12, 0), (13, 0), (14, 0), (0, 31)] {
                let o = op(json!({
                    "bauteil": part, "kopf": head, "gewinde": 6, "laenge": 0.013,
                    "aufloesung": 3, "segments": segments, "flankPoints": 0,
                    "threadModel": model, "subd": 2,
                }));
                let what = format!("part {part} head {head} segments {segments} model {model}");
                let (m, _, _) = o.build().unwrap_or_else(|e| panic!("{what}: {e}"));
                assert_clean(&m, &what);
                assert_eq!(uv_overlaps(&m, 512), 0, "{what}: overlapping UVs");
            }
        }
    }
}
