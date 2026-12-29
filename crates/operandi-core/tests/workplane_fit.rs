//! Align the work plane to the selection (Work Plane spec WP-20..28): the
//! plane is fixed through the selection and turned to face it.
use glam::{DMat3, DQuat, DVec3};
use operandi_core::workplane_fit::{fit_workplane, nearest_major_plane};
use operandi_core::*;

/// The spec's measured box: 1 x 2 x 3 m around (5, 1, 2), as the active
/// mesh, in `mode`.
fn box_editor(mode: Mode) -> Editor {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    e.scene.active_mut().unwrap().mesh =
        cube_geometry(DVec3::new(5., 1., 2.), DVec3::new(1., 2., 3.))
            .unwrap()
            .into();
    e.synchronize_identities().unwrap();
    e.scene.selection.mode = mode;
    e
}

fn mesh(e: &Editor) -> &Mesh {
    &e.scene.active().unwrap().mesh
}

/// The box's polygon facing `normal`.
fn face_facing(e: &Editor, normal: DVec3) -> u32 {
    (0..mesh(e).faces.len())
        .find(|&f| mesh(e).normal(f).dot(normal) > 0.99)
        .unwrap() as u32
}

fn point(e: &Editor, v: u32) -> DVec3 {
    mesh(e).vertices[v as usize]
}

fn close(a: DVec3, b: DVec3) -> bool {
    a.distance(b) < 1e-9
}

/// A right-handed set of unit axes.
fn assert_frame(f: DMat3) {
    for a in [f.x_axis, f.y_axis, f.z_axis] {
        assert!((a.length() - 1.).abs() < 1e-9, "unit axes {f}");
    }
    assert!((f.determinant() - 1.).abs() < 1e-9, "right-handed {f}");
}

fn editor_on_slanted_polygon() -> Editor {
    let mut e = box_editor(Mode::Polygon);
    let face = face_facing(&e, DVec3::Y);
    // The face stays closest to XZ, but its normal and in-plane axes turn.
    let turn = DQuat::from_rotation_z(0.3);
    for point in e.scene.active_mut().unwrap().mesh.vertices.iter_mut() {
        *point = turn * *point;
    }
    e.scene.selection.faces = vec![face].into();
    let plane = fit_workplane(&e.scene, 0);
    assert!(plane.fixed && plane.rotation.is_some());
    assert_eq!(plane.plane, 0);
    e.dispatch(Command::Workplane(plane)).unwrap();
    e
}

#[test]
fn aligned_workplane_orients_move() {
    let mut e = editor_on_slanted_polygon();
    let axes = e.scene.workplane.frame();
    let face = e.scene.selection.faces[0] as usize;
    let selected = mesh(&e).faces[face].vertices[0] as usize;
    let before = mesh(&e).vertices[selected];
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    assert!(e.handle_frame().unwrap().basis.abs_diff_eq(axes, 1e-9));
    let mut params = e.session.live.as_ref().unwrap().params.clone();
    params.delta = DVec3::Y;
    e.dispatch(Command::Preview(params)).unwrap();
    assert!(close(mesh(&e).vertices[selected], before + axes.y_axis));
    e.dispatch(Command::Drop).unwrap();
    assert!(close(mesh(&e).vertices[selected], before + axes.y_axis));
}

/// One Item-mode drag of `tool` by `delta` under (none) on the slanted
/// work plane; the active item's channels afterwards.
fn item_drag_on_slanted_plane(tool: Tool, delta: DVec3) -> (Editor, Transform, DMat3) {
    let mut e = editor_on_slanted_polygon();
    let axes = e.scene.workplane.frame();
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    let id = e.scene.selection.item.unwrap();
    let before = e.scene.item(id).unwrap().transform.clone();
    e.dispatch(Command::Activate(tool)).unwrap();
    let mut params = e.session.live.as_ref().unwrap().params.clone();
    params.delta = delta;
    e.dispatch(Command::Preview(params)).unwrap();
    e.dispatch(Command::Drop).unwrap();
    (e, before, axes)
}

#[test]
fn wpt30_item_move_follows_a_slanted_work_plane() {
    let (e, before, axes) = item_drag_on_slanted_plane(Tool::Move, DVec3::Y);
    let after = &e
        .scene
        .item(e.scene.selection.item.unwrap())
        .unwrap()
        .transform;
    assert!(close(after.translation, before.translation + axes.y_axis));
    assert_eq!(after.rotation, before.rotation);
}

