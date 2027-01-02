//! Render Curves in the meshes a render gets (curve_export.rs). Acceptance
//! criteria:
//!
//! 1. Off, a curve adds nothing and every other mesh is as it was (CRV-01).
//! 2. On, the curves are closed tubes with their own material, and the
//!    scene's mesh doesn't change (CRV-02, CRV-06).
//! 3. Pixels: the same width in the picture at any distance, in any picture
//!    size, along a curve that runs away, and past the camera (CRV-03).
//! 4. The item's scale counts in both units (CRV-04).
//! 5. A Section Cut cuts the tubes and fills the cut (CRV-07).
//! 6. Hair becomes tubes, not both.
//! 7. Copies share their tubes in Meters, and have their own in Pixels.
use super::*;
use crate::{RenderMesh, scene_meshes, scene_meshes_for};
use glam::Vec3;
use operandi_core::curve_render::CurveRender;
use operandi_core::item_list::AddItemKind;
use operandi_core::{Command, CurveKind, Editor, Face, Mesh, PolygonRepresentation, Transform};

fn line_mesh(ends: [DVec3; 2]) -> Mesh {
    let mut mesh = Mesh {
        vertices: ends.to_vec(),
        ..Default::default()
    };
    mesh.faces.push(Face {
        vertices: vec![0, 1],
        uv: None,
        material: Default::default(),
        smooth: false,
        part: None,
        material_label: None,
    });
    let line = PolygonRepresentation::Polyline {
        closed: false,
        curve: CurveKind::Line,
    };
    mesh.attributes.representations.push(line);
    mesh
}

/// A scene with one item holding a line, rendered as `look` says.
fn line(ends: [DVec3; 2], look: Option<CurveRender>) -> (Editor, u64) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let id = e.scene.active().unwrap().id;
    let item = e.scene.item_mut(id).unwrap();
    item.mesh = line_mesh(ends).into();
    item.common.curves = look.map(Box::new);
    (e, id)
}

fn metres(radius: f64) -> CurveRender {
    CurveRender {
        enable: true,
        radius,
        ..Default::default()
    }
}

fn pixels(pixel_radius: f64) -> CurveRender {
    CurveRender {
        enable: true,
        units: CurveUnits::Pixels,
        pixel_radius,
        ..Default::default()
    }
}

/// From 5 m in front of the origin, looking at it.
fn picture(size: u32) -> Picture {
    let eye = DVec3::new(0., 0., 5.);
    Picture {
        view: View::perspective(eye, DVec3::X, DVec3::Y, -DVec3::Z, 0.4),
        width: size,
        height: size,
    }
}

fn seen(e: &Editor, picture: Picture) -> Vec<RenderMesh> {
    seen_scene(&e.scene, picture)
}

fn seen_scene(scene: &Scene, picture: Picture) -> Vec<RenderMesh> {
    scene_meshes_for(scene, true, None, picture).unwrap()
}

/// How many pixels high `meshes` are in the picture, and as far from the
/// camera as `deep` allows.
fn height_in_pixels(meshes: &[RenderMesh], picture: Picture, deep: std::ops::Range<f64>) -> f64 {
    let (mut low, mut high) = (f64::MAX, f64::MIN);
    for p in meshes.iter().flat_map(|m| m.world_positions()) {
        let from = Vec3::from(p).as_dvec3() - picture.view.position;
        let depth = from.dot(picture.view.forward);
        if deep.contains(&depth) {
            let y = match picture.view.orthographic {
                Some(half) => from.y / half,
                None => from.y / depth / picture.view.half_height_tan,
            };
            let y = y * f64::from(picture.height) / 2.;
            (low, high) = (low.min(y), high.max(y));
        }
    }
    high - low
}

const ANY: std::ops::Range<f64> = 0.0..1e9;

/// Along X at `z`, so its tube's height is its thickness.
fn across(z: f64) -> [DVec3; 2] {
    [DVec3::new(-0.5, 0., z), DVec3::new(0.5, 0., z)]
}

