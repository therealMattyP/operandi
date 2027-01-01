//! Materials from kits (`[[material]]`, docs/KITS.md "Kit materials";
//! renderer kits slice C step 2).
//!
//! A kit declares a material kind and its values (`[[material.field]]`,
//! the `[[meshop.field]]` kinds). `operandi.shader.create <kit>.<name>` adds one to
//! the Shader Tree: an ordinary Material layer, so Material Groups, masks,
//! Enable, Opacity and order work as for any material, that carries the
//! kit's values in [`LayerExtras::kit`] (the same [`KitItem`] data a kit
//! item kind uses). Its channels are a stand-in look in the kit's
//! `color`, which is what Cycles and the 3D view show; the kit's own
//! renderer reads the values from `operandi.scene.snapshot` (`kit_layers`,
//! and each material's `kit_layer`), and renders the real thing.
//!
//! Without the kit the layer still loads, renders as its stand-in and
//! saves back unchanged; its values can be read but not set.
//!
//! [`LayerExtras::kit`]: crate::shader_layer_menu::LayerExtras::kit
use crate::kit_folder::{FoundKit, KitState};
use crate::kit_item::KitItem;
use crate::kit_manifest::{MaterialKindDecl, MeshOpField};
use crate::shader_tree::{NewLayer, Node, NodeId, NodeKind, ShaderTree};
use crate::{Command, Result, Scene};
use serde_json::{Map, Value, json};
use std::sync::RwLock;

/// A kit's material kind in the table.
#[derive(Clone, Debug, PartialEq)]
pub struct KitMaterialKind {
    /// `<kit id>.<name>`: what layers save as their kind.
    pub id: String,
    pub kit: String,
    pub kit_name: String,
    pub label: String,
    pub version: u32,
    /// The stand-in Diffuse Color (linear RGB) Cycles and the 3D view show.
    pub color: [f64; 3],
    pub fields: Vec<MeshOpField>,
    /// A node kind's output port type (#1412, `nodes/kit_links.rs`):
    /// its layers are Folders that don't shade.
    pub output: Option<String>,
    /// The renderer that offers it as a Shading Model (`studio.gpu`),
    /// and the Material rows it doesn't use.
    pub renderer: Option<String>,
    pub unused: Vec<String>,
    /// The folders the kit's own `[[menu]]` entry for it sits in; Add
    /// Layer sorts node kinds by them (`kit_material_menu`).
    pub menu_folders: Vec<String>,
}

impl KitMaterialKind {
    pub fn new(kit: &str, kit_name: &str, decl: &MaterialKindDecl) -> Self {
        Self {
            id: format!("{kit}.{}", decl.name),
            kit: kit.into(),
            kit_name: kit_name.into(),
            label: decl.label.clone(),
            version: decl.version,
            color: decl.color,
            fields: decl.fields.clone(),
            output: decl.output.clone(),
            renderer: decl.renderer.clone(),
            unused: decl.unused.clone(),
            menu_folders: Vec::new(),
        }
    }

    /// Every kind of the kit `id` with manifest `m`.
    pub fn of_kit(id: &str, m: &crate::kit_manifest::KitManifest) -> Vec<Self> {
        m.materials
            .iter()
            .map(|d| {
                let mut kind = Self::new(id, &m.kit.name, d);
                kind.menu_folders = super::kit_material_menu::menu_folders(m, &kind.id);
                kind
            })
            .collect()
    }

    /// Every value at its default (checked when the kit was loaded).
    pub fn defaults(&self) -> Value {
        let mut out = Map::new();
        for f in &self.fields {
            if let Ok(v) = crate::kit_fields::default_value(f) {
                out.insert(f.key.clone(), v);
            }
        }
        Value::Object(out)
    }

    /// `own` with the defaults of the values it doesn't have.
    pub fn values_of(&self, own: &Value) -> Value {
        let mut all = self.defaults();
        if let (Value::Object(all), Value::Object(own)) = (&mut all, own) {
            all.extend(own.iter().map(|(a, b)| (a.clone(), b.clone())));
        }
        all
    }

    /// What a new layer of this kind saves.
    pub fn item(&self) -> KitItem {
        KitItem {
            kit: self.kit.clone(),
            kind: self.id.clone(),
            version: self.version,
            values: self.defaults(),
            bounds: None,
        }
    }

    /// Refuses a value `key` can't have.
    pub fn check(&self, key: &str, value: &Value) -> Result<()> {
        let field = self
            .field(key)
            .ok_or_else(|| format!("{} has no value {key}", self.label))?;
        crate::kit_fields::check_value(field, value)
    }

