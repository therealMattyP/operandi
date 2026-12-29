//! Texture layers of a scene's Render tree, with their pictures and
//! Texture Locators (LSS-08, LSS-09, LSS-11). `shading_import.rs` walks the
//! tree and asks for one layer at a time; the layers themselves are
//! converted by the material preset converter (`preset/lxp.rs`), which
//! reads the same item types and channels.
//!
//! A layer Operandi can't show is left out with a reason, never replaced by
//! something similar. A setting whose stored form isn't measured yet
//! (docs/questions/lxo-texture-layers.md) keeps Operandi's starting value
//! and is counted in the import report when the file changed it.
use super::actions::Layer as ActionLayer;
use super::phase1::{Extras, RawItem, Value, item_transform, transform_stacks};
use super::preset_items::{Envelope, GradientChannel, PresetItem, PresetItems};
use super::render_pass_import::pass_layers;
use super::wire::{Chunk, Reader};
use super::{Candidate, Control, Error, Report, Result};
use crate::Scene;
use crate::preset::lxp::{self, ImageSearch, LAYER_TYPES, MATERIAL_TYPES, linked, resolve_image};
use crate::scene::Transform;
use crate::scene_items::transform_stack::TransformStack;
use crate::shader_tree::{Layer, Node, NodeKind, TextureLayer, TextureSource};
use crate::texture_locator::{TextureItem, TextureLocator, clamp_size};
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::{FRAC_PI_4, PI};
use std::path::{Path, PathBuf};

/// The item type of a Texture Locator, and of a still picture.
const LOCATOR: &str = "txtrLocator";
const PICTURE: &str = "videoStill";
/// What every picture and movie clip type starts with.
const CLIP_PREFIX: &str = "video";
/// The graph of a channel driven by another channel (LXA-70).
const DRIVEN_GRAPH: &str = "chanLinks";
/// Strings per file reference in an `IASS` chunk (LSS-09).
const REFERENCE_STRINGS: usize = 5;

/// One file a scene refers to: whose channel names it, and where it was.
#[derive(Clone, Debug)]
pub(super) struct FileReference {
    unique_name: String,
    kind: String,
    path: String,
}

/// Reads the file references of an `IASS` chunk (LSS-09). One that doesn't
/// fit the known layout ends the list: its pictures are then looked for by
/// their own names, and reported when that fails too.
pub(super) fn file_references(ch: &Chunk<'_>, c: &mut Control<'_>) -> Result<Vec<FileReference>> {
    let mut out = Vec::new();
    let mut r = Reader::new(ch.data, ch.offset);
    if !matches!(r.id(), Ok(id) if id == *b"FLAT") || r.u16().is_err() {
        return Ok(out);
    }
    while !r.done() {
        let mut strings: [String; REFERENCE_STRINGS] = Default::default();
        for s in &mut strings {
            match r.text(c) {
                Ok((text, _)) => *s = text,
                Err(e) if e.category == "resource_limit" => return Err(e),
                Err(_) => return Ok(out),
            }
        }
        let [unique_name, channel, kind, _, path] = strings;
        if channel == "filename" {
            c.charge(size_of::<FileReference>())?;
            out.push(FileReference {
                unique_name,
                kind,
                path,
            });
        }
    }
    Ok(out)
}

/// The parts of a path written on any system.
fn parts(path: &str) -> impl DoubleEndedIterator<Item = &str> {
    path.split(['/', '\\'])
        .filter(|p| !p.is_empty() && *p != ".")
}

