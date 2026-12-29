//! LXO import keeps the records Operandi has no item for (lxo/kept.rs):
//! a renderer plug-in's material, its node graph with channel links, its
//! settings on the render item and the extra channels it adds to a mesh.
//! Kits read them with `operandi.scene.snapshot lxo:true`.
//!
//! Every file here is written by this test from the format's layout; no
//! saved Modo scenes are used. Type and channel names are made up in the
//! plug-in's style.
use operandi_core::lxo;
use operandi_core::lxo::kept::{KeptItem, KeptValue};
use serde_json::{Value, json};

fn text(out: &mut Vec<u8>, s: &str) {
    let start = out.len();
    out.extend_from_slice(s.as_bytes());
    out.push(0);
    if (out.len() - start) % 2 == 1 {
        out.push(0);
    }
}
fn u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_be_bytes());
}
fn u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_be_bytes());
}
fn f32(out: &mut Vec<u8>, v: f64) {
    out.extend_from_slice(&(v as f32).to_be_bytes());
}

#[derive(Default)]
pub(crate) struct File {
    body: Vec<u8>,
}

impl File {
    pub(crate) fn new(tags: &[&str], names: &[&str]) -> File {
        let mut f = File::default();
        let mut d = Vec::new();
        u32(&mut d, 16);
        u32(&mut d, 0);
        text(&mut d, "Modo by The Foundry");
        f.chunk(b"VRSN", &d);
        let mut d = Vec::new();
        for v in [17, 4001, 1, 123456] {
            u32(&mut d, v);
        }
        text(&mut d, "Modo 17.1v1");
        f.chunk(b"APPV", &d);
        let mut d = Vec::new();
        u32(&mut d, 2);
        f.chunk(b"ENCO", &d);
        f.chunk(b"IASS", &[]);
        let mut d = Vec::new();
        for t in tags {
            text(&mut d, t);
        }
        f.chunk(b"TAGS", &d);
        let mut d = Vec::new();
        u32(&mut d, names.len() as u32);
        for n in names {
            text(&mut d, n);
        }
        f.chunk(b"CHNM", &d);
        f
    }
    pub(crate) fn chunk(&mut self, id: &[u8; 4], data: &[u8]) {
        self.body.extend_from_slice(id);
        u32(&mut self.body, data.len() as u32);
        self.body.extend_from_slice(data);
        if data.len() % 2 == 1 {
            self.body.push(0);
        }
    }
    pub(crate) fn layer(&mut self, name: &str, item: u32) {
        let mut d = Vec::new();
        u16(&mut d, 0);
        u16(&mut d, 0);
        for _ in 0..3 {
            f32(&mut d, 0.);
        }
        text(&mut d, name);
        u16(&mut d, 0xffff);
        f32(&mut d, 0.);
        f32(&mut d, 0.);
        d.extend_from_slice(&[0; 36]);
        u32(&mut d, item);
        self.chunk(b"LAYR", &d);
    }
    /// A quad in XY tagged with material tag 0.
    pub(crate) fn quad(&mut self) {
        let mut d = Vec::new();
        for p in [[0., 0., 0.], [1., 0., 0.], [1., 1., 0.], [0., 1., 0.]] {
            for c in p {
                f32(&mut d, c);
            }
        }
        self.chunk(b"PNTS", &d);
        let mut d = b"FACE".to_vec();
        u16(&mut d, 4);
        for v in [0u16, 3, 2, 1] {
            u16(&mut d, v);
        }
        self.chunk(b"POLS", &d);
        let mut d = b"MATR".to_vec();
        u16(&mut d, 0);
        u16(&mut d, 0);
        self.chunk(b"PTAG", &d);
    }
    pub(crate) fn item(&mut self, kind: &str, name: &str, id: u32, subs: &[([u8; 4], Vec<u8>)]) {
        let mut d = Vec::new();
        text(&mut d, kind);
        text(&mut d, name);
        u32(&mut d, id);
        for (sid, sd) in subs {
            d.extend_from_slice(sid);
            u16(&mut d, sd.len() as u16);
            d.extend_from_slice(sd);
            if sd.len() % 2 == 1 {
                d.push(0);
            }
        }
        self.chunk(b"ITEM", &d);
    }
    /// A flat-tangent float envelope (ENVL) with keys (time, value).
    fn envelope(&mut self, index: u16, keys: &[(f64, f64)]) {
        let mut d = Vec::new();
        u16(&mut d, index);
        u32(&mut d, 0);
        let sub = |d: &mut Vec<u8>, id: &[u8; 4], body: &[u8]| {
            d.extend_from_slice(id);
            u16(d, body.len() as u16);
            d.extend_from_slice(body);
        };
        sub(&mut d, b"PRE ", &1u16.to_be_bytes());
        sub(&mut d, b"POST", &1u16.to_be_bytes());
        for &(t, v) in keys {
            let mut k = Vec::new();
            f32(&mut k, t);
            f32(&mut k, v);
            sub(&mut d, b"KEY ", &k);
            let mut k = Vec::new();
            u16(&mut k, 64);
            u16(&mut k, 0);
            f32(&mut k, 0.);
            f32(&mut k, 0.1);
            f32(&mut k, v);
            sub(&mut d, b"TANI", &k);
            let mut k = Vec::new();
            u32(&mut k, 0);
            u16(&mut k, 64);
            u16(&mut k, 0);
            f32(&mut k, 0.);
            f32(&mut k, 0.1);
            f32(&mut k, 0.);
            sub(&mut d, b"TANO", &k);
        }
        self.chunk(b"ENVL", &d);
    }
    /// An ACTN layer `name` of `kind` with records for items.
    pub(crate) fn action(&mut self, name: &str, kind: &str, id: u32, subs: &[([u8; 4], Vec<u8>)]) {
        let mut d = Vec::new();
        text(&mut d, name);
        text(&mut d, kind);
        u32(&mut d, id);
        for (sid, sd) in subs {
            d.extend_from_slice(sid);
            u16(&mut d, sd.len() as u16);
            d.extend_from_slice(sd);
            if sd.len() % 2 == 1 {
                d.push(0);
            }
        }
        self.chunk(b"ACTN", &d);
    }
    pub(crate) fn bytes(&self) -> Vec<u8> {
        let mut end = File::default();
        let mut d = Vec::new();
        text(&mut d, "setup");
        text(&mut d, "setup");
        u32(&mut d, 900);
        end.chunk(b"ACTN", &d);
        let mut out = b"FORM".to_vec();
        u32(&mut out, (self.body.len() + end.body.len()) as u32 + 4);
        out.extend_from_slice(b"LXOB");
        out.extend_from_slice(&self.body);
        out.extend_from_slice(&end.body);
        out
    }
}

