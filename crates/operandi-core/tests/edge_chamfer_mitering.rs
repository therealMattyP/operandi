//! Edge Chamfer's Mitering (ECO-03, measured 2026-12-22): support lines
//! beside the chamfer. Offset 0.1, Segments 2, Mitering 0.05 unless a test
//! says otherwise; the expected points and counts are the measured ones.
use glam::DVec3;
use operandi_core::*;

/// Half the unit cube.
const H: f64 = 0.5;
/// The middle row of a two-segment round chamfer, Offset 0.1.
const K: f64 = 0.470711;
/// How closely the measured points were written down.
const CLOSE: f64 = 2e-6;

fn mesh(points: &[[f64; 3]], polygons: &[&[u32]]) -> Mesh {
    Mesh {
        vertices: points.iter().map(|&p| DVec3::from_array(p)).collect(),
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

/// The unit cube; points 5 and 6 are the top's (0.5, 0.5, -0.5) and
/// (0.5, 0.5, 0.5).
fn cube() -> Mesh {
    mesh(
        &[
            [-H, -H, -H],
            [H, -H, -H],
            [H, -H, H],
            [-H, -H, H],
            [-H, H, -H],
            [H, H, -H],
            [H, H, H],
            [-H, H, H],
        ],
        &[
            &[0, 1, 2, 3],
            &[7, 6, 5, 4],
            &[0, 4, 5, 1],
            &[1, 5, 6, 2],
            &[2, 6, 7, 3],
            &[3, 7, 4, 0],
        ],
    )
}

/// The same cube without its top.
fn open_cube() -> Mesh {
    let mut open = cube();
    open.faces.remove(1);
    open
}

/// A grid of 4 x 4 unit squares, its height from `z`; `at(x, y)` with x and
/// y from -2 to 2 names a point.
fn grid(z: impl Fn(f64) -> f64) -> Mesh {
    let points: Vec<[f64; 3]> = (0..25)
        .map(|i| (f64::from(i % 5) - 2., f64::from(i / 5) - 2.))
        .map(|(x, y)| [x, y, z(x)])
        .collect();
    let polygons: Vec<[u32; 4]> = (0..16)
        .map(|i| i % 4 + 5 * (i / 4))
        .map(|p| [p, p + 1, p + 6, p + 5])
        .collect();
    let polygons: Vec<&[u32]> = polygons.iter().map(|p| p.as_slice()).collect();
    mesh(&points, &polygons)
}
fn at(x: i32, y: i32) -> u32 {
    ((x + 2) + 5 * (y + 2)) as u32
}

/// The cube with every side cut two by two (26 points, 24 polygons).
fn cut_cube() -> Mesh {
    let mut out = mesh(&[], &[]);
    let source = cube();
    let mut add = |p: DVec3| {
        let found = out.vertices.iter().position(|q| q.distance(p) < CLOSE);
        found.unwrap_or_else(|| {
            out.vertices.push(p);
            out.vertices.len() - 1
        }) as u32
    };
    let mut polygons = Vec::new();
    for face in &source.faces {
        let c: Vec<DVec3> = face
            .vertices
            .iter()
            .map(|&v| source.vertices[v as usize])
            .collect();
        let middle = add(c.iter().sum::<DVec3>() / 4.);
        for i in 0..4 {
            let half = |j: usize| (c[i] + c[j]) / 2.;
            polygons.push([
                add(half((i + 3) % 4)),
                add(c[i]),
                add(half((i + 1) % 4)),
                middle,
            ]);
        }
    }
    out.faces = polygons
        .iter()
        .map(|p| Face {
            vertices: p.to_vec(),
            ..source.faces[0].clone()
        })
        .collect();
    out
}

fn point(m: &Mesh, p: [f64; 3]) -> u32 {
    let p = DVec3::from_array(p);
    let found = m.vertices.iter().position(|q| q.distance(p) < CLOSE);
    found.unwrap_or_else(|| panic!("no point at {p:?}")) as u32
}

struct Case {
    offset: f64,
    segments: u32,
    options: EdgeBevelOptions,
}
impl Case {
    fn new(mitering: f64) -> Self {
        Case {
            offset: 0.1,
            segments: 2,
            options: EdgeBevelOptions {
                support: mitering,
                ..Default::default()
            },
        }
    }
    fn result(&self, m: &Mesh, edges: &[(u32, u32)]) -> EdgeBevelResult {
        let settings = EdgeBevelSettings {
            width: self.offset,
            rows: self.segments,
            depth: 100.,
            chamfer: true,
            options: self.options.clone(),
        };
        let r = edge_bevel_with(m, edges, &settings, None).unwrap();
        r.mesh.validate().unwrap();
        let known: std::collections::BTreeSet<_> = r.mesh.edges().into_iter().collect();
        for edge in &r.selected_after {
            assert!(known.contains(edge), "{edge:?} isn't an edge any more");
        }
        r
    }
    fn run(&self, m: &Mesh, edges: &[(u32, u32)]) -> Mesh {
        self.result(m, edges).mesh
    }
}

fn counts(m: &Mesh) -> (usize, usize) {
    (m.vertices.len(), m.faces.len())
}

/// Every plain point stays and exactly `added` is new.
fn assert_added(plain: &Mesh, mitered: &Mesh, added: &[[f64; 3]]) {
    let has = |m: &Mesh, p: DVec3| m.vertices.iter().any(|q| q.distance(p) < CLOSE);
    for &p in &plain.vertices {
        assert!(has(mitered, p), "{p:?} moved");
    }
    let new: Vec<DVec3> = mitered
        .vertices
        .iter()
        .copied()
        .filter(|&p| !has(plain, p))
        .collect();
    for &p in added {
        assert!(has(mitered, DVec3::from_array(p)), "no {p:?} in {new:#?}");
    }
    assert_eq!(new.len(), added.len(), "{new:#?}");
}

/// The mesh is exactly these polygons, whatever order they and their
/// corners start in.
fn assert_polygons(m: &Mesh, points: &[[f64; 3]], polygons: &[&[usize]]) {
    let canonical = |v: Vec<u32>| {
        let first = (0..v.len()).min_by_key(|&i| v[i]).unwrap();
        (0..v.len()).map(|i| v[(first + i) % v.len()]).collect()
    };
    let sorted = |mut list: Vec<Vec<u32>>| {
        list.sort();
        list
    };
    let ids: Vec<u32> = points.iter().map(|&p| point(m, p)).collect();
    let want = polygons
        .iter()
        .map(|p| canonical(p.iter().map(|&i| ids[i]).collect()))
        .collect();
    let got = m
        .faces
        .iter()
        .map(|f| canonical(f.vertices.clone()))
        .collect();
    assert_eq!(sorted(got), sorted(want));
    assert_eq!(m.vertices.len(), points.len());
}

/// All orders of a point's axes.
fn swaps([a, b, c]: [f64; 3]) -> Vec<[f64; 3]> {
    let mut all = vec![
        [a, b, c],
        [a, c, b],
        [b, a, c],
        [b, c, a],
        [c, a, b],
        [c, b, a],
    ];
    all.sort_by(|x, y| x.partial_cmp(y).unwrap());
    all.dedup();
    all
}

const TOP_FRONT: (u32, u32) = (6, 7);
const CORNER: [(u32, u32); 3] = [(6, 7), (5, 6), (2, 6)];

#[test]
fn one_cube_edge_takes_a_line_on_each_side() {
    for mitering in [0.05, 0.1] {
        let plain = Case::new(0.).run(&cube(), &[TOP_FRONT]);
        assert_eq!(counts(&plain), (12, 8));
        let m = Case::new(mitering).run(&cube(), &[TOP_FRONT]);
        let q = H - 0.1 - mitering;
        assert_added(&plain, &m, &[[H, H, q], [-H, H, q], [H, q, H], [-H, q, H]]);
        assert_polygons(
            &m,
            &[
                [-H, -H, -H],
                [H, -H, -H],
                [H, -H, H],
                [-H, -H, H],
                [-H, H, -H],
                [H, H, -H],
                [H, H, 0.4],
                [-H, H, 0.4],
                [-H, 0.4, H],
                [H, 0.4, H],
                [H, H, q],
                [H, q, H],
                [-H, q, H],
                [-H, H, q],
                [H, K, K],
                [-H, K, K],
            ],
            &[
                &[0, 1, 2, 3],
                &[0, 3, 12, 8, 15, 7, 13, 4],
                &[1, 5, 10, 6, 14, 9, 11, 2],
                &[13, 7, 6, 10],
                &[10, 5, 4, 13],
                &[2, 11, 12, 3],
                &[11, 9, 8, 12],
                &[8, 9, 14, 15],
                &[15, 14, 6, 7],
                &[0, 4, 5, 1],
            ],
        );
    }
}

#[test]
fn an_upright_edge_ending_on_an_open_rim() {
    let (open, edge) = (open_cube(), [(2, 6)]);
    let plain = Case::new(0.).run(&open, &edge);
    assert_eq!(counts(&plain), (12, 7));
    let m = Case::new(0.05).run(&open, &edge);
    assert_eq!(counts(&m), (16, 9));
    let q = 0.35;
    assert_added(&plain, &m, &[[q, H, H], [q, -H, H], [H, H, q], [H, -H, q]]);
}

/// Half a cube edge: the end's point ahead only becomes a corner of the two
/// polygons beside it. (Operandi's plain chamfer closes such an end with
/// fewer zero-area polygons than the reference, EBC-B3-06, so the added
/// points and polygons are compared, not the totals.)
#[test]
fn an_end_partway_along_a_crease_takes_one_point_ahead() {
    let m = cut_cube();
    assert_eq!(counts(&m), (26, 24));
    let edge = [(point(&m, [-H, H, H]), point(&m, [0., H, H]))];
    let plain = Case::new(0.).run(&m, &edge);
    let mitered = Case::new(0.05).run(&m, &edge);
    let (q, o) = (0.35, 0.15);
    assert_added(
        &plain,
        &mitered,
        &[[-H, H, q], [-H, q, H], [0., H, q], [0., q, H], [o, H, H]],
    );
    assert_eq!(mitered.faces.len(), plain.faces.len() + 2);
}

#[test]
fn a_fold_from_the_border_to_the_middle() {
    let m = grid(|x| -0.5 * x.abs());
    let edges = [(at(0, -2), at(0, -1)), (at(0, -1), at(0, 0))];
    let plain = Case::new(0.).run(&m, &edges);
    let mitered = Case::new(0.05).run(&m, &edges);
    let c = 0.894427 * 0.15;
    let mut added = vec![[0., 0.15, 0.]];
    for y in [-2., -1., 0.] {
        added.extend([[c, y, -c / 2.], [-c, y, -c / 2.]]);
    }
    assert_added(&plain, &mitered, &added);
    assert_eq!(mitered.faces.len(), plain.faces.len() + 4);
}

/// ECO-03: three edges at a corner. The lines cross and cut the strips.
#[test]
fn three_edges_at_a_corner_cross() {
    let plain = Case::new(0.).run(&cube(), &CORNER);
    assert_eq!(counts(&plain), (20, 15));
    let m = Case::new(0.05).run(&cube(), &CORNER);
    assert_eq!(counts(&m), (38, 30));
    let q = 0.35;
    let mut added = Vec::new();
    for p in [[-H, H, q], [q, H, 0.4], [q, K, K], [q, q, H]] {
        added.extend(swaps(p));
    }
    assert_eq!(added.len(), 18);
    assert_added(&plain, &m, &added);
    let corners = |n: usize| m.faces.iter().filter(|f| f.vertices.len() == n).count();
    assert_eq!((corners(4), corners(8)), (27, 3));
}

/// ECO-03f: Segments and Shape change only the strip.
#[test]
fn segments_and_square() {
    let run = |segments, shape, mitering, edges: &[(u32, u32)]| {
        let mut case = Case::new(mitering);
        case.segments = segments;
        case.options.shape = shape;
        counts(&case.run(&cube(), edges))
    };
    let (round, square) = (EdgeBevelShape::Round, EdgeBevelShape::Square);
    assert_eq!(run(1, round, 0.05, &[TOP_FRONT]), (14, 9));
    assert_eq!(run(3, round, 0.05, &[TOP_FRONT]), (18, 11));
    assert_eq!(run(2, square, 0.05, &[TOP_FRONT]), (16, 12));
    assert_eq!(run(1, round, 0.05, &CORNER), (28, 22));
    assert_eq!(run(3, round, 0.05, &CORNER), (49, 40));
    assert_eq!(run(2, square, 0.05, &CORNER), (38, 33));
}

/// ECO-03b: two edges at a corner stop at one inset point.
#[test]
fn two_edges_at_a_corner_meet_at_one_inset_point() {
    let edges = [TOP_FRONT, (5, 6)];
    assert_eq!(counts(&Case::new(0.).run(&cube(), &edges)), (14, 10));
    let q = 0.35;
    let m = Case::new(0.05).run(&cube(), &edges);
    assert_polygons(
        &m,
        &[
            [-H, -H, -H],
            [H, -H, -H],
            [H, -H, H],
            [-H, -H, H],
            [-H, H, -H],
            [-H, H, 0.4],
            [0.4, H, -H],
            [H, 0.4, H],
            [H, 0.4, -H],
            [-H, 0.4, H],
            [0.4, H, 0.4],
            [q, H, -H],
            [H, q, -H],
            [H, q, H],
            [-H, q, H],
            [-H, H, q],
            [q, H, q],
            [K, K, K],
            [-H, K, K],
            [K, K, -H],
        ],
        &[
            &[0, 1, 2, 3],
            &[0, 3, 14, 9, 18, 5, 15, 4],
            &[0, 4, 11, 6, 19, 8, 12, 1],
            &[5, 10, 16, 15],
            &[10, 6, 11, 16],
            &[11, 4, 15, 16],
            &[1, 12, 13, 2],
            &[12, 8, 7, 13],
            &[2, 13, 14, 3],
            &[13, 7, 9, 14],
            &[9, 7, 17, 18],
            &[18, 17, 10, 5],
            &[7, 8, 19, 17],
            &[17, 19, 6, 10],
        ],
    );
}

/// ECO-03c: a closed ring inside the top and one round the sides.
#[test]
fn four_top_edges() {
    let edges = [(4, 5), (5, 6), (6, 7), (4, 7)];
    let plain = Case::new(0.).run(&cube(), &edges);
    assert_eq!(counts(&plain), (16, 14));
    let m = Case::new(0.05).run(&cube(), &edges);
    let q = 0.35;
    let mut added = Vec::new();
    for (x, z) in [(1., 1.), (1., -1.), (-1., 1.), (-1., -1.)] {
        added.extend([[x * q, H, z * q], [x * H, q, z * H]]);
    }
    assert_added(&plain, &m, &added);
    assert_eq!(counts(&m), (24, 22));
    assert!(m.faces.iter().all(|f| f.vertices.len() == 4));
}

/// ECO-03d: every face three by three, every strip cut twice.
#[test]
fn all_twelve_edges() {
    let edges = cube().edges();
    let plain = Case::new(0.).run(&cube(), &edges);
    assert_eq!(counts(&plain), (56, 54));
    let m = Case::new(0.05).run(&cube(), &edges);
    assert_eq!(counts(&m), (152, 150));
    assert!(m.faces.iter().all(|f| f.vertices.len() == 4));
    let q = 0.35;
    let mut added = Vec::new();
    for p in [[q, q, H], [q, 0.4, H], [q, K, K]] {
        for [x, y, z] in swaps(p) {
            for s in 0..8 {
                let sign = |bit: i32| if s & bit == 0 { 1. } else { -1. };
                added.push([x * sign(1), y * sign(2), z * sign(4)]);
            }
        }
    }
    assert_eq!(added.len(), 96);
    assert_added(&plain, &m, &added);
}

/// ECO-03a: Mitering runs along the side edge from the border point. (Mode
/// Width's border point itself is EBC-Q02's formula, 0.0002 off here, so
/// only the distance from it is checked.)
#[test]
fn mitering_runs_along_a_slanted_side() {
    let mut slanted = cube();
    slanted.vertices[5] = DVec3::new(0.8, H, -H);
    let run = |parallel, mode, mitering| {
        let mut case = Case::new(mitering);
        case.options.parallel = parallel;
        case.options.mode = mode;
        case.run(&slanted, &[TOP_FRONT])
    };
    let measured = [
        (true, [0.53, H, 0.4], [0.544367, H, 0.352109]),
        (false, [0.528735, H, 0.404217], [0.543102, H, 0.356326]),
    ];
    for (parallel, border, support) in measured {
        let plain = run(parallel, EdgeBevelMode::Inset, 0.);
        point(&plain, border);
        let m = run(parallel, EdgeBevelMode::Inset, 0.05);
        let q = 0.35;
        assert_added(&plain, &m, &[support, [H, q, H], [-H, q, H], [-H, H, q]]);
        assert_eq!(counts(&m), (16, 10));
    }
    let plain = run(true, EdgeBevelMode::Width, 0.);
    let m = run(true, EdgeBevelMode::Width, 0.05);
    let new = m.vertices.iter().filter(|p| !plain.vertices.contains(p));
    let nearest = |p: &DVec3| {
        let all = plain.vertices.iter().map(|q| q.distance(*p));
        all.fold(f64::INFINITY, f64::min)
    };
    let gaps: Vec<f64> = new.map(nearest).collect();
    assert_eq!(gaps.len(), 4);
    assert!(gaps.iter().all(|g| (g - 0.05).abs() < CLOSE), "{gaps:?}");
}

/// ECO-03e: a turn on a flat grid, and straight runs with ends inside it.
/// Measured at Segments 2; Segments doesn't change the support points
/// (ECO-03f). Operandi's plain chamfer refuses an end inside a flat surface
/// at even Segments (its middle row lands on the kept end point), so this
/// uses 1 and 3.
#[test]
fn runs_on_a_flat_grid() {
    for segments in 1..=4 {
        flat_grid_runs(segments);
    }
}

fn flat_grid_runs(segments: u32) {
    let m = grid(|_| 0.);
    let o = 0.15;
    let compare = |edges: &[(u32, u32)], added: &[[f64; 3]], polygons: usize| {
        let run = |mitering| {
            let mut case = Case::new(mitering);
            case.segments = segments;
            case.run(&m, edges)
        };
        let (plain, mitered) = (run(0.), run(0.05));
        assert_added(&plain, &mitered, added);
        assert_eq!(mitered.faces.len(), plain.faces.len() + polygons);
        mitered
    };
    let turned = compare(
        &[(at(0, -1), at(0, 0)), (at(0, 0), at(1, 0))],
        &[
            [o, -o, 0.],
            [-o, 0., 0.],
            [0., o, 0.],
            [o, -1., 0.],
            [-o, -1., 0.],
            [1., o, 0.],
            [1., -o, 0.],
            [0., -1.15, 0.],
            [1.15, 0., 0.],
        ],
        5,
    );
    // Outside the turn: one polygon from the line to the chamfer, no outer
    // corner point. (The reference rounds the chamfer's own side of it,
    // which Operandi's plain chamfer doesn't, EBC-Q-MIT3.)
    let around = [[0., o, 0.], [-o, 0., 0.], [-0.1, 0., 0.], [0., 0.1, 0.]];
    let around = around.map(|p| point(&turned, p));
    let outside = |f: &Face| f.vertices.len() == 4 && around.iter().all(|p| f.vertices.contains(p));
    assert_eq!(turned.faces.iter().filter(|f| outside(f)).count(), 1);
    compare(
        &[(at(0, -2), at(0, -1)), (at(0, -1), at(0, 0))],
        &[
            [o, -2., 0.],
            [-o, -2., 0.],
            [o, -1., 0.],
            [-o, -1., 0.],
            [o, 0., 0.],
            [-o, 0., 0.],
            [0., o, 0.],
        ],
        4,
    );
    compare(
        &[(at(-1, 0), at(0, 0)), (at(0, 0), at(1, 0))],
        &[
            [-1., o, 0.],
            [-1., -o, 0.],
            [0., o, 0.],
            [0., -o, 0.],
            [1., o, 0.],
            [1., -o, 0.],
            [1.15, 0., 0.],
            [-1.15, 0., 0.],
        ],
        4,
    );
}

/// ECO-03g, 03i: a line that reaches its side edge's far end is left out;
/// lines that meet become one. Lines past the far end or past each other are
/// left out too (EBC-Q-MIT1; the reference runs them off the mesh).
#[test]
fn lines_that_do_not_fit() {
    for (mitering, size) in [(0.8999, (16, 10)), (0.9, (12, 8)), (1.5, (12, 8))] {
        let m = Case::new(mitering).run(&cube(), &[TOP_FRONT]);
        assert_eq!(counts(&m), size);
    }
    let opposite = [TOP_FRONT, (4, 5)];
    let run = |mitering| Case::new(mitering).run(&cube(), &opposite);
    let plain = counts(&run(0.));
    assert_eq!(counts(&run(0.35)), (24, 14));
    assert_eq!(counts(&run(0.4)), (22, 13));
    // The two side faces' lines still fit; the top's two are gone.
    let past = run(0.45);
    assert_eq!(past.faces.len(), plain.1 + 2);
    // A closed ring that would turn inside out is left out as well.
    let ring = [(4, 5), (5, 6), (6, 7), (4, 7)];
    let m = Case::new(0.45).run(&cube(), &ring);
    assert_eq!(m.faces.iter().filter(|f| m.normal_is_up(f)).count(), 1);
}

trait Up {
    fn normal_is_up(&self, face: &Face) -> bool;
}
impl Up for Mesh {
    /// The polygon lies flat in the cube's top.
    fn normal_is_up(&self, face: &Face) -> bool {
        face.vertices
            .iter()
            .all(|&v| (self.vertices[v as usize].y - H).abs() < CLOSE)
    }
}

/// ECO-03h: with Offset 0 the edge stays and only the lines are added.
#[test]
fn offset_zero_adds_only_the_lines() {
    let mut case = Case::new(0.05);
    case.offset = 0.;
    let m = case.run(&cube(), &[TOP_FRONT]);
    assert_added(
        &cube(),
        &m,
        &[[H, H, 0.45], [-H, H, 0.45], [H, 0.45, H], [-H, 0.45, H]],
    );
    assert_eq!(counts(&m), (12, 8));
    case.options.support = 0.;
    assert_eq!(case.run(&cube(), &[TOP_FRONT]), cube());
}

#[test]
fn a_negative_mitering_is_refused() {
    let settings = EdgeBevelSettings {
        width: 0.1,
        rows: 2,
        depth: 100.,
        chamfer: true,
        options: Case::new(-0.1).options,
    };
    let error = edge_bevel_with(&cube(), &[TOP_FRONT], &settings, None).unwrap_err();
    assert!(error.contains("Mitering"), "{error}");
}

/// The tool: a live preview, Drop, undo, redo and save agree, and Mitering
/// starts at 0 on the next pick while Segments is kept (TLM3-02).
#[test]
fn the_tool_previews_drops_undoes_and_saves() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = cube().into();
    e.dispatch(Command::Mode(Mode::Edge)).unwrap();
    e.scene.selection.edges = vec![TOP_FRONT].into();
    let before = e.scene.clone();
    let preview = |e: &mut Editor, mitering: f64| {
        let mut p = e.session.live.as_ref().unwrap().params.clone();
        p.chamfer.offset = 0.1;
        p.chamfer.segments = 2;
        p.edge_bevel.support = mitering;
        e.dispatch(Command::Preview(p)).unwrap();
        counts(&e.scene.active().unwrap().mesh)
    };
    e.dispatch(Command::Activate(Tool::EdgeChamfer)).unwrap();
    assert_eq!(preview(&mut e, 0.05), (16, 10));
    assert_eq!(preview(&mut e, 0.), (12, 8));
    assert_eq!(preview(&mut e, 0.05), (16, 10));
    e.dispatch(Command::Drop).unwrap();
    let after = e.scene.clone();
    assert!(after.selection.edges.is_empty());
    let reopened = persistence::decode(&persistence::encode(&after).unwrap()).unwrap();
    assert_eq!(
        reopened.active().unwrap().mesh.faces,
        after.active().unwrap().mesh.faces
    );
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene, before);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(e.scene, after);
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Activate(Tool::EdgeChamfer)).unwrap();
    let again = &e.session.live.as_ref().unwrap().params;
    assert_eq!(again.edge_bevel.support, 0.);
    assert_eq!(again.chamfer.segments, 2);
    preview(&mut e, 0.05);
    e.dispatch(Command::Cancel).unwrap();
    assert_eq!(e.scene, before);
}