/// The absolute path the scene recorded for `clip`, when exactly one of its
/// references fits: it ends in the clip's own path, and carries the clip's
/// name (`swatch:videoStill001`) when more than one does.
fn recorded_path<'a>(files: &'a [FileReference], clip: &RawItem, name: &str) -> Option<&'a str> {
    let wanted = parts(name).next_back()?;
    let fits =
        |f: &&FileReference| f.kind == clip.kind && parts(&f.path).next_back() == Some(wanted);
    let label = clip.visible_name.as_deref().unwrap_or(&clip.name);
    let named = |f: &&FileReference| {
        f.unique_name
            .rsplit_once(':')
            .is_some_and(|(name, _)| name == label)
    };
    let only = |found: BTreeSet<&'a str>| (found.len() == 1).then(|| found.into_iter().next())?;
    only(files.iter().filter(fits).map(|f| f.path.as_str()).collect()).or_else(|| {
        only(
            files
                .iter()
                .filter(fits)
                .filter(named)
                .map(|f| f.path.as_str())
                .collect(),
        )
    })
}

/// Whether an item under Render is a texture layer: a type the converter
/// knows, or another type that drives an effect (a plug-in's).
pub(super) fn is_texture(item: &RawItem) -> bool {
    let kind = item.kind.as_str();
    LAYER_TYPES.contains(&kind)
        || (item.channels.contains_key("effect")
            && !MATERIAL_TYPES.contains(&kind)
            && !matches!(kind, "mask" | "defaultShader" | "renderOutput"))
}

/// Whether a layer outside the surface tree counts as a texture there: a
/// type the converter knows, or a plug-in's. (Every scene has the plain
/// environment and light materials.)
pub(super) fn is_picture_or_pattern(item: &RawItem) -> bool {
    LAYER_TYPES.contains(&item.kind.as_str()) || (item.kind.contains('.') && is_texture(item))
}

/// Built-in values that differ from what the converter starts with
/// (LTL-03, LTL-101): type, channel, value.
const BUILT_IN: [(&str, &str, f64); 10] = [
    (LOCATOR, "projAxis", 2.),
    ("constant", "color.R", 0.),
    ("constant", "color.G", 0.),
    ("constant", "color.B", 0.),
    ("wood", "color1.R", 0.4),
    ("wood", "color1.G", 0.25),
    ("wood", "color1.B", 0.1),
    ("wood", "color2.R", 0.6),
    ("wood", "color2.G", 0.45),
    ("wood", "color2.B", 0.3),
];
/// Channels that are plain text, which the item record holds (LTL-02), and
/// the two the Texture Locator falls back to it for (LTL-03).
const FROM_ITEM: [&str; 5] = ["effect", "param", "uvMap", "projType", "projAxis"];

/// `item` with the values that count in the scene: the action list's,
/// then the built-in ones; the item record's numbers, choices and switches
/// are ignored (LTL-01, LTL-100). A channel some render pass changes keeps
/// the item record's, which has the active pass applied (LRP-08).
fn settled(item: &RawItem, extras: &Extras) -> RawItem {
    let actions = &extras.actions;
    let passes = pass_layers(extras);
    let in_pass = |channel: &str| {
        let changes = |l: &ActionLayer| {
            l.records
                .get(&item.id)
                .is_some_and(|r| r.contains_key(channel))
        };
        passes.iter().any(|(_, layer)| changes(layer))
    };
    // The scene layer is a pass's when it stood in for a missing one.
    let scene = (actions.scene_named || actions.stand_in.is_none()).then_some(&actions.scene);
    let listed: Vec<_> = [Some(&actions.setup), scene]
        .into_iter()
        .flatten()
        .filter_map(|layer| layer.records.get(&item.id))
        .collect();
    let mut out = item.clone();
    let kind = item.kind.as_str();
    if kind == LOCATOR || LAYER_TYPES.contains(&kind) {
        out.channels.retain(|name, _| {
            FROM_ITEM.contains(&name.as_str())
                || in_pass(name)
                || listed.iter().any(|records| records.contains_key(name))
        });
    }
    for (name, record) in listed.into_iter().flatten() {
        let text = matches!(name.as_str(), "effect" | "param" | "uvMap");
        if let Some(value) = record.value.as_ref().filter(|_| !text && !in_pass(name)) {
            out.channels.insert(name.clone(), value.clone());
        }
    }
    for (_, channel, value) in BUILT_IN.iter().filter(|(of, ..)| *of == kind) {
        out.channels
            .entry((*channel).into())
            .or_insert(Value::Number(*value));
    }
    out
}

