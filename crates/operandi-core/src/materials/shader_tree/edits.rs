//! Shader tree edits (ShaderTreeEdit) and how the scene applies them.
use super::*;

/// Edits the Shading panel makes; each is one undo step.
#[derive(Clone, Debug, PartialEq)]
pub enum ShaderTreeEdit {
    Add {
        layer: NewLayer,
        /// The selected row Add Layer places relative to.
        selected: Option<NodeId>,
    },
    /// `operandi.shader.addGroup`: a Material Group masking polygon tag
    /// `tag` of type `tag_type`, named after the tag, placed as Add Layer
    /// places a Group relative to `selected`. One step.
    AddGroup {
        tag_type: TagType,
        tag: String,
        selected: Option<NodeId>,
    },
    Remove(Vec<NodeId>),
    Move {
        ids: Vec<NodeId>,
        drop: Drop,
    },
    /// Eye column; several rows when a click-drag sweeps across them.
    SetEnable {
        ids: Vec<NodeId>,
        enable: bool,
    },
    /// Editor Color of several layers, one undo step (note 10, IC-B3).
    SetEditorColor {
        ids: Vec<NodeId>,
        color: Option<crate::EditorColor>,
    },
    /// Any other single-layer edit (rename, blend, opacity, effect,
    /// channels, Locator setting). `continuing` folds it into the previous
    /// step of the same layer, so one opacity drag is one undo step.
    Replace {
        node: Node,
        continuing: bool,
    },
    /// MN-07.1: a picture dropped on a surface. A new Image Map layer
    /// showing it goes to the top of the material group masking `tag` (the
    /// polygon's material), or to the tree's top level when no group masks
    /// it. One step.
    AddImageForTag {
        tag: String,
        image: (String, u32, u32),
    },
    /// OS file drop in the Shader Tree. Images and their locators are
    /// inserted in drop order, all in one undo step.
    AddImages {
        drop: Drop,
        images: Vec<(String, u32, u32)>,
    },
    /// An Image Map layer's Image: a picture file (added to the scene's
    /// images if new) or `None` to clear it.
    SetImage {
        node: NodeId,
        image: Option<(String, u32, u32)>,
    },
    /// The Images list's edits on one scene image (clip_edits.rs, MIT).
    Clip(ClipEdit),
    /// A scene image's Colorspace (RP-02, image_colorspace.rs): how
    /// renders read it, for every layer showing it.
    SetImageColorspace {
        image: u64,
        colorspace: crate::backdrop::ImageColorspace,
    },
    /// The Texture Locator sub-tab: a locator item's settings and transform
    /// (Position, Rotation and order, Size = scale). `continuing` folds a
    /// drag into one step.
    SetLocator {
        locator: u64,
        settings: Box<crate::texture_locator::TextureLocator>,
        transform: crate::scene::Transform,
        continuing: bool,
    },
    /// Auto Size: the locator of texture layer `layer` moves to the centre
    /// of the surfaces the layer applies to and takes their size.
    AutoSize {
        layer: NodeId,
    },
    /// Apply Scale (group extras §1, XQ-3): bakes Material Group `group`'s
    /// Scale into the materials and texture locators inside it and sets
    /// the Scale back to 100 %.
    ApplyScale {
        group: NodeId,
    },
    /// A Render Output's settings (render outputs v1 §2). `continuing`
    /// folds a drag into one step.
    SetOutput {
        node: NodeId,
        settings: Box<crate::render_outputs::OutputSettings>,
        continuing: bool,
    },
    /// Duplicate (layer menu §2): an independent copy directly above each
    /// top-most layer.
    Duplicate(Vec<NodeId>),
    /// Paste (layer menu §5): the clipboard's layers directly above
    /// `selected`.
    Paste {
        clip: Box<crate::shader_layer_menu::ShaderClipboard>,
        selected: Option<NodeId>,
    },
    /// Paste Values (layer menu §5): `from`'s settings onto layers of the
    /// same type.
    PasteValues {
        from: Box<Node>,
        targets: Vec<NodeId>,
    },
    /// Select Polygons (layer menu §7): the polygons the Material Group
    /// around the layer matches, in Polygon mode.
    SelectPolygons(NodeId),
    /// Change Type (layer menu §6): texture layer `node` becomes a layer
    /// of type `to` in place.
    ChangeType {
        node: NodeId,
        to: NewLayer,
    },
    /// Create Instance (layer menu §3): a linked clone directly above each
    /// top-most layer.
    CreateInstance(Vec<NodeId>),
    /// Drag onto the Library heading (layer menu §4): Material Groups
    /// become Library items.
    ToLibrary(Vec<NodeId>),
    /// Drag a Library item into the tree: a reference at `drop`.
    AddReference {
        library: NodeId,
        drop: Drop,
    },
    /// References ▸ De-Reference: real, unlinked copies in their place.
    DeReference(Vec<NodeId>),
    /// Delete Library items after turning their references into copies.
    DeReferenceAndRemove(Vec<NodeId>),
    /// Lock Preset / Unlock Preset on a Library item.
    SetLocked {
        node: NodeId,
        locked: bool,
    },
    /// Revert to Source: drop instance `node`'s overrides at `paths` (JSON
    /// pointers, shader_instances.rs), or all of them for `None`.
    RevertToSource {
        node: NodeId,
        paths: Option<Vec<String>>,
    },
    /// Import Node Material (NM-05): graphs read by
    /// `node_graph::import` join the Nodes section, each with a Node
    /// Material layer placed as Add Layer places one. `images` are the
    /// graphs' image files with their sizes, for Clips (NM-21).
    ImportNodeGraphs {
        graphs: Vec<crate::node_graph::StoredGraph>,
        images: Vec<(String, u32, u32)>,
        selected: Option<NodeId>,
    },
    /// A shared graph's exposed default (NM-04): every layer using the
    /// graph that doesn't override it follows. `continuing` folds a drag.
    SetNodeGraphDefault {
        graph: u64,
        input: String,
        value: Vec<f64>,
        continuing: bool,
    },
    /// A change to a Node Material layer's MaterialX graph
    /// (nodes/graph_layer_edit.rs); every layer using it follows. A drag's
    /// edits are one undo step.
    Graph {
        graph: u64,
        edit: crate::nodes::graph_layer_edit::GraphEdit,
        gesture: crate::nodes::graph_layer_edit::Gesture,
    },
    /// Escape during such a drag: the graph, Undo and Redo are as before it.
    CancelGraphDrag {
        graph: u64,
    },
    /// Make Unique: a Node Material layer gets its own copy of the graph
    /// it shares with others (`nodes/make_unique.rs`).
    MakeNodeGraphUnique(NodeId),
    /// A node-view change in Material Group `group` (node_view.rs,
    /// NE-02..NE-16): one undo step, named after it (NE-18).
    Nodes {
        group: NodeId,
        edit: crate::node_view::NodeEdit,
    },
}

