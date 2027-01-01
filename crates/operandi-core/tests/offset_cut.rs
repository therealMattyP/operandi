//! Offset Cut (GitHub #928): a strip of even polygons along a seam, so it
//! bevels cleanly. What it promises: a closed, sound mesh or a clear
//! refusal; flat parts stay flat; everything the mesh carried follows; and
//! the seam it leaves takes a bevel.
use crate::offset_cut_shapes::{NAMES, ball, boolean, cube, cylinder, seam, shape};
use glam::{DQuat, DVec2, DVec3};
use operandi_core::offset_cut::{OffsetCut, OffsetCutSettings, OffsetCutSides, offset_cut};
use operandi_core::*;
use std::collections::BTreeSet;

fn settings(width: f64) -> OffsetCutSettings {
    OffsetCutSettings {
        width,
        ..Default::default()
    }
}
fn cut(m: &Mesh, width: f64) -> Result<OffsetCut> {
    offset_cut(m, &seam(m), &settings(width))
}
fn borders(m: &Mesh) -> usize {
    m.edge_counts().values().filter(|&&n| n != 2).count()
}
/// Polygons that can't be drawn because they cross themselves.
fn broken(m: &Mesh) -> usize {
    (0..m.faces.len())
        .filter(|&f| m.surface_triangles(f).is_err())
        .count()
}
fn volume(m: &Mesh) -> f64 {
    let p = |v: u32| m.vertices[v as usize];
    (m.faces.iter())
        .flat_map(|f| {
            f.vertices
                .windows(2)
                .skip(1)
                .map(|w| (f.vertices[0], w[0], w[1]))
        })
        .map(|(a, b, c)| p(a).dot(p(b).cross(p(c))) / 6.)
        .sum()
}
fn bevelled(m: &Mesh, edges: &[(u32, u32)], width: f64) -> Mesh {
    let settings = EdgeBevelSettings {
        width,
        rows: 3,
        depth: 100.,
        chamfer: false,
        options: EdgeBevelOptions::default(),
    };
    edge_bevel_with(m, edges, &settings, None).unwrap().mesh
}
fn sound(name: &str, m: &Mesh, out: &OffsetCut) {
    out.mesh
        .validate()
        .unwrap_or_else(|e| panic!("{name}: {e}"));
    assert_eq!(borders(&out.mesh), borders(m), "{name}: a hole");
    assert_eq!(broken(&out.mesh), 0, "{name}: a crossed polygon");
    assert!(!out.strip.is_empty(), "{name}");
}

/// Every shape at three widths comes out sound and takes a bevel half as
/// wide as the strip is at its narrowest, or is refused in words.
#[test]
fn every_shape_is_sound_or_refused() {
    for name in NAMES {
        let m = shape(name);
        for width in [0.01, 0.03, 0.06] {
            let at = format!("{name} at {width}");
            match cut(&m, width) {
                Ok(out) => {
                    sound(&at, &m, &out);
                    let (before, after) = (volume(&m), volume(&out.mesh));
                    assert!((before - after).abs() < 0.002 * before, "{at}");
                    let bevel = bevelled(&out.mesh, &out.seam, out.narrowest / 2.);
                    assert_eq!((broken(&bevel), borders(&bevel)), (0, 0), "{at}");
                }
                // Its seam has needle-sharp points.
                Err(why) if name == "grazing pipes" => {
                    assert!(why.contains("needle-sharp"), "{at}: {why}");
                }
                // One ball all but touches the box's edge.
                Err(why) => {
                    assert!(why.contains("Width"), "{at}: {why}");
                    assert_eq!(name, "two balls", "{at}: {why}");
                }
            }
        }
    }
}

/// Where two parts of the seam, or the seam and a sharp edge, are nearer
/// than two strips are wide, the strip gets narrower there and only there.
#[test]
fn a_tight_place_narrows_the_strip_only_there() {
    // The holes are 0.04 apart.
    let m = shape("two holes");
    let out = cut(&m, 0.06).unwrap();
    let narrowest = out.narrowed(0.06).expect("narrowed");
    assert!((0.01..0.02).contains(&narrowest), "{narrowest}");
    // On the far side of a hole it is as wide as asked for.
    let far = DVec3::new(0.17 + 0.15 + 0.06, 0., 0.5);
    let nearest = (out.strip.iter())
        .flat_map(|&f| &out.mesh.faces[f as usize].vertices)
        .map(|&v| out.mesh.vertices[v as usize].distance(far))
        .fold(f64::MAX, f64::min);
    assert!(nearest < 0.02, "{nearest}");
    assert_eq!(cut(&m, 0.01).unwrap().narrowed(0.01), None);

    // This hole is 0.02 from the box's edge.
    let edge = cut(&shape("hole near edge"), 0.06).unwrap();
    let narrowest = edge.narrowed(0.06).expect("held back");
    assert!((0.015..0.02).contains(&narrowest), "{narrowest}");
    assert_eq!(cut(&shape("hole"), 0.06).unwrap().narrowed(0.06), None);
}