/// The file's items that texture layers are made from, in the preset
/// converter's form.
#[derive(Default)]
pub(super) struct Source {
    /// The texture items as the file has them, with the values that count.
    settled: BTreeMap<u32, RawItem>,
    items: PresetItems,
    /// The item each Texture Locator follows (LTL-21).
    parents: BTreeMap<u32, u32>,
    /// Where each Texture Locator is.
    places: BTreeMap<u32, (Transform, Option<TransformStack>)>,
    /// The group items holding nothing but Texture Locators.
    groups: BTreeSet<u32>,
    search: ImageSearch,
    /// Items with a keyed setting, and with one another channel drives.
    keyed: BTreeSet<u32>,
    driven: BTreeSet<u32>,
    /// The transform items of each Texture Locator.
    transforms: BTreeMap<u32, Vec<u32>>,
}

/// What converting the layers made besides the layers.
#[derive(Clone, Default)]
pub(super) struct Made {
    /// Holds only the pictures.
    images: Scene,
    /// Layer id → its locator item in the file (`None`: the file has none)
    /// and settings.
    locators: BTreeMap<u64, (Option<u32>, TextureLocator)>,
}

impl Source {
    pub(super) fn new(
        items: &BTreeMap<u32, RawItem>,
        extras: &Extras,
        report: &mut Report,
        c: &mut Control<'_>,
    ) -> Result<Self> {
        if !items.values().any(is_texture) {
            return Ok(Self::default());
        }
        let mut source = Self {
            search: ImageSearch {
                folder: c.folder.clone().unwrap_or_default(),
                roots: c.picture_roots.clone(),
            },
            ..Self::default()
        };
        for item in items.values() {
            let kind = item.kind.as_str();
            if is_texture(item) || kind == LOCATOR || kind.starts_with(CLIP_PREFIX) {
                let values = settled(item, extras);
                let mut converted = preset_item(&values, c)?;
                converted.gradients = gradients(item, extras);
                if is_texture(item) {
                    source.settled.insert(item.id, values);
                }
                if kind == PICTURE {
                    source.find_picture(item, &mut converted, extras, c);
                }
                for g in &converted.gradients {
                    source.envelope(g.envelope, extras, c)?;
                }
                source.items.items.insert(item.id, converted);
            }
        }
        source.place_locators(items, report);
        for (id, records) in &extras.actions.scene.records {
            if records.values().any(|r| r.envelope.is_some()) {
                source.keyed.insert(*id);
            }
        }
        for link in extras.clinks.iter().filter(|l| l.graph == DRIVEN_GRAPH) {
            source.driven.insert(link.to);
        }
        Ok(source)
    }

    /// `item` with the values that count in the scene, when it is a
    /// texture layer; any other item as it is.
    pub(super) fn settled<'a>(&'a self, item: &'a RawItem) -> &'a RawItem {
        self.settled.get(&item.id).unwrap_or(item)
    }

    /// The clip's file name becomes the picture's full path: beside the
    /// scene, where the scene last saw it, then under the content folders
    /// (LSS-09). One found nowhere keeps the most telling path it has.
    fn find_picture(
        &self,
        clip: &RawItem,
        converted: &mut PresetItem,
        extras: &Extras,
        c: &Control<'_>,
    ) {
        let Some(name) = converted.text("filename").map(str::to_owned) else {
            return;
        };
        let recorded = recorded_path(&extras.files, clip, &name);
        let beside = c
            .folder
            .as_ref()
            .map(|folder| folder.join(parts(&name).collect::<PathBuf>()))
            .filter(|_| !Path::new(&name).is_absolute());
        let found = beside
            .clone()
            .filter(|p| p.is_file())
            .or_else(|| recorded.map(PathBuf::from).filter(|p| on_disk(p)))
            .or_else(|| resolve_image(&name, &self.search, &on_disk));
        let path = match (found, recorded, beside) {
            (Some(found), ..) => found.to_string_lossy().into_owned(),
            (None, Some(recorded), _) => recorded.to_owned(),
            (None, None, Some(beside)) => beside.to_string_lossy().into_owned(),
            (None, None, None) => name,
        };
        converted
            .channels
            .insert("filename".into(), super::Value::Text(path));
    }

