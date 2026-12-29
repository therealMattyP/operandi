//! UV Unwrap and Pack UVs on several meshes (UV-Q23) and as Mesh Stack
//! steps with a region or a seam map (AI skills testing, third list).
use crate::mesh_stack_tools::add;
use glam::{DVec2, DVec3};
use operandi_core::mesh_stack::OpStatus;
use operandi_core::uv_tools::{PackOptions, PackRegion, UnwrapOptions};
use operandi_core::*;
use serde_json::json;

fn cube_item(e: &mut Editor, size: f64) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.mesh = primitive::segmented_cube(DVec3::ZERO, DVec3::splat(size), [1; 3])
        .unwrap()
        .into();
    item.id
}

/// The corners of the box round `rows`' UVs.
fn uv_box(mesh: &Mesh) -> (DVec2, DVec2) {
    let all = mesh.uv_maps["Texture"].iter().flatten().flatten();
    all.fold(
        (DVec2::splat(f64::MAX), DVec2::splat(f64::MIN)),
        |(lo, hi), p| (lo.min(*p), hi.max(*p)),
    )
}

/// The UV area of a mesh's polygons, one by one.
fn uv_areas(mesh: &Mesh) -> Vec<f64> {
    (mesh.uv_maps["Texture"].iter())
        .map(|row| {
            let p: Vec<DVec2> = row.iter().map(|p| p.unwrap()).collect();
            (0..p.len())
                .map(|i| p[i].perp_dot(p[(i + 1) % p.len()]) / 2.)
                .sum::<f64>()
                .abs()
        })
        .collect()
}

fn mesh(e: &Editor, id: u64) -> Mesh {
    (*e.scene.item(id).unwrap().mesh).clone()
}

#[test]
fn several_selected_meshes_unwrap_and_pack_into_one_square() {
    let mut e = Editor::default();
    let small = cube_item(&mut e, 1.);
    let big = cube_item(&mut e, 2.);
    e.scene.select_item(Some(small));
    e.scene.toggle_item(big);
    e.dispatch(Command::UvUnwrap(UnwrapOptions::default()))
        .unwrap();
    let undo = e.history.undo.len();
    let before = e.scene.clone();
    let options = PackOptions {
        bounding_box: true,
        ..Default::default()
    };
    e.dispatch(Command::PackUvs(options.clone())).unwrap();
    assert_eq!(e.history.undo.len(), undo + 1, "one undo step");
    let (a, b) = (mesh(&e, small), mesh(&e, big));
    for m in [&a, &b] {
        let (lo, hi) = uv_box(m);
        assert!(lo.min_element() >= 0. && hi.max_element() <= 1.);
    }
    // Each big face has four times a small one's room, and the twelve
    // squares together stay apart: no point of one mesh inside the other.
    let (sa, sb) = (uv_areas(&a), uv_areas(&b));
    assert!((sb[0] / sa[0] - 4.).abs() < 1e-6, "{} {}", sa[0], sb[0]);
    let square = |m: &Mesh, f: usize| {
        let row = &m.uv_maps["Texture"][f];
        row.iter().flatten().fold(
            (DVec2::splat(f64::MAX), DVec2::splat(f64::MIN)),
            |(lo, hi), p| (lo.min(*p), hi.max(*p)),
        )
    };
    for i in 0..6 {
        for j in 0..6 {
            let ((l0, h0), (l1, h1)) = (square(&a, i), square(&b, j));
            let apart = h0.x <= l1.x || h1.x <= l0.x || h0.y <= l1.y || h1.y <= l0.y;
            assert!(apart, "faces {i} and {j} overlap");
        }
    }
    e.dispatch(Command::Undo).unwrap();
    // An item's scale doesn't count, only the mesh's own size (UVF-Q01).
    e.scene.item_mut(small).unwrap().transform.scale = DVec3::splat(4.);
    e.dispatch(Command::PackUvs(options.clone())).unwrap();
    let (sa, sb) = (uv_areas(&mesh(&e, small)), uv_areas(&mesh(&e, big)));
    assert!((sb[0] / sa[0] - 4.).abs() < 1e-6, "{} {}", sa[0], sb[0]);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(mesh(&e, small), *before.item(small).unwrap().mesh);
    // Pieces kept at their size in a corner too small for them.
    let tight = PackOptions {
        keep_size: true,
        region: PackRegion::Manual,
        region_size: DVec2::splat(0.1),
        ..options
    };
    e.dispatch(Command::PackUvs(tight)).unwrap();
    let note = e.command_note.take().unwrap();
    assert!(note.contains("don't all fit"), "{note}");
}

fn result(e: &Editor, id: u64) -> (Mesh, Vec<OpStatus>) {
    let r = e.mesh_stack.current(&e.scene, e.scene.item(id).unwrap());
    let r = r.unwrap();
    ((*r.mesh).clone(), r.statuses.clone())
}

#[test]
fn the_pack_step_packs_into_its_region() {
    let mut e = Editor::default();
    let id = cube_item(&mut e, 1.);
    add(&mut e, id, "uv.unwrap.item", json!({}));
    add(
        &mut e,
        id,
        "uvpack.meshop.item",
        json!({"region": 2, "udim": 1012, "bbox": true}),
    );
    let (lo, hi) = uv_box(&result(&e, id).0);
    assert!(lo.x >= 1. && hi.x <= 2. && lo.y >= 1. && hi.y <= 2.);
}

#[test]
fn the_unwrap_step_cuts_at_set_seams_edges() {
    let mut e = Editor::default();
    let id = cube_item(&mut e, 1.);
    // Every edge joins the seam map below; without it the step says the
    // map is missing.
    add(&mut e, id, "uv.unwrap.item", json!({"seam": 1}));
    let missing = format!("{:?}", result(&e, id).1);
    assert!(missing.contains("no seam map called UV Seam"), "{missing}");
    let mut e = Editor::default();
    let id = cube_item(&mut e, 1.);
    add(&mut e, id, "setvmap.seam.item", json!({}));
    add(&mut e, id, "uv.unwrap.item", json!({"seam": 1}));
    let (_, statuses) = result(&e, id);
    assert!(statuses.iter().all(|s| *s == OpStatus::Ok), "{statuses:?}");
}