/// The point of it: a bevel up to half the strip's width is clean, on
/// curved surfaces too, where it often isn't without the strip.
#[test]
fn the_seam_takes_a_bevel() {
    let curved = ["ball at corner", "ball minus box", "pipes", "pipes cut"];
    for name in curved
        .into_iter()
        .chain(["hole", "notch over edge", "box into pipe"])
    {
        let m = shape(name);
        for width in [0.03, 0.06] {
            let out = cut(&m, width).unwrap();
            let bevel = bevelled(&out.mesh, &out.seam, width / 2.);
            assert_eq!(broken(&bevel), 0, "{name} at {width}");
            assert_eq!(borders(&bevel), 0, "{name} at {width}");
        }
    }
    let plain = shape("ball at corner");
    assert!(broken(&bevelled(&plain, &seam(&plain), 0.03)) > 0);
}

fn in_rows(m: &Mesh, width: f64, rows: u32) -> Result<OffsetCut> {
    let settings = OffsetCutSettings {
        rows,
        ..settings(width)
    };
    offset_cut(m, &seam(m), &settings)
}

/// Rows splits the strip across without changing its outline, on every
/// shape one row fits.
#[test]
fn rows_split_the_strip_on_every_shape() {
    for name in NAMES {
        let m = shape(name);
        for width in [0.01, 0.03, 0.06] {
            let at = format!("{name} at {width}");
            let Ok(one) = cut(&m, width) else {
                continue;
            };
            let out = in_rows(&m, width, 3).unwrap_or_else(|e| panic!("{at}: {e}"));
            sound(&at, &m, &out);
            assert_eq!(out.seam.len(), one.seam.len(), "{at}");
            assert!(out.strip.len() > 2 * one.strip.len(), "{at}");
            assert!(
                (volume(&out.mesh) - volume(&m)).abs() < 0.002 * volume(&m),
                "{at}"
            );
            let bevel = bevelled(&out.mesh, &out.seam, out.narrowest / 6.);
            assert_eq!((broken(&bevel), borders(&bevel)), (0, 0), "{at}");
        }
    }
}

/// Three rows round a hole: three even rings on the flat face, exactly flat;
/// on a ball the rows lie on the ball's own polygons.
#[test]
fn rows_are_even_and_stay_on_the_surface() {
    let m = shape("hole");
    let out = in_rows(&m, 0.03, 3).unwrap();
    assert_eq!(out.strip.len(), 3 * 4 * 48);
    let rings: BTreeSet<i64> = (out.strip.iter())
        .flat_map(|&f| &out.mesh.faces[f as usize].vertices)
        .map(|&v| out.mesh.vertices[v as usize])
        .filter(|p| p.z == 0.5)
        .map(|p| (p.truncate().length() * 200.).round() as i64)
        .collect();
    assert_eq!(rings, [50, 52, 54, 56].into());
    let nearly = |p: &&DVec3| p.z.abs() > 0.4999 && p.z.abs() != 0.5;
    assert_eq!(out.mesh.vertices.iter().filter(nearly).count(), 0);

    let round = shape("ball minus box");
    let out = in_rows(&round, 0.06, 4).unwrap();
    let wall = |p: DVec3| {
        let q = DQuat::from_rotation_z(-0.2) * p;
        q.x.abs().max(q.y.abs()) < 0.2 + 1e-9
    };
    for &v in out
        .strip
        .iter()
        .flat_map(|&f| &out.mesh.faces[f as usize].vertices)
    {
        let p = out.mesh.vertices[v as usize];
        // The ball's polygons dip under its radius by less than this.
        assert!(wall(p) || (0.596..0.6 + 1e-9).contains(&p.length()), "{p}");
    }
}

