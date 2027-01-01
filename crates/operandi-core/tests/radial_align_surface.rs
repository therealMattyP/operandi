//! Radial Align's Keep Curve: a rounded patch stays on the surface it is
//! part of (the maintainer's request, 2026-12-31).
use crate::mesh_stack_tools::{add, ok, with_base};
use glam::DVec3;
use operandi_core::deform_finish::*;
use operandi_core::mesh_stack_editor::SelOpEdit;
use operandi_core::meshop_selection::{SelKind, SelOp};
use operandi_core::*;
use serde_json::json;
use std::collections::BTreeSet;
use std::f64::consts::TAU;

const FOLLOW: RadialAlignOptions = RadialAlignOptions {
    mode: RadialMode::Circle,
    sides: 5,
    rotate: 0.,
    radius: 0.,
    start_angle: 0.,
    central_angle: 360.,
    weight: 1.,
    smoothing_iterations: 50,
    flatten: true,
    keep_curve: true,
    exponent: 0.,
};

/// `across` x `up` points joined into quads; `wrap` closes it sideways.
fn sheet(across: u32, up: u32, wrap: bool, at: impl Fn(u32, u32) -> DVec3) -> Mesh {
    let vertices = (0..up)
        .flat_map(|j| (0..across).map(move |i| (i, j)))
        .map(|(i, j)| at(i, j))
        .collect();
    let columns = if wrap { across } else { across - 1 };
    let faces = (0..up - 1)
        .flat_map(|j| (0..columns).map(move |i| (i, j)))
        .map(|(i, j)| {
            let k = (i + 1) % across;
            Face {
                vertices: [(i, j), (i, j + 1), (k, j + 1), (k, j)]
                    .map(|(i, j)| j * across + i)
                    .to_vec(),
                uv: None,
                material: "Default".into(),
                smooth: false,
                part: None,
                material_label: None,
            }
        })
        .collect::<Vec<_>>();
    Mesh {
        vertices,
        faces: faces.into(),
        ..Default::default()
    }
}

/// A tube of radius 1 along Y, 16 sides, 0.3 between its rings.
fn tube() -> Mesh {
    sheet(16, 13, true, |i, j| {
        let a = TAU * f64::from(i) / 16.;
        DVec3::new(a.cos(), 0.3 * f64::from(j) - 1.8, a.sin())
    })
}
fn off_tube(p: DVec3) -> f64 {
    (p.x.hypot(p.z) - 1.).abs()
}

/// The polygons whose middle `keep` accepts.
fn faces(m: &Mesh, keep: impl Fn(DVec3) -> bool) -> Vec<u32> {
    (0..m.faces.len() as u32)
        .filter(|&f| keep(m.center(f as usize)))
        .collect()
}
fn picked(m: &Mesh, faces: &[u32]) -> (Vec<Run>, Vec<u32>) {
    let selection = Selection {
        mode: Mode::Polygon,
        faces: faces.to_vec().into(),
        ..Default::default()
    };
    align_runs(m, &selection)
}
/// A 4 x 4 patch of the tube, facing +X.
fn tube_patch(m: &Mesh) -> Vec<u32> {
    let patch = faces(m, |c| c.x > 0.65 && c.y.abs() < 0.6);
    assert_eq!(patch.len(), 16);
    patch
}

/// Border and inside points stay on the tube, the border is a true circle
/// seen from straight on, and nothing else moves. 16 sides is coarse: the
/// flats between its points are 2% inside the round tube.
#[test]
fn a_circle_on_a_tube_stays_on_the_tube() {
    let m = tube();
    let (runs, inner) = picked(&m, &tube_patch(&m));
    assert_eq!((runs.len(), inner.len()), (1, 9));
    let r = radial_align_geometry(&m, &runs, &inner, &FOLLOW, None).unwrap();
    let border: Vec<DVec3> = (runs[0].points.iter())
        .map(|&v| r.vertices[v as usize])
        .collect();
    let radius = border[0].y.hypot(border[0].z);
    assert!(radius > 0.5);
    for p in &border {
        assert!(
            (p.y.hypot(p.z) - radius).abs() < 1e-9,
            "{p} is off the circle"
        );
    }
    for (v, p) in r.vertices.iter().enumerate() {
        assert!(off_tube(*p) < 1e-9, "point {v} left the tube: {p}");
        let mine = runs[0].points.contains(&(v as u32)) || inner.contains(&(v as u32));
        assert!(mine || *p == m.vertices[v], "point {v} isn't selected");
    }
    // Without it the border is flat, so most of it leaves the tube.
    let flat = RadialAlignOptions {
        keep_curve: false,
        ..FOLLOW
    };
    let r = radial_align_geometry(&m, &runs, &inner, &flat, None).unwrap();
    assert!(r.vertices.iter().any(|&p| off_tube(p) > 0.05));
}

