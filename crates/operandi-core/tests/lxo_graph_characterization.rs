//! Characterization of LXO rig-graph import: what comes in today, checked
//! by evaluating the imported rig (`rig_eval`) rather than by counting
//! pieces. Each file is written here, byte by byte, from the layout the
//! importer reads (`lxo/phase1.rs`, `rig_import.rs`, `user_channels.rs`,
//! `schematic_import.rs`); no file from another program is used.
//!
//! Tests named `gap_*` pin today's behaviour where the import loses part of
//! a graph Operandi could represent. Their comments say what a fix should
//! make them assert instead; a fix flips them on purpose.
use operandi_core::animation::ChannelKey;
use operandi_core::persistence;
use operandi_core::{Scene, lxo, rig, rig_eval, rig_expression};

// --- writing --------------------------------------------------------------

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

type Sub = ([u8; 4], Vec<u8>);

/// A Modo 17-style scene file, chunk by chunk.
#[derive(Default)]
struct File {
    body: Vec<u8>,
}

impl File {
    fn new() -> File {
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
        text(&mut d, "Default");
        f.chunk(b"TAGS", &d);
        let mut d = Vec::new();
        u32(&mut d, NAMES.len() as u32);
        for n in NAMES {
            text(&mut d, n);
        }
        f.chunk(b"CHNM", &d);
        f
    }
    fn chunk(&mut self, id: &[u8; 4], data: &[u8]) {
        self.body.extend_from_slice(id);
        u32(&mut self.body, data.len() as u32);
        self.body.extend_from_slice(data);
        if data.len() % 2 == 1 {
            self.body.push(0);
        }
    }
    fn item(&mut self, kind: &str, name: &str, id: u32, subs: &[Sub]) {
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
    /// An envelope with linear-looking keys `(time, value)`, flat ends.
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
        let slope = (keys[1].1 - keys[0].1) / (keys[1].0 - keys[0].0);
        for (i, &(t, v)) in keys.iter().enumerate() {
            let gap = |j: Option<usize>| j.map_or(0., |j: usize| (keys[j].0 - t).abs());
            let w_in = gap(i.checked_sub(1)) / 3. * (1. + slope * slope).sqrt();
            let w_out =
                gap((i + 1 < keys.len()).then_some(i + 1)) / 3. * (1. + slope * slope).sqrt();
            let mut k = Vec::new();
            f32(&mut k, t);
            f32(&mut k, v);
            sub(&mut d, b"KEY ", &k);
            let mut k = Vec::new();
            u16(&mut k, 64);
            u16(&mut k, 0);
            f32(&mut k, slope);
            f32(&mut k, w_in);
            f32(&mut k, v);
            sub(&mut d, b"TANI", &k);
            let mut k = Vec::new();
            u32(&mut k, 0);
            u16(&mut k, 64);
            u16(&mut k, 0);
            f32(&mut k, slope);
            f32(&mut k, w_out);
            f32(&mut k, 0.);
            sub(&mut d, b"TANO", &k);
        }
        self.chunk(b"ENVL", &d);
    }
    /// The file, ending with an empty setup action as every Modo file has.
    fn bytes(&self) -> Vec<u8> {
        let mut end = File::default();
        let mut d = Vec::new();
        text(&mut d, "setup");
        text(&mut d, "setup");
        u32(&mut d, 2);
        end.chunk(b"ACTN", &d);
        let mut out = b"FORM".to_vec();
        u32(&mut out, (self.body.len() + end.body.len()) as u32 + 4);
        out.extend_from_slice(b"LXOB");
        out.extend_from_slice(&self.body);
        out.extend_from_slice(&end.body);
        out
    }
}

/// Channel names, in CHNM order; `CHAN` records point at them by index.
const NAMES: [&str; 18] = [
    "type",
    "order",
    "visible",
    "operation",
    "input1",
    "input2",
    "inputA",
    "inputB",
    "enable",
    "Lift",
    "Width",
    "joints",
    "interpolation",
    "world",
    "blend",
    "percent",
    "axis",
    "parent",
];
const JOINTS: u16 = 11;
const INTERPOLATION: u16 = 12;
const WORLD: u16 = 13;
const BLEND: u16 = 14;
const PERCENT: u16 = 15;
const AXIS: u16 = 16;
const PARENT: u16 = 17;
const TYPE: u16 = 0;
const OPERATION: u16 = 3;
const INPUT1: u16 = 4;
const INPUT2: u16 = 5;
const INPUT_B: u16 = 7;
const LIFT: u16 = 9;
const WIDTH: u16 = 10;