/// Along a sharp edge that meets the seam the strip is as wide as anywhere
/// else, however long that edge is.
#[test]
fn a_thin_strip_stays_thin_on_a_long_edge() {
    let m = shape("notch over edge");
    let out = cut(&m, 0.002).unwrap();
    let ends: BTreeSet<u32> = out.seam.iter().flat_map(|&(a, b)| [a, b]).collect();
    let at = |v: u32| out.mesh.vertices[v as usize];
    for v in (out.strip.iter()).flat_map(|&f| &out.mesh.faces[f as usize].vertices) {
        let near = ends.iter().map(|&e| at(e).distance(at(*v)));
        // A corner of the strip is the square root of two widths out.
        assert!(near.fold(f64::MAX, f64::min) < 0.003, "{}", at(*v));
    }
}

/// Round a hole: four-sided polygons of the strip's width, flat faces
/// exactly flat, and the corners of the box where they were.
#[test]
fn a_hole_gets_a_ring_of_quads() {
    let m = shape("hole");
    let out = cut(&m, 0.03).unwrap();
    assert_eq!(out.strip.len(), 4 * 48);
    assert_eq!(out.seam.len(), 2 * 48);
    for &f in &out.strip {
        assert_eq!(out.mesh.faces[f as usize].vertices.len(), 4);
    }
    let on_top = |p: &DVec3| (p.z - 0.5).abs() < 1e-3;
    for p in out.mesh.vertices.iter().filter(|p| on_top(p)) {
        assert_eq!(p.z, 0.5);
    }
    // The strip's outer ring on the top face.
    let ring: Vec<f64> = (out.strip.iter())
        .flat_map(|&f| &out.mesh.faces[f as usize].vertices)
        .map(|&v| out.mesh.vertices[v as usize])
        .filter(on_top)
        .map(|p| p.truncate().length())
        .filter(|&r| r > 0.2505)
        .collect();
    assert!(!ring.is_empty());
    assert!(ring.iter().all(|r| (r - 0.28).abs() < 2e-3));
    let corners = |m: &Mesh| {
        let far = |p: &&DVec3| p.abs().min_element() > 0.49;
        m.vertices.iter().filter(far).count()
    };
    assert_eq!(corners(&out.mesh), corners(&m));
}

#[test]
fn width_zero_changes_nothing() {
    let m = shape("hole");
    let out = cut(&m, 0.).unwrap();
    assert_eq!(out.mesh, m);
    assert_eq!(out.seam, seam(&m));
    assert!(cut(&m, -0.1).is_err());
    assert!(cut(&m, f64::NAN).is_err());
}

/// One Side leaves the polygons on the other side as they are; Flip swaps.
#[test]
fn one_side_leaves_the_other_alone() {
    let m = shape("hole");
    let one = |flip| {
        let options = OffsetCutSettings {
            sides: OffsetCutSides::One,
            flip,
            ..settings(0.03)
        };
        offset_cut(&m, &seam(&m), &options).unwrap()
    };
    let places = |m: &Mesh, inside: bool| -> BTreeSet<Vec<[u64; 3]>> {
        (0..m.faces.len())
            .filter(|&f| {
                (m.normal(f).z.abs() < 0.5 && m.center(f).truncate().length() < 0.3) == inside
            })
            .map(|f| {
                let v = &m.faces[f].vertices;
                let mut at: Vec<[u64; 3]> = (v.iter())
                    .map(|&v| m.vertices[v as usize].to_array().map(f64::to_bits))
                    .collect();
                at.sort_unstable();
                at
            })
            .collect()
    };
    let (outside, inside) = (one(false), one(true));
    for out in [&outside, &inside] {
        sound("one side", &m, out);
        assert_eq!(out.strip.len(), 2 * 48);
        assert_eq!(out.seam.len(), 2 * 48);
    }
    // The hole's wall is untouched by the strip round the outside, and the
    // faces round it by the flipped one.
    assert_eq!(places(&outside.mesh, true), places(&m, true));
    assert_eq!(places(&inside.mesh, false), places(&m, false));
}

