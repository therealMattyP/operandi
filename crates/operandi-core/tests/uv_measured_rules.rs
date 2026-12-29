//! UV rules measured for the AI skills testing's third list (UVF-Q02, Q06,
//! Q07 in docs/questions/uv-findings-2026-12-24.md).
use crate::mesh_stack_tools::{add, curve_squares};
use glam::{DVec2, DVec3};
use operandi_core::*;
use serde_json::{Value, json};
use std::f64::consts::FRAC_2_PI;

/// An editor with one mesh item holding `mesh`, and its id.
fn holding(mesh: Mesh) -> (Editor, u64) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.mesh = mesh.into();
    let id = item.id;
    (e, id)
}

fn result(e: &Editor, id: u64) -> Mesh {
    let r = e.mesh_stack.current(&e.scene, e.scene.item(id).unwrap());
    (*r.unwrap().mesh).clone()
}

/// The box round every UV of `map`.
fn extent(mesh: &Mesh, map: &str) -> (DVec2, DVec2) {
    let all = mesh.uv_maps[map].iter().flatten().flatten();
    all.fold(
        (DVec2::splat(f64::MAX), DVec2::splat(f64::MIN)),
        |(lo, hi), p| (lo.min(*p), hi.max(*p)),
    )
}

/// A square with its UVs from 0.2 to 0.6.
fn square() -> Mesh {
    let at = [[0.2, 0.2], [0.6, 0.2], [0.6, 0.6], [0.2, 0.6]];
    let mut mesh = Mesh {
        vertices: at.iter().map(|p| DVec3::new(p[0], p[1], 0.)).collect(),
        faces: vec![Face {
            vertices: vec![0, 1, 2, 3],
            uv: None,
            material: "Default".into(),
            smooth: false,
            part: None,
            material_label: None,
        }]
        .into(),
        ..Default::default()
    };
    let row = at.iter().map(|&p| Some(DVec2::from_array(p))).collect();
    mesh.uv_maps.insert("Texture".into(), vec![row]);
    mesh
}

#[test]
fn transform_uv_map_offsets_then_tiles_then_turns() {
    let turn = std::f64::consts::FRAC_PI_2;
    let cases: [(Value, [f64; 4]); 9] = [
        (json!({"tile.U": 2.0}), [0.4, 1.2, 0.2, 0.6]),
        (json!({"tile.U": 0.5}), [0.1, 0.3, 0.2, 0.6]),
        (json!({"tile.U": -1.0}), [-0.6, -0.2, 0.2, 0.6]),
        (json!({"tile.U": 0.0, "tile.W": 2.0}), [0.2, 0.6, 0.2, 0.6]),
        (json!({"offset.U": 0.1}), [0.3, 0.7, 0.2, 0.6]),
        (
            json!({"tile.U": 2.0, "offset.U": 0.1}),
            [0.6, 1.4, 0.2, 0.6],
        ),
        (json!({"angle": turn}), [-0.6, -0.2, 0.2, 0.6]),
        (
            json!({"angle": turn, "rotCentre": true}),
            [0.4, 0.8, 0.2, 0.6],
        ),
        (
            json!({"tile.U": 2.0, "angle": turn}),
            [-0.6, -0.2, 0.4, 1.2],
        ),
    ];
    for (values, [u0, u1, v0, v1]) in cases {
        let (mut e, id) = holding(square());
        add(&mut e, id, "pmodel.transformMap", values.clone());
        let (lo, hi) = extent(&result(&e, id), "Texture");
        let (want_lo, want_hi) = (DVec2::new(u0, v0), DVec2::new(u1, v1));
        assert!(
            lo.distance(want_lo) < 1e-9 && hi.distance(want_hi) < 1e-9,
            "{values}: {lo} {hi}"
        );
    }
    let (mut e, id) = holding(square());
    let all = json!({"tile.U": 2.0, "offset.U": 0.1, "offset.V": 0.05, "angle": turn / 3.});
    add(&mut e, id, "pmodel.transformMap", all);
    let corner = result(&e, id).uv_maps["Texture"][0][0].unwrap();
    assert!(corner.distance(DVec2::new(0.3946, 0.5165)) < 1e-4);
}

/// A mesh with one curve.
fn curve() -> Mesh {
    curve_squares(&[DVec3::ZERO], false)
}