pub(crate) fn link(graph: &str, target: u32, ordinal: u32) -> ([u8; 4], Vec<u8>) {
    let mut d = Vec::new();
    text(&mut d, graph);
    u32(&mut d, target);
    u32(&mut d, ordinal);
    (*b"LINK", d)
}
pub(crate) fn chan_link(from: &str, to: u32, to_channel: &str) -> ([u8; 4], Vec<u8>) {
    let mut d = Vec::new();
    text(&mut d, "chanLinks");
    text(&mut d, from);
    u32(&mut d, to);
    text(&mut d, to_channel);
    (*b"CLNK", d)
}
pub(crate) fn float(index: u16, v: f64) -> ([u8; 4], Vec<u8>) {
    let mut d = Vec::new();
    u16(&mut d, index);
    u16(&mut d, 2);
    f32(&mut d, v);
    (*b"CHAN", d)
}
fn int(index: u16, v: i32) -> ([u8; 4], Vec<u8>) {
    let mut d = Vec::new();
    u16(&mut d, index);
    u16(&mut d, 1);
    d.extend_from_slice(&v.to_be_bytes());
    (*b"CHAN", d)
}
pub(crate) fn string(index: u16, v: &str) -> ([u8; 4], Vec<u8>) {
    let mut d = Vec::new();
    u16(&mut d, index);
    u16(&mut d, 3);
    text(&mut d, v);
    (*b"CHAN", d)
}
fn color(base: &str, rgb: [f64; 3]) -> ([u8; 4], Vec<u8>) {
    let mut d = Vec::new();
    text(&mut d, base);
    u16(&mut d, 2);
    u16(&mut d, 3);
    for (c, x) in ["R", "G", "B"].iter().zip(rgb) {
        text(&mut d, c);
        f32(&mut d, x);
    }
    (*b"CHNV", d)
}
fn gradient(name: &str, env: u16) -> ([u8; 4], Vec<u8>) {
    let mut d = Vec::new();
    text(&mut d, name);
    u16(&mut d, env);
    (*b"GRAD", d)
}