    fn envelope(&mut self, id: u32, extras: &Extras, c: &mut Control<'_>) -> Result<()> {
        if let Some(e) = extras.envelopes.get(&id)
            && !self.items.envelopes.contains_key(&id)
        {
            c.charge(e.keys.len() * size_of::<(f64, f64)>())?;
            let keys = e.keys.iter().map(|k| (k.time, k.value)).collect();
            self.items.envelopes.insert(id, Envelope { keys });
        }
        Ok(())
    }

    /// Where the Texture Locators are, and which groups hold only them.
    fn place_locators(&mut self, items: &BTreeMap<u32, RawItem>, report: &mut Report) {
        let stacks = transform_stacks(items);
        let mut mixed = BTreeSet::new();
        for item in items.values() {
            let parent = item.link("parent");
            if item.kind != LOCATOR {
                mixed.extend(parent);
                continue;
            }
            match parent.and_then(|p| items.get(&p)) {
                Some(p) if p.kind == "groupLocator" => {
                    self.groups.insert(p.id);
                }
                // World Transforms off: the locator's own place only.
                Some(p) if self.follows_parents(item.id) => {
                    self.parents.insert(item.id, p.id);
                }
                _ => {}
            }
            let stack = stacks.get(&item.id).map_or(&[][..], |s| s);
            self.places.insert(item.id, item_transform(stack, report));
            let ids = stack.iter().map(|(_, t)| t.id).collect();
            self.transforms.insert(item.id, ids);
        }
        self.groups.retain(|g| !mixed.contains(g));
    }

    fn follows_parents(&self, locator: u32) -> bool {
        let locator = self.items.items.get(&locator);
        locator.is_none_or(|l| lxp::flag(l, "worldXfrm", true))
    }

    /// Counts what one imported layer had that didn't come along.
    fn report_unread(&self, item: u32, report: &mut Report) {
        let Some(layer) = self.items.items.get(&item) else {
            return;
        };
        let locator = linked(&self.items, item, LOCATOR);
        let clip = (layer.kind == "imageMap")
            .then(|| linked(&self.items, item, PICTURE))
            .flatten();
        let own = match layer.kind.as_str() {
            "imageMap" => IMAGE_UNREAD,
            "occlusion" => OCCLUSION_UNREAD,
            _ => &[],
        };
        for (owner, settings) in [
            (Some(layer), own),
            (locator, LOCATOR_UNREAD),
            (clip, CLIP_UNREAD),
        ] {
            let Some(owner) = owner else { continue };
            for (channel, usual, label) in settings {
                let idle =
                    *channel == OFFSET_STRENGTH && is_usual(owner, "randOffset", &Word("none"));
                if !idle && !is_usual(owner, channel, usual) {
                    report.omit(format!("{label} on texture layers (not read yet)"));
                }
            }
        }
        let mut ids = vec![item];
        ids.extend(clip.map(|c| c.id));
        if let Some(l) = locator {
            ids.push(l.id);
            ids.extend(self.transforms.get(&l.id).into_iter().flatten());
        }
        if ids.iter().any(|id| self.keyed.contains(id)) {
            report.omit("texture layers with keys (they keep their saved values)");
        }
        if ids.iter().any(|id| self.driven.contains(id)) {
            report.omit("texture layers driven by other channels (they keep their saved values)");
        }
    }
}

/// `path` names a picture that is there. A relative one would be looked
/// for in whatever folder the app runs in, so it never counts.
fn on_disk(path: &Path) -> bool {
    path.is_absolute() && path.is_file()
}