#[test]
fn curve_sweep_makes_uvs_at_the_measured_steps() {
    let values = json!({"steps": 6, "capMode": 3});
    let (mut e, id) = holding(curve());
    add(&mut e, id, "curve.sweep", values);
    let mesh = result(&e, id);
    let (lo, hi) = extent(&mesh, "Texture");
    // Six sections of 6/7, eight walls of 7/8.
    assert!(hi.length() < 1e-9, "{hi}");
    assert!(lo.distance(DVec2::new(-7., -36. / 7.)) < 1e-9, "{lo}");
    // No wall lies over another: each is 7/8 wide.
    for (f, row) in mesh.uv_maps["Texture"].iter().enumerate() {
        if mesh.is_polyline(f) || row.len() != 4 {
            continue;
        }
        let u: Vec<f64> = row.iter().map(|p| p.unwrap().x).collect();
        let wide =
            u.iter().copied().fold(f64::MIN, f64::max) - u.iter().copied().fold(f64::MAX, f64::min);
        assert!((wide - 7. / 8.).abs() < 1e-9, "{wide}");
    }
    let named = json!({"uvMap": "Tube"});
    let (mut e, id) = holding(curve());
    add(&mut e, id, "curve.sweep", named);
    assert_eq!(result(&e, id).uv_maps.keys().collect::<Vec<_>>(), ["Tube"]);
    let (mut e, id) = holding(curve());
    add(&mut e, id, "curve.sweep", json!({"uvMap": ""}));
    assert!(result(&e, id).uv_maps.is_empty());
}

/// Spring shrinks a strip most across its short side, as measured, and
/// Locked keeps its outline.
#[test]
fn spring_shrinks_the_island_and_locked_keeps_its_outline() {
    use operandi_core::uv_relax::{RelaxBoundary, RelaxMode, RelaxOptions, relax_mesh};
    let (across, along) = (8, 24);
    let place = |i: usize, j: usize| DVec2::new(j as f64 / 24., i as f64 / 8. * FRAC_2_PI);
    let mut mesh = Mesh::default();
    for i in 0..=across {
        for j in 0..=along {
            mesh.vertices.push(place(i, j).extend(0.));
        }
    }
    let (mut faces, mut rows) = (Vec::new(), Vec::new());
    for i in 0..across {
        for j in 0..along {
            let corners = [(i, j), (i, j + 1), (i + 1, j + 1), (i + 1, j)];
            faces.push(Face {
                vertices: (corners.iter())
                    .map(|&(i, j)| (i * (along + 1) + j) as u32)
                    .collect(),
                uv: None,
                material: "Default".into(),
                smooth: false,
                part: None,
                material_label: None,
            });
            rows.push(corners.iter().map(|&(i, j)| Some(place(i, j))).collect());
        }
    }
    mesh.faces = faces.into();
    mesh.uv_maps.insert("Texture".into(), rows);
    let size = |boundary, iterations| {
        let options = RelaxOptions {
            mode: RelaxMode::Spring,
            iterations,
            boundary,
            ..Default::default()
        };
        let (e, _) = holding(mesh.clone());
        let relaxed = relax_mesh(&e.scene, &options, None).unwrap();
        let (lo, hi) = extent(&relaxed, "Texture");
        hi - lo
    };
    // Measured short sides: 0.563 after 10, 0.334 after 50.
    for (iterations, short) in [(10, 0.563), (50, 0.334)] {
        let s = size(RelaxBoundary::Smooth, iterations);
        assert!((s.y - short).abs() < 0.06, "{iterations}: {s}");
        assert!(s.x > 0.85 && s.x < 1., "{iterations}: {s}");
    }
    let held = size(RelaxBoundary::Locked, 50);
    assert!(held.distance(DVec2::new(1., FRAC_2_PI)) < 1e-9);
}

/// A 1 m cube whose six faces each have their own quarter of a map, laid
/// out as a cross: the four sides next to each other, seams at the ends.
fn cross_cube() -> Mesh {
    let mut mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap();
    let rows = (0..mesh.faces.len())
        .map(|f| {
            let n = mesh.normal(f).normalize();
            (mesh.faces[f].vertices.iter())
                .map(|&v| Some(cross_uv(n, mesh.vertices[v as usize])))
                .collect()
        })
        .collect();
    mesh.uv_maps.insert("Texture".into(), rows);
    mesh
}

/// Where the cross layout puts point `p` of the face looking along `n`:
/// left, front, right and back at U 0, 0.25, 0.5 and 0.75.
fn cross_uv(n: DVec3, p: DVec3) -> DVec2 {
    let (column, across) = if n.x < -0.5 {
        (0., p.z)
    } else if n.z > 0.5 {
        (1., p.x)
    } else if n.x > 0.5 {
        (2., -p.z)
    } else if n.z < -0.5 {
        (3., -p.x)
    } else {
        let row = if n.y > 0. { 2. } else { 0. };
        let up = if n.y > 0. { -p.z } else { p.z };
        return DVec2::new(1.5 + p.x, row + 0.5 + up) * 0.25;
    };
    DVec2::new(column + across + 0.5, 1.5 + p.y) * 0.25
}

/// The faces that hold only points of `old` + new ones aren't told apart
/// by number, so find the bevel's strip by its direction.
fn strip(mesh: &Mesh, toward: DVec3) -> Vec<usize> {
    (0..mesh.faces.len())
        .filter(|&f| mesh.normal(f).normalize().distance(toward.normalize()) < 0.6)
        .filter(|&f| {
            let n = mesh.normal(f).normalize();
            n.abs().max_element() < 0.999
        })
        .collect()
}