// Channel names in CHNM order.
const PTAG: u16 = 0;
const ROUGH: u16 = 1;
const BRDF: u16 = 2;
const KERNEL: u16 = 3;
const SUBD: u16 = 4;
const MATNODE: u16 = 5;
const NAMES: [&str; 6] = [
    "ptag",
    "roughness",
    "brdf",
    "oc_kernel",
    "oc_octaneSubd",
    "oc_materialnode",
];

/// A mesh with one tagged quad, the tag's mask with a plug-in material
/// under it, a plug-in node feeding the material through a channel link
/// (with a gradient), and the render item with a plug-in setting.
fn plugin_scene() -> Vec<u8> {
    let mut f = File::new(&["Paper"], &NAMES);
    f.layer("Sheet", 10);
    f.quad();
    f.item("mesh", "Sheet", 10, &[int(SUBD, 2)]);
    f.item("polyRender", "", 20, &[string(KERNEL, "PathTracing")]);
    f.item(
        "mask",
        "Paper",
        21,
        &[link("parent", 20, 1), string(PTAG, "Paper")],
    );
    f.item(
        "material.octaneRenderer",
        "Paper Octane",
        22,
        &[link("parent", 21, 0), float(MATNODE, 0.)],
    );
    f.envelope(7, &[(0., 0.25), (1., 0.75)]);
    f.item(
        "cmOctaneUniversalmat",
        "Paper Mat",
        23,
        &[
            link("channelItems", 22, 0),
            float(ROUGH, 0.9),
            string(BRDF, "Octane"),
            color("albedo", [0.7, 0.6, 0.5]),
            chan_link("output", 22, "oc_materialnode"),
            gradient("ramp", 7),
        ],
    );
    // Transforms and Schematic records are not kept.
    f.item("schmNode", "", 30, &[]);
    f.bytes()
}

pub(crate) fn import(bytes: &[u8]) -> lxo::Candidate {
    let mut go = |_: &str| true;
    lxo::parse(bytes, &mut lxo::Control::new(&mut go)).expect("imports")
}

fn kept<'a>(items: &'a [KeptItem], kind: &str) -> &'a KeptItem {
    items
        .iter()
        .find(|i| i.kind == kind)
        .unwrap_or_else(|| panic!("{kind} kept"))
}

#[test]
fn plugin_items_are_kept_with_channels_links_and_gradients() {
    let c = import(&plugin_scene());
    let k = &c.scene.lxo_kept.items;
    let mat = kept(k, "material.octaneRenderer");
    assert_eq!(mat.name, "Paper Octane");
    assert_eq!(mat.item, None);
    assert!(mat.links.iter().any(|l| l.graph == "parent" && l.to == 21));
    let node = kept(k, "cmOctaneUniversalmat");
    assert_eq!(node.channels["brdf"], KeptValue::Text("Octane".into()));
    let KeptValue::Number(r) = node.channels["roughness"] else {
        panic!("roughness is a number")
    };
    assert!((r - 0.9).abs() < 1e-6);
    assert!(node.channels.contains_key("albedo.G"));
    assert_eq!(node.channel_links.len(), 1);
    let l = &node.channel_links[0];
    assert_eq!(
        (
            l.graph.as_str(),
            l.from.as_str(),
            l.to,
            l.to_channel.as_str()
        ),
        ("chanLinks", "output", 22, "oc_materialnode")
    );
    assert_eq!(node.gradients["ramp"], vec![[0., 0.25], [1., 0.75]]);
    assert_eq!(
        kept(k, "polyRender").channels["oc_kernel"],
        KeptValue::Text("PathTracing".into())
    );
    assert_eq!(
        kept(k, "mask").channels["ptag"],
        KeptValue::Text("Paper".into())
    );
    assert!(!k.iter().any(|i| i.kind == "schmNode"));
}