#[test]
fn wpt31_item_rotate_with_none_writes_its_own_channel() {
    let (e, before, _) = item_drag_on_slanted_plane(Tool::Rotate, DVec3::new(0., 30., 0.));
    let after = &e
        .scene
        .item(e.scene.selection.item.unwrap())
        .unwrap()
        .transform;
    assert!(close(
        after.rotation,
        before.rotation + DVec3::new(0., 30f64.to_radians(), 0.)
    ));
    assert_eq!(after.translation, before.translation);
}

#[test]
fn wpt33_item_scale_with_none_writes_its_own_channel() {
    let (e, before, _) = item_drag_on_slanted_plane(Tool::Scale, DVec3::new(1., 2., 1.));
    let after = &e
        .scene
        .item(e.scene.selection.item.unwrap())
        .unwrap()
        .transform;
    assert!(close(after.scale, before.scale * DVec3::new(1., 2., 1.)));
    assert_eq!(after.rotation, before.rotation);
    assert_eq!(after.translation, before.translation);
}

#[test]
fn wp20_one_polygon_its_centre_its_normal_z_along_its_longest_edge() {
    for normal in [
        DVec3::X,
        -DVec3::X,
        DVec3::Y,
        -DVec3::Y,
        DVec3::Z,
        -DVec3::Z,
    ] {
        let mut e = box_editor(Mode::Polygon);
        let f = face_facing(&e, normal);
        e.scene.selection.faces = vec![f].into();
        let w = fit_workplane(&e.scene, 0);
        assert!(w.fixed);
        let frame = w.frame();
        assert_frame(frame);
        let expected = DVec3::new(5., 1., 2.) + normal * DVec3::new(0.5, 1., 1.5);
        assert!(
            close(w.center, expected),
            "centre {} for {normal}",
            w.center
        );
        assert!(
            close(frame.y_axis, normal),
            "normal {} for {normal}",
            frame.y_axis
        );
        // The face's longest side: Z (3 m) unless the face is across Z, then Y (2 m).
        let long = if normal.z != 0. { DVec3::Y } else { DVec3::Z };
        assert!(
            frame.z_axis.dot(long).abs() > 1. - 1e-9,
            "Z {} for {normal}",
            frame.z_axis
        );
        // Only the ground's own axes need no stored turn: the flat views
        // turn onto an upright face too (WP-90).
        assert_eq!(w.rotation.is_some(), frame != DMat3::IDENTITY);
    }
}

fn face(corners: &[u32]) -> Face {
    Face {
        vertices: corners.to_vec(),
        uv: None,
        material: Default::default(),
        smooth: false,
        part: None,
        material_label: None,
    }
}

/// The active mesh made of `points` and `polygons`.
fn mesh_editor(points: &[[f64; 3]], polygons: &[&[u32]]) -> Editor {
    let mut e = box_editor(Mode::Polygon);
    e.scene.active_mut().unwrap().mesh = Mesh {
        vertices: points.iter().map(|p| DVec3::from_array(*p)).collect(),
        faces: (polygons.iter())
            .map(|p| face(p))
            .collect::<Vec<_>>()
            .into(),
        ..Mesh::default()
    }
    .into();
    e.synchronize_identities().unwrap();
    e
}

/// WP-42h's box: its corners and its sides, in the order they were measured.
fn box_corners(center: [f64; 3], size: [f64; 3]) -> Vec<[f64; 3]> {
    let side = |axis: usize, high: bool| center[axis] + size[axis] * if high { 0.5 } else { -0.5 };
    (0..8)
        .map(|i| {
            [
                side(0, i & 4 != 0),
                side(1, i & 2 != 0),
                side(2, i & 1 != 0),
            ]
        })
        .collect()
}
const BOX_SIDES: [&[u32]; 6] = [
    &[0, 1, 3, 2],
    &[4, 6, 7, 5],
    &[0, 4, 5, 1],
    &[2, 3, 7, 6],
    &[0, 2, 6, 4],
    &[1, 5, 7, 3],
];

/// The measured numbers are printed to three decimals.
const PRINTED: f64 = 2e-3;

fn assert_plane(w: &Workplane, center: [f64; 3], x: [f64; 3], y: [f64; 3], what: &str) {
    let frame = w.frame();
    assert!(w.fixed, "{what}");
    assert_frame(frame);
    for (got, wanted) in [(w.center, center), (frame.x_axis, x), (frame.y_axis, y)] {
        let wanted = DVec3::from_array(wanted);
        assert!(
            got.distance(wanted) < PRINTED,
            "{what}: {got} is not {wanted}"
        );
    }
}

