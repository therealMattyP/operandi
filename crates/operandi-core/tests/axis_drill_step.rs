//! The Axis Drill step's Axis Auto, Select Sliced Edges and Front Face Only
//! (booleans/BOOLEAN-TYPES.md BTY-21..25), through the Mesh Stack.
use glam::{DVec3, EulerRot};
use operandi_core::mesh_attributes::BOOLEAN_SEAM_KEY;
use operandi_core::mesh_stack::OpStatus;
use operandi_core::mesh_stack_editor::OpRef;
use operandi_core::*;
use serde_json::{Value, json};

const CORE: u32 = 0;
const TUNNEL: u32 = 1;
const STENCIL: u32 = 2;
const SLICE: u32 = 3;
const AUTO: u32 = 3;

fn cube(lo: DVec3, hi: DVec3) -> Mesh {
    Mesh::box_mesh((lo + hi) * 0.5, hi - lo, 0).unwrap()
}
fn unit() -> Mesh {
    cube(DVec3::splat(-1.), DVec3::ONE)
}
/// A flat square `half` wide each way round `at`, facing `normal`.
fn square(at: DVec3, normal: DVec3, half: f64) -> Mesh {
    let u = normal.any_orthonormal_vector() * half;
    let v = normal.cross(u);
    let points = [at - u - v, at + u - v, at + u + v, at - u + v];
    let mut m = Mesh::default();
    m.vertices.extend(points);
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
fn add_mesh(e: &mut Editor, m: Mesh) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.mesh = m.into();
    item.id
}
/// The step on `target` with `outline`: its result, or why it failed.
fn drill(target: Mesh, outline: Mesh, values: Value) -> std::result::Result<Mesh, String> {
    let mut e = Editor::default();
    let t = add_mesh(&mut e, target);
    let d = add_mesh(&mut e, outline);
    e.dispatch(Command::SelectItem(Some(t))).unwrap();
    e.synchronize_identities().unwrap();
    e.dispatch(Command::MeshOpCreate("axisDrill.meshop.item".into()))
        .unwrap();
    let stack = e.scene.item(t).unwrap().mesh_stack.as_ref().unwrap();
    let op = OpRef {
        item: t,
        op: stack.ops[0].id,
    };
    let mut values = values.as_object().unwrap().clone();
    values.insert("driver".into(), d.into());
    e.dispatch(Command::MeshOpSet { op, values }).unwrap();
    let r = e.mesh_stack.current(&e.scene, e.scene.item(t).unwrap());
    let r = r.unwrap();
    match &r.statuses[0] {
        OpStatus::Ok => Ok((*r.mesh).clone()),
        other => Err(format!("{other:?}")),
    }
}
fn area(m: &Mesh) -> f64 {
    (0..m.faces.len())
        .map(|f| {
            let p = |i: usize| m.vertices[m.faces[f].vertices[i] as usize];
            let n = m.faces[f].vertices.len();
            (1..n - 1)
                .map(|i| (p(i) - p(0)).cross(p(i + 1) - p(0)))
                .sum::<DVec3>()
                .length()
                / 2.
        })
        .sum()
}
#[track_caller]
fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} is not {b}");
}

#[test]
fn auto_drills_along_the_flat_outlines_own_direction() {
    // BTY-21: straight and slanted, facing either way; both sides are cut.
    let along = [DVec3::X, DVec3::Y, DVec3::Z, -DVec3::Y];
    let straight = along.map(|n| (n, 1.));
    let slanted = [10f64, 20., 30.].map(|degrees| {
        let turn = glam::DQuat::from_euler(EulerRot::XYZ, 0., 0., degrees.to_radians());
        (turn * DVec3::Y, 1. / degrees.to_radians().cos())
    });
    for (normal, longer) in straight.into_iter().chain(slanted) {
        let outline = square(normal * 5., normal, 0.2);
        let m = drill(unit(), outline, json!({ "mode": TUNNEL, "axis": AUTO })).unwrap();
        // Two holes of 0.4 x 0.4, longer where the drill comes in at a tilt.
        close(area(&m), 24. - 2. * 0.16 * longer);
    }
}

#[test]
fn auto_needs_one_flat_outline() {
    let err = drill(unit(), unit(), json!({ "axis": AUTO })).unwrap_err();
    assert!(err.contains("one flat outline"), "{err}");
}

