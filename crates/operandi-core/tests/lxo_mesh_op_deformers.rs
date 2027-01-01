//! Bend and Push between Mesh Operations in LXO scenes, Merge Meshes' Mesh
//! Layer and groups, Slice's Axis, and files without the list's order
//! (`lxo/mesh_op_deformer_import.rs`, `lxo/mesh_stack_import.rs`, spec
//! lxo-mesh-operations LMO-02b, 20, 21, 37, 80). The scenes were measured
//! in the reference.
use super::lxo_mesh_op_selections::{editor, finished};
use super::lxo_mesh_operations::{id, on_box, open, points_match, steps};
use super::lxo_textures::Set::{N, T};
use super::lxo_textures::{File, left_out, text};
use operandi_core::animation::ChannelKey;
use operandi_core::merge_sources::MeshLayer;
use operandi_core::meshop_effector::effector_of;
use operandi_core::meshop_effector_settings::read_setting;
use operandi_core::{Editor, persistence};
use serde_json::json;

fn reopened(editor: &Editor) -> Editor {
    let saved = persistence::encode(&editor.scene).unwrap();
    Editor {
        scene: persistence::decode(&saved).unwrap(),
        ..Default::default()
    }
}

/// A Bend with both its switches, a Push, a Slice along Z and a Merge of
/// two meshes end with the reference's points.
#[test]
fn finished_points_match_the_measured_ones() {
    points_match(include_str!("fixtures/lxo-mesh-operations/finished.json"));
}

/// The bend's settings and place are on its effector item; both switches
/// come in, each where it belongs (LMO-21); all of it is saved.
#[test]
fn a_bend_is_two_items() {
    let mut f = File::with_paint();
    f.item("mesh", "Box", 10, &[], &[]);
    let off = [("enable", N(0.))];
    f.item("genInfluence", "", 20, &[("deformers", 10, 0)], &off);
    let settings = [
        ("bendAngle", N(0.5)),
        ("bendAxis", N(2.)),
        ("length", N(3.)),
        ("enable", N(0.)),
    ];
    f.item(
        "deform.bend",
        "Curl",
        21,
        &[("deformers", 20, 0)],
        &settings,
    );
    f.item(
        "translation",
        "",
        22,
        &[("xfrmCore", 21, 0)],
        &[("pos.Y", N(4.))],
    );
    let c = f.import();
    assert_eq!(left_out(&c, "deformers"), 0, "{:?}", c.report.omissions);
    assert_eq!(left_out(&c, "influences"), 0, "{:?}", c.report.omissions);
    let editor = reopened(&editor(c));
    let [step] = steps(&editor.scene, "Box") else {
        panic!()
    };
    assert_eq!(step.name.as_deref(), Some("Curl"));
    assert!(!step.enabled);
    let effector = effector_of(&step.kind).unwrap();
    assert_eq!(effector, id(&editor.scene, "Curl"));
    let setting = |key| read_setting(&editor.scene, effector, key).unwrap();
    assert_eq!(setting("angle"), 0.5);
    assert_eq!(setting("length"), 3.);
    assert_eq!(setting("axis"), 2.);
    assert_eq!(setting("enable"), 0.);
    let place = &editor.scene.item(effector).unwrap().transform;
    assert_eq!(place.translation.y, 4.);
}

/// What wasn't measured comes in switched off and is named.
#[test]
fn deformers_that_are_not_measured_are_off() {
    let file = |influence: &[_], more: Option<(&str, u32)>| {
        let mut f = File::with_paint();
        f.item("mesh", "Box", 10, &[], &[]);
        f.item("genInfluence", "", 20, &[("deformers", 10, 0)], influence);
        f.item("deform.bend", "Bend", 21, &[("deformers", 20, 0)], &[]);
        if let Some((kind, on)) = more {
            f.item(kind, "More", 22, &[("deformers", on, 1)], &[]);
        }
        let c = f.import();
        let listed = left_out(&c, "deformers");
        (steps(&c.scene, "Box")[0].enabled, listed)
    };
    assert_eq!(file(&[], None), (true, 0));
    assert_eq!(file(&[("type", T("mapWeight"))], None), (false, 1));
    assert_eq!(file(&[], Some(("falloff.linear", 21))), (false, 1));
    // The second bend itself is listed too.
    assert_eq!(file(&[], Some(("deform.bend", 20))), (false, 2));
}

/// Keys on a Push and a Bend go to the step and to the effector.
#[test]
fn keys_on_deformers() {
    // (keys on the item here, on the effector) for one keyed channel.
    let keyed = |item: u32, channel: &str, there: &str| {
        let mut f = File::with_paint();
        f.item("mesh", "Box", 10, &[], &[]);
        f.item("genInfluence", "", 20, &[("deformers", 10, 0)], &[]);
        f.item("deform.bend", "Bend", 21, &[("deformers", 20, 0)], &[]);
        f.item("deform.push", "Push", 22, &[("deformers", 10, 1)], &[]);
        f.item("translation", "", 23, &[("xfrmCore", 21, 0)], &[]);
        f.envelope(1, &[(0., 1.), (1., 3.)]);
        let mut record = f.channel(channel).to_be_bytes().to_vec();
        record.extend(0x12u16.to_be_bytes());
        record.extend(1u16.to_be_bytes());
        record.extend(1f32.to_be_bytes());
        f.action("scene", 81, item, &[(*b"CHAN", record)]);
        let c = f.import();
        let ops = steps(&c.scene, "Box");
        let find = |name: &str| {
            ops.iter()
                .find(|o| o.name.as_deref() == Some(name))
                .unwrap()
        };
        let push = find("Push").id;
        let there = there.replace("op", &format!("op{push}"));
        let on = [
            id(&c.scene, "Box"),
            effector_of(&find("Bend").kind).unwrap(),
        ];
        on.map(|item| {
            let key = ChannelKey::new(item, &there);
            let channel = c.scene.animation.channels.get(&key);
            channel.map_or(0, |channel| channel.curve.keys.len())
        })
    };
    assert_eq!(keyed(21, "bendAngle", "effector.angle"), [0, 2]);
    assert_eq!(keyed(22, "distance", "op.distance"), [2, 0]);
    assert_eq!(keyed(23, "pos.X", "pos.X"), [0, 2]);
}

