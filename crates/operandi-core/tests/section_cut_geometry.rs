//! Section cuts: the box cut (`box_cut`) and the filled cut face
//! (`section_fill`), on surfaces already in the box's space (-1 to 1).
use glam::{DVec2, DVec3};
use operandi_core::slicing::box_cut::{self, Side, cut_box, section};
use operandi_core::slicing::section_fill::{Fill, Line, fill};

type Surface = (Vec<DVec3>, Vec<[u32; 3]>);

/// A closed box surface from `lo` to `hi`, facing out.
fn solid(lo: DVec3, hi: DVec3) -> Surface {
    let points = (0..8)
        .map(|k| {
            let pick = |bit: usize, a: f64, b: f64| if k >> bit & 1 == 1 { b } else { a };
            DVec3::new(
                pick(0, lo.x, hi.x),
                pick(1, lo.y, hi.y),
                pick(2, lo.z, hi.z),
            )
        })
        .collect();
    let quads = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    let triangles = quads
        .iter()
        .flat_map(|&[a, b, c, d]| [[a, b, c], [a, c, d]])
        .collect();
    (points, triangles)
}

fn joined(surfaces: &[Surface]) -> Surface {
    let mut out = Surface::default();
    for (points, triangles) in surfaces {
        let base = out.0.len() as u32;
        out.0.extend(points);
        out.1.extend(triangles.iter().map(|t| t.map(|i| i + base)));
    }
    out
}

fn inside_out((points, triangles): Surface) -> Surface {
    (
        points,
        triangles.iter().map(|&[a, b, c]| [a, c, b]).collect(),
    )
}

fn boxed((points, triangles): &Surface) -> box_cut::Surface<'_> {
    box_cut::Surface {
        points,
        triangles,
        mirrored: false,
    }
}

/// A solid's outline on one side, all of it from surface `surface`.
fn outline(solid: &Surface, side: Side, surface: usize) -> Vec<Line> {
    let lines = section(boxed(solid), side).into_iter();
    lines.map(|ends| Line { ends, surface }).collect()
}

fn fills(surface: &Surface) -> Vec<(Side, Fill)> {
    Side::ALL
        .map(|s| (s, fill(&[outline(surface, s, 0)]).unwrap()))
        .into()
}

fn triangles(fill: &Fill) -> impl Iterator<Item = [DVec2; 3]> {
    fill.faces.iter().flat_map(|f| f.triangles.clone())
}

/// Everything the cut leaves, with its cut faces, as loose triangles.
fn cut_and_filled(surface: &Surface) -> Vec<[DVec3; 3]> {
    let cut = cut_box(boxed(surface));
    let whole = (cut.whole.iter()).map(|&n| surface.1[n].map(|i| surface.0[i as usize]));
    let pieces = cut.pieces.iter().map(|p| p.corners.map(|c| c.point));
    let faces = fills(surface).into_iter().flat_map(|(s, f)| {
        triangles(&f)
            .map(|t| t.map(|q| s.place(q)))
            .collect::<Vec<_>>()
    });
    whole.chain(pieces).chain(faces).collect()
}

fn volume(triangles: &[[DVec3; 3]]) -> f64 {
    triangles
        .iter()
        .map(|[a, b, c]| a.dot(b.cross(*c)) / 6.)
        .sum()
}

