//! USD export of MaterialX graph layers (materials architecture, slice 2;
//! docs/MATERIALX_GRAPHS.md): a Material Group shown by a Node Material
//! layer whose graph is kept as MaterialX writes that graph as the
//! material's UsdShade MaterialX network, the form Hydra render delegates
//! and other apps read. The network itself is made in core
//! (`operandi_core::materialx::network`); a graph it can't write is left
//! out with the reason, and the material keeps its Preview Surface.
use crate::materialx_out::Network;
use operandi_core::Scene;
pub use operandi_core::materialx::network::{flat_network, picture_key};
use operandi_core::shader_tree::{NodeId, NodeKind};
use std::path::Path;

/// The network of group `group` when its first enabled layer is a fully
/// opaque MaterialX graph layer; `None` for any other group.
pub fn group_network(scene: &Scene, group: NodeId) -> Result<Option<Network>, String> {
    let tree = &scene.shader_tree;
    let Some(top) = tree.children(Some(group)).find(|n| n.layer.enable) else {
        return Ok(None);
    };
    let NodeKind::NodeMaterial(m) = &top.kind else {
        return Ok(None);
    };
    let Some(mx) = m
        .graph
        .and_then(|g| tree.node_graphs.get(g))
        .and_then(|g| g.materialx.as_ref())
    else {
        return Ok(None);
    };
    if top.layer.opacity < 1. {
        return Err("a MaterialX graph layer below full opacity".into());
    }
    let doc = mx.document()?;
    flat_network(&doc, &mx.material, Path::new(&mx.folder)).map(Some)
}
