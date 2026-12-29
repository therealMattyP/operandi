//! Clamp, Quantize, Jitter, Smooth and Unify on colour maps
//! (SPEC-WEIGHT-EXTRAS v1.8, WX-05, WX-140..161) on the spec's cube.
//! Polygon 1 is the top (points 4 7 6 5), 2 has points 0 4 5 1, 5 has
//! 3 7 4 0.
use glam::{DVec3, DVec4};
use operandi_core::*;
use serde_json::{Value, json};

const FACES: [[u32; 4]; 6] = [
    [0, 1, 2, 3],
    [4, 7, 6, 5],
    [0, 4, 5, 1],
    [1, 5, 6, 2],
    [2, 6, 7, 3],
    [3, 7, 4, 0],
];

fn rgb(r: f64, g: f64, b: f64) -> DVec4 {
    DVec4::new(r, g, b, 1.)
}

fn grey(v: f64) -> DVec4 {
    rgb(v, v, v)
}

/// The cube with a picked map "C": `points` and `corners`
/// (polygon, point, colour).
fn cube(kind: &str, points: &[(u32, DVec4)], corners: &[(usize, u32, DVec4)]) -> Editor {
    let at = |i: usize| {
        let x = if matches!(i % 4, 1 | 2) { 0.5 } else { -0.5 };
        let z = if i % 4 >= 2 { 0.5 } else { -0.5 };
        DVec3::new(x, if i >= 4 { 0.5 } else { -0.5 }, z)
    };
    let face = |f: &[u32; 4]| Face {
        vertices: f.to_vec(),
        uv: None,
        material: "Default".into(),
        smooth: false,
        part: None,
        material_label: None,
    };
    let mesh = Mesh {
        vertices: (0..8).map(at).collect(),
        faces: FACES.iter().map(face).collect(),
        ..Default::default()
    };
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = mesh.into();
    e.synchronize_identities().unwrap();
    run(&mut e, "vertMap.new", json!({"name": "C", "type": kind})).unwrap();
    let mut rows = vec![vec![None; 4]; 6];
    for &(f, v, c) in corners {
        rows[f][place(f, v)] = Some(c);
    }
    let a = &mut e.scene.active_mut().unwrap().mesh.attributes;
    a.point_colors
        .insert("C".into(), points.iter().copied().collect());
    if !corners.is_empty() {
        a.corner_colors.insert("C".into(), rows);
    }
    e.history.undo.clear();
    e
}

fn place(f: usize, v: u32) -> usize {
    FACES[f].iter().position(|&p| p == v).unwrap()
}

fn run(e: &mut Editor, name: &str, args: Value) -> Result<()> {
    command_exec::run(e, name, args.as_object().unwrap()).map(|_| ())
}

fn edit(e: &mut Editor, op: &str, args: Value) -> Result<()> {
    run(e, &format!("operandi.colorMap.{op}"), args)
}

fn point(e: &Editor, v: u32) -> Option<DVec4> {
    let a = &e.scene.active().unwrap().mesh.attributes;
    a.point_colors["C"].get(&v).copied()
}

fn corner(e: &Editor, f: usize, v: u32) -> Option<DVec4> {
    e.scene.active().unwrap().mesh.attributes.corner_colors["C"][f][place(f, v)]
}

fn select(e: &mut Editor, mode: Mode, points: &[u32], faces: &[u32]) {
    e.dispatch(Command::Mode(mode)).unwrap();
    e.scene.selection.vertices = points.to_vec().into();
    e.scene.selection.faces = faces.to_vec().into();
}

fn close(a: Option<DVec4>, b: DVec4) -> bool {
    a.is_some_and(|a| a.abs_diff_eq(b, 1e-5))
}

/// A bright map: points 4 and 5, and point 4's corners on 1 and 2.
fn bright(kind: &str) -> Editor {
    cube(
        kind,
        &[(4, rgb(0.9, 0.2, 0.6)), (5, grey(0.8))],
        &[(1, 4, rgb(0.7, 0.1, 0.9)), (2, 4, grey(0.6))],
    )
}