/// WP-42h's skewed box (H).
fn skewed_box() -> Editor {
    let points = [
        [0.3, 1.4, 1.6],
        [0.7, 1.6, 2.7],
        [1.7, -0.2, 0.5],
        [2.1, 0., 1.6],
        [-1.2, 1.4, 1.6],
        [-0.8, 1.6, 2.7],
        [0.2, -0.2, 0.5],
        [0.6, 0., 1.6],
    ];
    let [a, b, c, d, e, f] = BOX_SIDES;
    mesh_editor(&points, &[f, c, a, b, d, e])
}

/// The measured whole meshes of WP-42h, from every view plane: the view
/// plays no part.
#[test]
fn wp42_whole_meshes_match_the_measured_planes() {
    let cube = box_corners([0.; 3], [1.; 3]);
    let without = |side: usize| -> Vec<&[u32]> {
        let all = BOX_SIDES.iter().enumerate();
        all.filter(|(i, _)| *i != side).map(|(_, s)| *s).collect()
    };
    let floor = [[-1., 0., -2.], [-1., 0., 2.], [1., 0., 2.], [1., 0., -2.]];
    let wall = [[0., 0., 0.], [2., 0., 0.], [2., 2., 0.], [0., 2., 0.]];
    let half = std::f64::consts::FRAC_1_SQRT_2;
    let (x, y, z) = ([1., 0., 0.], [0., 1., 0.], [0., 0., 1.]);
    let uneven = [
        [0., 0., 0.],
        [2., 0.1, 0.2],
        [0.3, 0.1, 1.7],
        [0.4, 1.3, 0.2],
    ];
    let strip = [
        [0.134, 0.202, 0.177],
        [0.856, -0.416, 1.424],
        [1.692, -0.362, 0.144],
        [2.6, -0.482, 1.33],
        [3.339, 0.082, 0.044],
    ];
    let cases: [(&str, Editor, [[f64; 3]; 3]); 7] = [
        (
            "A, a box",
            mesh_editor(&box_corners([4., 5., 6.], [1., 2., 3.]), &BOX_SIDES),
            [[4., 5., 6.], y, z],
        ),
        (
            "B, uneven",
            mesh_editor(&uneven, &[&[0, 1, 2], &[0, 3, 1], &[0, 2, 3], &[1, 3, 2]]),
            [
                [1., 0.65, 0.85],
                [-0.866, 0.335, 0.370],
                [-0.406, -0.044, -0.913],
            ],
        ),
        (
            "D, a floor and a wall",
            mesh_editor(&[floor, wall].concat(), &[&[0, 1, 2, 3], &[4, 5, 6, 7]]),
            [[0.5, 1., 0.], x, [0., half, half]],
        ),
        (
            "E, a cube without one side",
            mesh_editor(&cube, &without(0)),
            [[0.; 3], y, x],
        ),
        (
            "F, a cube without its top",
            mesh_editor(&cube, &without(3)),
            [[0.; 3], x, y],
        ),
        (
            "H, a skewed box",
            skewed_box(),
            [
                [0.45, 0.7, 1.6],
                [0.385, 0.145, 0.912],
                [-0.856, 0.427, 0.293],
            ],
        ),
        (
            "I, a strip of triangles",
            mesh_editor(&strip, &[&[0, 1, 2], &[2, 1, 3], &[2, 3, 4]]),
            [
                [1.7365, -0.14, 0.734],
                [-0.980, 0.065, -0.189],
                [0.026, 0.979, 0.202],
            ],
        ),
    ];
    for (what, e, [center, x, y]) in cases {
        for view_plane in 0..3 {
            assert_plane(&fit_workplane(&e.scene, view_plane), center, x, y, what);
        }
    }
}

#[test]
fn wp42_several_polygons_are_fitted_together_in_any_order() {
    let mut e = mesh_editor(&box_corners([0.; 3], [1., 2., 3.]), &BOX_SIDES);
    for picked in [vec![4, 5], vec![5, 4]] {
        e.scene.selection.faces = picked.into();
        let w = fit_workplane(&e.scene, 1);
        assert_plane(&w, [0.; 3], [1., 0., 0.], [0., 1., 0.], "G");
    }
    // Two sides that meet: the middle of the box round them, not of their
    // centres, and between the ways they face.
    let (top, side) = (face_facing(&e, DVec3::Y), face_facing(&e, DVec3::X));
    e.scene.selection.faces = vec![top, side].into();
    let w = fit_workplane(&e.scene, 0);
    assert!(close(w.center, DVec3::ZERO), "{}", w.center);
    assert!(close(w.normal(), DVec3::new(1., 1., 0.).normalize()));
    assert_frame(w.frame());
}

