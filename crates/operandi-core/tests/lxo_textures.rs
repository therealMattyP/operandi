//! Texture layers in LXO scenes (`lxo/texture_import.rs`, spec
//! lxo-scene-shading LSS-01..11): which layers come in, where they sit in
//! the Shader Tree, their settings, pictures and Texture Locators, and the
//! report's list of what stayed out.
//!
//! Every file here is written by this test from the format's layout, but for
//! the two decal scenes, which were made for these tests.
use operandi_core::gradient::{GradientInput, KeyShape};
use operandi_core::lxo::{self, Candidate, Control};
use operandi_core::procedural::Pattern;
use operandi_core::shader_tree::{
    BlendMode, Filtering, ImageAlpha, ImageSettings, Node, NodeKind, Projection, Swizzle, TagMask,
    TagType, TextureEffect, TextureLayer, TextureSource,
};
use operandi_core::texture_locator::{
    FalloffType, FrontCulling, TextureItem, TextureLocator, Tiling,
};
use operandi_core::{Command, Editor, persistence};
use std::path::{Path, PathBuf};

/// Channels an item record holds as plain text, which no action lists.
const TEXT_CHANNELS: [&str; 7] = [
    "effect",
    "param",
    "uvMap",
    "ptyp",
    "ptag",
    "filename",
    "colorspace",
];

pub(super) type Sub = ([u8; 4], Vec<u8>);

pub(super) fn text(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(s.as_bytes());
    out.extend_from_slice(if s.len().is_multiple_of(2) {
        &[0, 0]
    } else {
        &[0]
    });
}
fn word(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_be_bytes());
}

/// A setting: a number or a word.
#[derive(Clone, Copy)]
pub(super) enum Set<'a> {
    N(f64),
    T(&'a str),
}
use Set::{N, T};

/// Links an item to another: (graph, target, place among its siblings).
pub(super) type Link<'a> = (&'a str, u32, u32);

#[derive(Default)]
pub(super) struct File {
    names: Vec<String>,
    items: Vec<u8>,
    references: Vec<u8>,
}

fn chunk(out: &mut Vec<u8>, id: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(id);
    word(out, data.len() as u32);
    out.extend_from_slice(data);
    out.extend(std::iter::repeat_n(0, data.len() % 2));
}
fn subs(out: &mut Vec<u8>, subs: &[Sub]) {
    for (id, data) in subs {
        out.extend_from_slice(id);
        out.extend_from_slice(&(data.len() as u16).to_be_bytes());
        out.extend_from_slice(data);
        out.extend(std::iter::repeat_n(0, data.len() % 2));
    }
}

impl File {
    /// A Render item (1), a Base Material (2) and a "Paint" material group
    /// (3) with its material (4).
    pub(super) fn with_paint() -> File {
        let mut f = File::default();
        f.item("polyRender", "Render", 1, &[], &[]);
        f.item(
            "advancedMaterial",
            "Base Material",
            2,
            &[("parent", 1, 0)],
            &[],
        );
        f.item(
            "mask",
            "Paint",
            3,
            &[("parent", 1, 1)],
            &[("ptyp", T("Material")), ("ptag", T("Paint"))],
        );
        f.item(
            "advancedMaterial",
            "Paint Material",
            4,
            &[("parent", 3, 0)],
            &[],
        );
        f
    }
    pub(super) fn channel(&mut self, name: &str) -> u16 {
        let at = self
            .names
            .iter()
            .position(|n| n == name)
            .unwrap_or_else(|| {
                self.names.push(name.into());
                self.names.len() - 1
            });
        at as u16
    }
    /// An item as the format's own app writes it: its values both in the
    /// item record and in the setup layer of the action list.
    pub(super) fn item(
        &mut self,
        kind: &str,
        name: &str,
        id: u32,
        links: &[Link],
        channels: &[(&str, Set)],
    ) {
        let records: Vec<Sub> = channels
            .iter()
            .filter(|(name, _)| !TEXT_CHANNELS.contains(name))
            .map(|(name, value)| self.record(name, value))
            .collect();
        if !records.is_empty() {
            self.action("setup", 80, id, &records);
        }
        self.item_with(kind, name, id, links, channels, &[]);
    }
    pub(super) fn item_with(
        &mut self,
        kind: &str,
        name: &str,
        id: u32,
        links: &[Link],
        channels: &[(&str, Set)],
        extra: &[Sub],
    ) {
        let mut list: Vec<Sub> = Vec::new();
        for (graph, target, place) in links {
            let mut d = Vec::new();
            text(&mut d, graph);
            word(&mut d, *target);
            word(&mut d, *place);
            list.push((*b"LINK", d));
        }
        for (name, value) in channels {
            match value {
                N(v) => {
                    let mut d = self.channel(name).to_be_bytes().to_vec();
                    d.extend_from_slice(&2u16.to_be_bytes());
                    d.extend_from_slice(&(*v as f32).to_be_bytes());
                    list.push((*b"CHAN", d));
                }
                T(v) => {
                    let mut d = Vec::new();
                    text(&mut d, name);
                    text(&mut d, v);
                    list.push((*b"CHNS", d));
                }
            }
        }
        list.extend_from_slice(extra);
        let mut d = Vec::new();
        text(&mut d, kind);
        text(&mut d, name);
        word(&mut d, id);
        subs(&mut d, &list);
        chunk(&mut self.items, b"ITEM", &d);
    }
    /// An action list record without a key.
    pub(super) fn record(&mut self, name: &str, value: &Set) -> Sub {
        let mut d = self.channel(name).to_be_bytes().to_vec();
        let kind: u16 = if matches!(value, N(_)) { 2 } else { 3 };
        d.extend_from_slice(&kind.to_be_bytes());
        d.extend_from_slice(&0u16.to_be_bytes());
        match value {
            N(v) => d.extend_from_slice(&(*v as f32).to_be_bytes()),
            T(v) => text(&mut d, v),
        }
        (*b"CHAN", d)
    }
    pub(super) fn envelope(&mut self, index: u16, keys: &[(f32, f32)]) {
        let mut d = index.to_be_bytes().to_vec();
        word(&mut d, 0);
        let list: Vec<Sub> = keys
            .iter()
            .map(|(t, v)| (*b"KEY ", [t.to_be_bytes(), v.to_be_bytes()].concat()))
            .collect();
        subs(&mut d, &list);
        chunk(&mut self.items, b"ENVL", &d);
    }
    /// An action layer named and typed `kind`, with records for `item`.
    pub(super) fn action(&mut self, kind: &str, id: u32, item: u32, records: &[Sub]) {
        self.named_action(kind, kind, id, item, records);
    }
    fn named_action(&mut self, name: &str, kind: &str, id: u32, item: u32, records: &[Sub]) {
        let mut d = Vec::new();
        text(&mut d, name);
        text(&mut d, kind);
        word(&mut d, id);
        subs(&mut d, &[(*b"ITEM", item.to_be_bytes().to_vec())]);
        subs(&mut d, records);
        chunk(&mut self.items, b"ACTN", &d);
    }
    /// A file the scene last saw at `path` (LSS-09).
    fn reference(&mut self, clip: &str, path: &str) {
        let unique = format!("{clip}:videoStill001");
        let mut d = Vec::new();
        for s in [&unique, "filename", "videoStill", "image", path] {
            text(&mut d, s);
        }
        // One record for each file.
        self.references.extend_from_slice(b"FLAT");
        self.references
            .extend_from_slice(&(d.len() as u16).to_be_bytes());
        self.references.extend(d);
    }
    /// Any other top-level chunk.
    pub(super) fn chunk(&mut self, id: &[u8; 4], data: &[u8]) {
        chunk(&mut self.items, id, data);
    }
    pub(super) fn bytes(&self) -> Vec<u8> {
        let mut body = b"LXOB".to_vec();
        let mut d = Vec::new();
        word(&mut d, 16);
        word(&mut d, 0);
        text(&mut d, "Test writer");
        chunk(&mut body, b"VRSN", &d);
        chunk(&mut body, b"ENCO", &2u32.to_be_bytes());
        chunk(&mut body, b"IASS", &self.references);
        let mut d = Vec::new();
        word(&mut d, self.names.len() as u32);
        for n in &self.names {
            text(&mut d, n);
        }
        chunk(&mut body, b"CHNM", &d);
        body.extend_from_slice(&self.items);
        let mut out = b"FORM".to_vec();
        word(&mut out, body.len() as u32);
        out.extend(body);
        out
    }
    pub(super) fn import(&self) -> Candidate {
        let c = lxo::parse(&self.bytes(), &mut Control::new(&mut |_| true)).expect("imports");
        c.scene.validate().expect("a valid scene");
        c
    }
}