    pub fn field(&self, key: &str) -> Option<&MeshOpField> {
        self.fields.iter().find(|f| f.key == key)
    }
}

static KINDS: RwLock<Vec<KitMaterialKind>> = RwLock::new(Vec::new());

/// Replace the table of kit material kinds (the app, when kits load).
pub fn set_kit_material_kinds(kinds: Vec<KitMaterialKind>) {
    *KINDS.write().unwrap_or_else(|e| e.into_inner()) = kinds;
}

impl KitItem {
    /// Whether this is a Material's Shading Model, as its kit says.
    pub fn is_shading_model(&self) -> bool {
        kind(&self.kind).is_some_and(|k| k.renderer.is_some())
    }
}

/// Every kit material kind now in the table.
pub fn kit_material_kinds() -> Vec<KitMaterialKind> {
    KINDS.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The kind with full id `id`, if a turned-on kit has it.
pub fn kind(id: &str) -> Option<KitMaterialKind> {
    KINDS
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|k| k.id == id)
        .cloned()
}

/// The material kinds of every kit in `kits` that `state` has on. Doesn't
/// touch the table: pass the result to [`set_kit_material_kinds`].
pub fn load(kits: &[FoundKit], state: &KitState) -> Vec<KitMaterialKind> {
    kits.iter()
        .filter(|k| state.is_on(k))
        .filter_map(|k| Some((k.id(), k.manifest.as_ref().ok()?)))
        .flat_map(|(id, m)| KitMaterialKind::of_kit(&id, m))
        .collect()
}

/// The kit data of layer `id`, if it is a kit material.
pub fn layer_kit(tree: &ShaderTree, id: NodeId) -> Option<&KitItem> {
    tree.get(id)?.extras.kit.as_deref()
}

/// Add a layer of kit kind `kind` as Add Layer places a Material relative
/// to `selected`: a Material in the kind's stand-in colour, named after
/// the kind, holding its default values. A node kind (#1412) is a Folder
/// instead, which doesn't shade. Returns its id.
pub fn add(
    tree: &mut ShaderTree,
    kind: &KitMaterialKind,
    selected: Option<NodeId>,
) -> Result<NodeId> {
    let new = if kind.output.is_some() {
        NewLayer::Folder
    } else {
        NewLayer::Material
    };
    let id = tree.add(new, selected)?;
    let mut node = tree.get(id).cloned().ok_or("Missing layer")?;
    node.name = tree.unique_name(&kind.label);
    if let NodeKind::Material(m) = &mut node.kind {
        m.diffuse_color = kind.color;
    }
    node.extras.kit = Some(Box::new(kind.item()));
    tree.replace(node)?;
    Ok(id)
}

/// `layer` with value `key` set to `value`, checked against its kind.
pub fn with_value(layer: &Node, key: &str, value: Value) -> Result<Node> {
    let mut node = layer.clone();
    let data = node
        .extras
        .kit
        .as_deref_mut()
        .ok_or("Select a kit material")?;
    let kind = kind(&data.kind).ok_or_else(|| data.needs_text())?;
    kind.check(key, &value)?;
    match &mut data.values {
        Value::Object(values) => {
            if values.get(key) == Some(&value) {
                return Err(format!("{key} is {value} already"));
            }
            values.insert(key.into(), value);
        }
        other => *other = json!({ key: value }),
    }
    Ok(node)
}

/// `item.channel <key> <value>` on a kit material layer whose kind is
/// loaded: the command that sets the value; `None` when `target` isn't
/// such a layer or `key` isn't one of its fields.
pub fn value_command(
    scene: &Scene,
    target: crate::channels::Target,
    key: &str,
    text: &str,
) -> Option<Result<Command>> {
    let crate::channels::Target::Layer(id) = target else {
        return None;
    };
    let layer = scene.shader_tree.get(id)?;
    let data = layer.extras.kit.as_deref()?;
    let field = kind(&data.kind)?.field(key)?.clone();
    Some(
        crate::kits::kit_items::parse_value(&field, text)
            .and_then(|v| with_value(layer, key, v))
            .map(|node| {
                Command::ShaderTree(crate::shader_tree::ShaderTreeEdit::Replace {
                    node,
                    continuing: false,
                })
            }),
    )
}

