//! What a material or texture call says when its settings are valid but
//! can't show: the answer's `note`, so an agent needn't render to find out.
use operandi_core::shader_tree::{
    MaterialChannels, Node, NodeId, NodeKind, ShaderTree, ShadingModel, TagMask, TextureEffect,
    TextureLayer, TextureSource,
};
use operandi_core::{Item, Scene};

/// See-through material with Refractive Index 1: light goes straight on, so
/// nothing of the surface shows.
pub fn glass(m: &MaterialChannels) -> Option<String> {
    (m.transparent_amount > 0. && m.refractive_index == 1.).then(|| {
        "refractive_index is 1, so the see-through part can't be seen at all: glass is about \
         1.5, water 1.33"
            .into()
    })
}

/// `material_set` made the Material for a name no polygon has.
pub fn new_material(scene: &Scene, tag: &str) -> Option<String> {
    let used = (scene.items.iter()).any(|i| i.mesh.faces.iter().any(|f| f.material == *tag));
    (!used).then(|| {
        format!(
            "No material was called {tag:?}, so this made one, and no polygon uses it yet \
             (poly.setMaterial gives it to some; undo if the name was a slip)"
        )
    })
}

/// What keeps texture layer `id` from showing.
pub fn texture(scene: &Scene, id: NodeId) -> Option<String> {
    let tree = scene.render_shader_tree();
    let node = tree.get(id)?;
    let NodeKind::Texture(t) = &node.kind else {
        return None;
    };
    let notes: Vec<String> = [
        no_diffuse_amount(&tree, node, t),
        no_uvs(scene, &tree, node, t),
    ]
    .into_iter()
    .flatten()
    .collect();
    (!notes.is_empty()).then(|| notes.join(". "))
}

/// Diffuse Amount over Principled materials, which have none.
fn no_diffuse_amount(tree: &ShaderTree, node: &Node, t: &TextureLayer) -> Option<String> {
    if t.effect != TextureEffect::DiffuseAmount || t.node_input.is_some() {
        return None;
    }
    let mut models = tree
        .children(node.parent)
        .filter_map(|n| match &n.kind {
            NodeKind::Material(m) => Some(m.shading_model),
            _ => None,
        })
        .peekable();
    models.peek()?;
    models.all(|m| m == ShadingModel::Principled).then(|| {
        "Diffuse Amount does nothing on a Principled material: use Diffuse Color, or set the \
         material's shading_model to Physically Based"
            .into()
    })
}

/// An Image Map placed by UVs on parts that have none.
fn no_uvs(scene: &Scene, tree: &ShaderTree, node: &Node, t: &TextureLayer) -> Option<String> {
    let by_uvs = |l: u64| scene.texture_locator(l).is_none_or(|l| l.reads_uvs());
    if !matches!(t.source, TextureSource::ImageMap { .. }) || !t.locator.is_none_or(by_uvs) {
        return None;
    }
    let NodeKind::Group(group) = &tree.get(node.parent?)?.kind else {
        return None;
    };
    let TagMask::Name(tag) = &group.tag else {
        return None;
    };
    // A Mesh Stack may make the UVs, so only plain meshes are named.
    let unplaced = |i: &Item, f: usize| {
        let mut maps = i.mesh.uv_maps.values();
        maps.all(|rows| {
            rows.get(f)
                .is_none_or(|row| row.iter().all(Option::is_none))
        })
    };
    let bare = |i: &&Item| {
        i.mesh_stack.is_none()
            && (i.mesh.faces.iter().enumerate())
                .any(|(f, face)| face.material == *tag && face.uv.is_none() && unplaced(i, f))
    };
    let names: Vec<&str> = (scene.items.iter().filter(bare))
        .map(|i| i.name.as_str())
        .collect();
    (!names.is_empty()).then(|| {
        format!(
            "The image is placed by UVs and {} has none, so it shows as one flat colour: \
             unwrap it (uv.unwrap), or set the Texture Locator's projection",
            names.join(", ")
        )
    })
}