/// A gradient curve record: channel, envelope, 0 curve / 1 linear / 2
/// stepped.
fn curve(channel: &str, envelope: u16, joined: u32) -> Sub {
    let mut d = Vec::new();
    text(&mut d, channel);
    d.extend_from_slice(&envelope.to_be_bytes());
    word(&mut d, joined);
    text(&mut d, "float");
    text(&mut d, "float");
    (*b"GRAD", d)
}

fn layer<'a>(c: &'a Candidate, name: &str) -> &'a Node {
    c.scene
        .shader_tree
        .nodes
        .iter()
        .find(|n| n.name == name)
        .unwrap_or_else(|| panic!("no layer {name}: {:?}", c.report.omissions))
}
fn has(c: &Candidate, name: &str) -> bool {
    c.scene.shader_tree.nodes.iter().any(|n| n.name == name)
}
fn texture<'a>(c: &'a Candidate, name: &str) -> &'a TextureLayer {
    match &layer(c, name).kind {
        NodeKind::Texture(t) => t,
        other => panic!("{name} is {other:?}"),
    }
}
/// The names inside `group` (`None`: the top of the tree), top first.
fn inside<'a>(c: &'a Candidate, group: Option<&str>) -> Vec<&'a str> {
    let parent = group.map(|g| layer(c, g).id);
    c.scene
        .shader_tree
        .children(parent)
        .map(|n| n.name.as_str())
        .collect()
}
pub(super) fn left_out(c: &Candidate, part: &str) -> usize {
    c.report
        .omissions
        .iter()
        .filter(|(k, _)| k.contains(part))
        .map(|(_, n)| n)
        .sum()
}

/// Placement, order, effect, opacity, blend mode, Enable, Invert and Ignore
/// Scale Group come across (LSS-02, LSS-04, LSS-08).
#[test]
fn layers_keep_their_place_and_settings() {
    let mut f = File::with_paint();
    // Written out of order: the link's place decides, not the file's.
    f.item(
        "noise",
        "Grain",
        11,
        &[("parent", 3, 2)],
        &[
            ("effect", T("rough")),
            ("opacity", N(0.25)),
            ("blend", T("multiply")),
            ("invert", N(1.)),
            ("ignSclGrp", N(1.)),
            ("type", T("turbulence")),
            ("freqs", N(3.)),
            ("value1", N(0.25)),
            ("value2", N(0.75)),
        ],
    );
    f.item(
        "constant",
        "Tint",
        10,
        &[("parent", 3, 1)],
        &[
            ("effect", T("diffColor")),
            ("color.R", N(1.)),
            ("color.G", N(0.5)),
            ("color.B", N(0.25)),
            ("enable", N(0.)),
        ],
    );
    f.item(
        "constant",
        "Everywhere",
        12,
        &[("parent", 1, 2)],
        &[
            ("effect", T("specAmount")),
            ("value", N(0.5)),
            ("blend", T("add")),
        ],
    );
    let c = f.import();
    assert_eq!(
        inside(&c, Some("Paint")),
        ["Grain", "Tint", "Paint Material"]
    );
    let top = inside(&c, None);
    let tail = &top[top.len() - 3..];
    assert_eq!(tail, ["Everywhere", "Paint", "Base Material"]);

    let grain = layer(&c, "Grain");
    assert_eq!(grain.layer.opacity, 0.25);
    assert_eq!(grain.layer.blend, BlendMode::Multiply);
    assert!(grain.layer.invert && grain.layer.enable);
    let t = texture(&c, "Grain");
    assert_eq!(t.effect, TextureEffect::Roughness);
    assert!(t.ignore_scale_group);
    let TextureSource::Procedural(p) = &t.source else {
        panic!("a noise");
    };
    assert_eq!((p.zones.zone1_value, p.zones.zone2_value), (0.25, 0.75));
    assert!(matches!(&p.pattern, Pattern::Noise(n) if n.frequencies == 3));

    assert!(!layer(&c, "Tint").layer.enable);
    assert!(matches!(
        &texture(&c, "Tint").source,
        TextureSource::Constant { color, .. } if *color == [1., 0.5, 0.25]
    ));
    assert_eq!(
        texture(&c, "Everywhere").effect,
        TextureEffect::SpecularAmount
    );
    assert_eq!(layer(&c, "Everywhere").layer.blend, BlendMode::Add);
    assert_eq!(left_out(&c, "Render tree"), 0, "{:?}", c.report.omissions);
}