#[test]
fn an_imported_item_keeps_its_plugin_channels_and_names_its_operandi_item() {
    let c = import(&plugin_scene());
    let mesh = kept(&c.scene.lxo_kept.items, "mesh");
    let id = mesh.item.expect("the mesh became an item");
    assert_eq!(c.scene.item(id).expect("item").name, "Sheet");
    assert_eq!(mesh.channels["oc_octaneSubd"], KeptValue::Number(2.));
    // The polygon tag a mask names is the polygons' material.
    let face = c
        .scene
        .item(id)
        .unwrap()
        .mesh
        .faces
        .iter()
        .next()
        .unwrap()
        .clone();
    assert_eq!(face.material, "Paper");
}

#[test]
fn kept_records_survive_save_and_reopen() {
    let c = import(&plugin_scene());
    let bytes = operandi_core::persistence::encode(&c.scene).expect("saves");
    let again = operandi_core::persistence::decode(&bytes).expect("reopens");
    assert_eq!(again.lxo_kept, c.scene.lxo_kept);
    let doc: Value = serde_json::from_slice(&bytes).expect("json");
    assert_eq!(doc["version"], 88);
}

#[test]
fn a_scene_without_kept_records_keeps_its_older_version() {
    let scene = operandi_core::Scene::default();
    let bytes = operandi_core::persistence::encode(&scene).expect("saves");
    let doc: Value = serde_json::from_slice(&bytes).expect("json");
    assert!(doc["version"].as_u64().unwrap() < 88);
    assert!(doc["scene"].get("lxo_kept").is_none());
}

#[test]
fn the_snapshot_gives_kept_records_only_when_asked() {
    let c = import(&plugin_scene());
    let e = operandi_core::Editor {
        scene: c.scene,
        ..Default::default()
    };
    let ask = |args: Value| -> Value {
        let Value::Object(a) = args else {
            unreachable!()
        };
        let text = operandi_core::scene_snapshot::answer(&e, "operandi.scene.snapshot", &a)
            .expect("answers")
            .expect("ok");
        serde_json::from_str(&text).expect("json")
    };
    let plain = ask(json!({}));
    assert!(plain.get("lxo").is_none());
    // A summary says there are records to ask for.
    assert_eq!(plain["lxo_kept"]["items"], 5);
    let s = ask(json!({"lxo": true}));
    let items = s["lxo"]["items"].as_array().expect("items");
    let node = items
        .iter()
        .find(|i| i["kind"] == "cmOctaneUniversalmat")
        .expect("node");
    assert_eq!(node["channels"]["brdf"], "Octane");
    assert_eq!(node["channel_links"][0]["to_channel"], "oc_materialnode");
    let mesh = items.iter().find(|i| i["kind"] == "mesh").expect("mesh");
    assert_eq!(mesh["item"], 11);
    assert!(s["materials"].get("Paper").is_some());
}

