//! EFX-01..04 (meshop_effector_settings.rs): every effector deformer keeps
//! its shaping settings and its own Enable on its effector item; its step
//! keeps only its Influence and the link. Settings given to the step by
//! name (older files, scripts) move onto the effector.
use crate::effector_items::{moved, opened, place};
use crate::mesh_stack_tools::{add, cube, effector_of, ok, with_base};
use operandi_core::mesh_stack_editor::OpRef;
use operandi_core::meshop_effector::EffectorEdit;
use operandi_core::*;
use serde_json::{Map, Value, json};

const BEND: &str = "deform.bend.item";
const TWIST: &str = "deform.twist.item";
const MAGNET: &str = "deform.magnet.item";
const MOVE: &str = "deform.transform.item";
const QUARTER: f64 = std::f64::consts::FRAC_PI_2;

fn step_values(e: &Editor, op: OpRef) -> Value {
    e.scene
        .item(op.item)
        .unwrap()
        .mesh_stack
        .as_ref()
        .unwrap()
        .ops
        .iter()
        .find(|o| o.id == op.op)
        .unwrap()
        .kind
        .values()
}
fn effector(e: &Editor, id: u64) -> &meshop_effector::Effector {
    e.scene
        .item(id)
        .unwrap()
        .common
        .effector
        .as_deref()
        .unwrap()
}
fn set(e: &mut Editor, fx: u64, changes: Value) {
    let changes: Map<String, Value> = changes.as_object().unwrap().clone();
    e.dispatch(Command::EditEffector {
        item: fx,
        edit: EffectorEdit::Set(changes),
    })
    .unwrap();
}

/// EFX-01/02: a Bend's Angle and Length, set by name on its step, end up
/// on its effector; the step keeps none of them.
#[test]
fn settings_live_on_the_effector_not_the_step() {
    let (mut e, id) = with_base(cube());
    let op = add(&mut e, id, BEND, json!({ "angle": QUARTER, "length": 0.5 }));
    let fx = effector_of(&e, op);
    let values = step_values(&e, op);
    for key in ["angle", "length", "axis", "effectorSettings"] {
        assert!(
            values.get(key).is_none(),
            "the step still has {key}: {values}"
        );
    }
    let own = effector(&e, fx);
    assert_eq!(own.kind, BEND);
    assert_eq!(own.settings["angle"], json!(QUARTER));
    assert_eq!(own.settings["length"], json!(0.5));
    assert_ne!(ok(&e, id), cube(), "the bend still bends");
}

/// EFX-03: editing the effector reshapes the mesh, as one undo step; a
/// value the type refuses is refused.
#[test]
fn editing_the_effector_reshapes_the_mesh_and_undoes() {
    for (type_id, key, value) in [
        (BEND, "angle", json!(QUARTER)),
        (TWIST, "twistPerUnit", json!(QUARTER)),
    ] {
        let (mut e, id) = with_base(cube());
        let op = add(&mut e, id, type_id, json!({}));
        let fx = effector_of(&e, op);
        assert_eq!(ok(&e, id), cube(), "{type_id}: a new one changes nothing");
        set(&mut e, fx, json!({ key: value }));
        assert_ne!(
            ok(&e, id),
            cube(),
            "{type_id}: {key} on the effector counts"
        );
        e.dispatch(Command::Undo).unwrap();
        assert_eq!(ok(&e, id), cube(), "{type_id}: undone");
    }
    let (mut e, id) = with_base(cube());
    let op = add(&mut e, id, BEND, json!({}));
    let fx = effector_of(&e, op);
    let refused = e.dispatch(Command::EditEffector {
        item: fx,
        edit: EffectorEdit::Set(json!({ "angle": "steep" }).as_object().unwrap().clone()),
    });
    assert!(refused.is_err(), "an Angle must be a number");
    let unknown = e.dispatch(Command::EditEffector {
        item: fx,
        edit: EffectorEdit::Set(json!({ "range": 1. }).as_object().unwrap().clone()),
    });
    assert!(unknown.is_err(), "a Bend has no Range");
}

/// EFX-03: the effector's own Enable off means nothing moves, with the
/// step's own Enable still on.
#[test]
fn the_effectors_own_enable_stops_it() {
    let (mut e, id) = with_base(cube());
    let op = add(&mut e, id, BEND, json!({ "angle": QUARTER }));
    let fx = effector_of(&e, op);
    let bent = ok(&e, id);
    set(&mut e, fx, json!({ "enable": false }));
    let off = e
        .mesh_stack
        .current(&e.scene, e.scene.item(id).unwrap())
        .unwrap();
    assert_eq!(*off.mesh, cube(), "with a note on its row");
    set(&mut e, fx, json!({ "enable": true }));
    assert_eq!(ok(&e, id), bent);
}