#[test]
fn sliced_edges_go_into_the_named_set() {
    // BTY-22: exactly the new cut edges, in all four operations.
    let above = || square(DVec3::Y * 3., DVec3::Y, 0.5);
    for mode in [CORE, TUNNEL, STENCIL, SLICE] {
        for (front, count) in [(false, 8), (true, 4)] {
            let values = json!({ "mode": mode, "axis": 1, "selectEdges": true,
                "selectionSetName": "Rim", "frontOnly": front });
            let m = drill(unit(), above(), values).unwrap();
            let set = &m.attributes.edge_sets["Rim"];
            assert_eq!(set.len(), count, "{mode} {front}");
            for &(a, b) in set {
                let (a, b) = (m.vertices[a as usize], m.vertices[b as usize]);
                close(a.distance(b), 1.);
                close(a.y.abs(), 1.);
                close(a.x.abs().max(a.z.abs()), 0.5);
            }
        }
    }
    let m = drill(unit(), above(), json!({ "axis": 1 })).unwrap();
    // Unnamed, the edges are only in the kept seam (Select > Boolean Seam).
    let sets: Vec<&String> = m.attributes.edge_sets.keys().collect();
    assert_eq!(sets, [BOOLEAN_SEAM_KEY]);
    let values = json!({ "axis": 1, "selectEdges": true, "selectionSetName": " " });
    let err = drill(unit(), above(), values).unwrap_err();
    assert!(err.contains("Edge Selection Set name"), "{err}");
}

#[test]
fn front_face_only_cuts_the_first_side_facing_the_outline() {
    // BTY-23, whichever way the outline faces (BTY-25).
    for axis in 0..3u32 {
        let n = [DVec3::X, DVec3::Y, DVec3::Z][axis as usize];
        for facing in [n, -n] {
            let values = json!({ "mode": TUNNEL, "axis": axis, "frontOnly": true });
            let run = |at: f64| drill(unit(), square(n * at, facing, 0.5), values.clone());
            let m = run(3.).unwrap();
            close(area(&m), 23.);
            let hole = (m.vertices.iter()).filter(|v| (v.dot(n) - 1.).abs() < 1e-9);
            assert_eq!(hole.count(), 8);
            // On the minus side or inside the solid nothing is cut.
            for at in [-3., 0.] {
                let err = run(at).unwrap_err();
                assert!(err.contains("nothing changed"), "{err}");
            }
        }
    }
}

#[test]
fn front_face_only_with_auto_looks_from_either_side() {
    // BTY-24.
    for at in [3., -3.] {
        let values = json!({ "mode": TUNNEL, "axis": AUTO, "frontOnly": true });
        let m = drill(unit(), square(DVec3::Y * at, DVec3::Y, 0.5), values).unwrap();
        close(area(&m), 23.);
        let side = at.signum();
        let hole = (m.vertices.iter()).filter(|v| (v.y - side).abs() < 1e-9);
        assert_eq!(hole.count(), 8);
    }
}

#[test]
fn an_outline_on_the_side_counts_as_in_front() {
    // BTY-27: with an axis only on the plus side, with Auto on either.
    let run = |axis: u32, at: f64| {
        let values = json!({ "mode": TUNNEL, "axis": axis, "frontOnly": true });
        drill(unit(), square(DVec3::Y * at, DVec3::Y, 0.5), values)
    };
    close(area(&run(1, 1.).unwrap()), 23.);
    close(area(&run(AUTO, 1.).unwrap()), 23.);
    close(area(&run(AUTO, -1.).unwrap()), 23.);
    for (axis, at) in [(1, -1.), (1, 0.999), (AUTO, 0.999)] {
        assert!(run(axis, at).is_err(), "{axis} {at}");
    }
}

#[test]
fn of_two_stacked_cubes_only_the_nearer_is_cut() {
    // BTY-25, whatever their order in the mesh.
    let low = || cube(DVec3::new(-2., -5., -2.), DVec3::new(2., -3., 2.));
    for order in [[unit(), low()], [low(), unit()]] {
        let [mut both, second] = order;
        append_mesh(&mut both, second).unwrap();
        let whole = area(&both);
        let values = json!({ "mode": TUNNEL, "axis": 1, "frontOnly": true });
        let m = drill(both, square(DVec3::Y * 3., DVec3::Y, 0.5), values).unwrap();
        close(area(&m), whole - 1.);
        assert!((m.vertices.iter()).all(|v| v.y > -2. || v.x.abs() > 1.9));
    }
}

#[test]
fn front_face_only_works_over_several_polygons_and_an_edge() {
    // A top side of four polygons, and an outline that hangs over the edge:
    // the side polygon there only gets the cut's corners.
    let mut m = unit();
    m = {
        let mut e = Editor::default();
        let id = add_mesh(&mut e, m);
        e.synchronize_identities().unwrap();
        e.dispatch(Command::SubdividePolygons {
            options: SubdivideOptions {
                method: SubdivideMethod::Faceted,
                ..Default::default()
            },
            times: 1,
        })
        .unwrap();
        (*e.scene.item(id).unwrap().mesh).clone()
    };
    for (x, cut) in [(0., 1.), (1., 0.5)] {
        let values = json!({ "mode": TUNNEL, "axis": 1, "frontOnly": true });
        let outline = square(DVec3::new(x, 3., 0.), DVec3::Y, 0.5);
        let r = drill(m.clone(), outline, values).unwrap();
        close(area(&r), 24. - cut);
    }
}

