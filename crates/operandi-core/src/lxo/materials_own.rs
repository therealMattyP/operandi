//! Basic materials in the LXO files Operandi writes, and back out of them
//! (LXM-01..17, measured 2026-12-23). Only what was measured is written:
//! Material Groups by polygon tag, their Materials, the Base Material, one
//! shader and one Final Color output. The rest is named in the notes.
//!
//! The writer and the reader share [`fields`], so they can't drift apart.
//! Files from other programs go through `shading_import.rs` instead.
use super::export::{Bytes, text};
use super::lxe::Value;
use crate::Result;
use crate::shader_tree::{
    BlendMode, GroupMask, ItemMask, Layer, MaterialChannels, Node, NodeKind, OutputEffect,
    ShaderTree, ShadingModel, TagMask, TagType,
};
use std::collections::{BTreeMap, BTreeSet};

/// The item kinds this module writes, besides the render item.
pub(super) const KINDS: [&str; 4] = ["mask", "advancedMaterial", "defaultShader", "renderOutput"];
const OPACITY: &str = "opacity";
const ENABLE: &str = "enable";
const MODEL: &str = "brdfType";

/// One setting's place in a Material and how the file holds it.
enum Field<'a> {
    Number(&'a mut f64),
    /// Degrees here, radians in the file.
    Angle(&'a mut f64),
    Switch(&'a mut bool),
}

/// The measured settings: file channel, panel row, value.
fn fields(m: &mut MaterialChannels) -> Vec<(&'static str, &'static str, Field<'_>)> {
    use Field::*;
    let [dr, dg, db] = &mut m.diffuse_color;
    let [sr, sg, sb] = &mut m.specular_color;
    let [tr, tg, tb] = &mut m.transparent_color;
    let [lr, lg, lb] = &mut m.luminous_color;
    let [ur, ug, ub] = &mut m.subsurface_color;
    vec![
        ("diffCol.R", "Diffuse Color", Number(dr)),
        ("diffCol.G", "Diffuse Color", Number(dg)),
        ("diffCol.B", "Diffuse Color", Number(db)),
        ("diffAmt", "Diffuse Amount", Number(&mut m.diffuse_amount)),
        ("specCol.R", "Specular Color", Number(sr)),
        ("specCol.G", "Specular Color", Number(sg)),
        ("specCol.B", "Specular Color", Number(sb)),
        ("specAmt", "Specular Amount", Number(&mut m.specular_amount)),
        ("rough", "Roughness", Number(&mut m.roughness)),
        ("metallic", "Metallic", Number(&mut m.metallic)),
        ("tranCol.R", "Transparent Color", Number(tr)),
        ("tranCol.G", "Transparent Color", Number(tg)),
        ("tranCol.B", "Transparent Color", Number(tb)),
        (
            "tranAmt",
            "Transparent Amount",
            Number(&mut m.transparent_amount),
        ),
        ("lumiCol.R", "Luminous Color", Number(lr)),
        ("lumiCol.G", "Luminous Color", Number(lg)),
        ("lumiCol.B", "Luminous Color", Number(lb)),
        (
            "radiance",
            "Luminous Intensity",
            Number(&mut m.luminous_intensity),
        ),
        ("subsCol.R", "Subsurface Color", Number(ur)),
        ("subsCol.G", "Subsurface Color", Number(ug)),
        ("subsCol.B", "Subsurface Color", Number(ub)),
        (
            "subsAmt",
            "Subsurface Amount",
            Number(&mut m.subsurface_amount),
        ),
        ("smooth", "Smoothing", Number(&mut m.smoothing)),
        ("smAngle", "Smoothing Angle", Angle(&mut m.smoothing_angle)),
        ("dblSided", "Double Sided", Switch(&mut m.double_sided)),
    ]
}

/// LXM-07: the shading models' words.
fn model_word(model: ShadingModel) -> &'static str {
    match model {
        ShadingModel::Traditional => "blinn",
        ShadingModel::EnergyConserving => "ashikhmin",
        ShadingModel::PhysicallyBased => "gtr",
        ShadingModel::Principled => "principled",
    }
}

/// Every channel name the setup action needs for these items.
pub(super) fn channel_names() -> Vec<&'static str> {
    let mut material = MaterialChannels::default();
    let names = fields(&mut material).into_iter().map(|(name, _, _)| name);
    names.chain([MODEL, ENABLE, OPACITY]).collect()
}