/// Applies `edit` to `candidate` and returns the undo step's name. `fold`
/// is set to the layer a continuing edit belongs to, `unlocking` when the
/// edit is Lock or Unlock Preset.
fn apply_edit(
    candidate: &mut crate::Scene,
    next: &mut u64,
    fold: &mut Option<u64>,
    unlocking: &mut bool,
    edit: ShaderTreeEdit,
) -> crate::Result<String> {
    Ok(match edit {
        ShaderTreeEdit::Add { layer, selected } => add_layer(candidate, next, layer, selected)?,
        ShaderTreeEdit::AddGroup {
            tag_type,
            tag,
            selected,
        } => add_group(candidate, tag_type, tag, selected)?,
        ShaderTreeEdit::Remove(ids) => remove_layers(candidate, ids)?,
        ShaderTreeEdit::Move { ids, drop } => move_layers(candidate, ids, drop)?,
        ShaderTreeEdit::SetEnable { ids, enable } => {
            for id in ids {
                let tree = &mut candidate.shader_tree;
                let mut node = tree.get(id).ok_or("Missing shader tree layer")?.clone();
                node.layer.enable = enable;
                tree.replace(node)?;
            }
            "Shader Layer Visibility".into()
        }
        ShaderTreeEdit::SetEditorColor { ids, color } => {
            for id in ids {
                let tree = &mut candidate.shader_tree;
                let mut node = tree.get(id).ok_or("Missing shader tree layer")?.clone();
                node.layer.editor_color = color;
                tree.replace(node)?;
            }
            "Editor Color".into()
        }
        ShaderTreeEdit::Replace { node, continuing } => {
            replace_layer(candidate, fold, node, continuing)?
        }
        ShaderTreeEdit::AddImageForTag { tag, image } => {
            add_image_for_tag(candidate, next, tag, image)?
        }
        ShaderTreeEdit::AddImages { drop, images } => {
            add_images(candidate, next, drop, images)?;
            "Add Image Maps".into()
        }
        ShaderTreeEdit::SetImage { node, image } => set_image(candidate, node, image)?,
        ShaderTreeEdit::Clip(edit) => super::clip_edits::clip_edit(candidate, edit)?,
        ShaderTreeEdit::SetImageColorspace { image, colorspace } => {
            crate::render::image_colorspace::set(candidate, image, colorspace)?
        }
        ShaderTreeEdit::SetLocator {
            locator,
            settings,
            transform,
            continuing,
        } => set_locator(candidate, fold, locator, settings, transform, continuing)?,
        ShaderTreeEdit::SetOutput {
            node,
            settings,
            continuing,
        } => set_output(candidate, fold, node, settings, continuing)?,
        ShaderTreeEdit::Duplicate(ids) => {
            candidate.duplicate_shader_layers(next, &ids)?;
            "Duplicate Shader Layers".into()
        }
        ShaderTreeEdit::Paste { clip, selected } => {
            candidate.paste_shader_layers(next, &clip, selected)?;
            "Paste Shader Layers".into()
        }
        ShaderTreeEdit::PasteValues { from, targets } => {
            candidate.shader_tree.paste_values(&from, &targets)?;
            "Paste Values".into()
        }
        ShaderTreeEdit::ToLibrary(ids) => {
            candidate.shader_tree.move_to_library(&ids)?;
            "Add to Library".into()
        }
        ShaderTreeEdit::AddReference { library, drop } => {
            candidate.shader_tree.add_reference(library, drop)?;
            "Add Reference".into()
        }
        ShaderTreeEdit::DeReference(ids) => {
            candidate.dereference(next, &ids)?;
            "De-Reference".into()
        }
        ShaderTreeEdit::DeReferenceAndRemove(ids) => dereference_and_remove(candidate, next, ids)?,
        ShaderTreeEdit::SetLocked { node, locked } => {
            *unlocking = true;
            candidate.shader_tree.set_locked(node, locked)?;
            if locked {
                "Lock Preset"
            } else {
                "Unlock Preset"
            }
            .into()
        }
        ShaderTreeEdit::CreateInstance(ids) => {
            candidate.shader_tree.create_instances(&ids)?;
            "Create Instance".into()
        }
        ShaderTreeEdit::RevertToSource { node, paths } => {
            candidate
                .shader_tree
                .revert_overrides(node, paths.as_deref())?;
            "Revert to Source".into()
        }
        ShaderTreeEdit::ChangeType { node, to } => {
            candidate.shader_tree.change_type(node, to)?;
            format!("Change Type to {}", to.label())
        }
        ShaderTreeEdit::SelectPolygons(id) => {
            candidate.select_shader_polygons(id)?;
            "Select Polygons".into()
        }
        ShaderTreeEdit::ApplyScale { group } => apply_scale(candidate, group)?,
        ShaderTreeEdit::ImportNodeGraphs {
            graphs,
            images,
            selected,
        } => import_node_graphs(candidate, graphs, images, selected)?,
        ShaderTreeEdit::SetNodeGraphDefault {
            graph,
            input,
            value,
            continuing,
        } => {
            candidate
                .shader_tree
                .set_node_graph_default(graph, &input, value)?;
            if continuing {
                *fold = Some(graph);
            }
            format!("Edit {input}")
        }
        ShaderTreeEdit::Graph { graph, edit, .. } => {
            candidate.shader_tree.edit_graph(graph, &edit)?
        }
        ShaderTreeEdit::CancelGraphDrag { .. } => {
            unreachable!("a cancelled drag is handled before the edit starts")
        }
        ShaderTreeEdit::MakeNodeGraphUnique(layer) => {
            candidate.shader_tree.make_node_graph_unique(layer)?;
            "Make Unique".into()
        }
        ShaderTreeEdit::Nodes { group, edit } => node_edit(candidate, fold, group, edit)?,
        ShaderTreeEdit::AutoSize { layer } => auto_size(candidate, layer)?,
    })
}