/// Opt-in: imports the LXO named by `OPERANDI_LXO_PROBE` and writes its
/// snapshot (with `lxo` and all geometry) to `OPERANDI_LXO_PROBE_OUT`,
/// for checking a kit against a real scene without the app:
/// `OPERANDI_LXO_PROBE=scene.lxo OPERANDI_LXO_PROBE_OUT=snap.json cargo test --locked --workspace -- lxo_kept::probe --ignored`
#[test]
#[ignore = "needs OPERANDI_LXO_PROBE, a scene file"]
fn probe() {
    let Ok(path) = std::env::var("OPERANDI_LXO_PROBE") else {
        return;
    };
    let mut go = |_: &str| true;
    let mut control = lxo::Control::new(&mut go);
    // As the app does for big scenes: working memory beyond the 1 GiB default.
    control.limits.working_bytes = 16 << 30;
    let c = lxo::load(std::path::Path::new(&path), &mut control).expect("imports");
    let mut e = operandi_core::Editor {
        scene: c.scene,
        ..Default::default()
    };
    // OPERANDI_LXO_PROBE_CAMERA=<name>: render through that camera.
    if let Ok(name) = std::env::var("OPERANDI_LXO_PROBE_CAMERA") {
        e.scene.render_camera = e
            .scene
            .items
            .iter()
            .find(|i| i.camera.is_some() && i.name == name)
            .map(|i| i.id);
    }
    // The geometry of what renders: shown meshes, and hidden ones whose
    // Render switch is On in the file.
    let on: std::collections::BTreeSet<u64> = e
        .scene
        .lxo_kept
        .items
        .iter()
        .filter(|k| k.channels.get("render") == Some(&KeptValue::Text("on".into())))
        .filter_map(|k| k.item)
        .collect();
    let ids: Vec<String> = e
        .scene
        .items
        .iter()
        .filter(|i| i.is_mesh() && (e.scene.shows(i) || on.contains(&i.id)))
        .map(|i| i.id.to_string())
        .collect();
    let Value::Object(a) = json!({"lxo": true, "geometry": ids.join(",")}) else {
        unreachable!()
    };
    let text = operandi_core::scene_snapshot::answer(&e, "operandi.scene.snapshot", &a)
        .expect("answers")
        .expect("ok");
    let out = std::env::var("OPERANDI_LXO_PROBE_OUT").unwrap_or_else(|_| "snapshot.json".into());
    std::fs::write(&out, text).expect("writes");
    println!(
        "{} kept records, {} items",
        e.scene.lxo_kept.items.len(),
        e.scene.items.len()
    );
}

fn owner(id: u32) -> ([u8; 4], Vec<u8>) {
    let mut d = Vec::new();
    u32(&mut d, id);
    (*b"ITEM", d)
}

/// An action-layer string record: name index, type, no envelope, value.
fn action_string(index: u16, v: &str) -> ([u8; 4], Vec<u8>) {
    let mut d = Vec::new();
    u16(&mut d, index);
    u16(&mut d, 3);
    u16(&mut d, 0);
    text(&mut d, v);
    (*b"CHAN", d)
}

/// Two locators with a mesh each: a render pass listed before the scene
/// layer hides the first, the scene layer hides the second.
fn pass_scene() -> Vec<u8> {
    let mut f = File::new(&["Default"], &["visible", "render"]);
    for (mesh, loc, name) in [(10, 20, "A"), (11, 21, "B")] {
        f.layer(name, mesh);
        f.quad();
        f.item("locator", name, loc, &[]);
        f.item("mesh", name, mesh, &[link("parent", loc, 0)]);
    }
    f.action(
        "02_Black",
        "scene",
        50,
        &[owner(20), action_string(0, "allOff")],
    );
    f.action(
        "scene",
        "scene",
        51,
        &[
            owner(21),
            action_string(0, "allOff"),
            action_string(1, "on"),
        ],
    );
    f.bytes()
}

#[test]
fn a_render_pass_listed_first_is_not_the_scene_layer() {
    let c = import(&pass_scene());
    let shows = |name: &str| {
        let i = c
            .scene
            .items
            .iter()
            .find(|i| i.name == name && i.is_mesh())
            .expect("mesh");
        c.scene.shows(i)
    };
    assert!(shows("A"), "the pass's value isn't the scene's");
    assert!(!shows("B"), "the scene layer hides B's locator and so B");
    // The kept records carry the scene layer's values too.
    let loc_b = c
        .scene
        .lxo_kept
        .items
        .iter()
        .find(|k| k.id == 21)
        .expect("kept locator");
    assert_eq!(loc_b.channels["render"], KeptValue::Text("on".into()));
}

#[test]
fn a_mesh_instance_without_its_own_eye_takes_its_sources() {
    let mut f = File::new(&["Default"], &["visible"]);
    f.layer("Source", 10);
    f.quad();
    f.item("mesh", "Source", 10, &[string(0, "allOff")]);
    f.item("meshInst", "Copy", 11, &[link("source", 10, 0)]);
    f.item(
        "meshInst",
        "Own",
        12,
        &[link("source", 10, 0), string(0, "default")],
    );
    let c = import(&f.bytes());
    let shows = |name: &str| {
        let i = c.scene.items.iter().find(|i| i.name == name).expect("item");
        c.scene.shows(i)
    };
    assert!(!shows("Source"));
    assert!(
        !shows("Copy"),
        "an untouched instance shares the hidden eye"
    );
    assert!(shows("Own"), "an instance's own eye wins");
}

