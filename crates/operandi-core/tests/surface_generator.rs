//! Surface Generator items feeding an Instancer (RP-Q3, provisional).
//! Acceptance criteria:
//!
//! 1. Add Item > Surface Generator makes an empty generator (one undo
//!    step); with two 2 x 2 m quads as Source at Spacing 0.1 m, an
//!    Instancer reading it shows about 800 copies, every one on a quad, its
//!    Y axis along the normal (Align to Normal on).
//! 2. Random Rotation Y still spins copies on the surface; Align to Normal
//!    off keeps the source mesh's own axes.
//! 3. A smaller Spacing keeps every copy already there and adds more.
//! 4. Moving one polygon's points leaves the copies on the other polygon
//!    as they were, also their ids in the evaluated scene.
//! 5. Settings save, reopen, undo and redo; a scene without a generator
//!    keeps its older file version.
//! 6. A Spacing below the minimum or not a number, a Source that is the
//!    generator itself or no mesh, or a change of kind, is refused.
//! 7. No Source, or a Source without polygons: no copies.
//! 8. One generator feeds two Instancers; freezing one leaves the
//!    generator for the other.
//! 9. Max Points (#1168, default 1,000) holds the count at or under it by
//!    spreading the points wider, so they still cover every polygon; 0 is
//!    no limit; a file saved before Max Points reads as no limit.
//! 10. On subdivision polygons of either kind the copies stand on the
//!     smooth surface at the render level, in the views too, each along
//!     the smoothed normal; the display level moves nothing. They follow
//!     edge weights and the area those give. Face polygons beside them
//!     keep their copies (#2790, #2815).
//! 11. On a scaled source the count stays, the places stretch with it, each
//!     copy stands along the stretched surface and keeps its size (#2815).
use glam::{DMat4, DVec3};
use operandi_core::duplication::generator::{self, Generator};
use operandi_core::evaluate::Purpose;
use operandi_core::replicator::{self, Replicator};
use operandi_core::*;
use std::collections::BTreeMap;

fn face(v: &[u32]) -> Face {
    Face {
        vertices: v.to_vec(),
        uv: None,
        material: "Default".into(),
        smooth: false,
        part: None,
        material_label: None,
    }
}

/// Two 2 x 2 m quads on the ground, side by side along X: A from x 0 to 2,
/// B from 2 to 4 (points 4 and 5 are B's alone).
fn ground() -> Mesh {
    Mesh {
        vertices: vec![
            DVec3::new(0., 0., 0.),
            DVec3::new(0., 0., 2.),
            DVec3::new(2., 0., 2.),
            DVec3::new(2., 0., 0.),
            DVec3::new(4., 0., 2.),
            DVec3::new(4., 0., 0.),
        ],
        faces: vec![face(&[0, 1, 2, 3]), face(&[3, 2, 4, 5])].into(),
        ..Default::default()
    }
}

struct Ids {
    proto: u64,
    ground: u64,
    generator: u64,
    rep: u64,
}

fn add(e: &mut Editor, kind: item_list::AddItemKind) -> u64 {
    e.dispatch(Command::AddItem(kind)).unwrap();
    e.scene.selection.item.unwrap()
}

/// A prototype box, the ground, a Surface Generator on it and an Instancer
/// reading the generator.
fn scene() -> (Editor, Ids) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let proto = e.scene.active().unwrap().id;
    e.scene.item_mut(proto).unwrap().mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::splat(0.05), 0)
        .unwrap()
        .into();
    e.dispatch(Command::NewMesh).unwrap();
    let ground_id = e.scene.active().unwrap().id;
    e.scene.item_mut(ground_id).unwrap().mesh = ground().into();
    let generator = add(&mut e, item_list::AddItemKind::SurfaceGenerator);
    set_generator(
        &mut e,
        generator,
        Generator {
            source: ground_id,
            ..Default::default()
        },
    )
    .unwrap();
    let rep = add(&mut e, item_list::AddItemKind::Replicator);
    set(
        &mut e,
        rep,
        Replicator {
            point_source: generator,
            prototype: proto,
            ..Default::default()
        },
    );
    e.history.undo.clear();
    (
        e,
        Ids {
            proto,
            ground: ground_id,
            generator,
            rep,
        },
    )
}

