//! Vertex Slide's Duplicate (spec tool-recheck-2026-12-22, SSF-05), through
//! the tool.
use glam::{DVec2, DVec3};
use operandi_core::*;

/// A 3 x 3 grid of unit quads: point `4 * y + x` at (x, y, 0), with UVs
/// equal to the position.
fn g3() -> Mesh {
    let vertices = (0..16)
        .map(|i| DVec3::new(f64::from(i % 4), f64::from(i / 4), 0.))
        .collect();
    let faces: Vec<Face> = (0..9u32)
        .map(|q| q / 3 * 4 + q % 3)
        .map(|v| {
            let vertices = vec![v, v + 1, v + 5, v + 4];
            Face {
                uv: Some(
                    vertices
                        .iter()
                        .map(|&i| DVec2::new(f64::from(i % 4), f64::from(i / 4)))
                        .collect(),
                ),
                vertices,
                material: "M".into(),
                material_label: None,
                smooth: false,
                part: None,
            }
        })
        .collect();
    Mesh {
        vertices,
        faces: faces.into(),
        ..Default::default()
    }
}

fn sliding(points: &[u32]) -> Editor {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    e.scene.active_mut().unwrap().mesh = g3().into();
    e.scene.selection.mode = Mode::Vertex;
    e.synchronize_identities().unwrap();
    e.scene.selection.vertices = points.to_vec().into();
    e.dispatch(Command::Activate(Tool::VertexSlide)).unwrap();
    e
}

/// Preview a duplicate of `points` by `percent` along +X, with `set`.
fn duplicate(e: &mut Editor, percent: f64, set: impl FnOnce(&mut Parameters)) -> Result<()> {
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.delta = DVec3::X;
    p.shift = percent;
    p.slide_extras.duplicate = true;
    set(&mut p);
    e.dispatch(Command::Preview(p)).map(|_| ())
}

fn mesh(e: &Editor) -> Mesh {
    e.scene.active().unwrap().mesh.to_owned_value()
}

fn selected(e: &Editor) -> Vec<u32> {
    e.scene.selection.vertices.to_vec()
}

fn at(m: &Mesh, x: f64, y: f64) -> Vec<u32> {
    let p = DVec3::new(x, y, 0.);
    (0..m.vertices.len() as u32)
        .filter(|&v| (m.vertices[v as usize] - p).length() < 1e-9)
        .collect()
}

/// How many polygons use point `v`.
fn uses(m: &Mesh, v: u32) -> usize {
    m.faces.iter().filter(|f| f.vertices.contains(&v)).count()
}

#[test]
fn a_copy_lands_on_the_edge_and_joins_its_polygons() {
    let mut e = sliding(&[5]);
    duplicate(&mut e, 0.25, |_| {}).unwrap();
    let m = mesh(&e);
    m.validate().unwrap();
    assert_eq!((m.vertices.len(), m.faces.len()), (17, 9));
    assert_eq!(m.vertices[5], DVec3::new(1., 1., 0.));
    assert_eq!(at(&m, 1.25, 1.), vec![16]);
    // Only the two polygons on that edge took it.
    assert_eq!(uses(&m, 16), 2);
    assert_eq!(m.edges().iter().filter(|e| e.1 == 16).count(), 2);
    assert_eq!(selected(&e), vec![5, 16]);
    // Its corners' UVs are the surface's there.
    for f in m.faces.iter() {
        for (v, uv) in f.vertices.iter().zip(f.uv.as_ref().unwrap()) {
            assert!((*uv - m.vertices[*v as usize].truncate()).length() < 1e-9);
        }
    }
}

#[test]
fn neighbouring_copies_get_no_edge_between_them() {
    let mut e = sliding(&[5, 9]);
    duplicate(&mut e, 0.5, |_| {}).unwrap();
    let m = mesh(&e);
    assert_eq!((m.vertices.len(), m.faces.len()), (18, 9));
    let copies = [at(&m, 1.5, 1.)[0], at(&m, 1.5, 2.)[0]];
    assert!(!m.edges().contains(&(copies[0], copies[1])));
    assert!(
        m.faces
            .iter()
            .any(|f| f.vertices.len() == 6 && copies.iter().all(|c| f.vertices.contains(c)))
    );
}

#[test]
fn at_the_neighbour_a_copy_merges_or_sits_on_it() {
    let mut e = sliding(&[5]);
    duplicate(&mut e, 1., |p| p.vertex_slide_merge = true).unwrap();
    assert_eq!(mesh(&e), g3());
    assert_eq!(selected(&e), vec![5, 6]);
    duplicate(&mut e, 1., |p| p.vertex_slide_merge = false).unwrap();
    let m = mesh(&e);
    assert_eq!((m.vertices.len(), m.faces.len()), (17, 9));
    assert_eq!(at(&m, 2., 1.), vec![6, 16]);
    // Past it there's no edge to be on.
    let past = duplicate(&mut e, 1.5, |p| p.slide_extras.loop_slide = false);
    assert!(past.is_err());
}