/// WP-42g: an edge two selected polygons share is left out (mesh J), unless
/// that leaves none (WP-42i).
#[test]
fn wp42_edges_between_selected_polygons_do_not_count() {
    let mut e = skewed_box();
    e.scene.selection.faces = vec![0, 1].into();
    let (x, y) = ([-0.950, 0.257, 0.176], [0.285, 0.490, 0.824]);
    assert_plane(&fit_workplane(&e.scene, 0), [0.45, 0.8, 2.15], x, y, "J");

    let mut e = mesh_editor(&box_corners([4., 5., 6.], [1., 2., 3.]), &BOX_SIDES);
    let nothing_selected = fit_workplane(&e.scene, 0);
    e.scene.selection.faces = (0..6).collect::<Vec<u32>>().into();
    assert_eq!(fit_workplane(&e.scene, 0), nothing_selected);
}

/// WP-42g: with no two edges running the same way, the second one is X.
#[test]
fn wp42_a_lone_near_even_triangle_follows_its_second_edge() {
    let points = [[0., 0., 0.], [2., 0., 0.], [1., 0., -1.75]];
    let e = mesh_editor(&points, &[&[0, 1, 2]]);
    let frame = fit_workplane(&e.scene, 0).frame();
    let second = DVec3::new(-1., 0., -1.75).normalize();
    assert!(close(frame.x_axis, second), "{}", frame.x_axis);
    assert!(close(frame.y_axis, DVec3::Y), "{}", frame.y_axis);
}

#[test]
fn wp42_hidden_polygons_do_not_count() {
    let mut e = mesh_editor(&box_corners([0.; 3], [1., 2., 3.]), &BOX_SIDES);
    let only_top = face_facing(&e, DVec3::Y);
    let hidden = (0..6).filter(|f| *f != only_top).collect();
    e.scene.active_mut().unwrap().elements.hidden.faces = hidden;
    assert!(close(fit_workplane(&e.scene, 0).center, DVec3::Y));
    e.scene.selection.faces = (0..6).collect::<Vec<u32>>().into();
    let w = fit_workplane(&e.scene, 0);
    assert!(close(w.center, DVec3::Y) && close(w.normal(), DVec3::Y));
}

#[test]
fn wp42_selected_meshes_are_fitted_as_one() {
    let mut e = box_editor(Mode::Polygon);
    e.scene.new_mesh().unwrap();
    let second = e.scene.selection.item.unwrap();
    let mesh = cube_geometry(DVec3::new(-5., 1., 2.), DVec3::ONE).unwrap();
    e.scene.active_mut().unwrap().mesh = mesh.into();
    e.synchronize_identities().unwrap();
    let first = e.scene.items.iter().find(|i| i.is_mesh() && i.id != second);
    let first = first.unwrap().id;
    let alone = fit_workplane(&e.scene, 0);
    assert!(close(alone.center, DVec3::new(-5., 1., 2.)));
    e.scene.selection.also = vec![first].into();
    let both = fit_workplane(&e.scene, 0);
    // From -5.5 to 5.5 along X, and the first box's own sides elsewhere.
    assert!(
        close(both.center, DVec3::new(0., 1., 2.)),
        "{}",
        both.center
    );
    assert_frame(both.frame());
}

#[test]
fn wp22_one_point_moves_only_the_centre() {
    let mut e = box_editor(Mode::Vertex);
    let turned =
        Workplane::fixed_with_frame(DVec3::ONE, DMat3::from_quat(DQuat::from_rotation_x(0.3)));
    e.scene.workplane = turned.clone();
    e.scene.selection.vertices = vec![3].into();
    let w = fit_workplane(&e.scene, 0);
    assert!(close(w.center, point(&e, 3)));
    assert!(w.frame().abs_diff_eq(turned.frame(), 1e-9));
}

