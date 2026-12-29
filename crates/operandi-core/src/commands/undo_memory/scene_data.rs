//! The undo charge for a scene's own data: animation, the shader tree,
//! materials and the image list. An imported motion-capture take is
//! gigabytes over a long history when nothing counts it, though its meshes
//! never change.
//!
//! Copies share this data like they share meshes (`Scene::animation` and
//! its neighbours are `Shared`), so a step pays for an allocation the first
//! time the walk meets it. The shader tree's layers are shared one by one,
//! so a step that edited one layer pays for the list and that layer. Inside
//! the animation each channel's keys are shared too: a step that keyed one
//! channel pays for the channel table and that channel's keys, not for every
//! key in the scene.
use super::{btree_bytes, named};
use crate::anim_curve::{Curve, Key};
use crate::animation::Animation;
use crate::backdrop::SceneImage;
use crate::node_graph::{GraphGroup, GraphLink, GraphNode, GroupSocket, SocketRef, StoredGraph};
use crate::node_view::GroupNodes;
use crate::shader_tree::{Node, NodeKind, ShaderTree, TagMask, TextureSource};
use crate::shared::WeakShared;
use crate::{Material, Scene, Shared};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::mem::{size_of, size_of_val};
use std::sync::Mutex;

/// One shader tree's heap bytes without its layers, remembered per
/// allocation.
struct TreeBytes(usize);
/// The bytes of the layers a shader tree doesn't share with the tree it was
/// last held against (as `KeysNotIn`).
struct LayersNotIn(Mutex<Option<(WeakShared<ShaderTree>, usize)>>);
/// One material list's heap bytes, remembered per allocation.
struct MaterialBytes(usize);
/// One image list's heap bytes, remembered per allocation.
struct ImageBytes(usize);
/// One animation's heap bytes without its keys, remembered per allocation.
struct ChannelTableBytes(usize);
/// The bytes of the keys an animation doesn't share with the animation it
/// was last held against. A long history is walked after every command, and
/// its steps stay neighbours, so one answer each is enough.
struct KeysNotIn(Mutex<Option<(WeakShared<Animation>, usize)>>);

/// The bytes of `scene`'s own data not in `counted` yet. `newer` is the
/// scene walked just before, which is charged for what both hold.
pub(super) fn add(counted: &mut HashSet<usize>, scene: &Scene, newer: &Scene) -> usize {
    let mut bytes = 0;
    if counted.insert(scene.animation.addr()) {
        bytes +=
            channel_table_bytes(&scene.animation) + keys_not_in(&scene.animation, &newer.animation);
    }
    if counted.insert(scene.shader_tree.addr()) {
        bytes += scene.shader_tree.derived(|t| TreeBytes(tree_bytes(t))).0
            + layers_not_in(&scene.shader_tree, &newer.shader_tree);
        let graphs = &scene.shader_tree.node_graphs.graphs;
        for text in graphs.iter().filter_map(|g| g.materialx.as_ref()) {
            if counted.insert(text.addr()) {
                bytes += text.held_bytes();
            }
        }
    }
    if counted.insert(scene.materials.addr()) {
        bytes += scene
            .materials
            .derived(|m| MaterialBytes(named(m, |_: &Material| 0)))
            .0;
    }
    if counted.insert(scene.images.addr()) {
        bytes += scene.images.derived(|i| ImageBytes(image_bytes(i))).0;
    }
    bytes
}

/// Notes what the current scene holds, which no step is charged for.
pub(super) fn count_root(counted: &mut HashSet<usize>, scene: &Scene) {
    counted.extend([
        scene.animation.addr(),
        scene.shader_tree.addr(),
        scene.materials.addr(),
        scene.images.addr(),
    ]);
}

// ------------------------------------------------------------ animation