/// A ball isn't built of one kind of curve, so its corners' directions are
/// only close; the points stay within a fraction of the flats' own error.
#[test]
fn a_circle_on_a_ball_stays_on_the_ball() {
    let m = sheet(24, 11, true, |i, j| {
        let a = TAU * f64::from(i) / 24.;
        let up = (15. * f64::from(j) - 75.).to_radians();
        DVec3::new(a.cos() * up.cos(), up.sin(), a.sin() * up.cos())
    });
    let patch = faces(&m, |c| c.x > 0.75 && c.y > -0.1 && c.y < 0.7);
    let (runs, inner) = picked(&m, &patch);
    assert!(!inner.is_empty());
    for radius in [0., 0.3, 0.6] {
        let o = RadialAlignOptions { radius, ..FOLLOW };
        let r = radial_align_geometry(&m, &runs, &inner, &o, None).unwrap();
        for p in &r.vertices {
            assert!((p.length() - 1.).abs() < 1e-3, "{p}: {}", p.length());
        }
    }
}

/// On a flat mesh there is no curve to follow, so nothing changes, also
/// where the circle reaches past the mesh's open border.
#[test]
fn on_a_flat_mesh_it_is_plain_radial_align() {
    let m = sheet(7, 7, false, |i, j| {
        DVec3::new(f64::from(i), 0., f64::from(j))
    });
    let flat = RadialAlignOptions {
        keep_curve: false,
        ..FOLLOW
    };
    let middle = |c: DVec3| (1. ..5.).contains(&c.x) && (1. ..5.).contains(&c.z);
    let corner = |c: DVec3| c.x < 4. && c.z < 4.;
    for patch in [faces(&m, middle), faces(&m, corner)] {
        let (runs, inner) = picked(&m, &patch);
        let want = radial_align_geometry(&m, &runs, &inner, &flat, None).unwrap();
        let got = radial_align_geometry(&m, &runs, &inner, &FOLLOW, None).unwrap();
        for (g, w) in got.vertices.iter().zip(&want.vertices) {
            assert!(g.distance(*w) < 1e-9, "{g} vs {w}");
        }
    }
}

/// A box's corners aren't a curve: a circle too big for the top stops at
/// its edges, and the top stays flat.
#[test]
fn a_circle_stops_at_a_sharp_edge() {
    let m = segmented_cube(DVec3::ZERO, DVec3::ONE, [4, 4, 4]).unwrap();
    let top = faces(&m, |c| c.y > 0.49 && c.x.abs() < 0.25 && c.z.abs() < 0.25);
    let (runs, inner) = picked(&m, &top);
    for (radius, fits) in [(0.4, true), (0.6, false)] {
        let o = RadialAlignOptions { radius, ..FOLLOW };
        let r = radial_align_geometry(&m, &runs, &inner, &o, None).unwrap();
        for &v in &runs[0].points {
            let p = r.vertices[v as usize];
            assert!((p.y - 0.5).abs() < 1e-9, "{p}");
            assert!(p.x.abs().max(p.z.abs()) < 0.5 + 1e-9, "{p}");
            assert!(!fits || (p.x.hypot(p.z) - radius).abs() < 1e-9, "{p}");
        }
    }
}