#[test]
fn wp23_three_points_centre_on_the_first_plane_through_all() {
    let mut e = box_editor(Mode::Vertex);
    let top = mesh(&e).faces[face_facing(&e, DVec3::Y) as usize]
        .vertices
        .clone();
    e.scene.selection.vertices = vec![top[1], top[2], top[3]].into();
    let w = fit_workplane(&e.scene, 0);
    assert!(close(w.center, point(&e, top[1])));
    assert!(close(w.normal(), DVec3::Y), "{}", w.normal());
    // A slanted triangle: three corners cut off the box's corner.
    let corner = (0..8u32)
        .find(|&v| close(point(&e, v), DVec3::new(5.5, 2., 3.5)))
        .unwrap();
    let neighbours: Vec<u32> = (0..8u32)
        .filter(|&v| {
            (point(&e, v) - point(&e, corner))
                .abs()
                .cmpgt(DVec3::splat(1e-9))
                .bitmask()
                .count_ones()
                == 1
        })
        .collect();
    assert_eq!(neighbours.len(), 3);
    e.scene.selection.vertices = neighbours.clone().into();
    let w = fit_workplane(&e.scene, 0);
    let n = w.normal();
    for v in &neighbours {
        assert!(
            (point(&e, *v) - w.center).dot(n).abs() < 1e-9,
            "every point on the plane"
        );
    }
    assert!(n.dot(DVec3::ONE) > 0., "faces out of the box");
    assert_frame(w.frame());
}

#[test]
fn wp24_four_points_their_middle_and_best_fit_plane() {
    let mut e = box_editor(Mode::Vertex);
    let side = mesh(&e).faces[face_facing(&e, -DVec3::Z) as usize]
        .vertices
        .clone();
    e.scene.selection.vertices = side.clone().into();
    let w = fit_workplane(&e.scene, 0);
    assert!(close(w.center, DVec3::new(5., 1., 0.5)), "{}", w.center);
    assert!(close(w.normal(), -DVec3::Z), "{}", w.normal());
}

#[test]
fn wp25_two_points_centre_on_the_first_z_along_the_line() {
    let mut e = box_editor(Mode::Vertex);
    let top = mesh(&e).faces[face_facing(&e, DVec3::Y) as usize]
        .vertices
        .clone();
    e.scene.selection.vertices = vec![top[0], top[2]].into();
    let w = fit_workplane(&e.scene, 0);
    assert!(close(w.center, point(&e, top[0])));
    let line = (point(&e, top[2]) - point(&e, top[0])).normalize();
    assert!(close(w.frame().z_axis, line));
    assert!(
        close(w.normal(), DVec3::Y),
        "a level line keeps the plane level"
    );
    assert_frame(w.frame());
}

#[test]
fn wp26_edges_midpoint_shared_corner_or_average() {
    let mut e = box_editor(Mode::Edge);
    let top = mesh(&e).faces[face_facing(&e, DVec3::Y) as usize]
        .vertices
        .clone();
    let (a, b, c, d) = (top[0], top[1], top[2], top[3]);
    e.scene.selection.edges = vec![(a, b)].into();
    let w = fit_workplane(&e.scene, 0);
    assert!(close(w.center, (point(&e, a) + point(&e, b)) / 2.));
    assert!(close(
        w.frame().z_axis.abs(),
        (point(&e, b) - point(&e, a)).normalize().abs()
    ));

    e.scene.selection.edges = vec![(a, b), (b, c)].into();
    let w = fit_workplane(&e.scene, 0);
    assert!(close(w.center, point(&e, b)), "the shared corner");
    // WPE-2: the pick order says which way it faces, here into the box.
    assert!(close(w.normal(), -DVec3::Y));

    e.scene.selection.edges = vec![(a, b), (b, c), (c, d)].into();
    let w = fit_workplane(&e.scene, 0);
    assert!(close(w.center, DVec3::new(5., 2., 2.)), "{}", w.center);
    assert!(close(w.normal(), DVec3::Y));
}

#[test]
fn wp27_nothing_selected_uses_the_visible_polygons() {
    let e = box_editor(Mode::Polygon);
    let w = fit_workplane(&e.scene, 1);
    assert!(w.fixed, "WP-13: still fixes a plane");
    assert!(close(w.center, DVec3::new(5., 1., 2.)));
    assert_frame(w.frame());

    // No mesh at all: the view's plane through the origin.
    let mut e = Editor::default();
    e.scene.selection.mode = Mode::Vertex;
    let w = fit_workplane(&e.scene, 2);
    assert!(w.fixed);
    assert_eq!((w.plane, w.center, w.rotation), (2, DVec3::ZERO, None));
}

#[test]
fn wp28_items_take_the_first_items_position_and_axes() {
    let mut e = box_editor(Mode::Item);
    let id = e.scene.selection.item.unwrap();
    let item = e.scene.item_mut(id).unwrap();
    item.transform.translation = DVec3::new(3., 4., 5.);
    item.transform.rotation = DVec3::new(0., 40f64.to_radians(), 0.);
    item.transform.scale = DVec3::new(2., 3., 4.);
    let w = fit_workplane(&e.scene, 0);
    assert!(close(w.center, DVec3::new(3., 4., 5.)));
    let expected = DMat3::from_rotation_y(40f64.to_radians());
    assert!(w.frame().abs_diff_eq(expected, 1e-9), "{}", w.frame());
}

