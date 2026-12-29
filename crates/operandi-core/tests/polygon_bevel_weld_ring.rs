//! Polygon Bevel with Auto Weld on a selection that isn't flat (#2679): a
//! loop of polygons round a box used to be refused at every Shift and Inset,
//! so the tool looked frozen.
use glam::DVec3;
use operandi_core::*;

/// An open 2 x 2 box tube, two polygons a side, three rows high.
fn tube() -> Mesh {
    const ROWS: u32 = 3;
    let ring = [
        (0., 0.),
        (1., 0.),
        (2., 0.),
        (2., 1.),
        (2., 2.),
        (1., 2.),
        (0., 2.),
        (0., 1.),
    ];
    let columns = ring.len() as u32;
    let mut mesh = Mesh::default();
    for y in 0..=ROWS {
        for (x, z) in ring {
            mesh.vertices.push(DVec3::new(x, f64::from(y), z));
        }
    }
    let mut faces = Vec::new();
    for y in 0..ROWS {
        for i in 0..columns {
            let j = (i + 1) % columns;
            let at = |column: u32, row: u32| row * columns + column;
            faces.push(Face {
                vertices: vec![at(i, y), at(i, y + 1), at(j, y + 1), at(j, y)],
                uv: None,
                material: Default::default(),
                smooth: false,
                part: None,
                material_label: None,
            });
        }
    }
    mesh.faces = faces.into();
    mesh
}

/// The middle row, all the way round.
const LOOP: [u32; 8] = [8, 9, 10, 11, 12, 13, 14, 15];

/// Bevel `faces` of the tube with the live tool; the mesh and any refusal.
fn bevel(
    faces: &[u32],
    shift: f64,
    inset: f64,
    segments: u32,
    auto_weld: bool,
) -> (Mesh, Option<String>) {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    e.scene.active_mut().unwrap().mesh = tube().into();
    e.scene.selection.mode = Mode::Polygon;
    e.scene.selection.faces = faces.to_vec().into();
    e.synchronize_identities().unwrap();
    e.dispatch(Command::Activate(Tool::Bevel)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.shift = shift;
    p.inset = inset;
    p.bevel.segments = segments;
    p.bevel.auto_weld = auto_weld;
    let refused = e.dispatch(Command::Preview(p)).err();
    let refused = refused.map(|error| error.to_string());
    let refused = refused.or(e.session.live.as_ref().unwrap().preview_error.clone());
    ((*e.scene.active().unwrap().mesh).clone(), refused)
}

#[test]
fn auto_weld_bevels_a_loop_round_a_box() {
    for segments in [1, 3] {
        for (shift, inset) in [(0.05, 0.), (0., 0.05), (0., -0.05), (0.05, 0.05)] {
            let (welded, refused) = bevel(&LOOP, shift, inset, segments, true);
            assert_eq!(refused, None, "shift {shift} inset {inset} x{segments}");
            // Nothing meets, so it is the bevel Auto Weld off builds.
            let (plain, _) = bevel(&LOOP, shift, inset, segments, false);
            assert!(welded == plain, "shift {shift} inset {inset} x{segments}");
            assert_eq!(welded.faces.len(), 24 + 16 * segments as usize);
        }
    }
}

#[test]
fn auto_weld_bevels_two_sides_of_a_corner() {
    let (mesh, refused) = bevel(&[9, 10], 0.05, 0.05, 1, true);
    assert_eq!(refused, None);
    assert_eq!(mesh.faces.len(), 24 + 6);
}

#[test]
fn a_loop_whose_points_would_meet_is_still_refused() {
    // The row is 1 high: its two borders meet at 0.5 and pass beyond it.
    for inset in [0.49999, 0.5, 0.7] {
        let (mesh, refused) = bevel(&LOOP, 0., inset, 1, true);
        let refused = refused.unwrap_or_else(|| panic!("inset {inset} was built"));
        assert!(refused.contains("isn't flat"), "{refused}");
        assert!(mesh == tube(), "inset {inset} changed the mesh");
    }
}