/// A loop round the tube has no side to face: it stays on the tube.
#[test]
fn a_loop_round_a_tube_stays_on_it() {
    let m = tube();
    let ring: Vec<(u32, u32)> = (0..16)
        .map(|i| (6 * 16 + i, 6 * 16 + (i + 1) % 16))
        .map(|(a, b)| (a.min(b), a.max(b)))
        .collect();
    let selection = Selection {
        mode: Mode::Edge,
        edges: ring.into(),
        ..Default::default()
    };
    let (runs, inner) = align_runs(&m, &selection);
    let o = RadialAlignOptions {
        radius: 1.4,
        start_angle: 10.,
        ..FOLLOW
    };
    let r = radial_align_geometry(&m, &runs, &inner, &o, None).unwrap();
    assert_ne!(r.vertices, m.vertices, "Start Angle turns it");
    assert!(r.vertices.iter().all(|&p| off_tube(p) < 1e-9));
    // A band of polygons too: its inside slides along the tube.
    let (runs, inner) = picked(&m, &faces(&m, |c| c.y.abs() < 0.6));
    assert_eq!((runs.len(), inner.len()), (2, 48));
    let r = radial_align_geometry(&m, &runs, &inner, &FOLLOW, None).unwrap();
    assert!(r.vertices.iter().all(|&p| off_tube(p) < 1e-9));
    let height = |r: &Mesh, v: u32| r.vertices[v as usize].y;
    assert!(
        inner.iter().any(|&v| height(&r, v) > 0.2),
        "it keeps its length"
    );
    // It is even already, so its inside has nowhere to slip to.
    let moved = |&v: &u32| r.vertices[v as usize].distance(m.vertices[v as usize]);
    assert!(inner.iter().map(moved).all(|d| d < 1e-9));
}

/// A curve on its own has no surface: Keep Curve leaves the flat circle.
#[test]
fn a_curve_on_its_own_has_no_surface_to_keep() {
    let mut m = tube();
    let first = m.vertices.len() as u32;
    let corners = [(1., 1.), (-2., 1.), (-1., -1.), (1., -2.)];
    (m.vertices).extend(corners.map(|(x, z)| DVec3::new(x, 5., z)));
    let points: Vec<u32> = (first..first + 4).collect();
    let mut faces = m.faces.to_vec();
    faces.push(Face {
        vertices: points.clone(),
        ..faces[0].clone()
    });
    m.faces = faces.into();
    (m.attributes.representations).resize(m.faces.len(), PolygonRepresentation::Face);
    *m.attributes.representations.last_mut().unwrap() = PolygonRepresentation::Polyline {
        closed: true,
        curve: CurveKind::Line,
    };
    let runs = [Run {
        points,
        closed: true,
    }];
    let flat = RadialAlignOptions {
        keep_curve: false,
        ..FOLLOW
    };
    let circle = |o| radial_align_geometry(&m, &runs, &[], o, None).unwrap();
    assert_ne!(circle(&flat).vertices, m.vertices);
    for (a, b) in circle(&FOLLOW).vertices.iter().zip(&circle(&flat).vertices) {
        assert!(a.distance(*b) < 1e-9);
    }
}

/// Weight and falloff slide the points along the surface, not through it.
#[test]
fn part_way_is_on_the_surface_too() {
    let m = tube();
    let (runs, inner) = picked(&m, &tube_patch(&m));
    let half = vec![0.5; m.vertices.len()];
    let none = vec![0.; m.vertices.len()];
    let r = radial_align_geometry(&m, &runs, &inner, &FOLLOW, Some(&half)).unwrap();
    assert_ne!(r.vertices, m.vertices);
    assert!(r.vertices.iter().all(|&p| off_tube(p) < 1e-9));
    let r = radial_align_geometry(&m, &runs, &inner, &FOLLOW, Some(&none)).unwrap();
    assert_eq!(r.vertices, m.vertices);
}

fn tool_on(m: &Mesh, patch: Vec<u32>) -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = m.clone().into();
    e.scene.selection.mode = Mode::Polygon;
    e.scene.selection.faces = patch.into();
    e.dispatch(Command::Activate(Tool::RadialAlign)).unwrap();
    e
}
fn points(e: &Editor) -> Vec<DVec3> {
    e.scene.active().unwrap().mesh.vertices.to_vec()
}

