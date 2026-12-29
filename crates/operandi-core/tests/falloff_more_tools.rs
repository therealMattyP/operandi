//! Falloff on the tools that make new geometry (spec
//! falloff-more-tools-2026-12-02, cases.json; and FAL-T-04 / FAL-B2-01 in
//! falloff-2026-11-01). Each case is a no-falloff control and a weighted
//! run on a 5×1 quad strip; results are compared by position, so point
//! and polygon order are Operandi's own.
#![cfg_attr(not(operandi_specs), allow(dead_code, unused_imports))]
use glam::DVec3;
use operandi_core::*;
use serde_json::Value;

/// Positions are compared at this many decimals (the cases are read back
/// at six).
const ROUND: f64 = 1e5;

#[cfg(operandi_specs)]
fn cases(folder: &str, list: &str) -> Vec<Value> {
    let text = std::fs::read_to_string(format!(
        "{}/specifications/{folder}",
        env!("OPERANDI_SPECS_DIR")
    ))
    .unwrap();
    let doc: Value = serde_json::from_str(&text).unwrap();
    doc[list].as_array().unwrap().clone()
}
#[cfg(operandi_specs)]
fn case(id: &str) -> Value {
    cases("falloff-more-tools-2026-12-02/cases.json", "cases")
        .into_iter()
        .chain(cases("falloff-2026-11-01/ORACLES.json", "oracles"))
        .find(|c| c["id"] == id)
        .unwrap_or_else(|| panic!("missing case {id}"))
}

fn vec3(v: &Value) -> DVec3 {
    let a: Vec<f64> = v
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_f64().unwrap())
        .collect();
    DVec3::new(a[0], a[1], a[2])
}
fn indices(v: &Value) -> Vec<u32> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_u64().unwrap() as u32)
        .collect()
}
fn rounded(p: DVec3) -> [i64; 3] {
    let r = |x: f64| {
        let v = (x * ROUND).round() as i64;
        // -0 and 0 are the same place.
        if v == 0 { 0 } else { v }
    };
    [r(p.x), r(p.y), r(p.z)]
}
type Shape = Vec<[i64; 3]>;
/// A polygon as its corner positions, started at the smallest so the
/// same polygon compares equal whatever corner it starts at.
fn shape(points: &[DVec3], ring: &[u32]) -> Shape {
    let corners: Vec<[i64; 3]> = ring.iter().map(|&v| rounded(points[v as usize])).collect();
    let start = (0..corners.len()).min_by_key(|&i| corners[i]).unwrap();
    (0..corners.len())
        .map(|k| corners[(start + k) % corners.len()])
        .collect()
}
fn shapes(points: &[DVec3], polygons: &[Vec<u32>], which: Option<&[u32]>) -> Vec<Shape> {
    let mut out: Vec<Shape> = match which {
        Some(list) => list
            .iter()
            .map(|&f| shape(points, &polygons[f as usize]))
            .collect(),
        None => polygons.iter().map(|r| shape(points, r)).collect(),
    };
    out.sort();
    out
}

fn input_mesh(c: &Value) -> Mesh {
    let input = &c["input"];
    Mesh {
        vertices: input["points"]
            .as_array()
            .unwrap()
            .iter()
            .map(vec3)
            .collect(),
        faces: input["polygons"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| Face {
                vertices: indices(r),
                uv: None,
                material: Default::default(),
                smooth: false,
                part: None,
                material_label: None,
            })
            .collect(),
        ..Default::default()
    }
}

/// The case's falloff, `None` for a control.
fn falloff(c: &Value) -> Option<Falloff> {
    // The new cases name it `falloff: {type, start, end}`; the older
    // oracles keep start/end beside `falloff: "linear"`.
    let f = &c["falloff"];
    let (start, end) = if f.is_object() {
        (&f["start"], &f["end"])
    } else if f.as_str().is_some_and(|s| s.eq_ignore_ascii_case("linear")) {
        let s = &c["settings"];
        if s["start"].is_null() {
            (&s["Start m"], &s["End m"])
        } else {
            (&s["start"], &s["end"])
        }
    } else {
        let s = &c["settings"];
        if s["falloff"]
            .as_str()
            .is_some_and(|s| s.eq_ignore_ascii_case("linear"))
        {
            if s["start"].is_null() {
                (&s["Start m"], &s["End m"])
            } else {
                (&s["start"], &s["end"])
            }
        } else {
            return None;
        }
    };
    Some(
        LinearFalloff {
            start: vec3(start),
            end: vec3(end),
            ..Default::default()
        }
        .into(),
    )
}

