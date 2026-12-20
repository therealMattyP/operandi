//! Curve Generator items feeding an Instancer (RP2-Q06, provisional).
//! Acceptance criteria:
//!
//! 1. Add Item > Curve Generator makes an empty Curve Generator (one undo
//!    step, script key "generator.curve").
//! 2. Along an open 4 m line at Spacing 1 m an Instancer reading it shows
//!    5 copies, from the start to the end, X along the line (Align to
//!    Curve on); Align off keeps the mesh's own axes.
//! 3. A closed curve doesn't repeat its start: a 16 m square loop takes 16.
//! 4. A smooth curve (Curve kind) is followed, not its control polygon.
//! 5. Editing one curve leaves the copies on the other curve as they were.
//! 6. Settings save (kind "curve"), reopen, undo and redo; the kind can't
//!    change.
//! 7. Polygons give a Curve Generator nothing, curves give a Surface
//!    Generator nothing.
use glam::{DMat4, DVec3};
use operandi_core::curves::CurveKind;
use operandi_core::duplication::generator::{self, Generator, GeneratorKind};
use operandi_core::replicator::{self, Replicator};
use operandi_core::*;
use std::collections::BTreeMap;

/// An open line from the origin 4 m along +Z, and (with `loop_too`) a
/// closed 4 x 4 m square at y = 1.
fn curves(loop_too: bool) -> Mesh {
    let mut m = curve_edit::curve_mesh(
        vec![DVec3::ZERO, DVec3::new(0., 0., 4.)],
        false,
        CurveKind::Line,
    );
    if loop_too {
        let square = curve_edit::curve_mesh(
            vec![
                DVec3::new(0., 1., 0.),
                DVec3::new(4., 1., 0.),
                DVec3::new(4., 1., 4.),
                DVec3::new(0., 1., 4.),
            ],
            true,
            CurveKind::Line,
        );
        append(&mut m, square);
    }
    m
}

fn append(m: &mut Mesh, other: Mesh) {
    let base = m.vertices.len() as u32;
    m.vertices.extend(other.vertices);
    for mut f in other.faces.iter().cloned() {
        f.vertices.iter_mut().for_each(|v| *v += base);
        m.faces.push(f);
    }
    m.attributes
        .representations
        .extend(other.attributes.representations.iter().cloned());
}

struct Ids {
    curves: u64,
    generator: u64,
    rep: u64,
}

fn add(e: &mut Editor, kind: item_list::AddItemKind) -> u64 {
    e.dispatch(Command::AddItem(kind)).unwrap();
    e.scene.selection.item.unwrap()
}

/// A prototype box, a curves mesh, a Curve Generator on it at Spacing 1 m
/// and an Instancer reading the generator.
fn scene(mesh: Mesh) -> (Editor, Ids) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let proto = e.scene.active().unwrap().id;
    e.scene.item_mut(proto).unwrap().mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::splat(0.05), 0)
        .unwrap()
        .into();
    e.dispatch(Command::NewMesh).unwrap();
    let curves_id = e.scene.active().unwrap().id;
    e.scene.item_mut(curves_id).unwrap().mesh = mesh.into();
    let generator = add(&mut e, item_list::AddItemKind::CurveGenerator);
    set_generator(
        &mut e,
        generator,
        Generator {
            kind: GeneratorKind::Curve,
            source: curves_id,
            spacing: 1.,
            ..Default::default()
        },
    )
    .unwrap();
    let rep = add(&mut e, item_list::AddItemKind::Replicator);
    e.dispatch(Command::SetReplicator {
        item: rep,
        settings: Box::new(Replicator {
            point_source: generator,
            prototype: proto,
            ..Default::default()
        }),
    })
    .unwrap();
    e.history.undo.clear();
    (
        e,
        Ids {
            curves: curves_id,
            generator,
            rep,
        },
    )
}

fn generator(e: &Editor, id: u64) -> Generator {
    e.scene
        .item(id)
        .unwrap()
        .generator
        .as_deref()
        .unwrap()
        .clone()
}