/// A setting's usual stored value.
enum Usual {
    Number(f64),
    Word(&'static str),
}
use Usual::{Number, Word};
/// (channel, usual value, name in the report).
type Unread = (&'static str, Usual, &'static str);

/// Settings whose meaning isn't measured, or that Operandi doesn't show.
const LOCATOR_UNREAD: &[Unread] = &[
    (OFFSET_STRENGTH, Number(0.), "Random Texture Offsets"),
    ("useRealSize", Number(0.), "Use Real World Size"),
    ("overscan", Number(0.), "Overscan"),
    (
        "triplanarBlending",
        Number(0.),
        "Triplanar Blending Hardness",
    ),
];
const IMAGE_UNREAD: &[Unread] = &[
    ("sourceLow", Number(0.), "Source Low"),
    ("sourceHigh", Number(-1.), "Source High"),
];
const OCCLUSION_UNREAD: &[Unread] = &[
    ("minAngle", Number(0.), "Occlusion angle limits"),
    ("maxAngle", Number(FRAC_PI_4), "Occlusion angle limits"),
    ("cutoff", Number(PI / 18.), "Occlusion angle limits"),
    ("varAmp", Number(0.), "Occlusion variance"),
];
/// Does nothing while Random Texture Offsets is none (LTL-110).
const OFFSET_STRENGTH: &str = "textureOffsetAmplitude";
const CLIP_UNREAD: &[Unread] = &[("udim", Number(1001.), "UDIM")];

fn is_usual(item: &PresetItem, channel: &str, usual: &Usual) -> bool {
    let Some(value) = item.channels.get(channel) else {
        return true;
    };
    match usual {
        // Stored as 32-bit numbers.
        Number(n) => value.number().is_none_or(|v| (v - n).abs() < 1e-6),
        Word(w) => value.text().is_none_or(|t| t.is_empty() || t == *w),
    }
}

/// `item` in the preset converter's form, without its gradients.
pub(super) fn preset_item(item: &RawItem, c: &mut Control<'_>) -> Result<PresetItem> {
    let mut channels = BTreeMap::new();
    for (key, value) in &item.channels {
        let text_bytes = match value {
            Value::Number(_) => 0,
            Value::Text(text) => text.len(),
        };
        c.charge(3 * size_of::<(String, super::Value)>() + key.len() + text_bytes)?;
        let value = match value {
            Value::Number(n) => super::Value::Float(*n),
            Value::Text(text) => super::Value::Text(text.clone()),
        };
        channels.insert(key.clone(), value);
    }
    Ok(PresetItem {
        id: item.id,
        kind: item.kind.clone(),
        name: super::shading_import::layer_name(item).to_owned(),
        channels,
        links: item.links.clone(),
        gradients: Vec::new(),
    })
}

/// The item's gradient curves: its own, then the setup and scene layers'
/// over them, as `kept.rs` reads them. A curve without a name is `value`.
fn gradients(item: &RawItem, extras: &Extras) -> Vec<GradientChannel> {
    let mut merged = BTreeMap::new();
    let layers = [&extras.actions.setup, &extras.actions.scene]
        .map(|layer| Some((layer.grads.get(&item.id)?, layer.grad_forms.get(&item.id)?)));
    for (grads, forms) in [Some((&item.grads, &item.grad_forms))]
        .into_iter()
        .chain(layers)
        .flatten()
    {
        for (name, envelope) in grads {
            let shown = if name.is_empty() { "value" } else { name };
            let form = forms.get(name).cloned().unwrap_or_default();
            merged.insert(shown, (*envelope, form));
        }
    }
    merged
        .into_iter()
        .map(|(channel, (envelope, form))| GradientChannel {
            channel: channel.to_owned(),
            envelope,
            interpolation: form.interpolation,
            types: form.types,
        })
        .collect()
}

/// Texture layer `m` as layer `id`: its kind and common settings, or why it
/// is left out. `m` can differ from the file's item (a render pass's
/// values); its gradients are the file's.
pub(super) fn convert(
    mut m: PresetItem,
    id: u64,
    source: &Source,
    made: &mut Made,
    notes: &mut Vec<(bool, String)>,
    c: &Control<'_>,
) -> std::result::Result<(NodeKind, Layer), String> {
    if !LAYER_TYPES.contains(&m.kind.as_str()) {
        return Err(if m.kind.contains('.') {
            "from a plug-in".into()
        } else {
            "a type Operandi doesn't have".into()
        });
    }
    if let Some(own) = source.items.items.get(&m.id) {
        m.gradients = own.gradients.clone();
    }
    let m = &m;
    if m.kind == "imageMap"
        && linked(&source.items, m.id, PICTURE).is_none()
        && let Some(clip) = clip_of_another_kind(&source.items, m)
    {
        return Err(format!("showing a {clip} clip"));
    }
    // A picture of a kind the size reader doesn't know is still there.
    let size_of = |p: &Path| (c.picture_size)(p).or_else(|| p.is_file().then_some((1, 1)));
    let mut said = lxp::Notes::default();
    let layer = lxp::make_layer(
        m,
        &source.items,
        &source.search,
        &size_of,
        &on_disk,
        &mut made.images,
        &mut said,
    )
    .map_err(|why| {
        // The report counts reasons, so they go without the layer's name.
        why.strip_prefix(&format!("{}: ", m.label()))
            .unwrap_or(&why)
            .to_owned()
    })?;
    let locator = linked(&source.items, m.id, LOCATOR).map(|l| l.id);
    let settings = layer
        .locator
        .unwrap_or_else(|| Scene::starting_locator(&layer.source));
    let mut node = Node {
        id,
        parent: None,
        name: m.name.clone(),
        layer: layer.layer,
        kind: NodeKind::Texture(TextureLayer {
            source: layer.source,
            effect: layer.effect,
            locator: None,
            legacy_projection: None,
            legacy_axis: None,
            ignore_scale_group: lxp::flag(m, "ignSclGrp", false),
            node_input: None,
        }),
        extras: Default::default(),
    };
    let clamped: Vec<&str> = node
        .channels()
        .into_iter()
        .filter_map(|(label, mut channel)| channel.clamp_into_range().then_some(label))
        .collect();
    if !clamped.is_empty() {
        said.lines.push(format!(
            "{}: {} clamped to range",
            m.label(),
            clamped.join(", ")
        ));
    }
    // One layer out of range must not refuse the whole scene.
    if node.validate().is_err() || settings.validate().is_err() {
        return Err("with settings out of range".into());
    }
    made.locators.insert(id, (locator, settings));
    notes.extend(said.lines.into_iter().map(|line| (true, line)));
    Ok((node.kind, node.layer))
}

/// The type of the clip an Image Map shows when it isn't a still picture.
fn clip_of_another_kind<'a>(items: &'a PresetItems, m: &PresetItem) -> Option<&'a str> {
    m.links
        .iter()
        .filter_map(|(_, target, _)| items.items.get(target))
        .map(|clip| clip.kind.as_str())
        .find(|kind| kind.starts_with(CLIP_PREFIX))
}

