//! A graph's view is kept from one set of looks to the next, and only
//! while it still holds.
use super::*;
use operandi_core::Scene;
use operandi_core::node_graph::{GraphMaterial, MaterialXGraph, StoredGraph};
use operandi_core::shader_eval::{Ch, Surface};
use operandi_core::shader_tree::NodeKind;

fn text(colour: &str) -> String {
    format!(
        "<?xml version=\"1.0\"?>\n<materialx version=\"1.39\">\n  <open_pbr_surface name=\"surface\" type=\"surfaceshader\">\n    <input name=\"base_color\" type=\"color3\" value=\"{colour}\" />\n  </open_pbr_surface>\n  <surfacematerial name=\"M\" type=\"material\">\n    <input name=\"surfaceshader\" type=\"surfaceshader\" nodename=\"surface\" />\n  </surfacematerial>\n</materialx>\n"
    )
}

fn stored(colour: &str) -> StoredGraph {
    StoredGraph {
        id: 1,
        material: GraphMaterial {
            name: "M".into(),
            output: "Material Output".into(),
            nodes: Vec::new(),
            links: Vec::new(),
            exposed: Vec::new(),
            groups_used: Vec::new(),
            extra: Default::default(),
        },
        groups: Vec::new(),
        source: Default::default(),
        licence: Default::default(),
        materialx: Some(MaterialXGraph::new(
            "M",
            std::path::Path::new(""),
            text(colour),
        )),
    }
}

/// A graph drawn per pixel: the base colour is the world position times
/// `value`.
fn by_position(value: f64) -> MaterialXGraph {
    let nodes = format!(
        "  <position name=\"p\" type=\"vector3\">\n    <input name=\"space\" type=\"string\" value=\"world\" />\n  </position>\n  <multiply name=\"scaled\" type=\"vector3\">\n    <input name=\"in1\" type=\"vector3\" nodename=\"p\" />\n    <input name=\"in2\" type=\"vector3\" value=\"{value}, {value}, {value}\" />\n  </multiply>\n  <convert name=\"c\" type=\"color3\">\n    <input name=\"in\" type=\"vector3\" nodename=\"scaled\" />\n  </convert>\n  <open_pbr_surface"
    );
    let text = text("0.1, 0.2, 0.3")
        .replace("  <open_pbr_surface", &nodes)
        .replace("value=\"0.1, 0.2, 0.3\"", "nodename=\"c\"");
    MaterialXGraph::new("M", std::path::Path::new(""), text)
}

/// Materials "A" and "B", a graph each.
fn two_graphs() -> Scene {
    let mut scene = Scene::default();
    scene
        .put_node_graph_for_tag("A", stored("0.1, 0.2, 0.3"))
        .unwrap();
    scene
        .put_node_graph_for_tag("B", stored("0.4, 0.5, 0.6"))
        .unwrap();
    scene
}

fn recolour(scene: &mut Scene, which: usize, colour: &str) {
    scene.shader_tree.node_graphs.graphs[which].materialx = stored(colour).materialx;
}

fn surface(looks: &MaterialLooks, tag: &str) -> Surface {
    looks.surface(0, tag, None, 0).unwrap()
}

/// The views these looks worked out or took over, by graph id.
fn views(looks: &MaterialLooks) -> Vec<(String, Arc<View>)> {
    let kept = looks.graph_views.lock();
    let mut all: Vec<_> = kept
        .views
        .iter()
        .flat_map(|(k, v)| v.iter().map(|v| (k.clone(), v.clone())))
        .collect();
    all.sort_by(|a, b| a.0.cmp(&b.0));
    all
}

fn carried(scene: &Scene, old: &MaterialLooks) -> MaterialLooks {
    let mut looks = MaterialLooks::of(scene);
    looks.carry_graph_views(old);
    looks
}

