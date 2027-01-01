//! Move and Sew (uv_ops/move_sew.rs, #2127): the measured rules MAS-01..05
//! recorded under UVO-P03 in docs/SPECIFICATION_QUESTIONS.md.
use glam::{DVec2, DVec3};
use operandi_core::uv_ops::*;
use operandi_core::*;

type Quad = [DVec2; 4];

/// A flat grid of 1 m quads whose UVs are `uvs[row][column]`, each quad's
/// corners running bottom left, bottom right, top right, top left.
fn grid(uvs: &[Vec<Quad>]) -> Mesh {
    let columns = uvs[0].len();
    let point = |row: usize, column: usize| (row * (columns + 1) + column) as u32;
    let mut mesh = Mesh::default();
    for row in 0..=uvs.len() {
        for column in 0..=columns {
            mesh.vertices
                .push(DVec3::new(column as f64, row as f64, 0.));
        }
    }
    let mut faces = Vec::new();
    let mut rows = Vec::new();
    for (row, quads) in uvs.iter().enumerate() {
        for (column, quad) in quads.iter().enumerate() {
            faces.push(Face {
                vertices: vec![
                    point(row, column),
                    point(row, column + 1),
                    point(row + 1, column + 1),
                    point(row + 1, column),
                ],
                uv: None,
                material: "Default".into(),
                smooth: false,
                part: None,
                material_label: None,
            });
            rows.push(quad.map(Some).to_vec());
        }
    }
    mesh.faces = faces.into();
    mesh.uv_maps.insert("Texture".into(), rows);
    mesh.attributes.current_uv_map = Some("Texture".into());
    mesh
}

/// A square turned by `degrees` about its lower left corner `at`.
fn square(at: (f64, f64), size: f64, degrees: f64) -> Quad {
    let turn = DVec2::from_angle(degrees.to_radians());
    [(0., 0.), (1., 0.), (1., 1.), (0., 1.)]
        .map(|(u, v)| DVec2::from(at) + turn.rotate(DVec2::new(u, v) * size))
}

/// `mesh` with these edges selected, each picked on the given polygon.
fn picked(mesh: Mesh, picks: &[((u32, u32), Option<u32>)]) -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = mesh.into();
    e.dispatch(Command::Mode(Mode::Edge)).unwrap();
    e.scene.selection.edges = picks.iter().map(|p| p.0).collect::<Vec<_>>().into();
    e.dispatch(Command::RememberUvEdgePicks {
        map: "Texture".into(),
        previous: None,
        remove: false,
        hits: picks.iter().filter_map(|p| Some((p.0, p.1?))).collect(),
    })
    .unwrap();
    e
}

fn sew(e: &mut Editor, connect: ConnectTo, scale: bool) -> Result<()> {
    e.dispatch(Command::UvOp(UvOp::MoveSew { connect, scale }))
        .map(|_| ())
}

fn quad(e: &Editor, face: usize) -> Quad {
    let rows = &e.scene.active().unwrap().mesh.uv_maps["Texture"];
    std::array::from_fn(|corner| rows[face][corner].unwrap())
}

#[track_caller]
fn assert_near(a: Quad, b: Quad) {
    for (a, b) in a.into_iter().zip(b) {
        assert!((a - b).length() < 1e-9, "{a} is not {b}");
    }
}

/// The edge between the two quads of `two_squares`.
const SEAM: (u32, u32) = (1, 4);

/// The left square, and a right one half as big and turned 30 degrees.
fn two_squares() -> [Quad; 2] {
    [square((0.1, 0.1), 0.2, 0.), square((0.6, 0.5), 0.1, 30.)]
}

fn two(quads: [Quad; 2], pick: Option<u32>) -> Editor {
    picked(grid(&[quads.to_vec()]), &[(SEAM, pick)])
}

#[test]
fn selected_keeps_the_picked_island_and_unselected_the_other() {
    use ConnectTo::*;
    let [left, right] = two_squares();
    for (pick, connect, stays) in [
        (0, Selected, 0),
        (1, Selected, 1),
        (0, Unselected, 1),
        (1, Unselected, 0),
    ] {
        let mut e = two([left, right], Some(pick));
        sew(&mut e, connect, true).unwrap();
        if stays == 0 {
            assert_eq!(quad(&e, 0), left, "picked {pick}, {connect:?}");
            assert_near(quad(&e, 1), square((0.3, 0.1), 0.2, 0.));
        } else {
            assert_eq!(quad(&e, 1), right, "picked {pick}, {connect:?}");
            let turn = DVec2::from_angle(30_f64.to_radians());
            let at = right[0] - turn * 0.1;
            assert_near(quad(&e, 0), square(at.into(), 0.1, 30.));
        }
    }
}