/// An editor on the case's input with its falloff active and `mode` on.
fn editor(c: &Value, mode: Mode) -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = input_mesh(c).into();
    e.dispatch(Command::Mode(mode)).unwrap();
    if let Some(f) = falloff(c) {
        e.dispatch(Command::SpatialFalloff(Some(f))).unwrap();
    }
    e
}

/// Activate `tool`, preview the values `edit` sets and drop the tool.
fn run(e: &mut Editor, tool: Tool, edit: impl FnOnce(&mut Parameters)) {
    e.dispatch(Command::Activate(tool)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    edit(&mut p);
    e.dispatch(Command::Preview(p)).unwrap();
    e.dispatch(Command::Drop).unwrap();
}

/// The result's polygons (and selected polygons) match the case's.
fn same_polygons(e: &Editor, c: &Value, check_selection: bool) {
    let mesh = &e.scene.active().unwrap().mesh;
    let got_rings: Vec<Vec<u32>> = mesh.faces.iter().map(|f| f.vertices.clone()).collect();
    let want = &c["expected"];
    let want_points: Vec<DVec3> = want["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(vec3)
        .collect();
    let want_rings: Vec<Vec<u32>> = want["polygons"]
        .as_array()
        .unwrap()
        .iter()
        .map(indices)
        .collect();
    let id = c["id"].as_str().unwrap();
    assert_eq!(
        shapes(&mesh.vertices, &got_rings, None),
        shapes(&want_points, &want_rings, None),
        "{id}: polygons"
    );
    if check_selection {
        let selected = want
            .get("selection")
            .map_or(&want["sel_polygons"], |s| &s["sel_polygons"]);
        assert_eq!(
            shapes(&mesh.vertices, &got_rings, Some(&e.scene.selection.faces)),
            shapes(&want_points, &want_rings, Some(&indices(selected))),
            "{id}: selected polygons"
        );
    }
}

fn select_all_polygons(e: &mut Editor, c: &Value) {
    e.scene.selection.faces = indices(&c["selection"]).into();
}

/// FOM-02: Smooth Shift's Shift is weighed per point; zero-weight points
/// are still made, on their originals.
#[test]
#[cfg(operandi_specs)]
fn fom02_smooth_shift_weighs_shift() {
    for id in [
        "FOM-smoothshift-shift-control",
        "FOM-smoothshift-shift-linear",
    ] {
        let c = case(id);
        let mut e = editor(&c, Mode::Polygon);
        select_all_polygons(&mut e, &c);
        run(&mut e, Tool::SmoothShift, |p| p.smooth_shift.offset = 0.5);
        same_polygons(&e, &c, true);
    }
}

/// FOM-02: Smooth Shift's Scale ignores the falloff: the weighted run
/// matches the control. (Where Scale centres is Operandi's own rule,
/// Q-SS-04, so the result is compared with Operandi's control, not the
/// reference's.)
#[test]
#[cfg(operandi_specs)]
fn fom02_smooth_shift_scale_ignores_falloff() {
    let result = |id: &str| {
        let c = case(id);
        let mut e = editor(&c, Mode::Polygon);
        select_all_polygons(&mut e, &c);
        run(&mut e, Tool::SmoothShift, |p| p.smooth_shift.scale = 0.5);
        e.scene.active().unwrap().mesh.clone()
    };
    assert_eq!(
        result("FOM-smoothshift-scale-control"),
        result("FOM-smoothshift-scale-linear")
    );
}

/// FOM-03: Thicken weighs Shift the same way, back faces included.
#[test]
#[cfg(operandi_specs)]
fn fom03_thicken_weighs_shift() {
    for id in ["FOM-thicken-control", "FOM-thicken-linear"] {
        let c = case(id);
        let mut e = editor(&c, Mode::Polygon);
        select_all_polygons(&mut e, &c);
        run(&mut e, Tool::Thicken, |p| p.smooth_shift.offset = 0.5);
        same_polygons(&e, &c, true);
    }
}

/// FOM-04: Inset is weighed per corner; polygons with a zero-weight
/// corner are left out and stay selected.
#[test]
#[cfg(operandi_specs)]
fn fom04_inset_weighs_each_corner() {
    for id in ["FOM-inset-control", "FOM-inset-linear"] {
        let c = case(id);
        let mut e = editor(&c, Mode::Polygon);
        select_all_polygons(&mut e, &c);
        run(&mut e, Tool::Inset, |p| p.inset = 0.1);
        same_polygons(&e, &c, true);
    }
}

/// FOM-05: Shift moves each polygon by its mean corner weight, with
/// Inset's topology rule.
#[test]
#[cfg(operandi_specs)]
fn fom05_shift_weighs_each_polygon() {
    for id in ["FOM-shift-control", "FOM-shift-linear"] {
        let c = case(id);
        let mut e = editor(&c, Mode::Polygon);
        select_all_polygons(&mut e, &c);
        run(&mut e, Tool::Shift, |p| p.shift = 0.5);
        same_polygons(&e, &c, true);
    }
}

/// FOM-06 (and FAL-T-04 / FAL-B2-01): Extrude weighs each point's share
/// of the Shift and leaves out every polygon with a zero-weight corner;
/// the left-out polygons stay selected with the caps.
#[test]
#[cfg(operandi_specs)]
fn fom06_extrude_leaves_out_zero_corner_polygons() {
    for id in [
        "FOM-extrude-mixed-control",
        "FOM-extrude-mixed-linear",
        "FOM-extrude-mixed-ctrl-start13-linear",
    ] {
        let c = case(id);
        let mut e = editor(&c, Mode::Polygon);
        select_all_polygons(&mut e, &c);
        run(&mut e, Tool::Extrude, |p| p.extent = DVec3::Z);
        same_polygons(&e, &c, true);
    }
    for id in [
        "FAL-O-F2-01-w1",
        "FAL-O-F2-01-w0.5",
        "FAL-O-F2-01-w0.1",
        "FAL-O-F2-01-w0.01",
        "FAL-O-F2-01-w0",
    ] {
        let c = case(id);
        let mut e = editor(&c, Mode::Polygon);
        e.scene.selection.faces = vec![0, 1].into();
        run(&mut e, Tool::Extrude, |p| p.extent = DVec3::Z);
        same_polygons(&e, &c, true);
    }
}

/// With every selected polygon left out, Extrude changes nothing and says
/// why.
#[test]
fn extrude_with_only_zero_weight_polygons_changes_nothing() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = Mesh {
        vertices: vec![
            DVec3::new(0., 0., 0.),
            DVec3::new(1., 0., 0.),
            DVec3::new(1., 1., 0.),
            DVec3::new(0., 1., 0.),
        ],
        faces: vec![Face {
            vertices: vec![0, 1, 2, 3],
            uv: None,
            material: Default::default(),
            smooth: false,
            part: None,
            material_label: None,
        }]
        .into(),
        ..Default::default()
    }
    .into();
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    e.scene.selection.faces = vec![0].into();
    // Weight 0 at x = 1: two corners are zero.
    e.dispatch(Command::SpatialFalloff(Some(
        LinearFalloff {
            start: DVec3::new(-1., 0., 0.),
            end: DVec3::X,
            ..Default::default()
        }
        .into(),
    )))
    .unwrap();
    let before = e.scene.active().unwrap().mesh.clone();
    e.dispatch(Command::Activate(Tool::Extrude)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.extent = DVec3::Z;
    let _ = e.dispatch(Command::Preview(p));
    e.dispatch(Command::Drop).unwrap();
    assert_eq!(e.scene.active().unwrap().mesh, before);
}

/// A weighted Extrude undoes in one step and redoes to the same mesh.
#[test]
fn weighted_extrude_undo_redo() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let ring = |v: Vec<u32>| Face {
        vertices: v,
        uv: None,
        material: Default::default(),
        smooth: false,
        part: None,
        material_label: None,
    };
    e.scene.active_mut().unwrap().mesh = Mesh {
        vertices: vec![
            DVec3::new(-1., 0., 0.),
            DVec3::new(0., 0., 0.),
            DVec3::new(1., 0., 0.),
            DVec3::new(-1., 1., 0.),
            DVec3::new(0., 1., 0.),
            DVec3::new(1., 1., 0.),
        ],
        faces: vec![ring(vec![0, 1, 4, 3]), ring(vec![1, 2, 5, 4])].into(),
        ..Default::default()
    }
    .into();
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    e.scene.selection.faces = vec![0, 1].into();
    e.dispatch(Command::SpatialFalloff(Some(
        LinearFalloff {
            start: DVec3::new(-1., 0., 0.),
            end: DVec3::new(3., 0., 0.),
            ..Default::default()
        }
        .into(),
    )))
    .unwrap();
    let before = e.scene.active().unwrap().mesh.clone();
    run(&mut e, Tool::Extrude, |p| p.extent = DVec3::Z);
    let after = e.scene.active().unwrap().mesh.clone();
    // Weight 0.5 at x = 1: the right edge rises half as far.
    assert!(
        after
            .vertices
            .iter()
            .any(|q| q.distance(DVec3::new(1., 0., 0.5)) < 1e-9)
    );
    assert!(
        after
            .vertices
            .iter()
            .any(|q| q.distance(DVec3::new(-1., 0., 1.)) < 1e-9)
    );
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.active().unwrap().mesh, before);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(e.scene.active().unwrap().mesh, after);
}