#[test]
fn only_the_edited_graph_is_worked_out_again() {
    let mut scene = two_graphs();
    let old = MaterialLooks::of(&scene);
    for tag in ["A", "B"] {
        surface(&old, tag);
    }
    recolour(&mut scene, 0, "0.9, 0.2, 0.3");
    let new = carried(&scene, &old);
    let fresh = MaterialLooks::of(&scene);
    for tag in ["A", "B"] {
        assert_eq!(surface(&new, tag), surface(&fresh, tag));
    }
    assert_ne!(surface(&new, "A"), surface(&old, "A"));
    let same = |tag| new.same_fold(&old, |looks| looks.tree.as_ref(), (0, tag, None));
    assert!(!same("A"));
    assert!(same("B"));
    let (was, now) = (views(&old), views(&new));
    assert_eq!((was.len(), now.len()), (2, 2));
    assert!(!Arc::ptr_eq(&was[0].1, &now[0].1));
    assert!(Arc::ptr_eq(&was[1].1, &now[1].1));
}

#[test]
fn a_view_is_not_used_for_a_mesh_with_other_bounds() {
    let mut scene = two_graphs();
    scene.shader_tree.node_graphs.graphs[0].materialx = Some(by_position(0.5));
    let mut looks = MaterialLooks::of(&scene);
    let moved = operandi_core::graph_view::GraphSpace {
        to_world: [2., 0., 0., 5., 0., 1., 0., 0., 0., 0., 1., 0.],
        ..Default::default()
    };
    looks.graph_spaces.insert(7, moved);
    let here = looks.surface(0, "A", None, 0).unwrap();
    let there = looks.surface(7, "A", None, 0).unwrap();
    assert_ne!(here.get(Ch::DiffuseColor), there.get(Ch::DiffuseColor));
    assert_eq!(views(&looks).len(), 2);
}

#[test]
fn views_nothing_draws_are_let_go() {
    let mut scene = two_graphs();
    let mut looks = MaterialLooks::of(&scene);
    for step in 0..5 {
        for tag in ["A", "B"] {
            surface(&looks, tag);
        }
        recolour(&mut scene, 0, &format!("0.{step}, 0.2, 0.3"));
        looks = carried(&scene, &looks);
        assert_eq!(looks.graph_views.lock().before.len(), 2);
        let held: usize = looks.graph_views.lock().before.values().map(Vec::len).sum();
        assert_eq!(held, 2);
    }
}

/// A box wearing `tag`.
fn add_box(scene: &mut Scene, tag: &str) {
    let mut mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap();
    for face in mesh.faces.iter_mut() {
        face.material = tag.into();
    }
    scene.new_mesh().unwrap();
    scene.items.last_mut().unwrap().mesh = mesh.into();
}

/// The scene's meshes, as the 3D view gets them after an edit.
fn draw(resident: &mut Resident, scene: &Scene) -> Vec<Arc<ItemGeometry>> {
    resident.set_materials(MaterialLooks::of(scene));
    let settings = SmoothingSettings::default();
    let meshes = scene.items.iter().filter(|i| i.is_mesh());
    meshes
        .map(|i| resident.item(i, DMat4::IDENTITY, None, None, &settings).0)
        .collect()
}

/// Dragging a number in one graph rebuilds the mesh wearing it and no
/// other, and both draw what a scene opened that way draws.
#[test]
fn a_drag_in_one_graph_keeps_the_meshes_wearing_others() {
    let mut scene = two_graphs();
    for (which, tag) in ["A", "B"].into_iter().enumerate() {
        scene.shader_tree.node_graphs.graphs[which].materialx = Some(by_position(0.5));
        add_box(&mut scene, tag);
    }
    let mut resident = Resident::default();
    let before = draw(&mut resident, &scene);
    let built = resident.builds();
    let steps = 5;
    let mut last = before.clone();
    for step in 1..=steps {
        let value = 0.5 + 0.05 * f64::from(step);
        scene.shader_tree.node_graphs.graphs[0].materialx = Some(by_position(value));
        last = draw(&mut resident, &scene);
        assert!(Arc::ptr_eq(&before[1], &last[1]), "B was built again");
    }
    assert_eq!(resident.builds(), built + steps as u64);
    let mut fresh = Resident::default();
    let opened = draw(&mut fresh, &scene);
    // The generated function, and the first of the numbers it reads.
    let row = |resident: &mut Resident, g: &ItemGeometry| {
        let m = resident.gpu_materials().unwrap();
        let [code, first, _, _] = m.instances[g.fill[0].program as usize];
        assert_ne!(code, 0, "drawn per pixel");
        (m, first as usize)
    };
    // Both graphs run one function, so they read equally many numbers. The
    // fresh scene's last mesh has them at the end of the table.
    let (table, first) = row(&mut fresh, &opened[1]);
    let count = table.params.len() - first;
    let mut numbers = Vec::new();
    for (kept, opened) in last.iter().zip(&opened) {
        let (kept, k) = row(&mut resident, kept);
        let (opened, o) = row(&mut fresh, opened);
        assert_eq!(kept.source, opened.source);
        assert_eq!(kept.params[k..k + count], opened.params[o..o + count]);
        numbers.push(kept.params[k..k + count].to_vec());
    }
    assert_ne!(numbers[0], numbers[1]);
}

