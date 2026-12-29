//! Transform options from parity batch 4 (spec transform-parity-2026-12-03,
//! TX-01..TX-06): Slip UVs, the Transform tool's switches, Negative Scale on
//! meshes and the Jitter Seed default.
use glam::{DVec2, DVec3};
use operandi_core::deform_finish::JITTER_TOOL_SEED;
use operandi_core::editor::transform_options::TransformParts;
use operandi_core::*;
use std::collections::BTreeMap;

const EPS: f64 = 1e-9;

/// A 2 x 2 grid in the XY plane with columns at `xs` and rows at y 0, 1, 2,
/// and a "Texture" map with u from `us` and v = y / 2. Point 4 is the
/// centre.
fn grid(xs: [f64; 3], us: [f64; 3]) -> Mesh {
    let mut vertices = Vec::new();
    for y in 0..3 {
        for &x in &xs {
            vertices.push(DVec3::new(x, y as f64, 0.));
        }
    }
    let at = |c: u32, r: u32| r * 3 + c;
    let mut faces = Vec::new();
    let mut uvs = Vec::new();
    for r in 0..2 {
        for c in 0..2 {
            let corners = vec![at(c, r), at(c + 1, r), at(c + 1, r + 1), at(c, r + 1)];
            uvs.push(
                corners
                    .iter()
                    .map(|&v| Some(DVec2::new(us[(v % 3) as usize], f64::from(v / 3) / 2.)))
                    .collect::<Vec<_>>(),
            );
            faces.push(Face {
                vertices: corners,
                uv: None,
                material: "Default".into(),
                smooth: false,
                part: None,
                material_label: None,
            });
        }
    }
    let mut maps = BTreeMap::new();
    maps.insert(PRIMITIVE_UV_MAP.to_string(), uvs);
    Mesh {
        vertices,
        faces: faces.into(),
        uv_maps: maps.into(),
        ..Default::default()
    }
}

fn editor(mesh: Mesh, points: Vec<u32>) -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = mesh.into();
    e.scene.selection.mode = Mode::Vertex;
    e.scene.selection.vertices = points.into();
    e.history.undo.clear();
    e
}

fn params(e: &Editor) -> Parameters {
    e.session.live.as_ref().unwrap().params.clone()
}

fn mesh(e: &Editor) -> Mesh {
    (*e.scene.active().unwrap().mesh).clone()
}

/// Point `v`'s UV in every polygon that uses it.
fn uvs_of(m: &Mesh, v: u32) -> Vec<DVec2> {
    let rows = &m.uv_maps[PRIMITIVE_UV_MAP];
    m.faces
        .iter()
        .zip(rows)
        .filter_map(|(f, row)| {
            let i = f.vertices.iter().position(|&x| x == v)?;
            row[i]
        })
        .collect()
}

/// Moves point 4 by `delta` with Move, Slip UVs on, and drops.
fn slide_centre(start: Mesh, delta: DVec3) -> Mesh {
    let mut e = editor(start, vec![4]);
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    let mut p = params(&e);
    p.slip_uvs = true;
    p.delta = delta;
    e.dispatch(Command::Preview(p)).unwrap();
    e.dispatch(Command::Drop).unwrap();
    mesh(&e)
}

fn assert_centre_uv(m: &Mesh, want: DVec2) {
    let got = uvs_of(m, 4);
    assert_eq!(got.len(), 4);
    for uv in got {
        assert!((uv - want).length() < 1e-6, "got {uv}, want {want}");
    }
}

// ---- TX-01 Slip UVs ----

#[test]
fn slip_reads_the_polygon_the_point_lands_in() {
    // TX-01.1: the left polygons have twice the UV density of the right.
    let uneven = || grid([0., 1., 3.], [0., 0.5, 1.]);
    assert_centre_uv(
        &slide_centre(uneven(), DVec3::X * 0.5),
        DVec2::new(0.625, 0.5),
    );
    assert_centre_uv(
        &slide_centre(uneven(), DVec3::X * -0.5),
        DVec2::new(0.25, 0.5),
    );
}

#[test]
fn slip_on_an_even_grid_extrapolates_and_ignores_the_normal() {
    let even = || grid([0., 1., 2.], [0., 0.5, 1.]);
    // TX-01.2: +0.5 gives u 0.75, v unchanged.
    assert_centre_uv(&slide_centre(even(), DVec3::X * 0.5), DVec2::new(0.75, 0.5));
    // TX-01.3: off the mesh, the last polygon's mapping carries on.
    assert_centre_uv(&slide_centre(even(), DVec3::X * 1.5), DVec2::new(1.25, 0.5));
    // TX-01.4: a move along the normal leaves the UV.
    assert_centre_uv(&slide_centre(even(), DVec3::Z * 0.5), DVec2::new(0.5, 0.5));
}