/// Whether the setup action may set `channel` on an item of `kind`.
pub(super) fn allows(kind: &str, channel: &str) -> bool {
    match kind {
        "mask" => matches!(channel, OPACITY | ENABLE),
        "advancedMaterial" => channel_names().contains(&channel),
        _ => false,
    }
}

/// An item to write.
struct Out {
    kind: &'static str,
    name: String,
    id: u32,
    parent: u32,
    order: u32,
    /// Texts of the ITEM chunk (LXM-02).
    texts: Vec<(&'static str, String)>,
    layer: Layer,
    material: Option<MaterialChannels>,
}

/// The items below the render item, bottom to top under each parent.
pub(super) struct Shading(Vec<Out>);

impl Shading {
    /// `render`: the render item's id; the items take the ids after it.
    /// `labels`: the file's tags of a material, where they aren't its name.
    pub(super) fn plan(
        tree: &ShaderTree,
        labels: &BTreeMap<String, BTreeSet<String>>,
        render: u32,
        notes: &mut Vec<String>,
    ) -> Self {
        let mut plan = Plan {
            out: Vec::new(),
            next: render,
            left_out: Vec::new(),
        };
        let mut order = 0;
        // The tree lists top to bottom, the file bottom to top (LXM-01).
        let roots: Vec<&Node> = tree.children(None).collect();
        for node in roots.into_iter().rev() {
            match &node.kind {
                NodeKind::Material(m) => {
                    plan.material(node, m, render, order);
                    order += 1;
                }
                NodeKind::Group(g) if writable(node, g) => {
                    let TagMask::Name(tag) = &g.tag else { continue };
                    let own = BTreeSet::from([tag.clone()]);
                    for label in labels.get(tag).unwrap_or(&own) {
                        plan.group(tree, node, label, render, order);
                        order += 1;
                    }
                }
                NodeKind::Shader(s) if *s == Default::default() => {}
                NodeKind::RenderOutput(OutputEffect::FinalColor | OutputEffect::Alpha)
                    if !tree.outputs.contains_key(&node.id) => {}
                _ => plan.left_out.push(node.name.clone()),
            }
        }
        // LXM-13, LXM-15: always a shader and an output, above the masks.
        for (kind, name, effect) in [
            ("defaultShader", "Base Shader", "fullShade"),
            ("renderOutput", "Final Color Output", "shade.color"),
        ] {
            let item = plan.item(kind, name.into(), render, order);
            item.texts.push(("effect", effect.into()));
            order += 1;
        }
        if !plan.left_out.is_empty() {
            let mut seen = BTreeSet::new();
            plan.left_out.retain(|line| seen.insert(line.clone()));
            notes.push(format!(
                "Shader Tree layers and settings not exported: {}",
                plan.left_out.join("; ")
            ));
        }
        Self(plan.out)
    }

    pub(super) fn write_items(&self, body: &mut Bytes) -> Result<()> {
        for item in &self.0 {
            let mut p = Bytes::default();
            p.s0(item.kind);
            p.s0(&text(&item.name));
            p.u32(item.id);
            let mut s = Bytes::default();
            s.s0("parent");
            s.u32(item.parent);
            s.u32(item.order);
            p.sub(b"LINK", &s)?;
            for (channel, value) in &item.texts {
                let mut s = Bytes::default();
                s.s0(channel);
                s.s0(&text(value));
                p.sub(b"CHNS", &s)?;
            }
            body.chunk(b"ITEM", &p)?;
        }
        Ok(())
    }