/// With Even Points off the seam keeps its own points.
#[test]
fn even_points_are_optional() {
    let m = shape("ball at corner");
    let points = |m: &Mesh, seam: &[(u32, u32)]| -> BTreeSet<[u64; 3]> {
        (seam.iter().flat_map(|&(a, b)| [a, b]))
            .map(|v| m.vertices[v as usize].to_array().map(f64::to_bits))
            .collect()
    };
    let options = OffsetCutSettings {
        even_points: false,
        ..settings(0.03)
    };
    let own = offset_cut(&m, &seam(&m), &options).unwrap();
    sound("own points", &m, &own);
    assert_eq!(points(&own.mesh, &own.seam), points(&m, &seam(&m)));
    // Evenly spaced, no edge is a sliver of the usual one.
    let even = cut(&m, 0.03).unwrap();
    let shortest = |m: &Mesh, seam: &[(u32, u32)]| {
        let long = |&(a, b): &(u32, u32)| m.vertices[a as usize].distance(m.vertices[b as usize]);
        seam.iter().map(long).fold(f64::INFINITY, f64::min)
    };
    assert!(shortest(&even.mesh, &even.seam) > 4. * shortest(&m, &seam(&m)));
}

/// UVs, weights, colours and morphs keep the value each place had; the
/// material and part follow the polygon.
#[test]
fn everything_the_mesh_carried_follows() {
    let mut m = shape("hole");
    let uv = |p: DVec3| DVec2::new(p.x + 0.5 * p.z, p.y - p.z);
    let rows: Vec<Vec<Option<DVec2>>> = (m.faces.iter())
        .map(|f| {
            let at = |&v: &u32| Some(uv(m.vertices[v as usize]));
            f.vertices.iter().map(at).collect()
        })
        .collect();
    m.uv_maps.insert("Texture".into(), rows);
    let points = || m.vertices.iter().enumerate().map(|(v, &p)| (v as u32, p));
    let weights = points().map(|(v, p)| (v, p.x - 2. * p.y)).collect();
    let colours = points().map(|(v, p)| (v, p.extend(1.))).collect();
    let morph = points().map(|(v, p)| (v, p * 0.5)).collect();
    m.attributes.point_weights.insert("W".into(), weights);
    m.attributes.point_colors.insert("C".into(), colours);
    m.attributes.relative_morphs.insert("M".into(), morph);
    for f in 0..m.faces.len() {
        let top = m.normal(f).z > 0.5;
        m.faces[f].part = top.then(|| "Top".into());
    }
    m.validate().unwrap();

    let out = cut(&m, 0.03).unwrap();
    sound("carried", &m, &out);
    let r = &out.mesh;
    for (f, face) in r.faces.iter().enumerate() {
        for (c, &v) in face.vertices.iter().enumerate() {
            let p = r.vertices[v as usize];
            let value = r.uv_maps["Texture"][f][c].unwrap();
            assert!(value.distance(uv(p)) < 1e-4, "UV at {p}: {value}");
        }
        assert_eq!(face.part, (r.normal(f).z > 0.5).then(|| "Top".into()));
    }
    for (v, &p) in r.vertices.iter().enumerate() {
        let v = v as u32;
        let a = &r.attributes;
        assert!((a.point_weights["W"][&v] - (p.x - 2. * p.y)).abs() < 1e-4);
        assert!((a.point_colors["C"][&v] - p.extend(1.)).length() < 1e-4);
        assert!((a.relative_morphs["M"][&v] - p * 0.5).length() < 1e-4);
    }
}

/// A crease, a hard edge and a named set on an edge the strip crosses go on
/// along its parts, and the Boolean seam is the new seam.
#[test]
fn edge_data_follows_a_split_edge() {
    let mut m = shape("notch over edge");
    let on = |m: &Mesh, (a, b): (u32, u32)| {
        [a, b].iter().all(|&v| {
            let p = m.vertices[v as usize];
            (p.x - 0.5).abs() < 1e-9 && (p.z - 0.5).abs() < 1e-9
        })
    };
    let edges: Vec<(u32, u32)> = m.edges().into_iter().filter(|&e| on(&m, e)).collect();
    assert_eq!(edges.len(), 2);
    let a = &mut m.attributes;
    a.creases = (edges.iter())
        .map(|&(a, b)| MeshCrease { a, b, weight: 0.7 })
        .collect();
    a.edge_sets
        .insert("Rim".into(), edges.iter().copied().collect());
    let out = cut(&m, 0.03).unwrap();
    sound("edge data", &m, &out);
    let r = &out.mesh;
    let now: BTreeSet<(u32, u32)> = r.edges().into_iter().filter(|&e| on(r, e)).collect();
    assert_eq!(now.len(), 4);
    assert_eq!(r.attributes.edge_sets["Rim"], now);
    let creased: BTreeSet<(u32, u32)> = (r.attributes.creases.iter())
        .map(|c| (c.a.min(c.b), c.a.max(c.b)))
        .collect();
    assert_eq!(creased, now);
    assert!(r.attributes.creases.iter().all(|c| c.weight == 0.7));
    assert_eq!(seam(r), out.seam);
}

