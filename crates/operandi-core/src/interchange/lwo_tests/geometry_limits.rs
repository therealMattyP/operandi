//! LWO3 boundary tests use synthetic counts so no large scenes are needed.
use super::*;
use glam::DVec2;

#[test]
fn lwo_index_limits_are_inclusive_counts() {
    use super::super::lwo_write::check_counts;
    let tags = 1usize << 16;
    let points = 1usize << 24;
    check_counts(tags, tags, points, points).unwrap();
    assert!(check_counts(tags + 1, 0, 0, 0).is_err());
    assert!(check_counts(0, tags + 1, 0, 0).is_err());
    assert!(check_counts(0, 0, points + 1, 0).is_err());
    assert!(check_counts(0, 0, 0, points + 1).is_err());
}

fn box_scene(mesh: Mesh) -> Scene {
    let mut scene = Scene::default();
    scene.new_mesh_named(Some("Sparse".into())).unwrap();
    scene.items.last_mut().unwrap().mesh = mesh.into();
    scene
}

#[test]
fn lwo3_missing_uv_and_colour_corners_stay_missing_on_shared_points() {
    let mut mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap();
    let mut uvs: Vec<_> = mesh
        .faces
        .iter()
        .map(|f| vec![Some(DVec2::ONE); f.vertices.len()])
        .collect();
    let mut colours: Vec<_> = mesh
        .faces
        .iter()
        .map(|f| vec![Some(DVec4::ONE); f.vertices.len()])
        .collect();
    uvs[0][0] = None;
    colours[1][0] = None;
    mesh.uv_maps.insert("SparseUV".into(), uvs.clone());
    mesh.attributes
        .corner_colors
        .insert("SparseColour".into(), colours.clone());
    let path = scratch("sparse").join("object.lwo");
    export(&path, &box_scene(mesh), ExportFormat::Lwo3).unwrap();
    let reopened = import(&path).unwrap();
    let back = &item(&reopened.scene, "Sparse").mesh;
    assert_eq!(back.uv_maps["SparseUV"], uvs);
    assert_eq!(back.attributes.corner_colors["SparseColour"], colours);
}

#[test]
fn lwo3_only_skipped_polygons_cannot_replace_an_existing_file() {
    let mut mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap();
    mesh.attributes.representations = vec![PolygonRepresentation::Patch; mesh.faces.len()];
    let path = scratch("all-skipped").join("object.lwo");
    fs::write(&path, b"original").unwrap();
    assert!(export(&path, &box_scene(mesh), ExportFormat::Lwo3).is_err());
    assert_eq!(fs::read(path).unwrap(), b"original");
}

#[test]
fn lwo3_reports_context_dependent_shading() {
    use crate::shader_tree::{NodeKind, TagType};
    let mut scene = import_bytes(&sample(), "context").scene;
    let group = scene
        .shader_tree
        .nodes
        .iter_mut()
        .find_map(|n| match &mut n.kind {
            NodeKind::Group(g) if n.layer.enable => Some(g),
            _ => None,
        })
        .unwrap();
    group.tag_type = TagType::Part;
    group.tag = crate::shader_tree::TagMask::Name("Panel".into());
    let path = scratch("context").join("copy.lwo");
    let report = export(&path, &scene, ExportFormat::Lwo3).unwrap();
    assert!(
        report
            .notes
            .iter()
            .any(|note| note.contains("selection set masks"))
    );
}