#[test]
fn segments_add_unselected_points_in_between() {
    let mut e = sliding(&[5]);
    duplicate(&mut e, 0.6, |p| p.slide_extras.segments = 2).unwrap();
    let m = mesh(&e);
    assert_eq!(m.vertices.len(), 19);
    for x in [1.2, 1.4] {
        assert!(!selected(&e).contains(&at(&m, x, 1.)[0]));
    }
    assert_eq!(selected(&e), vec![5, at(&m, 1.6, 1.)[0]]);
}

#[test]
fn copies_sliding_toward_each_other_share_the_edge() {
    // 0 and 1 toward each other needs two directions, which Symmetry gives:
    // the plane sits halfway between them.
    let mut e = sliding(&[5, 6]);
    e.symmetry = Symmetry {
        offset: 1.5,
        ..Symmetry::x()
    };
    for (percent, xs) in [
        (0.25, [1.25, 1.75]),
        (0.75, [1.75, 1.25]),
        (0.5, [1.5, 1.5]),
    ] {
        // From whichever side leads, toward the other.
        let primary = e.symmetry_primary(&e.session.live.as_ref().unwrap().base.clone());
        let sign = if primary == Side::Positive { -1. } else { 1. };
        duplicate(&mut e, percent, |p| p.delta = DVec3::X * sign).unwrap();
        let m = mesh(&e);
        m.validate().unwrap();
        assert_eq!(m.vertices.len(), 18, "{percent}");
        for x in xs {
            assert!(!at(&m, x, 1.).is_empty(), "{percent}: nothing at {x}");
        }
    }
}

#[test]
fn no_direction_and_no_amount_do_nothing() {
    let mut e = sliding(&[5]);
    duplicate(&mut e, 0.5, |p| p.delta = DVec3::ZERO).unwrap();
    assert_eq!((mesh(&e), selected(&e)), (g3(), vec![5]));
    duplicate(&mut e, 0., |_| {}).unwrap();
    assert_eq!((mesh(&e), selected(&e)), (g3(), vec![5]));
}

/// Preview a duplicate of the selected points along their normals (+Z).
fn lift(e: &mut Editor, distance: f64, set: impl FnOnce(&mut Parameters)) {
    duplicate(e, distance, |p| {
        p.vertex_slide_along_normal = true;
        p.edge_slide_distance = true;
        set(p);
    })
    .unwrap();
}

/// VS-Q12: the copies leave the surface, the points and polygons stay.
#[test]
fn along_the_normal_the_copies_move_and_the_points_stay() {
    let mut e = sliding(&[5, 6]);
    lift(&mut e, 0.5, |_| {});
    let m = mesh(&e);
    m.validate().unwrap();
    assert_eq!(m.vertices[..16], g3().vertices[..]);
    assert_eq!(m.faces, g3().faces);
    assert_eq!(
        m.vertices[16..],
        [DVec3::new(1., 1., 0.5), DVec3::new(2., 1., 0.5)]
    );
    assert_eq!(selected(&e), vec![5, 6, 16, 17]);
    e.dispatch(Command::Drop).unwrap();
    assert_eq!(mesh(&e).vertices.len(), 18);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(mesh(&e), g3());
}

#[test]
fn along_the_normal_segments_fill_in_and_no_distance_adds_nothing() {
    let mut e = sliding(&[5]);
    lift(&mut e, -0.6, |p| p.slide_extras.segments = 2);
    let m = mesh(&e);
    let heights: Vec<f64> = m.vertices[16..].iter().map(|p| p.z).collect();
    assert_eq!(heights.len(), 3);
    for (got, want) in heights.iter().zip([-0.2, -0.4, -0.6]) {
        assert!((got - want).abs() < 1e-12, "{got} not {want}");
    }
    // Only the last one is the copy.
    assert_eq!(selected(&e), vec![5, 18]);
    lift(&mut e, 0., |_| {});
    assert_eq!((mesh(&e), selected(&e)), (g3(), vec![5]));
}

#[test]
fn drop_and_undo_take_one_step() {
    let mut e = sliding(&[5]);
    let before = e.session.live.as_ref().unwrap().base.clone();
    duplicate(&mut e, 0.5, |_| {}).unwrap();
    e.dispatch(Command::Drop).unwrap();
    assert_eq!(mesh(&e).vertices.len(), 17);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene, before);
}