fn pairs(v: &Value) -> Vec<(u32, u32)> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|p| (p[0].as_u64().unwrap() as u32, p[1].as_u64().unwrap() as u32))
        .collect()
}

/// The case's selected edges (a list, or `sel_edges` of the older oracles).
fn case_edges(c: &Value) -> Vec<(u32, u32)> {
    let s = &c["selection"];
    pairs(if s.is_array() { s } else { &s["sel_edges"] })
}

/// The selected edges after the tool match the case's, by position.
fn same_selected_edges(e: &Editor, c: &Value) {
    let mesh = &e.scene.active().unwrap().mesh;
    let want = &c["expected"];
    let wp: Vec<DVec3> = want["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(vec3)
        .collect();
    let key = |a: DVec3, b: DVec3| {
        let (a, b) = (rounded(a), rounded(b));
        if a < b { (a, b) } else { (b, a) }
    };
    let mut got: Vec<_> = e
        .scene
        .selection
        .edges
        .iter()
        .map(|&(a, b)| key(mesh.vertices[a as usize], mesh.vertices[b as usize]))
        .collect();
    let listed = want
        .get("selection")
        .map_or(&want["sel_edges"], |s| &s["sel_edges"]);
    let mut wanted: Vec<_> = pairs(listed)
        .into_iter()
        .map(|(a, b)| key(wp[a as usize], wp[b as usize]))
        .collect();
    got.sort();
    wanted.sort();
    assert_eq!(got, wanted, "{}: selected edges", c["id"]);
}

/// FOM-07: Edge Extend weighs Offset per end point (a zero-weight end
/// still gets its point, on the original) and leaves out edges whose two
/// ends are zero; Shift and Inset aren't weighed.
#[test]
#[cfg(operandi_specs)]
fn fom07_edge_extend_weighs_offset_only() {
    let check = |id: &str, edit: &dyn Fn(&mut Parameters)| {
        let c = case(id);
        let mut e = editor(&c, Mode::Edge);
        e.scene.selection.edges = case_edges(&c).into();
        run(&mut e, Tool::EdgeExtend, edit);
        same_polygons(&e, &c, false);
        same_selected_edges(&e, &c);
    };
    for id in [
        "FOM-edge-extend-offY-control",
        "FOM-edge-extend-offY-linear",
    ] {
        check(id, &|p| p.delta = DVec3::Y);
    }
    for id in [
        "FOM-edge-extend-shift-inset-control",
        "FOM-edge-extend-shift-inset-linear",
    ] {
        // Shift 0.5 out in the strip's plane, Inset 0.2 against its normal
        // (FOM-10).
        check(id, &|p| {
            p.inset = 0.2;
            p.shift = 0.5;
        });
    }
}

/// FAL-B3-01: Edge Extrude scales Width and Extrude by each end point's
/// weight; edges with two zero-weight ends aren't extruded and stay
/// selected beside the ridges. (The reference also leaves unused points
/// where those edges were; Operandi makes none.)
#[test]
#[cfg(operandi_specs)]
fn fal_b3_01_edge_extrude_weighs_each_end() {
    for id in [
        "FAL-O-F3-edge-extrude-control",
        "FAL-O-F3-edge-extrude-linear",
    ] {
        let c = case(id);
        let mut e = editor(&c, Mode::Edge);
        e.scene.selection.edges = case_edges(&c).into();
        run(&mut e, Tool::EdgeExtrude, |p| {
            p.inset = 0.2;
            p.shift = 1.;
        });
        same_polygons(&e, &c, false);
        same_selected_edges(&e, &c);
    }
}

/// BF-04 (FAL-O-F3-edge-extrude-border-linear): border edges running into
/// a zero-weight end extrude (no longer refused): at that end the new
/// polygons use the original point, so nothing has zero length or area,
/// and the edges with two zero-weight ends stay selected. (Border edges
/// get Operandi's ridge, Q-EX-03, so the geometry isn't the reference's.)
#[test]
#[cfg(operandi_specs)]
fn bf04_edge_extrude_reuses_the_point_at_a_zero_weight_end() {
    let c = case("FAL-O-F3-edge-extrude-border-linear");
    let mut e = editor(&c, Mode::Edge);
    e.scene.selection.edges = case_edges(&c).into();
    let before = e.scene.active().unwrap().mesh.vertices.clone();
    e.dispatch(Command::Activate(Tool::EdgeExtrude)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    (p.inset, p.shift) = (0.2, 1.);
    e.dispatch(Command::Preview(p)).unwrap();
    let error = e.session.live.as_ref().unwrap().preview_error.clone();
    assert_eq!(error, None, "refused");
    e.dispatch(Command::Drop).unwrap();
    let mesh = &e.scene.active().unwrap().mesh;
    mesh.validate().unwrap();
    assert!(mesh.faces.len() > 5, "extruded");
    // One point at x = 3 on the border: the original, no copy beside it.
    let at3 = DVec3::new(3., 0., 0.);
    assert!(before.iter().any(|p| p.distance(at3) < 1e-9));
    let n = mesh
        .vertices
        .iter()
        .filter(|p| p.distance(at3) < 1e-9)
        .count();
    assert_eq!(n, 1);
    for f in 0..mesh.faces.len() {
        assert_ne!(mesh.normal(f), DVec3::ZERO, "polygon {f} has no area");
    }
    let edge = |a: DVec3, b: DVec3| {
        let k = |p: DVec3| {
            mesh.vertices
                .iter()
                .position(|q| q.distance(p) < 1e-9)
                .unwrap() as u32
        };
        let (a, b) = (k(a), k(b));
        (a.min(b), a.max(b))
    };
    for (a, b) in [(3., 4.), (4., 5.)] {
        let e2 = edge(DVec3::new(a, 0., 0.), DVec3::new(b, 0., 0.));
        assert!(
            e.scene.selection.edges.contains(&e2),
            "{e2:?} stays selected"
        );
    }
}

/// FOM-08: Vertex Slide slides each point its weight's share of the
/// distance; zero-weight points stay.
#[test]
#[cfg(operandi_specs)]
fn fom08_vertex_slide_weighs_each_point() {
    for id in [
        "FOM-vertex-slide-dist-control",
        "FOM-vertex-slide-dist-linear",
    ] {
        let c = case(id);
        let mut e = editor(&c, Mode::Vertex);
        e.scene.selection.vertices = indices(&c["selection"]).into();
        run(&mut e, Tool::VertexSlide, |p| {
            p.delta = -DVec3::X;
            p.shift = 0.25;
            p.edge_slide_distance = true;
        });
        same_polygons(&e, &c, false);
    }
}

/// FOM-10: Vertex Slide keeps merging under a falloff. A point merges
/// when its weighted slide lands it on the neighbour it slides toward
/// (Distance 1). The `d2` cases (sliding past the neighbour with Stop off)
/// aren't about the falloff and differ without it too: Operandi's Loop
/// Slide refuses that Distance (FOM-Q03, an ES-05 deviation to fix
/// separately).
#[test]
#[cfg(operandi_specs)]
fn fom10_vertex_slide_merges_under_falloff() {
    for kind in ["control", "linear"] {
        let c = case(&format!("FOM-vslide-merge-d1-{kind}"));
        let mut e = editor(&c, Mode::Vertex);
        e.scene.selection.vertices = indices(&c["selection"]).into();
        let distance = c["options"]["dist"].as_f64().unwrap();
        let merge = c["options"]["merge"] == 1;
        run(&mut e, Tool::VertexSlide, |p| {
            p.delta = -DVec3::X;
            p.shift = distance;
            p.edge_slide_distance = true;
            p.vertex_slide_merge = merge;
        });
        same_polygons(&e, &c, false);
    }
}

/// FOM-09: Edge Relax weighs only Offset, per point: a zero-weight point
/// lands where the relax without Offset puts it, a weight-1 point where
/// the full Offset does. (The measured zig-zag row isn't a bevel strip,
/// which is all Operandi's Edge Relax takes, so a bevel strip stands in.)
#[test]
fn fom09_edge_relax_weighs_offset_only() {
    let c = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap();
    let top_front = c
        .edges()
        .into_iter()
        .find(|&(a, b)| {
            let (p, q) = (c.vertices[a as usize], c.vertices[b as usize]);
            p.y > 0.4 && q.y > 0.4 && p.z > 0.4 && q.z > 0.4
        })
        .unwrap();
    let (flat, _) = edge_bevel_geometry(&c, &[top_front], 0.2, 3, 0., false).unwrap();
    let rows: Vec<(u32, u32)> = flat
        .edges()
        .into_iter()
        .filter(|&(a, b)| {
            let (p, q) = (flat.vertices[a as usize], flat.vertices[b as usize]);
            (p.x - q.x).abs() > 0.9 && p.y > 0.29 && p.z > 0.29
        })
        .collect();
    let relaxed = edge_relax_geometry(&flat, &rows, 0.).unwrap();
    let wider = edge_relax_geometry(&flat, &rows, 0.05).unwrap();
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = flat.clone().into();
    e.dispatch(Command::Mode(Mode::Edge)).unwrap();
    e.scene.selection.edges = rows.clone().into();
    // Weight 1 at x = -0.5 falling to 0 at x = 0.5: the strip's two ends.
    e.dispatch(Command::SpatialFalloff(Some(
        LinearFalloff {
            start: DVec3::new(-0.5, 0., 0.),
            end: DVec3::new(0.5, 0., 0.),
            ..Default::default()
        }
        .into(),
    )))
    .unwrap();
    run(&mut e, Tool::EdgeRelax, |p| p.shift = 0.05);
    let got = &e.scene.active().unwrap().mesh;
    for v in 0..flat.vertices.len() {
        let x = flat.vertices[v].x;
        let want = if x < 0. {
            wider.vertices[v]
        } else {
            relaxed.vertices[v]
        };
        assert!(got.vertices[v].distance(want) < 1e-9, "point {v}");
    }
}
