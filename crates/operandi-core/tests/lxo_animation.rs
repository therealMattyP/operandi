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
    // The zeroed one is its Rotation Zero entry, above it.
    let stack = c.scene.items[0].transform_stack.as_ref().unwrap();
    assert!(matches!(
        &stack.slots[1],
        operandi_core::transform_stack::StackSlot::Extra(e)
            if e.zero && e.name == "Rotation Zero" && e.value.x == 0.5
    ));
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

/// The measured file (question 17): a pivot with its compensation puts the
/// item where it was, and a pivot made here from the same steps agrees.
#[test]
fn a_pivot_s_compensation_keeps_the_item_in_place() {
    use glam::DVec3;
    let mut f = File::new(&["Default"], &NAMES);
    f.item("locator", "Loc", 1, &[]);
    let entry = |f: &mut File, id, kind, word, at, v, inverse: Option<u32>| {
        let mut subs = vec![string_channel(TYPE, word), link_at("xfrmCore", 1, at)];
        match kind {
            "translation" => subs.push(vector("pos", v)),
            "rotation" => {
                subs.push(vector("rot", v));
                subs.push(string_channel(ORDER, "zxy"));
            }
            _ => {}
        }
        subs.extend(inverse.map(|t| link("xfrmLocal", t)));
        f.item(kind, "", id, &subs);
    };
    entry(&mut f, 2, "transform", "inv", 0, [0.; 3], None);
    transform(&mut f, 3, "scale", 1, 1, [1.; 3], &[]);
    entry(&mut f, 4, "transform", "inv", 2, [0.; 3], None);
    entry(&mut f, 5, "rotation", "core", 3, [0., 0.6981317, 0.], None);
    entry(
        &mut f,
        6,
        "rotation",
        "sys",
        4,
        [std::f64::consts::FRAC_PI_6, 0., 0.],
        Some(4),
    );
    let turn = [-0.1014798, 0.1042901, -0.3289567];
    entry(&mut f, 7, "rotation", "7", 5, turn, None);
    entry(&mut f, 8, "translation", "core", 6, [1., 2., 3.], None);
    let place = [0.7660444, 0., 0.6427876];
    entry(&mut f, 9, "translation", "piv", 7, place, Some(2));
    let back = [0.2339556, 0., -0.6427876];
    entry(&mut f, 10, "translation", "pivc", 8, back, None);
    let c = import(&f.bytes()).unwrap();
    let id = c.scene.items[0].id;
    let world = c.scene.world_matrix(id).unwrap();
    let origin = world.w_axis.truncate();
    assert!(origin.abs_diff_eq(DVec3::new(1., 2., 3.), 1e-5), "{origin}");
    let turned = glam::DMat3::from_rotation_y(0.6981317);
    assert!(glam::DMat3::from_mat4(world).abs_diff_eq(turned, 1e-5));
    let pivot = c.scene.item_pivot(id).unwrap();
    assert!(pivot.abs_diff_eq(DVec3::new(2., 2., 3.), 1e-5), "{pivot}");
    let stack = c.scene.items[0].transform_stack.as_ref().unwrap();
    let mut own = operandi_core::transform_stack::TransformStack::default();
    own.set_pivot(*stack.pivot().unwrap());
    assert_eq!(stack.slots, own.slots);
    let left_out = |k: &&String| k.contains("transform");
    assert_eq!(c.report.omissions.keys().find(left_out), None);
}

/// A locator with a moved and tilted pivot, as the note
/// lxo-transform-types-2026-12-11 lists its transform items.
fn pivoted_locator(f: &mut File) {
    f.item("locator", "Loc", 1, &[]);
    let inverse = [string_channel(TYPE, "inv"), link_at("xfrmCore", 1, 0)];
    f.item("transform", "", 2, &inverse);
    transform(f, 3, "scale", 1, 1, [2., 1., 0.5], &[]);
    let inverse = [string_channel(TYPE, "inv"), link_at("xfrmCore", 1, 2)];
    f.item("transform", "", 4, &inverse);
    transform(f, 5, "rotation", 1, 3, [0., 0.7, 0.], &[]);
    let turn = [
        string_channel(TYPE, "sys"),
        string_channel(ORDER, "zxy"),
        vector("rot", [0.5, 0., 0.]),
        link_at("xfrmCore", 1, 4),
        link("xfrmLocal", 4),
    ];
    f.item("rotation", "", 6, &turn);
    transform(f, 7, "translation", 1, 5, [1., 2., 3.], &[]);
    let place = [
        string_channel(TYPE, "piv"),
        vector("pos", [1., 0., 0.5]),
        link_at("xfrmCore", 1, 6),
        link("xfrmLocal", 2),
    ];
    f.item("translation", "", 8, &place);
}

#[test]
fn a_pivot_comes_in_as_the_item_s_pivot() {
    use glam::{DMat4, DVec3};
    let mut f = File::new(&["Default"], &NAMES);
    pivoted_locator(&mut f);
    let c = import(&f.bytes()).unwrap();
    let item = &c.scene.items[0];
    let pivot = item.pivot().expect("pivot kept");
    assert_eq!(pivot.position, DVec3::new(1., 0., 0.5));
    assert_eq!(pivot.rotation, DVec3::new(0.5, 0., 0.));
    assert_eq!(item.transform.translation, DVec3::new(1., 2., 3.));
    // The product of the file's list, last to first.
    let (place, turn) = (
        DMat4::from_translation(pivot.position),
        DMat4::from_rotation_x(0.5),
    );
    let want = place
        * DMat4::from_translation(DVec3::new(1., 2., 3.))
        * turn
        * DMat4::from_rotation_y(f64::from(0.7f32))
        * turn.inverse()
        * DMat4::from_scale(DVec3::new(2., 1., 0.5))
        * place.inverse();
    let got = c.scene.world_matrix(item.id).unwrap();
    assert!(got.abs_diff_eq(want, 1e-6), "{got} {want}");
    let left_out = |k: &&String| k.contains("transform");
    assert_eq!(c.report.omissions.keys().find(left_out), None);
    // A pivot made here has the same rows, so both edit alike.
    let mut own = operandi_core::transform_stack::TransformStack::default();
    own.set_pivot(*pivot);
    assert_eq!(item.transform_stack.as_ref().unwrap().slots, own.slots);
}

