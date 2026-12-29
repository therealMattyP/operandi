//! A snapshot material's whole network in standard MaterialX nodes (the
//! `network` key, docs/guide/src/kits/ors.md): what Hydra renderers draw.
//!
//! It is the form USD export writes (`materialx::tree_standard`) plus the
//! surface's bump (`materialx::network::renderer_network`), so a node that
//! gains a standard version there reaches renderers with nothing to do
//! here.
use operandi_core::materialx::network::{self, NetValue, Network};
use operandi_core::materialx::{network_pictures, network_simplify};
use operandi_core::render_snapshot::absolute;
use operandi_core::scene::Scene;
use operandi_core::shader_eval::{Expr, Input, Principled, SeeThroughKind};
use serde_json::Value;
use std::path::Path;

/// What the standard form lists as left out but a snapshot carries another
/// way (`meshes[].visibility`) or never shows in a picture.
const NOT_LOST: [&str; 2] = [
    "the Shader's settings (visibility, alpha type, fog)",
    "material-value outputs",
];

/// A material's network and what it leaves out.
#[derive(Debug)]
pub(super) struct Standard {
    pub network: Value,
    pub left_out: Vec<String>,
    /// Every picture it reads, by absolute path.
    pub pictures: Vec<String>,
}

/// Surface `p` as a network of standard nodes; the error says why it has
/// none.
pub(super) fn standard(scene: &Scene, p: &Principled, name: &str) -> Result<Standard, String> {
    let file = |value: &NetValue| -> Option<String> {
        match value {
            NetValue::Image(id) => scene
                .images
                .iter()
                .find(|i| i.id == *id)
                .map(|i| absolute(&i.path)),
            NetValue::File { path, .. } => Some(absolute(path)),
            _ => None,
        }
    };
    // A graph that can't go out as it is (a UsdPreviewSurface) is turned into
    // standard nodes like one that covers a part.
    let (mut net, mut left_out) = match whole_graph(scene, p) {
        Ok(Some((net, left_out))) => (net, left_out),
        Ok(None) | Err(_) => {
            let (mut net, left_out) = network::renderer_network(scene, &clear_as_opacity(p), name)?;
            network_simplify::no_alpha_is_solid(&mut net, &|picture| {
                file(picture).is_some_and(|p| network_simplify::covers_everything(Path::new(&p)))
            });
            network_simplify::simplify(&mut net);
            network_pictures::normals_as_vectors(&mut net);
            (net, left_out)
        }
    };
    left_out.retain(|n| !NOT_LOST.contains(&n.as_str()));
    network_pictures::spread_grey(&mut net, &|picture| {
        file(picture).is_some_and(|path| network_pictures::is_grey(Path::new(&path)))
    });
    let mut pictures: Vec<String> = net.inputs().filter_map(|i| file(&i.value)).collect();
    pictures.sort();
    pictures.dedup();
    Ok(Standard {
        network: network::json(&net, &file),
        left_out,
        pictures,
    })
}

/// The MaterialX graph of a Node Material layer that hides everything
/// under it, as it is, and what of it isn't carried.
fn whole_graph(scene: &Scene, p: &Principled) -> Result<Option<(Network, Vec<String>)>, String> {
    // Layers above the graph, or a second graph, change it (GST-01).
    if p.stack.is_some() {
        return Ok(None);
    }
    let Some(node) = &p.node else { return Ok(None) };
    let covers = node
        .coverage
        .constant()
        .is_some_and(|c| c.iter().all(|v| *v >= 1.0));
    let graph = scene
        .shader_tree
        .node_graphs
        .get(node.graph)
        .and_then(|g| g.materialx.as_ref());
    let Some(graph) = graph.filter(|_| covers) else {
        return Ok(None);
    };
    let document = graph.document()?;
    let mut net = network::flat_network(&document, &graph.material, Path::new(&graph.folder))?;
    network::scene_pictures(scene, &mut net);
    // The triangles are displaced by the layers' height only
    // (snapshot_displacement.rs).
    let displaces = document
        .all("surfacematerial")
        .any(|m| m.name == graph.material && m.input("displacementshader").is_some());
    let left_out = displaces.then(|| "displacement inside its graph".to_owned());
    Ok(Some((net, left_out.into_iter().collect())))
}

/// `p` with a see-through part that doesn't bend light as opacity, which
/// is what it is (Cycles' Transparent BSDF). OpenPBR's transmission, where
/// the standard form puts it, would make it glass.
fn clear_as_opacity(p: &Principled) -> Principled {
    let mut p = p.clone();
    if let Some(s) = p
        .see_through
        .take_if(|s| s.kind == SeeThroughKind::Transparent)
    {
        let solid = Expr::one_minus(s.amount);
        match p.inputs.iter_mut().find(|(i, _)| *i == Input::Alpha) {
            Some((_, alpha)) => {
                let own = std::mem::replace(alpha, Expr::scalar(1.0));
                *alpha = Expr::times(own, solid);
            }
            None => p.inputs.push((Input::Alpha, solid)),
        }
    }
    p
}