#[test]
fn the_render_items_camera_becomes_the_render_camera() {
    let mut f = File::new(&["Default"], &["visible"]);
    f.item("camera", "Front", 30, &[]);
    f.item("camera", "Hero", 31, &[]);
    f.item(
        "polyRender",
        "",
        40,
        &[link("shadeLoc", 31, 0), link("shadeLoc", 30, 0)],
    );
    let c = import(&f.bytes());
    let id = c.scene.render_camera.expect("a render camera");
    assert_eq!(c.scene.item(id).expect("camera").name, "Hero");
}

#[test]
fn lxo_scene_materials_cap_out_of_range_refractive_indices() {
    use operandi_core::shader_tree::NodeKind;

    let mut f = File::new(&["Default"], &["useRefIdx", "refIndex", "specAmt"]);
    f.layer("Quad", 10);
    f.quad();
    f.item("mesh", "Quad", 10, &[]);
    f.item("polyRender", "Render", 20, &[]);
    f.item(
        "advancedMaterial",
        "Explicit index",
        30,
        &[link("parent", 20, 0), int(0, 1), float(1, 14.)],
    );
    f.item(
        "advancedMaterial",
        "Derived index",
        31,
        &[link("parent", 20, 1), float(2, 0.9)],
    );
    f.item(
        "advancedMaterial",
        "Valid index",
        32,
        &[link("parent", 20, 2), int(0, 1), float(1, 1.5)],
    );
    let candidate = import(&f.bytes());
    for (name, expected) in [
        ("Explicit index", 10.),
        ("Derived index", 10.),
        ("Valid index", 1.5),
    ] {
        let node = candidate
            .scene
            .shader_tree
            .nodes
            .iter()
            .find(|n| n.name == name)
            .unwrap();
        let NodeKind::Material(channels) = &node.kind else {
            panic!("{name} should import as a material");
        };
        assert_eq!(channels.refractive_index, expected);
    }
    assert!(
        candidate
            .report
            .notes
            .iter()
            .any(|note| { note.contains("Refractive Index") && note.contains("clamped") })
    );
}

fn two_material_scene() -> Vec<u8> {
    let mut f = File::new(&["Ochre", "Indigo"], &["rough", "ptag"]);
    f.layer("Panels", 10);
    f.quad();
    // A second triangle in the same mesh, using the other material tag.
    let mut polygon = b"FACE".to_vec();
    for value in [3, 0, 1, 3] {
        u16(&mut polygon, value);
    }
    f.chunk(b"POLS", &polygon);
    let mut tag = b"MATR".to_vec();
    u16(&mut tag, 0);
    u16(&mut tag, 1);
    f.chunk(b"PTAG", &tag);
    f.item("mesh", "Panels", 10, &[]);
    f.item("polyRender", "Render", 20, &[]);
    f.item(
        "advancedMaterial",
        "Base Material",
        30,
        &[link("parent", 20, 0), color("diffCol", [0.5; 3])],
    );
    for (index, (name, rgb, roughness)) in [
        ("Ochre", [0.75, 0.5, 0.125], 0.25),
        ("Indigo", [0.125, 0.25, 0.75], 0.75),
    ]
    .into_iter()
    .enumerate()
    {
        let mask = 21 + index as u32 * 2;
        f.item(
            "mask",
            name,
            mask,
            &[link("parent", 20, index as u32 + 1), string(1, name)],
        );
        f.item(
            "advancedMaterial",
            name,
            mask + 1,
            &[
                link("parent", mask, 0),
                color("diffCol", rgb),
                float(0, roughness),
            ],
        );
    }

    f.bytes()
}