fn volume(meshes: &[RenderMesh]) -> f64 {
    let mut around = DVec3::ZERO;
    let mut volume = 0.;
    for m in meshes {
        let points = m.world_positions();
        for t in &m.triangles {
            let [a, b, c] = t.map(|i| Vec3::from(points[i as usize]).as_dvec3());
            around += (b - a).cross(c - a);
            volume += a.dot(b.cross(c)) / 6.;
        }
    }
    assert!(around.length() < 1e-4, "not closed: {around}");
    volume
}

#[test]
fn off_adds_nothing_and_on_leaves_the_mesh_alone() {
    let (mut e, id) = line(across(0.), None);
    e.dispatch(Command::NewMesh).unwrap();
    let cube = e.scene.active().unwrap().id;
    let mesh = Mesh::box_mesh(DVec3::Y, DVec3::ONE, 0).unwrap();
    e.scene.item_mut(cube).unwrap().mesh = mesh.into();
    let off = scene_meshes(&e.scene).unwrap();
    assert_eq!(off.len(), 1, "only the box");
    e.scene.item_mut(id).unwrap().common.curves = Some(Box::new(metres(0.1)));
    let before = e.scene.clone();
    let on = scene_meshes(&e.scene).unwrap();
    assert_eq!(e.scene, before);
    assert_eq!(on.len(), 2);
    let boxes: Vec<_> = on.iter().filter(|m| m.item_id == cube).collect();
    assert_eq!(boxes, [&off[0]]);
    let tube = on.iter().find(|m| m.item_id == id).unwrap();
    // A cylinder 1 m long and a ball, a little less for their flat sides.
    let whole = std::f64::consts::PI * (0.01 + 0.004 / 3.);
    let share = volume(std::slice::from_ref(tube)) / whole;
    assert!((0.97..1.0).contains(&share), "{share}");
    assert!(tube.smooth.iter().all(|s| *s == 1));
    // Round shading: the normals at a ring point away from the line.
    for (t, normals) in tube.triangles.iter().zip(tube.normals.chunks(3)) {
        for (i, n) in t.iter().zip(normals) {
            let p = Vec3::from(tube.positions[*i as usize]);
            let on_line = Vec3::new(p.x.clamp(-0.5, 0.5), 0., 0.);
            let out = (p - on_line).normalize();
            assert!(out.dot(Vec3::from(*n)) > 0.999, "{p} {n:?}");
        }
    }
}

#[test]
fn pixels_keep_their_width_at_any_distance_and_picture_size() {
    for size in [300, 600] {
        for z in [2., -1.] {
            let (e, _) = line(across(z), Some(pixels(10.)));
            let high = height_in_pixels(&seen(&e, picture(size)), picture(size), ANY);
            // A ball nearer the edge of a picture looks a little wider.
            assert!((high - 20.).abs() < 0.3, "{size} px, z {z}: {high}");
        }
    }
    let mut flat = picture(300);
    flat.view.orthographic = Some(3.);
    let (e, _) = line(across(-20.), Some(pixels(10.)));
    let high = height_in_pixels(&seen(&e, flat), flat, ANY);
    assert!((high - 20.).abs() < 0.1, "orthographic: {high}");
}

#[test]
fn pixels_hold_along_a_line_that_runs_away_and_past_the_camera() {
    let eye = picture(300);
    // Straight past the camera, 1 m to its right, from 20 m behind it to
    // 100 m ahead.
    let ends = [DVec3::new(1., 0., 25.), DVec3::new(1., 0., -95.)];
    let (e, _) = line(ends, Some(pixels(4.)));
    let meshes = seen(&e, eye);
    for deep in [2.0..4.0, 4.0..20.0, 20.0..90.0] {
        let high = height_in_pixels(&meshes, eye, deep.clone());
        assert!((high - 8.).abs() < 0.5, "{deep:?}: {high}");
    }
}

#[test]
fn the_items_scale_counts_in_both_units() {
    for look in [metres(0.1), pixels(10.)] {
        let high = |scale: f64| {
            let (mut e, id) = line(across(0.), Some(look.clone()));
            e.scene.item_mut(id).unwrap().transform = Transform {
                scale: DVec3::splat(scale),
                ..Default::default()
            };
            height_in_pixels(&seen(&e, picture(300)), picture(300), ANY)
        };
        let twice = high(2.) / high(1.);
        assert!((twice - 2.).abs() < 0.05, "{:?}: {twice}", look.units);
    }
}

