//! Tests for the shader tree.
use super::*;

#[test]
fn shader_tree_node_count_boundary() {
    assert_eq!(MAX_SHADER_TREE_NODES, 1_000_000);
    assert!(check_node_count(MAX_SHADER_TREE_NODES - 1).is_ok());
    assert!(check_node_count(MAX_SHADER_TREE_NODES).is_ok());
    assert_eq!(
        check_node_count(MAX_SHADER_TREE_NODES + 1).unwrap_err(),
        "A Shader Tree can have at most 1000000 nodes"
    );
}

fn names(tree: &ShaderTree) -> Vec<(String, usize)> {
    tree.rows(&|_| false)
        .into_iter()
        .map(|(n, d)| (n.name.clone(), d))
        .collect()
}

#[test]
fn default_tree_matches_the_new_scene() {
    let tree = ShaderTree::default();
    tree.validate().unwrap();
    let rows: Vec<_> = tree
        .rows(&|_| false)
        .into_iter()
        .map(|(n, _)| {
            (
                n.name.as_str(),
                tree.effect_label(n),
                n.layer.opacity,
                n.layer.enable,
                n.blend_label(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        vec![
            ("Alpha Output", "Alpha".to_string(), 1., true, ""),
            ("Final Color Output", "Final Color".into(), 1., true, ""),
            ("Base Shader", "Full Shading".into(), 1., true, ""),
            ("Base Material", "(all)".into(), 1., true, ""),
        ]
    );
}

#[test]
fn add_layer_lands_below_the_base_shader_or_inside_the_group() {
    let mut tree = ShaderTree::default();
    let group = tree.add(NewLayer::Group, None).unwrap();
    let constant = tree.add(NewLayer::Constant, Some(group)).unwrap();
    // Q-2: a layer inside a group puts the next one at that group's top.
    let image = tree.add(NewLayer::ImageMap, Some(constant)).unwrap();
    let output = tree
        .add(NewLayer::RenderOutput(OutputEffect::Alpha), Some(group))
        .unwrap();
    assert_eq!(
        names(&tree),
        vec![
            ("Alpha Output (2)".into(), 0),
            ("Alpha Output".into(), 0),
            ("Final Color Output".into(), 0),
            ("Base Shader".into(), 0),
            ("Group".into(), 0),
            ("Image Map".into(), 1),
            ("Constant".into(), 1),
            ("Base Material".into(), 0),
        ]
    );
    assert_eq!(tree.get(output).unwrap().parent, None);
    assert_eq!(tree.get(image).unwrap().parent, Some(group));
    let NodeKind::Texture(t) = &tree.get(image).unwrap().kind else {
        panic!()
    };
    assert_eq!(t.effect, TextureEffect::DiffuseColor);
    // The editor gives it a locator; the bare tree leaves none.
    assert_eq!(t.locator, None);
    tree.validate().unwrap();
}

#[test]
fn add_layer_starting_values_and_places() {
    // G-20, nothing selected.
    let mut tree = ShaderTree::default();
    let constant = tree.add(NewLayer::Constant, None).unwrap();
    let group = tree.add(NewLayer::Group, None).unwrap();
    let material = tree.add(NewLayer::Material, None).unwrap();
    let image = tree.add(NewLayer::ImageMap, None).unwrap();
    let shader = tree.add(NewLayer::Shader, None).unwrap();
    let NodeKind::Texture(t) = &tree.get(constant).unwrap().kind else {
        panic!()
    };
    assert_eq!(
        t.source,
        TextureSource::Constant {
            color: [0.; 3],
            value: 1.
        }
    );
    assert_eq!(t.effect, TextureEffect::DiffuseColor);
    let NodeKind::Texture(t) = &tree.get(image).unwrap().kind else {
        panic!()
    };
    assert_eq!(t.effect, TextureEffect::DiffuseColor);
    assert!(matches!(&tree.get(group).unwrap().kind, NodeKind::Group(g) if g.scope == Scope::All));
    let NodeKind::Material(m) = &tree.get(material).unwrap().kind else {
        panic!()
    };
    assert_eq!((m.bump_amplitude, m.displacement_distance), (0., 0.));
    assert_eq!(
        **m,
        MaterialChannels {
            bump_amplitude: 0.,
            displacement_distance: 0.,
            ..Default::default()
        }
    );
    // The Shader goes to the very top, above both outputs; the others
    // directly below the Base Shader (newest first).
    let top: Vec<NodeId> = tree.children(None).map(|n| n.id).collect();
    assert_eq!(
        top,
        vec![shader, 1, 2, 3, image, material, group, constant, 4]
    );
    // With a group selected the Shader still lands in it (Q-2 unchanged).
    let inner = tree.add(NewLayer::Shader, Some(group)).unwrap();
    assert_eq!(tree.get(inner).unwrap().parent, Some(group));
}

#[test]
fn move_reorders_parents_and_refuses_loops() {
    let mut tree = ShaderTree::default();
    let outer = tree.add(NewLayer::Group, None).unwrap();
    let inner = tree.add(NewLayer::Folder, Some(outer)).unwrap();
    // Into itself or its own child: refused, tree unchanged.
    let before = tree.clone();
    assert!(
        tree.move_to(
            &[outer],
            Drop {
                parent: Some(inner),
                index: 0
            }
        )
        .is_err()
    );
    assert!(
        tree.move_to(
            &[outer],
            Drop {
                parent: Some(3),
                index: 0
            }
        )
        .is_err()
    );
    assert_eq!(tree, before);
    // Base Material into the folder; then the outer group (with its
    // contents) to the bottom of Render.
    tree.move_to(
        &[4],
        Drop {
            parent: Some(inner),
            index: 0,
        },
    )
    .unwrap();
    tree.move_to(
        &[outer],
        Drop {
            parent: None,
            index: 99,
        },
    )
    .unwrap();
    assert_eq!(
        names(&tree),
        vec![
            ("Alpha Output".into(), 0),
            ("Final Color Output".into(), 0),
            ("Base Shader".into(), 0),
            ("Group".into(), 0),
            ("Folder".into(), 1),
            ("Base Material".into(), 2),
        ]
    );
    // Two rows keep their order; Alpha Output moves below Base Shader.
    // "Below Base Shader" is index 3 counted before the move.
    tree.move_to(
        &[2, 1],
        Drop {
            parent: None,
            index: 3,
        },
    )
    .unwrap();
    assert_eq!(
        names(&tree)[..3],
        [
            ("Base Shader".into(), 0),
            ("Alpha Output".into(), 0),
            ("Final Color Output".into(), 0),
        ]
    );
    tree.validate().unwrap();
}

#[test]
fn remove_takes_contents_and_replace_keeps_type() {
    let mut tree = ShaderTree::default();
    let group = tree.add(NewLayer::Group, None).unwrap();
    tree.add(NewLayer::Material, Some(group)).unwrap();
    tree.remove(&[group]).unwrap();
    assert!(tree.is_default());
    let mut shader = tree.get(3).unwrap().clone();
    shader.layer.opacity = 1.5;
    assert!(tree.replace(shader.clone()).is_err());
    shader.layer.opacity = 0.5;
    shader.layer.blend = BlendMode::Multiply;
    tree.replace(shader.clone()).unwrap();
    assert_eq!(tree.get(3).unwrap().blend_label(), "Multiply");
    shader.kind = NodeKind::Folder;
    assert!(tree.replace(shader).is_err());
}

#[test]
fn materials_map_into_groups() {
    let mut scene = crate::Scene::default();
    let red = crate::Material {
        color: [1., 0., 0.],
        ..Default::default()
    };
    scene.materials.insert("Red".into(), red.clone());
    scene.materials.insert(
        "Default".into(),
        crate::Material {
            specular: 0.5,
            ..Default::default()
        },
    );
    scene.map_materials_into_default_tree().unwrap();
    let tree = &scene.shader_tree;
    assert_eq!(
        names(tree),
        vec![
            ("Alpha Output".into(), 0),
            ("Final Color Output".into(), 0),
            ("Base Shader".into(), 0),
            ("Red".into(), 0),
            ("Red Material".into(), 1),
            ("Base Material".into(), 0),
        ]
    );
    let m = tree.get(tree.material_for_tag("Red").unwrap()).unwrap();
    assert_eq!(tree.effect_label(m), "Red");
    let NodeKind::Material(m) = &m.kind else {
        panic!()
    };
    assert_eq!(m.diffuse_color, [1., 0., 0.]);
    let NodeKind::Material(base) = &tree.get(4).unwrap().kind else {
        panic!()
    };
    assert_eq!(base.specular_amount, 0.5);
    // A saved tree is never rebuilt.
    let saved = scene.shader_tree.clone();
    scene.materials.insert("Blue".into(), red);
    scene.map_materials_into_default_tree().unwrap();
    assert_eq!(scene.shader_tree, saved);
}

#[test]
fn material_group_uses_the_mask_through_folders_not_the_layer_name() {
    let mut tree = ShaderTree::default();
    let layer = tree
        .ensure_material("Bottle", &crate::Material::default())
        .unwrap();
    let group = tree.get(layer).unwrap().parent.unwrap();
    let folder = tree.add(NewLayer::Folder, Some(group)).unwrap();
    let node = |id| tree.nodes.iter().position(|n| n.id == id).unwrap();
    let m = node(layer);
    let g = node(group);
    let f = node(folder);
    tree.nodes[m].name = "Finish".into();
    tree.nodes[m].parent = Some(folder);
    tree.nodes[f].parent = Some(group);
    assert_eq!(
        tree.material_group_for_layer(layer),
        Some((group, Some("Bottle")))
    );
    assert_eq!(tree.material_group_for_layer(folder), None);
    tree.nodes[g].layer.invert = true;
    assert_eq!(tree.material_group_for_layer(layer), Some((group, None)));
    tree.nodes[g].layer.invert = false;
    let NodeKind::Group(mask) = &mut tree.nodes[g].kind else {
        unreachable!()
    };
    mask.tag_type = TagType::Part;
    assert_eq!(tree.material_group_for_layer(layer), Some((group, None)));
    tree.nodes[f].parent = Some(folder);
    assert_eq!(tree.material_group_for_layer(layer), None);
}