#[test]
fn several_edges_give_the_plain_average_turn_and_scale() {
    // The right island's two seam edges are turned 10 and 40 degrees and
    // are 1/2 and 1/4 as long as the left island's: turn back 25, scale 3.
    let low = DVec2::new(3., 0.);
    let step = |degrees: f64, length: f64| DVec2::from_angle((90. + degrees).to_radians()) * length;
    let middle = low + step(10., 0.5);
    let top = middle + step(40., 0.25);
    let far = DVec2::new(1., 0.);
    let left = [square((0., 0.), 1., 0.), square((0., 1.), 1., 0.)];
    let mesh = grid(&[
        vec![left[0], [low, low + far, middle + far, middle]],
        vec![left[1], [middle, middle + far, top + far, top]],
    ]);
    let mut e = picked(mesh, &[((1, 4), Some(0)), ((4, 7), Some(2))]);
    sew(&mut e, ConnectTo::Selected, true).unwrap();
    assert_eq!((quad(&e, 0), quad(&e, 2)), (left[0], left[1]));
    for (left, right) in [(0, 1), (2, 3)] {
        assert_eq!(quad(&e, left)[1], quad(&e, right)[0]);
        assert_eq!(quad(&e, left)[2], quad(&e, right)[3]);
    }
    // The outer edge isn't sewn, so it shows what the island did.
    let was = middle - low;
    let now = quad(&e, 1)[2] - quad(&e, 1)[1];
    assert!((now.length() / was.length() - 3.).abs() < 1e-9);
    assert!((was.angle_to(now).to_degrees() + 25.).abs() < 1e-9);
}

#[test]
fn without_scale_the_lower_point_lands_and_the_other_end_is_pulled() {
    let [left, right] = two_squares();
    let mut e = two([left, right], Some(0));
    sew(&mut e, ConnectTo::Selected, false).unwrap();
    let mut expected = square((0.3, 0.1), 0.1, 0.);
    expected[3] = left[2];
    assert_eq!(quad(&e, 0), left);
    assert_near(quad(&e, 1), expected);
}

#[test]
fn no_edge_stays_selected_and_one_undo_brings_everything_back() {
    let mut e = two(two_squares(), Some(0));
    let before = e.scene.clone();
    sew(&mut e, ConnectTo::Selected, true).unwrap();
    assert_eq!(e.scene.selection.mode, Mode::Edge);
    assert!(e.scene.selection.edges.is_empty());
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene, before);
}

#[test]
fn points_and_polygons_are_refused() {
    for mode in [Mode::Vertex, Mode::Polygon] {
        let mut e = two(two_squares(), None);
        e.dispatch(Command::Mode(mode)).unwrap();
        e.scene.selection.vertices = vec![1, 4].into();
        e.scene.selection.faces = vec![0].into();
        let before = e.scene.clone();
        assert!(sew(&mut e, ConnectTo::Selected, true).is_err());
        assert_eq!(e.scene, before);
    }
}

/// Three squares of different sizes and turns; edges (1, 5) and (2, 6) join
/// the first to the middle and the middle to the last.
fn chain(first: u32, second: u32) -> (Editor, [Quad; 3]) {
    let quads = [
        square((0., 0.), 1., 0.),
        square((3., 1.), 2., 30.),
        square((8., 2.), 0.5, -20.),
    ];
    let picks = [((1, 5), Some(first)), ((2, 6), Some(second))];
    (picked(grid(&[quads.to_vec()]), &picks), quads)
}

#[test]
fn both_outer_islands_come_to_the_middle_one() {
    let (mut e, quads) = chain(1, 1);
    sew(&mut e, ConnectTo::Selected, true).unwrap();
    let turn = DVec2::from_angle(30_f64.to_radians());
    let along = |by: f64| (quads[1][0] + turn * by).into();
    assert_eq!(quad(&e, 1), quads[1]);
    assert_near(quad(&e, 0), square(along(-2.), 2., 30.));
    assert_near(quad(&e, 2), square(along(2.), 2., 30.));
}

#[test]
fn the_last_island_follows_the_middle_one() {
    let (mut e, quads) = chain(0, 1);
    sew(&mut e, ConnectTo::Selected, true).unwrap();
    assert_eq!(quad(&e, 0), quads[0]);
    assert_near(quad(&e, 1), square((1., 0.), 1., 0.));
    assert_near(quad(&e, 2), square((2., 0.), 1., 0.));
}

