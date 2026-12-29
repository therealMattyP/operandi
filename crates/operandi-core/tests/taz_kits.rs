//! Taz' smaller kits: conditional selection (select_conditional.rs), Heat
//! Weight (heat_weight.rs) and Auto Part by Distance (auto_part.rs).
use glam::DVec3;
use operandi_core::auto_part::{AutoPartOptions, AutoPartSpace};
use operandi_core::heat_weight::HeatWeightOptions;
use operandi_core::select_conditional::{
    Compare, ConditionalRule as R, ConditionalSelect, OpenEdges,
};
use operandi_core::select_tools::SelectRequest;
use operandi_core::*;

fn editor_with(mesh: Mesh, mode: Mode) -> Editor {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    e.scene.active_mut().unwrap().mesh = mesh.into();
    e.scene.selection.mode = mode;
    e.synchronize_identities().unwrap();
    e
}

fn mesh(e: &Editor) -> Mesh {
    e.scene.active().unwrap().mesh.to_owned_value()
}

fn select(e: &mut Editor, rule: R, deselect: bool) -> Result<()> {
    e.dispatch(Command::SelectTool(SelectRequest::Conditional(
        ConditionalSelect { rule, deselect },
    )))
}

/// A 2×1×1 box: four edges of length 2, eight of length 1.
fn long_box() -> Mesh {
    Mesh::box_mesh(DVec3::ZERO, DVec3::new(2., 1., 1.), 1).unwrap()
}

fn edge_len(m: &Mesh, (a, b): (u32, u32)) -> f64 {
    m.vertices[a as usize].distance(m.vertices[b as usize])
}

#[test]
fn edges_by_length_adds_and_deselects() {
    let mut e = editor_with(long_box(), Mode::Polygon);
    select(&mut e, R::EdgeLength(Compare::Greater(1.5)), false).unwrap();
    let m = mesh(&e);
    assert_eq!(e.scene.selection.mode, Mode::Edge);
    assert_eq!(e.scene.selection.edges.len(), 4);
    assert!(
        e.scene
            .selection
            .edges
            .iter()
            .all(|&x| (edge_len(&m, x) - 2.).abs() < 1e-9)
    );
    // Range adds the short ones too; Deselect takes the long ones out.
    select(&mut e, R::EdgeLength(Compare::Range(0.5, 1.5)), false).unwrap();
    assert_eq!(e.scene.selection.edges.len(), 12);
    select(&mut e, R::EdgeLength(Compare::Greater(1.5)), true).unwrap();
    assert_eq!(e.scene.selection.edges.len(), 8);
    // One undo step each.
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.selection.edges.len(), 12);
}

#[test]
fn edges_by_direction_and_normal_compare_with_the_last_edge() {
    let mut e = editor_with(long_box(), Mode::Edge);
    let m = mesh(&e);
    assert!(select(&mut e, R::EdgeDirection { tolerance: 1. }, false).is_err());
    let long = m
        .edges()
        .into_iter()
        .find(|&x| edge_len(&m, x) > 1.5)
        .unwrap();
    e.scene.selection.edges = vec![long].into();
    select(&mut e, R::EdgeDirection { tolerance: 1. }, false).unwrap();
    assert_eq!(e.scene.selection.edges.len(), 4, "the four edges along X");
    // Edges by Normal: on a box each edge's normal is the mean of two
    // faces at 45°; only the edges of the same crease direction match.
    e.scene.selection.edges = vec![long].into();
    select(
        &mut e,
        R::EdgeNormal {
            tolerance: 1.,
            open_edges: OpenEdges::Outward,
        },
        false,
    )
    .unwrap();
    let picked = &e.scene.selection.edges;
    assert!(picked.contains(&long));
    assert!(picked.len() < 12);
}