#[test]
fn nothing_selected_changes_points_and_corners() {
    let mut e = bright("rgb");
    edit(&mut e, "clamp", json!({"cutoff": 0.5})).unwrap();
    assert_eq!(point(&e, 4), Some(rgb(0.5, 0.2, 0.5)), "WX-05, alpha stays");
    assert_eq!(corner(&e, 1, 4), Some(rgb(0.5, 0.1, 0.5)), "WX-142");
    assert_eq!(corner(&e, 2, 4), Some(grey(0.5)));
    assert_eq!(point(&e, 0), None, "empty points stay empty");
    assert_eq!(e.history.undo.len(), 1, "one step");
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(point(&e, 4), Some(rgb(0.9, 0.2, 0.6)));
    assert_eq!(corner(&e, 1, 4), Some(rgb(0.7, 0.1, 0.9)));

    edit(&mut e, "quantize", json!({"amount": 0.25})).unwrap();
    assert_eq!(point(&e, 4), Some(rgb(1., 0.25, 0.5)), "WX-20");
    assert_eq!(corner(&e, 2, 4), Some(grey(0.5)));
}

#[test]
fn selected_points_and_edges_leave_the_corners() {
    for mode in [Mode::Vertex, Mode::Edge] {
        let mut e = bright("rgb");
        select(&mut e, mode, &[4], &[]);
        if mode == Mode::Edge {
            e.scene.selection.edges = vec![(0, 4)].into();
        }
        edit(&mut e, "clamp", json!({"cutoff": 0.5})).unwrap();
        assert_eq!(point(&e, 4), Some(rgb(0.5, 0.2, 0.5)));
        assert_eq!(point(&e, 5), Some(grey(0.8)));
        assert_eq!(corner(&e, 1, 4), Some(rgb(0.7, 0.1, 0.9)), "WX-140, 149");
    }
}

#[test]
fn selected_polygons_change_only_their_own_corners() {
    let mut e = bright("rgb");
    select(&mut e, Mode::Polygon, &[], &[1]);
    edit(&mut e, "clamp", json!({"cutoff": 0.5})).unwrap();
    assert_eq!(point(&e, 4), Some(rgb(0.5, 0.2, 0.5)));
    assert_eq!(corner(&e, 1, 4), Some(rgb(0.5, 0.1, 0.5)));
    assert_eq!(corner(&e, 2, 4), Some(grey(0.6)), "WX-141");
}

#[test]
fn jitter_moves_every_component_on_its_own() {
    let mut e = bright("rgba");
    let before = (point(&e, 4).unwrap(), corner(&e, 2, 4).unwrap());
    let args = json!({"amount": 0.1, "seed": 7});
    edit(&mut e, "jitter", args.clone()).unwrap();
    let after = (point(&e, 4).unwrap(), corner(&e, 2, 4).unwrap());
    let mut seen = Vec::new();
    for d in [after.0 - before.0, after.1 - before.1] {
        for offset in d.to_array() {
            assert!(offset != 0. && offset.abs() <= 0.1, "WX-31, WX-160");
            assert!(!seen.contains(&offset));
            seen.push(offset);
        }
    }
    e.dispatch(Command::Undo).unwrap();
    edit(&mut e, "jitter", args).unwrap();
    assert_eq!(point(&e, 4), Some(after.0), "the seed repeats");
    // An RGB map's alpha isn't part of it.
    let mut e = bright("rgb");
    edit(&mut e, "jitter", json!({"amount": 0.1})).unwrap();
    assert_eq!(point(&e, 4).unwrap().w, 1.);
}

/// WX-143, 144: the measured example, point 4 alone at 100 %.
#[test]
fn smooth_averages_a_points_corners_and_replaces_them() {
    let mut e = cube(
        "rgb",
        &[
            (4, grey(0.4)),
            (0, grey(0.)),
            (5, grey(0.5)),
            (7, grey(0.7)),
        ],
        &[
            (1, 4, grey(0.8)),
            (2, 4, grey(0.85)),
            (2, 0, grey(0.8)),
            (2, 5, grey(0.8)),
        ],
    );
    select(&mut e, Mode::Vertex, &[4], &[]);
    edit(&mut e, "smooth", json!({"amount": 1, "count": 1})).unwrap();
    assert!(close(point(&e, 4), grey(0.60833)), "{:?}", point(&e, 4));
    assert_eq!((corner(&e, 1, 4), corner(&e, 2, 4)), (None, None));
    assert_eq!(corner(&e, 2, 0), Some(grey(0.8)), "not smoothed, stays");
    assert_eq!(point(&e, 0), Some(grey(0.)));
}