/// A layer's Texture Locator brings its projection, repeats and place;
/// layers that shared one still do, and the file's group of locators is the
/// scene's Texture Group.
#[test]
fn locators_come_in_with_their_place() {
    let mut f = File::with_paint();
    f.item("groupLocator", "Texture Group", 20, &[], &[]);
    f.item(
        "txtrLocator",
        "",
        21,
        &[("parent", 20, 0)],
        &[
            ("projType", T("planar")),
            ("projAxis", N(1.)),
            ("tileU", T("mirror")),
            ("tileV", T("repeat")),
            ("wrapU", N(2.)),
            ("wrapV", N(3.)),
            ("uvMap", T("Skin")),
        ],
    );
    let xyz = |b: &'static str| [format!("{b}.X"), format!("{b}.Y"), format!("{b}.Z")];
    for (id, kind, base, v) in [
        (22, "translation", "pos", [1., 2., 3.]),
        (23, "rotation", "rot", [0., 0.5, 0.]),
        (24, "scale", "scl", [4., 5., 6.]),
    ] {
        let names = xyz(base);
        let mut channels: Vec<(&str, Set)> = vec![("type", T("core"))];
        channels.extend(names.iter().zip(v).map(|(n, v)| (n.as_str(), N(v))));
        f.item(kind, "", id, &[("xfrmCore", 21, id - 22)], &channels);
    }
    for (id, name) in [(10, "One"), (11, "Two")] {
        f.item(
            "checker",
            name,
            id,
            &[("parent", 3, id - 9), ("shadeLoc", 21, 0)],
            &[("effect", T("diffColor"))],
        );
    }
    let c = f.import();
    let id = texture(&c, "One").locator.expect("a locator");
    assert_eq!(texture(&c, "Two").locator, Some(id), "still shared");
    let item = c.scene.item(id).unwrap();
    let Some(TextureItem::Locator(l)) = &item.texture else {
        panic!("a Texture Locator");
    };
    assert_eq!((l.projection, l.axis), (Projection::Planar, 1));
    assert_eq!(l.repeat, [2., 3.]);
    assert_eq!(l.tiling, [Tiling::Mirror, Tiling::Repeat]);
    assert_eq!(l.uv_map.as_deref(), Some("Skin"));
    assert_eq!(item.transform.translation.to_array(), [1., 2., 3.]);
    assert_eq!(item.transform.rotation.to_array(), [0., 0.5, 0.]);
    assert_eq!(item.transform.scale.to_array(), [4., 5., 6.]);
    let group = c.scene.item(item.parent.unwrap()).unwrap();
    assert!(matches!(group.texture, Some(TextureItem::Group)));
    let groups = c.scene.items.iter().filter(|i| i.name == "Texture Group");
    assert_eq!(groups.count(), 1, "no second, empty group");
}

/// Changed settings whose stored form isn't measured are counted, not
/// dropped silently; so are keys and links on a texture.
#[test]
fn settings_that_stay_behind_are_listed() {
    let mut f = File::with_paint();
    f.item("mesh", "Body", 30, &[], &[]);
    f.item(
        "txtrLocator",
        "",
        21,
        &[("parent", 30, 0)],
        &[
            ("randOffset", T("item")),
            ("textureOffsetAmplitude", N(0.5)),
            ("overscan", N(0.)),
        ],
    );
    f.item(
        "noise",
        "Grain",
        10,
        &[("parent", 3, 1), ("shadeLoc", 21, 0)],
        &[("effect", T("bump")), ("opacity", N(1.))],
    );
    f.envelope(1, &[(0., 0.), (1., 1.)]);
    let opacity = f.channel("opacity");
    let mut record = opacity.to_be_bytes().to_vec();
    record.extend_from_slice(&0x12u16.to_be_bytes());
    record.extend_from_slice(&1u16.to_be_bytes());
    record.extend_from_slice(&1f32.to_be_bytes());
    f.action("scene", 90, 10, &[(*b"CHAN", record)]);
    let c = f.import();
    assert!(has(&c, "Grain"));
    assert_eq!(
        left_out(&c, "Random Texture Offsets"),
        1,
        "{:?}",
        c.report.omissions
    );
    assert_eq!(left_out(&c, "Overscan"), 0);
    assert_eq!(left_out(&c, "texture layers with keys"), 1);
}

/// The locator item of a layer, and its settings.
fn locator<'a>(c: &'a Candidate, name: &str) -> (&'a operandi_core::Item, &'a TextureLocator) {
    let item = c.scene.item(texture(c, name).locator.unwrap()).unwrap();
    let Some(TextureItem::Locator(l)) = &item.texture else {
        panic!("a Texture Locator");
    };
    (item, l)
}
fn picture_settings<'a>(c: &'a Candidate, name: &str) -> &'a ImageSettings {
    let TextureSource::ImageMap { settings, .. } = &texture(c, name).source else {
        panic!("{name} is a picture");
    };
    settings
}

/// LTL-01..03, LTL-05: numbers, choices and switches count from the action
/// list only; without one the built-in value counts, not the item record's.
/// Text, and the locator's projection and axis, come from the item record.
#[test]
fn values_come_from_the_action_list() {
    let mut f = File::with_paint();
    let effect = ("effect", T("rough"));
    f.item_with(
        "txtrLocator",
        "",
        21,
        &[],
        &[
            ("projType", T("planar")),
            ("wrapU", N(5.)),
            ("wrapV", N(5.)),
        ],
        &[],
    );
    f.item_with(
        "noise",
        "Grain",
        10,
        &[("parent", 3, 1), ("shadeLoc", 21, 0)],
        &[
            effect,
            ("value1", N(0.7)),
            ("value2", N(0.7)),
            ("freqs", N(7.)),
        ],
        &[],
    );
    let color = [effect, ("color.R", N(0.9)), ("value", N(0.9))];
    f.item_with("constant", "Tint", 11, &[("parent", 3, 2)], &color, &[]);
    let color = [effect, ("color1.R", N(0.9))];
    f.item_with("wood", "Plank", 12, &[("parent", 3, 3)], &color, &[]);
    let records = [f.record("value2", &N(0.4)), f.record("opacity", &N(0.5))];
    f.action("setup", 80, 10, &records);
    let record = f.record("wrapV", &N(3.));
    f.action("setup", 80, 21, &[record]);
    let c = f.import();
    let TextureSource::Procedural(p) = &texture(&c, "Grain").source else {
        panic!("a noise");
    };
    assert_eq!(
        (p.zones.zone1_value, p.zones.zone2_value),
        (0., 0.4_f32 as f64)
    );
    assert!(matches!(&p.pattern, Pattern::Noise(n) if n.frequencies == 4));
    assert_eq!(layer(&c, "Grain").layer.opacity, 0.5);
    assert_eq!(texture(&c, "Grain").effect, TextureEffect::Roughness);
    assert!(matches!(
        texture(&c, "Tint").source,
        TextureSource::Constant {
            color: [0., 0., 0.],
            value: 1.
        }
    ));
    let TextureSource::Procedural(p) = &texture(&c, "Plank").source else {
        panic!("a wood");
    };
    assert_eq!(p.zones.zone1_color, [0.4, 0.25, 0.1]);
    assert_eq!(p.zones.zone2_color, [0.6, 0.45, 0.3]);
    let (_, l) = locator(&c, "Grain");
    assert_eq!(l.repeat, [1., 3.]);
    assert_eq!((l.projection, l.axis), (Projection::Planar, 2));
}