/// Add Layer, with a locator of its own for a texture layer and a graph
/// of its own for a Node Material.
fn add_layer(
    candidate: &mut crate::Scene,
    next: &mut u64,
    layer: NewLayer,
    selected: Option<NodeId>,
) -> crate::Result<String> {
    Ok({
        let id = candidate.shader_tree.add(layer, selected)?;
        attach_texture_locator(candidate, next, id)?;
        candidate.shader_tree.start_node_graph(id);
        format!("Add {}", layer.label())
    })
}

/// Every new texture layer gets its own locator (spec §1).
fn attach_texture_locator(
    candidate: &mut crate::Scene,
    next: &mut u64,
    id: NodeId,
) -> crate::Result<()> {
    let i = candidate.shader_tree.index(id).expect("just added");
    let node = &candidate.shader_tree.nodes[i];
    if let NodeKind::Texture(t) = &node.kind {
        let settings = crate::Scene::starting_locator(&t.source);
        let name = node.name.clone();
        let locator = candidate.add_texture_locator(next, &name, settings)?;
        if let NodeKind::Texture(t) = &mut candidate.shader_tree.nodes[i].kind {
            t.locator = Some(locator);
        }
        candidate.size_new_locator(id, locator);
    }
    Ok(())
}

/// A Material Group masking `tag` (`operandi.shader.addGroup`).
fn add_group(
    candidate: &mut crate::Scene,
    tag_type: TagType,
    tag: String,
    selected: Option<NodeId>,
) -> crate::Result<String> {
    if tag.trim().is_empty() {
        return Err("A Material Group needs a tag name".into());
    }
    let tree = &mut candidate.shader_tree;
    // Scripted group names replay with the same suffix on every thread.
    let name = tree.unique_name_with_style(&tag, Default::default());
    let id = tree.add_named(NewLayer::Group, selected, name)?;
    let mut node = tree.get(id).expect("just added").clone();
    if let NodeKind::Group(g) = &mut node.kind {
        g.tag_type = tag_type;
        g.tag = TagMask::Name(tag);
    }
    tree.replace(node)?;
    Ok("Add Material Group".into())
}

