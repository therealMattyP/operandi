//! Typed distances on a scaled item (DISTANCE-UNITS, measured 2026-12-22, a
//! 2 m cube and 0.2): the bevel family works in the mesh's own units, so its
//! mesh result is the same at any item scale; Extrude, Extend and Move work
//! in world units.
use glam::{DVec3, dvec3};
use operandi_core::*;

/// Even, doubled and uneven item scales.
const SCALES: [DVec3; 3] = [DVec3::ONE, DVec3::splat(2.), DVec3::new(2., 1., 1.)];
/// What is typed.
const D: f64 = 0.2;

/// A 2 m cube's points; 4 to 7 are the top.
fn cube() -> Mesh {
    let point = |x, y, z| dvec3(x, y, z);
    let polygons: [[u32; 4]; 6] = [
        [0, 1, 2, 3],
        [7, 6, 5, 4],
        [0, 4, 5, 1],
        [1, 5, 6, 2],
        [2, 6, 7, 3],
        [3, 7, 4, 0],
    ];
    Mesh {
        vertices: vec![
            point(-1., -1., -1.),
            point(1., -1., -1.),
            point(1., -1., 1.),
            point(-1., -1., 1.),
            point(-1., 1., -1.),
            point(1., 1., -1.),
            point(1., 1., 1.),
            point(-1., 1., 1.),
        ],
        faces: polygons
            .iter()
            .map(|p| Face {
                vertices: p.to_vec(),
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

/// `tool` with `set` typed, on the cube of an item scaled by `scale`: the
/// mesh it leaves. The top, its corner point 6 or its front edge is
/// selected, by the tool's own mode.
fn typed(tool: Tool, mode: Mode, scale: DVec3, set: &dyn Fn(&mut Parameters)) -> Mesh {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.mesh = cube().into();
    item.transform.scale = scale;
    e.dispatch(Command::Mode(mode)).unwrap();
    match mode {
        Mode::Vertex => e.scene.selection.vertices = vec![6].into(),
        Mode::Edge => e.scene.selection.edges = vec![(6, 7)].into(),
        _ => e.scene.selection.faces = vec![1].into(),
    }
    e.dispatch(Command::Activate(tool)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    set(&mut p);
    e.dispatch(Command::Preview(p)).unwrap();
    let shown = e.scene.active().unwrap().mesh.clone();
    e.dispatch(Command::Drop).unwrap();
    let kept = e.scene.active().unwrap().mesh.clone();
    assert_eq!(kept, shown, "{tool:?}: dropping keeps what was shown");
    (*kept).clone()
}

fn has(m: &Mesh, p: DVec3) -> bool {
    m.vertices.iter().any(|q| q.distance(p) < 1e-9)
}

#[test]
fn the_bevel_family_types_mesh_distances() {
    type Set = fn(&mut Parameters);
    // Tool, mode, what is typed, and a point the reference has at any scale.
    let cases: [(Tool, Mode, Set, DVec3); 9] = [
        (
            Tool::EdgeBevel,
            Mode::Edge,
            |p| p.chamfer.offset = D,
            dvec3(1., 1., 1. - D),
        ),
        (
            Tool::EdgeBevel,
            Mode::Edge,
            |p| (p.chamfer.offset, p.edge_bevel.support) = (D, 0.1),
            dvec3(1., 1., 1. - D - 0.1),
        ),
        (
            Tool::EdgeChamfer,
            Mode::Edge,
            |p| p.chamfer.offset = D,
            dvec3(1., 1., 1. - D),
        ),
        (
            Tool::EdgeChamfer,
            Mode::Edge,
            |p| (p.chamfer.offset, p.edge_bevel.support) = (D, 0.1),
            dvec3(1., 1., 1. - D - 0.1),
        ),
        (
            Tool::Bevel,
            Mode::Polygon,
            |p| p.inset = D,
            dvec3(1. - D, 1., 1. - D),
        ),
        (
            Tool::Bevel,
            Mode::Polygon,
            |p| p.shift = D,
            dvec3(1., 1. + D, 1.),
        ),
        (
            Tool::VertexBevel,
            Mode::Vertex,
            |p| p.inset = D,
            dvec3(1., 1., 1. - D),
        ),
        (
            Tool::SmoothShift,
            Mode::Polygon,
            |p| p.smooth_shift.offset = D,
            dvec3(1., 1. + D, 1.),
        ),
        (
            Tool::Thicken,
            Mode::Polygon,
            |p| p.smooth_shift.offset = D,
            // Each corner moves along the average of its three sides.
            DVec3::splat(1. + D / 3_f64.sqrt()),
        ),
    ];
    for (tool, mode, set, expected) in cases {
        assert!(tool.types_mesh_distances(), "{tool:?}");
        let plain = typed(tool, mode, DVec3::ONE, &set);
        for scale in SCALES {
            let made = typed(tool, mode, scale, &set);
            assert!(
                has(&made, expected),
                "{tool:?} at {scale}: no {expected} in {:?}",
                made.vertices
            );
            assert_eq!(made.vertices, plain.vertices, "{tool:?} at {scale}");
            assert_eq!(made.faces, plain.faces, "{tool:?} at {scale}");
        }
    }
}

#[test]
fn extrude_extend_and_move_type_world_distances() {
    for scale in SCALES {
        let extrude = typed(Tool::Extrude, Mode::Polygon, scale, &|p| {
            p.extent = dvec3(D, D, 0.)
        });
        let moved = dvec3(1. + D / scale.x, 1. + D / scale.y, 1.);
        assert!(has(&extrude, moved), "Extrude at {scale}");
        let extend = typed(Tool::EdgeExtend, Mode::Edge, scale, &|p| {
            p.delta = dvec3(D, D, 0.)
        });
        assert!(has(&extend, moved), "Extend at {scale}");
        let slid = typed(Tool::Move, Mode::Vertex, scale, &|p| {
            p.delta = dvec3(D, D, 0.)
        });
        assert!(has(&slid, moved), "Move at {scale}");
        for tool in [Tool::Extrude, Tool::EdgeExtend, Tool::Move] {
            assert!(!tool.types_mesh_distances(), "{tool:?}");
        }
    }
}