/// LRP-08: a channel that a render pass changes keeps the item record's
/// value, which has the pass applied.
#[test]
fn an_active_pass_keeps_its_value() {
    let mut f = File::with_paint();
    f.item_with(
        "noise",
        "Grain",
        10,
        &[("parent", 3, 1)],
        &[("effect", T("rough")), ("value1", N(0.75))],
        &[],
    );
    let record = f.record("value1", &N(0.25));
    f.action("setup", 80, 10, &[record]);
    f.action("scene", 81, 10, &[]);
    let record = f.record("value1", &N(0.75));
    f.named_action("P_Rough", "scene", 82, 10, &[record]);
    let c = f.import();
    let TextureSource::Procedural(p) = &texture(&c, "Grain").source else {
        panic!("a noise");
    };
    assert_eq!(p.zones.zone1_value, 0.75);
}

/// LTL-10..18: rotation is stored in radians; the falloff, the spaces and
/// the culling come across, and so do the picture's own settings.
#[test]
fn locator_and_picture_settings_come_in() {
    let mut f = File::with_paint();
    f.item(
        "txtrLocator",
        "",
        21,
        &[],
        &[
            ("projType", T("box")),
            ("uvRotation", N(std::f64::consts::FRAC_PI_2)),
            ("world", N(1.)),
            ("fallType", T("linearY")),
            ("falloff.Y", N(0.5)),
            ("useOcclusion", T("flippedU")),
        ],
    );
    f.item(
        "checker",
        "Squares",
        10,
        &[("parent", 3, 1), ("shadeLoc", 21, 0)],
        &[("effect", T("diffColor"))],
    );
    let pictures: [(&str, &[(&str, Set)]); 6] = [
        ("Ignored", &[("alpha", T("ignore")), ("clamp", N(1.))]),
        ("Alpha", &[("alpha", T("only")), ("pixBlend", T("nearest"))]),
        ("Off", &[("rgba", T("red")), ("swizzling", N(0.))]),
        ("Red", &[("rgba", T("red")), ("swizzling", N(1.))]),
        ("Whole", &[("rgba", T("use")), ("swizzling", N(1.))]),
        ("Opaque", &[]),
    ];
    for (id, (name, settings)) in (30..).step_by(2).zip(pictures) {
        let mut channels = vec![("effect", T("diffColor"))];
        channels.extend_from_slice(settings);
        let links = [("parent", 3, id), ("shadeLoc", id + 1, 0)];
        f.item("imageMap", name, id, &links, &channels);
        f.item(
            "videoStill",
            "clip",
            id + 1,
            &[],
            &[
                ("filename", T("a.png")),
                ("alphaMode", N(if name == "Opaque" { 0. } else { 1. })),
            ],
        );
    }
    let c = f.import();
    let (_, l) = locator(&c, "Squares");
    assert_eq!(l.projection, Projection::Box);
    assert!((l.uv_rotation - 90.).abs() < 1e-4);
    assert!(l.world_coordinates && l.world_transforms);
    assert_eq!(
        (l.falloff_type, l.falloff),
        (FalloffType::LinearY, [0., 0.5, 0.])
    );
    assert_eq!(l.front_culling, FrontCulling::FlipUBackfacing);
    let of = |name| {
        let s = picture_settings(&c, name);
        (s.swizzle, s.alpha)
    };
    assert_eq!(of("Ignored"), (Swizzle::Rgba, ImageAlpha::Ignore));
    assert!(picture_settings(&c, "Ignored").clamp);
    assert_eq!(of("Alpha"), (Swizzle::Rgba, ImageAlpha::AlphaOnly));
    assert_eq!(picture_settings(&c, "Alpha").filtering, Filtering::Nearest);
    assert_eq!(
        of("Off"),
        (Swizzle::Rgba, ImageAlpha::Use),
        "Swizzling is off"
    );
    assert_eq!(of("Red"), (Swizzle::Red, ImageAlpha::Ignore));
    assert_eq!(of("Whole"), (Swizzle::Rgba, ImageAlpha::Use));
    assert_eq!(of("Opaque"), (Swizzle::Rgba, ImageAlpha::Ignore));
}

/// LTL-17: a picture whose locator is on Solid shows as on Cubic; a pattern
/// stays solid.
#[test]
fn a_solid_picture_comes_in_measured() {
    let mut f = File::with_paint();
    f.item("txtrLocator", "", 21, &[], &[]);
    let clip = [("filename", T("a.png"))];
    f.item("videoStill", "clip", 22, &[], &clip);
    let effect = [("effect", T("diffColor"))];
    let links = [("parent", 3, 1), ("shadeLoc", 21, 0), ("shadeLoc", 22, 0)];
    f.item("imageMap", "Photo", 10, &links, &effect);
    f.item("txtrLocator", "", 23, &[], &[]);
    let links = [("parent", 3, 2), ("shadeLoc", 23, 0)];
    f.item("checker", "Squares", 11, &links, &effect);
    let c = f.import();
    // Stays on Solid, which draws a picture as Cubic does
    // (materials/shader_eval/measured_tests.rs).
    let photo = &locator(&c, "Photo").1;
    assert_eq!(photo.projection, Projection::Solid);
    assert!(photo.measured);
    assert_eq!(locator(&c, "Squares").1.projection, Projection::Solid);
}

/// LTL-20, LTL-21: a texture parented to a mesh or to another texture
/// follows it; with World Transforms off only its own place counts.
#[test]
fn a_texture_follows_what_it_is_parented_to() {
    let mut f = File::with_paint();
    f.item("mesh", "Body", 30, &[], &[]);
    let place = [
        ("type", T("core")),
        ("pos.X", N(2.)),
        ("pos.Y", N(0.)),
        ("pos.Z", N(0.)),
    ];
    for (id, owner) in [(40, 30), (41, 21)] {
        f.item("translation", "", id, &[("xfrmCore", owner, 0)], &place);
    }
    f.item("txtrLocator", "", 21, &[("parent", 30, 0)], &[]);
    f.item("txtrLocator", "", 22, &[("parent", 21, 0)], &[]);
    f.item(
        "txtrLocator",
        "",
        23,
        &[("parent", 30, 0)],
        &[("worldXfrm", N(0.))],
    );
    f.item("txtrLocator", "", 24, &[("parent", 99, 0)], &[]);
    let names = ["OnMesh", "OnTexture", "OwnPlace", "Lost"];
    for (n, name) in (0..).zip(names) {
        f.item(
            "checker",
            name,
            10 + n,
            &[("parent", 3, n + 1), ("shadeLoc", 21 + n, 0)],
            &[("effect", T("diffColor"))],
        );
    }
    let c = f.import();
    let at = |name| {
        let id = locator(&c, name).0.id;
        c.scene.world_matrix(id).unwrap().w_axis.x
    };
    let body = c.scene.items.iter().find(|i| i.name == "Body").unwrap().id;
    assert_eq!(locator(&c, "OnMesh").0.parent, Some(body));
    assert_eq!(at("OnMesh"), 4.);
    assert_eq!(at("OnTexture"), 4.);
    assert_eq!(at("OwnPlace"), 0.);
    assert_eq!(at("Lost"), 0.);
    let saved = persistence::encode(&c.scene).unwrap();
    assert!(persistence::decode(&saved).is_ok());
}