fn link(graph: &str, target: u32) -> Sub {
    let mut d = Vec::new();
    text(&mut d, graph);
    u32(&mut d, target);
    u32(&mut d, 0);
    (*b"LINK", d)
}
/// A channel link, stored on the driving item.
fn clink(graph: &str, from_channel: &str, to: u32, to_channel: &str) -> Sub {
    let mut d = Vec::new();
    text(&mut d, graph);
    text(&mut d, from_channel);
    u32(&mut d, to);
    text(&mut d, to_channel);
    (*b"CLNK", d)
}
fn float(index: u16, v: f64) -> Sub {
    let mut d = Vec::new();
    u16(&mut d, index);
    u16(&mut d, 2);
    f32(&mut d, v);
    (*b"CHAN", d)
}
fn string(index: u16, v: &str) -> Sub {
    let mut d = Vec::new();
    u16(&mut d, index);
    u16(&mut d, 3);
    text(&mut d, v);
    (*b"CHAN", d)
}
/// A string channel by name (an expression).
fn named_string(name: &str, v: &str) -> Sub {
    let mut d = Vec::new();
    text(&mut d, name);
    text(&mut d, v);
    (*b"CHNS", d)
}
fn vector(base: &str, v: [f64; 3]) -> Sub {
    let mut d = Vec::new();
    text(&mut d, base);
    u16(&mut d, 2);
    u16(&mut d, 3);
    for (c, x) in ["X", "Y", "Z"].iter().zip(v) {
        text(&mut d, c);
        f32(&mut d, x);
    }
    (*b"CHNV", d)
}
fn tag(id: &[u8; 4], value: &str) -> Sub {
    let mut d = id.to_vec();
    text(&mut d, value);
    (*b"ITAG", d)
}
/// A user channel definition (`UCHN`): one float channel, no hints.
fn user_float(name: &str, ty: &str) -> Sub {
    let mut d = Vec::new();
    text(&mut d, name);
    text(&mut d, ty);
    u32(&mut d, 0);
    u32(&mut d, 0);
    u32(&mut d, 0);
    f32(&mut d, 0.);
    u16(&mut d, 0);
    (*b"UCHN", d)
}

/// A locator `id` named `name` with a core translation item `id + 100`
/// (holding `pos` and `pos_links`) and a core rotation item `id + 200`
/// (holding `rot_links`).
fn locator(f: &mut File, id: u32, name: &str, pos: [f64; 3], pos_links: &[Sub], rot_links: &[Sub]) {
    f.item("locator", name, id, &[]);
    let mut subs = vec![
        string(TYPE, "core"),
        vector("pos", pos),
        link("xfrmCore", id),
    ];
    subs.extend(pos_links.iter().cloned());
    f.item("translation", "", id + 100, &subs);
    let mut subs = vec![
        string(TYPE, "core"),
        vector("rot", [0.; 3]),
        link("xfrmCore", id),
    ];
    subs.extend(rot_links.iter().cloned());
    f.item("rotation", "", id + 200, &subs);
}
const A: u32 = 1;
const B: u32 = 2;
const C: u32 = 3;
fn pos(id: u32) -> u32 {
    id + 100
}
fn rot(id: u32) -> u32 {
    id + 200
}

// --- reading --------------------------------------------------------------

fn import(f: &File) -> lxo::Candidate {
    let mut go = |_: &str| true;
    lxo::parse(&f.bytes(), &mut lxo::Control::new(&mut go)).unwrap()
}

fn id(s: &Scene, name: &str) -> u64 {
    s.items.iter().find(|i| i.name == name).unwrap().id
}

/// The value the evaluated rig gives `name`'s `channel`; `None` when no
/// piece drives it.
fn driven(s: &Scene, name: &str, channel: &str) -> Option<f64> {
    let key = ChannelKey::new(id(s, name), channel);
    let r = rig_eval::evaluate(s);
    r.driven
        .iter()
        .rev()
        .find(|(k, _)| *k == key)
        .map(|(_, v)| *v)
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-5
}

fn omissions(c: &lxo::Candidate) -> String {
    let list: Vec<String> = c.report.omissions.keys().cloned().collect();
    list.join("\n")
}

/// The count of one omission line, if the report has it.
fn omission(c: &lxo::Candidate, line: &str) -> Option<usize> {
    c.report.omissions.get(line).copied()
}

fn kinds(s: &Scene) -> Vec<&str> {
    s.animation
        .rig
        .pieces
        .iter()
        .map(|p| p.kind.as_str())
        .collect()
}

/// Saves `s` in Operandi's own format and opens it again.
fn reopen(s: &Scene) -> Scene {
    persistence::decode(&persistence::encode(s).unwrap()).unwrap()
}

// --- channel links (LXA-71) -----------------------------------------------

#[test]
fn a_direct_link_drives_the_linked_channel_with_the_drivers_value() {
    let mut f = File::new();
    let to = pos(B);
    locator(
        &mut f,
        A,
        "A",
        [2., 0., 0.],
        &[clink("chanLinks", "pos.X", to, "pos.Y")],
        &[],
    );
    locator(&mut f, B, "B", [0.; 3], &[], &[]);
    let c = import(&f);
    assert_eq!(kinds(&c.scene), ["link"]);
    assert_eq!(driven(&c.scene, "B", "pos.Y"), Some(2.));
    // The evaluated scene moves B: the link is live, not a baked value.
    let mut s = c.scene.clone();
    let key = ChannelKey::new(id(&s, "A"), "pos.X");
    operandi_core::animation::write(&mut s, &key, 7.).unwrap();
    assert_eq!(driven(&s, "B", "pos.Y"), Some(7.));
}

#[test]
fn a_link_from_a_distance_to_a_rotation_turns_display_units_into_radians() {
    // LXO-AR-Q03 (provisional): 90 drives 90 degrees.
    let mut f = File::new();
    let to = rot(B);
    locator(
        &mut f,
        A,
        "A",
        [90., 0., 0.],
        &[clink("chanLinks", "pos.X", to, "rot.Z")],
        &[],
    );
    locator(&mut f, B, "B", [0.; 3], &[], &[]);
    let c = import(&f);
    assert_eq!(kinds(&c.scene), ["mod.expression"]);
    let v = driven(&c.scene, "B", "rot.Z").unwrap();
    assert!(close(v, std::f64::consts::FRAC_PI_2), "{v}");
}