fn generator(e: &Editor, id: u64) -> Generator {
    (**e.scene.item(id).unwrap().generator.as_ref().unwrap()).clone()
}

fn set_generator(e: &mut Editor, id: u64, s: Generator) -> Result<()> {
    e.dispatch(Command::SetGenerator {
        item: id,
        settings: Box::new(s),
    })
}

fn set(e: &mut Editor, rep: u64, s: Replicator) {
    e.dispatch(Command::SetReplicator {
        item: rep,
        settings: Box::new(s),
    })
    .unwrap();
}

fn settings(e: &Editor, rep: u64) -> Replicator {
    (**e.scene.item(rep).unwrap().replicator.as_ref().unwrap()).clone()
}

fn by_id(e: &Editor, rep: u64) -> BTreeMap<u64, DMat4> {
    replicator::copies(&e.scene, rep, false)
        .into_iter()
        .map(|c| (c.id, c.world))
        .collect()
}

#[test]
fn add_item_makes_an_empty_generator_in_one_undo_step() {
    let mut e = Editor::default();
    let before = e.scene.items.len();
    let id = add(&mut e, item_list::AddItemKind::SurfaceGenerator);
    let item = e.scene.item(id).unwrap();
    assert_eq!(item.name, "Surface Generator");
    assert!(!item.is_mesh());
    assert_eq!(item.generator.as_deref(), Some(&Generator::default()));
    assert_eq!(generator::generated_count(&e.scene, id), 0);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.items.len(), before);
    e.dispatch(Command::Redo).unwrap();
    assert!(e.scene.item(id).is_some());
    assert_eq!(
        item_list::AddItemKind::from_key("generator.surface"),
        Some(item_list::AddItemKind::SurfaceGenerator)
    );
}

#[test]
fn copies_spread_over_the_sources_polygons() {
    let (e, ids) = scene();
    let made = replicator::copies(&e.scene, ids.rep, false);
    assert!(made.iter().all(|c| c.source == ids.proto));
    let copies = by_id(&e, ids.rep);
    // 8 m² at one copy per 0.01 m².
    assert!(
        (740..=860).contains(&copies.len()),
        "{} copies for 8 m² at 0.1 m",
        copies.len()
    );
    let normal = ground().normal(0).normalize();
    for m in copies.values() {
        let p = m.w_axis.truncate();
        assert!(p.y.abs() < 1e-9, "on the ground: {p}");
        assert!(
            (0.0..=4.).contains(&p.x) && (0.0..=2.).contains(&p.z),
            "{p}"
        );
        let y = m.y_axis.truncate().normalize();
        assert!(y.dot(normal) > 1. - 1e-9, "Y along the normal: {y}");
    }
    let on_a = copies.values().filter(|m| m.w_axis.x < 2.).count();
    assert!((330..=470).contains(&on_a), "{on_a} on A");
    assert!(replicator::has_stable_ids(&e.scene, ids.rep));
    assert_eq!(
        generator::generated_count(&e.scene, ids.generator) as usize,
        copies.len()
    );
    assert_eq!(replicator::copies_left_out(&e.scene, ids.rep), 0);
}

#[test]
fn random_rotation_spins_copies_about_the_normal() {
    let (mut e, ids) = scene();
    let mut s = settings(&e, ids.rep);
    s.random_rotation = DVec3::new(0., 180., 0.);
    set(&mut e, ids.rep, s);
    let normal = ground().normal(0).normalize();
    let mut x_axes = std::collections::BTreeSet::new();
    for m in by_id(&e, ids.rep).values() {
        assert!(m.y_axis.truncate().normalize().dot(normal) > 1. - 1e-9);
        let x = m.x_axis.truncate();
        x_axes.insert(((x.x * 100.).round() as i64, (x.z * 100.).round() as i64));
    }
    assert!(x_axes.len() > 50, "copies face many ways on the surface");
}