/// LXP-B07: a gradient's curves, their joins, its input; the scene layer's
/// curve wins over the item's own.
#[test]
fn gradients_keep_their_curves() {
    let mut f = File::with_paint();
    f.envelope(1, &[(0., 0.), (1., 1.)]);
    f.envelope(2, &[(0., 1.), (1., 0.)]);
    f.envelope(3, &[(0., 0.5), (1., 0.25)]);
    f.item_with(
        "gradient",
        "Rim",
        10,
        &[("parent", 3, 1)],
        &[("effect", T("diffColor")), ("param", T("incidenceAngle"))],
        &[
            curve("color.R", 1, 1),
            curve("color.G", 1, 1),
            curve("color.B", 1, 1),
        ],
    );
    f.item_with(
        "gradient",
        "Falling",
        11,
        &[("parent", 3, 2)],
        &[("effect", T("rough")), ("param", T("incidenceAngle"))],
        &[curve("", 1, 2)],
    );
    f.item_with(
        "gradient",
        "Hair",
        12,
        &[("parent", 3, 3)],
        &[("effect", T("rough")), ("param", T("hairLength"))],
        &[curve("value", 1, 0)],
    );
    f.item_with(
        "gradient",
        "Behind",
        13,
        &[("parent", 3, 4)],
        &[("effect", T("rough")), ("param", T("backFacing"))],
        &[curve("value", 1, 0)],
    );
    let blue = f.channel("color.B");
    let mut record = blue.to_be_bytes().to_vec();
    record.extend_from_slice(&2u16.to_be_bytes());
    word(&mut record, 1);
    f.action("scene", 90, 10, &[(*b"GRAD", record)]);
    let c = f.import();
    let TextureSource::Gradient(rim) = &texture(&c, "Rim").source else {
        panic!("a gradient");
    };
    assert_eq!(rim.input, GradientInput::Incidence);
    let ends = [rim.color.keys.first(), rim.color.keys.last()].map(|k| k.unwrap().out);
    assert_eq!(ends, [[0., 0., 1., 1.], [1., 1., 0., 1.]]);
    let TextureSource::Gradient(falling) = &texture(&c, "Falling").source else {
        panic!("a gradient");
    };
    assert_eq!(falling.value.keys[1].out, 1.);
    // LTL-51: key positions are 1 - cos(angle), so a straight line in the
    // file bends over the angle; 1 is edge-on.
    assert_eq!(falling.value.keys[1].at, 90.);
    for degrees in [0., 20., 45., 70., 90.] {
        let expected = 1. - f64::to_radians(degrees).cos();
        let got = rim.color.sample(degrees);
        assert!((got[0] - expected).abs() < 0.01, "{degrees}: {got:?}");
        assert!((got[2] - (1. - expected)).abs() < 0.01);
    }
    assert_eq!(falling.value.keys[0].shape, KeyShape::Stepped);
    assert!(!has(&c, "Hair") && !has(&c, "Behind"));
    assert_eq!(
        left_out(&c, "input backFacing, whose units aren't known"),
        1
    );
    assert_eq!(left_out(&c, "gradient input hairLength"), 1);
}

/// LSS-11: plug-in and unknown textures are left out and listed by type,
/// with everything inside a group that can't come in; a layer working on a
/// lost neighbour goes too instead of changing another layer.
#[test]
fn what_cannot_come_in_is_listed() {
    let mut f = File::with_paint();
    let effect: [(&str, Set); 1] = [("effect", T("diffColor"))];
    f.item("val.made.up", "Fancy", 10, &[("parent", 3, 1)], &effect);
    f.item("process", "Shift", 11, &[("parent", 3, 2)], &effect);
    f.item("constant", "Stays", 12, &[("parent", 3, 3)], &effect);
    f.item(
        "constant",
        "Mask",
        13,
        &[("parent", 3, 4)],
        &[("effect", T("layerMask"))],
    );
    f.item("val.made.up", "Fancy 2", 14, &[("parent", 3, 5)], &effect);
    f.item(
        "constant",
        "Flat",
        16,
        &[("parent", 3, 7)],
        &[("effect", T("flatness"))],
    );
    f.item("constant", "Under", 19, &[("parent", 3, 8)], &effect);
    // A switched-off layer did nothing, so what's above it stays.
    f.item(
        "val.made.up",
        "Off",
        17,
        &[("parent", 3, 9)],
        &[("effect", T("diffColor")), ("enable", N(0.))],
    );
    f.item("process", "Shift 2", 18, &[("parent", 3, 10)], &effect);
    f.item("locator", "Handle", 30, &[], &[]);
    f.item(
        "mask",
        "On a locator",
        40,
        &[("parent", 1, 2), ("shadeLoc", 30, 0)],
        &[],
    );
    f.item("noise", "Lost", 41, &[("parent", 40, 0)], &effect);
    f.item("environment", "Sky", 50, &[], &[]);
    f.item("gradient", "Sky colors", 51, &[("parent", 50, 0)], &effect);
    // Loose layers, with no parent in the file.
    f.item("gradient", "Loose", 52, &[], &effect);
    f.item("imageMap", "Loose picture", 53, &[], &effect);
    let c = f.import();
    let kept = inside(&c, Some("Paint"));
    assert_eq!(kept, ["Shift 2", "Under", "Stays", "Paint Material"]);
    for (part, n) in [
        (
            "val.made.up layers from the Render tree (from a plug-in)",
            3,
        ),
        ("process layers from the Render tree (working on a layer", 1),
        (
            "constant layers from the Render tree (working on a layer",
            1,
        ),
        ("Flatness", 1),
        ("mask layers from the Render tree (limited to an item", 1),
        ("noise layers from the Render tree (inside a layer", 1),
        ("gradient layers outside the surface tree", 1),
        ("imageMap layers outside the surface tree", 1),
    ] {
        assert_eq!(left_out(&c, part), n, "{part}: {:?}", c.report.omissions);
    }
}