/// Mitering is a mesh distance like the Offset: on an item scaled by two
/// both are as typed in the mesh, twice that in the scene (DISTANCE-UNITS).
#[test]
fn mitering_ignores_the_item_scale() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.mesh = cube().into();
    item.transform.scale = DVec3::splat(2.);
    e.dispatch(Command::Mode(Mode::Edge)).unwrap();
    e.scene.selection.edges = vec![TOP_FRONT].into();
    e.dispatch(Command::Activate(Tool::EdgeChamfer)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.chamfer.offset = 0.1;
    p.edge_bevel.support = 0.05;
    e.dispatch(Command::Preview(p)).unwrap();
    point(&e.scene.active().unwrap().mesh, [H, H, 0.35]);
}

/// Every corner still has its UVs after the lines are cut.
#[test]
fn uvs_follow_the_lines() {
    let mut source = primitive::cube_geometry(DVec3::ZERO, DVec3::ONE).unwrap();
    let rows = source
        .faces
        .iter()
        .map(|f| {
            let square = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]];
            (0..f.vertices.len())
                .map(|i| Some(glam::DVec2::from_array(square[i])))
                .collect()
        })
        .collect::<Vec<_>>();
    source.uv_maps.insert("Texture".into(), rows);
    let edge = source.edges()[0];
    let m = Case::new(0.05).run(&source, &[edge]);
    assert_eq!(counts(&m), (16, 10));
    let map = &m.uv_maps["Texture"];
    assert!((0..m.faces.len()).all(|f| map[f].iter().all(Option::is_some)));
}

