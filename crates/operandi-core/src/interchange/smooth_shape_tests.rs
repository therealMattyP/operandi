//! Smoothed meshes through the formats that hold plain polygons.
use super::*;
use crate::PolygonRepresentation::{CatmullClark, Subdivs};
use glam::DVec3;

/// Formats that hold plain polygons and read back here.
const PLAIN: [ExportFormat; 7] = [
    ExportFormat::Obj,
    ExportFormat::StlBinary,
    ExportFormat::PlyBinary,
    ExportFormat::Glb,
    ExportFormat::Fbx,
    ExportFormat::Alembic,
    ExportFormat::ThreeMf,
];

/// A 1 m box smoothed as `kind`, its render level one above its view level.
fn smoothed_box(kind: crate::PolygonRepresentation) -> Scene {
    let mut scene = Scene::default();
    scene.new_mesh().unwrap();
    let item = &mut scene.items[0];
    let mut mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap();
    mesh.attributes.representations = vec![kind; mesh.faces.len()];
    item.mesh = mesh.into();
    item.subdivision = Some(crate::subdivision::SubdivisionSettings {
        subdivision_level: 1,
        catmull_clark_level: 1,
        subdivision_render_level: 2,
        catmull_clark_render_level: 2,
        ..Default::default()
    });
    scene
}

/// Export with Smooth Shape as given, without changing the thread's options.
fn write(
    scene: &Scene,
    format: ExportFormat,
    smooth: Option<bool>,
) -> (std::path::PathBuf, Vec<String>) {
    let before = io_options();
    set_io_options(IoOptions {
        smooth_shape: smooth,
        ..before.clone()
    });
    let dir = tempfile::tempdir().unwrap().keep();
    let path = dir.join("shape").with_extension(format.extension());
    let report = export(&path, scene, format);
    set_io_options(before);
    (path, report.unwrap().notes)
}

/// The largest distance of a point from the middle: 0.87 for the box's
/// corners, well under 0.6 for its smooth shape.
fn reach(path: &std::path::Path) -> f64 {
    let scene = import(path).unwrap().scene;
    let item = scene
        .items
        .iter()
        .find(|i| i.is_mesh() && !i.mesh.faces.is_empty());
    let item = item.unwrap();
    let place = scene.world_matrix(item.id).unwrap();
    let far = item
        .mesh
        .vertices
        .iter()
        .map(|&p| place.transform_point3(p).length());
    far.fold(0., f64::max)
}

#[test]
fn a_smoothed_mesh_is_written_smooth_or_says_it_was_not() {
    for kind in [Subdivs, CatmullClark] {
        let scene = smoothed_box(kind);
        for format in PLAIN {
            let (path, notes) = write(&scene, format, Some(true));
            assert!(reach(&path) < 0.7, "{format:?}: {}", reach(&path));
            assert!(!notes.iter().any(|n| n.contains("rough")), "{notes:?}");
            let (path, notes) = write(&scene, format, Some(false));
            assert!((reach(&path) - 0.75f64.sqrt()).abs() < 1e-3, "{format:?}");
            assert!(
                notes.iter().any(|n| n.contains("rough, unsmoothed")),
                "{notes:?}"
            );
        }
    }
    // The document keeps its cage.
    assert_eq!(smoothed_box(Subdivs).items[0].mesh.faces.len(), 6);
}

/// Measured: 1 m box, 6 polygons; STL holds two triangles per quad of the
/// render level, whatever the view level.
#[test]
fn stl_is_smooth_at_the_render_level_and_others_keep_the_cage() {
    for (kind, triangles) in [
        (Subdivs, [48, 192, 432, 768]),
        (CatmullClark, [48, 192, 768, 3072]),
    ] {
        for (level, count) in (1..).zip(triangles) {
            let mut scene = smoothed_box(kind);
            let levels = scene.items[0].subdivision.as_mut().unwrap();
            levels.subdivision_render_level = level;
            levels.catmull_clark_render_level = level;
            for format in [ExportFormat::StlBinary, ExportFormat::ThreeMf] {
                let (path, notes) = write(&scene, format, None);
                assert_eq!(polygons(&path), count, "{kind:?} level {level} {format:?}");
                assert!(!notes.iter().any(|n| n.contains("rough")), "{notes:?}");
            }
        }
        for format in [
            ExportFormat::Obj,
            ExportFormat::PlyBinary,
            ExportFormat::Fbx,
        ] {
            let (path, notes) = write(&smoothed_box(kind), format, None);
            assert_eq!(polygons(&path), 6, "{format:?}");
            assert!(notes.iter().any(|n| n.contains("rough")), "{notes:?}");
        }
    }
}

fn polygons(path: &std::path::Path) -> usize {
    let scene = import(path).unwrap().scene;
    scene.items.iter().map(|i| i.mesh.faces.len()).sum()
}

#[test]
fn a_plain_mesh_says_nothing() {
    let mut scene = smoothed_box(Subdivs);
    let mut mesh = (*scene.items[0].mesh).clone();
    mesh.attributes.representations.clear();
    scene.items[0].mesh = mesh.into();
    for smooth in [None, Some(false), Some(true)] {
        let (_, notes) = write(&scene, ExportFormat::Obj, smooth);
        assert!(!notes.iter().any(|n| n.contains("smoothed")), "{notes:?}");
    }
}

/// LWO keeps the smoothing itself, so the option leaves it alone.
#[test]
fn formats_that_keep_smoothing_keep_the_cage() {
    let (path, notes) = write(&smoothed_box(Subdivs), ExportFormat::Lwo, Some(true));
    assert!(!notes.iter().any(|n| n.contains("rough")), "{notes:?}");
    let scene = import(&path).unwrap().scene;
    let mesh = &scene.items.iter().find(|i| i.is_mesh()).unwrap().mesh;
    assert_eq!(mesh.faces.len(), 6);
    assert!(crate::subdivision::is_smooth_polygon(mesh, 0));
}

/// FBX and glTF write morphs, so the smooth shape brings them along.
#[test]
fn morphs_follow_the_smooth_shape() {
    let mut scene = smoothed_box(CatmullClark);
    let mut mesh = (*scene.items[0].mesh).clone();
    // The whole box up by 1 m: every point of the surface moves as much.
    let up = (0..mesh.vertices.len() as u32)
        .map(|v| (v, DVec3::Y))
        .collect();
    mesh.attributes.relative_morphs.insert("Up".into(), up);
    scene.items[0].mesh = mesh.into();
    for format in [ExportFormat::Fbx, ExportFormat::Glb] {
        let (path, _) = write(&scene, format, Some(true));
        let read = import(&path).unwrap().scene;
        let mesh = &read
            .items
            .iter()
            .find(|i| !i.mesh.faces.is_empty())
            .unwrap()
            .mesh;
        assert!(mesh.vertices.len() > 8, "{format:?}");
        let moved = &mesh.attributes.relative_morphs["Up"];
        assert_eq!(moved.len(), mesh.vertices.len(), "{format:?}");
        assert!(
            moved.values().all(|d| d.distance(DVec3::Y) < 1e-5),
            "{format:?}"
        );
    }
}