/// A Normalizing Folder switches its deformers off (LMO-37); that it would
/// average two of them is listed.
#[test]
fn deformers_in_a_normalizing_folder() {
    let c = open("u6d-normalizing-push.lxo");
    assert_eq!(left_out(&c, "their deformers add up"), 1);
    assert!(steps(&c.scene, "Box").iter().all(|o| o.enabled));
    let c = open("u6d-normalizing-push-off.lxo");
    let on: Vec<bool> = steps(&c.scene, "Box").iter().map(|o| o.enabled).collect();
    assert_eq!(on, [true, false, false]);
}

/// The Mesh Layer names a step by the file's identifier (LMO-09, MMS-42):
/// T takes A's mesh up to its first cube, 37 points and not 42, also after
/// save and reopen.
#[test]
fn a_mesh_layer_stops_at_its_step() {
    let c = open("stack-three-ops.lxo");
    let first = steps(&c.scene, "A")[1].id;
    let layer = MeshLayer::Step {
        item: id(&c.scene, "A"),
        op: first,
    };
    let merge = &steps(&c.scene, "T")[0];
    assert_eq!(merge.kind.values()["filterIdent"], json!(layer.text()));
    let editor = editor(c);
    assert_eq!(finished(&editor, "T").0.len(), 37);
    assert_eq!(finished(&reopened(&editor), "T").0.len(), 37);
    // A name nothing has is the finished mesh (MMS-43).
    let c = on_box("pmodel.meshmerge", &[("filterIdent", T("gone012"))]).import();
    let step = &steps(&c.scene, "Box")[0];
    assert_eq!(step.kind.values()["filterIdent"], json!("none"));
}

/// A group as a source adds its meshes in their order, only with Merge
/// Hierarchy on (MMS-11, MMS-20).
#[test]
fn a_group_is_a_source() {
    let file = |hierarchy: bool| {
        let mut f = File::with_paint();
        f.item("mesh", "Box", 10, &[], &[]);
        let mut tag = b"mmHY".to_vec();
        text(&mut tag, "1");
        let tags = [(*b"ITAG", tag)];
        let tags = if hierarchy { &tags[..] } else { &[] };
        let links = [("deformers", 10, 0)];
        f.item_with("pmodel.meshmerge", "Merge", 20, &links, &[], tags);
        f.item("mesh", "One", 11, &[], &[]);
        f.item("mesh", "Two", 12, &[], &[]);
        let members = [
            ("itemGroups", 12, 0),
            ("itemGroups", 11, 1),
            ("pmodel.meshmerge.graph", 20, 0),
        ];
        f.item("group", "Parts", 13, &members, &[]);
        let c = f.import();
        assert_eq!(left_out(&c, "source group"), 1);
        let sources = steps(&c.scene, "Box")[0].kind.values()["sources"].clone();
        (sources, ["Two", "One"].map(|name| id(&c.scene, name)))
    };
    let (sources, members) = file(true);
    assert_eq!(sources, json!(members));
    assert_eq!(file(false).0, json!([]));
}

/// Without rows the steps run in the order they were made, and the report
/// says so; with rows, the rows count (LMO-02, LMO-02b).
#[test]
fn a_file_without_the_order() {
    #[rustfmt::skip]
    let measured = [
        ("y-no-row", 12, 10, 0),
        ("y2-two", 12, 20, 0),
        ("y2-three", 24, 40, 0),
        ("y2-extra-two-no-link", 12, 20, 1),
    ];
    for (name, points, polygons, listed) in measured {
        let c = open(&format!("{name}.lxo"));
        assert_eq!(left_out(&c, "the order of a mesh's"), listed, "{name}");
        let e = editor(c);
        let on = e.scene.items.iter().find(|i| i.mesh_stack.is_some());
        let (p, f) = finished(&e, &on.unwrap().name);
        assert_eq!((p.len(), f.len()), (points, polygons), "{name}");
    }
    // Bevel's `deformers` number is the lower one, its row the higher place.
    let c = open("y2-two-swapped.lxo");
    let names = steps(&c.scene, "Box").iter().map(|o| o.kind.type_id());
    let order = ["pmodel.triangulate.item", "poly.bevel.item"];
    assert_eq!(names.collect::<Vec<_>>(), order);
}

/// Slice cuts along its Axis: its Vector here (LMO scene p4-slice).
#[test]
fn a_slice_follows_its_axis() {
    let vector = |settings: &[_]| {
        let c = on_box("poly.knife.item", settings).import();
        assert_eq!(left_out(&c, "Slice"), 0, "{:?}", c.report.omissions);
        let values = steps(&c.scene, "Box")[0].kind.values();
        ["vectorX", "vectorY", "vectorZ"].map(|key| values[key].as_f64().unwrap())
    };
    let own = [("vectorX", N(1.)), ("vectorY", N(2.)), ("vectorZ", N(3.))];
    let with = |word| [&own[..], &[("axis", T(word))]].concat();
    assert_eq!(vector(&with("z")), [0., 0., 1.]);
    assert_eq!(vector(&with("x")), [1., 0., 0.]);
    assert_eq!(vector(&with("custom")), [1., 2., 3.]);
}