#[test]
fn align_off_keeps_the_sources_axes() {
    let (mut e, ids) = scene();
    // Tip the ground on its side: aligned copies follow its normal.
    e.scene.item_mut(ids.ground).unwrap().transform.rotation =
        DVec3::new(0., 0., 90f64.to_radians());
    let world = e.scene.world_matrix(ids.ground).unwrap();
    let tipped_normal = world.transform_vector3(ground().normal(0)).normalize();
    let aligned = by_id(&e, ids.rep);
    assert!(
        aligned
            .values()
            .all(|m| m.y_axis.truncate().normalize().dot(tipped_normal) > 1. - 1e-9)
    );
    let mut g = generator(&e, ids.generator);
    g.align = false;
    set_generator(&mut e, ids.generator, g).unwrap();
    let plain = by_id(&e, ids.rep);
    assert_eq!(
        plain.keys().collect::<Vec<_>>(),
        aligned.keys().collect::<Vec<_>>(),
        "same places"
    );
    for (id, m) in &plain {
        assert!(m.w_axis.abs_diff_eq(aligned[id].w_axis, 1e-9));
        let expect = world.transform_vector3(DVec3::Y);
        assert!(m.y_axis.truncate().abs_diff_eq(expect, 1e-9));
    }
}

#[test]
fn a_smaller_spacing_keeps_the_copies_already_there() {
    let (mut e, ids) = scene();
    let mut s = settings(&e, ids.rep);
    s.random_scale = DVec3::splat(30.);
    set(&mut e, ids.rep, s);
    let mut g = generator(&e, ids.generator);
    g.spacing = 0.2;
    set_generator(&mut e, ids.generator, g.clone()).unwrap();
    let coarse = by_id(&e, ids.rep);
    g.spacing = 0.1;
    set_generator(&mut e, ids.generator, g).unwrap();
    let fine = by_id(&e, ids.rep);
    assert!(fine.len() > coarse.len() * 3);
    for (id, m) in &coarse {
        assert_eq!(fine.get(id), Some(m), "copy {id} kept");
    }
}

#[test]
fn editing_one_polygon_leaves_the_other_polygons_copies() {
    let (mut e, ids) = scene();
    let rep = ids.rep;
    let shown = |e: &Editor| -> BTreeMap<u64, DMat4> {
        let s = e.evaluated(Purpose::Final);
        s.items
            .iter()
            .filter(|i| replicator::copy_replicator(i.id) == Some(rep))
            .map(|i| (i.id, s.world_matrix(i.id).unwrap()))
            .collect()
    };
    let before = by_id(&e, rep);
    let shown_before = shown(&e);
    assert_eq!(shown_before.len(), before.len());
    // Lift B's own two points.
    let mut mesh = ground();
    mesh.vertices[4].y = 1.;
    mesh.vertices[5].y = 1.;
    e.scene.item_mut(ids.ground).unwrap().mesh = mesh.into();
    let after = by_id(&e, rep);
    let on_a: Vec<_> = before.iter().filter(|(_, m)| m.w_axis.x < 2.).collect();
    assert!(!on_a.is_empty());
    for (id, m) in &on_a {
        assert_eq!(after.get(*id), Some(*m), "A's copy {id} as it was");
    }
    let shown_after = shown(&e);
    let a_shown: Vec<_> = shown_before
        .iter()
        .filter(|(_, m)| m.w_axis.x < 2.)
        .collect();
    assert_eq!(a_shown.len(), on_a.len());
    for (id, m) in a_shown {
        assert_eq!(shown_after.get(id), Some(m), "evaluated copy {id}");
    }
}

#[test]
fn settings_save_reopen_undo_and_redo() {
    let (mut e, ids) = scene();
    let mut g = generator(&e, ids.generator);
    g.spacing = 0.25;
    g.seed = 7;
    g.align = false;
    set_generator(&mut e, ids.generator, g.clone()).unwrap();
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    // New generators carry Max Points (version 120).
    assert_eq!(doc["version"], 120);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(back, e.scene);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(generator(&e, ids.generator).spacing, 0.1);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(generator(&e, ids.generator), g);

    // Without a generator the file keeps its older number.
    let mut plain = Editor::default();
    plain.dispatch(Command::NewMesh).unwrap();
    let bytes = persistence::encode(&plain.scene).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert!(doc["version"].as_u64().unwrap() < 99);
    assert!(!String::from_utf8_lossy(&bytes).contains("\"generator\""));
}