// --- modifiers (LXA-74) -----------------------------------------------------

/// A Math modifier `id` with `op`, `inputs` (wired or constant values) and
/// its output wired to `to_item`'s `to_channel`.
fn math(f: &mut File, id: u32, op: &str, extra: &[Sub], outs: &[(u32, &str)]) {
    let mut subs = vec![string(OPERATION, op)];
    subs.extend(extra.iter().cloned());
    for (to, ch) in outs {
        subs.push(clink("chanLinks", "output", *to, ch));
    }
    f.item("cmMathBasic", "", id, &subs);
}

#[test]
fn a_math_modifier_with_one_constant_input_becomes_an_expression() {
    let mut f = File::new();
    let links = [clink("chanLinks", "pos.X", 40, "input1")];
    locator(&mut f, A, "A", [2., 0., 0.], &links, &[]);
    locator(&mut f, B, "B", [0.; 3], &[], &[]);
    math(
        &mut f,
        40,
        "sub",
        &[float(INPUT2, 5.)],
        &[(pos(B), "pos.X")],
    );
    let c = import(&f);
    assert_eq!(kinds(&c.scene), ["mod.expression"]);
    assert_eq!(driven(&c.scene, "B", "pos.X"), Some(-3.));
}

#[test]
fn an_expression_modifier_reads_wired_and_constant_inputs() {
    let mut f = File::new();
    let links = [clink("chanLinks", "pos.X", 41, "inputA")];
    locator(&mut f, A, "A", [2., 0., 0.], &links, &[]);
    locator(&mut f, B, "B", [0.; 3], &[], &[]);
    f.item(
        "Expression",
        "",
        41,
        &[
            named_string("expression", "A * B + 1"),
            float(INPUT_B, 4.),
            clink("chanLinks", "output", pos(B), "pos.Y"),
        ],
    );
    let c = import(&f);
    assert_eq!(kinds(&c.scene), ["mod.expression"]);
    assert_eq!(driven(&c.scene, "B", "pos.Y"), Some(9.));
}

#[test]
fn gap_a_modifier_feeding_another_modifier_is_lost() {
    // (A.pos.X + A.pos.Y) * 10 should give B.pos.X = 50. Today the first
    // modifier drives no item channel, so it is left out, and the second
    // reads its wired input as the stored constant (0): B.pos.X = 0.
    let mut f = File::new();
    let links = [
        clink("chanLinks", "pos.X", 40, "input1"),
        clink("chanLinks", "pos.Y", 40, "input2"),
    ];
    locator(&mut f, A, "A", [2., 3., 0.], &links, &[]);
    locator(&mut f, B, "B", [0.; 3], &[], &[]);
    math(&mut f, 40, "add", &[], &[(42, "input1")]);
    math(
        &mut f,
        42,
        "mul",
        &[float(INPUT1, 0.), float(INPUT2, 10.)],
        &[(pos(B), "pos.X")],
    );
    let c = import(&f);
    assert_eq!(kinds(&c.scene), ["mod.expression"]);
    assert_eq!(driven(&c.scene, "B", "pos.X"), Some(0.));
    assert!(
        omissions(&c).contains("modifiers that drive nothing"),
        "{}",
        omissions(&c)
    );
    // The second modifier's input from the first is named (G1 is still
    // a wrong value, but no longer a silent one).
    assert_eq!(
        omission(
            &c,
            "modifier inputs wired from another rig item (read as a fixed value) not imported"
        ),
        Some(1)
    );
}

// --- channel relationships (LXA-110) and constraints (LXA-72) ---------------

#[test]
fn a_channel_relationship_maps_the_driver_through_its_curve() {
    let mut f = File::new();
    let links = [clink("chanLinks", "pos.X", 43, "input")];
    locator(&mut f, A, "A", [0.5, 0., 0.], &links, &[]);
    locator(&mut f, B, "B", [0.; 3], &[], &[]);
    f.envelope(0, &[(0., 0.), (1., 10.)]);
    let mut grad = Vec::new();
    text(&mut grad, "value");
    u16(&mut grad, 0);
    f.item(
        "cmChannelRelation",
        "",
        43,
        &[
            (*b"GRAD", grad),
            clink("chanLinks", "output", pos(B), "pos.Y"),
        ],
    );
    let c = import(&f);
    assert_eq!(kinds(&c.scene), ["link"]);
    let v = driven(&c.scene, "B", "pos.Y").unwrap();
    assert!(close(v, 5.), "{v}");
}

#[test]
fn a_position_constraint_puts_the_item_on_its_target() {
    let mut f = File::new();
    locator(&mut f, B, "B", [0.; 3], &[], &[]);
    f.item(
        "locator",
        "C",
        C,
        &[clink("chanLinks", "worldMatrix", 44, "matrixInput")],
    );
    let subs = [
        string(TYPE, "core"),
        vector("pos", [3., 4., 5.]),
        link("xfrmCore", C),
    ];
    f.item("translation", "", pos(C), &subs);
    f.item(
        "cmTransformConstraint",
        "",
        44,
        &[string(OPERATION, "pos"), link("chanMods", B)],
    );
    let c = import(&f);
    assert_eq!(kinds(&c.scene), ["position"]);
    let r = rig_eval::evaluate(&c.scene);
    let at = r.world[&id(&c.scene, "B")].w_axis.truncate();
    assert!((at - glam::DVec3::new(3., 4., 5.)).length() < 1e-6, "{at}");
}

