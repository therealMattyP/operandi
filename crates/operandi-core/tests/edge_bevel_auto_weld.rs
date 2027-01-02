//! Edge Bevel's Auto Weld (the maintainer, 2026-12-31): the bevel stops
//! growing where its new points meet, and the points that met become one
//! (`edges/edge_bevel_hold.rs`).
use glam::{DVec2, DVec3};
use operandi_core::*;
use std::f64::consts::{FRAC_PI_2, TAU};

type Edges = Vec<(u32, u32)>;
type Outline = Vec<[f64; 2]>;

/// Two points closer than this should have become one.
const SAME_PLACE: f64 = 1e-7;

fn face(v: &[u32]) -> Face {
    Face {
        vertices: v.to_vec(),
        uv: None,
        material: Default::default(),
        smooth: false,
        part: None,
        material_label: None,
    }
}

/// `outline`, counter-clockwise, as the top (points n..2n) and bottom (0..n)
/// of a prism of height `h`.
fn prism(outline: &[[f64; 2]], h: f64) -> Mesh {
    let n = outline.len() as u32;
    let at = |y: f64| outline.iter().map(move |p| DVec3::new(p[0], y, -p[1]));
    let mut faces = vec![
        face(&(0..n).rev().collect::<Vec<_>>()),
        face(&(n..2 * n).collect::<Vec<_>>()),
    ];
    faces.extend((0..n).map(|i| face(&[i, (i + 1) % n, n + (i + 1) % n, n + i])));
    Mesh {
        vertices: at(0.).chain(at(h)).collect(),
        faces: faces.into(),
        ..Default::default()
    }
}

/// The edges around a prism's top.
fn top(n: u32) -> Edges {
    (0..n).map(|i| edge_key(n + i, n + (i + 1) % n)).collect()
}

fn edge_key(a: u32, b: u32) -> (u32, u32) {
    (a.min(b), a.max(b))
}

fn rectangle(w: f64, d: f64) -> Outline {
    vec![[0., 0.], [w, 0.], [w, d], [0., d]]
}

fn circle(n: usize) -> Outline {
    let angle = |i| TAU * i as f64 / n as f64;
    (0..n).map(|i| [angle(i).cos(), angle(i).sin()]).collect()
}

/// A rectangle with corners of radius `r`, `k` sides each.
fn rounded(w: f64, d: f64, r: f64, k: usize) -> Outline {
    let centres = [[w - r, d - r], [r, d - r], [r, r], [w - r, r]];
    (0..4)
        .flat_map(|q| {
            (0..=k).map(move |i| {
                let a = FRAC_PI_2 * (q as f64 + i as f64 / k as f64);
                [centres[q][0] + r * a.cos(), centres[q][1] + r * a.sin()]
            })
        })
        .collect()
}

fn t_shape() -> Outline {
    vec![
        [0., 0.],
        [1., 0.],
        [1., 2.],
        [2., 2.],
        [2., 3.],
        [-1., 3.],
        [-1., 2.],
        [0., 2.],
    ]
}

fn settings(width: f64, rows: u32, auto_weld: bool) -> EdgeBevelSettings {
    EdgeBevelSettings {
        width,
        rows,
        depth: 100.,
        chamfer: false,
        options: EdgeBevelOptions {
            auto_weld,
            ..Default::default()
        },
    }
}

fn joined(m: &Mesh, edges: &Edges, width: f64, rows: u32) -> Mesh {
    let made = edge_bevel_with(m, edges, &settings(width, rows, true), None)
        .unwrap_or_else(|e| panic!("{width} {rows}: {e}"));
    check_sound(&made);
    made.mesh
}

/// A valid mesh: no polygon without area, no two points in one place, and
/// every edge it selects exists.
fn check_sound(made: &EdgeBevelResult) {
    let m = &made.mesh;
    m.validate().unwrap();
    for f in m.faces.iter() {
        let at: Vec<DVec3> = (f.vertices.iter())
            .map(|&v| m.vertices[v as usize])
            .collect();
        let area: DVec3 = (1..at.len() - 1)
            .map(|i| (at[i] - at[0]).cross(at[i + 1] - at[0]))
            .sum();
        let around: f64 = (0..at.len())
            .map(|i| at[i].distance(at[(i + 1) % at.len()]))
            .sum();
        assert!(area.length() > 1e-7 * around * around, "flat {at:?}");
    }
    let mut places: Vec<DVec3> = m.vertices.to_vec();
    places.sort_by(|a, b| a.x.total_cmp(&b.x));
    for (i, p) in places.iter().enumerate() {
        let twin = (places[i + 1..].iter())
            .take_while(|q| q.x - p.x < SAME_PLACE)
            .any(|q| q.distance(*p) < SAME_PLACE);
        assert!(!twin, "two points at {p}");
    }
    let edges = m.edges();
    for e in &made.selected_after {
        assert!(edges.binary_search(e).is_ok(), "selected {e:?} is gone");
    }
}

