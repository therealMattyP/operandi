//! USD export, U6: each material's MaterialX network beside its
//! UsdPreviewSurface. The Material Group's own MaterialX (Operandi's
//! writer, `operandi_core::materialx::export`, open_pbr_surface with image
//! nodes) becomes Shader prims under the Material, wired to
//! `outputs:mtlx:surface`, as Blender and OpenUSD's MaterialX plugin
//! write them. Pictures are the same copied files the Preview Surface
//! reads.
//!
//! Graphs (usd-gaps-3): a MaterialX graph layer's nodegraphs become
//! UsdShade NodeGraph prims with their interface inputs and outputs, a
//! Material Group's free nodes (node editing) all go out with their
//! places, and a Blender Node Material layer goes out as the MaterialX
//! nodes its Cycles nodes map to (`cycles_mtlx`).
use operandi_core::Scene;
use operandi_core::shader_tree::{NodeId, NodeKind, TagMask, TagType};

pub use operandi_core::materialx::network::{
    NetGraph, NetGraphOutput, NetInput, NetNode, NetOutput, NetValue, Network, nodedef,
    scene_pictures, tree_network,
};

/// The top-level Material Group for polygon tag `tag`.
pub fn group_for(scene: &Scene, tag: &str) -> Option<NodeId> {
    let mask = TagMask::Name(tag.to_owned());
    scene
        .shader_tree
        .nodes
        .iter()
        .find(|n| {
            n.parent.is_none()
                && matches!(&n.kind, NodeKind::Group(g) if g.tag_type == TagType::Material && g.tag == mask)
        })
        .map(|n| n.id)
}

/// The network of the Material Group for polygon tag `tag` when the group
/// is shown by a graph layer: a MaterialX graph layer's graph as it is, or
/// a Blender Node Material layer's graph as the MaterialX nodes its nodes
/// map to (with notes on what doesn't map). `None` for any other group;
/// an error says why the graph couldn't be written.
pub fn graph_network(scene: &Scene, tag: &str) -> Result<Option<(Network, Vec<String>)>, String> {
    let Some(group) = group_for(scene, tag) else {
        return Ok(None);
    };
    let found = match crate::materialx_graph_out::group_network(scene, group)? {
        Some(net) => Some((net, Vec::new())),
        None => crate::cycles_mtlx::group_network(scene, group)?,
    };
    Ok(found.map(|(mut net, notes)| {
        scene_pictures(scene, &mut net);
        (net, notes)
    }))
}

/// The MaterialX network of the Material Group for polygon tag `tag`, or
/// `None` when the scene has no group for it: the group's Material and
/// Image Map layers (MX-05), with what that leaves out. An error says why
/// the group couldn't be written.
pub fn network(scene: &Scene, tag: &str) -> Result<Option<(Network, Vec<String>)>, String> {
    let Some(group) = group_for(scene, tag) else {
        return Ok(None);
    };
    let (text, losses) =
        operandi_core::materialx::export::material_x(scene, group, std::path::Path::new(""))?;
    let doc = operandi_core::materialx::doc::parse(&text)?;
    let material = doc
        .all("surfacematerial")
        .next()
        .ok_or("the MaterialX writer gave no material")?;
    let terminal = material
        .input("surfaceshader")
        .and_then(|p| p.nodename.clone())
        .ok_or("the MaterialX material has no surface shader")?;
    let mut nodes = Vec::new();
    for e in &doc.elements {
        if matches!(
            e.category.as_str(),
            "surfacematerial" | "nodedef" | "nodegraph"
        ) {
            continue;
        }
        let in_ty = e.input("in").map(|p| p.ty.as_str());
        let mut inputs = Vec::new();
        for p in &e.inputs {
            let value = if let Some(n) = &p.nodename {
                NetValue::Node(n.clone())
            } else if p.ty == "filename" {
                let file = format!("{}{}", p.fileprefix, p.value.clone().unwrap_or_default());
                match scene.images.iter().find(|i| i.path == file) {
                    Some(image) => NetValue::Image(image.id),
                    None => NetValue::Text(file),
                }
            } else {
                match &p.value {
                    Some(v) => NetValue::Text(v.clone()),
                    None => continue,
                }
            };
            inputs.push(NetInput {
                name: p.name.clone(),
                ty: p.ty.clone(),
                value,
                colorspace: p
                    .colorspace
                    .clone()
                    .filter(|c| p.ty == "filename" || Some(c) != doc.colorspace.as_ref()),
            });
        }
        nodes.push(NetNode {
            name: e.name.clone(),
            id: nodedef(&e.category, &e.ty, in_ty),
            ty: e.ty.clone(),
            inputs,
            ..NetNode::default()
        });
    }
    Ok(Some((
        Network {
            nodes,
            graphs: Vec::new(),
            terminal,
        },
        losses,
    )))
}

/// The network as the JSON `ou_define_network` reads, with pictures as
/// the asset paths `files` gives (their ids' copied files).
pub fn json(network: &Network, files: &std::collections::BTreeMap<u64, String>) -> String {
    operandi_core::materialx::network::json(network, &|value| match value {
        NetValue::Image(id) | NetValue::File { key: id, .. } => files.get(id).cloned(),
        _ => None,
    })
    .to_string()
}