#[test]
fn front_face_only_refuses_what_is_not_measured() {
    let values = || json!({ "mode": TUNNEL, "axis": 1, "frontOnly": true });
    let above = || square(DVec3::Y * 3., DVec3::Y, 0.5);
    // Something covers part of the outline.
    for x in [0.2, -0.9] {
        let mut m = unit();
        let part = cube(DVec3::new(x, 1.5, -0.8), DVec3::new(x + 0.6, 2., 0.8));
        append_mesh(&mut m, part).unwrap();
        let err = drill(m, above(), values()).unwrap_err();
        assert!(err.contains("part of the outline"), "{err}");
    }
    // The outline runs through a side that faces it.
    let tilted = square(DVec3::Y, DVec3::new(0.3, 1., 0.), 0.5);
    let err = drill(unit(), tilted, values()).unwrap_err();
    assert!(err.contains("clear of the mesh"), "{err}");
}

#[test]
fn an_older_steps_values_still_read() {
    // Saved before these options worked: the same keys, all off.
    let values = json!({ "mode": TUNNEL, "axis": 1, "selectEdges": false,
        "selectionSetName": "Sliced Edges", "frontOnly": false });
    let m = drill(unit(), square(DVec3::Y * 3., DVec3::Y, 0.5), values).unwrap();
    close(area(&m), 22.);
}

/// Walls along X over the lines of a (y, z) picture, from `x.0` to `x.1`.
fn walls(x: (f64, f64), lines: &[[(f64, f64); 2]]) -> Mesh {
    let mut m = Mesh::default();
    for [a, b] in lines {
        let i = m.vertices.len() as u32;
        m.vertices.extend([
            DVec3::new(x.0, a.0, a.1),
            DVec3::new(x.1, a.0, a.1),
            DVec3::new(x.1, b.0, b.1),
            DVec3::new(x.0, b.0, b.1),
        ]);
        m.faces.push(Face {
            vertices: vec![i, i + 1, i + 2, i + 3],
            uv: None,
            material: "M".into(),
            smooth: false,
            part: None,
            material_label: None,
        });
    }
    m
}

#[test]
fn front_face_only_with_a_cutter_that_is_all_lines() {
    // EOC-11: only the side facing it, and the sides a line runs into stay
    // whole. BTY-23: nothing from the minus side or from inside.
    let across = [[(0.1, -1.5), (0.1, 1.5)]];
    let ring = [(-0.4, -0.3), (-0.4, 0.6), (0.5, 0.6), (0.5, -0.3)];
    let ring = [0, 1, 2, 3].map(|i| [ring[i], ring[(i + 1) % 4]]);
    let front = json!({ "mode": SLICE, "axis": 0, "frontOnly": true });
    for x in [(0.5, 1.5), (1., 1.5), (1.2, 1.6), (-2., 2.)] {
        let m = drill(unit(), walls(x, &across), front.clone()).unwrap();
        assert_eq!((m.vertices.len(), m.faces.len()), (10, 7), "{x:?}");
        let m = drill(unit(), walls(x, &ring), front.clone()).unwrap();
        assert_eq!((m.vertices.len(), m.faces.len()), (12, 8), "{x:?}");
        close(area(&m), 24.);
    }
    for x in [(-1.5, -0.5), (-0.5, 0.5)] {
        let err = drill(unit(), walls(x, &across), front.clone()).unwrap_err();
        assert!(err.contains("doesn't reach"), "{err}");
    }
    // Two sides that face it, one behind the other, both reached.
    let mut stacked = unit();
    append_mesh(
        &mut stacked,
        cube(DVec3::new(2., -1., -1.), DVec3::new(3., 1., 1.)),
    )
    .unwrap();
    let err = drill(stacked, walls((0.5, 3.5), &across), front).unwrap_err();
    assert!(err.contains("can't tell the front side"), "{err}");
}

#[test]
fn sliced_edges_of_a_line_leave_out_what_ties_it() {
    // BTY-22 with EOC-08.
    let wall = walls((0.5, 1.5), &[[(0.1, -0.3), (0.1, 0.6)]]);
    let values = json!({ "mode": SLICE, "axis": 0, "selectEdges": true,
        "selectionSetName": "Cut" });
    let m = drill(unit(), wall, values).unwrap();
    let set = &m.attributes.edge_sets["Cut"];
    assert_eq!(set.len(), 2);
    for &(a, b) in set {
        close(m.vertices[a as usize].distance(m.vertices[b as usize]), 0.9);
    }
}