fn counts(m: &Mesh) -> (usize, usize) {
    (m.vertices.len(), m.faces.len())
}

/// Name, shape, selected edges, where it stops, points and polygons left.
type Case = (&'static str, Mesh, Edges, f64, (usize, usize));

/// Each shape, the width its bevel stops at, and what is left there (points
/// and polygons with one segment).
fn shapes() -> Vec<Case> {
    let cube = || prism(&rectangle(1., 1.), 1.);
    let all = cube().edges().to_vec();
    vec![
        // The strip's sides reach the far edges of the two ends.
        ("one edge", cube(), vec![(4, 5)], 1., (6, 5)),
        // Strips from both sides meet half way.
        ("two edges", cube(), vec![(4, 5), (6, 7)], 0.5, (10, 7)),
        // A square top closes to a point: a pyramid on a box.
        ("loop", prism(&rectangle(1., 1.), 3.), top(4), 0.5, (9, 9)),
        // A long one closes to a ridge.
        ("ridge", prism(&rectangle(2., 1.), 3.), top(4), 0.5, (10, 9)),
        // Every side of a cube closes to a point: an octahedron.
        ("whole cube", cube(), all, 0.5, (6, 8)),
        // A T's bar and stem, as wide as each other, close along a T of lines.
        ("T", prism(&t_shape(), 2.), top(8), 0.5, (20, 17)),
    ]
}

#[test]
fn the_bevel_stops_where_its_points_meet_and_joins_them() {
    for (name, mesh, edges, stop, left) in shapes() {
        let at_stop = joined(&mesh, &edges, stop, 1);
        assert_eq!(counts(&at_stop), left, "{name}");
        for wider in [stop * 1.2, stop * 50.] {
            let held = joined(&mesh, &edges, wider, 1);
            assert_eq!(counts(&held), left, "{name} at {wider}");
            for (a, b) in held.vertices.iter().zip(at_stop.vertices.iter()) {
                assert!(a.distance(*b) < 1e-6, "{name} at {wider}: {a} or {b}");
            }
        }
    }
}

/// A leaning five-sided post with one corner pointing inward, every edge of
/// its top and its uprights bevelled. The round at the inward corner ran on
/// past the strip's other end, and the top and the strip crossed themselves.
#[test]
fn a_round_at_an_inward_corner_stays_on_its_strip() {
    let foot = [
        [-0.6, -0.4],
        [0.45, -0.6],
        [0.7, 0.1],
        [0.1, 0.25],
        [-0.35, 0.6],
    ];
    let top_at = [
        [-0.43, -0.34],
        [0.4625, -0.51],
        [0.675, 0.085],
        [0.165, 0.2125],
        [-0.2175, 0.51],
    ];
    let mut post = prism(&foot, 0.5);
    for (v, [x, z]) in (5..).zip(top_at) {
        post.vertices[v] = DVec3::new(x, 0.5, -z);
    }
    let mut edges = top(5);
    edges.extend((0..5).map(|i| (i, i + 5)));
    for width in [0.1, 0.15, 0.2, 0.25, 0.3, 0.6] {
        for rows in [1, 2, 4] {
            let made = joined(&post, &edges, width, rows);
            // Everything on the flat top still faces up.
            for f in made.faces.iter() {
                let at = |i: usize| made.vertices[f.vertices[i] as usize];
                let n = f.vertices.len();
                if (0..n).any(|i| at(i).y < 0.5 - 1e-9) {
                    continue;
                }
                let area: f64 = (0..n).map(|i| at(i).cross(at((i + 1) % n)).y).sum();
                assert!(area > 0., "{width} {rows}: turned over");
            }
            let level = |p: &&DVec3| (p.y - 0.5).abs() < 1e-9;
            let on_top: Vec<DVec3> = made.vertices.iter().filter(level).copied().collect();
            // No point of it has passed the next corner's along the strip.
            let side = (post.vertices[9] - post.vertices[8]).normalize();
            let far = |p: &DVec3| (*p - post.vertices[8]).dot(side);
            let length = post.vertices[9].distance(post.vertices[8]);
            assert!(on_top.iter().all(|p| far(p) < length), "{width} {rows}");
        }
    }
}

#[test]
fn nothing_changes_before_the_points_meet() {
    for (name, mesh, edges, stop, _) in shapes() {
        for rows in [1, 3] {
            let width = stop * 0.9;
            let off = edge_bevel_with(&mesh, &edges, &settings(width, rows, false), None).unwrap();
            let on = edge_bevel_with(&mesh, &edges, &settings(width, rows, true), None).unwrap();
            assert_eq!(on.mesh, off.mesh, "{name}");
            assert_eq!(on.selected_after, off.selected_after, "{name}");
        }
    }
}

#[test]
fn off_by_default_and_not_held() {
    assert!(!EdgeBevelOptions::default().auto_weld);
    // A square loop past its middle, without Auto Weld, isn't held.
    let box_mesh = prism(&rectangle(1., 1.), 3.);
    let off = edge_bevel_with(&box_mesh, &top(4), &settings(0.6, 1, false), None);
    let on = joined(&box_mesh, &top(4), 0.6, 1);
    assert!(off.is_err() || off.unwrap().mesh.vertices != on.vertices);
}

#[test]
fn every_segment_count_mode_and_style_stops_too() {
    for (name, mesh, edges, stop, _) in shapes() {
        for rows in [2, 3, 4] {
            let mut tries = vec![settings(stop * 3., rows, true)];
            for shape in [EdgeBevelShape::Square, EdgeBevelShape::Sharp] {
                let mut s = settings(stop * 3., rows, true);
                s.options.shape = shape;
                tries.push(s);
            }
            for corner in [
                CornerPattern::NoMitering,
                CornerPattern::Uniform,
                CornerPattern::Pinch,
            ] {
                let mut s = settings(stop * 3., rows, true);
                s.options.corner = corner;
                tries.push(s);
            }
            let mut width_mode = settings(stop * 3., rows, true);
            width_mode.options.mode = EdgeBevelMode::Width;
            tries.push(width_mode);
            for s in tries {
                let made = edge_bevel_with(&mesh, &edges, &s, None)
                    .unwrap_or_else(|e| panic!("{name} {s:?}: {e}"));
                made.mesh.validate().unwrap();
                let (low, high) = bounds(&mesh);
                let (l, h) = bounds(&made.mesh);
                assert!(
                    l.cmpge(low - 1e-6).all() && h.cmple(high + 1e-6).all(),
                    "{name} leaves its shape with {s:?}"
                );
            }
        }
    }
}

fn bounds(m: &Mesh) -> (DVec3, DVec3) {
    let first = (m.vertices[0], m.vertices[0]);
    (m.vertices.iter()).fold(first, |(l, h), p| (l.min(*p), h.max(*p)))
}

#[test]
fn round_tops_close_to_one_point_and_small_rounds_do_not_stop_them() {
    // All 24 sides meet in the middle at once.
    let post = prism(&circle(24), 3.);
    assert_eq!(counts(&joined(&post, &top(24), 5., 1)), (49, 49));
    // Corner rounds of 0.1 close long before the sides meet at 0.5.
    let slab = prism(&rounded(2., 1., 0.1, 4), 3.);
    let made = joined(&slab, &top(20), 5., 1);
    let (_, high) = bounds(&made);
    let ridge: Vec<f64> = (made.vertices.iter())
        .filter(|p| (p.y - high.y).abs() < 1e-9)
        .map(|p| p.z)
        .collect();
    assert!(!ridge.is_empty());
    for z in ridge {
        assert!((z + 0.5).abs() < 1e-6, "the top closed at {z}");
    }
}

#[test]
fn tiny_and_far_away_shapes_stop_at_the_same_share() {
    for (size, place) in [(1e-3, 0.), (1e3, 0.), (1., 1e4)] {
        let mut m = prism(&rectangle(1., 1.), 3.);
        for p in m.vertices.iter_mut() {
            *p = *p * size + DVec3::splat(place);
        }
        assert_eq!(counts(&joined(&m, &top(4), 2. * size, 1)), (9, 9), "{size}");
    }
}

#[test]
fn a_falloff_holds_the_bevel_as_one() {
    // Half strength on one end of the top.
    let m = prism(&rectangle(1., 1.), 3.);
    let weights: Vec<f64> = (m.vertices.iter())
        .map(|p| if p.x > 0.5 { 0.5 } else { 1. })
        .collect();
    let bevel = |width| {
        let made = edge_bevel_with(&m, &top(4), &settings(width, 1, true), Some(&weights));
        let made = made.unwrap();
        check_sound(&made);
        made.mesh.vertices
    };
    // The full-strength side closes at 0.5, and everything stops with it.
    let first = bevel(0.5);
    for (a, b) in bevel(2.).iter().zip(bevel(20.).iter()) {
        assert!(a.distance(*b) < 1e-9, "{a} or {b}");
    }
    assert_eq!(first.len(), bevel(2.).len());
    for (a, b) in first.iter().zip(bevel(2.).iter()) {
        assert!(a.distance(*b) < 1e-6, "{a} or {b}");
    }
}

/// Random numbers from 0 to 1, the same on every run.
struct Random(u64);
impl Random {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

#[test]
fn uneven_shapes_and_selections_join_cleanly() {
    let mut random = Random(88172645463325252);
    for _ in 0..25 {
        let n = 3 + (random.next() * 6.) as usize;
        let outline: Outline = (0..n)
            .map(|i| {
                let a = TAU * (i as f64 + 0.6 * random.next()) / n as f64;
                let d = 0.5 + random.next();
                [d * a.cos(), d * a.sin()]
            })
            .collect();
        let m = prism(&outline, 0.3 + 2. * random.next());
        for share in [1., 0.7, 0.3] {
            let edges: Edges = (m.edges().iter().copied())
                .filter(|_| random.next() < share)
                .collect();
            let small = edge_bevel_with(&m, &edges, &settings(1e-3, 1, false), None);
            if edges.is_empty() || small.is_err() {
                continue;
            }
            for width in [0.2, 7.] {
                joined(&m, &edges, width, 1);
                joined(&m, &edges, width, 3);
            }
        }
    }
}

#[test]
fn uvs_and_weights_stay_on_the_joined_polygons() {
    let mut m = prism(&rectangle(1., 1.), 1.);
    // Values that change evenly across space: each joined corner must have
    // its own place's.
    let uv = |p: DVec3| DVec2::new(p.x + 0.5 * p.y, p.z - 0.25 * p.y);
    let weight = |p: DVec3| 0.3 + 0.5 * p.x - 0.25 * p.y + 0.125 * p.z;
    let at = |m: &Mesh, v: u32| m.vertices[v as usize];
    let uvs = (m.faces.iter())
        .map(|f| f.vertices.iter().map(|&v| Some(uv(at(&m, v)))).collect())
        .collect();
    let weights = (m.faces.iter())
        .map(|f| {
            (f.vertices.iter())
                .map(|&v| Some(weight(at(&m, v))))
                .collect()
        })
        .collect();
    m.uv_maps.insert("Texture".into(), uvs);
    m.attributes.corner_weights.insert("w".into(), weights);
    // Two strips that meet half way across the top.
    let out = joined(&m, &vec![(4, 5), (6, 7)], 3., 1);
    for (k, f) in out.faces.iter().enumerate() {
        for (c, &v) in f.vertices.iter().enumerate() {
            let p = at(&out, v);
            let w = out.attributes.corner_weights["w"][k][c].expect("a weight");
            assert!((w - weight(p)).abs() < 1e-6, "{w} at {p}");
            let t = out.uv_maps["Texture"][k][c].expect("a UV");
            assert!(t.distance(uv(p)) < 1e-6, "{t} at {p}");
        }
    }
}

#[test]
fn inset_keeps_its_value_and_undo_cancel_and_save_agree() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = prism(&rectangle(1., 1.), 3.).into();
    e.dispatch(Command::Mode(Mode::Edge)).unwrap();
    e.scene.selection.edges = top(4).into();
    let before = e.scene.clone();
    for keep in [false, true] {
        e.dispatch(Command::Activate(Tool::EdgeBevel)).unwrap();
        let mut p = e.session.live.as_ref().unwrap().params.clone();
        p.chamfer.offset = 0.8;
        p.chamfer.segments = 1;
        p.edge_bevel.auto_weld = true;
        e.dispatch(Command::Preview(p)).unwrap();
        let live = e.session.live.as_ref().unwrap();
        assert_eq!(live.params.chamfer.offset, 0.8);
        if keep {
            e.dispatch(Command::Drop).unwrap();
        } else {
            e.dispatch(Command::Cancel).unwrap();
            assert_eq!(e.scene, before);
        }
    }
    let after = e.scene.clone();
    let mesh = &after.active().unwrap().mesh;
    assert_eq!(counts(mesh), (9, 9));
    let reopened = persistence::decode(&persistence::encode(&after).unwrap()).unwrap();
    assert_eq!(reopened.active().unwrap().mesh.faces, mesh.faces);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene, before);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(e.scene.active().unwrap().mesh, after.active().unwrap().mesh);
}