#[test]
fn slip_off_leaves_the_uvs_and_other_points_keep_theirs() {
    let mut e = editor(grid([0., 1., 2.], [0., 0.5, 1.]), vec![4]);
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    assert!(!params(&e).slip_uvs, "Slip UVs starts off");
    let mut p = params(&e);
    p.delta = DVec3::X * 0.5;
    e.dispatch(Command::Preview(p)).unwrap();
    assert_centre_uv(&mesh(&e), DVec2::new(0.5, 0.5));
    let slid = slide_centre(grid([0., 1., 2.], [0., 0.5, 1.]), DVec3::X * 0.5);
    assert_eq!(uvs_of(&slid, 0), vec![DVec2::new(0., 0.)]);
}

#[test]
fn slip_follows_jitter_too() {
    // TX-01.5: a random move takes the surface UV where it lands.
    let mut e = editor(grid([0., 1., 2.], [0., 0.5, 1.]), vec![4]);
    e.dispatch(Command::Activate(Tool::Jitter)).unwrap();
    let mut p = params(&e);
    p.slip_uvs = true;
    p.jitter.range = DVec3::new(0.3, 0.3, 0.);
    e.dispatch(Command::Preview(p)).unwrap();
    let m = mesh(&e);
    let at = m.vertices[4];
    assert_ne!(at, DVec3::new(1., 1., 0.));
    assert_centre_uv(&m, DVec2::new(at.x / 2., at.y / 2.));
}

#[test]
fn slip_undoes_with_the_move() {
    let mut e = editor(grid([0., 1., 2.], [0., 0.5, 1.]), vec![4]);
    let before = mesh(&e);
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    let mut p = params(&e);
    p.slip_uvs = true;
    p.delta = DVec3::X * 0.5;
    e.dispatch(Command::Preview(p)).unwrap();
    e.dispatch(Command::Drop).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(mesh(&e).uv_maps, before.uv_maps);
    assert_eq!(mesh(&e).vertices, before.vertices);
}

// ---- TX-03 Translate / Rotate / Scale switches ----

#[test]
fn a_switched_off_part_refuses_its_values() {
    // The whole grid, so a rotation about its middle moves points.
    let mut e = editor(grid([0., 1., 2.], [0., 0.5, 1.]), (0..9).collect());
    e.dispatch(Command::Activate(Tool::Transform)).unwrap();
    assert_eq!(params(&e).transform_parts, TransformParts::default());
    let before = mesh(&e).vertices;
    let mut p = params(&e);
    p.transform_parts.translate = false;
    e.dispatch(Command::Preview(p.clone())).unwrap();
    // Typed or scripted values check the switch ...
    p.delta = DVec3::X;
    assert_eq!(
        p.transform_parts.check(Tool::Transform, &p).unwrap_err(),
        "Turn on Translate first"
    );
    // ... but a haul with Translate off still moves (TX-Q6, research
    // 9791660): the preview lets the move through.
    e.dispatch(Command::Preview(p.clone())).unwrap();
    assert_ne!(mesh(&e).vertices, before, "the haul moved");
    p.delta = DVec3::ZERO;
    e.dispatch(Command::Preview(p.clone())).unwrap();
    assert_eq!(mesh(&e).vertices, before);
    p.transform_parts.scale = false;
    p.scale_delta = DVec3::new(2., 1., 1.);
    assert!(e.dispatch(Command::Preview(p.clone())).is_err());
    p.scale_delta = DVec3::ONE;
    p.transform_parts.rotate = false;
    p.rotation_delta = DVec3::new(0., 0., 30.);
    assert!(e.dispatch(Command::Preview(p.clone())).is_err());
    // With Rotate on, rotation applies (the reference's script oddity
    // isn't copied).
    p.transform_parts.rotate = true;
    e.dispatch(Command::Preview(p)).unwrap();
    assert_ne!(mesh(&e).vertices, before);
}

// ---- TX-04 Negative Scale on meshes ----