// --- schematic pages (SC-72) and save/reopen --------------------------------

/// A workspace page 50 with node records for locator A (60) and the
/// Math modifier 40 (61).
fn page(f: &mut File) {
    let ws = [tag(b"GTYP", "assembly"), tag(b"SGID", "workspace")];
    f.item("assembly", "RIG", 50, &ws);
    let record = |pos: &str| vec![link("schmItem", 50), tag(b"NPOS", pos)];
    f.item("schmNode", "", 60, &record("x=0 y=0"));
    f.item("schmNode", "", 61, &record("x=40 y=0"));
}

#[test]
fn an_imported_graph_keeps_its_page_and_evaluates_the_same_after_reopening() {
    let mut f = File::new();
    page(&mut f);
    let links = [
        clink("chanLinks", "pos.X", 40, "input1"),
        clink("chanLinks", "pos.Y", 40, "input2"),
    ];
    f.item("locator", "A", A, &[link("schmItem", 60)]);
    let subs = [
        string(TYPE, "core"),
        vector("pos", [2., 3., 0.]),
        link("xfrmCore", A),
    ];
    let mut subs = subs.to_vec();
    subs.extend(links);
    f.item("translation", "", pos(A), &subs);
    locator(&mut f, B, "B", [0.; 3], &[], &[]);
    math(
        &mut f,
        40,
        "add",
        &[link("schmItem", 61)],
        &[(pos(B), "pos.Z")],
    );
    let c = import(&f);
    let piece = c.scene.animation.rig.pieces[0].id;
    let ws = &c.scene.animation.rig.workspaces;
    assert_eq!(ws.len(), 1);
    assert_eq!(ws[0].name, "RIG");
    let keys: Vec<&str> = ws[0].nodes.iter().map(|n| n.key.as_str()).collect();
    let a = format!("item:{}", id(&c.scene, "A"));
    let m = format!("piece:{piece}");
    assert_eq!(keys, [a.as_str(), m.as_str()]);
    assert_eq!(driven(&c.scene, "B", "pos.Z"), Some(5.));
    let back = reopen(&c.scene);
    assert_eq!(
        back.animation.rig.workspaces,
        c.scene.animation.rig.workspaces
    );
    assert_eq!(back.animation.rig.pieces, c.scene.animation.rig.pieces);
    assert_eq!(driven(&back, "B", "pos.Z"), Some(5.));
}

#[test]
fn gap_a_modifier_with_two_outputs_has_only_one_node_on_its_page() {
    // One Math modifier wired to B.pos.X and B.pos.Y becomes two pieces
    // (Operandi pieces drive one channel each); both evaluate. Only the
    // last is remembered for the file's modifier, so only it gets the
    // page place; the other shows on "Unplaced".
    let mut f = File::new();
    page(&mut f);
    let links = [
        clink("chanLinks", "pos.X", 40, "input1"),
        clink("chanLinks", "pos.Y", 40, "input2"),
    ];
    f.item("locator", "A", A, &[link("schmItem", 60)]);
    let mut subs = vec![
        string(TYPE, "core"),
        vector("pos", [2., 3., 0.]),
        link("xfrmCore", A),
    ];
    subs.extend(links);
    f.item("translation", "", pos(A), &subs);
    locator(&mut f, B, "B", [0.; 3], &[], &[]);
    let outs = [(pos(B), "pos.X"), (pos(B), "pos.Y")];
    math(&mut f, 40, "add", &[link("schmItem", 61)], &outs);
    let c = import(&f);
    assert_eq!(kinds(&c.scene), ["mod.math", "mod.math"]);
    assert_eq!(driven(&c.scene, "B", "pos.X"), Some(5.));
    assert_eq!(driven(&c.scene, "B", "pos.Y"), Some(5.));
    let placed: Vec<&str> = c.scene.animation.rig.workspaces[0]
        .nodes
        .iter()
        .filter(|n| n.key.starts_with("piece:"))
        .map(|n| n.key.as_str())
        .collect();
    let last = format!("piece:{}", c.scene.animation.rig.pieces[1].id);
    assert_eq!(placed, [last.as_str()]);
}

#[test]
fn gap_an_assemblys_channel_and_its_links_are_dropped_but_reported() {
    // A sub-assembly holding a user channel (Width) wired to B.pos.X:
    // the assembly flattens onto its page, its channel isn't created and
    // the link is skipped (G4). The report names both. A later fix keeps
    // the channel on a stand-in item so the link keeps working.
    let mut f = File::new();
    page(&mut f);
    f.item(
        "assembly",
        "Panel",
        51,
        &[
            tag(b"GTYP", "assembly"),
            link("parent", 50),
            user_float("Width", "distance"),
            float(WIDTH, 2.),
            clink("chanLinks", "Width", pos(B), "pos.X"),
        ],
    );
    locator(&mut f, B, "B", [0.; 3], &[], &[]);
    let c = import(&f);
    assert!(c.scene.animation.rig.user.iter().all(|u| u.name != "Width"));
    assert!(c.scene.animation.rig.pieces.is_empty());
    assert_eq!(driven(&c.scene, "B", "pos.X"), None);
    assert_eq!(
        omission(&c, "user channels on assemblies not imported"),
        Some(1)
    );
    assert_eq!(
        omission(
            &c,
            "channel links to or from assembly channels not imported"
        ),
        Some(1)
    );
}