fn u_range(mesh: &Mesh, faces: &[usize]) -> (f64, f64) {
    let all = faces.iter().flat_map(|&f| &mesh.uv_maps["Texture"][f]);
    all.fold((f64::MAX, f64::MIN), |(lo, hi), uv| {
        let u = uv.unwrap().x;
        (lo.min(u), hi.max(u))
    })
}

fn beveled(edge: (u32, u32), rows: u32) -> Mesh {
    let settings = EdgeBevelSettings {
        width: 0.1,
        rows,
        depth: 100.,
        chamfer: false,
        options: EdgeBevelOptions::default(),
    };
    (edge_bevel_with(&cross_cube(), &[edge], &settings, None).unwrap()).mesh
}

/// The cube's upright edge at (`x`, `z`).
fn upright(x: f64, z: f64) -> (u32, u32) {
    let mesh = cross_cube();
    let at = |y: f64| {
        let p = DVec3::new(x, y, z);
        mesh.vertices
            .iter()
            .position(|v| v.distance(p) < 1e-9)
            .unwrap() as u32
    };
    (at(-0.5), at(0.5))
}

#[test]
fn edge_bevel_fills_the_gap_in_the_map() {
    for rows in 0..3 {
        // Front and right lie side by side: the strip fills exactly the gap.
        let mesh = beveled(upright(0.5, 0.5), 1 << rows);
        let found = strip(&mesh, DVec3::new(1., 0., 1.));
        assert_eq!(found.len(), 1 << rows, "level {rows}");
        let (lo, hi) = u_range(&mesh, &found);
        assert!(
            (lo - 0.475).abs() < 1e-9 && (hi - 0.525).abs() < 1e-9,
            "{lo} {hi}"
        );
        // Back and left are at opposite ends of the map: the strip stays
        // with one of them and runs as far past the old seam.
        let mesh = beveled(upright(-0.5, -0.5), 1 << rows);
        let found = strip(&mesh, DVec3::new(-1., 0., -1.));
        let (lo, hi) = u_range(&mesh, &found);
        let joined = |at: f64| (lo - at + 0.025).abs() < 1e-9 && (hi - at - 0.025).abs() < 1e-9;
        assert!(joined(0.) || joined(1.), "level {rows}: {lo} {hi}");
        for &f in &found {
            let (lo, hi) = u_range(&mesh, &[f]);
            let share = 0.05 / f64::from(1 << rows);
            assert!((hi - lo - share).abs() < 1e-3, "level {rows}: {lo} {hi}");
        }
    }
}

/// The cross cube minus an upright 0.4 m box running right through it.
fn drilled(cutter_map: Option<&str>) -> Mesh {
    let (mut e, id) = holding(cross_cube());
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    let mut cutter = Mesh::box_mesh(DVec3::ZERO, DVec3::new(0.4, 2., 0.4), 0).unwrap();
    if let Some(name) = cutter_map {
        // V is the height, so a wall's UVs show where it was cut.
        let rows = (cutter.faces.iter())
            .map(|f| {
                let at = |&v: &u32| cutter.vertices[v as usize];
                (f.vertices.iter().map(at))
                    .map(|p| Some(DVec2::new(p.x, p.y)))
                    .collect()
            })
            .collect();
        cutter.uv_maps.insert(name.into(), rows);
    }
    item.mesh = cutter.into();
    let driver = item.id;
    e.dispatch(Command::SelectItem(Some(id))).unwrap();
    e.dispatch(Command::Boolean(BooleanOptions {
        op: BooleanOp::Subtract,
        drive: DriveMesh::Item,
        item: Some(driver),
        children: false,
    }))
    .unwrap();
    (*e.scene.item(id).unwrap().mesh).clone()
}

#[test]
fn boolean_walls_carry_the_cutters_uvs_or_the_rims() {
    let own = |mesh: &Mesh, f: usize, v: u32| {
        cross_uv(mesh.normal(f).normalize(), mesh.vertices[v as usize])
    };
    let inside = |p: DVec3| p.x.abs() < 0.3 && p.z.abs() < 0.3;
    for cutter_map in [None, Some("Other"), Some("Texture")] {
        let mesh = drilled(cutter_map);
        let mut walls = 0;
        for (f, face) in mesh.faces.iter().enumerate() {
            let wall = (face.vertices.iter()).all(|&v| inside(mesh.vertices[v as usize]));
            walls += usize::from(wall);
            for (&v, uv) in face.vertices.iter().zip(&mesh.uv_maps["Texture"][f]) {
                let p = mesh.vertices[v as usize];
                let want = if !wall {
                    own(&mesh, f, v)
                } else if cutter_map == Some("Texture") {
                    DVec2::new(p.x, p.y)
                } else {
                    cross_uv(DVec3::Y * p.y.signum(), p)
                };
                let uv = uv.unwrap_or_else(|| panic!("{cutter_map:?}: no UV at {p}"));
                assert!(uv.distance(want) < 1e-9, "{cutter_map:?}: {p}: {uv} {want}");
            }
        }
        assert_eq!(walls, 4, "{cutter_map:?}");
    }
}
