//! Shader Tree colours in OBJ, FBX and 3MF files.
use super::*;
use crate::shader_tree::{NodeKind, TextureEffect};

const OBJ: &str = "mtllib paint.mtl\no Body\nv 0 0 0\nv 1 0 0\nv 0 1 0\nv 2 0 0\nv 3 0 0\n\
v 2 1 0\nusemtl Red\nf 1 2 3\nusemtl Blue\nf 4 5 6\n";
const MTL: &str = "newmtl Red\nKd 0.8 0.1 0.05\nnewmtl Blue\nKd 0.1 0.2 0.9\n";

/// Two triangles, red and blue, whose colours live in the Shader Tree.
fn painted() -> (tempfile::TempDir, Scene) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("paint.obj"), OBJ).unwrap();
    std::fs::write(dir.path().join("paint.mtl"), MTL).unwrap();
    let scene = import(&dir.path().join("paint.obj")).unwrap().scene;
    assert!(
        !scene.materials.contains_key("Red"),
        "the colour is the tree's"
    );
    (dir, scene)
}

#[test]
fn obj_materials_have_the_shader_trees_colours() {
    let (dir, scene) = painted();
    let path = dir.path().join("out.obj");
    let report = export(&path, &scene, ExportFormat::Obj).unwrap();
    let mtl = std::fs::read_to_string(path.with_extension("mtl")).unwrap();
    assert!(mtl.contains("newmtl Red\nKd 0.8 0.1 0.05"), "{mtl}");
    assert!(mtl.contains("newmtl Blue\nKd 0.1 0.2 0.9"), "{mtl}");
    assert!(report.notes.is_empty(), "{:?}", report.notes);
}

#[test]
fn fbx_and_3mf_materials_have_the_shader_trees_colours() {
    let (dir, scene) = painted();
    for format in [ExportFormat::Fbx, ExportFormat::ThreeMf] {
        let path = dir.path().join("out").with_extension(format.extension());
        export(&path, &scene, format).unwrap();
        let read = import(&path).unwrap().scene;
        for (name, want) in [("Red", [0.8, 0.1, 0.05]), ("Blue", [0.1, 0.2, 0.9])] {
            let m = &read.materials[name];
            // A 3MF import keeps the file's colour as the material's own.
            let got = if format == ExportFormat::Fbx {
                m.diffuse_color()
            } else {
                m.color
            };
            for (got, want) in got.iter().zip(want) {
                // 3MF holds eight bits per channel.
                assert!((got - want).abs() < 0.01, "{format:?} {name}: {got} {want}");
            }
        }
    }
}

/// A pattern on the colour can't come along, and the notes name it.
#[test]
fn a_pattern_on_the_colour_is_noted() {
    let (dir, mut scene) = painted();
    let mut next = scene.next_id;
    let red = (scene.shader_tree.nodes.iter())
        .find(|n| matches!(n.kind, NodeKind::Material(_)) && n.parent.is_some())
        .unwrap()
        .id;
    let noise = crate::shader_tree::NewLayer::Procedural(crate::procedural::ProceduralKind::Noise);
    let id = scene.shader_tree.add(noise, Some(red)).unwrap();
    let node = scene.shader_tree.nodes.iter_mut().find(|n| n.id == id);
    if let NodeKind::Texture(t) = &mut node.unwrap().kind {
        t.effect = TextureEffect::DiffuseColor;
    }
    scene.give_layers_locators(&mut next, true).unwrap();
    let report = export(&dir.path().join("out.obj"), &scene, ExportFormat::Obj).unwrap();
    let said = report.notes.join(" ");
    assert!(said.contains("average colour: "), "{said}");
}

/// Vertex colours a script puts on points go out like an import's corner
/// colours; points without one are white.
#[test]
fn point_colours_reach_a_glb() {
    let (dir, mut scene) = painted();
    let red = glam::DVec4::new(1., 0., 0., 1.);
    let item = scene.items.iter_mut().find(|i| i.is_mesh()).unwrap();
    let id = item.id;
    let map = std::collections::BTreeMap::from([(0u32, red)]);
    item.mesh
        .attributes
        .point_colors
        .insert("Paint".into(), map);
    let path = dir.path().join("out.glb");
    export(&path, &scene, ExportFormat::Glb).unwrap();
    let read = import(&path).unwrap().scene;
    assert!(scene.item(id).is_some());
    let mesh = &read.items.iter().find(|i| i.is_mesh()).unwrap().mesh;
    let rows = &mesh.attributes.corner_colors["Color"];
    let all: Vec<_> = rows.iter().flatten().flatten().collect();
    assert_eq!(all.iter().filter(|c| c.distance(red) < 1e-2).count(), 1);
    let white = |c: &&&glam::DVec4| c.distance(glam::DVec4::ONE) < 1e-2;
    assert_eq!(all.iter().filter(white).count(), 5);
}

/// A pattern sits differently on each part; the file has one average
/// colour for them all, so one material.
#[test]
fn a_pattern_on_two_parts_is_one_glb_material() {
    let (dir, mut scene) = painted();
    let mut next = scene.next_id;
    let red = (scene.shader_tree.nodes.iter())
        .find(|n| matches!(n.kind, NodeKind::Material(_)) && n.parent.is_some())
        .unwrap()
        .id;
    let noise = crate::shader_tree::NewLayer::Procedural(crate::procedural::ProceduralKind::Noise);
    scene.shader_tree.add(noise, Some(red)).unwrap();
    scene.give_layers_locators(&mut next, true).unwrap();
    let part = scene.items.iter().find(|i| i.is_mesh()).unwrap().clone();
    for x in [3., 6.] {
        let mut copy = part.clone();
        copy.id = next;
        next += 1;
        copy.transform.translation.x = x;
        scene.items.push(copy);
    }
    let path = dir.path().join("out.gltf");
    export(&path, &scene, ExportFormat::Gltf).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    let names: Vec<&str> = (json["materials"].as_array().unwrap().iter())
        .map(|m| m["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Red", "Blue"]);
}

#[test]
fn a_second_uv_map_is_noted_in_an_obj() {
    let (dir, mut scene) = painted();
    let item = scene.items.iter_mut().find(|i| i.is_mesh()).unwrap();
    let rows = vec![vec![Some(glam::DVec2::ZERO); 3]; 2];
    for name in ["Texture", "Second"] {
        item.mesh.uv_maps.insert(name.into(), rows.clone());
    }
    let report = export(&dir.path().join("out.obj"), &scene, ExportFormat::Obj).unwrap();
    assert_eq!(
        report.notes,
        ["OBJ holds one UV map per mesh; only the first is written for: Body"]
    );
}