/// The tool: off to begin with, the center slides the circle along the
/// surface, two patches each keep their own side, and it is one undo step.
#[test]
fn the_tool_slides_circles_along_the_surface_in_one_step() {
    let m = tube();
    let mut both = tube_patch(&m);
    let lead: BTreeSet<u32> = (both.iter())
        .flat_map(|&f| m.faces[f as usize].vertices.clone())
        .collect();
    both.extend(faces(&m, |c| c.x < -0.65 && c.y.abs() < 0.6));
    let mut e = tool_on(&m, both);
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    assert!(!p.radial_align.keep_curve);
    p.radial_align.keep_curve = true;
    e.dispatch(Command::Preview(p.clone())).unwrap();
    let still = points(&e);
    assert!(still.iter().all(|&p| off_tube(p) < 1e-9));
    let start = radial_start_center(&e.scene).unwrap();
    p.hands_on.radial_center = Some(start + DVec3::new(0., 0.3, 0.25 * start.x.signum()));
    e.dispatch(Command::Preview(p)).unwrap();
    let moved = points(&e);
    assert!(moved.iter().all(|&p| off_tube(p) < 1e-9));
    let shifted = |a: &[DVec3], b: &[DVec3], v: usize| a[v].distance(b[v]) > 0.2;
    let went: BTreeSet<u32> = (0..m.vertices.len() as u32)
        .filter(|&v| shifted(&moved, &still, v as usize))
        .collect();
    let front = went.iter().all(|v| m.vertices[*v as usize].x > 0.);
    assert_eq!(went.len(), 25);
    assert!(front == lead.contains(went.first().unwrap()));
    e.dispatch(Command::Drop).unwrap();
    assert_eq!(e.history.undo.len(), 2, "New Mesh and the tool");
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(points(&e), m.vertices.to_vec());
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(points(&e), moved);
}

/// The Mesh Stack step has it too; only a step that uses it needs the newer
/// scene file.
#[test]
fn the_mesh_stack_step_saves_it() {
    let mut m = tube();
    let patch: BTreeSet<u32> = tube_patch(&m).into_iter().collect();
    m.attributes.polygon_sets.insert("Patch".into(), patch);
    let (mut e, id) = with_base(m);
    let op = add(&mut e, id, "xfrm.radialAlign.item", json!({}));
    let set = SelKind::SelectionSet {
        name: "Patch".into(),
    };
    e.dispatch(Command::MeshOpSelOp {
        op,
        edit: SelOpEdit::Add(SelOp::new(set)),
    })
    .unwrap();
    assert!(ok(&e, id).vertices.iter().any(|&p| off_tube(p) > 0.05));
    let wanted = u64::from(scene_features::version_of("radial_keep_curve").unwrap());
    let version = |e: &Editor| {
        let saved = persistence::encode(&e.scene).unwrap();
        let saved: serde_json::Value = serde_json::from_slice(&saved).unwrap();
        saved["version"].as_u64().unwrap()
    };
    assert!(version(&e) < wanted);
    let values = json!({"keepCurve": true}).as_object().unwrap().clone();
    e.dispatch(Command::MeshOpSet { op, values }).unwrap();
    let on = ok(&e, id);
    assert!(on.vertices.iter().all(|&p| off_tube(p) < 1e-9));
    assert_eq!(version(&e), wanted);
    e.scene = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(ok(&e, id), on);
}

/// What one drag frame costs, with Keep Curve off and on. Run it optimized:
/// `cargo test --profile qa -p operandi-core --test all keep_curve_speed_probe -- --ignored --nocapture`
#[test]
#[ignore = "opt-in timing probe"]
fn keep_curve_speed_probe() {
    const FRAMES: u32 = 10;
    let m = sheet(301, 301, false, |i, j| {
        let (x, z) = (f64::from(i) / 150. - 1., f64::from(j) / 150. - 1.);
        DVec3::new(x, (4. - x * x - z * z).sqrt(), z)
    });
    for size in [0.1, 0.25, 0.5, 0.75] {
        let patch = faces(&m, |c| c.x.hypot(c.z) < size);
        let (runs, inner) = picked(&m, &patch);
        for keep_curve in [false, true] {
            let o = RadialAlignOptions {
                keep_curve,
                ..FOLLOW
            };
            let frame = || radial_align_geometry(&m, &runs, &inner, &o, None).unwrap();
            frame();
            let start = std::time::Instant::now();
            for _ in 0..FRAMES {
                frame();
            }
            let each = start.elapsed() / FRAMES;
            eprintln!(
                "{} polygons, keep curve {keep_curve}: {each:?}",
                patch.len()
            );
        }
    }
}