// --- operations and user channel types ------------------------------------
// First drafted by a local model (Ollama ledger L3), then reviewed, folded
// into tables and given report checks.

/// A with pos (2, 3, 0) wired into Math 40's two inputs, its output to
/// `outs`; imported.
fn wired_math(op: &str, outs: &[(u32, &str)]) -> lxo::Candidate {
    let mut f = File::new();
    let links = [
        clink("chanLinks", "pos.X", 40, "input1"),
        clink("chanLinks", "pos.Y", 40, "input2"),
    ];
    locator(&mut f, A, "A", [2., 3., 0.], &links, &[]);
    locator(&mut f, B, "B", [0.; 3], &[], &[]);
    math(&mut f, 40, op, &[], outs);
    import(&f)
}

#[test]
fn every_math_operation_with_two_wired_inputs_evaluates() {
    for (op, want) in [
        ("add", 5.),
        ("sub", -1.),
        ("mul", 6.),
        ("div", 2. / 3.),
        ("min", 2.),
        ("max", 3.),
    ] {
        let c = wired_math(op, &[(pos(B), "pos.Z")]);
        assert_eq!(kinds(&c.scene), ["mod.math"], "{op}");
        let v = driven(&c.scene, "B", "pos.Z").unwrap();
        assert!(close(v, want), "{op}: {v}");
    }
}

#[test]
fn a_math_operation_without_an_operandi_twin_is_reported_not_imported() {
    let c = wired_math("pow", &[(pos(B), "pos.Z")]);
    assert!(kinds(&c.scene).is_empty());
    assert_eq!(driven(&c.scene, "B", "pos.Z"), None);
    assert!(
        omissions(&c).contains("math modifiers with operation pow"),
        "{}",
        omissions(&c)
    );
}

#[test]
fn a_math_modifier_that_drives_nothing_is_reported_not_imported() {
    let c = wired_math("add", &[]);
    assert!(kinds(&c.scene).is_empty());
    assert!(
        omissions(&c).contains("modifiers that drive nothing"),
        "{}",
        omissions(&c)
    );
}

/// Locator A with user channel Lift of type `ty` (value 1.5) linked to
/// B.pos.Y; imported.
fn lift(ty: &str) -> lxo::Candidate {
    let mut f = File::new();
    let subs = [
        user_float("Lift", ty),
        float(LIFT, 1.5),
        clink("chanLinks", "Lift", pos(B), "pos.Y"),
    ];
    f.item("locator", "A", A, &subs);
    locator(&mut f, B, "B", [0.; 3], &[], &[]);
    import(&f)
}

#[test]
fn user_channel_types_come_in_as_operandi_types_and_drive_links() {
    use operandi_core::rig::UserType;
    for (ty, want) in [
        ("float", UserType::Float),
        ("distance", UserType::Distance),
        ("angle", UserType::Angle),
        ("percent", UserType::Percentage),
    ] {
        let c = lift(ty);
        let user = c
            .scene
            .animation
            .rig
            .user_channel(id(&c.scene, "A"), "Lift");
        assert_eq!(user.map(|u| u.ty), Some(want), "{ty}");
        assert_eq!(driven(&c.scene, "B", "pos.Y"), Some(1.5), "{ty}");
    }
}

#[test]
fn a_user_channel_of_an_unknown_type_is_reported_and_drives_nothing() {
    let c = lift("matrix");
    assert!(
        c.scene
            .animation
            .rig
            .user_channel(id(&c.scene, "A"), "Lift")
            .is_none()
    );
    assert_eq!(driven(&c.scene, "B", "pos.Y"), None);
    assert!(
        omissions(&c).contains("user channels of type matrix"),
        "{}",
        omissions(&c)
    );
}

// --- constraint kinds, skins, IK, paths and leftovers ---------------------

#[test]
fn rotation_scale_and_direction_constraints_each_become_their_piece() {
    for (op, kind, piece) in [
        ("rot", "cmTransformConstraint", "rotation"),
        ("scl", "cmTransformConstraint", "scale"),
        ("", "cmDirectionConstraint", "direction"),
    ] {
        let mut f = File::new();
        locator(&mut f, B, "B", [0.; 3], &[], &[]);
        f.item(
            "locator",
            "C",
            C,
            &[
                clink("chanLinks", "worldMatrix", 44, "matrixInput"),
                clink("weightLinks", "x", 44, "weight.1"),
            ],
        );
        f.item(
            "translation",
            "",
            pos(C),
            &[
                string(TYPE, "core"),
                vector("pos", [3., 4., 5.]),
                link("xfrmCore", C),
            ],
        );
        f.item(
            kind,
            "",
            44,
            &[
                string(OPERATION, op),
                link("chanMods", B),
                vector("offset", [0.1, 0.2, 0.3]),
                string(AXIS, "y"),
                vector("up", [0., 0., 0.]),
            ],
        );
        let c = import(&f);
        assert_eq!(kinds(&c.scene), [piece]);
        assert!(
            c.report
                .notes
                .iter()
                .any(|n| n == "Rig imported: 1 constraints"),
            "{:?}",
            c.report.notes
        );
    }
}