    /// The items' values in the setup action. `channel` finds a name's
    /// place in CHNM.
    pub(super) fn write_values(
        &self,
        action: &mut Bytes,
        channel: &dyn Fn(&str) -> u32,
    ) -> Result<()> {
        let value = |p: &mut Bytes, name: &str, kind: u16, put: &dyn Fn(&mut Bytes)| {
            let mut s = Bytes::default();
            s.vx(channel(name));
            s.u16(kind);
            s.vx(0);
            put(&mut s);
            p.sub(b"CHAN", &s)
        };
        for item in &self.0 {
            // The shader and the output keep the values they get on opening.
            if !matches!(item.kind, "mask" | "advancedMaterial") {
                continue;
            }
            let mut s = Bytes::default();
            s.u32(item.id);
            action.sub(b"ITEM", &s)?;
            // LXM-04: every setting, since the ones left out don't open as
            // a new material has them.
            if let Some(mut m) = item.material.clone() {
                let word = model_word(m.shading_model);
                value(action, MODEL, 3, &|s| s.s0(word))?;
                for (name, _, field) in fields(&mut m) {
                    match field {
                        Field::Number(v) => value(action, name, 2, &|s| s.f32(*v))?,
                        Field::Angle(v) => value(action, name, 2, &|s| s.f32(v.to_radians()))?,
                        Field::Switch(b) => value(action, name, 1, &|s| s.i32(i32::from(*b)))?,
                    }
                }
            }
            let on = i32::from(item.layer.enable);
            value(action, ENABLE, 1, &|s| s.i32(on))?;
            value(action, OPACITY, 2, &|s| s.f32(item.layer.opacity))?;
        }
        Ok(())
    }
}

/// A group the spec covers: one polygon material tag on every item.
fn writable(node: &Node, g: &GroupMask) -> bool {
    node.extras.reference.is_none()
        && matches!(&g.tag, TagMask::Name(tag) if !crate::material::is_default_name(tag))
        && *g
            == GroupMask {
                tag_type: TagType::Material,
                item: ItemMask::All,
                tag: g.tag.clone(),
                ..Default::default()
            }
}

struct Plan {
    out: Vec<Out>,
    /// The last id given out.
    next: u32,
    left_out: Vec<String>,
}

impl Plan {
    fn item(&mut self, kind: &'static str, name: String, parent: u32, order: u32) -> &mut Out {
        self.next += 1;
        self.out.push(Out {
            kind,
            name,
            id: self.next,
            parent,
            order,
            texts: Vec::new(),
            layer: Layer::default(),
            material: None,
        });
        self.out.last_mut().expect("just added")
    }

    fn group(&mut self, tree: &ShaderTree, node: &Node, tag: &str, render: u32, order: u32) {
        self.note_layer(node);
        let mask = self.item("mask", String::new(), render, order);
        mask.texts = vec![("ptyp", "Material".into()), ("ptag", tag.into())];
        mask.layer = node.layer.clone();
        let id = mask.id;
        let mut inside = 0;
        let children: Vec<&Node> = tree.children(Some(node.id)).collect();
        for child in children.into_iter().rev() {
            if let NodeKind::Material(m) = &child.kind {
                self.material(child, m, id, inside);
                inside += 1;
            } else {
                let line = format!("{} in {}", child.name, node.name);
                self.left_out.push(line);
            }
        }
    }

    fn material(&mut self, node: &Node, m: &MaterialChannels, parent: u32, order: u32) {
        self.note_layer(node);
        let mut own = m.clone();
        let mut written: BTreeSet<&str> = fields(&mut own)
            .into_iter()
            .map(|(_, row, _)| row)
            .collect();
        // The viewport's own switch isn't part of the surface, and the two
        // distances do nothing without a texture, which has its own note.
        written.extend(["GL Display", "Bump Amplitude", "Displacement Distance"]);
        let mut fresh = MaterialChannels::default();
        let changed: Vec<&str> = own
            .channels()
            .into_iter()
            .zip(fresh.channels())
            .filter(|((name, a), (_, b))| !written.contains(name) && !a.same(b))
            .map(|((name, _), _)| name)
            .collect();
        if !changed.is_empty() {
            let line = format!("{}: {}", node.name, changed.join(", "));
            self.left_out.push(line);
        }
        let item = self.item("advancedMaterial", node.name.clone(), parent, order);
        item.layer = node.layer.clone();
        item.material = Some(m.clone());
    }