#[test]
fn the_middle_island_stretches_to_reach_both_outer_ones() {
    let (mut e, quads) = chain(0, 2);
    sew(&mut e, ConnectTo::Selected, true).unwrap();
    assert_eq!((quad(&e, 0), quad(&e, 2)), (quads[0], quads[2]));
    let expected = [quads[0][1], quads[2][0], quads[2][3], quads[0][2]];
    assert_near(quad(&e, 1), expected);
}

#[test]
fn without_a_picked_side_no_island_moves() {
    let [left, right] = two_squares();
    let mut e = two([left, right], None);
    sew(&mut e, ConnectTo::Selected, true).unwrap();
    let (low, high) = ((left[1] + right[0]) / 2., (left[2] + right[3]) / 2.);
    assert_near(quad(&e, 0), [left[0], low, high, left[3]]);
    assert_near(quad(&e, 1), [low, right[1], right[2], high]);

    let mut e = two([left, right], None);
    let before = e.scene.clone();
    let error = sew(&mut e, ConnectTo::Unselected, true).unwrap_err();
    assert!(error.contains("pick its side"), "{error}");
    assert_eq!(e.scene, before);
}

#[test]
fn a_mirrored_island_is_turned_face_up() {
    let left = square((0., 0.), 1., 0.);
    let mirrored = square((-3., 0.), 1., 0.).map(|p| DVec2::new(-p.x, p.y));
    let mut e = two([left, mirrored], Some(0));
    sew(&mut e, ConnectTo::Selected, true).unwrap();
    assert_near(quad(&e, 1), square((1., 0.), 1., 0.));
}

#[test]
fn average_brings_both_islands_halfway_at_their_middle_size() {
    // The seam edges face opposite ways, so averaging their ends alone
    // would shrink both islands to nothing.
    let quads = [square((0., 0.), 1., 0.), square((5., 3.), 3., 180.)];
    for pick in [None, Some(0)] {
        let mut e = two(quads, pick);
        sew(&mut e, ConnectTo::Average, true).unwrap();
        let [left, right] = [quad(&e, 0), quad(&e, 1)];
        assert_near(
            [left[1], left[2], left[1], left[2]],
            [right[0], right[3], right[0], right[3]],
        );
        for quad in [left, right] {
            assert!((quad[1].distance(quad[0]) - 2.).abs() < 1e-9);
        }
        let middle = (left[1] + left[2]) / 2.;
        assert!((middle - DVec2::new(3., 1.)).length() < 1e-9, "{middle}");
    }
}

/// #3181: an edge picked on one side of a UV seam selects only that side's
/// island for the island commands; the other island stays put.
#[test]
fn island_commands_keep_to_the_picked_side_of_a_seam() {
    // Both islands are turned, so Quick Align has work on either; the edge
    // is picked on the left one.
    let left = square((0.1, 0.1), 0.2, 20.);
    let [_, right] = two_squares();
    for op in [
        UvOp::QuickAlign(AxisChoice::Auto),
        UvOp::ToOrigin { udim: 1001 },
    ] {
        let mut e = two([left, right], Some(0));
        e.dispatch(Command::UvOp(op.clone())).unwrap();
        assert_ne!(quad(&e, 0), left, "{op:?} left the picked island alone");
        assert_eq!(quad(&e, 1), right, "{op:?} changed the unpicked island");
    }
}

/// #3181: Quick Align turns an island by the edge picked on it, not by one
/// picked earlier on the island across a seam.
#[test]
fn quick_align_ignores_an_edge_picked_on_the_next_island() {
    // The middle square's left and right edges lean by different angles.
    let mut middle = square((1., 1.), 1., 20.);
    middle[2] += DVec2::new(0.4, 0.);
    let turned = |picks: &[((u32, u32), Option<u32>)]| {
        let row = vec![square((0., 3.), 1., 0.), middle, square((4., 0.), 1., 0.)];
        let mut e = picked(grid(&[row]), picks);
        e.dispatch(Command::UvOp(UvOp::QuickAlign(AxisChoice::Auto)))
            .unwrap();
        quad(&e, 1)
    };
    let right_edge = ((2, 6), Some(1));
    let alone = turned(&[right_edge]);
    assert!((alone[2] - alone[1]).x.abs() < 1e-9, "the edge is upright");
    assert_eq!(turned(&[((1, 5), Some(0)), right_edge]), alone);
}