#[test]
fn lxo_scene_materials_keep_distinct_values() {
    use operandi_core::shader_eval::{Ch, Context, Expr};
    use operandi_core::shader_tree::NodeKind;

    let candidate = import(&two_material_scene());
    assert_eq!(candidate.report.materials, ["Indigo", "Ochre"]);
    let scene = &candidate.scene;
    let tree = &scene.shader_tree;
    assert_eq!(
        tree.children(None)
            .filter(|node| matches!(node.kind, NodeKind::Material(_)))
            .count(),
        1,
        "the imported Base Material replaces the default"
    );
    assert_eq!(
        tree.children(None)
            .filter(|node| matches!(node.kind, NodeKind::Group(_)))
            .map(|node| node.name.as_str())
            .collect::<Vec<_>>(),
        ["Indigo", "Ochre"],
        "root groups follow link order, top first"
    );
    let mesh = &scene.items[0];
    for (tag, rgb, roughness) in [
        ("Ochre", [0.75, 0.5, 0.125], 0.25),
        ("Indigo", [0.125, 0.25, 0.75], 0.75),
    ] {
        let face = mesh
            .mesh
            .faces
            .iter()
            .find(|face| face.material == tag)
            .unwrap();
        let id = tree.material_for_tag(tag).expect("tag has no material");
        let node = tree.get(id).unwrap();
        let NodeKind::Material(material) = &node.kind else {
            panic!("expected a material for {tag}");
        };
        assert_eq!(material.diffuse_color, rgb);
        assert_eq!(material.roughness, roughness);
        let surface = tree.evaluate(&Context {
            item: mesh.id,
            ancestors: &[],
            material: &face.material,
            part: face.part.as_deref(),
            sets: &[],
            locators: &[],
        });
        assert_eq!(surface.get(Ch::DiffuseColor), &Expr::Const(rgb));
        assert_eq!(surface.get(Ch::Roughness), &Expr::Const([roughness; 3]));
    }
    let saved = operandi_core::persistence::encode(scene).unwrap();
    let reopened = operandi_core::persistence::decode(&saved).unwrap();
    assert_eq!(reopened.shader_tree, *tree);
}

#[test]
fn lxo_scene_material_conversion_can_be_cancelled() {
    let mut progress = |stage: &str| stage != "scene materials";
    let mut control = lxo::Control::new(&mut progress);
    let error = lxo::parse(&two_material_scene(), &mut control).unwrap_err();
    assert_eq!(error.category, "cancelled");
}

fn replicator_file() -> File {
    let mut f = File::new(&["Default"], &["visible"]);
    f.layer("Points", 10);
    f.quad();
    f.layer("Probe", 11);
    f.quad();
    // as Modo writes it: the replicator's particle link names the
    // prototype, the point source's own particle link the replicator
    f.item("mesh", "Points", 10, &[link("particle", 12, 0)]);
    f.item("mesh", "Probe", 11, &[]);
    f.item(
        "replicator",
        "Sphere replicator",
        12,
        &[link("particle", 11, 0)],
    );
    f.item("replicator", "Empty", 13, &[]);
    f
}

#[test]
fn a_replicator_copies_its_prototype_onto_its_point_sources_points() {
    let c = import(&replicator_file().bytes());
    let id = |name: &str| {
        c.scene
            .items
            .iter()
            .find(|i| i.name == name)
            .expect(name)
            .id
    };
    let rep = c
        .scene
        .items
        .iter()
        .find(|i| i.name == "Sphere replicator")
        .and_then(|i| i.replicator.as_ref())
        .expect("a replicator");
    assert_eq!(rep.point_source, id("Points"));
    assert_eq!(rep.prototype, id("Probe"));
    let empty = c.scene.items.iter().find(|i| i.name == "Empty").unwrap();
    let unset = empty.replicator.as_ref().expect("empty Instancer");
    assert_eq!((unset.point_source, unset.prototype), (0, 0));
    assert!(operandi_core::replicator::copies(&c.scene, empty.id, false).is_empty());
    assert_eq!(
        operandi_core::replicator::copies(&c.scene, id("Sphere replicator"), false).len(),
        4
    );
}