#[test]
fn keys_on_a_pivot_come_in_on_the_item_s_pivot_channels() {
    let mut f = File::new(&["Default"], &["type", "order", "visible", "pos.X"]);
    pivoted_locator(&mut f);
    envelope(&mut f, 1, &[(0., 1., 0.), (1., 3., 0.)]);
    f.action("scene", 2, &[owner(8), keyed(3, 1, 1.)]);
    let c = import(&f.bytes()).unwrap();
    let id = c.scene.items[0].id;
    let key = operandi_core::animation::ChannelKey::new(id, "pivot.pos.X");
    let channel = c.scene.animation.channels.get(&key).expect("keys kept");
    assert_eq!(channel.curve.keys.len(), 2);
    let left_out = |k: &&String| k.contains("transform");
    assert_eq!(c.report.omissions.keys().find(left_out), None);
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
    // B's place (5, 8) overlaps A, whose rows grew 15% (Sylvain,
    // 2026-12-21): it goes just below A, keeping its x.
    let m = operandi_core::rigging::schematic_layout::Metrics::default();
    let a_bottom = m.head_h + m.row_h + 6.;
    assert_eq!(at(1, &b).0, 5. * s);
    assert!(
        at(1, &b).1 > a_bottom && at(1, &b).1 < a_bottom + 10.,
        "{:?}",
        at(1, &b)
    );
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

/// A pass lists every channel its group carries; the ones it leaves alone
/// are marked and hold 0, which isn't their value.
#[test]
fn channels_a_pass_only_lists_keep_the_scenes_values() {
    const PLACEHOLDER: u8 = 0x20;
    let mut listed = action_float(POS_X, 0.);
    // The type word's low byte follows the one-word name index.
    listed.1[3] |= PLACEHOLDER;
    let mut f = pass_scene();
    f.action("scene", 1, &[]);
    let records = [owner(10), listed, owner(1), action_text(VISIBLE, "off")];
    f.pass_action("Down (2)", 0, &records);
    let c = import(&f.bytes()).unwrap();
    let names: Vec<String> = pass_values(&c, "Down (2)")
        .into_iter()
        .map(|(channel, _)| channel.split(':').nth(1).unwrap().to_owned())
        .collect();
    assert_eq!(names, ["visible"], "pos.X stays 1, not 0");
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

// --- Morph Influences (SPEC-MORPH-INFLUENCE MIF-30/31) ---------------------

/// A CHNS string channel by name.
fn named_string(name: &str, value: &str) -> ([u8; 4], Vec<u8>) {
    let mut d = Vec::new();
    text(&mut d, name);
    text(&mut d, value);
    (*b"CHNS", d)
}

fn int_channel(index: u32, v: i32) -> ([u8; 4], Vec<u8>) {
    let mut d = Vec::new();
    vx(&mut d, index);
    u16(&mut d, 1);
    u32(&mut d, v as u32);
    (*b"CHAN", d)
}

#[test]
fn mif_31_morph_influences_import_into_the_mesh_stack_with_keys() {
    use operandi_core::meshop_morph_influence::morph_influences;
    use operandi_core::time_tick::Tick;
    // CHNM: type, order, visible, enable, strength, useLocal, fps.
    let mut f = File::new(
        &["Default"],
        &[
            "type", "order", "visible", "enable", "strength", "useLocal", "fps",
        ],
    );
    f.layer(0, "Box", 1);
    f.points(&QUAD);
    f.polygons(b"FACE", &[&[0, 3, 2, 1]]);
    f.item("mesh", "Box", 1, &[]);
    f.item("scene", "", 20, &[float_channel(6, 24.)]);
    let influence = |map: &str, enable: i32, strength: f64, local: i32, mesh: u32| {
        vec![
            named_string("mapName", map),
            int_channel(3, enable),
            float_channel(4, strength),
            int_channel(5, local),
            link("deformers", mesh),
            link("deformTree", 20),
        ]
    };
    f.item("morphDeform", "Smile", 40, &influence("M", 1, 0., 0, 1));
    f.item("morphDeform", "Blink", 41, &influence("B", 0, 0.25, 1, 1));
    // Linked to an item the file doesn't have.
    f.item("morphDeform", "Lost", 42, &influence("M", 1, 1., 0, 99));
    envelope(&mut f, 0, &[(0., 0., 0.), (10. / 24., 1., 0.)]);
    f.action("scene", 1, &[owner(40), keyed(4, 0, 0.)]);
    let c = import(&f.bytes()).unwrap();
    let s = &c.scene;
    let b = s.items.iter().find(|i| i.name == "Box").unwrap();
    let found = morph_influences(s, b.id, None, Tick::from_seconds(10. / 24.));
    assert_eq!(found.len(), 2, "{:?}", c.report.summary());
    assert_eq!(found[0].label.as_deref(), Some("Smile"));
    assert_eq!(found[0].settings.map_name, "M");
    assert!(found[0].settings.enable && !found[0].settings.use_local);
    assert!(
        (found[0].settings.strength - 1.).abs() < 1e-6,
        "keyed Strength"
    );
    assert_eq!(found[1].label.as_deref(), Some("Blink"));
    assert!(!found[1].settings.enable && found[1].settings.use_local);
    assert!((found[1].settings.strength - 0.25).abs() < 1e-6);
    let at_start = morph_influences(s, b.id, None, Tick::from_seconds(0.));
    assert!(at_start[0].settings.strength.abs() < 1e-6);
    let summary = c.report.summary();
    assert!(!summary.contains("animated morph amounts"), "{summary}");
    assert!(
        summary.contains("morph influences whose mesh isn't imported"),
        "{summary}"
    );
}

// --- dynamics simulation cached by Modo (BAKE chunks) ----------------------

/// A BAKE chunk: `item`'s `channel`, matrices from `start` seconds at
/// `rate` samples a second, each stored row by row, position last.
fn bake(f: &mut File, item: u32, channel: &str, start: f64, rate: f64, matrices: &[glam::DMat4]) {
    let mut d = Vec::new();
    u32(&mut d, item);
    u32(&mut d, matrices.len() as u32);
    f32(&mut d, start);
    f32(&mut d, rate);
    text(&mut d, channel);
    text(&mut d, "matrix4");
    for m in matrices {
        for v in m.to_cols_array() {
            f32(&mut d, v);
        }
    }
    f.chunk(b"BAKE", &d);
}

/// A falling, turning box simulated from frame 0 at 30 fps: three cached
/// samples at frames 1 to 3, plus a soft body's cached mesh.
fn simulated_box(keyed_too: bool) -> File {
    use glam::{DMat4, DQuat, DVec3};
    let mut f = File::new(&["Default"], &["type", "order", "visible", "pos.Y", "fps"]);
    f.layer(0, "Box", 1);
    f.points(&QUAD);
    f.polygons(b"FACE", &[&[0, 3, 2, 1]]);
    f.item("mesh", "Box", 1, &[]);
    transform(&mut f, 10, "translation", 1, 0, [0., 1., 0.], &[]);
    f.item("scene", "", 20, &[float_channel(4, 30.)]);
    let heights = [0.9, 0.7, 0.4];
    let turns = [0.1, 0.2, 0.3];
    let at: Vec<DMat4> = heights
        .iter()
        .map(|&y| DMat4::from_translation(DVec3::new(0., y, 0.)))
        .collect();
    let turn: Vec<DMat4> = turns
        .iter()
        .map(|&a| DMat4::from_quat(DQuat::from_rotation_z(a)))
        .collect();
    bake(&mut f, 1, "wposMatrix", 1. / 30., 30., &at);
    bake(&mut f, 1, "wrotMatrix", 1. / 30., 30., &turn);
    // A soft body beside it: its points sink 0.1 a frame.
    f.layer(1, "Jelly", 2);
    f.points(&QUAD);
    f.polygons(b"FACE", &[&[0, 3, 2, 1]]);
    f.item("mesh", "Jelly", 2, &[]);
    let mut mesh = Vec::new();
    u32(&mut mesh, 2);
    u32(&mut mesh, 3);
    f32(&mut mesh, 1. / 30.);
    f32(&mut mesh, 30.);
    text(&mut mesh, "mesh");
    text(&mut mesh, "tgroup");
    f.chunk(b"BAKE", &mesh);
    for k in 0..3u32 {
        let mut group = Vec::new();
        [1, 0x8000_0000 | k, 0]
            .into_iter()
            .for_each(|v| u32(&mut group, v));
        f.chunk(b"3GRP", &group);
        let mut surface = Vec::new();
        [4, 0, 1, 0, 0]
            .into_iter()
            .for_each(|v| u32(&mut surface, v));
        f.chunk(b"3SRF", &surface);
        let mut points = Vec::new();
        for p in QUAD {
            f32(&mut points, p[0]);
            f32(&mut points, p[1] - 0.1 * f64::from(k + 1));
            f32(&mut points, p[2]);
        }
        f.chunk(b"VRTS", &points);
    }
    if keyed_too {
        envelope(&mut f, 0, &[(0., 1., 0.), (1., 5., 0.)]);
        f.action("scene", 1, &[owner(10), keyed(3, 0, 1.)]);
    }
    f
}

#[cfg(feature = "physics")]
#[test]
fn a_cached_modo_simulation_plays_back_as_keys() {
    use operandi_core::animation::ChannelKey;
    let c = import(&simulated_box(false).bytes()).unwrap_or_else(|e| panic!("{e}"));
    let s = &c.scene;
    let b = s.items.iter().find(|i| i.name == "Box").unwrap();
    let value = |channel: &str, frame: i64| {
        s.animation.channels[&ChannelKey::new(b.id, channel)]
            .curve
            .value_at(s.time.rate.tick_of(frame))
    };
    // Frame 0 keeps the setup place; frames 1 to 3 are the cache.
    for (frame, y) in [(0, 1.0), (1, 0.9), (2, 0.7), (3, 0.4)] {
        let got = value("pos.Y", frame);
        assert!((got - y).abs() < 1e-4, "frame {frame}: {got}");
    }
    let turn = value("rot.Z", 3);
    assert!((turn - 0.3).abs() < 1e-3, "{turn}");
    let summary = c.report.summary();
    assert!(
        summary.contains("1 bodies imported as position and rotation keys, frames 0 to 3"),
        "{summary}"
    );
    assert!(
        summary.contains("1 soft bodies' points imported as point caches"),
        "{summary}"
    );
}

/// Jelly's points at `frame` as the shown scene has them.
fn jelly_at(scene: &operandi_core::Scene, frame: i64) -> Vec<glam::DVec3> {
    let mut e = operandi_core::Editor {
        scene: scene.clone(),
        ..Default::default()
    };
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
    let id = e.scene.items.iter().find(|i| i.name == "Jelly").unwrap().id;
    let shown = e.evaluated(operandi_core::evaluate::Purpose::Final);
    shown.item(id).unwrap().mesh.vertices.clone()
}

fn sunk(by: f64) -> Vec<glam::DVec3> {
    QUAD.iter()
        .map(|p| glam::dvec3(p[0], p[1] - by, p[2]))
        .collect()
}

fn near(a: &[glam::DVec3], b: &[glam::DVec3]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (*a - *b).length() < 1e-6)
}

#[test]
fn a_cached_soft_body_plays_its_points_and_keeps_them_through_a_save() {
    let c = import(&simulated_box(false).bytes()).unwrap_or_else(|e| panic!("{e}"));
    // Frame 0 is the mesh as it is; frames 1 to 3 the cache; between
    // samples the points blend, past the last they stay.
    let check = |scene: &operandi_core::Scene| {
        for (frame, by) in [(0, 0.0), (1, 0.1), (2, 0.2), (3, 0.3), (9, 0.3)] {
            let got = jelly_at(scene, frame);
            assert!(near(&got, &sunk(by)), "frame {frame}: {got:?}");
        }
    };
    check(&c.scene);
    let bytes = operandi_core::persistence::encode(&c.scene).unwrap();
    let back = operandi_core::persistence::decode(&bytes).unwrap();
    assert_eq!(back, c.scene);
    check(&back);
}

#[test]
fn a_point_cache_refuses_a_mesh_that_changed() {
    let c = import(&simulated_box(false).bytes()).unwrap_or_else(|e| panic!("{e}"));
    let mut scene = c.scene;
    let id = scene.items.iter().find(|i| i.name == "Jelly").unwrap().id;
    scene.item_mut(id).unwrap().mesh.vertices[0].x += 0.5;
    let got = jelly_at(&scene, 2);
    assert!(!near(&got, &sunk(0.2)), "{got:?}");
}

#[cfg(feature = "physics")]
#[test]
fn a_keyed_body_keeps_its_own_keys_over_the_cache() {
    use operandi_core::animation::ChannelKey;
    let c = import(&simulated_box(true).bytes()).unwrap_or_else(|e| panic!("{e}"));
    let s = &c.scene;
    let b = s.items.iter().find(|i| i.name == "Box").unwrap();
    let curve = &s.animation.channels[&ChannelKey::new(b.id, "pos.Y")].curve;
    let got = curve.value_at(s.time.rate.tick_of(30));
    assert!((got - 5.).abs() < 1e-6, "{got}");
    assert!(
        !s.animation
            .channels
            .contains_key(&ChannelKey::new(b.id, "rot.Z"))
    );
    assert!(
        c.report
            .summary()
            .contains("1 keyed bodies kept their own keys")
    );
}

// --- Modo's dynamics setup as Operandi physics ---------------------------

/// CHNM for the dynamics scenes.
const DYN: [&str; 12] = [
    "type",
    "order",
    "visible",
    "reEnable",
    "reType",
    "reState",
    "reStatic",
    "reCollisionShape",
    "reMassSource",
    "reMass",
    "numIterations",
    "physicsRate",
];
const DYN_MORE: [&str; 11] = [
    "reBounce",
    "reImpulseOn",
    "strength",
    "speed",
    "enable",
    "fps",
    "reLinearDamping",
    "reAngularDamping",
    "reUseGravity",
    "rePressure",
    "rePoseMatch",
];

fn dyn_names() -> Vec<&'static str> {
    DYN.iter().chain(&DYN_MORE).copied().collect()
}
fn channel_index(name: &str) -> u32 {
    dyn_names().iter().position(|n| *n == name).unwrap() as u32
}