/// A flat 4 x 4 grid of 1 m quads.
fn flat_grid() -> Mesh {
    let side = 5u32;
    let mut m = cube(DVec3::ZERO, DVec3::ONE);
    let face = m.faces[0].clone();
    m.vertices = (0..side * side)
        .map(|i| DVec3::new((i % side) as f64, (i / side) as f64, 0.))
        .collect();
    m.faces = (0..16u32)
        .map(|i| {
            let a = i / 4 * side + i % 4;
            Face {
                vertices: vec![a, a + 1, a + side + 1, a + side],
                ..face.clone()
            }
        })
        .collect::<Vec<_>>()
        .into();
    m
}

/// A seam may end at the border of an open mesh; the border stays one.
#[test]
fn an_open_mesh_keeps_its_border() {
    let m = flat_grid();
    let side = 5u32;
    // Straight across the middle.
    let edges: Vec<(u32, u32)> = (0..4).map(|k| (k * side + 2, (k + 1) * side + 2)).collect();
    for even_points in [true, false] {
        let options = OffsetCutSettings {
            even_points,
            ..settings(0.25)
        };
        let out = offset_cut(&m, &edges, &options).unwrap();
        out.mesh.validate().unwrap();
        assert_eq!(broken(&out.mesh), 0);
        let area: f64 = (0..out.mesh.faces.len())
            .map(|f| {
                let v = &out.mesh.faces[f].vertices;
                let p = |k: usize| out.mesh.vertices[v[k] as usize];
                (1..v.len() - 1)
                    .map(|k| (p(k) - p(0)).cross(p(k + 1) - p(0)).z / 2.)
                    .sum::<f64>()
            })
            .sum();
        assert!((area - 16.).abs() < 1e-9);
        // Two corners more at each end of the seam.
        assert_eq!(borders(&out.mesh), borders(&m) + 4);
    }
}

#[test]
fn what_cannot_have_a_strip_says_why() {
    let m = shape("hole");
    let err = |m: &Mesh, edges: &[(u32, u32)], width| {
        let result = offset_cut(m, edges, &settings(width));
        result.err().expect("refused")
    };
    assert!(err(&m, &[], 0.03).contains("Select the seam"));
    assert!(err(&m, &[(0, 999_999)], 0.03).contains("missing edge"));
    // Wider than the box has room for.
    assert!(err(&m, &seam(&m), 5.).contains("Width"));
    let mut open = m.clone();
    open.remove_faces(&[0].into()).unwrap();
    let border = open.edge_counts().iter().find(|e| *e.1 == 1).map(|e| *e.0);
    assert!(err(&open, &[border.unwrap()], 0.03).contains("each side"));
}

// ------------------------------------------------------------ the live tool

/// A ball with a box cut out of it, nothing selected, in Edges mode.
fn editor() -> (Editor, u64) {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    let item = e.scene.items.last_mut().unwrap();
    let cutter = cube(DVec3::ZERO, DVec3::new(0.4, 0.4, 2.));
    item.mesh = boolean(ball(24, 12, 0.6), cutter, BooleanOp::Subtract).into();
    let id = item.id;
    e.scene.select_item(Some(id));
    e.dispatch(Command::Mode(Mode::Edge)).unwrap();
    (e, id)
}
fn drag(e: &mut Editor, width: f64) -> Result<()> {
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.offset_cut.width = width;
    e.dispatch(Command::Preview(p)).map(|_| ())
}