#[test]
fn polygons_by_area_and_random() {
    let mut e = editor_with(long_box(), Mode::Polygon);
    select(&mut e, R::PolygonArea(Compare::Less(1.5)), false).unwrap();
    assert_eq!(e.scene.selection.faces.len(), 2, "the two 1×1 ends");
    e.scene.selection.faces.clear();
    let grid = {
        let mut m = Mesh::default();
        for i in 0..40u32 {
            let x = i as f64 * 2.;
            m.vertices.extend([
                DVec3::new(x, 0., 0.),
                DVec3::new(x + 1., 0., 0.),
                DVec3::new(x + 1., 1., 0.),
                DVec3::new(x, 1., 0.),
            ]);
        }
        let faces: Vec<Face> = (0..40u32)
            .map(|i| Face {
                vertices: vec![4 * i, 4 * i + 1, 4 * i + 2, 4 * i + 3],
                uv: None,
                material: Default::default(),
                smooth: false,
                part: None,
                material_label: None,
            })
            .collect();
        m.faces = faces.into();
        m
    };
    let mut e = editor_with(grid, Mode::Polygon);
    let random = |seed| R::Random {
        seed,
        percentage: 50.,
    };
    select(&mut e, random(7), false).unwrap();
    let first = e.scene.selection.faces.clone();
    assert!((8..=32).contains(&first.len()), "{}", first.len());
    // The same seed picks the same polygons.
    e.scene.selection.faces.clear();
    select(&mut e, random(7), false).unwrap();
    assert_eq!(e.scene.selection.faces, first);
    e.scene.selection.faces.clear();
    select(&mut e, random(8), false).unwrap();
    assert_ne!(e.scene.selection.faces, first);
}

#[test]
fn edges_by_polygon_angle_tells_ridges_from_valleys() {
    // An L-shaped step: one ridge (convex) and one valley (concave) edge.
    let p = |x: f64, y: f64, z: f64| DVec3::new(x, y, z);
    let m = Mesh {
        vertices: vec![
            p(0., 0., 0.),
            p(1., 0., 0.),
            p(1., 0., 1.),
            p(0., 0., 1.),
            p(1., 1., 0.),
            p(1., 1., 1.),
            p(2., 1., 0.),
            p(2., 1., 1.),
        ],
        faces: vec![
            // floor, wall up, upper floor
            Face {
                vertices: vec![0, 3, 2, 1],
                uv: None,
                material: Default::default(),
                smooth: false,
                part: None,
                material_label: None,
            },
            Face {
                vertices: vec![1, 2, 5, 4],
                uv: None,
                material: Default::default(),
                smooth: false,
                part: None,
                material_label: None,
            },
            Face {
                vertices: vec![4, 5, 7, 6],
                uv: None,
                material: Default::default(),
                smooth: false,
                part: None,
                material_label: None,
            },
        ]
        .into(),
        ..Default::default()
    };
    let rule = |convex, concave| R::EdgePolygonAngle {
        compare: Compare::Greater(45.),
        convex,
        concave,
    };
    let mut e = editor_with(m, Mode::Edge);
    select(&mut e, rule(true, false), false).unwrap();
    assert_eq!(
        e.scene.selection.edges,
        vec![(4, 5)],
        "the ridge at the top"
    );
    e.scene.selection.edges.clear();
    select(&mut e, rule(false, true), false).unwrap();
    assert_eq!(
        e.scene.selection.edges,
        vec![(1, 2)],
        "the valley at the foot"
    );
    assert!(select(&mut e, rule(false, false), false).is_err());
}

#[test]
fn colinear_by_angle_finds_points_on_straight_runs() {
    // A quad with an extra point in the middle of its bottom edge.
    let m = Mesh {
        vertices: vec![
            DVec3::new(0., 0., 0.),
            DVec3::new(1., 0.001, 0.),
            DVec3::new(2., 0., 0.),
            DVec3::new(2., 1., 0.),
            DVec3::new(0., 1., 0.),
        ],
        faces: vec![Face {
            vertices: vec![0, 1, 2, 3, 4],
            uv: None,
            material: Default::default(),
            smooth: false,
            part: None,
            material_label: None,
        }]
        .into(),
        ..Default::default()
    };
    let mut e = editor_with(m, Mode::Vertex);
    select(&mut e, R::ColinearAngle { angle: 1. }, false).unwrap();
    assert_eq!(e.scene.selection.vertices, vec![1]);
    e.scene.selection.vertices.clear();
    select(&mut e, R::ColinearAngle { angle: 0.01 }, false).unwrap();
    assert!(e.scene.selection.vertices.is_empty());
}

/// A flat 10×1 strip of quads along X.
fn strip() -> Mesh {
    let mut vertices = Vec::new();
    for i in 0..=10 {
        vertices.push(DVec3::new(i as f64, 0., 0.));
        vertices.push(DVec3::new(i as f64, 1., 0.));
    }
    let faces: Vec<Face> = (0..10u32)
        .map(|i| Face {
            vertices: vec![2 * i, 2 * i + 2, 2 * i + 3, 2 * i + 1],
            uv: None,
            material: Default::default(),
            smooth: false,
            part: None,
            material_label: None,
        })
        .collect();
    Mesh {
        vertices,
        faces: faces.into(),
        ..Default::default()
    }
}