/// How many points and polygons Mitering 0.05 adds to the plain chamfer.
fn growth(m: &Mesh, edges: &[(u32, u32)]) -> (usize, usize) {
    let plain = counts(&Case::new(0.).run(m, edges));
    let mitered = counts(&Case::new(0.05).run(m, edges));
    (mitered.0 - plain.0, mitered.1 - plain.1)
}

/// ECO-03j: a T and a plus on a flat grid. One inset point between each two
/// chamfered edges, no strip cut; straight through on the T's straight side.
#[test]
fn a_t_and_a_plus_on_a_flat_grid() {
    let m = grid(|_| 0.);
    let across = [(-2, 0), (-1, 0), (0, 0), (1, 0)].map(|(x, y)| (at(x, y), at(x + 1, y)));
    let down = [(at(0, -2), at(0, -1)), (at(0, -1), at(0, 0))];
    let up = [(at(0, 0), at(0, 1)), (at(0, 1), at(0, 2))];
    let t = [&across[..], &down[..]].concat();
    assert_eq!(growth(&m, &t), (15, 12));
    let mitered = Case::new(0.05).run(&m, &t);
    let o = 0.15;
    for p in [[o, -o, 0.], [-o, -o, 0.], [0., o, 0.]] {
        point(&mitered, p);
    }
    let plus = [&t[..], &up[..]].concat();
    assert_eq!(growth(&m, &plus), (20, 16));
    let mitered = Case::new(0.05).run(&m, &plus);
    for p in [[o, o, 0.], [-o, o, 0.], [o, -o, 0.], [-o, -o, 0.]] {
        point(&mitered, p);
    }
}