/// Nothing selected uses the Boolean's seam; the drag shows the strip,
/// Cancel puts everything back, and applying it is one undo step.
#[test]
fn the_tool_previews_cancels_and_undoes() {
    let (mut e, id) = editor();
    let before = e.scene.clone();
    let steps = e.history.undo.len();
    e.dispatch(Command::Activate(Tool::OffsetCut)).unwrap();
    assert_eq!(
        e.scene.item(id).unwrap().mesh,
        before.item(id).unwrap().mesh
    );
    drag(&mut e, 0.03).unwrap();
    drag(&mut e, 0.05).unwrap();
    assert_ne!(
        e.scene.item(id).unwrap().mesh,
        before.item(id).unwrap().mesh
    );
    e.dispatch(Command::Cancel).unwrap();
    assert_eq!(e.scene, before);

    e.dispatch(Command::Activate(Tool::OffsetCut)).unwrap();
    drag(&mut e, 0.03).unwrap();
    e.dispatch(Command::Drop).unwrap();
    assert_eq!(e.history.undo.len(), steps + 1);
    let after = e.scene.clone();
    let mesh = &after.item(id).unwrap().mesh;
    assert_eq!(after.selection.edges.to_vec(), seam(mesh));
    let wanted = cut(&before.item(id).unwrap().mesh, 0.03).unwrap();
    assert_eq!(**mesh, wanted.mesh);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene, before);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(e.scene, after);
    let file = persistence::encode(&e.scene).unwrap();
    let opened = persistence::decode(&file).unwrap();
    assert_eq!(opened.item(id).unwrap().mesh, *mesh);
}

/// Too wide says so and leaves the last good strip's scene to cancel.
#[test]
fn too_wide_is_refused_live() {
    let (mut e, _) = editor();
    let before = e.scene.clone();
    e.dispatch(Command::Activate(Tool::OffsetCut)).unwrap();
    let why = drag(&mut e, 5.).unwrap_err();
    assert!(why.contains("Width"), "{why}");
    e.dispatch(Command::Cancel).unwrap();
    assert_eq!(e.scene, before);
}

/// The status line says when the strip had to be narrower, in the scene's
/// lengths, and a seam no strip fits is refused before the drag.
#[test]
fn the_tool_says_when_the_strip_is_narrower() {
    let start = |name: &str| {
        let mut e = Editor::default();
        e.scene.new_mesh().unwrap();
        let item = e.scene.items.last_mut().unwrap();
        item.mesh = shape(name).into();
        item.transform.scale = DVec3::splat(2.);
        let id = item.id;
        e.scene.select_item(Some(id));
        e.dispatch(Command::Mode(Mode::Edge)).unwrap();
        let started = e.dispatch(Command::Activate(Tool::OffsetCut)).map(|_| ());
        (e, started)
    };
    let (mut e, _) = start("hole near edge");
    drag(&mut e, 0.02).unwrap();
    assert_eq!(e.symmetry_note, None);
    drag(&mut e, 0.12).unwrap();
    let note = e.symmetry_note.take().unwrap();
    assert!(note.contains("36"), "{note}");

    let (_, started) = start("grazing pipes");
    assert!(started.unwrap_err().contains("needle-sharp"));
}

/// Without a seam or a selection there is nothing to start on, and Width is
/// a length in the scene on a scaled item.
#[test]
fn it_needs_a_seam_and_measures_in_the_scene() {
    let (mut e, id) = editor();
    let item = e.scene.item_mut(id).unwrap();
    item.transform.scale = DVec3::splat(2.);
    let m = (*item.mesh).clone();
    e.dispatch(Command::Activate(Tool::OffsetCut)).unwrap();
    drag(&mut e, 0.06).unwrap();
    e.dispatch(Command::Drop).unwrap();
    assert_eq!(*e.scene.item(id).unwrap().mesh, cut(&m, 0.03).unwrap().mesh);

    let mut plain = Editor::default();
    plain.scene.new_mesh().unwrap();
    plain.scene.items.last_mut().unwrap().mesh = cylinder(8, 1., 1., 1).into();
    plain.dispatch(Command::Mode(Mode::Edge)).unwrap();
    let start = plain.dispatch(Command::Activate(Tool::OffsetCut));
    assert!(start.unwrap_err().contains("run a Boolean first"));
}

/// A seam that just ends on the surface gets a strip that goes round its
/// ends.
#[test]
fn a_seam_may_end_on_the_surface() {
    let m = flat_grid();
    let out = offset_cut(&m, &[(11, 12), (12, 13)], &settings(0.25)).unwrap();
    sound("loose seam", &m, &out);
    // The straight seam becomes one edge: a polygon on each side and one
    // round each end.
    assert_eq!((out.seam.len(), out.strip.len()), (1, 4));
}