#[test]
fn bad_settings_are_refused() {
    let (mut e, ids) = scene();
    let before = generator(&e, ids.generator);
    for bad in [0., -1., 0.0005, f64::NAN, f64::INFINITY] {
        let mut g = before.clone();
        g.spacing = bad;
        assert!(set_generator(&mut e, ids.generator, g).is_err(), "{bad}");
    }
    for source in [ids.generator, ids.rep, 987_654] {
        let mut g = before.clone();
        g.source = source;
        assert!(
            set_generator(&mut e, ids.generator, g).is_err(),
            "source {source}"
        );
    }
    assert!(
        set_generator(&mut e, ids.rep, before.clone()).is_err(),
        "not a generator"
    );
    let mut g = before.clone();
    g.kind = generator::GeneratorKind::Curve;
    assert!(
        set_generator(&mut e, ids.generator, g).is_err(),
        "a Surface Generator stays one"
    );
    assert_eq!(generator(&e, ids.generator), before);
}

#[test]
fn no_source_or_no_polygons_makes_no_copies() {
    let (mut e, ids) = scene();
    let points = Mesh {
        vertices: ground().vertices,
        ..Default::default()
    };
    e.scene.item_mut(ids.ground).unwrap().mesh = points.into();
    assert!(by_id(&e, ids.rep).is_empty());
    assert_eq!(replicator::copies_left_out(&e.scene, ids.rep), 0);
    e.scene.item_mut(ids.ground).unwrap().mesh = ground().into();
    assert!(!by_id(&e, ids.rep).is_empty());
    let mut g = generator(&e, ids.generator);
    g.source = 0;
    set_generator(&mut e, ids.generator, g).unwrap();
    assert!(by_id(&e, ids.rep).is_empty());
    assert!(
        e.evaluated(Purpose::Final)
            .items
            .iter()
            .all(|i| replicator::copy_replicator(i.id).is_none())
    );
}

#[test]
fn one_generator_feeds_two_instancers_and_survives_a_freeze() {
    let (mut e, ids) = scene();
    let second = add(&mut e, item_list::AddItemKind::Replicator);
    let mut s = settings(&e, ids.rep);
    s.seed = 9;
    set(&mut e, second, s);
    let n = by_id(&e, ids.rep).len();
    assert_eq!(by_id(&e, second).len(), n, "same points");
    e.dispatch(Command::SelectItem(Some(ids.rep))).unwrap();
    e.dispatch(Command::FreezeReplicator).unwrap();
    assert!(e.scene.item(ids.rep).is_none(), "the frozen one is gone");
    assert!(e.scene.item(ids.generator).is_some(), "the generator stays");
    assert_eq!(by_id(&e, second).len(), n);
}

#[test]
fn max_points_spreads_points_wider_and_keeps_the_whole_source_covered() {
    let (mut e, ids) = scene();
    let mut g = generator(&e, ids.generator);
    assert_eq!(g.max_points, generator::DEFAULT_MAX_POINTS);
    // 0.02 m on 8 m² asks for about 20,000 points.
    g.spacing = 0.02;
    set_generator(&mut e, ids.generator, g.clone()).unwrap();
    let capped = by_id(&e, ids.rep);
    assert!(capped.len() <= 1_000, "{} copies", capped.len());
    assert!(capped.len() > 900, "{} copies", capped.len());
    assert_eq!(
        generator::generated_count(&e.scene, ids.generator) as usize,
        capped.len()
    );
    assert!(generator::uncapped_count(&e.scene, ids.generator) > 15_000);
    // Both quads still get points (not just the first one).
    let on_a = capped.values().filter(|m| m.w_axis.x < 2.).count();
    assert!(
        (350..=650).contains(&on_a),
        "{on_a} of {} on A",
        capped.len()
    );

    g.max_points = 0;
    set_generator(&mut e, ids.generator, g).unwrap();
    let free = by_id(&e, ids.rep);
    assert!(free.len() > 15_000, "{} copies with no limit", free.len());
}