/// A body mesh `id` named `name` at `y`, linked to solver 50.
fn dyn_body(f: &mut File, id: u32, name: &str, y: f64, subs: &[([u8; 4], Vec<u8>)]) {
    f.layer(id as u16, name, id);
    f.points(&QUAD);
    f.polygons(b"FACE", &[&[0, 3, 2, 1]]);
    let mut all = vec![
        float_channel(channel_index("reEnable"), 1.),
        string_channel(channel_index("reType"), "rigid"),
        link_at("dynamic", 50, id),
    ];
    all.extend(subs.iter().cloned());
    f.item("mesh", name, id, &all);
    transform(f, 100 + id, "translation", id, 0, [0., y, 0.], &[]);
}

/// A static floor, a ball hanging from it on a hinge (the ball is Modo's
/// Body B), a wind and Modo's solver at 120 steps a second.
fn dynamics_scene() -> File {
    let names = dyn_names();
    let mut f = File::new(&["Default"], &names);
    dyn_body(
        &mut f,
        1,
        "Floor",
        0.,
        &[
            float_channel(channel_index("reStatic"), 1.),
            string_channel(channel_index("reCollisionShape"), "plane"),
            link_at("dynamic", 60, 0),
        ],
    );
    dyn_body(
        &mut f,
        2,
        "Ball",
        2.,
        &[
            string_channel(channel_index("reState"), "dynamic"),
            string_channel(channel_index("reCollisionShape"), "sphere"),
            string_channel(channel_index("reMassSource"), "localMass"),
            float_channel(channel_index("reMass"), 2.),
            float_channel(channel_index("reBounce"), 0.8),
            link_at("dynamic", 60, 1),
        ],
    );
    f.item("scene", "", 20, &[float_channel(channel_index("fps"), 30.)]);
    f.item(
        "solver",
        "Dynamics",
        50,
        &[
            float_channel(channel_index("numIterations"), 20.),
            float_channel(channel_index("physicsRate"), 120.),
        ],
    );
    f.item("consHinge", "Hinge", 60, &[]);
    transform(&mut f, 160, "translation", 60, 0, [0., 1., 0.], &[]);
    f.item(
        "force.wind",
        "Wind Force",
        70,
        &[
            float_channel(channel_index("strength"), 0.5),
            float_channel(channel_index("speed"), 0.25),
            float_channel(channel_index("enable"), 0.),
        ],
    );
    f.item(
        "force.radial",
        "Radial Force",
        71,
        &[float_channel(channel_index("strength"), 2.)],
    );
    // A Linear force under a locator 5 up and turned a quarter about Z.
    f.item("locator", "Rig", 80, &[]);
    transform(&mut f, 180, "translation", 80, 0, [0., 5., 0.], &[]);
    transform(
        &mut f,
        181,
        "rotation",
        80,
        1,
        [0., 0., std::f64::consts::FRAC_PI_2],
        &[],
    );
    f.item(
        "force.linear",
        "Push",
        90,
        &[
            float_channel(channel_index("strength"), 4.),
            link("parent", 80),
        ],
    );
    transform(&mut f, 190, "translation", 90, 0, [1., 0., 0.], &[]);
    f
}