#[test]
fn constraints_with_no_target_or_nothing_to_constrain_are_reported() {
    let mut f = File::new();
    locator(&mut f, B, "B", [0.; 3], &[], &[]);
    f.item(
        "cmTransformConstraint",
        "",
        44,
        &[string(OPERATION, "pos"), link("chanMods", B)],
    );
    f.item("cmTransformConstraint", "", 45, &[string(OPERATION, "pos")]);
    let c = import(&f);
    assert!(kinds(&c.scene).is_empty());
    assert_eq!(
        omission(
            &c,
            "position constraints whose targets aren't imported not imported"
        ),
        Some(1)
    );
    assert_eq!(
        omission(
            &c,
            "position constraints with nothing to constrain not imported"
        ),
        Some(1)
    );
}

#[test]
fn a_dynamic_parent_reads_its_parent_through_the_matrix_compose() {
    let mut f = File::new();
    locator(&mut f, B, "B", [0.; 3], &[], &[]);
    locator(&mut f, C, "C", [1.; 3], &[], &[]);
    f.item(
        "cmMatrixCompose",
        "",
        46,
        &[
            link("chanMods", C),
            clink("chanLinks", "matrixOutput", 47, "matrixInput"),
        ],
    );
    f.item(
        "cmDynamicParent",
        "",
        47,
        &[
            link("chanMods", B),
            float(PARENT, 1.),
            vector("offsetPos", [1., 2., 3.]),
            vector("offsetScl", [1., 1., 1.]),
        ],
    );
    let c = import(&f);
    assert_eq!(kinds(&c.scene), ["dynamicParent"]);
    assert!(
        c.report
            .notes
            .iter()
            .any(|n| n == "Rig imported: 1 dynamic parents"),
        "{:?}",
        c.report.notes
    );
}

#[test]
fn a_skin_notes_a_disabled_folder_and_reports_unusable_influences() {
    let mut f = File::new();
    f.item("mesh", "Body", 9, &[]);
    locator(&mut f, A, "J", [0.; 3], &[], &[]);
    locator(&mut f, B, "J", [0.; 3], &[], &[]);
    f.item(
        "deformGroup",
        "",
        30,
        &[string(INTERPOLATION, "dqs"), float(WORLD, 0.), float(8, 0.)],
    );
    for inf in [31, 32] {
        f.item(
            "genInfluence",
            "",
            inf,
            &[
                link("deformers", 9),
                link("deformTree", 30),
                string(TYPE, "mapWeight"),
            ],
        );
    }
    // Joints link to their influences.
    f.item("locator", "J3", 5, &[link("deformers", 31)]);
    f.item("locator", "J4", 6, &[link("deformers", 32)]);
    f.item(
        "genInfluence",
        "",
        33,
        &[link("deformers", 9), string(TYPE, "other")],
    );
    f.item(
        "genInfluence",
        "",
        34,
        &[link("deformers", 9), string(TYPE, "mapWeight")],
    );
    let c = import(&f);
    assert!(kinds(&c.scene).is_empty());
    assert_eq!(
        omission(&c, "joint influences of type other not imported"),
        Some(1)
    );
    assert_eq!(
        omission(&c, "joint influences with no joint not imported"),
        Some(1)
    );
    assert!(c.report.notes.iter().any(|n| n == "A disabled Normalizing Folder was imported on (Operandi always normalizes skin weights)"), "{:?}", c.report.notes);
    assert!(
        c.report.notes.iter().any(|n| n == "Rig imported: 1 skins"),
        "{:?}",
        c.report.notes
    );
}

#[test]
fn a_two_bone_ik_with_no_wired_joints_is_reported() {
    let mut f = File::new();
    two_bone_chain(&mut f);
    f.item("cmIKDual2D", "", 48, &[float(BLEND, 0.5)]);
    let c = import(&f);
    assert!(kinds(&c.scene).is_empty());
    assert_eq!(
        omission(
            &c,
            "two-bone IK whose chain isn't three linked joints not imported"
        ),
        Some(1)
    );
}

#[test]
fn a_wired_two_bone_ik_imports_and_an_unlinked_planar_ik_is_reported() {
    let mut f2 = File::new();
    f2.item(
        "locator",
        "Root",
        A,
        &[clink("chanLinks", "worldMatrix", 48, "jointA")],
    );
    f2.item(
        "locator",
        "Mid",
        B,
        &[
            link("parent", A),
            clink("chanLinks", "worldMatrix", 48, "jointB"),
            clink("chanLinks", "worldMatrix", 49, "jointB"),
        ],
    );
    f2.item(
        "locator",
        "End",
        C,
        &[
            link("parent", B),
            clink("chanLinks", "worldMatrix", 49, "jointE"),
        ],
    );
    f2.item(
        "locator",
        "Goal",
        4,
        &[
            clink("chanLinks", "worldMatrix", 48, "goalWPos"),
            clink("chanLinks", "worldMatrix", 49, "goalWPos"),
        ],
    );
    f2.item(
        "locator",
        "R2",
        5,
        &[clink("chanLinks", "worldMatrix", 49, "jointA")],
    );
    f2.item("cmIKDual2D", "", 48, &[float(BLEND, 0.5)]);
    f2.item("cmIK2Bar3Bar", "", 49, &[float(JOINTS, 0.)]);
    let c = import(&f2);
    assert_eq!(kinds(&c.scene), ["ik.twoBone"]);
    assert!(
        c.report
            .notes
            .iter()
            .any(|n| n == "Rig imported: 1 two-bone IK"),
        "{:?}",
        c.report.notes
    );
    assert_eq!(
        omission(&c, "planar IK whose chain isn't linked joints not imported"),
        Some(1)
    );
}