/// EFX-01, DVM-08: one effector's settings shape every mesh it drives.
#[test]
fn one_effector_shapes_every_mesh_it_drives() {
    let (mut e, a) = with_base(cube());
    let op = add(&mut e, a, TWIST, json!({}));
    let fx = effector_of(&e, op);
    e.scene.new_mesh().unwrap();
    let b = e.scene.items.last().unwrap().id;
    e.scene.item_mut(b).unwrap().mesh = cube().into();
    // The effector, then the mesh last (the mesh is the active one).
    e.dispatch(Command::SelectItem(Some(fx))).unwrap();
    e.dispatch(Command::ToggleItemSelection(b)).unwrap();
    e.dispatch(Command::MeshOpCreate(TWIST.into())).unwrap();
    let ops = &e.scene.item(b).unwrap().mesh_stack.as_ref().unwrap().ops;
    let op_b = OpRef {
        item: b,
        op: ops[0].id,
    };
    assert_eq!(effector_of(&e, op_b), fx, "the selected effector is linked");
    set(
        &mut e,
        fx,
        json!({ "twistPerUnit": QUARTER, "taperPerUnit": 0.2 }),
    );
    assert_eq!(ok(&e, a).vertices, ok(&e, b).vertices);
    assert_ne!(ok(&e, a), cube());
}

/// EFX-01: a file saved before the settings moved (version 136: settings
/// on the step, an effector item without them) opens with the settings on
/// the effector and the same shape; saved again it needs 141.
#[test]
fn an_older_effector_step_opens_with_its_settings_on_the_effector() {
    let (mut e, id) = with_base(cube());
    let op = add(&mut e, id, MAGNET, json!({ "range": 0.75 }));
    let fx = effector_of(&e, op);
    place(&mut e, fx, moved(glam::DVec3::Y * 0.4));
    let want = ok(&e, id);
    let mut doc: Value = serde_json::from_slice(&persistence::encode(&e.scene).unwrap()).unwrap();
    doc["version"] = 136.into();
    for item in doc["scene"]["items"].as_array_mut().unwrap() {
        if let Some(fxd) = item.get_mut("common").and_then(|c| c.get_mut("effector")) {
            let own = fxd.as_object_mut().unwrap();
            assert!(own.remove("kind").is_some());
            own.remove("settings");
        }
        if item["id"] == json!(id) {
            let step = &mut item["mesh_ops"]["ops"][0]["values"];
            step["range"] = json!(0.75);
            step["strength"] = json!(1.);
        }
    }
    let back = opened(&serde_json::to_vec(&doc).unwrap());
    assert_eq!(effector(&back, fx).kind, MAGNET);
    assert_eq!(effector(&back, fx).settings["range"], json!(0.75));
    assert!(step_values(&back, op).get("range").is_none());
    assert_eq!(ok(&back, id), want, "the same shape");
    let saved: Value = serde_json::from_slice(&persistence::encode(&back.scene).unwrap()).unwrap();
    assert_eq!(saved["version"], 141);
}

/// EFX-03: the effector's settings are its channels (`effector.angle`),
/// and a mesh's old op channel for one (`op<id>.angle`), as keys and
/// links made before this name it, reads and writes the effector's.
#[test]
fn settings_are_effector_channels_and_old_op_channels_still_reach_them() {
    let (mut e, id) = with_base(cube());
    let op = add(&mut e, id, BEND, json!({}));
    let fx = effector_of(&e, op);
    let names = meshop_channels::names(&e.scene, fx);
    for n in [
        "effector.enable",
        "effector.axis",
        "effector.angle",
        "effector.length",
    ] {
        assert!(names.iter().any(|x| x == n), "{n} in {names:?}");
    }
    assert!(
        !meshop_channels::names(&e.scene, id)
            .iter()
            .any(|n| n.ends_with(".angle")),
        "the mesh no longer lists the moved setting"
    );
    meshop_channels::write(&mut e.scene, id, &format!("op{}.angle", op.op), QUARTER)
        .unwrap()
        .unwrap();
    assert_eq!(effector(&e, fx).settings["angle"], json!(QUARTER));
    assert_eq!(
        meshop_channels::read(&e.scene, fx, "effector.angle"),
        Some(Some(QUARTER))
    );
    meshop_channels::write(&mut e.scene, fx, "effector.axis", 2.4)
        .unwrap()
        .unwrap();
    assert_eq!(
        effector(&e, fx).settings["axis"],
        json!(2),
        "a choice stays whole"
    );
    assert_eq!(
        meshop_channels::unit(&e.scene, fx, "effector.angle"),
        Some(meshop_channels::OpUnit::Angle)
    );
}

/// EFX-02: every effector step's form is its Influence only: no picker,
/// no shaping rows.
#[test]
fn effector_steps_show_no_shaping_rows() {
    use operandi_core::meshop_types::{FieldKind, op_def};
    for id in [BEND, TWIST, MAGNET, MOVE, "deform.rotate.item"] {
        let def = op_def(id).unwrap();
        let shown: Vec<_> = def
            .fields()
            .iter()
            .filter(|f| f.kind != FieldKind::Hidden)
            .map(|f| f.key.to_string())
            .collect();
        assert!(shown.is_empty(), "{id} shows {shown:?}");
    }
}