fn area(fill: &Fill) -> f64 {
    triangles(fill)
        .map(|[a, b, c]| (b - a).perp_dot(c - a) / 2.)
        .sum()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn a_cut_corner_leaves_a_closed_solid() {
    // The box takes the 1 x 1 x 1 corner off a 2 x 2 x 2 block.
    let block = solid(DVec3::splat(0.), DVec3::splat(2.));
    let left = cut_and_filled(&block);
    assert!(close(volume(&left), 7.), "{}", volume(&left));
    let around: DVec3 = left.iter().map(|[a, b, c]| (b - a).cross(c - a)).sum();
    assert!(around.length() < 1e-9, "not closed: {around}");
}

#[test]
fn a_box_inside_a_solid_leaves_a_room() {
    let block = solid(DVec3::splat(-2.), DVec3::splat(2.));
    assert!(!cut_box(boxed(&block)).touched, "no surface is cut");
    let left = cut_and_filled(&block);
    assert!(close(volume(&left), 64. - 8.), "{}", volume(&left));
}

#[test]
fn a_solid_inside_the_box_goes() {
    let block = solid(DVec3::splat(-0.5), DVec3::splat(0.5));
    let cut = cut_box(boxed(&block));
    assert!(cut.touched && cut.whole.is_empty() && cut.pieces.is_empty());
    assert!(fills(&block).iter().all(|(_, f)| f.faces.is_empty()));
}

#[test]
fn a_solid_past_the_box_is_left_alone() {
    // It crosses planes of the box, but beside the box itself.
    let block = solid(DVec3::new(0., 2., 0.), DVec3::new(3., 3., 3.));
    let cut = cut_box(boxed(&block));
    assert!(!cut.touched);
    assert_eq!(cut.whole.len(), 12);
    assert!(fills(&block).iter().all(|(_, f)| f.faces.is_empty()));
}

#[test]
fn overlapping_solids_fill_as_one_shape() {
    // A wall standing into a floor, both cut by the side x = 1.
    let floor = solid(DVec3::new(0., -0.8, -0.8), DVec3::new(3., 0.8, -0.4));
    let wall = solid(DVec3::new(0., -0.1, -0.6), DVec3::new(3., 0.1, 0.5));
    let faces = fills(&joined(&[floor, wall]));
    let face = &faces.iter().find(|(s, _)| *s == Side::ALL[1]).unwrap().1;
    // Floor 1.6 x 0.4, wall 0.2 x 1.1, less their overlap 0.2 x 0.2.
    assert!(close(area(face), 0.64 + 0.22 - 0.04), "{}", area(face));
    assert_eq!(face.open, 0);
}

#[test]
fn a_hollow_wall_stays_hollow() {
    let outer = solid(DVec3::new(0., -0.5, -0.5), DVec3::new(3., 0.5, 0.5));
    let inner = inside_out(solid(
        DVec3::new(0.2, -0.3, -0.3),
        DVec3::new(2.8, 0.3, 0.3),
    ));
    let faces = fills(&joined(&[outer, inner]));
    assert!(close(area(&faces[1].1), 1. - 0.36), "{}", area(&faces[1].1));
}

#[test]
fn an_open_mesh_is_cut_and_its_face_reported() {
    // One triangle missing where the side x = 1 crosses it.
    let mut block = solid(DVec3::new(0., -0.5, -0.5), DVec3::new(3., 0.5, 0.5));
    block.1.remove(5);
    let whole = solid(DVec3::new(0., 0.6, 0.6), DVec3::new(3., 0.9, 0.9));
    let both = joined(&[block, whole]);
    assert!(cut_box(boxed(&both)).touched);
    let face = &fills(&both)[1].1;
    assert_eq!(face.open, 1);
    assert!(close(area(face), 0.09), "the closed one still fills");
}

#[test]
fn cut_corners_know_where_they_came_from() {
    let points = [
        DVec3::new(0.3, 0.1, 0.2),
        DVec3::new(2.7, 0.4, -0.3),
        DVec3::new(0.1, 1.9, 0.6),
    ];
    let cut = cut_box(boxed(&(points.to_vec(), vec![[0, 1, 2]])));
    assert!(!cut.pieces.is_empty());
    for corner in cut.pieces.iter().flat_map(|p| p.corners) {
        let blended: DVec3 = (0..3).map(|k| points[k] * corner.weights[k]).sum();
        assert!(blended.distance(corner.point) < 1e-12);
    }
}

#[test]
fn neighbours_agree_on_cut_points_to_the_last_bit() {
    // A bumpy ball: every edge the cut leaves must have its partner, but
    // for those on the box's sides, where the cut face joins.
    const RINGS: u32 = 24;
    let mut points = Vec::new();
    for i in 0..=RINGS {
        for j in 0..RINGS {
            let (a, b) = (
                std::f64::consts::PI * f64::from(i) / f64::from(RINGS),
                std::f64::consts::TAU * f64::from(j) / f64::from(RINGS),
            );
            // The poles are one place, whatever sin(pi) comes out as.
            let ring = if i == 0 || i == RINGS { 0. } else { a.sin() };
            let r = 1.4 + 0.1 * (5. * a).sin() * (4. * b).cos();
            let turned = DVec3::new(ring * b.cos(), ring * b.sin(), a.cos()) * r;
            points.push(turned + DVec3::new(0.31, 0.27, 0.43));
        }
    }
    let mut triangles = Vec::new();
    for i in 0..RINGS {
        for j in 0..RINGS {
            let at = |i: u32, j: u32| i * RINGS + j % RINGS;
            let (a, b, c, d) = (at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1));
            if i + 1 < RINGS {
                triangles.push([a, b, c]);
            }
            if i > 0 {
                triangles.push([a, c, d]);
            }
        }
    }
    let ball = (points, triangles);
    assert!(fills(&ball).iter().all(|(_, f)| f.open == 0));
    let left = cut_and_filled(&ball);
    let around: DVec3 = left.iter().map(|[a, b, c]| (b - a).cross(c - a)).sum();
    assert!(around.length() < 1e-9, "not closed: {around}");
}