/// `item.channel <key> ?` on a kit material layer: the value
/// [`value_command`] sets, as text.
pub fn value_text(scene: &Scene, target: crate::channels::Target, key: &str) -> Option<String> {
    let crate::channels::Target::Layer(id) = target else {
        return None;
    };
    let data = scene.shader_tree.get(id)?.extras.kit.as_deref()?;
    data.value_text(key).or_else(|| {
        let filled = KitItem {
            values: full_values(data),
            ..data.clone()
        };
        filled.value_text(key)
    })
}

/// A kit material's values with its kind's defaults filled in for values
/// a newer kind added (as the snapshot gives them).
fn full_values(data: &KitItem) -> Value {
    let mut values = kind(&data.kind).map_or(Value::Null, |d| d.defaults());
    match (&mut values, &data.values) {
        (Value::Object(all), Value::Object(own)) => {
            all.extend(own.iter().map(|(a, b)| (a.clone(), b.clone())));
        }
        _ => values = data.values.clone(),
    }
    values
}

/// Every enabled kit material in `tree` for the snapshot, by layer id:
/// name, kit, kind, version and values.
pub fn snapshot(tree: &ShaderTree) -> Value {
    let mut out = Map::new();
    for node in &tree.nodes {
        let Some(data) = node.extras.kit.as_deref() else {
            continue;
        };
        out.insert(
            node.id.to_string(),
            json!({
                "name": node.name,
                "kit": data.kit,
                "kind": data.kind,
                "version": data.version,
                "values": full_values(data),
                "enabled": node.layer.enable,
                "opacity": node.layer.opacity,
                // #1412: a node kind's layer, and the kit nodes wired
                // into this layer's ports (field key to layer id).
                "node": tree.is_kit_node(node.id),
                "links": tree.kit_links(node.id),
            }),
        );
    }
    Value::Object(out)
}

/// The topmost enabled kit material reaching `ctx` (every Material Group
/// around it matches), as the polygon's renderer-owned material.
pub fn topmost(tree: &ShaderTree, ctx: &crate::shader_eval::Context) -> Option<NodeId> {
    tree.rows(&|_| false)
        .into_iter()
        .map(|(n, _)| n)
        .find(|n| {
            n.extras.kit.is_some()
                && matches!(n.kind, NodeKind::Material(_))
                && n.layer.enable
                && ancestors_enabled(tree, n)
                && tree.layer_applies(n.id, ctx)
        })
        .map(|n| n.id)
}

impl ShaderTree {
    /// [`topmost`] and [`snapshot`] as methods, so the scene snapshot
    /// (command_registry) asks the tree instead of naming the kits area
    /// (docs/AREA_DEPENDENCIES.md).
    pub fn kit_material_at(&self, ctx: &crate::shader_eval::Context) -> Option<NodeId> {
        topmost(self, ctx)
    }

    pub fn kit_layers_snapshot(&self) -> Value {
        snapshot(self)
    }

    /// The kit to show beside kit layer `id`'s name: the kit's name, or its
    /// id when it isn't turned on. `None` on Operandi's own layers and when
    /// the layer's name says it already ("Octane Noise").
    pub fn kit_name_of(&self, id: NodeId) -> Option<String> {
        let node = self.get(id)?;
        let data = node.extras.kit.as_deref()?;
        let kinds = KINDS.read().unwrap_or_else(|e| e.into_inner());
        let kind = kinds.iter().find(|k| k.kit == data.kit);
        let kit = kind.map_or(&data.kit, |k| &k.kit_name);
        (!crate::shader_tree::names_kit(&node.name, kit)).then(|| kit.clone())
    }

    /// Kit layer `id`'s loaded kind (#1412: the board asks the tree, so
    /// `nodes` doesn't name the kits area). `Err` says why there is none.
    pub fn kit_layer_kind(&self, id: NodeId) -> std::result::Result<KitMaterialKind, String> {
        let node = self.get(id).ok_or("That layer no longer exists")?;
        let data = node
            .extras
            .kit
            .as_deref()
            .ok_or_else(|| format!("{} isn't a kit layer", node.name))?;
        kind(&data.kind).ok_or_else(|| data.needs_text())
    }

    /// Every turned-on kit's material kinds, for the board's Add list.
    pub fn kit_kinds() -> Vec<KitMaterialKind> {
        kit_material_kinds()
    }
}

/// Whether every layer around `node` is switched on.
fn ancestors_enabled(tree: &ShaderTree, node: &Node) -> bool {
    let mut at = node.parent;
    for _ in 0..=tree.nodes.len() {
        let Some(n) = at.and_then(|a| tree.get(a)) else {
            return true;
        };
        if !n.layer.enable {
            return false;
        }
        at = n.parent;
    }
    true
}