#[test]
fn modo_dynamics_come_in_as_bodies_a_solver_a_constraint_and_a_force() {
    use operandi_core::physics_constraints::ConstraintType;
    use operandi_core::physics_items::{BodyRole, ColliderChoice, MassMode, PhysicsData};
    let c = import(&dynamics_scene().bytes()).unwrap_or_else(|e| panic!("{e}"));
    let s = &c.scene;
    let by = |n: &str| s.items.iter().find(|i| i.name == n).unwrap();
    // Modo's endless plane: a 1 km box under the floor, its top on it.
    assert!(by("Floor").physics_body().is_none());
    let ground = by("Floor Plane");
    assert_eq!(ground.parent, Some(by("Floor").id));
    let g = ground.physics_body().unwrap();
    assert_eq!(
        (g.role, g.shape, g.size),
        (BodyRole::Collider, ColliderChoice::Box, 1000.)
    );
    let top = s.world_matrix(ground.id).unwrap().w_axis.y + 500.;
    assert!(top.abs() < 1e-9, "{top}");
    let ball = by("Ball").physics_body().unwrap();
    assert_eq!(
        (ball.role, ball.shape),
        (BodyRole::Dynamic, ColliderChoice::Sphere)
    );
    assert_eq!((ball.mass_mode, ball.mass), (MassMode::Mass, 2.));
    assert!((ball.restitution - 0.8).abs() < 1e-6);
    let solver = by("Dynamics").dynamics_solver().unwrap();
    assert!(solver.enabled, "no cache, so the solver is on");
    assert_eq!((solver.iterations, solver.substeps), (20, 4));
    let hinge = by("Hinge");
    let Some(PhysicsData::Constraint(h)) = hinge.common.physics.as_deref() else {
        panic!("not a constraint");
    };
    assert_eq!(h.kind, ConstraintType::Hinge);
    // Modo's Body B (the ball) moves; ours is A.
    assert_eq!((h.body_a, h.body_b), (Some(by("Ball").id), Some(ground.id)));
    assert!((hinge.transform.translation.y - 1.).abs() < 1e-9);
    // Modo's hinge angle turns Body B about -Z (measured), ours about X.
    let x = hinge.transform.rotation_quat() * glam::DVec3::X;
    assert!((x.z + 1.).abs() < 1e-6, "{x}");
    // Wind isn't measured, so it stays out and is reported.
    assert!(!s.items.iter().any(|i| i.name == "Wind Force"));
    // Strengths act per physics step: × 30 fps / 120 steps a second.
    // Modo's Radial pulls in for a positive strength; ours pushes out.
    let radial = by("Radial Force").physics_force().unwrap();
    assert!((radial.strength + 0.5).abs() < 1e-9 && !radial.per_mass);
    // Under its parent: 1 along the turned X is 1 up from (0, 5, 0), and
    // it pushes along its Y, which the parent turned to -X.
    let push = by("Push");
    let m = s.world_matrix(push.id).unwrap();
    assert!(
        (m.w_axis.truncate() - glam::dvec3(0., 6., 0.)).length() < 1e-6,
        "{m}"
    );
    assert!((m.y_axis.truncate().normalize() + glam::DVec3::X).length() < 1e-6);
    assert!((push.physics_force().unwrap().strength - 1.).abs() < 1e-9);
    let summary = c.report.summary();
    assert!(
        summary.contains("Modo dynamics: 2 bodies, 1 constraints and 2 forces imported"),
        "{summary}"
    );
    assert!(
        summary.contains("Modo dynamics: force.wind forces (not measured) not imported"),
        "{summary}"
    );
    assert!(
        summary.contains("approximated: 1 plane shapes"),
        "{summary}"
    );
}

#[test]
fn modo_damping_comes_in_and_unmeasured_soft_bodies_are_reported() {
    let names = dyn_names();
    let mut f = File::new(&["Default"], &names);
    dyn_body(
        &mut f,
        1,
        "Floater",
        1.,
        &[
            string_channel(channel_index("reState"), "dynamic"),
            float_channel(channel_index("reLinearDamping"), 0.5),
            float_channel(channel_index("reAngularDamping"), 0.1),
            float_channel(channel_index("reUseGravity"), 0.),
        ],
    );
    dyn_body(
        &mut f,
        2,
        "Jelly",
        2.,
        &[
            string_channel(channel_index("reType"), "softbody"),
            float_channel(channel_index("rePressure"), 0.5),
            float_channel(channel_index("rePoseMatch"), 0.3),
            float_channel(channel_index("reLinearDamping"), 0.5),
        ],
    );
    f.item("solver", "Dynamics", 50, &[]);
    let c = import(&f.bytes()).unwrap_or_else(|e| panic!("{e}"));
    let by = |n: &str| c.scene.items.iter().find(|i| i.name == n).unwrap();
    let b = by("Floater").physics_body().unwrap();
    // Bullet's damping, a share of speed lost per second: -ln(1 - d).
    assert!(
        (b.linear_damping - 2f64.ln()).abs() < 1e-6,
        "{}",
        b.linear_damping
    );
    assert!((b.angular_damping + 0.9f64.ln()).abs() < 1e-6);
    // Affected by Gravity and soft bodies aren't measured: reported.
    assert_eq!(b.gravity_scale, 1.);
    assert!(by("Jelly").common.physics.is_none());
    let summary = c.report.summary();
    assert!(summary.contains("Modo dynamics: 1 bodies"), "{summary}");
    assert!(
        summary.contains("soft bodies' settings (not measured)"),
        "{summary}"
    );
    assert!(
        summary.contains("bodies without gravity (not measured)"),
        "{summary}"
    );
}

