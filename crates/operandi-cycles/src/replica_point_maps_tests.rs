//! A Replicator's copy shades by its own point's vertex maps
//! (`operandi_core::replica_point_maps`, PHYS-Q74): a prototype whose
//! material reads weight map `heat` renders each copy at its point's
//! `heat`, and a point without it at the prototype's own value.
use super::*;
use operandi_core::evaluate::Purpose;
use operandi_core::item_list::AddItemKind;
use operandi_core::mesh::Mesh;
use operandi_core::replicator::{self, Replicator};
use operandi_core::shader_tree::{
    Layer, Node, TextureEffect, TextureLayer, TextureSource, TwoZone,
};
use operandi_core::vertex_map_texture::{VertexMapKind, VertexMapRef};
use operandi_core::{Command, Editor, TypedMap};

/// Three points at x = -3, 0 and 3 with `heat` 0.2, 1.7 and none, a
/// glowing box whose Luminous Color reads weight map `heat`, and an
/// Instancer copying the box onto the points.
fn scene() -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let cloud = e.scene.active().unwrap().id;
    let mut points = Mesh {
        vertices: vec![
            DVec3::new(-3., 0., 0.),
            DVec3::new(0., 0., 0.),
            DVec3::new(3., 0., 0.),
        ],
        ..Default::default()
    };
    points.attributes.typed_maps.insert(
        "heat".into(),
        TypedMap {
            kind: "weight1".into(),
            dimension: 1,
            zero_default: false,
            points: [(0, vec![0.2]), (1, vec![1.7])].into_iter().collect(),
            corners: Vec::new(),
        },
    );
    e.scene.item_mut(cloud).unwrap().mesh = points.into();
    e.dispatch(Command::NewMesh).unwrap();
    let proto = e.scene.active().unwrap().id;
    e.scene.item_mut(proto).unwrap().mesh =
        Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap().into();
    let tree = &mut e.scene.shader_tree;
    let id = tree.next_id;
    tree.next_id += 1;
    tree.nodes.insert(
        3,
        Node {
            extras: Default::default(),
            id,
            parent: None,
            name: "Layer".into(),
            layer: Layer::default(),
            kind: NodeKind::Texture(TextureLayer {
                source: TextureSource::VertexMap {
                    map: Some(VertexMapRef {
                        name: "heat".into(),
                        kind: VertexMapKind::Weight,
                    }),
                    zones: TwoZone::default(),
                },
                effect: TextureEffect::LuminousColor,
                locator: None,
                legacy_projection: None,
                legacy_axis: None,
                ignore_scale_group: false,
                node_input: None,
            }),
        },
    );
    tree.validate().unwrap();
    e.dispatch(Command::AddItem(AddItemKind::Replicator))
        .unwrap();
    let rep = e.scene.selection.item.unwrap();
    e.dispatch(Command::SetReplicator {
        item: rep,
        settings: Box::new(Replicator {
            point_source: cloud,
            prototype: proto,
            ..Default::default()
        }),
    })
    .unwrap();
    e
}

#[test]
fn each_copy_carries_its_points_weight() {
    let e = scene();
    let meshes = scene_meshes(&e.evaluated(Purpose::Final)).unwrap();
    let mut copies: Vec<(f32, Buffer<[f32; 4]>)> = (meshes.iter())
        .filter(|m| replicator::copy_replicator(m.item_id).is_some())
        .map(|m| (m.transform.map_or(0., |t| t[3]), m.attributes.clone()))
        .collect();
    copies.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(copies.len(), 3);
    for ((x, attributes), want) in copies.iter().zip([0.2f32, 1.0, 0.0]) {
        assert!(!attributes.is_empty(), "copy at {x} reads heat");
        for a in attributes {
            assert!(
                (a[0] - want).abs() < 1e-6,
                "copy at {x}: {a:?}, want {want}"
            );
        }
    }
}

/// Only the values a copy's own point gives it are its own: the rest of its
/// geometry is the first copy's.
#[test]
fn copies_with_values_of_their_own_share_the_rest() {
    let meshes = scene_meshes(&scene().evaluated(Purpose::Final)).unwrap();
    let copies: Vec<_> = (meshes.iter())
        .filter(|m| replicator::copy_replicator(m.item_id).is_some())
        .collect();
    let (first, others) = copies.split_first().unwrap();
    assert_eq!(others.len(), 2);
    for m in others {
        assert_eq!(m.positions.addr(), first.positions.addr());
        assert_eq!(m.triangles.addr(), first.triangles.addr());
        assert_eq!(m.normals.addr(), first.normals.addr());
        assert_ne!(m.attributes, first.attributes);
    }
}