/// WP-28: with several items the one picked first sets the plane, not the
/// one picked last.
#[test]
fn wp28_the_item_picked_first_sets_the_plane() {
    let mut e = box_editor(Mode::Item);
    let mut ids = vec![e.scene.selection.item.unwrap()];
    for _ in 0..2 {
        e.scene.new_mesh().unwrap();
        ids.push(e.scene.selection.item.unwrap());
    }
    for (&id, at) in ids.iter().zip([3., 6., 9.]) {
        let item = e.scene.item_mut(id).unwrap();
        item.transform.translation = DVec3::new(at, 0., 0.);
        item.transform.rotation = DVec3::new(0., (10. * at).to_radians(), 0.);
    }
    // Picked in another order than the Item List's.
    for (order, at) in [([1, 2, 0], 6.), ([2, 0, 1], 9.), ([0, 1, 2], 3.)] {
        e.dispatch(Command::SelectItems(vec![ids[order[0]]]))
            .unwrap();
        for &later in &order[1..] {
            e.dispatch(Command::ToggleItemSelection(ids[later]))
                .unwrap();
        }
        let w = fit_workplane(&e.scene, 0);
        assert!(close(w.center, DVec3::new(at, 0., 0.)), "{}", w.center);
        let expected = DMat3::from_rotation_y((10. * at).to_radians());
        assert!(w.frame().abs_diff_eq(expected, 1e-9), "{}", w.frame());
    }
}

/// WP-42: in Items mode with nothing selected the plane is fixed with its
/// centre and rotation all zero, whichever way the view faces.
#[test]
fn wp42_items_mode_with_nothing_selected_is_flat_at_the_origin() {
    let mut e = box_editor(Mode::Item);
    let id = e.scene.selection.item.unwrap();
    e.scene.item_mut(id).unwrap().transform.translation = DVec3::new(3., 4., 5.);
    e.dispatch(Command::SelectItems(vec![])).unwrap();
    assert!(e.scene.selected_items().is_empty());
    for view_plane in 0..3 {
        let w = fit_workplane(&e.scene, view_plane);
        assert!(w.fixed, "from view plane {view_plane}");
        assert_eq!(
            (w.plane, w.center, w.rotation),
            (0, DVec3::ZERO, None),
            "from view plane {view_plane}"
        );
    }
}

#[test]
fn a_turned_plane_is_accepted_saved_and_reopened() {
    let mut e = box_editor(Mode::Polygon);
    let (top, side) = (face_facing(&e, DVec3::Y), face_facing(&e, DVec3::X));
    e.scene.selection.faces = vec![top, side].into();
    let w = fit_workplane(&e.scene, 0);
    e.dispatch(Command::Workplane(w.clone())).unwrap();
    assert_eq!(e.scene.workplane, w);
    // An undo step (Jason, 2026-12-06).
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.workplane, Workplane::default());
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(e.scene.workplane, w);

    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], 95);
    let again = persistence::decode(&bytes).unwrap();
    assert!(again.workplane.frame().abs_diff_eq(w.frame(), 1e-12));

    // An unturned plane keeps the older number.
    e.scene.workplane = Workplane {
        fixed: true,
        plane: 1,
        center: DVec3::ONE,
        rotation: None,
    };
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert!(doc["version"].as_u64().unwrap() < 95);
}

#[test]
fn a_damaged_turn_is_refused() {
    let mut e = Editor::default();
    let mut bad = Workplane::fixed_with_frame(DVec3::ZERO, DMat3::from_rotation_x(0.4));
    bad.rotation = Some(DQuat::from_xyzw(0., 0., 0., 2.));
    assert!(e.dispatch(Command::Workplane(bad)).is_err());
    assert_eq!(e.scene.workplane, Workplane::default());
}

#[test]
fn a_slanted_normal_takes_the_nearest_major_plane() {
    assert_eq!(nearest_major_plane(DVec3::new(0.2, 0.3, 0.9)), 2);
    assert_eq!(nearest_major_plane(DVec3::new(-0.8, 0.5, 0.1)), 1);
    assert_eq!(nearest_major_plane(DVec3::new(0.1, -0.7, 0.6)), 0);
    assert_eq!(nearest_major_plane(DVec3::ZERO), 0);
    assert_eq!(nearest_major_plane(DVec3::NAN), 0);
}