/// A gradient whose driver layer can't come in goes with it (LXP §7.2).
#[test]
fn a_gradient_goes_with_its_driver() {
    let mut f = File::with_paint();
    f.envelope(1, &[(0., 0.), (1., 1.)]);
    f.item(
        "val.made.up",
        "Feed",
        10,
        &[("parent", 3, 1)],
        &[("effect", T("driverA"))],
    );
    for (id, param) in [(11, "driverA"), (12, "driverB")] {
        f.item_with(
            "gradient",
            param,
            id,
            &[("parent", 3, id - 9)],
            &[("effect", T("rough")), ("param", T(param))],
            &[curve("value", 1, 0)],
        );
    }
    let c = f.import();
    assert_eq!(inside(&c, Some("Paint")), ["driverB", "Paint Material"]);
}

/// LSS-05: a group limited to a selection set comes in as one, with what is
/// inside it.
#[test]
fn selection_set_groups_come_in() {
    let mut f = File::with_paint();
    f.item(
        "mask",
        "Panel",
        40,
        &[("parent", 1, 2)],
        &[("ptyp", T("Selection Set")), ("ptag", T("Doors"))],
    );
    f.item("advancedMaterial", "Door", 41, &[("parent", 40, 0)], &[]);
    let empty = [("ptyp", T("Selection Set")), ("ptag", T(""))];
    f.item("mask", "Nothing", 42, &[("parent", 1, 3)], &empty);
    f.item("mask", "Everything", 43, &[("parent", 1, 4)], &[]);
    let c = f.import();
    let NodeKind::Group(g) = &layer(&c, "Panel").kind else {
        panic!("a group");
    };
    assert_eq!(g.tag_type, TagType::SelectionSet);
    assert_eq!(inside(&c, Some("Panel")), ["Door"]);
    let tag = |name| match &layer(&c, name).kind {
        NodeKind::Group(g) => g.tag.clone(),
        _ => panic!("a group"),
    };
    // LTL-81: a set without a name covers nothing; no tag, everything.
    assert_eq!(tag("Nothing"), TagMask::None);
    assert_eq!(tag("Everything"), TagMask::All);
}

/// One layer with impossible numbers is clamped or left out; the scene
/// still opens.
#[test]
fn a_damaged_layer_does_not_refuse_the_scene() {
    let mut f = File::with_paint();
    f.item(
        "noise",
        "Wild",
        10,
        &[("parent", 3, 1), ("shadeLoc", 21, 0)],
        &[
            ("effect", T("bump")),
            ("opacity", N(-5.)),
            ("freqRatio", N(1e30)),
            ("bias", N(-1e30)),
        ],
    );
    f.item("txtrLocator", "", 21, &[], &[("projType", T("uv"))]);
    f.item(
        "scale",
        "",
        22,
        &[("xfrmCore", 21, 0)],
        &[("scl.X", N(0.)), ("scl.Y", N(1e-20)), ("scl.Z", N(1.))],
    );
    f.item(
        "checker",
        "Endless",
        11,
        &[("parent", 3, 2), ("shadeLoc", 23, 0)],
        &[("effect", T("bump"))],
    );
    f.item("txtrLocator", "", 23, &[], &[("wrapU", N(1e30))]);
    let c = f.import();
    assert!(has(&c, "Paint Material"));
    assert!(!has(&c, "Endless"));
    assert_eq!(left_out(&c, "out of range"), 1, "{:?}", c.report.omissions);
}

// ------------------------------------------------------------- pictures

/// A folder of this test's own, empty.
pub(super) fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "operandi-lxo-textures-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("scene/files")).unwrap();
    std::fs::create_dir_all(dir.join("elsewhere")).unwrap();
    dir
}
/// The start of a PNG, enough to tell its size.
pub(super) fn picture(path: &Path, width: u32, height: u32) {
    let mut d = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    word(&mut d, width);
    word(&mut d, height);
    std::fs::write(path, d).unwrap();
}
fn picture_layer(f: &mut File, id: u32, name: &str, clip: &str, file: &str, space: &str) {
    f.item(
        "imageMap",
        name,
        id,
        &[
            ("parent", 3, id),
            ("shadeLoc", id + 100, 0),
            ("shadeLoc", id + 200, 0),
        ],
        &[
            ("effect", T("diffColor")),
            ("min", N(0.25)),
            ("redInv", N(1.)),
        ],
    );
    f.item(
        "txtrLocator",
        "",
        id + 100,
        &[],
        &[("projType", T("uv")), ("uvMap", T("Texture"))],
    );
    f.item(
        "videoStill",
        clip,
        id + 200,
        &[],
        &[("filename", T(file)), ("colorspace", T(space))],
    );
}

/// LSS-09: pictures are found beside the scene, then where the scene last
/// saw them; a missing one keeps its layer and is named in the report.
#[test]
fn pictures_are_found_beside_the_scene_or_where_it_saw_them() {
    let dir = folder("found");
    picture(&dir.join("scene/files/wood.png"), 64, 32);
    picture(&dir.join("elsewhere/steel.png"), 16, 8);
    let mut f = File::with_paint();
    picture_layer(&mut f, 10, "Wood", "wood", "files/wood.png", "(default)");
    picture_layer(&mut f, 11, "Steel", "steel", "steel.png", "(none)");
    picture_layer(&mut f, 12, "Gone", "gone", "gone.png", "(default)");
    let steel = dir.join("elsewhere/steel.png");
    f.reference("gone", "/not/here/gone.png");
    // Not the first file: each one has a record of its own.
    f.reference("steel", &steel.to_string_lossy());
    f.item(
        "imageMap",
        "Movie",
        13,
        &[("parent", 3, 13), ("shadeLoc", 60, 0)],
        &[("effect", T("diffColor"))],
    );
    f.item("videoSequence", "frames", 60, &[], &[]);
    f.item("mesh", "Body", 70, &[], &[]);
    let path = dir.join("scene/test.lxo");
    std::fs::write(&path, f.bytes()).unwrap();
    let c = lxo::load(&path, &mut Control::new(&mut |_| true)).unwrap();
    let image = |name: &str| {
        let TextureSource::ImageMap { image, settings } = &texture(&c, name).source else {
            panic!("{name} is a picture");
        };
        assert_eq!(settings.low_value, 0.25);
        assert!(settings.invert_red);
        c.scene.image(image.expect("an image")).unwrap()
    };
    let wood = image("Wood");
    assert_eq!(Path::new(&wood.path), dir.join("scene/files/wood.png"));
    assert_eq!((wood.width, wood.height), (64, 32));
    assert_eq!(wood.colorspace.label(), "Default");
    assert_eq!(Path::new(&image("Steel").path), steel);
    assert_eq!(image("Steel").colorspace.label(), "Raw");
    assert_eq!(image("Gone").path, "/not/here/gone.png");
    let said = |part: &str| c.report.notes.iter().any(|n| n.contains(part));
    assert!(said("Gone: missing image /not/here/gone.png"));
    assert!(!said("Wood: missing") && !said("Steel: missing"));
    assert_eq!(left_out(&c, "showing a videoSequence clip"), 1);

    let told = c.report.layers_left_out().expect("one layer stayed out");
    assert_eq!(
        told,
        "Layers left out: 1 imageMap (showing a videoSequence clip). Pictures not found: 1"
    );

    // Saved and opened again, and as one undoable import into a scene.
    let saved = persistence::encode(&c.scene).unwrap();
    assert_eq!(
        persistence::decode(&saved).unwrap().shader_tree,
        c.scene.shader_tree
    );
    let mut e = Editor::default();
    let before = e.scene.clone();
    e.dispatch(Command::ImportScene {
        scene: Box::new(c.scene.clone()),
    })
    .unwrap();
    let steel_entry = e.scene.images.iter().find(|i| Path::new(&i.path) == steel);
    assert_eq!(steel_entry.unwrap().colorspace.label(), "Raw");
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene == before);
    let _ = std::fs::remove_dir_all(&dir);
}