#[test]
fn only_numbers_and_colours_count_as_values() {
    let section = |graph: MaterialXGraph| {
        let mut scene = two_graphs();
        scene.shader_tree.node_graphs.graphs[0].materialx = Some(graph);
        scene.shader_tree.node_graphs.clone()
    };
    let plain = |colour| stored(colour).materialx.unwrap();
    let was = section(by_position(0.5));
    assert!(only_values_differ(&section(by_position(0.7)), &was));
    assert!(!only_values_differ(&section(plain("0.1, 0.2, 0.3")), &was));
    let picture = |file: &str| {
        let nodes = format!(
            "  <image name=\"i\" type=\"color3\">\n    <input name=\"file\" type=\"filename\" value=\"{file}\" />\n  </image>\n  <open_pbr_surface"
        );
        let text = text("0.1, 0.2, 0.3")
            .replace("  <open_pbr_surface", &nodes)
            .replace("value=\"0.1, 0.2, 0.3\"", "nodename=\"i\"");
        section(MaterialXGraph::new("M", std::path::Path::new(""), text))
    };
    assert!(only_values_differ(&picture("a.png"), &picture("a.png")));
    assert!(!only_values_differ(&picture("a.png"), &picture("b.png")));
}

/// Half of a graph over another one: dragging a number in the lower one
/// shows, and a mesh wearing neither is kept.
#[test]
fn a_drag_in_a_graph_under_another_rebuilds_its_mesh() {
    let mut scene = two_graphs();
    let tree = &mut scene.shader_tree;
    let lower = &tree.node_graphs.graphs[0];
    let is_lower =
        |k: &NodeKind| matches!(k, NodeKind::NodeMaterial(m) if m.graph == Some(lower.id));
    let below = tree.nodes.iter().find(|n| is_lower(&n.kind)).unwrap().id;
    let upper = tree
        .import_node_graphs(vec![stored("0.7, 0.8, 0.9")], Some(below))
        .unwrap()[0];
    let mut layer = tree.get(upper).unwrap().clone();
    layer.layer.opacity = 0.5;
    tree.replace(layer).unwrap();
    tree.node_graphs.graphs[0].materialx = Some(by_position(0.5));
    for tag in ["A", "B"] {
        add_box(&mut scene, tag);
    }

    let old = MaterialLooks::of(&scene);
    let was = ["A", "B"].map(|tag| surface(&old, tag));
    let mut resident = Resident::default();
    let before = draw(&mut resident, &scene);
    let built = resident.builds();

    scene.shader_tree.node_graphs.graphs[0].materialx = Some(by_position(0.7));
    let new = carried(&scene, &old);
    assert_ne!(surface(&new, "A"), was[0]);
    assert_eq!(surface(&new, "A"), surface(&MaterialLooks::of(&scene), "A"));
    let same = |tag| new.same_fold(&old, |looks| looks.tree.as_ref(), (0, tag, None));
    assert!(!same("A"));
    assert!(same("B"));

    let after = draw(&mut resident, &scene);
    assert!(!Arc::ptr_eq(&before[0], &after[0]), "A shows the edit");
    assert!(Arc::ptr_eq(&before[1], &after[1]), "B was built again");
    assert_eq!(resident.builds(), built + 1);
}