/// WX-148: equal corners each count, and so does the point value when
/// every polygon has a corner. WX-147: a point with only corners.
#[test]
fn smooth_counts_every_corner_once() {
    let around = [(0, grey(0.3)), (5, grey(0.4)), (7, grey(0.5))];
    let run = |own: Option<f64>, corners: &[(usize, u32, DVec4)]| {
        let mut points = around.to_vec();
        points.extend(own.map(|v| (4, grey(v))));
        let mut e = cube("rgb", &points, corners);
        select(&mut e, Mode::Vertex, &[4], &[]);
        edit(&mut e, "smooth", json!({"amount": 1, "count": 1})).unwrap();
        point(&e, 4)
    };
    let twice = [(1, 4, grey(0.8)), (2, 4, grey(0.8))];
    assert!(close(run(Some(0.4), &twice), grey(0.46667)));
    let all = [(1, 4, grey(0.8)), (2, 4, grey(0.9)), (5, 4, grey(1.))];
    assert!(close(run(Some(0.4), &all), grey((0.775 + 1.2) / 4.)));
    assert!(close(run(None, &twice), grey((0.8 + 1.2) / 4.)));
}

#[test]
fn smooth_fills_empty_points_and_needs_an_rgb_map() {
    let mut e = cube("rgb", &[(0, grey(1.))], &[]);
    edit(&mut e, "smooth", json!({"amount": 0.5, "count": 2})).unwrap();
    assert!((0..8).all(|v| point(&e, v).is_some_and(|c| c.w == 1.)));
    let mut e = bright("rgba");
    assert!(
        edit(&mut e, "smooth", json!({"amount": 1})).is_err(),
        "WX-161"
    );
    assert_eq!(point(&e, 4), Some(rgb(0.9, 0.2, 0.6)));
    assert!(e.history.undo.is_empty());
}

#[test]
fn unify_judges_each_corner_and_removes_at_the_cutoff() {
    let mut e = cube(
        "rgb",
        &[(4, grey(0.5))],
        &[
            (1, 4, rgb(0.5, 0.75, 0.5)),
            (2, 4, grey(1.)),
            (1, 7, grey(0.5)),
        ],
    );
    edit(&mut e, "unify", json!({"cutoff": 0.25})).unwrap();
    assert_eq!(corner(&e, 1, 4), None, "WX-151: exactly at Cutoff goes");
    assert_eq!(corner(&e, 2, 4), Some(grey(1.)), "WX-150");
    assert_eq!(corner(&e, 1, 7), Some(grey(0.5)), "WX-152: no point value");
    assert_eq!(point(&e, 4), Some(grey(0.5)));
}

#[test]
fn unify_goes_by_polygons_and_counts_alpha() {
    let mut e = bright("rgb");
    select(&mut e, Mode::Vertex, &[4], &[]);
    assert!(edit(&mut e, "unify", json!({})).is_err(), "WX-153");
    assert!(corner(&e, 1, 4).is_some() && corner(&e, 2, 4).is_some());
    select(&mut e, Mode::Polygon, &[], &[2]);
    edit(&mut e, "unify", json!({})).unwrap();
    assert!(corner(&e, 1, 4).is_some() && corner(&e, 2, 4).is_none());

    let own = [(1, 4, DVec4::new(0.5, 0.5, 0.5, 0.4))];
    let mut e = cube("rgba", &[(4, grey(0.5))], &own);
    edit(&mut e, "unify", json!({"cutoff": 0.3})).unwrap();
    assert!(corner(&e, 1, 4).is_some(), "WX-160");
}

#[test]
fn bad_settings_and_no_change_leave_no_step() {
    let mut e = bright("rgb");
    for (op, args) in [
        ("quantize", json!({"amount": 0})),
        ("jitter", json!({"amount": -1})),
        ("smooth", json!({"amount": 1, "count": 1_000_000})),
        ("unify", json!({"cutoff": -1})),
    ] {
        assert!(edit(&mut e, op, args).is_err(), "{op}");
    }
    edit(&mut e, "clamp", json!({"cutoff": 5})).unwrap();
    edit(&mut e, "smooth", json!({})).unwrap();
    assert!(e.history.undo.is_empty());
    e.dispatch(Command::PickColorMaps(Vec::new())).unwrap();
    assert!(edit(&mut e, "clamp", json!({"cutoff": 0})).is_err());
}
