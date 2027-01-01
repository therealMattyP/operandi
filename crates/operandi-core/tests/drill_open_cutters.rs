//! Drill cutters that stand edge-on or aren't closed (issue #3114,
//! booleans/EDGE-ON-CUTTERS.md EOC-01..24). The target is a cube from -1 to
//! 1 and the axis X, as measured; ours ties a loose end to the outline, so an
//! open cut gives two polygons where the reference has one (EOC-08).
use glam::{DQuat, DVec3};
use operandi_core::*;
use std::collections::{HashMap, HashSet};

/// Quads through `points`.
fn quads(points: &[[f64; 3]], quads: &[[u32; 4]]) -> Mesh {
    let mut m = Mesh::default();
    m.vertices
        .extend(points.iter().map(|&p| DVec3::from_array(p)));
    m.faces.extend(quads.iter().map(|q| Face {
        vertices: q.to_vec(),
        uv: None,
        material: "D".into(),
        smooth: false,
        part: None,
        material_label: None,
    }));
    m
}

/// A line of a (y, z) picture.
type Line = [(f64, f64); 2];

/// Walls along X from `x.0` to `x.1` over `lines`.
fn walls(x: (f64, f64), lines: &[Line]) -> Mesh {
    let mut points = Vec::new();
    let mut faces = Vec::new();
    for [a, b] in lines {
        let i = points.len() as u32;
        points.extend([
            [x.0, a.0, a.1],
            [x.1, a.0, a.1],
            [x.1, b.0, b.1],
            [x.0, b.0, b.1],
        ]);
        faces.push([i, i + 1, i + 2, i + 3]);
    }
    quads(&points, &faces)
}

const CORNERS: [(f64, f64); 4] = [(-0.4, -0.3), (-0.4, 0.6), (0.5, 0.6), (0.5, -0.3)];

/// The measured tube: four walls round y -0.4..0.5, z -0.3..0.6, sharing
/// their corners. `sides` of them, and with `cap` the end at `x.1`. With less
/// than three, some of the points are loose: they must not come along.
fn tube(x: (f64, f64), sides: usize, cap: bool) -> Mesh {
    let mut points = Vec::new();
    for (y, z) in CORNERS {
        points.extend([[x.0, y, z], [x.1, y, z]]);
    }
    let mut faces: Vec<[u32; 4]> = (0..sides as u32)
        .map(|i| {
            let j = (i + 1) % 4;
            [2 * i, 2 * j, 2 * j + 1, 2 * i + 1]
        })
        .collect();
    if cap {
        faces.push([1, 3, 5, 7]);
    }
    quads(&points, &faces)
}

fn cube() -> Mesh {
    Mesh::box_mesh(DVec3::ZERO, DVec3::splat(2.), 0).unwrap()
}

fn turned(mut m: Mesh, by: DQuat) -> Mesh {
    for v in &mut m.vertices {
        *v = by * *v;
    }
    m
}

fn scene(target: Mesh, driver: Mesh) -> (Editor, u64) {
    let mut e = Editor::default();
    let mut ids = Vec::new();
    for m in [target, driver] {
        e.dispatch(Command::NewMesh).unwrap();
        let item = e.scene.active_mut().unwrap();
        item.mesh = m.into();
        ids.push(item.id);
    }
    e.dispatch(Command::SelectItem(Some(ids[0]))).unwrap();
    e.synchronize_identities().unwrap();
    e.history.undo.clear();
    (e, ids[0])
}

fn mesh(e: &Editor, id: u64) -> &Mesh {
    &e.scene.items.iter().find(|i| i.id == id).unwrap().mesh
}

fn options(op: DrillOp) -> DrillOptions {
    DrillOptions {
        op,
        axis: DrillAxis::X,
        ..Default::default()
    }
}

fn axis(op: DrillOp) -> Command {
    Command::AxisDrill(options(op))
}

fn solid(op: DrillOp) -> Command {
    Command::SolidDrill(options(op))
}

fn area(m: &Mesh) -> f64 {
    let point = |v: u32| m.vertices[v as usize];
    (m.faces.iter())
        .map(|f| {
            let v = &f.vertices;
            (0..v.len())
                .map(|i| point(v[i]).cross(point(v[(i + 1) % v.len()])))
                .sum::<DVec3>()
                .length()
                / 2.
        })
        .sum()
}