/// Delete: the layers, their instances and references, and the locators left unused.
fn remove_layers(candidate: &mut crate::Scene, ids: Vec<NodeId>) -> crate::Result<String> {
    Ok({
        // A source takes its instances with it, a Library item its
        // references (layer menu §3, §4).
        let ids = candidate.shader_tree.with_references(&ids);
        let ids = candidate.shader_tree.with_instances(&ids);
        remove_layer_subtrees(candidate, &ids)?;
        "Delete Shader Layers".into()
    })
}

fn remove_layer_subtrees(candidate: &mut crate::Scene, ids: &[NodeId]) -> crate::Result<()> {
    let tree = &mut candidate.shader_tree;
    let locators = tree.locators_in(ids);
    let stored_layers: Vec<_> = candidate
        .materials
        .keys()
        .filter_map(|tag| Some((tag.clone(), tree.material_for_tag(tag)?)))
        .collect();
    tree.remove(ids)?;
    // Set Material also stores settings in the legacy table. If the tree
    // returns to its defaults, that table would bring deleted colours back
    // (UIC-244). Keep polygon tags and any surviving material definitions.
    for (tag, layer) in stored_layers {
        if tree.get(layer).is_none() && tree.material_for_tag(&tag).is_none() {
            candidate.materials.remove(&tag);
        }
    }
    candidate.drop_unused_locators(&locators);
    Ok(())
}

