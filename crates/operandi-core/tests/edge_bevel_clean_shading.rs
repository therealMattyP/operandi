//! Edge Bevel's Clean Shading (the maintainer, 2027-01-02): the sides keep
//! their shading, and only the strips turn from one side to the other.
use glam::DVec3;
use operandi_core::shading::{SmoothingSettings, mesh_corner_normals};
use operandi_core::*;

const SIDES: usize = 6;
/// Normal maps are stored in single precision.
const CLOSE: f64 = 1e-6;

/// Edge Bevel through the tool, on a 2 m box (or `mesh`).
fn bevel(mesh: Option<Mesh>, edges: &[(u32, u32)], change: impl Fn(&mut Parameters)) -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let cube = || primitive::cube_geometry(DVec3::ZERO, DVec3::splat(2.)).unwrap();
    e.scene.active_mut().unwrap().mesh = mesh.unwrap_or_else(cube).into();
    e.dispatch(Command::Mode(Mode::Edge)).unwrap();
    e.scene.selection.edges = edges.to_vec().into();
    e.dispatch(Command::Activate(Tool::EdgeBevel)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    assert!(!p.edge_bevel.clean_shading, "off from the start");
    p.chamfer.offset = 0.2;
    p.edge_bevel.clean_shading = true;
    change(&mut p);
    e.dispatch(Command::Preview(p)).unwrap();
    e
}
fn mesh(e: &Editor) -> Mesh {
    (*e.scene.active().unwrap().mesh).clone()
}
fn box_edges() -> Vec<(u32, u32)> {
    primitive::cube_geometry(DVec3::ZERO, DVec3::splat(2.))
        .unwrap()
        .edges()
}
fn shaded(m: &Mesh) -> Vec<Vec<DVec3>> {
    mesh_corner_normals(m, &SmoothingSettings::default())
}

/// Flat sides stay flat, and across every edge beside a strip there is no
/// crease, at any Segments.
#[test]
fn a_rounded_box_has_flat_sides_and_no_creases() {
    for segments in [1, 2, 4] {
        let m = mesh(&bevel(None, &box_edges(), |p| {
            p.chamfer.segments = segments
        }));
        let normals = shaded(&m);
        for (f, row) in normals.iter().enumerate().take(SIDES) {
            let flat = m.normal(f).normalize();
            assert!(row.iter().all(|n| n.distance(flat) < CLOSE), "side {f}");
        }
        for v in 0..m.vertices.len() as u32 {
            let at: Vec<DVec3> = (m.faces.iter().zip(&normals))
                .flat_map(|(f, row)| f.vertices.iter().zip(row))
                .filter(|(p, _)| **p == v)
                .map(|(_, n)| *n)
                .collect();
            let apart = at.iter().map(|n| n.distance(at[0])).fold(0., f64::max);
            assert!(apart < 0.05, "{segments} segments, point {v}: {apart}");
        }
    }
}

/// One edge: the two polygons the strip ends on keep their crease, and
/// nothing away from the bevel gets a normal of its own.
#[test]
fn the_ends_of_a_strip_keep_their_crease() {
    let edge = box_edges()[0];
    let m = mesh(&bevel(None, &[edge], |p| p.chamfer.segments = 3));
    let normals = shaded(&m);
    for (f, row) in normals.iter().enumerate().take(SIDES) {
        let flat = m.normal(f).normalize();
        assert!(row.iter().all(|n| n.distance(flat) < CLOSE));
    }
    let rows = m.attributes.corner_normals.values().next().unwrap();
    let set = rows[..SIDES].iter().map(|r| r.normals().flatten().count());
    // Two corners on each of the two sides beside the strip.
    assert_eq!(set.sum::<usize>(), 4);
}

/// A curved wall keeps its roundness next to the bevelled rim.
#[test]
fn a_cylinders_wall_stays_round() {
    let n = 16_u32;
    let ring = |y: f64| {
        (0..n).map(move |i| {
            let a = f64::from(i) * std::f64::consts::TAU / f64::from(n);
            DVec3::new(a.cos(), y, -a.sin())
        })
    };
    let face = |vertices| Face {
        vertices,
        uv: None,
        material: "Paint".into(),
        smooth: false,
        part: None,
        material_label: None,
    };
    let mut faces: Vec<Face> = (0..n)
        .map(|i| face(vec![i, (i + 1) % n, n + (i + 1) % n, n + i]))
        .collect();
    faces.push(face((n..2 * n).collect()));
    faces.push(face((0..n).rev().collect()));
    let source = Mesh {
        vertices: ring(0.).chain(ring(1.)).collect(),
        faces: faces.into(),
        ..Default::default()
    };
    let rim: Vec<_> = (0..n)
        .map(|i| (n + i, n + (i + 1) % n))
        .map(|(a, b)| (a.min(b), a.max(b)))
        .collect();
    let m = mesh(&bevel(Some(source), &rim, |p| p.chamfer.segments = 3));
    let normals = shaded(&m);
    for (wall, row) in m.faces.iter().zip(&normals).take(n as usize) {
        for (&v, normal) in wall.vertices.iter().zip(row) {
            let p = m.vertices[v as usize];
            let out = DVec3::new(p.x, 0., p.z).normalize();
            assert!(normal.distance(out) < CLOSE, "{normal} {out}");
        }
    }
    assert!(
        normals[n as usize]
            .iter()
            .all(|n| n.distance(DVec3::Y) < CLOSE)
    );
}

/// Off writes nothing; Edge Chamfer has no such option.
#[test]
fn off_stores_no_normals() {
    let off = mesh(&bevel(None, &box_edges(), |p| {
        p.edge_bevel.clean_shading = false
    }));
    assert!(off.attributes.corner_normals.is_empty());
}

#[test]
fn it_saves_undoes_and_cancels() {
    let mut e = bevel(None, &box_edges(), |_| {});
    let with = mesh(&e);
    assert!(!with.attributes.corner_normals.is_empty());
    e.dispatch(Command::Drop).unwrap();
    let after = e.scene.clone();
    let reopened = persistence::decode(&persistence::encode(&after).unwrap()).unwrap();
    assert_eq!(
        reopened.active().unwrap().mesh.attributes.corner_normals,
        with.attributes.corner_normals
    );
    e.dispatch(Command::Undo).unwrap();
    assert!(mesh(&e).attributes.corner_normals.is_empty());
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(e.scene, after);
    let mut e = bevel(None, &box_edges(), |_| {});
    e.dispatch(Command::Cancel).unwrap();
    assert!(mesh(&e).attributes.corner_normals.is_empty());
}
