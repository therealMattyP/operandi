//! LXO scene import beyond phase 1: files as Modo 16/17 saves them for
//! real scenes (curves and other polygon types beside faces, edge weights
//! on edges no polygon has, zero-area polygons), and the scene's
//! animation and rig.
//!
//! Every file here is written by this test from the format's layout; the
//! one exception, `lcs_fixtures_match_the_cases`, reads the channel-set
//! spec's saved fixtures from the private specs checkout.
use operandi_core::lxo;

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
fn vx(out: &mut Vec<u8>, v: u32) {
    if v < 0xff00 {
        u16(out, v as u16);
    } else {
        u32(out, v | 0xff00_0000);
    }
}

/// A Modo 17-style scene file, chunk by chunk.
#[derive(Default)]
struct File {
    body: Vec<u8>,
}

impl File {
    fn new(tags: &[&str], names: &[&str]) -> File {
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
        // Modo writes the item assignment table; Operandi's own export
        // profile doesn't, so files here are read by the Modo rules.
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
    fn chunk(&mut self, id: &[u8; 4], data: &[u8]) {
        self.body.extend_from_slice(id);
        u32(&mut self.body, data.len() as u32);
        self.body.extend_from_slice(data);
        if data.len() % 2 == 1 {
            self.body.push(0);
        }
    }
    /// A mesh layer owned by mesh ITEM `item`.
    fn layer(&mut self, index: u16, name: &str, item: u32) {
        let mut d = Vec::new();
        u16(&mut d, index);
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
    /// Points as Modo shows them (stored with Z negated).
    fn points(&mut self, points: &[[f64; 3]]) {
        let mut d = Vec::new();
        for p in points {
            f32(&mut d, p[0]);
            f32(&mut d, p[1]);
            f32(&mut d, -p[2]);
        }
        self.chunk(b"PNTS", &d);
    }
    /// Polygons of `kind`, corners in Modo's stored order.
    fn polygons(&mut self, kind: &[u8; 4], polygons: &[&[u32]]) {
        let mut d = kind.to_vec();
        for p in polygons {
            u16(&mut d, p.len() as u16);
            for &v in *p {
                vx(&mut d, v);
            }
        }
        self.chunk(b"POLS", &d);
    }
    fn raw_polygons(&mut self, kind: &[u8; 4], payload: &[u8]) {
        let mut d = kind.to_vec();
        d.extend_from_slice(payload);
        self.chunk(b"POLS", &d);
    }
    fn edge_weights(&mut self, edges: &[(u32, u32, f64)]) {
        let mut d = b"SUBV".to_vec();
        u16(&mut d, 1);
        text(&mut d, "Subdivision");
        for &(a, b, w) in edges {
            vx(&mut d, a);
            vx(&mut d, b);
            f32(&mut d, w);
        }
        self.chunk(b"VMED", &d);
    }
    /// An ITEM with its sub-records.
    fn item(&mut self, kind: &str, name: &str, id: u32, subs: &[([u8; 4], Vec<u8>)]) {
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
    /// An ACTN chunk: `name` is also its kind; `subs` its records.
    fn action(&mut self, name: &str, id: u32, subs: &[([u8; 4], Vec<u8>)]) {
        let mut d = Vec::new();
        text(&mut d, name);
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
        self.chunk(b"ACTN", &d);
    }
    /// A render pass's ACTN chunk: a scene-kind layer with its own name.
    fn pass_action(&mut self, name: &str, id: u32, subs: &[([u8; 4], Vec<u8>)]) {
        let mut d = Vec::new();
        text(&mut d, name);
        text(&mut d, "scene");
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
    /// The file, ending with an empty setup action as every Modo file
    /// has one.
    fn bytes(&self) -> Vec<u8> {
        let mut end = File::default();
        end.action("setup", 2, &[]);
        let mut out = b"FORM".to_vec();
        u32(&mut out, (self.body.len() + end.body.len()) as u32 + 4);
        out.extend_from_slice(b"LXOB");
        out.extend_from_slice(&self.body);
        out.extend_from_slice(&end.body);
        out
    }
}

fn link(graph: &str, target: u32) -> ([u8; 4], Vec<u8>) {
    link_at(graph, target, 0)
}
fn link_at(graph: &str, target: u32, ordinal: u32) -> ([u8; 4], Vec<u8>) {
    let mut d = Vec::new();
    text(&mut d, graph);
    u32(&mut d, target);
    u32(&mut d, ordinal);
    (*b"LINK", d)
}

/// A CHNV vector channel (`pos` with X, Y, Z).
fn vector(base: &str, v: [f64; 3]) -> ([u8; 4], Vec<u8>) {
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

/// A string CHAN; `index` is the name's place in CHNM.
fn string_channel(index: u32, value: &str) -> ([u8; 4], Vec<u8>) {
    let mut d = Vec::new();
    vx(&mut d, index);
    u16(&mut d, 3);
    text(&mut d, value);
    (*b"CHAN", d)
}

/// Channel names every hierarchy file declares, in CHNM order.
const NAMES: [&str; 3] = ["type", "order", "visible"];
const TYPE: u32 = 0;
const ORDER: u32 = 1;
const VISIBLE: u32 = 2;

/// A core transform item of `kind` moving `target`, at stack place `ordinal`.
fn transform(
    f: &mut File,
    id: u32,
    kind: &str,
    target: u32,
    ordinal: u32,
    v: [f64; 3],
    extra: &[([u8; 4], Vec<u8>)],
) {
    let base = match kind {
        "translation" => "pos",
        "rotation" => "rot",
        _ => "scl",
    };
    let mut subs = vec![
        string_channel(TYPE, "core"),
        vector(base, v),
        link_at("xfrmCore", target, ordinal),
    ];
    subs.extend(extra.iter().cloned());
    f.item(kind, "", id, &subs);
}

fn import(bytes: &[u8]) -> lxo::Result<lxo::Candidate> {
    let mut go = |_: &str| true;
    lxo::parse(bytes, &mut lxo::Control::new(&mut go))
}

/// A unit quad in XY: points 0..3.
const QUAD: [[f64; 3]; 4] = [[0., 0., 0.], [1., 0., 0.], [1., 1., 0.], [0., 1., 0.]];

// --- real-scene geometry ----------------------------------------------------

#[test]
fn curve_polygons_beside_faces_are_left_out_by_name() {
    // A B-spline curve stores more than corner indices after its count, so
    // reading it as faces finds a "point index" out of range. The face
    // chunk imports; the curve chunk is named in the report.
    let mut f = File::new(&["Default"], &[]);
    f.layer(0, "Mesh", 1);
    f.points(&QUAD);
    f.polygons(b"FACE", &[&[0, 3, 2, 1]]);
    let mut curve = Vec::new();
    u16(&mut curve, 4);
    for v in [0u16, 0x1a00, 0, 1, 2, 3, 0] {
        u16(&mut curve, v);
    }
    f.raw_polygons(b"BCRV", &curve);
    f.item("mesh", "Mesh", 1, &[]);
    let c = import(&f.bytes()).unwrap();
    let mesh = &c.scene.items[0].mesh;
    assert_eq!(mesh.faces.len(), 1);
    assert_eq!(c.report.omissions["POLS.BCRV records not imported"], 1);
}

#[test]
fn edge_weights_on_edges_no_polygon_has_are_dropped_with_a_note() {
    let mut f = File::new(&["Default"], &[]);
    f.layer(0, "Mesh", 1);
    f.points(&QUAD);
    f.polygons(b"FACE", &[&[0, 3, 2, 1]]);
    // 0-1 is a polygon edge; 0-2 is a diagonal no polygon has.
    f.edge_weights(&[(0, 1, 0.5), (0, 2, 0.75)]);
    f.item("mesh", "Mesh", 1, &[]);
    let c = import(&f.bytes()).unwrap();
    let creases = &c.scene.items[0].mesh.attributes.creases;
    assert_eq!(creases.len(), 1);
    assert_eq!((creases[0].a, creases[0].b, creases[0].weight), (0, 1, 0.5));
    assert!(
        c.report
            .notes
            .iter()
            .any(|n| n == "Mesh: 1 edge weights on edges no polygon has were not imported"),
        "{:?}",
        c.report.notes
    );
}

#[test]
fn zero_area_polygons_are_kept_as_degenerate() {
    let mut f = File::new(&["Default"], &[]);
    f.layer(0, "Mesh", 1);
    let mut points = QUAD.to_vec();
    points.extend([[2., 0., 0.], [3., 0., 0.], [4., 0., 0.]]);
    f.points(&points);
    // A quad and a flat triangle of three points on a line.
    f.polygons(b"FACE", &[&[0, 3, 2, 1], &[4, 6, 5]]);
    f.item("mesh", "Mesh", 1, &[]);
    let c = import(&f.bytes()).unwrap();
    let mesh = &c.scene.items[0].mesh;
    assert_eq!(mesh.faces.len(), 2);
    assert!(mesh.attributes.degenerate_faces.contains(&1));
    assert!(
        c.report
            .notes
            .iter()
            .any(|n| n.contains("1 zero-area polygon(s) kept as degenerate")),
        "{:?}",
        c.report.notes
    );
}

#[test]
fn a_parent_link_between_meshes_still_imports() {
    // The writer's ITEM and LINK layout, checked on the phase-1 case it
    // shares with the older tests.
    let mut f = File::new(&["Default"], &[]);
    f.layer(0, "Parent", 1);
    f.points(&QUAD);
    f.polygons(b"FACE", &[&[0, 3, 2, 1]]);
    f.layer(1, "Child", 2);
    f.points(&QUAD);
    f.polygons(b"FACE", &[&[0, 3, 2, 1]]);
    f.item("mesh", "Parent", 1, &[]);
    f.item("mesh", "Child", 2, &[link("parent", 1)]);
    let c = import(&f.bytes()).unwrap();
    let child = c.scene.items.iter().find(|i| i.name == "Child").unwrap();
    assert_eq!(child.parent, Some(2));
}

// --- hierarchy --------------------------------------------------------------

#[test]
fn meshes_under_locators_keep_their_place() {
    // Locator (moved to x 10) > Group Locator (rotated 90° about Y) > Mesh.
    let mut f = File::new(&["Default"], &NAMES);
    f.layer(0, "Mesh", 3);
    f.points(&QUAD);
    f.polygons(b"FACE", &[&[0, 3, 2, 1]]);
    f.item("locator", "Rig", 1, &[]);
    f.item("groupLocator", "Group", 2, &[link("parent", 1)]);
    f.item("mesh", "Mesh", 3, &[link("parent", 2)]);
    transform(&mut f, 10, "translation", 1, 2, [10., 0., 0.], &[]);
    let quarter = std::f64::consts::FRAC_PI_2;
    transform(
        &mut f,
        11,
        "rotation",
        2,
        1,
        [0., quarter, 0.],
        &[string_channel(ORDER, "xyz")],
    );
    let c = import(&f.bytes()).unwrap();
    let s = &c.scene;
    assert_eq!(s.items.len(), 3);
    let by = |n: &str| s.items.iter().find(|i| i.name == n).unwrap();
    let (rig, group, mesh) = (by("Rig"), by("Group"), by("Mesh"));
    assert!(rig.is_group_locator() && group.is_group_locator());
    assert_eq!(group.parent, Some(rig.id));
    assert_eq!(mesh.parent, Some(group.id));
    assert_eq!(
        group.transform.rotation_order(),
        operandi_core::scene::RotationOrder::Xyz
    );
    // The mesh's +X corner (1, 0, 0) turns to -Z, then moves to x 10.
    let w = s
        .world_matrix(mesh.id)
        .unwrap()
        .transform_point3(glam::DVec3::X);
    assert!((w - glam::DVec3::new(10., 0., -1.)).length() < 1e-6, "{w}");
    assert_eq!(c.report.meshes, 1);
    assert!(
        c.report
            .notes
            .iter()
            .any(|n| n == "2 locators and group locators imported as Group Locators")
    );
}

#[test]
fn the_core_transform_wins_over_a_zeroed_one() {
    // "Zero transforms" leaves a second rotation in the stack; the core
    // one carries the item's rotation, whatever order the items come in.
    let mut f = File::new(&["Default"], &NAMES);
    f.item("locator", "Loc", 1, &[]);
    f.item(
        "rotation",
        "Rotation Zero",
        2,
        &[
            string_channel(TYPE, "21"),
            vector("rot", [0.5, 0., 0.]),
            link_at("xfrmCore", 1, 2),
        ],
    );
    transform(&mut f, 3, "rotation", 1, 1, [0.25, 0., 0.], &[]);
    let c = import(&f.bytes()).unwrap();
    assert_eq!(c.scene.items[0].transform.rotation.x, 0.25);
    assert_eq!(
        c.report.omissions["extra rotation transforms not combined"],
        1
    );
}

#[test]
fn an_added_position_entry_becomes_a_stack_entry() {
    // ITS-61: a further Position item in the stack is kept as an added
    // entry above the core Position, not dropped.
    let mut f = File::new(&["Default"], &NAMES);
    f.item("locator", "Loc", 1, &[]);
    transform(&mut f, 3, "rotation", 1, 1, [0.25, 0., 0.], &[]);
    transform(&mut f, 4, "translation", 1, 2, [1., 0., 0.], &[]);
    f.item(
        "translation",
        "Extra Position",
        5,
        &[
            string_channel(TYPE, "none"),
            vector("pos", [0., 7., 0.]),
            link_at("xfrmCore", 1, 3),
        ],
    );
    let c = import(&f.bytes()).unwrap();
    let item = &c.scene.items[0];
    assert_eq!(item.transform.translation.x, 1.);
    let stack = item.transform_stack.as_ref().expect("stack kept");
    assert_eq!(stack.slots.len(), 4);
    assert!(matches!(
        &stack.slots[0],
        operandi_core::transform_stack::StackSlot::Extra(e) if e.value.y == 7.
    ));
    assert!(
        !c.report
            .omissions
            .contains_key("extra translation transforms not combined")
    );
}

#[test]
fn all_off_hides_the_item_and_its_children() {
    let mut f = File::new(&["Default"], &NAMES);
    f.item(
        "groupLocator",
        "Hidden",
        1,
        &[string_channel(VISIBLE, "allOff")],
    );
    f.item("locator", "Shown", 2, &[string_channel(VISIBLE, "default")]);
    let c = import(&f.bytes()).unwrap();
    let hidden = &c.scene.items[0];
    assert!(!hidden.visible && hidden.hides_children);
    assert!(c.scene.items[1].visible);
}

#[test]
fn a_mesh_instance_shows_its_source_mesh() {
    let mut f = File::new(&["Default"], &NAMES);
    f.layer(0, "Mesh", 1);
    f.points(&QUAD);
    f.polygons(b"FACE", &[&[0, 3, 2, 1]]);
    f.item("mesh", "Mesh", 1, &[]);
    f.item("meshInst", "Copy", 2, &[link("source", 1)]);
    transform(&mut f, 10, "translation", 2, 0, [0., 5., 0.], &[]);
    let c = import(&f.bytes()).unwrap();
    let copy = c.scene.items.iter().find(|i| i.name == "Copy").unwrap();
    assert_eq!(copy.instance_of, Some(c.scene.items[0].id));
    assert_eq!(copy.mesh.faces.len(), 1);
    assert_eq!(copy.transform.translation.y, 5.);
    // Counted once, as the source mesh.
    assert_eq!(c.report.meshes, 1);
}

// --- keys, cameras and lights (lxo-import-anim-rig LXA-10..53) -------------

/// An ENVL float curve: (seconds, value) keys with automatic Smooth Flat
/// handles of the given slopes.
fn envelope(f: &mut File, index: u32, keys: &[(f64, f64, f64)]) {
    let mut d = Vec::new();
    vx(&mut d, index);
    u32(&mut d, 0);
    let sub = |d: &mut Vec<u8>, id: &[u8; 4], body: &[u8]| {
        d.extend_from_slice(id);
        u16(d, body.len() as u16);
        d.extend_from_slice(body);
    };
    sub(&mut d, b"PRE ", &1u16.to_be_bytes());
    sub(&mut d, b"POST", &1u16.to_be_bytes());
    for (i, &(t, v, slope)) in keys.iter().enumerate() {
        let gap = |j: Option<usize>| j.map_or(0., |j: usize| (keys[j].0 - t).abs());
        let w_in = gap(i.checked_sub(1)) / 3. * (1. + slope * slope).sqrt();
        let w_out = gap((i + 1 < keys.len()).then_some(i + 1)) / 3. * (1. + slope * slope).sqrt();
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
    f.chunk(b"ENVL", &d);
}

/// A keyed ACTN.CHAN record: name index, keyed float type, envelope.
fn keyed(index: u32, env: u32, rest: f64) -> ([u8; 4], Vec<u8>) {
    let mut d = Vec::new();
    vx(&mut d, index);
    u16(&mut d, 18);
    vx(&mut d, env);
    f32(&mut d, rest);
    (*b"CHAN", d)
}

fn owner(id: u32) -> ([u8; 4], Vec<u8>) {
    let mut d = Vec::new();
    u32(&mut d, id);
    (*b"ITEM", d)
}

fn float_channel(index: u32, v: f64) -> ([u8; 4], Vec<u8>) {
    let mut d = Vec::new();
    vx(&mut d, index);
    u16(&mut d, 2);
    f32(&mut d, v);
    (*b"CHAN", d)
}

#[test]
fn a_keyed_mesh_imports_with_its_curve_and_the_frame_rate() {
    // CHNM: type, order, visible, pos.Y, fps, sceneE, radiance.
    let mut f = File::new(
        &["Default"],
        &[
            "type", "order", "visible", "pos.Y", "fps", "sceneE", "radiance",
        ],
    );
    f.layer(0, "Box", 1);
    f.points(&QUAD);
    f.polygons(b"FACE", &[&[0, 3, 2, 1]]);
    f.item("mesh", "Box", 1, &[]);
    transform(&mut f, 10, "translation", 1, 0, [0., 0., 0.], &[]);
    f.item(
        "scene",
        "",
        20,
        &[float_channel(4, 25.), float_channel(5, 2.)],
    );
    f.item("pointLight", "Lamp", 30, &[float_channel(6, 2.)]);
    f.item("lightMaterial", "", 31, &[link("parent", 30)]);
    envelope(&mut f, 0, &[(0., 0., 0.), (1., 2., 0.)]);
    envelope(&mut f, 1, &[(0., 2., 0.), (2., 4., 0.)]);
    f.action(
        "scene",
        1,
        &[owner(10), keyed(3, 0, 0.), owner(30), keyed(6, 1, 3.)],
    );
    let c = import(&f.bytes()).unwrap();
    let s = &c.scene;
    assert_eq!(s.time.rate, operandi_core::time_tick::FrameRate::FPS_25);
    assert_eq!(s.time.end, s.time.rate.tick_of(50));
    let b = s.items.iter().find(|i| i.name == "Box").unwrap();
    assert_eq!(b.mesh.faces.len(), 1, "the keyed mesh keeps its polygon");
    let key = operandi_core::animation::ChannelKey::new(b.id, "pos.Y");
    let curve = &s.animation.channels[&key].curve;
    let half = curve.value_at(operandi_core::time_tick::Tick::from_seconds(0.5));
    assert!((half - 1.).abs() < 1e-6, "{half}");
    let lamp = s.items.iter().find(|i| i.name == "Lamp").unwrap();
    assert!(lamp.light.is_some());
    let key = operandi_core::animation::ChannelKey::new(lamp.id, "intensity");
    assert_eq!(s.animation.channels[&key].rest, 3.);
    assert!(
        c.report.summary().contains("2 key curves imported"),
        "{}",
        c.report.summary()
    );
}

#[test]
fn text_that_isnt_utf8_is_read_as_windows_1252_with_a_note() {
    // A string channel (an image path) and an action's text value saved
    // in a Latin encoding: "café" with é as the single byte 0xE9.
    let mut f = File::new(&["Default"], &["type", "order", "visible"]);
    f.layer(0, "Box", 1);
    f.points(&QUAD);
    f.polygons(b"FACE", &[&[0, 3, 2, 1]]);
    let mut chns = Vec::new();
    text(&mut chns, "filename");
    chns.extend_from_slice(b"caf\xe9.png\0\0");
    f.item("mesh", "Box", 1, &[(*b"CHNS", chns)]);
    let mut value = Vec::new();
    vx(&mut value, VISIBLE);
    u16(&mut value, 3);
    vx(&mut value, 0);
    value.extend_from_slice(b"caf\xe9\0\0");
    f.action("edit", 0, &[owner(1), (*b"CHAN", value)]);
    let c = import(&f.bytes()).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(c.scene.items.iter().filter(|i| i.is_mesh()).count(), 1);
    assert!(
        c.report.summary().contains("2 text records weren't UTF-8"),
        "{}",
        c.report.summary()
    );
}

// --- schematic pages (BEHAVIOR-SCHEMATIC SC-72, LXO-SCHEMATIC-FORMAT) -------

fn tag(id: &[u8; 4], value: &str) -> ([u8; 4], Vec<u8>) {
    let mut d = id.to_vec();
    text(&mut d, value);
    (*b"ITAG", d)
}

#[test]
fn sc72_workspaces_and_node_places_come_in_with_their_names_and_order() {
    let mut f = File::new(&["Default"], &NAMES);
    f.item(
        "locator",
        "A",
        1,
        &[link("schmItem", 20), link("schmItem", 22)],
    );
    f.item(
        "locator",
        "B",
        2,
        &[link("schmItem", 21), link("schmItem", 26)],
    );
    let workspace = [tag(b"GTYP", "assembly"), tag(b"SGID", "workspace")];
    f.item("assembly", "CONTROLS", 10, &workspace);
    f.item("assembly", "Arms", 11, &workspace);
    // A sub-assembly inside Arms: its nodes flatten onto Arms.
    f.item(
        "assembly",
        "Hand",
        12,
        &[tag(b"GTYP", "assembly"), link("parent", 11)],
    );
    let record = |ws: u32, pos: &str| vec![link("schmItem", ws), tag(b"NPOS", pos)];
    f.item("schmNode", "", 20, &record(10, "x=-10 y=4"));
    // B on CONTROLS right where A is: moved down, not on top of it.
    f.item("schmNode", "", 26, &record(10, "x=-10 y=5"));
    f.item("schmNode", "", 22, &record(11, "x=0 y=0"));
    f.item("schmNode", "", 21, &record(12, "x=5 y=8"));
    // A record showing nothing, and a backdrop's record.
    f.item(
        "schmNode",
        "",
        24,
        &[link("schmItem", 10), tag(b"LOCK", "locked")],
    );
    f.item("backdropSchm", "Wings", 30, &[link("schmItem", 25)]);
    f.item("schmNode", "", 25, &record(10, "x=-20 y=0"));
    let c = import(&f.bytes()).unwrap();
    let ws = &c.scene.animation.rig.workspaces;
    let names: Vec<&str> = ws.iter().map(|w| w.name.as_str()).collect();
    assert_eq!(names, ["CONTROLS", "Arms"]);
    let id = |name: &str| c.scene.items.iter().find(|i| i.name == name).unwrap().id;
    let (a, b) = (format!("item:{}", id("A")), format!("item:{}", id("B")));
    let at = |w: usize, k: &str| {
        let p = ws[w].nodes.iter().find(|n| n.key == *k).unwrap();
        (p.x, p.y)
    };
    let s = lxo_schematic_scale();
    assert_eq!(at(0, &a), (-10. * s, 4. * s));
    assert!(at(0, &b).1 > at(0, &a).1 + 40., "pushed below A");
    assert_eq!(at(1, &a), (0., 0.));
    assert_eq!(at(1, &b), (5. * s, 8. * s));
    assert_eq!(ws[0].nodes.len(), 2);
    let notes = c.report.notes.join("\n");
    assert!(notes.contains("2 workspaces with 4 node places"), "{notes}");
    assert!(notes.contains("1 backdrops not shown yet"), "{notes}");
    assert!(notes.contains("sub-assemblies"), "{notes}");
}

/// Points per reference unit (schematic_import.rs `SCALE`).
fn lxo_schematic_scale() -> f32 {
    6.
}

// --- channel sets (spec lxo-channel-sets-2026-12-05) -----------------------

/// A channel-set member (LCS-04): `chanGroups`, `(none)`, the member
/// item, its channel, the position in the set and the cross-set index.
fn member(item: u32, channel: &str, position: u32) -> ([u8; 4], Vec<u8>) {
    let mut d = Vec::new();
    text(&mut d, "chanGroups");
    text(&mut d, "(none)");
    u32(&mut d, item);
    text(&mut d, channel);
    u32(&mut d, position);
    u32(&mut d, 0);
    (*b"CLNK", d)
}

/// A `group` item of kind `gtyp` with `subs` (LCS-01, LCS-03).
fn group(f: &mut File, name: &str, id: u32, gtyp: &str, subs: &[([u8; 4], Vec<u8>)]) {
    let mut all = subs.to_vec();
    all.push(tag(b"GTYP", gtyp));
    all.push(tag(b"UNIQ", "group035"));
    f.item("group", name, id, &all);
}

/// Two locators with their transform items: LocA (1) moved by 10 and 11,
/// LocB (2) scaled by 12.
fn channel_set_scene() -> File {
    let mut f = File::new(&["Default"], &NAMES);
    f.item("locator", "LocA", 1, &[]);
    f.item("locator", "LocB", 2, &[]);
    transform(&mut f, 10, "translation", 1, 2, [0., 0., 0.], &[]);
    transform(&mut f, 11, "rotation", 1, 1, [0., 0., 0.], &[]);
    transform(&mut f, 12, "scale", 2, 0, [1., 1., 1.], &[]);
    f
}

#[test]
fn lcs_channel_sets_come_in_with_order_members_and_the_current_set() {
    let mut f = channel_set_scene();
    // Written in creation order, members out of file order (LCS-05), a
    // repeat (LCS-08), a member that no longer resolves (LCS-09) and a
    // whole-item member (LCS-11).
    group(
        &mut f,
        "Rig",
        30,
        "chanset",
        &[
            member(11, "rot.Y", 1),
            member(10, "pos.X", 0),
            member(12, "scl.Z", 2),
            member(10, "pos.X", 3),
            member(99, "pos.Y", 4),
            link("itemGroups", 2),
        ],
    );
    group(&mut f, "Keys", 31, "keyset", &[member(10, "pos.Z", 0)]);
    group(&mut f, "Empty", 32, "chanset", &[]);
    // The key set is current for its kind, the second channel set for
    // channel sets (LCS-12).
    f.item(
        "scene",
        "Scene",
        40,
        &[
            link("currentGroups", 31),
            link("currentGroups", 32),
            link("groups", 30),
            link("groups", 31),
            link("groups", 32),
        ],
    );
    let c = import(&f.bytes()).unwrap();
    let s = &c.scene;
    let id = |n: &str| s.items.iter().find(|i| i.name == n).unwrap().id;
    let sets = &s.animation.channel_sets;
    let names: Vec<&str> = sets.iter().map(|x| x.name.as_str()).collect();
    assert_eq!(names, ["Rig", "Empty"], "the key set is left out");
    let rig: Vec<(u64, &str)> = sets[0]
        .members
        .iter()
        .map(|k| (k.item, k.channel.as_str()))
        .collect();
    assert_eq!(
        rig,
        [
            (id("LocA"), "pos.X"),
            (id("LocA"), "rot.Y"),
            (id("LocB"), "scl.Z")
        ]
    );
    assert!(sets[1].members.is_empty());
    assert_eq!(s.animation.current_set, Some(sets[1].id));
    // Set ids are new item ids, not any item's.
    for set in sets {
        assert!(s.items.iter().all(|i| i.id != set.id));
        assert!(set.id < s.next_id);
    }
    let notes = c.report.notes.join("\n");
    assert!(notes.contains("2 channel sets imported"), "{notes}");
    assert_eq!(
        c.report
            .omissions
            .get("channel set members with no Operandi channel not imported"),
        Some(&2)
    );
}

#[test]
fn lcs_no_channel_sets_and_no_current_link() {
    let f = channel_set_scene();
    let c = import(&f.bytes()).unwrap();
    assert!(c.scene.animation.channel_sets.is_empty());
    assert_eq!(c.scene.animation.current_set, None);

    // Sets but no currentGroups link to one: no current set (LCS-12).
    let mut f = channel_set_scene();
    group(&mut f, "Only", 30, "chanset", &[member(10, "pos.Y", 0)]);
    let c = import(&f.bytes()).unwrap();
    assert_eq!(c.scene.animation.channel_sets.len(), 1);
    assert_eq!(c.scene.animation.current_set, None);
}

/// The Modo-saved fixtures (spec lxo-channel-sets-2026-12-05, cases.json):
/// every set's name and members in order, and the current set. Members on
/// channels Operandi doesn't have (a mesh's `visible`) are dropped
/// (LCS-07).
#[cfg(operandi_specs)]
#[test]
fn lcs_fixtures_match_the_cases() {
    let dir = concat!(
        env!("OPERANDI_SPECS_DIR"),
        "/specifications/lxo-channel-sets-2026-12-05"
    );
    let cases: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(format!("{dir}/cases.json")).unwrap())
            .unwrap();
    for case in cases["fixtures"].as_array().unwrap() {
        let file = case["file"].as_str().unwrap();
        let bytes = std::fs::read(format!("{dir}/fixtures/{file}")).unwrap();
        let c = import(&bytes).unwrap_or_else(|e| panic!("{file}: {e:?}"));
        let s = &c.scene;
        let name_of = |id: u64| s.items.iter().find(|i| i.id == id).unwrap().name.clone();
        let sets = &s.animation.channel_sets;
        let want = case["channel_sets"].as_array().unwrap();
        assert_eq!(sets.len(), want.len(), "{file}");
        for (set, w) in sets.iter().zip(want) {
            assert_eq!(set.name, w["name"].as_str().unwrap(), "{file}");
            let got: Vec<(String, String)> = set
                .members
                .iter()
                .map(|k| (name_of(k.item), k.channel.clone()))
                .collect();
            let expected: Vec<(String, String)> = w["members"]
                .as_array()
                .unwrap()
                .iter()
                .map(|m| {
                    (
                        m["owner"].as_str().unwrap().to_owned(),
                        m["channel"].as_str().unwrap().to_owned(),
                    )
                })
                .filter(|(_, ch)| ch != "visible")
                .collect();
            assert_eq!(got, expected, "{file} {}", set.name);
        }
        let current = s.current_channel_set().map(|x| x.name.as_str());
        assert_eq!(current, case["current_set"].as_str(), "{file}");
    }
}

// --- render pass groups (#1012, provisional RP-Q14) -------------------------

/// Names for the pass scenes, in CHNM order: NAMES, then these.
const PASS_NAMES: [&str; 7] = [
    "type",
    "order",
    "visible",
    "pos.X",
    "pos.Y",
    "enable",
    "diffCol.R",
];
const POS_X: u32 = 3;
const POS_Y: u32 = 4;
const ENABLE: u32 = 5;
const DIFF_R: u32 = 6;

/// LocA (1) moved by translation 10, in a pass group "Looks" (30) that
/// carries its pos.X and visible, with passes "Down (2)" (51, linked
/// first, named by its ACPA tag) and Up (50, not rendered).
fn pass_scene() -> File {
    let mut f = File::new(&["Default"], &PASS_NAMES);
    f.item("locator", "LocA", 1, &[]);
    transform(&mut f, 10, "translation", 1, 0, [1., 0., 0.], &[]);
    group(
        &mut f,
        "Looks",
        30,
        "render",
        &[
            member(10, "pos.X", 0),
            member(1, "visible", 1),
            link("itemGroups", 1),
            link_at("itemGroups", 50, 2),
            link_at("itemGroups", 51, 1),
        ],
    );
    f.item("actionclip", "Up", 50, &[float_channel(ENABLE, 0.)]);
    f.item("actionclip", "Down", 51, &[tag(b"ACPA", "Down (2)")]);
    f
}

/// An unkeyed ACTN.CHAN float record: name index, type, no envelope, value.
fn action_float(index: u32, v: f64) -> ([u8; 4], Vec<u8>) {
    let mut d = Vec::new();
    vx(&mut d, index);
    u16(&mut d, 2);
    vx(&mut d, 0);
    f32(&mut d, v);
    (*b"CHAN", d)
}

/// An unkeyed ACTN.CHAN string record.
fn action_text(index: u32, value: &str) -> ([u8; 4], Vec<u8>) {
    let mut d = Vec::new();
    vx(&mut d, index);
    u16(&mut d, 3);
    vx(&mut d, 0);
    text(&mut d, value);
    (*b"CHAN", d)
}

fn pass_values(c: &lxo::Candidate, name: &str) -> Vec<(String, String)> {
    let g = &c.scene.render_passes.groups[0];
    let p = g.passes.iter().find(|p| p.name == name).unwrap();
    p.values
        .iter()
        .map(|(a, v)| (a.text(), v.clone()))
        .collect()
}

#[test]
fn render_pass_groups_come_in_with_channels_passes_and_values() {
    let mut f = pass_scene();
    // Down's layer comes before the scene layer (it stands in until then)
    // and is found by name; Up's layer has another name and is the only
    // one with a record on Up's item (not a value). Header IDs are the
    // layers' places. A value on a channel the group doesn't carry (pos.Y)
    // is not the pass's.
    f.pass_action(
        "Down (2)",
        0,
        &[
            owner(51),
            action_float(ENABLE, 0.),
            owner(10),
            action_float(POS_X, -1.),
            action_float(POS_Y, 7.),
        ],
    );
    f.action("scene", 1, &[]);
    f.pass_action(
        "Up layer",
        2,
        &[
            owner(50),
            action_float(ENABLE, 0.),
            owner(10),
            action_float(POS_X, 2.),
            owner(1),
            action_text(VISIBLE, "off"),
        ],
    );
    let c = import(&f.bytes()).unwrap();
    let s = &c.scene;
    let loc = s.items.iter().find(|i| i.name == "LocA").unwrap().id;
    let rp = &s.render_passes;
    assert_eq!(rp.groups.len(), 1);
    let g = &rp.groups[0];
    assert_eq!(rp.current, Some(g.id));
    assert_eq!(g.name, "Looks");
    let channels: Vec<String> = g.channels.iter().map(|a| a.text()).collect();
    assert_eq!(channels, [format!("{loc}:pos.X"), format!("{loc}:visible")]);
    assert_eq!(g.items, [loc]);
    let names: Vec<&str> = g.passes.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Down (2)", "Up"], "link order");
    assert!(g.passes[0].render);
    assert!(!g.passes[1].render, "enable 0: left out of batch renders");
    assert_eq!(g.active, None, "the scene shows its base values");
    assert_eq!(
        pass_values(&c, "Down (2)"),
        [(format!("{loc}:pos.X"), "-1".to_owned())]
    );
    assert_eq!(
        pass_values(&c, "Up"),
        [
            (format!("{loc}:pos.X"), "2".to_owned()),
            (format!("{loc}:visible"), "No".to_owned())
        ]
    );
    // Ids are new: no item's, below the counter.
    for id in std::iter::once(g.id).chain(g.passes.iter().map(|p| p.id)) {
        assert!(s.items.iter().all(|i| i.id != id));
        assert!(id < s.next_id);
    }
    let notes = c.report.notes.join("\n");
    assert!(
        notes.contains("1 render pass groups imported with 2 passes"),
        "{notes}"
    );

    // Activating a pass puts its values on the scene; none back to base.
    let mut e = operandi_core::Editor {
        scene: c.scene.clone(),
        ..Default::default()
    };
    let up = g.passes[1].id;
    operandi_core::render_passes::activate(&mut e, g.id, Some(up)).unwrap();
    let x = |e: &operandi_core::Editor| e.scene.item(loc).unwrap().transform.translation.x;
    let eye = |e: &operandi_core::Editor| {
        let a = operandi_core::render_passes::ChannelAddr::item(loc, "visible");
        operandi_core::render_passes::read(&e.scene, &a).unwrap()
    };
    assert_eq!((x(&e), eye(&e).as_str()), (2., "No"));
    operandi_core::render_passes::activate(&mut e, g.id, None).unwrap();
    assert_eq!((x(&e), eye(&e).as_str()), (1., "Default"));
}

#[test]
fn render_pass_groups_other_groups_and_passes_without_layers() {
    // No pass groups: nothing changes.
    let c = import(&channel_set_scene().bytes()).unwrap();
    assert!(c.scene.render_passes.is_default());

    // A channel set and an actor's action clip aren't pass groups; a pass
    // with no layer comes in empty and is counted.
    let mut f = pass_scene();
    group(&mut f, "Set", 31, "chanset", &[member(10, "pos.X", 0)]);
    group(&mut f, "Actor", 32, "actor", &[link("itemGroups", 52)]);
    f.item("actionclip", "Pose", 52, &[]);
    f.pass_action("Pose", 52, &[owner(10), action_float(POS_X, 9.)]);
    let c = import(&f.bytes()).unwrap();
    let rp = &c.scene.render_passes;
    assert_eq!(rp.groups.len(), 1);
    assert!(rp.groups[0].passes.iter().all(|p| p.values.is_empty()));
    assert_eq!(
        c.report
            .omissions
            .get("render passes with no stored values (imported empty)"),
        Some(&2)
    );
}

/// A CHNV colour channel (`diffCol` with R, G, B).
fn colour(base: &str, v: [f64; 3]) -> ([u8; 4], Vec<u8>) {
    let mut d = Vec::new();
    text(&mut d, base);
    u16(&mut d, 2);
    u16(&mut d, 3);
    for (c, x) in ["R", "G", "B"].iter().zip(v) {
        text(&mut d, c);
        f32(&mut d, x);
    }
    (*b"CHNV", d)
}

#[test]
fn render_pass_material_values_become_layer_channels() {
    let mut f = pass_scene();
    f.item("polyRender", "Render", 7, &[]);
    f.item(
        "advancedMaterial",
        "Paint",
        8,
        &[link("parent", 7), colour("diffCol", [0.8, 0.8, 0.8])],
    );
    // A black pass: the material's red goes to 0.
    f.pass_action("Down (2)", 0, &[owner(8), action_float(DIFF_R, 0.)]);
    let c = import(&f.bytes()).unwrap();
    let g = &c.scene.render_passes.groups[0];
    let layer_channels: Vec<_> = g
        .channels
        .iter()
        .filter(|a| matches!(a.target, operandi_core::render_passes::AddrTarget::Layer(_)))
        .collect();
    assert!(!layer_channels.is_empty(), "{:?}", g.channels);
    let down = &g.passes[0];
    assert_eq!(down.name, "Down (2)");
    let a = layer_channels[0];
    let base = operandi_core::render_passes::read(&c.scene, a).unwrap();
    let stored = down.values.get(a).unwrap();
    assert_ne!(&base, stored, "{a:?}");
    // Up stores nothing for the material: it inherits.
    assert!(g.passes[1].values.is_empty());

    let mut e = operandi_core::Editor {
        scene: c.scene.clone(),
        ..Default::default()
    };
    operandi_core::render_passes::activate(&mut e, g.id, Some(down.id)).unwrap();
    assert_eq!(
        &operandi_core::render_passes::read(&e.scene, a).unwrap(),
        stored
    );
}