/// Drag layers to `drop`.
fn move_layers(
    candidate: &mut crate::Scene,
    ids: Vec<NodeId>,
    drop: Drop,
) -> crate::Result<String> {
    Ok({
        if ids.iter().any(|&id| {
            candidate
                .shader_tree
                .get(id)
                .is_some_and(|n| n.extras.library)
        }) {
            return Err("Drag a Library item into the tree to drop a reference to it".into());
        }
        candidate.shader_tree.move_to(&ids, drop)?;
        "Move Shader Layers".into()
    })
}

/// Any single-layer edit; the Locator setting may only point at a Texture Locator.
fn replace_layer(
    candidate: &mut crate::Scene,
    fold: &mut Option<u64>,
    node: Node,
    continuing: bool,
) -> crate::Result<String> {
    Ok({
        let id = node.id;
        // The Locator setting may only point at a Texture Locator.
        let old = candidate
            .shader_tree
            .get(id)
            .and_then(|n| match &n.kind {
                NodeKind::Texture(t) => Some(t.locator),
                _ => None,
            })
            .flatten();
        let new = match &node.kind {
            NodeKind::Texture(t) => t.locator,
            _ => None,
        };
        if new != old
            && let Some(l) = new
            && candidate.texture_locator(l).is_none()
        {
            return Err("The Locator must be a Texture Locator item".into());
        }
        candidate.shader_tree.replace(node)?;
        // Pointing a layer at another locator leaves the old one
        // unused: it goes, as when the layer is deleted.
        if new != old
            && let Some(old) = old
        {
            candidate.drop_unused_locators(&[old]);
        }
        let label = format!(
            "Edit {}",
            candidate
                .shader_tree
                .get(id)
                .map_or("Shader Layer", |n| n.name.as_str())
        );
        if continuing {
            *fold = Some(id);
        }
        label
    })
}

/// MN-07.1: a picture dropped on a surface becomes an Image Map layer.
fn add_image_for_tag(
    candidate: &mut crate::Scene,
    next: &mut u64,
    tag: String,
    image: (String, u32, u32),
) -> crate::Result<String> {
    Ok({
        let mask = TagMask::Name(tag);
        let group = candidate
            .shader_tree
            .nodes
            .iter()
            .find(|n| {
                n.parent.is_none()
                    && matches!(&n.kind, NodeKind::Group(g)
                                if g.tag_type == TagType::Material && g.tag == mask)
            })
            .map(|n| n.id);
        let drop = candidate.shader_tree.add_target(NewLayer::ImageMap, group);
        add_image_at(candidate, next, drop, image)?;
        "Add Image Map".into()
    })
}

fn add_image_at(
    candidate: &mut crate::Scene,
    next: &mut u64,
    drop: Drop,
    image: (String, u32, u32),
) -> crate::Result<()> {
    // MIT-09 (Jason 2026-12-19: drops too): named after the picture.
    let (path, width, height) = &image;
    let clip = candidate.image_for_path(path, *width, *height)?;
    let clip_name = candidate
        .images
        .iter()
        .find(|i| i.id == clip)
        .map_or_else(String::new, |i| i.name.clone());
    let tree = &mut candidate.shader_tree;
    let name = tree.unique_name(&crate::shader_tree::image_layer_name(&clip_name));
    let id = tree.add_named_at(NewLayer::ImageMap, drop, name)?;
    attach_texture_locator(candidate, next, id)?;
    set_image(candidate, id, Some(image))?;
    candidate.apply_name_effect(id);
    Ok(())
}

fn add_images(
    candidate: &mut crate::Scene,
    next: &mut u64,
    mut drop: Drop,
    images: Vec<(String, u32, u32)>,
) -> crate::Result<()> {
    drop.index = drop
        .index
        .min(candidate.shader_tree.children(drop.parent).count());
    for image in images {
        add_image_at(candidate, next, drop, image)?;
        drop.index += 1;
    }
    Ok(())
}