/// The keys of `older` that `newer` holds no handle to.
fn keys_not_in(older: &Shared<Animation>, newer: &Shared<Animation>) -> usize {
    if Shared::same(older, newer) {
        return 0;
    }
    let memo = older.derived(|_| KeysNotIn(Mutex::new(None)));
    let mut memo = memo.0.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((against, bytes)) = &*memo
        && against.is(newer)
    {
        return *bytes;
    }
    let own_keys = |curve: &Curve, other: Option<&Curve>| {
        if other.is_some_and(|o| Shared::same(&o.keys, &curve.keys)) {
            0
        } else {
            size_of::<Vec<Key>>() + curve.keys.capacity() * size_of::<Key>()
        }
    };
    let channels: usize = older
        .channels
        .iter()
        .map(|(key, c)| own_keys(&c.curve, newer.channels.get(key).map(|c| &c.curve)))
        .sum();
    let shadows: usize = older
        .shadows
        .iter()
        .map(|(key, curve)| own_keys(curve, newer.shadows.get(key)))
        .sum();
    let held = |actors: &crate::anim::actors::Actors| {
        let curves = actors.curves().map(|c| (c.keys.addr(), c.clone()));
        curves.collect::<HashMap<usize, Curve>>()
    };
    let kept = held(&newer.actors);
    let actions: usize = held(&older.actors)
        .iter()
        .map(|(addr, curve)| own_keys(curve, kept.get(addr)))
        .sum();
    let bytes = channels + shadows + actions;
    *memo = Some((newer.downgrade(), bytes));
    bytes
}

/// Everything in an animation but its keys: a copy of the scene's
/// animation that changed one channel has its own of all this. The rig's
/// pieces are counted by their own size, without the lists inside them.
fn channel_table_bytes(animation: &Shared<Animation>) -> usize {
    animation
        .derived(|a| {
            let rig = &a.rig;
            ChannelTableBytes(
                size_of::<Animation>()
                    + keyed(&a.channels)
                    + keyed(&a.shadows)
                    + keyed(&a.hauls)
                    + btree_bytes::<crate::animation::ChannelKey, ()>(a.locked.len())
                    + a.actors.table_bytes()
                    + list(&a.markers, |m| m.label.capacity())
                    + list(&a.channel_sets, |s| {
                        s.name.capacity() + list(&s.members, |k| k.channel.capacity())
                    })
                    + size_of_val(&rig.pieces[..])
                    + size_of_val(&rig.joint_ik[..])
                    + size_of_val(&rig.ik_tasks[..])
                    + size_of_val(&rig.user[..])
                    + size_of_val(&rig.characters[..])
                    + size_of_val(&rig.workspaces[..])
                    + size_of_val(&rig.node_maps[..])
                    + size_of_val(&rig.graph_ports[..])
                    + size_of_val(&rig.graph_groups[..]),
            )
        })
        .0
}

/// A map by channel: its nodes and the channels' names.
fn keyed<V>(map: &BTreeMap<crate::animation::ChannelKey, V>) -> usize {
    btree_bytes::<crate::animation::ChannelKey, V>(map.len())
        + map.keys().map(|k| k.channel.capacity()).sum::<usize>()
}

/// A list, and `inside` of each entry.
fn list<T>(items: &Vec<T>, inside: impl Fn(&T) -> usize) -> usize {
    items.capacity() * size_of::<T>() + items.iter().map(inside).sum::<usize>()
}

// -------------------------------------------------------------- shading

fn image_bytes(images: &Vec<SceneImage>) -> usize {
    list(images, |i| {
        i.name.capacity() + i.path.capacity() + i.sequence.as_ref().map_or(0, |s| s.held_bytes())
    })
}

/// The layers of `older` that `newer` doesn't share.
fn layers_not_in(older: &Shared<ShaderTree>, newer: &Shared<ShaderTree>) -> usize {
    if Shared::same(older, newer) {
        return 0;
    }
    let memo = older.derived(|_| LayersNotIn(Mutex::new(None)));
    let mut memo = memo.0.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((against, bytes)) = &*memo
        && against.is(newer)
    {
        return *bytes;
    }
    let bytes = older
        .nodes
        .not_in(&newer.nodes)
        .map(|n| size_of::<Node>() + layer_bytes(n))
        .sum();
    *memo = Some((newer.downgrade(), bytes));
    bytes
}

/// Everything in a tree but its layers.
fn tree_bytes(tree: &ShaderTree) -> usize {
    size_of::<ShaderTree>()
        + tree.nodes.table_bytes()
        + btree_bytes::<u64, crate::render_outputs::OutputSettings>(tree.outputs.len())
        + tree
            .outputs
            .values()
            .map(|o| o.filename.capacity() + o.format.capacity())
            .sum::<usize>()
        + list(&tree.node_graphs.graphs, graph_bytes)
        + btree_bytes::<u64, GroupNodes>(tree.node_views.len())
        + tree.node_views.values().map(view_bytes).sum::<usize>()
}