/// ECO-03k: at a corner that isn't square the inset point lies Mitering from
/// both of the chamfer's borders, square to them.
#[test]
fn a_slanted_corner() {
    let mut slanted = cube();
    slanted.vertices[6] = DVec3::new(0.8, H, 0.6);
    let edges = [TOP_FRONT, (5, 6)];
    let plain = Case::new(0.).run(&slanted, &edges);
    let m = Case::new(0.05).run(&slanted, &edges);
    // The top is flat: the corner point and the inset point in it.
    let top = |m: &Mesh, near: f64| -> DVec3 {
        let inside = |p: &&DVec3| (p.y - H).abs() < CLOSE && p.x > near && p.z > near;
        let all: Vec<_> = m.vertices.iter().filter(inside).collect();
        *all.iter()
            .min_by(|a, b| (a.x + a.z).total_cmp(&(b.x + b.z)))
            .unwrap()
            .to_owned()
    };
    let (corner, inset) = (top(&plain, 0.3), top(&m, 0.3));
    let square_gap = |to: usize| {
        let along = (slanted.vertices[to] - slanted.vertices[6]).normalize();
        (inset - corner).cross(along).length()
    };
    assert!((square_gap(7) - 0.05).abs() < CLOSE);
    assert!((square_gap(5) - 0.05).abs() < CLOSE);
    assert_eq!(growth(&slanted, &edges), (6, 4));
    assert_eq!(growth(&slanted, &CORNER), (18, 15));
}