#[test]
fn importing_lxo_remaps_replicator_links_and_preserves_scatter() {
    use operandi_core::{Command, Editor, Scene, persistence, replicator};
    let candidate = import(&replicator_file().bytes());
    let mut e = Editor::default();
    // Occupy the raw import's mesh ids (11 and 12) in the destination.
    for _ in 0..12 {
        e.scene.new_mesh().unwrap();
    }
    let before = e.scene.clone();
    e.dispatch(Command::ImportScene {
        scene: Box::new(candidate.scene),
    })
    .unwrap();
    let check = |scene: &Scene| {
        let lookup = |name: &str| scene.items.iter().find(|i| i.name == name).unwrap().id;
        let id = lookup("Sphere replicator");
        let rep = scene.item(id).unwrap().replicator.as_ref().unwrap();
        assert_eq!(
            (rep.point_source, rep.prototype),
            (lookup("Points"), lookup("Probe"))
        );
        assert!(before.item(rep.point_source).is_none() && before.item(rep.prototype).is_none());
        let copies = replicator::copies(scene, id, false);
        assert_eq!(copies.len(), 4);
        assert!(copies.iter().all(|c| c.source == rep.prototype));
    };
    check(&e.scene);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.items, before.items);
    e.dispatch(Command::Redo).unwrap();
    check(&e.scene);
    check(&persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap());
}

#[test]
fn replicator_drops_unsupported_and_ambiguous_links_with_warnings() {
    let mut f = replicator_file();
    f.item(
        "camera",
        "Camera",
        1,
        &[link("particle", 12, 0), link("particle", 20, 0)],
    );
    f.item("replicator", "Invalid", 20, &[link("source", 1, 0)]);
    f.item("groupLocator", "Group", 21, &[]);
    f.layer("Child", 22);
    f.quad();
    f.item(
        "mesh",
        "Child",
        22,
        &[link("parent", 21, 0), link("particle", 23, 0)],
    );
    f.item("replicator", "Grouped", 23, &[link("source", 21, 0)]);
    f.item("mesh", "Other", 24, &[link("particle", 12, 0)]);
    let c = import(&f.bytes());
    let settings = |id| c.scene.item(id).unwrap().replicator.as_ref().unwrap();
    assert_eq!((settings(21).point_source, settings(21).prototype), (0, 0));
    assert_eq!((settings(13).point_source, settings(13).prototype), (0, 12));
    for warning in [
        "unsupported Replicator point source links",
        "unsupported Replicator prototype links",
        "ambiguous Replicator point source",
    ] {
        assert!(c.report.omissions.contains_key(warning), "{warning}");
    }
    let grouped = operandi_core::replicator::copies(&c.scene, 24, false);
    assert_eq!(grouped.len(), 4);
    assert!(grouped.iter().all(|c| c.source == 23));
}

#[test]
fn import_clears_excluded_replicator_links_even_when_destination_ids_match() {
    use operandi_core::{Command, Editor, replicator::Variant};
    let mut source = import(&replicator_file().bytes()).scene;
    let rep = source.item_mut(13).unwrap().replicator.as_mut().unwrap();
    let excluded = rep.point_source;
    let kept = rep.prototype;
    rep.members = vec![excluded, kept];
    rep.variants = vec![
        Variant {
            item: excluded,
            ..Default::default()
        },
        Variant {
            item: kept,
            weight: 2.,
            ..Default::default()
        },
    ];
    source.items.retain(|i| i.id != excluded);
    source.select_item(None);
    let mut e = Editor::default();
    for _ in 0..12 {
        e.scene.new_mesh().unwrap();
    }
    assert!(e.scene.item(excluded).is_some());
    e.dispatch(Command::ImportScene {
        scene: Box::new(source),
    })
    .unwrap();
    let prototype = e.scene.items.iter().find(|i| i.name == "Probe").unwrap().id;
    let rep = e
        .scene
        .items
        .iter()
        .find(|i| i.name == "Sphere replicator")
        .unwrap()
        .replicator
        .as_ref()
        .unwrap();
    assert_eq!(rep.point_source, 0);
    assert_eq!(rep.prototype, prototype);
    assert_eq!(rep.members, [prototype]);
    assert_eq!(
        rep.variants,
        [Variant {
            item: prototype,
            weight: 2.,
            ..Default::default()
        }]
    );
}