/// Counts, for the layers that came in, what each had that didn't.
pub(super) fn report_unread(source: &Source, nodes: &BTreeMap<u32, u64>, report: &mut Report) {
    for &item in nodes.keys() {
        source.report_unread(item, report);
    }
}

/// Puts the pictures and Texture Locators of the imported layers in the
/// scene. Layers that shared a locator in the file share one here.
pub(super) fn place(candidate: &mut Candidate, mut source: Source, made: Made) -> Result<()> {
    let failed = |e: String| Error::new("invalid_candidate", 0, &e);
    let Candidate { scene, report } = candidate;
    let mut images = BTreeMap::new();
    for image in &made.images.images {
        images.insert(image.id, scene.adopt_image(image).map_err(failed)?);
    }
    let layers: Vec<(u64, String)> = scene
        .shader_tree
        .nodes
        .iter()
        .filter(|n| matches!(n.kind, NodeKind::Texture(_)))
        .map(|n| (n.id, n.name.clone()))
        .collect();
    if layers.is_empty() {
        return Ok(());
    }
    reuse_group(scene, &source);
    let mut next = scene.next_id;
    let mut shared: BTreeMap<u32, u64> = BTreeMap::new();
    let mut locators = BTreeMap::new();
    let mut followed = Vec::new();
    for (layer, name) in &layers {
        let Some((file_item, settings)) = made.locators.get(layer) else {
            continue;
        };
        if let Some(id) = file_item.and_then(|i| shared.get(&i)) {
            locators.insert(*layer, *id);
            continue;
        }
        let id = scene
            .add_texture_locator(&mut next, name, settings.clone())
            .map_err(failed)?;
        if let Some(i) = file_item {
            shared.insert(*i, id);
            if let Some((transform, stack)) = source.places.remove(i) {
                place_locator(scene, id, transform, stack, report);
            }
            followed.extend(source.parents.get(i).map(|parent| (id, *parent)));
        }
        locators.insert(*layer, id);
    }
    follow_parents(scene, &followed, &shared, report);
    for node in &mut scene.shader_tree.nodes {
        if let NodeKind::Texture(t) = &mut node.kind {
            t.locator = locators.get(&node.id).copied();
            if let TextureSource::ImageMap { image, .. } = &mut t.source {
                *image = image.and_then(|i| images.get(&i).copied());
            }
        }
    }
    report.notes.push(format!(
        "{} texture layers imported into the Shader Tree",
        layers.len()
    ));
    Ok(())
}