fn set_generator(e: &mut Editor, id: u64, s: Generator) -> Result<()> {
    e.dispatch(Command::SetGenerator {
        item: id,
        settings: Box::new(s),
    })
}

fn by_id(e: &Editor, rep: u64) -> BTreeMap<u64, DMat4> {
    replicator::copies(&e.scene, rep, false)
        .into_iter()
        .map(|c| (c.id, c.world))
        .collect()
}

fn positions(e: &Editor, rep: u64) -> Vec<DVec3> {
    let mut p: Vec<DVec3> = by_id(e, rep)
        .values()
        .map(|m| m.w_axis.truncate())
        .collect();
    p.sort_by(|a, b| (a.y, a.z, a.x).partial_cmp(&(b.y, b.z, b.x)).unwrap());
    p
}

#[test]
fn add_item_makes_an_empty_curve_generator_in_one_undo_step() {
    let mut e = Editor::default();
    let before = e.scene.items.len();
    let id = add(&mut e, item_list::AddItemKind::CurveGenerator);
    let item = e.scene.item(id).unwrap();
    assert_eq!(item.name, "Curve Generator");
    assert!(!item.is_mesh());
    assert_eq!(
        item.generator.as_deref(),
        Some(&Generator::of(GeneratorKind::Curve))
    );
    assert_eq!(generator::generated_count(&e.scene, id), 0);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.items.len(), before);
    e.dispatch(Command::Redo).unwrap();
    assert!(e.scene.item(id).is_some());
    assert_eq!(
        item_list::AddItemKind::from_key("generator.curve"),
        Some(item_list::AddItemKind::CurveGenerator)
    );
}

#[test]
fn copies_run_along_an_open_line_from_start_to_end() {
    let (mut e, ids) = scene(curves(false));
    let got = positions(&e, ids.rep);
    let want: Vec<DVec3> = (0..5).map(|k| DVec3::new(0., 0., k as f64)).collect();
    assert_eq!(got.len(), 5);
    for (g, w) in got.iter().zip(&want) {
        assert!(g.distance(*w) < 1e-9, "{g} vs {w}");
    }
    for m in by_id(&e, ids.rep).values() {
        let x = m.x_axis.truncate().normalize();
        let y = m.y_axis.truncate().normalize();
        assert!(x.dot(DVec3::Z) > 1. - 1e-9, "X along the line: {x}");
        assert!(y.dot(DVec3::Y) > 1. - 1e-9, "Y upright: {y}");
    }
    assert!(replicator::has_stable_ids(&e.scene, ids.rep));
    assert_eq!(generator::generated_count(&e.scene, ids.generator), 5);

    let mut g = generator(&e, ids.generator);
    g.align = false;
    set_generator(&mut e, ids.generator, g).unwrap();
    for m in by_id(&e, ids.rep).values() {
        assert!(m.x_axis.truncate().normalize().dot(DVec3::X) > 1. - 1e-9);
    }
    // A Spacing that doesn't divide the length stops short of the end.
    let mut g = generator(&e, ids.generator);
    g.spacing = 1.5;
    set_generator(&mut e, ids.generator, g).unwrap();
    assert_eq!(by_id(&e, ids.rep).len(), 3);
}

#[test]
fn a_closed_curve_does_not_repeat_its_start() {
    let (e, ids) = scene(curves(true));
    let loop_copies: Vec<DVec3> = positions(&e, ids.rep)
        .into_iter()
        .filter(|p| p.y > 0.5)
        .collect();
    assert_eq!(loop_copies.len(), 16);
    for (i, a) in loop_copies.iter().enumerate() {
        for b in &loop_copies[i + 1..] {
            assert!(a.distance(*b) > 0.5, "{a} and {b} overlap");
        }
    }
    assert_eq!(generator::generated_count(&e.scene, ids.generator), 21);
}