/// What a layer holds outside its own `Node`.
fn layer_bytes(node: &Node) -> usize {
    node.name.capacity()
        + match &node.kind {
            NodeKind::Material(m) => size_of_val(&**m),
            NodeKind::Group(g) => match &g.tag {
                TagMask::Name(name) => name.capacity(),
                TagMask::All | TagMask::None => 0,
            },
            NodeKind::Texture(t) => source_bytes(&t.source),
            NodeKind::NodeMaterial(m) => named(&m.overrides, |v| v.capacity() * size_of::<f64>()),
            NodeKind::RenderOutput(_) | NodeKind::Shader(_) | NodeKind::Folder => 0,
        }
}

fn source_bytes(source: &TextureSource) -> usize {
    match source {
        TextureSource::ImageMap { settings, .. } => size_of_val(&**settings),
        TextureSource::Procedural(p) => size_of_val(&**p),
        TextureSource::Gradient(g) => {
            size_of_val(&**g) + size_of_val(&g.value.keys[..]) + size_of_val(&g.color.keys[..])
        }
        TextureSource::Variation(v) => size_of_val(&**v),
        TextureSource::Process(p) => size_of_val(&**p),
        TextureSource::Occlusion(o) => size_of_val(&**o),
        TextureSource::Constant { .. }
        | TextureSource::VertexMap { .. }
        | TextureSource::StitchHoles(_) => 0,
    }
}

/// A node graph's boxes, wires and values. A MaterialX graph's text is
/// shared between trees, so `add` counts it.
fn graph_bytes(graph: &StoredGraph) -> usize {
    let m = &graph.material;
    m.name.capacity()
        + m.output.capacity()
        + list(&m.nodes, graph_node_bytes)
        + list(&m.links, link_bytes)
        + list(&m.exposed, |e| {
            e.name.capacity() + socket_bytes(&e.to) + json_bytes(&e.default)
        })
        + list(&m.groups_used, String::capacity)
        + named(&m.extra, json_bytes)
        + list(&graph.groups, |g: &GraphGroup| {
            g.name.capacity()
                + list(&g.nodes, graph_node_bytes)
                + list(&g.links, link_bytes)
                + list(&g.inputs, group_socket_bytes)
                + list(&g.outputs, group_socket_bytes)
                + named(&g.extra, json_bytes)
        })
        + json_bytes(&graph.source)
        + json_bytes(&graph.licence)
}

fn graph_node_bytes(node: &GraphNode) -> usize {
    node.name.capacity()
        + node.idname.capacity()
        + named(&node.props, json_bytes)
        + named(&node.inputs, |s| json_bytes(&s.value))
        + named(&node.extra, json_bytes)
        + node
            .image
            .as_ref()
            .map_or(0, |i| i.path.capacity() + i.colorspace.capacity())
}

fn link_bytes(link: &GraphLink) -> usize {
    socket_bytes(&link.from) + socket_bytes(&link.to) + named(&link.extra, json_bytes)
}

fn socket_bytes(socket: &SocketRef) -> usize {
    list(&socket.0, String::capacity)
}

fn group_socket_bytes(socket: &GroupSocket) -> usize {
    socket.name.capacity()
        + socket.identifier.as_ref().map_or(0, String::capacity)
        + json_bytes(&socket.default)
        + named(&socket.extra, json_bytes)
}

fn json_bytes(value: &Value) -> usize {
    match value {
        Value::Null | Value::Bool(_) | Value::Number(_) => 0,
        Value::String(text) => text.capacity(),
        Value::Array(values) => list(values, json_bytes),
        Value::Object(map) => {
            btree_bytes::<String, Value>(map.len())
                + map
                    .iter()
                    .map(|(name, v)| name.capacity() + json_bytes(v))
                    .sum::<usize>()
        }
    }
}

/// A node view's free boxes, wires and places.
fn view_bytes(view: &GroupNodes) -> usize {
    list(&view.free, |n| {
        n.name.capacity() + n.category.capacity() + n.ty.capacity() + size_of_val(&n.inputs[..])
    }) + list(&view.wires, |w| w.from.capacity() + w.output.capacity())
        + named(&view.places, |_| 0)
        + btree_bytes::<String, ()>(view.hidden.len())
        + btree_bytes::<String, ()>(view.removed.len())
}