/// An Image Map layer's Image.
fn set_image(
    candidate: &mut crate::Scene,
    node: NodeId,
    image: Option<(String, u32, u32)>,
) -> crate::Result<String> {
    Ok({
        let tree = &mut candidate.shader_tree;
        let mut layer = tree.get(node).ok_or("Missing shader tree layer")?.clone();
        let NodeKind::Texture(TextureLayer {
            source: TextureSource::ImageMap { image: slot, .. },
            ..
        }) = &mut layer.kind
        else {
            return Err("Only an Image Map layer has an Image".into());
        };
        let old = *slot;
        *slot = match image {
            Some((path, width, height)) => Some(candidate.image_for_path(&path, width, height)?),
            None => None,
        };
        candidate.shader_tree.replace(layer)?;
        // MIT-12: a name still made for the old image follows the new one.
        candidate.follow_image_name(node, old);
        "Shader Image".into()
    })
}

/// A Texture Locator's settings and transform.
fn set_locator(
    candidate: &mut crate::Scene,
    fold: &mut Option<u64>,
    locator: u64,
    settings: Box<crate::texture_locator::TextureLocator>,
    transform: crate::scene::Transform,
    continuing: bool,
) -> crate::Result<String> {
    Ok({
        settings.validate()?;
        let item = candidate
            .items
            .iter_mut()
            .find(|i| i.id == locator && i.texture_locator().is_some())
            .ok_or("Missing Texture Locator")?;
        item.texture = Some(crate::texture_locator::TextureItem::Locator(settings));
        item.transform = transform;
        if continuing {
            *fold = Some(locator);
        }
        format!("Edit {}", item.name)
    })
}

/// A Render Output's settings.
fn set_output(
    candidate: &mut crate::Scene,
    fold: &mut Option<u64>,
    node: NodeId,
    settings: Box<crate::render_outputs::OutputSettings>,
    continuing: bool,
) -> crate::Result<String> {
    Ok({
        let name = match candidate.shader_tree.get(node) {
            Some(n) if matches!(n.kind, NodeKind::RenderOutput(_)) => n.name.clone(),
            _ => return Err("Select a Render Output".into()),
        };
        if settings.is_default() {
            candidate.shader_tree.outputs.remove(&node);
        } else {
            candidate.shader_tree.outputs.insert(node, *settings);
        }
        if continuing {
            *fold = Some(node);
        }
        format!("Edit {name}")
    })
}

/// Delete Library items after turning their references into copies.
fn dereference_and_remove(
    candidate: &mut crate::Scene,
    next: &mut u64,
    ids: Vec<NodeId>,
) -> crate::Result<String> {
    Ok({
        let refs = candidate.shader_tree.references_deleted_with(&ids);
        if !refs.is_empty() {
            candidate.dereference(next, &refs)?;
        }
        let ids = candidate.shader_tree.with_instances(&ids);
        remove_layer_subtrees(candidate, &ids)?;
        "Delete Shader Layers".into()
    })
}

