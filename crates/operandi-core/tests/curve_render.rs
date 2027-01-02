//! Render Curves (render/curve_render.rs, curve_tubes.rs): its rows, undo,
//! save and reopen, and the tubes' shapes, rule by rule (CRV-nn).
use glam::DVec3;
use operandi_core::channels::{self, Target};
use operandi_core::curve_render::{CurveRender, CurveUnits};
use operandi_core::curve_tubes::{CurveTubes, curve_tubes};
use operandi_core::*;

/// A mesh of one curve through `points`.
fn curve(points: &[[f64; 3]], kind: CurveKind, closed: bool) -> Mesh {
    let mut mesh = Mesh {
        vertices: points.iter().map(|p| DVec3::from(*p)).collect(),
        ..Default::default()
    };
    mesh.faces.push(Face {
        vertices: (0..points.len() as u32).collect(),
        uv: None,
        material: Default::default(),
        smooth: false,
        part: None,
        material_label: None,
    });
    let line = PolygonRepresentation::Polyline {
        closed,
        curve: kind,
    };
    mesh.attributes.representations.push(line);
    mesh
}

const LINE: [[f64; 3]; 2] = [[0.0; 3], [2.0, 0.0, 0.0]];
const CORNER: [[f64; 3]; 3] = [[0.0; 3], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]];
const SMOOTH: CurveKind = CurveKind::Curve {
    start_control: false,
    end_control: false,
};

fn look(change: impl FnOnce(&mut CurveRender)) -> CurveRender {
    let mut look = CurveRender {
        enable: true,
        radius: 0.1,
        ..Default::default()
    };
    change(&mut look);
    look
}

fn tubes(mesh: &Mesh, look: &CurveRender) -> Option<CurveTubes> {
    curve_tubes(mesh, look, &|_| look.radius)
}

/// The volume inside the surface: positive when every polygon faces out.
fn volume(mesh: &Mesh) -> f64 {
    let fan = |f: &Face| {
        let p: Vec<DVec3> = (f.vertices.iter())
            .map(|&v| mesh.vertices[v as usize])
            .collect();
        (1..p.len() - 1)
            .map(|k| p[0].dot(p[k].cross(p[k + 1])) / 6.0)
            .sum::<f64>()
    };
    mesh.faces.iter().map(fan).sum()
}

/// Every edge is used once each way: nothing for light to leak through, and
/// a Section Cut can fill it.
fn assert_closed(mesh: &Mesh) {
    let mut edges = std::collections::HashMap::new();
    for f in &mesh.faces {
        for (k, &a) in f.vertices.iter().enumerate() {
            let b = f.vertices[(k + 1) % f.vertices.len()];
            *edges.entry((a, b)).or_insert(0) += 1;
        }
    }
    for (&(a, b), &n) in &edges {
        assert_eq!(n, 1, "edge {a} {b}");
        assert_eq!(edges.get(&(b, a)), Some(&1), "edge {a} {b} is open");
    }
}

/// How many holes go through one closed surface: 1 for a ring, 0 for a tube
/// with ends (Euler's formula).
fn holes(mesh: &Mesh) -> i64 {
    let edges: usize = mesh.faces.iter().map(|f| f.vertices.len()).sum();
    let used: std::collections::HashSet<u32> =
        mesh.faces.iter().flat_map(|f| f.vertices.clone()).collect();
    1 - (used.len() as i64 - edges as i64 / 2 + mesh.faces.len() as i64) / 2
}

fn reach(mesh: &Mesh) -> (DVec3, DVec3) {
    let p = &mesh.vertices;
    let low = p.iter().copied().fold(DVec3::INFINITY, DVec3::min);
    (low, p.iter().copied().fold(DVec3::NEG_INFINITY, DVec3::max))
}