/// Channels for the joint and drag measurements, after the usual ones.
const DYN_JOINTS: [&str; 15] = [
    "breakable",
    "stressBreak",
    "rotateLimit",
    "lowerRotateLimit",
    "upperRotateLimit",
    "motorEnable",
    "motorTargetVelocity",
    "motorMaxForce",
    "limitLowerLinear",
    "lowerLinearLimit",
    "limitUpperLinear",
    "upperLinearLimit",
    "torque",
    "invert",
    "inward",
];

#[test]
fn modo_s_pin_slide_hinge_motor_break_force_and_drag_come_in_as_measured() {
    use operandi_core::physics_constraint_axes::AxisMode;
    use operandi_core::physics_constraints::ConstraintType;
    use operandi_core::physics_forces::ForceType;
    use operandi_core::physics_items::PhysicsData;
    let names: Vec<&str> = dyn_names().into_iter().chain(DYN_JOINTS).collect();
    let id = |n: &str| names.iter().position(|x| *x == n).unwrap() as u32;
    let mut f = File::new(&["Default"], &names);
    let fixed = [float_channel(channel_index("reStatic"), 1.)];
    dyn_body(
        &mut f,
        1,
        "Anchor",
        0.,
        &[
            fixed[0].clone(),
            link_at("dynamic", 60, 0),
            link_at("dynamic", 61, 0),
            link_at("dynamic", 62, 0),
        ],
    );
    dyn_body(&mut f, 2, "Bob", 1., &[link_at("dynamic", 60, 1)]);
    dyn_body(&mut f, 3, "Slide", 2., &[link_at("dynamic", 61, 1)]);
    dyn_body(&mut f, 4, "Pinned", 3., &[link_at("dynamic", 62, 1)]);
    f.item("scene", "", 20, &[float_channel(channel_index("fps"), 30.)]);
    f.item(
        "solver",
        "Dynamics",
        50,
        &[float_channel(channel_index("physicsRate"), 240.)],
    );
    f.item(
        "consHinge",
        "Hinge",
        60,
        &[
            float_channel(id("breakable"), 1.),
            float_channel(id("stressBreak"), 0.5),
            float_channel(id("motorEnable"), 1.),
            float_channel(id("motorTargetVelocity"), 2.),
            float_channel(id("motorMaxForce"), 0.01),
        ],
    );
    f.item(
        "consSlideHinge",
        "Slide Hinge",
        61,
        &[
            float_channel(id("limitLowerLinear"), 1.),
            float_channel(id("lowerLinearLimit"), -0.1),
            float_channel(id("limitUpperLinear"), 1.),
            float_channel(id("upperLinearLimit"), 0.3),
            float_channel(id("rotateLimit"), 0.),
        ],
    );
    f.item("consPin", "Pin", 62, &[]);
    f.item(
        "force.drag",
        "Drag Force",
        70,
        &[float_channel(channel_index("strength"), 2.)],
    );
    let c = import(&f.bytes()).unwrap_or_else(|e| panic!("{e}"));
    let by = |n: &str| c.scene.items.iter().find(|i| i.name == n).unwrap();
    let joint = |n: &str| match by(n).common.physics.as_deref() {
        Some(PhysicsData::Constraint(j)) => j.clone(),
        _ => panic!("{n} is not a constraint"),
    };
    // Breaks past an impulse per step, 0.5 N·s × 240 steps a second; the
    // motor's most is the same, 0.01 × 240 N·m, at Modo's rad/s.
    let h = joint("Hinge");
    assert_eq!(h.break_force, Some(120.));
    assert!(
        h.motor && h.motor_speed == 2. && (h.motor_force - 2.4).abs() < 1e-6,
        "{} {} {}",
        h.motor,
        h.motor_speed,
        h.motor_force
    );
    // Slides and turns about X; Modo's limits are of A against B.
    let s = joint("Slide Hinge");
    assert_eq!(s.kind, ConstraintType::Custom);
    assert_eq!(s.body_a, Some(by("Slide").id));
    let (slide, turn) = (&s.axes[0], &s.axes[3]);
    assert_eq!(slide.mode, AxisMode::Limited);
    assert!((slide.lower + 0.3).abs() < 1e-6 && (slide.upper - 0.1).abs() < 1e-6);
    assert_eq!(turn.mode, AxisMode::Free);
    assert!(
        s.axes[1..3]
            .iter()
            .chain(&s.axes[4..])
            .all(|a| a.mode == AxisMode::Locked)
    );
    assert_eq!(joint("Pin").kind, ConstraintType::Fixed);
    // Drag slows every body alike at strength × 30 / 240 per second and
    // leaves their spin.
    let d = by("Drag Force").physics_force().unwrap();
    assert_eq!(d.kind, ForceType::Drag);
    assert!(d.per_mass && (d.strength - 0.25).abs() < 1e-9 && d.spin_drag == 0.);
    let summary = c.report.summary();
    assert!(
        summary.contains("3 constraints and 1 forces imported"),
        "{summary}"
    );
}