#[test]
fn sides_place_and_face_into_the_box() {
    for side in Side::ALL {
        let q = [
            DVec2::new(0.2, 0.3),
            DVec2::new(0.7, 0.3),
            DVec2::new(0.2, 0.9),
        ];
        let [a, b, c] = q.map(|q| side.place(q));
        assert_eq!(side.flat(a), q[0]);
        assert!((b - a).cross(c - a).dot(side.facing()) > 0.);
        assert!(a.dot(side.facing()) < 0.);
    }
}

#[test]
fn a_solid_flush_with_a_side_goes_with_its_lid() {
    // It ends exactly at the side x = 1: nothing stays there, and the
    // solid that starts there keeps its own face without a cut face.
    let inside = solid(DVec3::new(-0.5, -0.5, -0.5), DVec3::new(1., 0.5, 0.5));
    let cut = cut_box(boxed(&inside));
    assert!(cut.whole.is_empty() && cut.pieces.is_empty());
    assert!(area(&fills(&inside)[1].1) == 0.);
    let beside = solid(DVec3::new(1., -0.5, -0.5), DVec3::new(2., 0.5, 0.5));
    assert!(!cut_box(boxed(&beside)).touched);
    assert!(area(&fills(&beside)[1].1) == 0.);
    // Mirrored into the box's space, both are the same.
    let (points, triangles) = inside_out(inside);
    let mirrored = box_cut::Surface {
        points: &points,
        triangles: &triangles,
        mirrored: true,
    };
    let cut = cut_box(mirrored);
    assert!(cut.whole.is_empty() && cut.pieces.is_empty());
}

#[test]
fn a_polygon_turned_round_still_fills() {
    let mut block = solid(DVec3::new(0., -0.5, -0.5), DVec3::new(3., 0.5, 0.5));
    // The quad y = 0.5, which the side x = 1 crosses.
    block.1[6].swap(1, 2);
    block.1[7].swap(1, 2);
    let face = &fills(&block)[1].1;
    assert_eq!(face.open, 0);
    assert!(close(area(face), 1.), "{}", area(face));
}

#[test]
fn an_inside_out_solid_has_no_cut_face() {
    let block = inside_out(solid(DVec3::new(0., -0.5, -0.5), DVec3::new(3., 0.5, 0.5)));
    assert!(fills(&block)[1].1.faces.is_empty());
}

#[test]
fn a_small_solid_shows_in_a_bigger_one() {
    let wall = solid(DVec3::new(0., -0.8, -0.8), DVec3::new(3., 0.8, 0.8));
    let pipe = solid(DVec3::new(0., -0.1, -0.1), DVec3::new(3., 0.1, 0.1));
    let at = Side::ALL[1];
    // In either order of the items.
    for solids in [
        [outline(&wall, at, 0), outline(&pipe, at, 1)],
        [outline(&pipe, at, 1), outline(&wall, at, 0)],
    ] {
        let filled = fill(&solids).unwrap();
        let sizes: Vec<(usize, f64)> = filled
            .faces
            .iter()
            .map(|f| {
                let faces = vec![f.clone()];
                (f.surface, area(&Fill { faces, open: 0 }))
            })
            .collect();
        assert_eq!((sizes[0].0, sizes[1].0), (0, 1));
        assert!(close(sizes[0].1, 2.56 - 0.04) && close(sizes[1].1, 0.04));
    }
}

#[test]
fn a_cavity_made_by_another_item_stays_open() {
    let outer = solid(DVec3::new(0., -0.5, -0.5), DVec3::new(3., 0.5, 0.5));
    let inner = inside_out(solid(
        DVec3::new(0.2, -0.3, -0.3),
        DVec3::new(2.8, 0.3, 0.3),
    ));
    let at = Side::ALL[1];
    let filled = fill(&[outline(&outer, at, 0), outline(&inner, at, 1)]).unwrap();
    assert!(close(area(&filled), 1. - 0.36));
}