/// Picks `edges` and answers the plane, which must be the same for them in
/// the other order (WPE-5).
fn plane_of_edges(e: &mut Editor, edges: &[(u32, u32)]) -> Workplane {
    e.scene.selection.mode = Mode::Edge;
    let backwards = edges.iter().rev().map(|&(a, b)| (b, a));
    e.scene.selection.edges = backwards.collect::<Vec<_>>().into();
    let other = fit_workplane(&e.scene, 1);
    e.scene.selection.edges = edges.to_vec().into();
    let plane = fit_workplane(&e.scene, 0);
    assert!(close(plane.center, other.center), "{edges:?}");
    assert!(
        plane.frame().abs_diff_eq(other.frame(), 1e-9),
        "{edges:?} in another order: {} is not {}",
        other.frame(),
        plane.frame()
    );
    plane
}

/// `x` may point either way: the measured results have no pattern there
/// (WPE-8).
fn assert_edges(e: &mut Editor, edges: &[(u32, u32)], c: [f64; 3], x: [f64; 3], y: [f64; 3]) {
    let w = plane_of_edges(e, edges);
    let same_way = w.frame().x_axis.dot(DVec3::from_array(x)) > 0.;
    let x = if same_way { x } else { x.map(|v| -v) };
    assert_plane(&w, c, x, y, &format!("{edges:?}"));
}

/// WPE-3 and WPE-4, the measured box.
#[test]
fn wpe_several_edges_of_a_box() {
    let e = &mut mesh_editor(&box_corners([0.; 3], [1., 2., 3.]), &BOX_SIDES);
    let half = 0.5f64.sqrt();
    let neither = ([0.182, -0.818, 0.545], [0.949, 0., -0.316]);
    assert_edges(e, &[(0, 1), (3, 7)], [0.; 3], neither.0, neither.1);
    let diagonal = ([0.447, 0.894, 0.], [0.894, -0.447, 0.]);
    assert_edges(e, &[(0, 1), (6, 7)], [0.; 3], diagonal.0, diagonal.1);
    let one_side = [(1, 5), (3, 7)];
    assert_edges(e, &one_side, [0., 0., 1.5], [1., 0., 0.], [0., 0., 1.]);
    let three = [(0, 1), (2, 3), (6, 7)];
    assert_edges(e, &three, [0.; 3], [0., 0., 1.], [-half, half, 0.]);
    let round_a_side = [(1, 5), (5, 7), (7, 3), (3, 1)];
    assert_edges(e, &round_a_side, [0., 0., 1.5], [0., 1., 0.], [0., 0., 1.]);
}

/// WPE-2: the corner, X along the edge picked first, and the order counts.
#[test]
fn wpe2_two_edges_with_a_shared_corner_follow_the_pick_order() {
    let e = &mut mesh_editor(&box_corners([0.; 3], [1., 2., 3.]), &BOX_SIDES);
    e.scene.selection.mode = Mode::Edge;
    let corner = [-0.5, 1., 1.5];
    for (edges, x, y) in [
        ([(3, 7), (2, 3)], [1., 0., 0.], [0., 1., 0.]),
        ([(2, 3), (3, 7)], [0., 0., -1.], [0., -1., 0.]),
    ] {
        e.scene.selection.edges = edges.to_vec().into();
        assert_plane(&fit_workplane(&e.scene, 0), corner, x, y, "corner");
    }
}

/// WPE-6 and WPE-7, our own choices: nothing says which way to face, and
/// the plane still comes out steady.
#[test]
fn wpe_edges_that_face_no_way_at_all() {
    let e = &mut mesh_editor(&box_corners([0.; 3], [1., 2., 3.]), &BOX_SIDES);
    let four_parallel = [(0, 1), (2, 3), (6, 7), (4, 5)];
    assert_edges(e, &four_parallel, [0.; 3], [0., 0., 1.], [1., 0., 0.]);
    // As thick as it is wide: the world axis squarest to the edges.
    let e = &mut mesh_editor(&box_corners([0.; 3], [2., 2., 3.]), &BOX_SIDES);
    assert_edges(e, &four_parallel, [0.; 3], [0., 0., 1.], [0., 1., 0.]);
    // Loose, and balanced round the world's origin without being flat.
    let points = [
        [-1., -0.2, -3.],
        [1., 0.2, -3.],
        [-1., 0.2, 3.],
        [1., -0.2, 3.],
    ];
    let e = &mut mesh_editor(&points, &[&[0, 1, 2], &[1, 0, 3]]);
    let w = plane_of_edges(e, &[(0, 1), (2, 3)]);
    assert!(close(w.center, DVec3::ZERO));
    assert!(w.normal().y > 0.9, "{}", w.normal());
}