#[test]
fn a_modo_radial_falloff_comes_in_as_a_smooth_sphere_where_it_maps() {
    use operandi_core::physics_forces::{FalloffCurve, FalloffKind};
    let names: Vec<&str> = dyn_names()
        .into_iter()
        .chain(["radius.X", "radius.Y", "radius.Z", "decayMode", "invert"])
        .collect();
    let id = |n: &str| names.iter().position(|x| *x == n).unwrap() as u32;
    let mut f = File::new(&["Default"], &names);
    dyn_body(&mut f, 1, "Box", 1., &[]);
    f.item("scene", "", 20, &[float_channel(channel_index("fps"), 30.)]);
    f.item(
        "solver",
        "Dynamics",
        50,
        &[float_channel(channel_index("physicsRate"), 120.)],
    );
    f.item(
        "force.linear",
        "Lifted",
        70,
        &[float_channel(channel_index("strength"), 4.)],
    );
    f.item("force.linear", "Squashed", 71, &[]);
    f.item("force.radial", "Off Centre", 72, &[]);
    let radius = |r: [f64; 3]| {
        vec![
            float_channel(id("radius.X"), r[0]),
            float_channel(id("radius.Y"), r[1]),
            float_channel(id("radius.Z"), r[2]),
        ]
    };
    // Half strength, 2 m round, 3 m up: a Linear force's push doesn't
    // depend on where it is, so ours moves to the falloff.
    let mut half = radius([2.; 3]);
    half.extend([
        float_channel(channel_index("strength"), 0.5),
        link("forceFalloff", 70),
    ]);
    f.item("falloff.radial", "Half", 80, &half);
    transform(&mut f, 180, "translation", 80, 0, [0., 3., 0.], &[]);
    let mut flat = radius([1., 0.5, 1.]);
    flat.push(link("forceFalloff", 71));
    f.item("falloff.radial", "Flat", 81, &flat);
    let mut away = radius([1.; 3]);
    away.push(link("forceFalloff", 72));
    f.item("falloff.radial", "Away", 82, &away);
    transform(&mut f, 182, "translation", 82, 0, [1., 0., 0.], &[]);
    let c = import(&f.bytes()).unwrap_or_else(|e| panic!("{e}"));
    let by = |n: &str| c.scene.items.iter().find(|i| i.name == n);
    let lifted = by("Lifted").unwrap();
    let push = lifted.physics_force().unwrap();
    assert_eq!(
        (push.falloff, push.curve),
        (FalloffKind::Sphere, FalloffCurve::Smooth)
    );
    assert_eq!(push.falloff_size, [2.; 3]);
    // 4 × 30 / 120 N, times the falloff's half strength.
    assert!((push.strength - 0.5).abs() < 1e-9, "{}", push.strength);
    assert!((lifted.transform.translation.y - 3.).abs() < 1e-9);
    // A squashed falloff and a Radial force's falloff off its centre
    // don't map: those forces stay out, reported.
    assert!(by("Squashed").is_none() && by("Off Centre").is_none());
    let summary = c.report.summary();
    assert!(
        summary.contains("forces with a falloff that isn't round"),
        "{summary}"
    );
    assert!(
        summary.contains("forces with a falloff away from a Radial force's centre"),
        "{summary}"
    );
}

#[cfg(feature = "physics")]
#[test]
fn with_modo_s_cached_result_the_solver_comes_in_switched_off() {
    let mut f = dynamics_scene();
    let still = [glam::DMat4::from_translation(glam::DVec3::new(0., 2., 0.))];
    bake(&mut f, 2, "wposMatrix", 1. / 30., 30., &still);
    bake(
        &mut f,
        2,
        "wrotMatrix",
        1. / 30.,
        30.,
        &[glam::DMat4::IDENTITY],
    );
    let c = import(&f.bytes()).unwrap_or_else(|e| panic!("{e}"));
    let solver = c
        .scene
        .dynamics_solvers()
        .next()
        .unwrap()
        .dynamics_solver()
        .unwrap();
    assert!(!solver.enabled);
    assert!(c.report.summary().contains("the solver switched off"));
}
// --- actors and actions (spec actors-actions-2026-12-28, AF-01..08) ---------

/// A keyed record marked straight (AF-07).
const LINEAR_MARK: u16 = 0x200;
/// A record of a channel the action doesn't hold (AF-05).
const PLACEHOLDER: u16 = 0x20;

/// A driven action's own channel, named after PASS_NAMES (AF-06).
const STATE: u32 = PASS_NAMES.len() as u32;
/// Its driver.
const DRIVER: u32 = STATE + 1;

fn marked(mut record: ([u8; 4], Vec<u8>), mark: u16) -> ([u8; 4], Vec<u8>) {
    // The type word follows the one-word name index.
    let ty = u16::from_be_bytes([record.1[2], record.1[3]]) | mark;
    record.1[2..4].copy_from_slice(&ty.to_be_bytes());
    record
}

fn parent(layer: u32) -> ([u8; 4], Vec<u8>) {
    (*b"PRNT", layer.to_be_bytes().to_vec())
}

/// Numbers of the layers, as their headers give them.
const SCENE_LAYER: u32 = 1;
const WALK_LAYER: u32 = 7;
const IDLE_LAYER: u32 = 8;

/// LocA (1), moved by translation 10, in the actor "Hero" (30) with the
/// actions Walk (51) and Idle (50). Its item record holds what Walk shows;
/// the setup value of pos.X is 1, and pos.Y has none. `walk` adds to Walk's
/// layer and `playing` is what the edit layer builds on.
fn actor_scene(walk: &[([u8; 4], Vec<u8>)], playing: &[u32]) -> File {
    actor_scene_keyed(walk, playing, &[])
}

/// [`actor_scene`] with `keys` in the scene layer.
fn actor_scene_keyed(
    walk: &[([u8; 4], Vec<u8>)],
    playing: &[u32],
    keys: &[([u8; 4], Vec<u8>)],
) -> File {
    let own = ["state", "Driver"];
    let names: Vec<&str> = PASS_NAMES.into_iter().chain(own).collect();
    actor_scene_named(&names, walk, playing, keys)
}

/// [`actor_scene_keyed`] in a file with the channel `names`.
fn actor_scene_named(
    names: &[&str],
    walk: &[([u8; 4], Vec<u8>)],
    playing: &[u32],
    keys: &[([u8; 4], Vec<u8>)],
) -> File {
    let mut f = File::new(&["Default"], names);
    f.item("locator", "LocA", 1, &[]);
    transform(&mut f, 10, "translation", 1, 0, [9., 0., 0.], &[]);
    group(
        &mut f,
        "Hero",
        30,
        "actor",
        &[
            link("itemGroups", 1),
            link_at("itemGroups", 51, 1),
            link_at("itemGroups", 50, 2),
        ],
    );
    f.item("scene", "Scene", 40, &[link("currentGroups", 30)]);
    f.item("actionclip", "Idle", 50, &[tag(b"ACPA", "Idle")]);
    f.item("actionclip", "Walk", 51, &[tag(b"ACPA", "Walk layer")]);
    envelope(&mut f, 1, &[(0., 2., 0.), (1., 4., 0.)]);
    envelope(&mut f, 2, &[(0., 3., 0.), (1., 6., 0.)]);
    f.action("setup", 2, &[owner(10), action_float(POS_X, 1.)]);
    f.action("scene", SCENE_LAYER, keys);
    let mut layer = vec![owner(10), keyed(POS_X, 1, 2.)];
    layer.extend(walk.iter().cloned());
    f.pass_action("Walk layer", WALK_LAYER, &layer);
    // pos.X is a channel the layer only lists (AF-05).
    let listed = marked(action_float(POS_X, 0.), PLACEHOLDER);
    let idle = [owner(10), listed, action_float(POS_Y, 5.)];
    f.pass_action("Idle", IDLE_LAYER, &idle);
    let edit: Vec<_> = playing.iter().map(|&p| parent(p)).collect();
    f.action("edit", 3, &edit);
    f
}

fn at(c: &lxo::Candidate, channel: &str) -> f64 {
    let item = c.scene.items.iter().find(|i| i.name == "LocA").unwrap().id;
    let key = operandi_core::animation::ChannelKey::new(item, channel);
    operandi_core::animation::read(&c.scene, &key).unwrap()
}