#[test]
fn path_constraints_import_and_unsupported_rig_items_are_reported() {
    let mut f = File::new();
    locator(&mut f, B, "B", [0.; 3], &[], &[]);
    f.item(
        "mesh",
        "Curve",
        9,
        &[
            clink("chanLinks", "mesh", 50, "mesh"),
            clink("chanLinks", "mesh", 51, "mesh"),
        ],
    );
    f.item(
        "cmPathConstraint",
        "",
        50,
        &[link("chanMods", B), float(PERCENT, 0.25)],
    );
    f.item(
        "cmPathConstraint",
        "",
        51,
        &[
            link("chanMods", B),
            string(OPERATION, "curveNormal"),
            string(AXIS, "x"),
        ],
    );
    f.item("cmPathConstraint", "", 52, &[]);
    f.item("cmMatrixBlend", "", 53, &[]);
    f.item("morphDeform", "", 54, &[]);
    f.item("cmSomethingElse", "", 55, &[]);
    f.item("cmChannelRelation", "", 56, &[]);
    let c = import(&f);
    assert_eq!(kinds(&c.scene), ["pathPosition", "pathNormal"]);
    assert!(
        c.report
            .notes
            .iter()
            .any(|n| n == "Rig imported: 2 constraints"),
        "{:?}",
        c.report.notes
    );
    assert_eq!(
        omission(
            &c,
            "channel relationships with no driver or curve not imported"
        ),
        Some(1)
    );
    assert_eq!(
        omission(&c, "cmSomethingElse rig items not imported"),
        Some(1)
    );
    assert_eq!(omission(&c, "matrix blends not imported"), Some(1));
    assert_eq!(
        omission(&c, "morph influences (animated morph amounts) not imported"),
        Some(1)
    );
    assert_eq!(
        omission(&c, "path constraints with no item or curve not imported"),
        Some(1)
    );
}

#[test]
fn a_relationship_with_two_outputs_and_a_link_loop_import_with_a_loop_note() {
    let mut f = File::new();
    let links = [clink("chanLinks", "pos.X", 43, "input")];
    locator(&mut f, A, "A", [0.5, 0., 0.], &links, &[]);
    locator(
        &mut f,
        B,
        "B",
        [0.; 3],
        &[clink("chanLinks", "pos.Z", pos(C), "pos.Z")],
        &[],
    );
    locator(
        &mut f,
        C,
        "C",
        [0.; 3],
        &[clink("chanLinks", "pos.Z", pos(B), "pos.Z")],
        &[],
    );
    f.envelope(0, &[(0., 0.), (1., 10.)]);
    let mut grad = Vec::new();
    text(&mut grad, "value");
    u16(&mut grad, 0);
    f.item(
        "cmChannelRelation",
        "",
        43,
        &[
            (*b"GRAD", grad),
            clink("chanLinks", "output", pos(B), "pos.Y"),
            clink("chanLinks", "output", pos(C), "pos.Y"),
        ],
    );
    let c = import(&f);
    assert_eq!(kinds(&c.scene), ["link", "link", "link", "link"]);
    assert!(
        c.report.notes.iter().any(|n| n
            == "Some imported rig pieces form a loop; they evaluate as off until it is broken"),
        "{:?}",
        c.report.notes
    );
    assert!(
        c.report
            .notes
            .iter()
            .any(|n| n == "Rig imported: 2 channel links, 2 channel relationships"),
        "{:?}",
        c.report.notes
    );
}

/// Joints Root (1) > Mid (2) > End (3) and a goal locator (4).
fn two_bone_chain(f: &mut File) {
    locator(f, A, "Root", [0.; 3], &[], &[]);
    f.item("locator", "Mid", B, &[link("parent", A)]);
    f.item(
        "translation",
        "",
        pos(B),
        &[
            string(TYPE, "core"),
            vector("pos", [0., 1., 0.]),
            link("xfrmCore", B),
        ],
    );
    f.item("locator", "End", C, &[link("parent", B)]);
    f.item(
        "translation",
        "",
        pos(C),
        &[
            string(TYPE, "core"),
            vector("pos", [0., 2., 0.]),
            link("xfrmCore", C),
        ],
    );
    locator(f, 4, "Goal", [1., 1., 0.], &[], &[]);
}

// --- expressions Operandi can't parse yet -----------------------------------

const UNREAD_FORMULA: &str = "A * (B +";
const UNREAD_NOTE: &str = "1 expression modifier(s) Operandi can't read yet were imported switched off, with their formula kept";

/// A wired from its X into an Expression (41) that Operandi can't parse,
/// driving B's Y.
fn unread_expression(f: &mut File, a_links: &[Sub]) {
    locator(f, A, "A", [2., 0., 0.], a_links, &[]);
    locator(f, B, "B", [0.; 3], &[], &[]);
    f.item(
        "Expression",
        "",
        41,
        &[
            named_string("expression", UNREAD_FORMULA),
            clink("chanLinks", "output", pos(B), "pos.Y"),
        ],
    );
}