/// Puts each locator under the item it was parented to in the file, so it
/// follows that item (LTL-21). `followed`: our locator and the file's
/// parent, which may be another texture's locator.
fn follow_parents(
    scene: &mut Scene,
    followed: &[(u64, u32)],
    shared: &BTreeMap<u32, u64>,
    report: &mut Report,
) {
    for (locator, parent) in followed {
        let parent = shared
            .get(parent)
            .copied()
            .unwrap_or_else(|| imported(*parent));
        let before = scene.item(*locator).and_then(|i| i.parent);
        let known = scene.item(parent).is_some();
        if let Some(item) = scene.item_mut(*locator).filter(|_| known) {
            item.parent = Some(parent);
        }
        // A parent that didn't come in, or that hangs below this locator.
        if !known || scene.world_matrix(*locator).is_err() {
            if let Some(item) = scene.item_mut(*locator) {
                item.parent = before;
            }
            report.omit("texture locators whose parent didn't come in (placed without it)");
        }
    }
}

/// The scene item made from the file's item `id`.
fn imported(id: u32) -> u64 {
    u64::from(id) + 1
}

fn place_locator(
    scene: &mut Scene,
    id: u64,
    mut transform: Transform,
    stack: Option<TransformStack>,
    report: &mut Report,
) {
    let finite = transform.translation.is_finite()
        && transform.rotation.is_finite()
        && transform.scale.is_finite();
    if !finite {
        report.omit("texture locators whose place can't be read (put at the origin)");
        return;
    }
    transform.scale = clamp_size(transform.scale);
    if let Some(item) = scene.item_mut(id) {
        item.transform = transform;
        item.transform_stack = stack.map(Box::new);
    }
}

/// The file's own group of Texture Locators came in as an empty group; it
/// becomes the scene's Texture Group instead of a second one beside it.
/// Its place doesn't move the textures (LSS-01).
fn reuse_group(scene: &mut Scene, source: &Source) {
    if scene.texture_group().is_some() {
        return;
    }
    let Some(id) = source.groups.iter().next().copied().map(imported) else {
        return;
    };
    if let Some(item) = scene.item_mut(id) {
        item.locator = None;
        item.texture = Some(TextureItem::Group);
        item.transform = Transform::default();
        item.transform_stack = None;
        item.parent = None;
    }
}