/// Edges on one line have no plane of their own and still give a usable one.
#[test]
fn wpe_edges_on_one_line() {
    let points = [[1., 0., 0.], [2., 0., 0.], [3., 0., 0.], [4., 0., 0.]];
    let mut e = mesh_editor(&points, &[]);
    for edges in [vec![(0, 1), (2, 3)], vec![(0, 1), (1, 2)]] {
        e.scene.selection.mode = Mode::Edge;
        e.scene.selection.edges = edges.into();
        let w = fit_workplane(&e.scene, 0);
        assert_frame(w.frame());
        assert!(w.normal().dot(DVec3::X).abs() < 1e-9, "{}", w.normal());
    }
}

/// Where a point of the reporter's rounded cube lies: -1, 0 or 1 along each
/// axis, all but the middle.
type Spot = [i32; 3];

/// #2667's mesh: a 1 m cube round the origin, subdivided and rounded once.
struct RoundedCube {
    editor: Editor,
    spots: Vec<Spot>,
}

impl RoundedCube {
    fn new() -> Self {
        let line = [-1, 0, 1];
        let spots: Vec<Spot> = (line.iter())
            .flat_map(|&x| line.map(|y| [x, y, 0]))
            .flat_map(|[x, y, _]| line.map(|z| [x, y, z]))
            .filter(|s| *s != [0; 3])
            .collect();
        let points: Vec<[f64; 3]> = spots
            .iter()
            .map(|s| {
                let out = match s.iter().filter(|v| **v != 0).count() {
                    3 => 5. / 18.,
                    2 => 0.375,
                    _ => 0.5,
                };
                s.map(|v| v as f64 * out)
            })
            .collect();
        let index = |s: Spot| spots.iter().position(|o| *o == s).unwrap() as u32;
        let mut polygons = Vec::new();
        for axis in 0..3 {
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            for out in [-1, 1] {
                for (a, b) in [(1, 1), (-1, 1), (-1, -1), (1, -1)] {
                    let spot = |along_u: i32, along_v: i32| {
                        let mut s = [0; 3];
                        (s[axis], s[u], s[v]) = (out, along_u, along_v);
                        index(s)
                    };
                    let mut corners = [spot(0, 0), spot(a, 0), spot(a, b), spot(0, b)];
                    if a * b * out < 0 {
                        corners.reverse();
                    }
                    polygons.push(corners);
                }
            }
        }
        let polygons: Vec<&[u32]> = polygons.iter().map(|p| p.as_slice()).collect();
        let editor = mesh_editor(&points, &polygons);
        Self { editor, spots }
    }
    fn edge(&self, a: Spot, b: Spot) -> (u32, u32) {
        let index = |s| self.spots.iter().position(|o| *o == s).unwrap() as u32;
        (index(a), index(b))
    }
}

/// #2667: outline edges on opposite sides of the rounded top give a plane
/// that lies straight, in the middle.
#[test]
fn wpe4_opposite_outline_edges_of_a_rounded_cube_lie_straight() {
    let mut cube = RoundedCube::new();
    let across_z = [
        cube.edge([-1, 1, 1], [0, 1, 1]),
        cube.edge([0, 1, 1], [1, 1, 1]),
        cube.edge([-1, 1, -1], [0, 1, -1]),
        cube.edge([0, 1, -1], [1, 1, -1]),
    ];
    let across_x = [
        cube.edge([1, 1, -1], [1, 1, 0]),
        cube.edge([1, 1, 0], [1, 1, 1]),
        cube.edge([-1, 1, -1], [-1, 1, 0]),
        cube.edge([-1, 1, 0], [-1, 1, 1]),
    ];
    for edges in [across_z, across_x] {
        let w = plane_of_edges(&mut cube.editor, &edges);
        let frame = w.frame();
        assert!(w.center.distance(DVec3::Y * 0.326) < PRINTED, "{w:?}");
        assert!(close(frame.y_axis, DVec3::Y), "{frame}");
        let straight = |v: DVec3| close(v, DVec3::X) || close(v, DVec3::Z);
        assert!(straight(frame.x_axis), "{frame}");
    }
    let two = [
        cube.edge([-1, 1, -1], [0, 1, -1]),
        cube.edge([-1, 1, 1], [0, 1, 1]),
    ];
    let w = plane_of_edges(&mut cube.editor, &two);
    assert!(w.normal().dot(DVec3::Y) > 0.9, "{}", w.normal());
}