/// Apply Scale: bakes a Material Group's Scale into what is inside it.
fn apply_scale(candidate: &mut crate::Scene, group: NodeId) -> crate::Result<String> {
    Ok({
        let Some(NodeKind::Group(g)) = candidate.shader_tree.get(group).map(|n| n.kind.clone())
        else {
            return Err("Select a Material Group".into());
        };
        let sc = g.scale.clone();
        if sc.scale == 1. {
            return Err("The group's Scale is already 100%".into());
        }
        let inside: Vec<NodeId> = candidate
            .shader_tree
            .nodes
            .iter()
            .filter(|n| n.id != group && candidate.shader_tree.is_within(n.id, group))
            .map(|n| n.id)
            .collect();
        let mut locators = std::collections::BTreeSet::new();
        for node in &mut candidate.shader_tree.nodes {
            if !inside.contains(&node.id) {
                continue;
            }
            match &mut node.kind {
                NodeKind::Material(m) => {
                    let k = sc.scale;
                    if sc.bump_amplitude {
                        m.bump_amplitude *= k;
                    }
                    if sc.absorption_distance {
                        m.absorption_distance *= k;
                    }
                    if sc.displacement_distance {
                        m.displacement_distance *= k;
                    }
                    if sc.subsurface_distance {
                        m.subsurface_distance *= k;
                    }
                }
                NodeKind::Texture(t) if !t.ignore_scale_group => {
                    locators.extend(t.locator);
                }
                _ => {}
            }
        }
        // Each locator once, even when several layers share it
        // (layers outside the group then change too; XQ-3).
        for item in &mut candidate.items {
            if !locators.contains(&item.id) {
                continue;
            }
            let Some(crate::texture_locator::TextureItem::Locator(l)) = &mut item.texture else {
                continue;
            };
            if l.reads_uvs() {
                if sc.uv {
                    l.repeat = l.repeat.map(|r| r / sc.scale);
                }
                // Patterns count in the Size too (LTL-132).
                if sc.size && l.measured {
                    item.transform.scale *= sc.scale;
                }
            } else if sc.size {
                item.transform.scale *= sc.scale;
            }
        }
        if let Some(NodeKind::Group(g)) = candidate
            .shader_tree
            .nodes
            .iter_mut()
            .find(|n| n.id == group)
            .map(|n| &mut n.kind)
        {
            g.scale.scale = 1.;
        }
        "Apply Scale".into()
    })
}

/// Import Node Material (NM-05).
fn import_node_graphs(
    candidate: &mut crate::Scene,
    graphs: Vec<crate::node_graph::StoredGraph>,
    images: Vec<(String, u32, u32)>,
    selected: Option<NodeId>,
) -> crate::Result<String> {
    Ok({
        for (path, w, h) in &images {
            candidate.image_for_path(path, *w, *h)?;
        }
        let n = graphs.len();
        candidate.shader_tree.import_node_graphs(graphs, selected)?;
        if n == 1 {
            "Import Node Material".into()
        } else {
            "Import Node Materials".into()
        }
    })
}

/// A node-view change in Material Group `group`.
fn node_edit(
    candidate: &mut crate::Scene,
    fold: &mut Option<u64>,
    group: NodeId,
    edit: crate::node_view::NodeEdit,
) -> crate::Result<String> {
    Ok({
        let applied = candidate.shader_tree.edit_nodes(group, edit)?;
        if !applied.remove_layers.is_empty() {
            // NE-06/NE-19: deleting a layer's box is Delete Shader
            // Layers, in the same step as the rest of the edit.
            let ids = candidate
                .shader_tree
                .with_references(&applied.remove_layers);
            let ids = candidate.shader_tree.with_instances(&ids);
            remove_layer_subtrees(candidate, &ids)?;
        }
        if applied.continuing {
            *fold = Some(group);
        }
        applied.label
    })
}

/// Auto Size: the layer's locator moves to its surfaces and takes their size.
fn auto_size(candidate: &mut crate::Scene, layer: NodeId) -> crate::Result<String> {
    Ok({
        let locator = match candidate.shader_tree.get(layer).map(|n| &n.kind) {
            Some(NodeKind::Texture(t)) => t.locator,
            _ => return Err("Select a texture layer".into()),
        }
        .filter(|&l| candidate.texture_locator(l).is_some())
        .ok_or("That layer has no Texture Locator")?;
        let world = candidate
            .texture_locator(locator)
            .is_some_and(|l| l.world_coordinates);
        let (centre, size) = candidate
            .auto_size_box(layer, world)
            .ok_or("The layer applies to no polygons")?;
        // The locator's parent (the Texture Group) may be moved:
        // place it in the parent's space.
        let parent = candidate.item(locator).and_then(|i| i.parent);
        let to_parent = match parent {
            Some(p) => candidate.world_matrix(p)?.inverse(),
            None => glam::DMat4::IDENTITY,
        };
        let item = candidate.item_mut(locator).expect("checked");
        item.transform.translation = to_parent.transform_point3(centre);
        // A uniform Size stays uniform: all three take the largest
        // side (TL-Q19, chosen). Otherwise each axis takes its own
        // side, and a flat side keeps its size (TL-Q03).
        let scale = item.transform.scale;
        if scale.x == scale.y && scale.y == scale.z {
            let largest = size.max_element();
            if largest > 1e-9 {
                item.transform.scale = glam::DVec3::splat(largest);
            }
        } else {
            for k in 0..3 {
                if size[k] > 1e-9 {
                    item.transform.scale[k] = size[k];
                }
            }
        }
        format!("Auto Size {}", item.name)
    })
}