    /// Layer settings nothing was measured for.
    fn note_layer(&mut self, node: &Node) {
        if node.layer.blend != BlendMode::Normal {
            self.left_out.push(format!("{}: Blend Mode", node.name));
        }
        if node.layer.invert {
            self.left_out.push(format!("{}: Invert", node.name));
        }
    }
}

/// One of these items as a file has it.
#[derive(Default)]
pub(super) struct Found {
    pub(super) kind: String,
    pub(super) name: String,
    /// (parent, index from the bottom)
    pub(super) parent: Option<(u32, u32)>,
    pub(super) texts: BTreeMap<String, String>,
}

/// The Shader Tree of a file we wrote. `None` when it has no materials:
/// the ones from before 2026-12-23.
pub(super) fn read(
    items: &BTreeMap<u32, Found>,
    render: Option<u32>,
    values: &BTreeMap<u32, BTreeMap<String, Value>>,
) -> Result<Option<ShaderTree>> {
    if !items.values().any(|i| i.kind == "advancedMaterial") {
        return Ok(None);
    }
    // Top to bottom, as the tree lists them.
    let under = |parent: u32| {
        let mut found: Vec<_> = items
            .iter()
            .filter(|(_, i)| i.parent.is_some_and(|(p, _)| p == parent))
            .collect();
        found.sort_by_key(|(id, i)| std::cmp::Reverse((i.parent, **id)));
        found
    };
    let mut tree = ShaderTree::default();
    let empty = BTreeMap::new();
    let mut top = Vec::new();
    for (id, item) in render.map(under).unwrap_or_default() {
        let own = values.get(id).unwrap_or(&empty);
        match item.kind.as_str() {
            "advancedMaterial" => top.push(material(&mut tree, None, item, own)),
            "mask" => {
                let tag = item.texts.get("ptag").cloned().unwrap_or_default();
                let group = Node {
                    id: tree.next_id,
                    parent: None,
                    name: tag.clone(),
                    layer: layer(own),
                    kind: NodeKind::Group(GroupMask {
                        tag: TagMask::Name(tag),
                        ..Default::default()
                    }),
                    extras: Default::default(),
                };
                tree.next_id += 1;
                let parent = Some(group.id);
                top.push(group);
                for (id, item) in under(*id) {
                    if item.kind == "advancedMaterial" {
                        let own = values.get(id).unwrap_or(&empty);
                        top.push(material(&mut tree, parent, item, own));
                    }
                }
            }
            _ => {}
        }
    }
    // The file's bottom Material is the Base Material: it keeps the default
    // one's id, so an untouched one reads as the default tree.
    let base = tree.nodes.iter().position(is_material).expect("a default");
    if let Some(at) = top
        .iter()
        .rposition(|n: &Node| n.parent.is_none() && is_material(n))
    {
        top[at].id = tree.nodes[base].id;
        tree.nodes.remove(base);
    }
    let above = tree.nodes.len().min(base);
    tree.nodes.splice(above..above, top);
    tree.validate()?;
    Ok(Some(tree))
}

fn is_material(n: &Node) -> bool {
    matches!(n.kind, NodeKind::Material(_))
}

fn number(own: &BTreeMap<String, Value>, name: &str) -> Option<f64> {
    match own.get(name) {
        Some(Value::Float(v)) => Some(*v),
        _ => None,
    }
}

fn layer(own: &BTreeMap<String, Value>) -> Layer {
    Layer {
        enable: number(own, ENABLE) != Some(0.),
        opacity: number(own, OPACITY).unwrap_or(1.).clamp(0., 1.),
        ..Default::default()
    }
}

fn material(
    tree: &mut ShaderTree,
    parent: Option<u64>,
    item: &Found,
    own: &BTreeMap<String, Value>,
) -> Node {
    let mut m = MaterialChannels::default();
    for (name, _, field) in fields(&mut m) {
        let Some(v) = number(own, name) else { continue };
        match field {
            Field::Number(to) => *to = v,
            Field::Angle(to) => *to = v.to_degrees(),
            Field::Switch(to) => *to = v != 0.,
        }
    }
    if let Some(Value::Text(word)) = own.get(MODEL)
        && let Some(model) = ShadingModel::ALL.iter().find(|m| model_word(**m) == word)
    {
        m.shading_model = *model;
    }
    // 180 degrees comes back a hair over from single precision.
    for (_, mut channel) in m.channels() {
        channel.clamp_into_range();
    }
    let id = tree.next_id;
    tree.next_id += 1;
    Node {
        id,
        parent,
        name: item.name.clone(),
        layer: layer(own),
        kind: NodeKind::Material(Box::new(m)),
        extras: Default::default(),
    }
}