/// The rig piece that drives `name`'s `channel`.
fn piece_driving<'a>(s: &'a Scene, name: &str, channel: &str) -> &'a rig::Piece {
    let item = id(s, name);
    s.animation
        .rig
        .pieces
        .iter()
        .find(|p| p.item == item && p.names.get("driven").map(String::as_str) == Some(channel))
        .unwrap_or_else(|| panic!("nothing drives {name} {channel}"))
}

#[test]
fn an_expression_operandi_cant_parse_is_kept_switched_off_and_reported() {
    let mut f = File::new();
    unread_expression(&mut f, &[clink("chanLinks", "pos.X", 41, "inputA")]);
    let c = import(&f);
    assert_eq!(kinds(&c.scene), ["mod.expression"]);
    let p = piece_driving(&c.scene, "B", "pos.Y");
    assert!(!p.flag("enable"));
    assert!(rig_expression::Expr::parse(&p.names["expr"]).is_err());
    assert!(
        c.report.notes.iter().any(|n| n == UNREAD_NOTE),
        "{:?}",
        c.report.notes
    );
    assert_eq!(
        omission(&c, "expressions Operandi can't read not imported"),
        None
    );
    assert_eq!(driven(&c.scene, "B", "pos.Y"), None);
}

#[test]
fn a_kept_unparsed_expression_survives_save_and_reopen() {
    let mut f = File::new();
    unread_expression(&mut f, &[clink("chanLinks", "pos.X", 41, "inputA")]);
    let c = import(&f);
    let before = piece_driving(&c.scene, "B", "pos.Y").clone();
    let s = reopen(&c.scene);
    let after = piece_driving(&s, "B", "pos.Y");
    assert!(!after.flag("enable"));
    assert_eq!(after.names, before.names);
    assert_eq!(driven(&s, "B", "pos.Y"), None);
}

#[test]
fn an_unparsed_expression_leaves_a_readable_one_working() {
    let mut f = File::new();
    let a_links = [
        clink("chanLinks", "pos.X", 41, "inputA"),
        clink("chanLinks", "pos.X", 42, "inputA"),
    ];
    unread_expression(&mut f, &a_links);
    locator(&mut f, C, "C", [0.; 3], &[], &[]);
    f.item(
        "Expression",
        "",
        42,
        &[
            named_string("expression", "A + 1"),
            clink("chanLinks", "output", pos(C), "pos.Z"),
        ],
    );
    let c = import(&f);
    assert_eq!(kinds(&c.scene), ["mod.expression", "mod.expression"]);
    assert!(!piece_driving(&c.scene, "B", "pos.Y").flag("enable"));
    assert!(piece_driving(&c.scene, "C", "pos.Z").flag("enable"));
    assert!(
        c.report.notes.iter().any(|n| n == UNREAD_NOTE),
        "{:?}",
        c.report.notes
    );
    assert_eq!(driven(&c.scene, "B", "pos.Y"), None);
    assert_eq!(driven(&c.scene, "C", "pos.Z"), Some(3.));
}

// --- keys on rig pieces -----------------------------------------------------

/// The `enable` channel's index in `NAMES`.
const ENABLE: u32 = 8;

/// A channel index or envelope id as Modo writes it: two bytes when small.
fn vx(out: &mut Vec<u8>, v: u32) {
    if v < 0xff00 {
        u16(out, v as u16);
    } else {
        u32(out, v | 0xff00_0000);
    }
}

/// A scene action keying channel `name_index` of `item` with envelope
/// `envelope` (rest value `rest`).
fn keyed_action(f: &mut File, item: u32, name_index: u32, envelope: u32, rest: f64) {
    let mut d = Vec::new();
    text(&mut d, "scene");
    text(&mut d, "scene");
    u32(&mut d, 1);
    let mut owner = Vec::new();
    u32(&mut owner, item);
    let mut chan = Vec::new();
    vx(&mut chan, name_index);
    u16(&mut chan, 18);
    vx(&mut chan, envelope);
    f32(&mut chan, rest);
    for (id, body) in [(b"ITEM", owner), (b"CHAN", chan)] {
        d.extend_from_slice(id);
        u16(&mut d, body.len() as u16);
        d.extend_from_slice(&body);
        if body.len() % 2 == 1 {
            d.push(0);
        }
    }
    f.chunk(b"ACTN", &d);
}

#[test]
fn keys_on_enable_dont_switch_an_unparsed_expression_back_on() {
    let mut f = File::new();
    unread_expression(&mut f, &[clink("chanLinks", "pos.X", 41, "inputA")]);
    f.envelope(0, &[(0., 1.), (1., 1.)]);
    keyed_action(&mut f, 41, ENABLE, 0, 1.);
    let c = import(&f);
    let p = piece_driving(&c.scene, "B", "pos.Y");
    let key = ChannelKey::new(p.id, "enable");
    assert!(!c.scene.animation.channels.contains_key(&key));
    assert_eq!(driven(&c.scene, "B", "pos.Y"), None);
    assert!(
        omissions(&c).contains("keys on Enable of expressions Operandi can't read"),
        "{}",
        omissions(&c)
    );
}