/// LTL-61, LTL-61b: a Weave comes in with its two settings and draws the
/// measured way.
#[test]
fn a_weave_comes_in() {
    let mut f = File::with_paint();
    let set = [
        ("effect", T("diffColor")),
        ("yarnWidth", N(0.6)),
        ("roundness", N(0.25)),
    ];
    f.item_with("weave", "Cloth", 10, &[("parent", 3, 1)], &set, &[]);
    let records = [
        f.record("yarnWidth", &N(0.6)),
        f.record("roundness", &N(0.25)),
    ];
    f.action("setup", 80, 10, &records);
    let c = f.import();
    let TextureSource::Procedural(p) = &texture(&c, "Cloth").source else {
        panic!("a weave");
    };
    let Pattern::Weave {
        yarn_width,
        roundness,
        measured,
    } = p.pattern
    else {
        panic!("a weave, not {:?}", p.pattern);
    };
    assert!((yarn_width - 0.6).abs() < 1e-6 && (roundness - 0.25).abs() < 1e-6);
    assert!(measured);
}

/// Two scenes saved by the format's own app, one made by script and one by
/// hand, with a small decal and one twice its size (#2928): each is where
/// it was put and shown once. The edit action holds what was set last; the
/// setup action still has the UV projection a new image starts with. (Made
/// for this project's tests.)
#[test]
fn saved_decals_keep_their_size_and_place() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/lxo-decals");
    for file in ["decal-basic.lxo", "decal-by-hand.lxo"] {
        let bytes = std::fs::read(folder.join(file)).unwrap();
        let mut proceed = |_: &str| true;
        let mut control = Control::new(&mut proceed);
        control.folder = Some(folder.clone());
        let c = lxo::parse(&bytes, &mut control).unwrap();
        for (name, size, place, picture) in [
            ("DecalA", [0.1, 0.1, 0.1], [-0.2, 0., -0.15], "decal-a.png"),
            ("DecalB", [0.2, 0.1, 0.2], [0.2, 0., 0.1], "decal-b.png"),
        ] {
            let (item, l) = locator(&c, name);
            assert_eq!(l.projection, Projection::Planar, "{file} {name}");
            assert_eq!(l.axis, 1, "{file} {name}");
            assert_eq!(l.tiling, [Tiling::Reset; 2], "{file} {name}");
            let near = |a: glam::DVec3, b: [f64; 3]| (a - glam::DVec3::from(b)).length() < 1e-6;
            let t = &item.transform;
            assert!(near(t.scale, size), "{file} {name}: {t:?}");
            assert!(near(t.translation, place), "{file} {name}: {t:?}");
            let TextureSource::ImageMap { image, .. } = &texture(&c, name).source else {
                panic!("{name} is a picture");
            };
            let image = (c.scene.images.iter()).find(|i| Some(i.id) == *image);
            assert_eq!(Path::new(&image.unwrap().path), folder.join(picture));
        }
    }
}

/// A texture's values and its locator's transforms: the edit action's
/// first, then the scene's, then the setup's; a number only the item
/// record has doesn't count (LTL-01, LTL-141).
#[test]
fn the_newest_action_decides_a_locators_values() {
    let mut f = File::with_paint();
    f.item(
        "txtrLocator",
        "",
        21,
        &[],
        &[("projType", T("uv")), ("tileU", T("mirror"))],
    );
    let scale = [("scl.X", N(4.)), ("scl.Y", N(4.)), ("scl.Z", N(4.))];
    f.item("scale", "", 22, &[("xfrmCore", 21, 0)], &scale);
    f.item_with(
        "translation",
        "",
        23,
        &[("xfrmCore", 21, 1)],
        &[("pos.X", N(7.))],
        &[],
    );
    f.item(
        "noise",
        "Grain",
        11,
        &[("parent", 3, 1), ("shadeLoc", 21, 0)],
        &[("effect", T("rough"))],
    );
    let records = [f.record("scl.X", &N(3.)), f.record("scl.Y", &N(2.))];
    f.action("scene", 1, 22, &records);
    let records = [
        f.record("projType", &T("planar")),
        f.record("tileU", &T("reset")),
        f.record("tileV", &T("reset")),
        (*b"ITEM", 22u32.to_be_bytes().to_vec()),
        f.record("scl.X", &N(0.5)),
    ];
    f.action("edit", 0, 21, &records);
    let c = f.import();
    let (item, l) = locator(&c, "Grain");
    assert_eq!(l.projection, Projection::Planar);
    assert_eq!(l.tiling, [Tiling::Reset; 2]);
    assert_eq!(item.transform.scale, glam::DVec3::new(0.5, 2., 4.));
    assert_eq!(item.transform.translation, glam::DVec3::ZERO);
}

/// Groups above a texture locator scale, turn and move it, whatever they
/// are called; with `worldXfrm` off they don't (LTL-151).
#[test]
fn groups_above_a_locator_move_it() {
    // Each group from the locator up: scale, turn about Y, move.
    type Group = (f64, f64, [f64; 3]);
    let half_turn = std::f64::consts::FRAC_PI_2;
    let half = (0.5, 0., [0.; 3]);
    let cases: [(&str, &[Group], [f64; 3], f64); 3] = [
        ("one", &[(0.1, 0., [0.; 3])], [0.02, 0., -0.01], 0.04),
        ("nested", &[half, half], [0.05, 0., -0.025], 0.1),
        (
            "turned",
            &[(0.5, half_turn, [0.2, 0., 0.])],
            [0.15, 0., -0.1],
            0.2,
        ),
    ];
    let own = [0.2, 0., -0.1];
    for (case, groups, middle, width) in cases {
        for follows in [true, false] {
            let mut f = File::with_paint();
            let switch = [("worldXfrm", N(if follows { 1. } else { 0. }))];
            f.item("txtrLocator", "", 21, &[("parent", 40, 0)], &switch);
            put(&mut f, 21, 22, 0.4, 0., own);
            for (k, (scale, turn, at)) in (0..).zip(groups) {
                let id = 40 + k * 10;
                let above = [("parent", id + 10, 0)];
                let last = k as usize + 1 == groups.len();
                let links = if last { &[][..] } else { &above[..] };
                f.item("groupLocator", "Texture Group", id, links, &[]);
                put(&mut f, id, id + 1, *scale, *turn, *at);
            }
            let links = [("parent", 3, 1), ("shadeLoc", 21, 0)];
            f.item("noise", "Grain", 11, &links, &[("effect", T("rough"))]);
            let c = f.import();
            let (item, _) = locator(&c, "Grain");
            let m = c.scene.world_matrix(item.id).unwrap();
            let (middle, width) = if follows { (middle, width) } else { (own, 0.4) };
            let off = (m.w_axis.truncate() - glam::DVec3::from(middle)).length();
            assert!(off < 1e-6, "{case} {follows}: {}", m.w_axis);
            let wide = m.x_axis.truncate().length();
            assert!((wide - width).abs() < 1e-6, "{case} {follows}: {wide}");
        }
    }
}