#[test]
fn a_smooth_curve_is_followed_not_its_cage() {
    // An arch through three points: a smooth curve through (2, 2, 0), not
    // the two straight 2.83 m legs.
    let arch = curve_edit::curve_mesh(
        vec![
            DVec3::new(0., 0., 0.),
            DVec3::new(2., 2., 0.),
            DVec3::new(4., 0., 0.),
        ],
        false,
        CurveKind::Curve {
            start_control: false,
            end_control: false,
        },
    );
    let (mut e, ids) = scene(arch);
    let mut g = generator(&e, ids.generator);
    g.spacing = 0.1;
    set_generator(&mut e, ids.generator, g).unwrap();
    let got = positions(&e, ids.rep);
    // Longer than the 4 m chord.
    assert!((41..=70).contains(&got.len()), "{} copies", got.len());
    // Not on the legs: the copy nearest x = 1 sits off the straight leg.
    let near = got
        .iter()
        .min_by(|a, b| (a.x - 1.).abs().partial_cmp(&(b.x - 1.).abs()).unwrap())
        .unwrap();
    assert!(
        near.y > near.x + 0.05,
        "{near} is on the curve, above the leg"
    );
    // Evenly spaced along the curve.
    let mut by_x = got.clone();
    by_x.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap());
    for w in by_x.windows(2) {
        let d = w[0].distance(w[1]);
        assert!((0.095..=0.1 + 1e-9).contains(&d), "gap {d}");
    }
    for m in by_id(&e, ids.rep).values() {
        let x = m.x_axis.truncate().normalize();
        assert!(x.z.abs() < 1e-9, "X stays in the curve's plane: {x}");
    }
}

#[test]
fn editing_one_curve_leaves_the_others_copies() {
    let (mut e, ids) = scene(curves(true));
    let before = by_id(&e, ids.rep);
    // Stretch the open line (points 0 and 1) to 6 m.
    let mut mesh = (*e.scene.item(ids.curves).unwrap().mesh).clone();
    mesh.vertices[1] = DVec3::new(0., 0., 6.);
    e.scene.item_mut(ids.curves).unwrap().mesh = mesh.into();
    let after = by_id(&e, ids.rep);
    assert_eq!(after.len(), before.len() + 2);
    let mut kept = 0;
    for (id, m) in &before {
        if m.w_axis.y > 0.5 {
            assert_eq!(after.get(id), Some(m), "loop copy {id}");
            kept += 1;
        } else {
            assert!(after.contains_key(id), "line copy {id} keeps its id");
        }
    }
    assert_eq!(kept, 16);
}

#[test]
fn settings_save_reopen_undo_and_redo() {
    let (mut e, ids) = scene(curves(true));
    let mut g = generator(&e, ids.generator);
    g.spacing = 0.5;
    g.align = false;
    set_generator(&mut e, ids.generator, g.clone()).unwrap();
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    // The generator carries Max Points (#1168, version 120).
    assert_eq!(doc["version"], 120);
    assert!(String::from_utf8_lossy(&bytes).contains("\"curve\""));
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(back, e.scene);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(generator(&e, ids.generator).spacing, 1.);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(generator(&e, ids.generator), g);

    let mut surface = g.clone();
    surface.kind = GeneratorKind::Surface;
    assert!(set_generator(&mut e, ids.generator, surface).is_err());
    assert_eq!(generator(&e, ids.generator), g);
}

#[test]
fn each_kind_reads_only_its_own_elements() {
    // Polygons only: the Curve Generator makes nothing.
    let quad = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap();
    let (mut e, ids) = scene(quad);
    assert!(by_id(&e, ids.rep).is_empty());
    assert_eq!(replicator::copies_left_out(&e.scene, ids.rep), 0);

    // Curves only: a Surface Generator makes nothing.
    e.scene.item_mut(ids.curves).unwrap().mesh = curves(true).into();
    let surface = add(&mut e, item_list::AddItemKind::SurfaceGenerator);
    set_generator(
        &mut e,
        surface,
        Generator {
            source: ids.curves,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(generator::generated_count(&e.scene, surface), 0);
    assert_eq!(generator::generated_count(&e.scene, ids.generator), 21);
}