impl crate::Editor {
    pub(crate) fn edit_shader_tree(&mut self, edit: ShaderTreeEdit) -> crate::Result<()> {
        if self.session.pen_draft.is_some() {
            return Err("Finish or Cancel Pen before editing the shader tree".into());
        }
        if self.i2_active() {
            return Err("Finish or Cancel the Extrude stage before editing the shader tree".into());
        }
        self.require_idle()?;
        if let ShaderTreeEdit::CancelGraphDrag { graph } = edit {
            return self.cancel_graph_drag(graph);
        }
        let dragged = match &edit {
            ShaderTreeEdit::Graph { graph, gesture, .. } => Some((*graph, *gesture)),
            _ => None,
        };
        let mut candidate = self.scene.clone();
        // An older file's materials join the tree on its first edit, so the
        // tree being edited is the one its renders already show.
        candidate.adopt_render_tree();
        let tree_before = candidate.shader_tree.clone();
        let mut unlocking = false;
        let mut next = self.scene.next_id.max(self.next_item_id);
        let mut fold = None;
        let label = apply_edit(&mut candidate, &mut next, &mut fold, &mut unlocking, edit)?;
        // MIT-19/21: a renamed image layer takes the map its name asks for.
        candidate.apply_name_effects(&tree_before);
        // Instances follow their sources; edits made on an instance become
        // its overrides (layer menu §3).
        candidate.shader_tree.sync_instances(Some(&tree_before))?;
        // Wires into layers that went or left their group go too (NE-13).
        candidate.shader_tree.prune_node_views();
        candidate
            .shader_tree
            .drop_unused_starting_graphs(&tree_before);
        if !unlocking {
            candidate.shader_tree.check_locks(&tree_before)?;
        }
        candidate.shader_tree.validate()?;
        // Planar spec: Size clamps at 0.001 m (SetLocator, Apply Scale,
        // Auto Size).
        candidate.clamp_locator_sizes();
        // Items change only with locators; a full check costs a pass over
        // every mesh, so plain layer edits (opacity drags) skip it.
        if candidate.items.len() != self.scene.items.len()
            || candidate
                .items
                .iter()
                .zip(&self.scene.items)
                .any(|(a, b)| a.id != b.id || a.texture != b.texture || a.transform != b.transform)
        {
            candidate.validate()?;
        }
        if let Some((graph, gesture)) = dragged {
            self.record_graph_edit(graph, gesture, label, candidate);
            return Ok(());
        }
        if candidate == self.scene {
            return Ok(());
        }
        self.next_item_id = self.next_item_id.max(candidate.next_id);
        // A continuing edit replaces the previous step's result when that
        // step was this same layer's last edit and nothing came after it.
        if fold.is_some()
            && self.history.redo.is_empty()
            && let Some(last) = self.history.undo.last_mut().map(std::sync::Arc::make_mut)
            && last.label == label
            && last.after == self.scene
        {
            last.after = candidate.clone();
            self.scene = candidate;
            return Ok(());
        }
        let before = std::mem::replace(&mut self.scene, candidate);
        self.record(label, before);
        Ok(())
    }
}

impl ShaderTree {
    /// The locators of the texture layers in (or inside) `ids`.
    pub fn locators_in(&self, ids: &[NodeId]) -> Vec<u64> {
        self.nodes
            .iter()
            .filter(|n| ids.iter().any(|&id| self.is_within(n.id, id)))
            .filter_map(|n| match &n.kind {
                NodeKind::Texture(t) => t.locator,
                _ => None,
            })
            .collect()
    }
}