fn scaled(negative_scale: bool) -> (Mesh, Parameters) {
    // The 0..2 grid, all selected, scaled about its left edge.
    let mut e = editor(grid([0., 1., 2.], [0., 0.5, 1.]), (0..9).collect());
    e.dispatch(Command::Activate(Tool::Scale)).unwrap();
    let mut p = params(&e);
    p.negative_scale = negative_scale;
    // Scale about x = 0: the action centre is the selection's middle, so
    // compare against it instead.
    p.delta = DVec3::new(-1., 1., 1.);
    e.dispatch(Command::Preview(p)).unwrap();
    (mesh(&e), params(&e))
}

#[test]
fn negative_scale_off_clamps_at_zero_and_on_mirrors() {
    let (flat, p) = scaled(false);
    assert_eq!(p.delta.x, 0., "the field reads back 0 %");
    let xs: Vec<f64> = flat.vertices.iter().map(|v| v.x).collect();
    assert!(
        xs.iter().all(|&x| (x - xs[0]).abs() < EPS),
        "every point on one x"
    );
    let (mirrored, p) = scaled(true);
    assert_eq!(p.delta.x, -1.);
    let original = grid([0., 1., 2.], [0., 0.5, 1.]);
    let centre = 1.;
    for (a, b) in original.vertices.iter().zip(&mirrored.vertices) {
        assert!((b.x - (2. * centre - a.x)).abs() < EPS && (b.y - a.y).abs() < EPS);
    }
    // Point order is unchanged, so the polygons now face the other way.
    assert_eq!(mirrored.faces[0].vertices, original.faces[0].vertices);
}

// ---- TX-06 Jitter Seed ----

#[test]
fn jitter_starts_at_seed_137() {
    let mut e = editor(grid([0., 1., 2.], [0., 0.5, 1.]), vec![4]);
    e.dispatch(Command::Activate(Tool::Jitter)).unwrap();
    assert_eq!(params(&e).jitter.seed, JITTER_TOOL_SEED);
    assert_eq!(JITTER_TOOL_SEED, 137);
}

#[test]
fn slip_follows_smooth_too() {
    // LO-06: Smooth offers the shared Slip UVs. The centre point of an
    // uneven grid (columns at 0, 1, 3) smooths to the right, into the
    // polygon where u runs 0.5..1 over x 1..3.
    let smooth = |slip: bool| {
        let mut e = editor(grid([0., 1., 3.], [0., 0.5, 1.]), vec![4]);
        e.dispatch(Command::Activate(Tool::Smooth)).unwrap();
        let mut p = params(&e);
        p.slip_uvs = slip;
        e.dispatch(Command::Preview(p)).unwrap();
        e.dispatch(Command::Drop).unwrap();
        mesh(&e)
    };
    let m = smooth(true);
    let at = m.vertices[4];
    assert!(at.x > 1. + 1e-3, "the centre moved right: {at}");
    assert_centre_uv(&m, DVec2::new(0.5 + (at.x - 1.) / 4., at.y / 2.));
    assert_centre_uv(&smooth(false), DVec2::new(0.5, 0.5));
}

/// Drags point 4 by `delta` with Element Move, nothing selected, Range 0.
fn element_move(slip: bool, delta: DVec3) -> Mesh {
    let mut e = editor(grid([0., 1., 2.], [0., 0.5, 1.]), vec![]);
    e.dispatch(Command::Activate(Tool::Tweak)).unwrap();
    let mut p = params(&e);
    p.slip_uvs = slip;
    p.tweak = Some(TweakGrab {
        item: e.scene.selection.item.unwrap(),
        element: TweakElement::Vertex(4),
    });
    p.delta = delta;
    e.dispatch(Command::Preview(p)).unwrap();
    e.dispatch(Command::Drop).unwrap();
    mesh(&e)
}

/// E3.5 (tool-recheck-2026-12-22): Slip UVs moves the dragged point's UV
/// with it in all four polygons round it, so the texture stays in place.
/// The part of the drag off the surface doesn't count, and off, no UV
/// changes.
#[test]
fn slip_follows_element_move_too() {
    // Half a UV unit a metre on this grid.
    let drag = DVec3::new(0.3, 0., 0.1);
    let m = element_move(true, drag);
    assert_eq!(m.vertices[4], DVec3::new(1.3, 1., 0.1));
    assert_centre_uv(&m, DVec2::new(0.65, 0.5));
    let off = element_move(false, drag);
    assert_eq!(off.uv_maps, grid([0., 1., 2.], [0., 0.5, 1.]).uv_maps);
    // Only that point's UVs moved.
    for v in [0, 1, 2, 3, 5, 6, 7, 8] {
        assert_eq!(uvs_of(&m, v), uvs_of(&off, v));
    }
}