#[test]
fn actors_come_in_with_their_actions_and_the_one_that_plays() {
    use operandi_core::actors::Held;
    let still = [marked(action_float(POS_Y, 3.), PLACEHOLDER)];
    let c = import(&actor_scene(&still, &[WALK_LAYER, SCENE_LAYER]).bytes()).unwrap();
    let actors = &c.scene.animation.actors;
    let hero = &actors.list[0];
    let item = c.scene.items.iter().find(|i| i.name == "LocA").unwrap().id;
    assert_eq!((hero.name.as_str(), actors.list.len()), ("Hero", 1));
    assert_eq!(actors.current, Some(hero.id));
    assert_eq!(Vec::from_iter(&hero.items), [&item]);
    let names: Vec<&str> = hero.actions.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["Walk", "Idle"], "in link order");
    let (walk, idle) = (&hero.actions[0], &hero.actions[1]);
    assert_eq!(hero.active, Some(walk.id));
    let held = |a: &operandi_core::actors::Action| -> Vec<String> {
        a.values.keys().map(|k| k.channel.clone()).collect()
    };
    assert_eq!(held(walk), ["pos.X"], "a placeholder is left out");
    assert_eq!(held(idle), ["pos.Y"]);
    assert!(matches!(idle.values.values().next(), Some(Held::Plain(v)) if *v == 5.));
    // Walk plays; without it the setup value shows, not what the item
    // record held.
    assert_eq!((at(&c, "pos.X"), at(&c, "pos.Y")), (2., 0.));
    let (hero, idle) = (hero.id, idle.id);
    let mut e = operandi_core::Editor {
        scene: c.scene.clone(),
        ..Default::default()
    };
    let mut shown = |action| {
        e.activate_action(hero, action).unwrap();
        let read = |channel: &str| {
            let key = operandi_core::animation::ChannelKey::new(item, channel);
            operandi_core::animation::read(&e.scene, &key).unwrap()
        };
        (read("pos.X"), read("pos.Y"))
    };
    assert_eq!(shown(None), (1., 0.));
    assert_eq!(shown(Some(idle)), (1., 5.));
    assert!(
        c.report
            .notes
            .contains(&"1 actors imported with 2 actions".to_owned()),
        "{:?}",
        c.report.notes
    );
    assert!(!c.report.omissions.keys().any(|k| k.contains("action")));
}

#[test]
fn an_actor_with_no_action_playing_shows_the_scene() {
    let c = import(&actor_scene(&[], &[SCENE_LAYER, WALK_LAYER]).bytes()).unwrap();
    assert_eq!(c.scene.animation.actors.list[0].active, None);
    assert_eq!(at(&c, "pos.X"), 1.);
}

/// AF-07: one mark on every keyed channel is the action's Interpolation,
/// over untouched keys; different marks go into the keys.
#[test]
fn straight_actions_come_in_straight() {
    use operandi_core::anim_curve::PlayAs;
    let walk = |second| {
        let mut f = actor_scene(&[], &[SCENE_LAYER]);
        let layer = [
            owner(10),
            marked(keyed(POS_X, 1, 2.), LINEAR_MARK),
            marked(keyed(POS_Y, 2, 3.), second),
        ];
        f.pass_action("Both", 9, &layer);
        f.item(
            "actionclip",
            "Both",
            52,
            &[tag(b"ACPA", "Both"), link("itemGroups", 30)],
        );
        let c = import(&f.bytes()).unwrap();
        let hero = c.scene.animation.actors.list[0].clone();
        hero.actions.into_iter().find(|a| a.name == "Both").unwrap()
    };
    let (same, mixed) = (walk(LINEAR_MARK), walk(0));
    assert_eq!(same.interpolation, PlayAs::Linear);
    assert_eq!(mixed.interpolation, PlayAs::Curve);
    let slopes = |a: &operandi_core::actors::Action| -> Vec<_> {
        let curves = a.values.values().map(|h| h.curve().unwrap());
        curves.map(|c| c.keys[0].slope_out).collect()
    };
    let (kept, baked) = (slopes(&same), slopes(&mixed));
    assert_eq!(kept[0], kept[1], "the keys stay as the file has them");
    assert_ne!(
        baked[0], baked[1],
        "only the marked channel is made straight"
    );
}

/// AF-02, AF-11: a pose comes in with its values, and its layer isn't taken
/// for the setup layer. AF-08: what isn't built yet is counted.
#[test]
fn poses_come_in() {
    let mut f = actor_scene(&[], &[WALK_LAYER, SCENE_LAYER]);
    let more = [1, 60, 61].map(|id| link("itemGroups", id));
    group(&mut f, "More", 31, "actor", &more);
    f.item("actionpose", "Wave", 60, &[tag(b"ACPA", "Wave")]);
    let mut d = Vec::new();
    text(&mut d, "Wave");
    text(&mut d, "setup");
    u32(&mut d, 9);
    for (id, body) in [owner(10), action_float(POS_X, 77.)] {
        d.extend_from_slice(&id);
        u16(&mut d, body.len() as u16);
        d.extend_from_slice(&body);
    }
    f.chunk(b"ACTN", &d);
    f.item("actionclip", "No layer", 61, &[]);
    let c = import(&f.bytes()).unwrap();
    let left = |what: &str| c.report.omissions.get(what).copied();
    assert_eq!(
        left("actions and poses with no stored values (imported empty)"),
        Some(1)
    );
    let more = &c.scene.animation.actors.list[1];
    let pose = &more.poses[0];
    assert_eq!(
        (pose.name.as_str(), more.active_pose),
        ("Wave", Some(pose.id))
    );
    let stored = pose.values.iter().map(|(k, v)| (k.channel.as_str(), *v));
    assert_eq!(Vec::from_iter(stored), [("pos.X", 77.)]);
    let mut e = operandi_core::Editor {
        scene: c.scene.clone(),
        ..Default::default()
    };
    let hero = e.scene.animation.actors.list[0].id;
    e.activate_action(hero, None).unwrap();
    let scene = lxo::Candidate {
        scene: e.scene.clone(),
        ..c
    };
    assert_eq!(at(&scene, "pos.X"), 1.);
}

