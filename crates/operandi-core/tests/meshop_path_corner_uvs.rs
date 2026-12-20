//! Curve Extrude's Sweep UVs, from the measured cases (research
//! path_curveextrude_*, ce_rect_*).
use crate::mesh_stack_tools::{add, ok, with_base};
use glam::{DVec2, DVec3};
use operandi_core::*;
use serde_json::json;

/// A 0.2 m square in the XZ plane at the origin, facing +Y.
fn square() -> Mesh {
    let h = 0.1;
    let mut m = Mesh {
        vertices: vec![
            DVec3::new(-h, 0., -h),
            DVec3::new(-h, 0., h),
            DVec3::new(h, 0., h),
            DVec3::new(h, 0., -h),
        ],
        ..Default::default()
    };
    m.faces.push(Face {
        vertices: vec![0, 1, 2, 3],
        uv: None,
        material: "M".into(),
        smooth: false,
        part: None,
        material_label: None,
    });
    m
}
fn run(base: Mesh, id: &str, values: serde_json::Value) -> Mesh {
    let (mut e, item) = with_base(base);
    add(&mut e, item, id, values);
    ok(&e, item)
}

/// research ce_rect_*: a 0.4 x 0.1 rectangle in XZ (p0 (−0.2, −0.05),
/// p1 (−0.2, 0.05), p2 (0.2, 0.05), p3 (0.2, −0.05)) swept up +Y.
fn rect() -> Mesh {
    let mut m = square();
    m.vertices = vec![
        DVec3::new(-0.2, 0., -0.05),
        DVec3::new(-0.2, 0., 0.05),
        DVec3::new(0.2, 0., 0.05),
        DVec3::new(0.2, 0., -0.05),
    ];
    m
}
fn sweep(base: Mesh, extra: serde_json::Value) -> Mesh {
    let mut v = json!({ "points": [[0.0, 0.0, 0.0], [0.0, 2.0, 0.0]], "number": 4, "auto": false });
    v.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    run(base, "curve.extrude.item", v)
}
/// (point, uv) for every corner of every polygon in the Texture map.
fn corners(m: &Mesh) -> Vec<(DVec3, DVec2)> {
    let Some(map) = m.uv_maps.get("Texture") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (f, row) in map.iter().enumerate() {
        for (c, uv) in row.iter().enumerate() {
            if let Some(uv) = uv {
                out.push((m.vertices[m.faces[f].vertices[c] as usize], *uv));
            }
        }
    }
    out
}
fn has(m: &Mesh, p: DVec3, uv: DVec2) -> bool {
    corners(m)
        .iter()
        .any(|(q, w)| (*q - p).length() < 1e-6 && (*w - uv).length() < 1e-6)
}

#[test]
fn sweep_uvs_none_writes_none_and_new_steps_write_u() {
    assert!(corners(&sweep(rect(), json!({ "uvs": 0 }))).is_empty());
    assert!(!corners(&sweep(rect(), json!({}))).is_empty());
}

/// V is a quarter per side whatever its length, from the first point in
/// winding order; U a quarter per step; the −X wall as measured.
#[test]
fn sweep_uvs_match_the_measured_rectangle() {
    let m = sweep(rect(), json!({}));
    let (p0, p1) = (DVec3::new(-0.2, 0., -0.05), DVec3::new(-0.2, 0., 0.05));
    let up = DVec3::new(0., 0.5, 0.);
    for (p, uv) in [
        (p1 + up, DVec2::new(0.25, 0.25)),
        (p0 + up, DVec2::new(0.25, 0.)),
        (p0, DVec2::new(0., 0.)),
        (p1, DVec2::new(0., 0.25)),
    ] {
        assert!(has(&m, p, uv), "{p:?} {uv:?}");
    }
    // The p3 -> p0 wall closes the seam at V 1.
    assert!(has(&m, p0 + up, DVec2::new(0.25, 1.)));
    // V swaps them.
    let v = sweep(rect(), json!({ "uvs": 2 }));
    assert!(has(&v, p1 + up, DVec2::new(0.25, 0.25)) && has(&v, p0 + up, DVec2::new(0., 0.25)));
}

/// Caps collapse to a line: start U 0, end U 1, V the corner's value.
#[test]
fn sweep_uvs_on_the_caps() {
    let m = sweep(rect(), json!({ "cap0": true, "cap1": true }));
    let p2 = DVec3::new(0.2, 0., 0.05);
    let top = DVec3::new(0., 2., 0.);
    let map = &m.uv_maps["Texture"];
    let cap_has = |f: usize, p: DVec3, uv: DVec2| {
        m.faces[f]
            .vertices
            .iter()
            .zip(&map[f])
            .any(|(&v, w)| (m.vertices[v as usize] - p).length() < 1e-6 && *w == Some(uv))
    };
    let caps: Vec<usize> = (0..m.faces.len())
        .filter(|&f| {
            m.faces[f].vertices.iter().all(|&v| {
                (m.vertices[v as usize].y - m.vertices[m.faces[f].vertices[0] as usize].y).abs()
                    < 1e-9
            })
        })
        .collect();
    assert_eq!(caps.len(), 2);
    assert!(
        caps.iter().any(|&f| cap_has(f, p2, DVec2::new(0., 0.5))),
        "start cap"
    );
    assert!(
        caps.iter()
            .any(|&f| cap_has(f, p2 + top, DVec2::new(1., 0.5))),
        "end cap"
    );
}

/// Uneven steps: U by step index, not distance (a Pen path 0 -> 1 -> 3).
#[test]
fn sweep_uvs_follow_steps_not_distance() {
    let m = run(
        rect(),
        "curve.extrude.item",
        json!({ "type": 3, "points": [[0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 3.0, 0.0]] }),
    );
    let p0 = DVec3::new(-0.2, 0., -0.05);
    assert!(has(&m, p0 + DVec3::Y, DVec2::new(0.5, 0.)));
    assert!(has(&m, p0 + DVec3::Y * 3., DVec2::new(1., 0.)));
}

/// Angle with Sweep UVs isn't measured to a rule: no UVs (MFP-Q9e).
#[test]
fn sweep_uvs_wait_while_angle_turns_the_profile() {
    let m = sweep(rect(), json!({ "angle": 0.5 }));
    assert!(corners(&m).is_empty());
}