/// Ordinary polygons that still make one closed skin.
#[track_caller]
fn whole(m: &Mesh, expected_area: f64) {
    m.validate().unwrap();
    assert!((area(m) - expected_area).abs() < 1e-9, "area {}", area(m));
    let mut uses: HashMap<(u32, u32), usize> = HashMap::new();
    for f in &m.faces {
        let v = &f.vertices;
        let once: HashSet<u32> = v.iter().copied().collect();
        assert_eq!(once.len(), v.len(), "a polygon uses a point twice");
        for i in 0..v.len() {
            let (a, b) = (v[i], v[(i + 1) % v.len()]);
            *uses.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    assert!(uses.values().all(|&n| n == 2), "the skin isn't closed");
    assert!(m.used_points().iter().all(|used| *used));
}

/// Runs `command` on the cube: points, polygons, once the skin is checked.
#[track_caller]
fn counts(driver: Mesh, command: Command) -> (usize, usize) {
    let (mut e, id) = scene(cube(), driver);
    e.dispatch(command).unwrap();
    let m = mesh(&e, id);
    whole(m, 24.);
    (m.vertices.len(), m.faces.len())
}

#[track_caller]
fn refused(driver: Mesh, command: Command, why: &str) {
    let (mut e, _) = scene(cube(), driver);
    let before = e.scene.clone();
    let err = e.dispatch(command).unwrap_err();
    assert!(err.contains(why), "{err}");
    assert_eq!(e.scene.items, before.items);
    assert!(e.history.undo.is_empty());
}

#[test]
fn walls_cut_lines_wherever_they_stand_along_the_axis() {
    // EOC-01, 02, 07, 08: both sides, the measured points, and two polygons
    // for every open cut.
    for x in [(-2., 2.), (0.5, 1.5), (-0.5, 0.5), (1.2, 1.6), (1., 1.5)] {
        // A closed ring: the inner polygon and a frame of two.
        assert_eq!(
            counts(tube(x, 4, false), axis(DrillOp::Slice)),
            (16, 10),
            "{x:?}"
        );
        assert_eq!(counts(tube(x, 3, false), axis(DrillOp::Slice)), (16, 8));
        assert_eq!(counts(tube(x, 2, false), axis(DrillOp::Slice)), (14, 8));
        assert_eq!(counts(tube(x, 1, false), axis(DrillOp::Slice)), (12, 8));
    }
}

#[test]
fn a_wall_right_across_splits_the_sides_its_line_runs_into() {
    // EOC-06, and two crossing walls.
    for x in [(-2., 2.), (0.5, 1.5)] {
        let across = [[(0.1, -1.5), (0.1, 1.5)]];
        let (mut e, id) = scene(cube(), walls(x, &across));
        e.dispatch(axis(DrillOp::Slice)).unwrap();
        let m = mesh(&e, id);
        whole(m, 24.);
        assert_eq!((m.vertices.len(), m.faces.len()), (12, 10));
        assert!(m.faces.iter().all(|f| f.vertices.len() == 4));
        for v in &m.vertices[8..] {
            assert!(v.distance(DVec3::new(v.x.signum(), 0.1, v.z.signum())) < 1e-12);
        }
    }
    let plus = [[(0.1, -1.5), (0.1, 1.5)], [(-1.5, 0.2), (1.5, 0.2)]];
    assert_eq!(
        counts(walls((0.5, 1.5), &plus), axis(DrillOp::Slice)),
        (18, 16)
    );
}

#[test]
fn only_edge_on_polygons_enclose_nothing() {
    // EOC-04, 05.
    for driver in [tube((0.5, 1.5), 4, false), tube((0.5, 1.5), 1, false)] {
        let sliced = counts(driver.clone(), axis(DrillOp::Slice));
        for (op, note) in [
            (DrillOp::Tunnel, "nothing was removed"),
            (DrillOp::Stencil, "nothing got Stencil"),
        ] {
            let (mut e, id) = scene(cube(), driver.clone());
            e.dispatch(axis(op)).unwrap();
            let m = mesh(&e, id);
            whole(m, 24.);
            assert_eq!((m.vertices.len(), m.faces.len()), sliced);
            assert!(m.faces.iter().all(|f| f.material != "Stencil"));
            assert!(e.scene.shader_tree.material_for_tag("Stencil").is_none());
            assert!(e.drill_note.as_deref().unwrap().contains(note));
        }
        refused(driver, axis(DrillOp::Core), "encloses no area along X");
    }
}

#[test]
fn an_open_box_encloses_what_its_end_covers() {
    // EOC-03, 09: the walls add nothing to the end's outline, and a closed
    // box still counts by its shadow.
    let mut closed = tube((0.5, 1.5), 4, true);
    let end = closed.faces[0].clone();
    closed.faces.push(Face {
        vertices: vec![0, 6, 4, 2],
        ..end
    });
    for driver in [tube((0.5, 1.5), 4, true), closed] {
        assert_eq!(counts(driver.clone(), axis(DrillOp::Slice)), (16, 10));
        for (op, left) in [(DrillOp::Core, 1.62), (DrillOp::Tunnel, 22.38)] {
            let (mut e, id) = scene(cube(), driver.clone());
            e.dispatch(axis(op)).unwrap();
            assert!((area(mesh(&e, id)) - left).abs() < 1e-9, "{op:?}");
        }
    }
}

#[test]
fn walls_right_on_an_edge_or_a_side_leave_no_gap() {
    // Ending exactly at the sides, lying on one, and through a corner; also
    // turned about the axis, where rounding decides what "exactly" is.
    let cases: [(&str, Vec<Line>, usize); 5] = [
        ("ends at both sides", vec![[(0.1, -1.), (0.1, 1.)]], 10),
        ("ends at one side", vec![[(0.1, 0.2), (0.1, 1.)]], 9),
        ("corner to corner", vec![[(-1., -1.), (1., 1.)]], 8),
        ("lies on a side", vec![[(1., -0.4), (1., 0.3)]], 8),
        (
            "a corner of the cube cut off",
            vec![[(1., 0.3), (0.3, 1.)]],
            10,
        ),
    ];
    for (name, lines, polygons) in cases {
        for degrees in [0f64, 10., 33., 45., 71.] {
            let by = DQuat::from_rotation_x(degrees.to_radians());
            let driver = turned(walls((0.5, 1.5), &lines), by);
            let (mut e, id) = scene(turned(cube(), by), driver);
            e.dispatch(axis(DrillOp::Slice))
                .unwrap_or_else(|err| panic!("{name} {degrees}: {err}"));
            let m = mesh(&e, id);
            whole(m, 24.);
            assert_eq!(m.faces.len(), polygons, "{name} {degrees}");
        }
    }
}

#[test]
fn solid_drill_slices_with_open_cutters() {
    // EOC-20, 21, 23: only where the polygons really cross the target.
    let across = [[(0.1, -1.5), (0.1, 1.5)]];
    let through = walls((-1.5, 1.5), &across);
    assert_eq!(counts(through, solid(DrillOp::Slice)), (12, 10));
    let strip = walls((-1.5, 1.5), &[[(0.1, -0.5), (0.1, 0.5)]]);
    assert_eq!(counts(strip, solid(DrillOp::Slice)), (12, 8));
    assert_eq!(
        counts(tube((-2., 2.), 4, false), solid(DrillOp::Slice)),
        (16, 10)
    );
    // Sticking out of one side, only that one is cut.
    assert_eq!(
        counts(tube((0.5, 1.5), 4, false), solid(DrillOp::Slice)),
        (12, 8)
    );
    assert_eq!(
        counts(tube((0.5, 1.5), 1, false), solid(DrillOp::Slice)),
        (10, 7)
    );
    // Lying on a side: its outline (EOC-24).
    let on_side = quads(
        &[
            [-0.5, -0.4, 1.],
            [0.5, -0.4, 1.],
            [0.5, 0.3, 1.],
            [-0.5, 0.3, 1.],
        ],
        &[[0, 1, 2, 3]],
    );
    assert_eq!(counts(on_side, solid(DrillOp::Slice)), (12, 8));
    // Inside and outside: nothing.
    for x in [(-0.5, 0.5), (1.2, 1.6)] {
        refused(tube(x, 4, false), solid(DrillOp::Slice), "doesn't reach");
    }
    // What is inside an open cutter isn't known (EOC-22).
    for op in [DrillOp::Core, DrillOp::Tunnel, DrillOp::Stencil] {
        refused(tube((-2., 2.), 4, false), solid(op), "Only Slice takes");
    }
}

#[test]
fn the_cut_undoes_in_one_step_and_is_the_boolean_seam() {
    let (mut e, id) = scene(cube(), tube((0.5, 1.5), 1, false));
    let before = e.scene.clone();
    e.dispatch(axis(DrillOp::Slice)).unwrap();
    // The cut itself, not what ties it to the outline (BTY-22).
    let m = mesh(&e, id);
    let seam = &m.attributes.edge_sets[mesh_attributes::BOOLEAN_SEAM_KEY];
    assert_eq!(seam.len(), 2);
    for &(a, b) in seam {
        let (a, b) = (m.vertices[a as usize], m.vertices[b as usize]);
        assert!((a.distance(b) - 0.9).abs() < 1e-12);
    }
    let after = m.clone();
    assert_eq!(e.history.undo.len(), 1);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.items, before.items);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(*mesh(&e, id), after);
}

#[test]
fn random_walls_cut_ordinary_polygons() {
    // Lines that cross, branch, touch and end anywhere, on a turned cube.
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut random = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut refused = Vec::new();
    for run in 0..120 {
        let by = DQuat::from_euler(
            glam::EulerRot::XYZ,
            random() * 6.,
            random() * 6.,
            random() * 6.,
        );
        let mut lines: Vec<Line> = Vec::new();
        for i in 0..1 + run % 9 {
            // Every third wall starts where the last one ended.
            let from = match lines.last() {
                Some(&[_, end]) if i % 3 != 0 => end,
                _ => (random() * 3. - 1.5, random() * 3. - 1.5),
            };
            lines.push([from, (random() * 3. - 1.5, random() * 3. - 1.5)]);
        }
        let driver = walls((-3., 3.), &lines);
        for (kind, command) in [
            ("axis", axis(DrillOp::Slice)),
            ("solid", solid(DrillOp::Slice)),
        ] {
            let (mut e, id) = scene(turned(cube(), by), driver.clone());
            match e.dispatch(command) {
                Ok(()) => whole(mesh(&e, id), 24.),
                Err(err) if err.contains("doesn't reach") => {}
                Err(err) => refused.push(format!("{run} {kind}: {err}")),
            }
        }
    }
    assert!(refused.is_empty(), "{refused:#?}");
}
