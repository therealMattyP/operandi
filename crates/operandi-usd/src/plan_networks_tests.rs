//! Pictures baked for a USD export's materials.
use crate::materialx_out::NetValue;
use crate::plan::{Plan, plan};
use operandi_core::mesh::Face;
use operandi_core::procedural::{Procedural, ProceduralKind};
use operandi_core::shader_tree::{
    Layer, NewLayer, Node, NodeKind, ShaderTree, TagMask, TagType, TextureEffect, TextureLayer,
    TextureSource,
};
use operandi_core::{Mesh, Scene};

/// Two squares with UVs, one near over the other, with a `source` layer on the
/// Roughness of the material they share.
fn squares(source: TextureSource) -> Scene {
    let mut scene = Scene::default();
    scene.items.clear();
    for z in [0., 0.1] {
        scene.new_mesh().unwrap();
        let corners = [(0., 0.), (1., 0.), (1., 1.), (0., 1.)];
        let mut mesh = Mesh::default();
        mesh.vertices
            .extend(corners.map(|(u, v)| glam::DVec3::new(u, v, z)));
        mesh.faces.push(Face {
            vertices: vec![0, 1, 2, 3],
            uv: None,
            material: operandi_core::material::DEFAULT_MATERIAL.into(),
            smooth: false,
            part: None,
            material_label: None,
        });
        let row = corners.map(|(u, v)| Some(glam::DVec2::new(u, v)));
        let map = mesh.uv_maps.entry("Texture".into()).or_default();
        map.push(row.to_vec());
        scene.items.last_mut().unwrap().mesh = mesh.into();
    }
    add_layer(&mut scene.shader_tree, source);
    scene
}

/// `source` on the Roughness of a new Material Group for everything.
fn add_layer(tree: &mut ShaderTree, source: TextureSource) {
    let group = tree.add(NewLayer::Group, None).unwrap();
    let mut node = tree.get(group).unwrap().clone();
    if let NodeKind::Group(g) = &mut node.kind {
        g.tag_type = TagType::Material;
        g.tag = TagMask::Name(operandi_core::material::DEFAULT_MATERIAL.into());
    }
    tree.replace(node).unwrap();
    let id = tree.next_id;
    tree.next_id += 1;
    tree.nodes.push(Node {
        extras: Default::default(),
        id,
        parent: Some(group),
        name: "Layer".into(),
        layer: Layer::default(),
        kind: NodeKind::Texture(TextureLayer {
            source,
            effect: TextureEffect::Roughness,
            locator: None,
            legacy_projection: None,
            legacy_axis: None,
            ignore_scale_group: false,
            node_input: None,
        }),
    });
    tree.validate().unwrap();
}

/// The baked pictures material `m` reads.
fn pictures(plan: &Plan, m: usize) -> Vec<u64> {
    let network = plan.materials[m].mtlx.as_ref().expect("a network");
    let mut ids: Vec<u64> = network
        .inputs()
        .filter_map(|i| match i.value {
            NetValue::Image(id) => Some(id),
            _ => None,
        })
        .collect();
    ids.dedup();
    assert!(ids.iter().all(|id| plan.baked.iter().any(|b| b.id == *id)));
    ids
}

#[test]
fn occlusion_goes_out_as_a_picture_for_each_item() {
    let scene = squares(TextureSource::Occlusion(Box::default()));
    let plan = plan(&scene, &Default::default()).unwrap();
    assert_eq!(plan.materials.len(), 2, "{:?}", plan.notes);
    let [a, b] = [0, 1].map(|m| pictures(&plan, m));
    assert_eq!((a.len(), b.len()), (1, 1), "{:?}", plan.notes);
    assert_ne!(a, b);
    assert_eq!(plan.baked.len(), 2);
}

#[test]
fn a_gabor_pattern_is_one_picture_for_all() {
    let gabor = Procedural::new(ProceduralKind::GaborNoise);
    let scene = squares(TextureSource::Procedural(Box::new(gabor)));
    let plan = plan(&scene, &Default::default()).unwrap();
    assert_eq!(plan.materials.len(), 1);
    assert_eq!(pictures(&plan, 0).len(), 1, "{:?}", plan.notes);
}