/// Transform items for `owner`, numbered from `id`: an even scale, a turn
/// about Y and a move.
fn put(f: &mut File, owner: u32, id: u32, scale: f64, turn: f64, at: [f64; 3]) {
    for (k, kind, base, v) in [
        (0, "scale", "scl", [scale; 3]),
        (1, "rotation", "rot", [0., turn, 0.]),
        (2, "translation", "pos", at),
    ] {
        let names = ["X", "Y", "Z"].map(|axis| format!("{base}.{axis}"));
        let mut channels: Vec<(&str, Set)> = vec![("type", T("core"))];
        channels.extend(names.iter().zip(v).map(|(n, v)| (n.as_str(), N(v))));
        f.item(kind, "", id + k, &[("xfrmCore", owner, k)], &channels);
    }
}

/// A mask nested in a texture (NMK-01..05, NMK-20, NMK-22): it has no
/// parent, and the masked layer's `shadeLoc` graph leads to it, after its
/// Texture Locator.
#[test]
fn nested_masks_come_in_with_the_layer_they_mask() {
    let mut f = File::with_paint();
    let effect: [(&str, Set); 1] = [("effect", T("diffColor"))];
    f.item("txtrLocator", "Place", 30, &[], &[]);
    let links = [
        ("parent", 3, 1),
        ("shadeLoc", 30, 0),
        ("shadeLoc", 11, 0),
        ("shadeLoc", 13, 0),
    ];
    f.item("constant", "Masked", 10, &links, &effect);
    f.item("constant", "Mask", 11, &[("shadeLoc", 12, 0)], &effect);
    f.item("constant", "Inner", 12, &[], &effect);
    // A second link does nothing.
    f.item("constant", "Extra", 13, &[], &effect);
    // An effect Operandi doesn't have still masks.
    let links = [("parent", 3, 2), ("shadeLoc", 15, 0)];
    f.item("constant", "Masked 2", 14, &links, &effect);
    f.item("constant", "Odd", 15, &[], &[("effect", T("flatness"))]);
    // Parented to a texture is not a mask.
    f.item("constant", "Plain", 16, &[("parent", 3, 3)], &effect);
    f.item("constant", "Child", 17, &[("parent", 16, 0)], &effect);
    // The mask of a layer that can't come in stays out with it.
    let links = [("parent", 3, 4), ("shadeLoc", 19, 0)];
    f.item("val.made.up", "Fancy", 18, &links, &effect);
    f.item("constant", "Lost", 19, &[], &effect);
    // One mask, two layers: the lower one keeps it.
    let links = [("parent", 3, 6), ("shadeLoc", 23, 0)];
    f.item("constant", "Low", 22, &links, &effect);
    f.item("constant", "Shared", 23, &[], &effect);
    let links = [("parent", 3, 7), ("shadeLoc", 23, 0)];
    f.item("constant", "High", 24, &links, &effect);
    // A Material takes a mask; a group doesn't, and still comes in.
    f.item(
        "mask",
        "Group",
        40,
        &[("parent", 1, 2), ("shadeLoc", 43, 0)],
        &[],
    );
    let links = [("parent", 40, 0), ("shadeLoc", 42, 0)];
    f.item("advancedMaterial", "Metal", 41, &links, &[]);
    f.item("constant", "Metal Mask", 42, &[], &effect);
    f.item("constant", "Group Texture", 43, &[], &effect);
    // Two layers that name each other must not go round for ever.
    let links = [("parent", 3, 5), ("shadeLoc", 21, 0)];
    f.item("constant", "Round", 20, &links, &effect);
    f.item("constant", "Trip", 21, &[("shadeLoc", 20, 0)], &effect);

    let c = f.import();
    assert_eq!(
        inside(&c, Some("Paint")),
        [
            "High",
            "Low",
            "Round",
            "Plain",
            "Masked 2",
            "Masked",
            "Paint Material"
        ]
    );
    assert_eq!(inside(&c, Some("Masked")), ["Mask"]);
    assert_eq!(texture(&c, "Mask").effect, TextureEffect::DiffuseColor);
    assert_eq!(inside(&c, Some("Mask")), ["Inner"]);
    assert_eq!(inside(&c, Some("Masked 2")), ["Odd"]);
    assert_eq!(texture(&c, "Odd").effect, TextureEffect::LayerMask);
    assert_eq!(inside(&c, Some("Round")), ["Trip"]);
    assert!(inside(&c, Some("Plain")).is_empty());
    assert_eq!(inside(&c, Some("Low")), ["Shared"]);
    assert!(inside(&c, Some("High")).is_empty());
    assert_eq!(left_out(&c, "layer masks shared by two layers"), 1);
    assert_eq!(inside(&c, Some("Group")), ["Metal"]);
    assert_eq!(inside(&c, Some("Metal")), ["Metal Mask"]);
    assert_eq!(left_out(&c, "layer masks nested in a mask (no effect)"), 1);
    for name in ["Extra", "Child", "Lost", "Group Texture"] {
        assert!(!has(&c, name), "{name} came in");
    }
    assert_eq!(left_out(&c, "constant layers outside the surface tree"), 4);
}

/// A masked layer taken out for its lost neighbour takes its mask along.
#[test]
fn a_nested_mask_goes_with_a_stranded_layer() {
    let mut f = File::with_paint();
    let effect: [(&str, Set); 1] = [("effect", T("diffColor"))];
    f.item("val.made.up", "Fancy", 10, &[("parent", 3, 1)], &effect);
    let links = [("parent", 3, 2), ("shadeLoc", 12, 0)];
    f.item("process", "Shift", 11, &links, &effect);
    f.item("constant", "Mask", 12, &[], &effect);
    let c = f.import();
    assert_eq!(inside(&c, Some("Paint")), ["Paint Material"]);
    assert!(!has(&c, "Mask"));
}