#[test]
fn heat_weight_falls_off_from_the_selection() {
    let mut e = editor_with(strip(), Mode::Vertex);
    e.scene.selection.vertices = vec![0, 1].into();
    let before = mesh(&e);
    let options = HeatWeightOptions {
        distance: 5.,
        ..Default::default()
    };
    e.dispatch(Command::HeatWeight(options)).unwrap();
    let m = mesh(&e);
    let w = &m.attributes.point_weights["Weight"];
    assert!((w[&0] - 1.).abs() < 0.02, "{}", w[&0]);
    // Halfway (x = 2.5 isn't a point; x = 2 and 3 straddle it).
    assert!(
        w[&4] > w[&6] && w[&6] > 0.3 && w[&6] < 0.6,
        "{} {}",
        w[&4],
        w[&6]
    );
    assert_eq!(w[&20], 0., "past Maximum Distance");
    e.dispatch(Command::Undo).unwrap();
    assert!(mesh(&e) == before);
    // Constant and Invert.
    e.scene.selection.vertices = vec![0, 1].into();
    let o = HeatWeightOptions {
        map: "Mask".into(),
        distance: 3.,
        constant: true,
        value: 0.5,
        invert: true,
        ..Default::default()
    };
    e.dispatch(Command::HeatWeight(o)).unwrap();
    let w = &mesh(&e).attributes.point_weights["Mask"];
    assert_eq!(w[&0], 0.5);
    assert_eq!(w[&20], 1.);
    // Nothing selected: refused, nothing changes.
    e.scene.selection.vertices.clear();
    assert!(e.dispatch(Command::HeatWeight(Default::default())).is_err());
}

/// Four unit squares: two at x 0 and 1.2, two far away at x 10 and 10.5.
fn islands() -> Mesh {
    let mut m = Mesh::default();
    let mut faces = Vec::new();
    for (i, x) in [0., 1.2, 10., 10.5].into_iter().enumerate() {
        let b = 4 * i as u32;
        m.vertices.extend([
            DVec3::new(x, 0., 0.),
            DVec3::new(x + 0.4, 0., 0.),
            DVec3::new(x + 0.4, 0., 0.4),
            DVec3::new(x, 0., 0.4),
        ]);
        faces.push(Face {
            vertices: vec![b, b + 3, b + 2, b + 1],
            uv: None,
            material: Default::default(),
            smooth: false,
            part: None,
            material_label: None,
        });
    }
    m.faces = faces.into();
    m
}

fn parts(m: &Mesh) -> Vec<String> {
    m.faces
        .iter()
        .map(|f| f.part.map(String::from).unwrap_or_default())
        .collect()
}

#[test]
fn auto_part_clusters_by_box_distance() {
    let mut e = editor_with(islands(), Mode::Polygon);
    let numbered = |distance| AutoPartOptions {
        distance,
        space: AutoPartSpace::Xz,
        prefix: "P".into(),
        random_names: false,
        seed: 0,
    };
    // 0 keeps every piece apart.
    e.dispatch(Command::AutoPart(numbered(0.))).unwrap();
    assert_eq!(parts(&mesh(&e)), ["P0", "P1", "P2", "P3"]);
    // The gaps are 0.8 and 0.1: 0.5 joins the far pair, 1 joins both pairs.
    e.dispatch(Command::AutoPart(numbered(0.5))).unwrap();
    assert_eq!(parts(&mesh(&e)), ["P0", "P1", "P2", "P2"]);
    e.dispatch(Command::AutoPart(numbered(1.))).unwrap();
    assert_eq!(parts(&mesh(&e)), ["P0", "P0", "P1", "P1"]);
    // Random names: seeded, 12 characters plus the prefix.
    let random = AutoPartOptions {
        random_names: true,
        ..numbered(1.)
    };
    e.dispatch(Command::AutoPart(random.clone())).unwrap();
    let names = parts(&mesh(&e));
    assert_eq!(names[0], names[1]);
    assert_ne!(names[0], names[2]);
    assert_eq!(names[0].len(), 13);
    e.dispatch(Command::AutoPart(random)).unwrap();
    assert_eq!(parts(&mesh(&e)), names, "same seed, same names");
    // Only the selected polygons change.
    e.scene.selection.faces = vec![3].into();
    e.dispatch(Command::AutoPart(numbered(0.))).unwrap();
    let after = parts(&mesh(&e));
    assert_eq!(after[3], "P0");
    assert_eq!(after[0], names[0]);
}