/// AF-06: a driven action comes in with its driver's keys, and plays.
#[test]
fn driven_actions_come_in_with_their_drivers() {
    const NOD: u32 = 62;
    const DRIVER_KEYS: u32 = 9;
    const ON: f64 = 1.;
    const ALL_OFF: f64 = 2.;
    let scene = |state: f64| {
        let keys = [owner(NOD), keyed(DRIVER, DRIVER_KEYS, 0.)];
        let mut f = actor_scene_keyed(&[], &[SCENE_LAYER], &keys);
        envelope(&mut f, DRIVER_KEYS, &[(0., 0., 0.), (1., 1., 0.)]);
        let more = [1, NOD].map(|id| link("itemGroups", id));
        group(&mut f, "More", 31, "actor", &more);
        let mut driver = Vec::new();
        text(&mut driver, "Driver");
        text(&mut driver, "percent");
        let clip = [
            tag(b"ACPA", "Walk layer"),
            (*b"UCHN", driver),
            float_channel(STATE, state),
            float_channel(DRIVER, 0.),
        ];
        f.item("actionclip", "Nod", NOD, &clip);
        import(&f.bytes()).unwrap()
    };
    let driving = |c: &lxo::Candidate| {
        let more = &c.scene.animation.actors.list[1];
        let nod = &more.actions[0];
        (nod.driven.as_ref().map(|d| d.off), more.driving_off)
    };
    let mut on = scene(ON);
    assert_eq!(driving(&on), (Some(false), false));
    let nod = on.scene.animation.actors.list[1].actions[0].id;
    let key = operandi_core::animation::ChannelKey::new(nod, "Driver");
    assert_eq!(on.scene.animation.channels[&key].curve.keys.len(), 2);
    assert!(on.scene.animation.rig.user_channel(nod, "Driver").is_some());
    let end = operandi_core::time_tick::Tick::from_seconds(1.);
    on.scene = operandi_core::animation::evaluate_at(&on.scene, end).into_owned();
    assert_eq!(at(&on, "pos.X"), 4., "the end of the action's keys");
    assert_eq!(driving(&scene(0.)), (Some(true), false));
    assert_eq!(driving(&scene(ON + ALL_OFF)), (Some(false), true));
    assert!(!on.report.omissions.keys().any(|k| k.contains("driven")));
}

/// AF-12, AF-13: an actor's onion skinning comes in, with the markers of
/// the actor and its actions.
#[test]
fn onion_skinning_and_its_markers_come_in() {
    use operandi_core::anim::actors::onion::{OnionSkin, SkinItems, SkinMode};
    const CLIP: u32 = 62;
    let words = |name: &str, value: &str| {
        let mut d = Vec::new();
        text(&mut d, name);
        text(&mut d, value);
        (*b"CHNS", d)
    };
    // Two times, then what isn't worked out.
    let marker = |start: f64, end: f64| {
        let mut d = Vec::new();
        f32(&mut d, start);
        f32(&mut d, end);
        u32(&mut d, 7);
        (*b"TMRK", d)
    };
    let own = [
        "state",
        "Driver",
        "oskEnable",
        "oskPre",
        "oskStep",
        "oskAlpha",
        "oskDesatStep",
        "oskLazyUpdate",
    ];
    let names: Vec<&str> = PASS_NAMES.into_iter().chain(own).collect();
    let at = |name: &str| names.iter().position(|n| *n == name).unwrap() as u32;
    let mut f = actor_scene_named(&names, &[], &[SCENE_LAYER], &[]);
    let mut color = Vec::new();
    text(&mut color, "oskColorPre");
    u16(&mut color, 2);
    u16(&mut color, 3);
    for (c, x) in [("R", 1.), ("G", 0.25), ("B", 0.)] {
        text(&mut color, c);
        f32(&mut color, x);
    }
    let more = [
        link("itemGroups", 1),
        link("itemGroups", CLIP),
        words("oskMode", "markers"),
        words("oskModeMeshes", "sel"),
        words("oskModeLocators", "all"),
        (*b"CHNV", color),
        float_channel(at("oskEnable"), 0.),
        float_channel(at("oskPre"), 3.),
        float_channel(at("oskStep"), 2.),
        float_channel(at("oskAlpha"), 0.5),
        float_channel(at("oskLazyUpdate"), 0.),
        marker(0.5, 0.5),
    ];
    group(&mut f, "More", 31, "actor", &more);
    let clip = [tag(b"ACPA", "Walk layer"), marker(1., 1.5)];
    f.item("actionclip", "Nod", CLIP, &clip);
    let scene = import(&f.bytes()).unwrap().scene;
    let [hero, more] = &scene.animation.actors.list[..] else {
        panic!("two actors");
    };
    assert_eq!(hero.onion, None);
    let expected = OnionSkin {
        enabled: false,
        mode: SkinMode::Markers,
        before: 3,
        frame_step: 2,
        color_before: [1., 0.25, 0.],
        alpha: 0.5,
        meshes: SkinItems::Selected,
        locators: SkinItems::All,
        lazy: false,
        ..Default::default()
    };
    assert_eq!(more.onion, Some(expected));
    let markers = scene.animation.markers.iter();
    let read = markers.map(|m| (m.owner, m.time.seconds(), m.length.seconds()));
    let action = more.actions[0].id;
    assert_eq!(
        Vec::from_iter(read),
        [(Some(more.id), 0.5, 0.), (Some(action), 1., 0.5)]
    );
}

fn numbers(id: &[u8; 4], list: &[u32]) -> ([u8; 4], Vec<u8>) {
    let bytes = list.iter().flat_map(|n| n.to_be_bytes()).collect();
    (*id, bytes)
}

/// AF-04: layers come in the lowest first with their switches, values and
/// mask, and play over the action.
#[test]
fn action_layers_come_in_over_their_action() {
    use operandi_core::anim::curve_mix::LayerKind;
    const TOP: u32 = 0;
    const LOW: u32 = 2;
    const MASK: u32 = 3;
    const MISSING: u32 = 77;
    let build = |on: u32, flags: u32| {
        let walk = [numbers(b"ACTL", &[on, 3, TOP, LOW, MISSING])];
        let mut f = actor_scene(&walk, &[WALK_LAYER, SCENE_LAYER]);
        let low = [
            numbers(b"ALYR", &[WALK_LAYER, 1, 0, 0, 0]),
            owner(10),
            keyed(POS_X, 2, 3.),
        ];
        f.pass_action("Limp", LOW, &low);
        // Placeholder records: in a mask they are what is masked.
        let masked = marked(action_float(POS_Y, 0.), PLACEHOLDER);
        f.pass_action("OverrideMask", MASK, &[owner(10), masked]);
        let top = numbers(b"ALYR", &[WALK_LAYER, flags, 1, 1, MASK]);
        f.pass_action("Arms", TOP, &[top]);
        import(&f.bytes()).unwrap()
    };
    let c = build(1, 1 + 2 + 4);
    let walk = &c.scene.animation.actors.list[0].actions[0];
    let seen = |i: usize| {
        let l = &walk.layers[i];
        (l.name.as_str(), l.kind, l.muted, l.locked)
    };
    assert_eq!(seen(0), ("Limp", LayerKind::Additive, false, false));
    assert_eq!(seen(1), ("Arms", LayerKind::Override, false, true));
    assert_eq!(walk.active_layer, Some(walk.layers[1].id));
    assert!(!walk.layers_off && walk.solo.is_none());
    let mask = walk.layers[1].mask.as_ref().unwrap();
    let channels: Vec<&str> = mask.channels.iter().map(|k| k.channel.as_str()).collect();
    assert_eq!(channels, ["pos.Y"]);
    // 2 from the action, 3 more from Limp; Arms leaves pos.X alone.
    assert_eq!(at(&c, "pos.X"), 5.);
    let missing = c.report.omissions.get("action layers not in the file");
    assert_eq!(missing, Some(&1));
    // Off, muted or beside a soloed layer.
    assert_eq!(at(&build(0, 1), "pos.X"), 2.);
    let soloed = build(1, 1 + 16);
    assert_eq!(at(&soloed, "pos.X"), 2.);
    let muted = build(1, 1 + 8);
    assert!(muted.scene.animation.actors.list[0].actions[0].layers[1].muted);
}