#[test]
fn a_file_without_max_points_reads_as_no_limit() {
    let (mut e, ids) = scene();
    let mut g = generator(&e, ids.generator);
    g.max_points = 0;
    set_generator(&mut e, ids.generator, g).unwrap();
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    // No limit isn't written, so the scene keeps the generators' version.
    assert_eq!(doc["version"], 99);
    assert!(!String::from_utf8_lossy(&bytes).contains("max_points"));
    let back = persistence::decode(&bytes).unwrap();
    let read = back
        .item(ids.generator)
        .unwrap()
        .generator
        .as_deref()
        .unwrap();
    assert_eq!(read.max_points, 0);
}

/// How far `p` is from triangle `t`.
fn distance(p: DVec3, [a, b, c]: [DVec3; 3]) -> f64 {
    let n = (b - a).cross(c - a).normalize();
    let inside = [(a, b), (b, c), (c, a)]
        .iter()
        .all(|(u, v)| (*v - *u).cross(p - *u).dot(n) >= -1e-9);
    if inside {
        return (p - a).dot(n).abs();
    }
    let edge = |u: DVec3, v: DVec3| {
        let t = ((p - u).dot(v - u) / (v - u).length_squared()).clamp(0., 1.);
        p.distance(u + (v - u) * t)
    };
    edge(a, b).min(edge(b, c)).min(edge(c, a))
}