/// ECO-03l: Offset 0 at corners and turns.
#[test]
fn offset_zero_at_corners_and_turns() {
    let run = |m: &Mesh, edges: &[(u32, u32)]| {
        let mut case = Case::new(0.05);
        case.offset = 0.;
        case.run(m, edges)
    };
    assert_eq!(counts(&run(&cube(), &[TOP_FRONT, (5, 6)])), (14, 10));
    assert_eq!(counts(&run(&cube(), &CORNER)), (17, 12));
    let m = grid(|_| 0.);
    let short = [(at(0, -1), at(0, 0)), (at(0, 0), at(1, 0))];
    let long = [
        (at(0, -2), at(0, -1)),
        short[0],
        short[1],
        (at(1, 0), at(2, 0)),
    ];
    assert_eq!(counts(&run(&m, &long)), (36, 25));
    let turned = run(&m, &short);
    assert_eq!(counts(&turned), (34, 21));
    let o = 0.05;
    let triangle = [[0., 0., 0.], [-o, 0., 0.], [0., o, 0.]].map(|p| point(&turned, p));
    let is_it = |f: &Face| f.vertices.len() == 3 && triangle.iter().all(|p| f.vertices.contains(p));
    assert!(turned.faces.iter().any(is_it));
}

/// ECO-03m: Triangle Fan ends take the same five points; an end with two
/// edges ahead takes points on its side edges only.
#[test]
fn other_ends() {
    let m = cut_cube();
    let edge = [(point(&m, [-H, H, H]), point(&m, [0., H, H]))];
    let case = |mitering| {
        let mut case = Case::new(mitering);
        case.options.edge_end = operandi_core::edge_bevel::EdgeEnd::TriangleFan;
        case.run(&m, &edge)
    };
    let (plain, mitered) = (case(0.), case(0.05));
    let (q, o) = (0.35, 0.15);
    assert_added(
        &plain,
        &mitered,
        &[[-H, H, q], [-H, q, H], [0., H, q], [0., q, H], [o, H, H]],
    );
    // The reference's plain fan has one polygon more (EBC-Q-MIT3); Mitering
    // adds the same two.
    assert_eq!(mitered.faces.len(), plain.faces.len() + 2);

    // A chamfer coming up from the border to a point with one edge to each
    // side and two ahead (kept at Segments 1, EBC-Q-MIT3).
    let fan = mesh(
        &[
            [0., 0., 0.],
            [0., -1., 0.],
            [1., -1., 0.],
            [1., 0., 0.],
            [1., 1., 0.],
            [-1., 1., 0.],
            [-1., 0., 0.],
            [-1., -1., 0.],
        ],
        &[
            &[1, 2, 3, 0],
            &[0, 3, 4],
            &[0, 4, 5],
            &[0, 5, 6],
            &[7, 1, 0, 6],
        ],
    );
    let run = |mitering| {
        let mut case = Case::new(mitering);
        case.segments = 1;
        case.run(&fan, &[(0, 1)])
    };
    assert_added(
        &run(0.),
        &run(0.05),
        &[[o, 0., 0.], [-o, 0., 0.], [o, -1., 0.], [-o, -1., 0.]],
    );
}

#[test]
fn chamfer_profile_stays_even_around_rim() {
    let settings = EdgeBevelSettings {
        width: 0.1,
        rows: 1,
        depth: 100.,
        chamfer: true,
        options: EdgeBevelOptions {
            profile: ProfilePick {
                shape: Some(ProfileShape::SawNotch.into()),
                ..Default::default()
            },
            ..Default::default()
        },
    };
    let rim = [(4, 5), (5, 6), (6, 7), (4, 7)];
    let result = edge_bevel_with(&cube(), &rim, &settings, None).unwrap();
    for p in &result.mesh.vertices {
        let rotated = DVec3::new(-p.z, p.y, p.x);
        assert!(
            result
                .mesh
                .vertices
                .iter()
                .any(|q| q.distance(rotated) < CLOSE)
        );
    }
}