#[test]
fn a_section_cut_cuts_a_tube_and_fills_it() {
    for polygon_tubes in [false, true] {
        let look = CurveRender {
            polygon_tubes,
            ..metres(0.1)
        };
        let (mut e, id) = line(across(0.), Some(look));
        // Turned, so no ring lies on the box's side.
        e.scene.item_mut(id).unwrap().transform = Transform {
            rotation: DVec3::new(0., 0.3, 0.),
            ..Default::default()
        };
        let whole = volume(&scene_meshes(&e.scene).unwrap());
        e.dispatch(Command::AddItem(AddItemKind::SectionCut))
            .unwrap();
        let cutter = e.scene.selection.item.unwrap();
        // All of space right of x = 0.
        e.scene.item_mut(cutter).unwrap().transform = Transform {
            translation: DVec3::new(5., 0., 0.),
            scale: DVec3::splat(10.),
            ..Default::default()
        };
        let meshes = scene_meshes(&e.scene).unwrap();
        // `volume` fails for an open end.
        let half = volume(&meshes) / whole;
        assert!((half - 0.5).abs() < 1e-3, "{half}");
    }
}

#[test]
fn hair_becomes_tubes_and_not_both() {
    use operandi_core::meshop_strand_grow::WIDTHS_MAP;
    let (mut e, id) = line(across(0.), None);
    let map = operandi_core::mesh_attributes::TypedMap {
        kind: "weight1".into(),
        dimension: 1,
        zero_default: true,
        points: [(0, vec![0.002]), (1, vec![0.001])].into(),
        corners: Vec::new(),
    };
    let item = e.scene.item_mut(id).unwrap();
    let maps = &mut item.mesh.attributes.typed_maps;
    maps.insert(WIDTHS_MAP.into(), map);
    let hair = scene_meshes(&e.scene).unwrap();
    assert!(hair.len() == 1 && crate::strand_export::is_strands(&hair[0]));
    e.scene.item_mut(id).unwrap().common.curves = Some(Box::new(metres(0.1)));
    let tubes = scene_meshes(&e.scene).unwrap();
    assert!(tubes.len() == 1 && !crate::strand_export::is_strands(&tubes[0]));
}

#[test]
fn copies_share_tubes_in_metres_and_have_their_own_in_pixels() {
    use operandi_core::evaluate::Purpose;
    use operandi_core::replicator::Replicator;
    for look in [metres(0.1), pixels(10.)] {
        let (mut e, proto) = line(across(0.), Some(look.clone()));
        e.dispatch(Command::NewMesh).unwrap();
        let cloud = e.scene.active().unwrap().id;
        // One copy near the camera and one further off.
        e.scene.item_mut(cloud).unwrap().mesh = Mesh {
            vertices: vec![DVec3::ZERO, DVec3::new(0., 0., -5.)],
            ..Default::default()
        }
        .into();
        e.dispatch(Command::AddItem(AddItemKind::Replicator))
            .unwrap();
        let item = e.scene.selection.item.unwrap();
        let settings = Box::new(Replicator {
            point_source: cloud,
            prototype: proto,
            ..Default::default()
        });
        e.dispatch(Command::SetReplicator { item, settings })
            .unwrap();
        e.scene.item_mut(proto).unwrap().visible = false;
        let eye = picture(300);
        let scene = e.evaluated(Purpose::Final);
        let meshes = seen_scene(&scene, eye);
        let near = height_in_pixels(&meshes, eye, 0.0..7.);
        let far = height_in_pixels(&meshes, eye, 7.0..20.);
        if look.units == CurveUnits::Pixels {
            assert!((near - 20.).abs() < 0.3, "{near}");
            assert!((far - 20.).abs() < 0.3, "{far}");
        } else {
            assert!((near / far - 2.).abs() < 0.1, "{near} {far}");
        }
    }
}