/// Copy `m`'s distance from the nearest polygon of `mesh`, and that
/// polygon's normal.
fn nearest(mesh: &Mesh, m: &DMat4) -> (f64, DVec3) {
    let p = m.w_axis.truncate();
    (0..mesh.faces.len())
        .flat_map(|f| {
            let v = move |c: usize| mesh.vertices[mesh.faces[f].vertices[c] as usize];
            let tris = mesh.surface_triangles(f).unwrap();
            tris.into_iter()
                .map(move |[a, b, c]| (distance(p, [v(a), v(b), v(c)]), mesh.normal(f)))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap()
}

/// `mesh`'s smooth surface at its render levels.
fn rendered(mesh: &Mesh, settings: &subdivision::SubdivisionSettings) -> Mesh {
    let settings = subdivision::SubdivisionSettings {
        subdivision_level: settings.subdivision_render_level,
        catmull_clark_level: settings.catmull_clark_render_level,
        ..settings.clone()
    };
    subdivision::subdivide(mesh, &settings).unwrap()
}

/// The normal of `surface` at `p` on it: the average of the facets' normals
/// at each corner of the triangle there, blended to `p`.
fn smoothed(surface: &Mesh, p: DVec3) -> DVec3 {
    let corner = |v: u32| -> DVec3 {
        let on = |f: &usize| surface.faces[*f].vertices.contains(&v);
        let sum: DVec3 = (0..surface.faces.len())
            .filter(on)
            .map(|f| surface.normal(f))
            .sum();
        sum.normalize()
    };
    let (_, t) = (0..surface.faces.len())
        .flat_map(|f| {
            let tris = surface.surface_triangles(f).unwrap();
            tris.into_iter()
                .map(move |t| t.map(|c| surface.faces[f].vertices[c]))
        })
        .map(|t| (distance(p, t.map(|v| surface.vertices[v as usize])), t))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap();
    let [a, b, c] = t.map(|v| surface.vertices[v as usize]);
    let part = |u: DVec3, v: DVec3| (u - p).cross(v - p).length();
    (corner(t[0]) * part(b, c) + corner(t[1]) * part(c, a) + corner(t[2]) * part(a, b)).normalize()
}

fn unlimited(e: &mut Editor, ids: &Ids) {
    let g = Generator {
        max_points: 0,
        ..generator(e, ids.generator)
    };
    set_generator(e, ids.generator, g).unwrap();
}

#[test]
fn copies_follow_edge_weights_and_their_area() {
    use operandi_core::subdivision::{SubdivisionSettings, Toggle, toggle};
    let (mut e, ids) = scene();
    unlimited(&mut e, &ids);
    let cage = Mesh::box_mesh(DVec3::ZERO, DVec3::splat(2.), 0).unwrap();
    let round = toggle(&cage, &[0, 1, 2, 3, 4, 5], Toggle::CatmullClark).unwrap();
    let mut sharp = round.clone();
    sharp.attributes.creases = cage
        .edges()
        .into_iter()
        .map(|(a, b)| MeshCrease { a, b, weight: 1. })
        .collect();
    let mut counts = Vec::new();
    for mesh in [round, sharp] {
        let surface = rendered(&mesh, &SubdivisionSettings::default());
        e.scene.item_mut(ids.ground).unwrap().mesh = mesh.into();
        let copies = by_id(&e, ids.rep);
        for (id, m) in &copies {
            let (off, _) = nearest(&surface, m);
            assert!(off < 1e-6, "copy {id} is {off} m off");
        }
        // One copy per Spacing squared of the weighted shape.
        let area: f64 = (0..surface.faces.len())
            .flat_map(|f| {
                let v = |c: usize| surface.vertices[surface.faces[f].vertices[c] as usize];
                let tris = surface.surface_triangles(f).unwrap();
                tris.into_iter()
                    .map(|[a, b, c]| (v(b) - v(a)).cross(v(c) - v(a)).length() / 2.)
                    .collect::<Vec<_>>()
            })
            .sum();
        let wanted = area / generator(&e, ids.generator).spacing.powi(2);
        assert!((copies.len() as f64 - wanted).abs() <= 6., "{wanted}");
        counts.push(copies.len());
    }
    assert!(counts[1] as f64 > counts[0] as f64 * 1.3, "{counts:?}");
}

#[test]
fn a_scaled_source_stretches_the_places_but_not_the_copies() {
    use operandi_core::subdivision::{Toggle, toggle};
    let slope = {
        let mut mesh = ground();
        for v in &mut mesh.vertices {
            v.y = v.x * 0.5;
        }
        mesh
    };
    let smooth = toggle(&slope, &[0, 1], Toggle::Subdivision).unwrap();
    for mesh in [slope, smooth] {
        let (mut e, ids) = scene();
        e.scene.item_mut(ids.ground).unwrap().mesh = mesh.into();
        let before = by_id(&e, ids.rep);
        assert!(before.len() > 100);
        let scale = DVec3::new(3., 1., 0.5);
        e.scene.item_mut(ids.ground).unwrap().transform.scale = scale;
        let after = by_id(&e, ids.rep);
        assert!(after.keys().eq(before.keys()), "the same copies");
        for (id, m) in &after {
            let was = before[id];
            let place = was.w_axis.truncate() * scale;
            assert!(m.w_axis.truncate().distance(place) < 1e-9, "copy {id}");
            let up = (was.y_axis.truncate() / scale).normalize();
            assert!(m.y_axis.truncate().distance(up) < 1e-9, "copy {id}");
            for (now, then) in [(m.x_axis, was.x_axis), (m.z_axis, was.z_axis)] {
                assert!((now.length() - then.length()).abs() < 1e-9, "copy {id}");
            }
        }
    }
}

#[test]
fn copies_stand_on_the_smooth_surface_of_a_subdivided_source() {
    use operandi_core::subdivision::{SubdivisionSettings, Toggle};
    for kind in [Toggle::Subdivision, Toggle::CatmullClark] {
        let (mut e, ids) = scene();
        let cage = Mesh::box_mesh(DVec3::ZERO, DVec3::new(4., 1., 1.), 0).unwrap();
        e.scene.item_mut(ids.ground).unwrap().mesh = cage.clone().into();
        // The surface is smaller than the cage: with Max Points its points
        // would move closer together.
        let unlimited = Generator {
            max_points: 0,
            ..generator(&e, ids.generator)
        };
        set_generator(&mut e, ids.generator, unlimited).unwrap();
        let on_the_cage = by_id(&e, ids.rep);
        e.dispatch(Command::SelectItem(Some(ids.ground))).unwrap();
        e.dispatch(Command::ToggleSubdivision(kind)).unwrap();
        let mut counts = Vec::new();
        for level in [1, 3] {
            let settings = SubdivisionSettings {
                subdivision_render_level: level,
                catmull_clark_render_level: level,
                ..Default::default()
            };
            e.dispatch(Command::SetSubdivision(settings.clone()))
                .unwrap();
            let smooth = e.scene.item(ids.ground).unwrap().mesh.clone();
            let surface = rendered(&smooth, &settings);
            let copies = by_id(&e, ids.rep);
            // The display level changes nothing.
            let coarse = SubdivisionSettings {
                subdivision_level: 0,
                catmull_clark_level: 0,
                ..settings
            };
            e.scene.item_mut(ids.ground).unwrap().subdivision = Some(coarse);
            assert_eq!(by_id(&e, ids.rep), copies);
            e.scene.item_mut(ids.ground).unwrap().subdivision = Some(settings);
            assert_eq!(
                generator::generated_count(&e.scene, ids.generator) as usize,
                copies.len()
            );
            assert!(copies.len() > 100, "{}", copies.len());
            let mut bent = 0f64;
            for (id, m) in &copies {
                let (off, normal) = nearest(&surface, m);
                assert!(off < 1e-6, "{kind:?} {level}: copy {id} is {off} m off");
                let up = m.y_axis.truncate();
                assert!(up.dot(normal) > 0., "copy {id} on the outer side");
                let smooth = smoothed(&surface, m.w_axis.truncate());
                assert!(up.distance(smooth) < 1e-6, "copy {id}: {up} not {smooth}");
                bent = bent.max(up.angle_between(normal));
            }
            assert!(bent > 0.05, "not the flat facets' normals ({bent})");
            counts.push(copies);
        }
        // Not where the cage is, and not at the other level's places.
        assert_ne!(counts[0], counts[1]);
        let floating = counts[1].values().filter(|m| nearest(&cage, m).0 > 0.02);
        assert!(floating.count() > counts[1].len() / 2);
        // Ids name the cage's polygon and sample, whatever the level.
        assert!(counts[1].keys().all(|id| on_the_cage.contains_key(id)));
        for _ in 0..3 {
            e.dispatch(Command::Undo).unwrap();
        }
        assert_eq!(by_id(&e, ids.rep), on_the_cage);
    }
}

#[test]
fn plain_polygons_beside_smooth_ones_keep_their_copies() {
    use operandi_core::subdivision::{Toggle, toggle};
    let (mut e, ids) = scene();
    let before = by_id(&e, ids.rep);
    let mixed = toggle(&ground(), &[1], Toggle::Subdivision).unwrap();
    e.scene.item_mut(ids.ground).unwrap().mesh = mixed.into();
    let after = by_id(&e, ids.rep);
    let on_a = |m: &DMat4| m.w_axis.x < 1.99;
    let kept: Vec<_> = before.iter().filter(|(_, m)| on_a(m)).collect();
    assert!(kept.len() > 300);
    for (id, m) in kept {
        assert_eq!(after.get(id), Some(m), "copy {id}");
    }
}

#[test]
#[ignore = "speed probe"]
fn smooth_source_speed_probe() {
    use operandi_core::subdivision::{Toggle, toggle};
    let (mut e, ids) = scene();
    let n = 100u32;
    let at = |i: u32, j: u32| i * (n + 1) + j;
    let grid = Mesh {
        vertices: (0..=n)
            .flat_map(|i| (0..=n).map(move |j| DVec3::new(f64::from(i), 0., f64::from(j)) * 0.1))
            .collect(),
        faces: (0..n)
            .flat_map(|i| {
                (0..n).map(move |j| face(&[at(i, j), at(i, j + 1), at(i + 1, j + 1), at(i + 1, j)]))
            })
            .collect::<Vec<_>>()
            .into(),
        ..Default::default()
    };
    let all: Vec<u32> = (0..n * n).collect();
    for mesh in [
        grid.clone(),
        toggle(&grid, &all, Toggle::Subdivision).unwrap(),
    ] {
        e.scene.item_mut(ids.ground).unwrap().mesh = mesh.into();
        for look in ["first", "again"] {
            let start = std::time::Instant::now();
            let made = replicator::copies(&e.scene, ids.rep, false).len();
            println!("{look}: {made} copies in {:?}", start.elapsed());
        }
        for _ in 0..3 {
            let mut mesh = e.scene.item(ids.ground).unwrap().mesh.clone();
            mesh.vertices[5000] += DVec3::Y * 0.01;
            e.scene.item_mut(ids.ground).unwrap().mesh = mesh;
            let start = std::time::Instant::now();
            let made = replicator::copies(&e.scene, ids.rep, false).len();
            println!("one point moved: {made} copies in {:?}", start.elapsed());
        }
    }
}