fn to_line(p: DVec3, [a, b]: [DVec3; 2]) -> f64 {
    let t = ((p - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
    p.distance(a.lerp(b, t))
}

#[test]
fn crv_01_the_rows_start_as_measured() {
    let c = CurveRender::default();
    assert!(!c.enable && !c.polygon_tubes);
    assert_eq!((c.units, c.radius, c.sides), (CurveUnits::Meters, 0.05, 8));
    assert_eq!((c.start, c.end), (0.0, 1.0));
    assert!(tubes(&curve(&LINE, CurveKind::Line, false), &c).is_none());
}

#[test]
fn crv_02_every_kind_of_curve_gets_a_tube_and_polygons_do_not() {
    let four = [[0.0; 3], [0.0, 1.0, 0.0], [1.0, 1.0, 0.0], [1.0, 0.0, 0.0]];
    for kind in [
        CurveKind::Line,
        SMOOTH,
        CurveKind::Bezier,
        CurveKind::BSpline,
    ] {
        let made = tubes(&curve(&four, kind, false), &look(|_| {})).unwrap();
        assert_closed(&made.mesh);
        assert!(volume(&made.mesh) > 0.0, "{kind:?} faces out");
    }
    let cube = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap();
    assert!(tubes(&cube, &look(|_| {})).is_none());
}

#[test]
fn crv_05_a_round_tube_ends_in_half_balls_and_rounds_its_corners() {
    let made = tubes(&curve(&LINE, CurveKind::Line, false), &look(|_| {})).unwrap();
    let (low, high) = reach(&made.mesh);
    assert!((low.x + 0.1).abs() < 1e-9 && (high.x - 2.1).abs() < 1e-9);
    let bent = tubes(&curve(&CORNER, CurveKind::Line, false), &look(|_| {})).unwrap();
    assert_closed(&bent.mesh);
    let corner = CORNER.map(DVec3::from);
    for p in &bent.mesh.vertices {
        let off = to_line(*p, [corner[0], corner[1]]).min(to_line(*p, [corner[1], corner[2]]));
        assert!(off < 0.1 + 1e-9, "no point past the radius: {p} is {off}");
    }
    assert_eq!(bent.normals.len(), bent.mesh.faces.len());
    for n in bent.normals.iter().flatten() {
        assert!((n.length() - 1.0).abs() < 1e-9);
    }
    // Inside, the two halves meet in one line: their volume is that of two
    // straight tubes to the corner, a quarter ball and the ends. No part of
    // the surface lies in another.
    let share = volume(&bent.mesh)
        / (std::f64::consts::PI * 0.01 * 2.0
            + std::f64::consts::PI * 0.004 / 3.0
            + (std::f64::consts::PI / 3.0 - 4.0 / 3.0) * 0.001);
    assert!((0.97..1.0).contains(&share), "{share}");
    // Round outside: the corner's tip is one radius off, not the 1.41 of a
    // pointed one.
    let tip = DVec3::new(1.0, -1.0, 0.0).normalize();
    let furthest = (bent.mesh.vertices.iter())
        .map(|p| (*p - corner[1]).dot(tip))
        .fold(0.0, f64::max);
    assert!((furthest - 0.1).abs() < 1e-3, "{furthest}");
}

#[test]
fn crv_05_a_polygon_tube_has_flat_ends_and_pointed_corners() {
    let square = look(|l| {
        l.polygon_tubes = true;
        l.sides = 4;
    });
    let made = tubes(&curve(&LINE, CurveKind::Line, false), &square).unwrap();
    assert_closed(&made.mesh);
    assert_eq!((made.mesh.vertices.len(), made.mesh.faces.len()), (8, 6));
    let (low, high) = reach(&made.mesh);
    assert_eq!((low.x, high.x), (0.0, 2.0), "ends at the end points");
    for p in &made.mesh.vertices {
        assert!((DVec3::new(0.0, p.y, p.z).length() - 0.1).abs() < 1e-9);
    }
    // A prism of that square: its corners are on the radius.
    assert!((volume(&made.mesh) - 2.0 * 0.02).abs() < 1e-9);
    let bent = tubes(&curve(&CORNER, CurveKind::Line, false), &square).unwrap();
    assert_closed(&bent.mesh);
    // Each side goes on to the corner, so the two halves are as long as the
    // line: 1 m each.
    assert!((volume(&bent.mesh) - 2.0 * 0.02).abs() < 1e-9);
}

#[test]
fn crv_08_start_and_end_go_by_length() {
    // Nine tenths of this curve's length is in its second half.
    let uneven = [[0.0; 3], [0.2, 0.0, 0.0], [2.0, 0.0, 0.0]];
    for kind in [CurveKind::Line, SMOOTH] {
        let middle = look(|l| {
            (l.start, l.end, l.polygon_tubes) = (0.25, 0.75, true);
        });
        let made = tubes(&curve(&uneven, kind, false), &middle).unwrap();
        let (low, high) = reach(&made.mesh);
        assert!((low.x - 0.5).abs() < 1e-6, "{kind:?}: {low}");
        assert!((high.x - 1.5).abs() < 1e-6, "{kind:?}: {high}");
        let back = look(|l| (l.start, l.end) = (0.75, 0.25));
        assert!(tubes(&curve(&uneven, kind, false), &back).is_none());
    }
}

#[test]
fn crv_10_a_closed_curve_closes_and_a_part_of_it_has_ends() {
    let square = [[0.0; 3], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]];
    for kind in [CurveKind::Line, SMOOTH, CurveKind::BSpline] {
        for polygons in [false, true] {
            let shape = look(|l| l.polygon_tubes = polygons);
            let whole = tubes(&curve(&square, kind, true), &shape).unwrap().mesh;
            assert_closed(&whole);
            assert!(volume(&whole) > 0.0);
            assert_eq!(holes(&whole), 1, "{kind:?}");
            let part = CurveRender { end: 0.5, ..shape };
            let half = tubes(&curve(&square, kind, true), &part).unwrap().mesh;
            assert_closed(&half);
            assert_eq!(holes(&half), 0, "{kind:?}");
        }
    }
}

/// Where a polygon tube's first corner is, seen from its first point.
fn first_corner(points: &[[f64; 3]], kind: CurveKind, shape: &CurveRender) -> DVec3 {
    let made = tubes(&curve(points, kind, false), shape).unwrap().mesh;
    let ring = &made.vertices[..shape.sides as usize];
    let middle = ring.iter().sum::<DVec3>() / f64::from(shape.sides);
    (ring[0] - middle).normalize()
}

#[test]
fn crv_20_the_first_corner_lies_along_the_items_x_axis() {
    let shape = look(|l| (l.polygon_tubes, l.sides) = (true, 3));
    for (to, corner) in [
        ([0.0, 1.0, 0.0], DVec3::X),
        ([0.0, -1.0, 0.0], DVec3::X),
        ([0.0, 0.0, 1.0], DVec3::X),
        ([0.0, 0.0, -1.0], DVec3::X),
        ([1.0, 0.0, 0.0], DVec3::Y),
        // X pressed square to the line.
        ([1.0, 1.0, 0.0], DVec3::new(1.0, -1.0, 0.0).normalize()),
        // 0.06 degrees off X: the X rule again.
        ([1.0, 0.001, 0.0], DVec3::NEG_Y),
    ] {
        let found = first_corner(&[[0.0; 3], to], CurveKind::Line, &shape);
        assert!(found.distance(corner) < 0.01, "{to:?}: {found}");
    }
}

#[test]
fn crv_22_moving_the_start_does_not_turn_the_sides() {
    // Two turns of a spiral.
    let points: Vec<[f64; 3]> = (0..=24)
        .map(|i| {
            let a = f64::from(i) * std::f64::consts::TAU / 12.0;
            [a.cos(), f64::from(i) * 0.1, a.sin()]
        })
        .collect();
    let at = |start: f64| {
        let shape = look(|l| (l.polygon_tubes, l.start) = (true, start));
        first_corner(&points, SMOOTH, &shape)
    };
    // The corner follows the curve: never a jump as the start moves on.
    for i in 0..90 {
        let turned = at(f64::from(i) * 0.01).angle_between(at(f64::from(i + 1) * 0.01));
        assert!(turned.to_degrees() < 10.0, "at {i} %: {turned}");
    }
    // And it is the corner the whole tube has there.
    let shape = look(|l| l.polygon_tubes = true);
    let whole = tubes(&curve(&points, SMOOTH, false), &shape).unwrap().mesh;
    let half = look(|l| (l.polygon_tubes, l.start) = (true, 0.5));
    let half = tubes(&curve(&points, SMOOTH, false), &half).unwrap().mesh;
    let end = |m: &Mesh| m.vertices[m.vertices.len() - 8];
    assert!(end(&whole).distance(end(&half)) < 1e-9);
}

#[test]
fn crv_25_polygon_sides_shade_smooth_and_their_ends_flat() {
    let shape = look(|l| (l.polygon_tubes, l.sides) = (true, 4));
    let made = tubes(&curve(&LINE, CurveKind::Line, false), &shape).unwrap();
    for (face, normals) in made.mesh.faces.iter().zip(&made.normals) {
        let points = face
            .vertices
            .iter()
            .map(|&v| made.mesh.vertices[v as usize]);
        let points: Vec<DVec3> = points.collect();
        let end = points.iter().all(|p| p.x == points[0].x);
        for (p, n) in points.iter().zip(normals) {
            let flat = DVec3::new(p.x - 1.0, 0.0, 0.0).normalize();
            let round = DVec3::new(0.0, p.y, p.z).normalize();
            let want = if end { flat } else { round };
            assert!(n.distance(want) < 1e-9, "{p}: {n}");
        }
    }
}

#[test]
fn crv_83_two_sides_make_a_flat_strip() {
    let shape = look(|l| (l.polygon_tubes, l.sides) = (true, 2));
    let made = tubes(&curve(&CORNER, CurveKind::Line, false), &shape).unwrap();
    assert_eq!(made.mesh.faces.len(), 2);
    assert!(made.mesh.vertices.iter().all(|p| p.is_finite()));
    for (f, normals) in made.mesh.faces.iter().zip(&made.normals) {
        let p: Vec<DVec3> = (f.vertices.iter())
            .map(|&v| made.mesh.vertices[v as usize])
            .collect();
        let flat = (p[1] - p[0]).cross(p[2] - p[0]).normalize();
        assert!(normals.iter().all(|n| n.dot(flat) > 0.99), "{normals:?}");
    }
}

/// An instance has no rows of its own: it follows its source, and takes
/// its rows along when it becomes a mesh.
#[test]
fn crv_72_an_instance_follows_its_source() {
    let (mut e, id) = editor();
    channels::set(&mut e, Target::Item(id), "renderCurves", "true").unwrap();
    channels::set(&mut e, Target::Item(id), "curveRadius", "0.2").unwrap();
    let mut copy = (**e.scene.item(id).unwrap()).clone();
    copy.id = e.scene.items.iter().map(|i| i.id).max().unwrap() + 1;
    copy.instance_of = Some(id);
    copy.common.curves = None;
    let copied = copy.id;
    e.scene.items.push(copy);
    let rows = |s: &Scene, id| s.rendered_curves(s.item(id).unwrap()).cloned();
    assert_eq!(rows(&e.scene, copied).unwrap().radius, 0.2);
    assert!(channels::set(&mut e, Target::Item(copied), "curveRadius", "1").is_err());
    let mut alone = e.scene.clone();
    alone.items.retain(|i| i.id != id);
    alone.sync_instances(Some(&e.scene));
    assert_eq!(alone.item(copied).unwrap().instance_of, None);
    assert_eq!(rows(&alone, copied).unwrap().radius, 0.2);
}

#[test]
fn points_in_one_place_and_lines_there_and_back_make_closed_tubes() {
    let there_and_back = [[0.0; 3], [1.0, 0.0, 0.0], [0.0; 3]];
    let doubled = [[0.0; 3], [0.0; 3], [1.0, 0.0, 0.0], [1.0, 0.0, 0.0]];
    for points in [&there_and_back[..], &doubled[..]] {
        for polygons in [false, true] {
            let shape = look(|l| l.polygon_tubes = polygons);
            let mesh = curve(points, CurveKind::Line, false);
            let made = tubes(&mesh, &shape).unwrap().mesh;
            assert_closed(&made);
            assert!(made.vertices.iter().all(|p| p.is_finite()));
        }
    }
    let nowhere = curve(&[[1.0; 3]; 2], CurveKind::Line, false);
    assert!(tubes(&nowhere, &look(|_| {})).is_none());
}

#[test]
fn a_tube_keeps_its_curves_tags_and_runs_its_uvs_along_it() {
    let mut mesh = curve(&LINE, CurveKind::Line, false);
    mesh.faces[0].material = "Copper".into();
    mesh.faces[0].part = Some("Coil".into());
    let sets = &mut mesh.attributes.polygon_sets;
    sets.insert("Wires".into(), [0].into_iter().collect());
    let half = look(|l| (l.start, l.polygon_tubes, l.sides) = (0.5, true, 4));
    let made = tubes(&mesh, &half).unwrap().mesh;
    for f in &made.faces {
        assert_eq!(f.material.as_str(), "Copper");
        assert_eq!(f.part.as_deref(), Some("Coil"));
        for (&v, uv) in f.vertices.iter().zip(f.uv.as_ref().unwrap()) {
            let p = made.vertices[v as usize];
            // Squeezed into the part that renders (CRV-60).
            assert!((uv.y - (p.x - 1.0)).abs() < 1e-9, "{p} {uv}");
            // Once round, 0 at +Y and a quarter at -Z (CRV-61).
            let round = (-p.z).atan2(p.y) / std::f64::consts::TAU;
            assert!((uv.x - round).rem_euclid(1.0) < 1e-9 || (round - uv.x).rem_euclid(1.0) < 1e-9);
        }
    }
    assert_eq!(
        made.attributes.polygon_sets["Wires"].len(),
        made.faces.len()
    );
}

fn editor() -> (Editor, u64) {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    let item = e.scene.items.last_mut().unwrap();
    item.mesh = curve(&LINE, CurveKind::Line, false).into();
    let id = item.id;
    (e, id)
}

#[test]
fn rows_are_one_undo_step_each_and_refuse_bad_values() {
    let (mut e, id) = editor();
    let t = Target::Item(id);
    let rows = |e: &Editor| e.scene.item(id).unwrap().common.curves.clone();
    let steps = e.history.undo.len();
    for (name, value) in [
        ("renderCurves", "true"),
        ("curveUnits", "Pixels"),
        ("curveRadius", "0.2"),
        ("curvePixelRadius", "3"),
        ("curvePolygonTubes", "true"),
        ("curveSides", "5"),
        ("curveStart", "0.25"),
        ("curveEnd", "0.5"),
    ] {
        channels::set(&mut e, t, name, value).unwrap();
    }
    assert_eq!(e.history.undo.len(), steps + 8);
    let all = CurveRender {
        enable: true,
        units: CurveUnits::Pixels,
        radius: 0.2,
        pixel_radius: 3.0,
        polygon_tubes: true,
        sides: 5,
        start: 0.25,
        end: 0.5,
    };
    assert_eq!(rows(&e).as_deref(), Some(&all));
    for (name, value) in [
        ("curveRadius", "-1"),
        ("curveSides", "1"),
        ("curveEnd", "1.5"),
    ] {
        assert!(channels::set(&mut e, t, name, value).is_err(), "{name}");
    }
    assert_eq!(rows(&e).as_deref(), Some(&all));
    for _ in 0..8 {
        e.dispatch(Command::Undo).unwrap();
    }
    assert!(rows(&e).is_none());
}

#[test]
fn they_save_and_reopen_and_cost_a_plain_scene_nothing() {
    let (mut e, id) = editor();
    let plain = persistence::encode(&e.scene).unwrap();
    assert!(!String::from_utf8_lossy(&plain).contains("\"curves\""));
    channels::set(&mut e, Target::Item(id), "renderCurves", "true").unwrap();
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        doc["version"].as_u64().unwrap(),
        u64::from(scene_features::version_of("render_curves").unwrap())
    );
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(back.item(id), e.scene.item(id));
}

/// Near a round corner no polygon is without area or faces the wrong way,
/// and its shading agrees with it: all show as black specks.
#[test]
fn a_round_corners_polygons_face_out() {
    let made = tubes(&curve(&CORNER, CurveKind::Line, false), &look(|_| {})).unwrap();
    for (f, normals) in made.mesh.faces.iter().zip(&made.normals) {
        let p: Vec<DVec3> = (f.vertices.iter())
            .map(|&v| made.mesh.vertices[v as usize])
            .collect();
        for k in 1..p.len() - 1 {
            let area = (p[k] - p[0]).cross(p[k + 1] - p[0]);
            // A polygon without area can't be lit: Cycles draws it black.
            assert!(area.length() > 1e-7, "{p:?}");
            let n = area.normalize();
            let least = normals.iter().map(|m| m.dot(n)).fold(1.0, f64::min);
            assert!(least > 0.9, "{p:?} {n} {normals:?}");
        }
    }
}
