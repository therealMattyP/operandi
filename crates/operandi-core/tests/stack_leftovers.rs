//! A deleted Mesh Stack step takes what names its values with it: keys,
//! rig links, modifier wires, locks and ports. A mesh's next step after its
//! last one is deleted gets the same id, and must start clean.
use operandi_core::animation::ChannelKey;
use operandi_core::rigging::rig_node_maps::NodeMap;
use operandi_core::*;

const CUBE: &str = "prim.cube.item";
const VALUE: &str = "bulge";

fn ok(e: &mut Editor, text: &str) {
    command_line::run_line(e, text)
        .expect("headless")
        .unwrap_or_else(|err| panic!("{text}: {err}"));
}

fn add_cube(e: &mut Editor, mesh: u64) -> u64 {
    e.dispatch(Command::SelectItem(Some(mesh))).unwrap();
    e.dispatch(Command::MeshOpCreate(CUBE.into())).unwrap();
    let stack = e.scene.item(mesh).unwrap().mesh_stack.as_ref().unwrap();
    stack.ops.last().unwrap().id
}

/// A mesh with one Cube step whose Bulge a locator drives, and is mapped,
/// locked, hauled and keyed.
fn setup() -> (Editor, u64, u64, u64) {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    let mesh = e.scene.items[0].id;
    let locator = e.scene.add_locator().unwrap();
    let op = add_cube(&mut e, mesh);
    let channel = format!("op{op}.{VALUE}");
    ok(
        &mut e,
        &format!("operandi.key.set channels:{mesh}:{channel}"),
    );
    ok(
        &mut e,
        &format!("operandi.rig.linkAdd driven:{mesh}:{channel} driver:{locator}:pos.X"),
    );
    let key = ChannelKey::new(mesh, &channel);
    e.scene.animation.locked.insert(key.clone());
    e.scene.animation.rig.node_maps.push(NodeMap {
        item: mesh,
        inputs: vec![channel, "pos.X".into()],
        outputs: Vec::new(),
    });
    (e, mesh, op, locator)
}

fn read(scene: &Scene, mesh: u64, op: u64) -> f64 {
    let key = ChannelKey::new(mesh, &format!("op{op}.{VALUE}"));
    animation::read(scene, &key).unwrap()
}

fn assert_clean(e: &Editor, mesh: u64) {
    let a = &e.scene.animation;
    assert!(a.rig.pieces.is_empty());
    assert!(a.channels.is_empty());
    assert!(a.locked.is_empty());
    // The mesh's own port stays.
    let map = a.rig.node_maps.iter().find(|m| m.item == mesh).unwrap();
    assert_eq!(map.inputs, ["pos.X"]);
}

#[test]
fn a_new_step_after_deleting_the_only_one_starts_clean() {
    let (mut e, mesh, op, locator) = setup();
    ok(&mut e, &format!("item.delete item:op:{mesh}:{op}"));
    assert_clean(&e, mesh);
    let new = add_cube(&mut e, mesh);
    assert_eq!(new, op, "the ids start again");
    e.scene.item_mut(locator).unwrap().transform.translation.x = 0.33;
    assert_eq!(read(&e.posed(), mesh, new), read(&e.scene, mesh, new));
}

#[test]
fn undo_brings_the_step_and_its_wire_back() {
    let (mut e, mesh, op, locator) = setup();
    ok(&mut e, &format!("item.delete item:op:{mesh}:{op}"));
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.animation.channels.len(), 1);
    e.scene.item_mut(locator).unwrap().transform.translation.x = 0.33;
    assert!((read(&e.posed(), mesh, op) - 0.33).abs() < 1e-9);
    e.dispatch(Command::Redo).unwrap();
    assert_clean(&e, mesh);
}

#[test]
fn other_steps_keep_theirs() {
    let (mut e, mesh, op, _) = setup();
    let second = add_cube(&mut e, mesh);
    ok(&mut e, &format!("item.delete item:op:{mesh}:{second}"));
    assert_eq!(e.scene.animation.rig.pieces.len(), 1);
    let kept = format!("op{op}.{VALUE}");
    let key = ChannelKey::new(mesh, &kept);
    assert!(e.scene.animation.channels.contains_key(&key));
    assert!(e.scene.animation.locked.contains(&key));
}

#[test]
fn a_link_out_of_a_deleted_step_goes_too() {
    let (mut e, mesh, op, locator) = setup();
    ok(
        &mut e,
        &format!("operandi.rig.linkAdd driven:{locator}:pos.Y driver:{mesh}:op{op}.{VALUE}"),
    );
    ok(&mut e, &format!("item.delete item:op:{mesh}:{op}"));
    assert_clean(&e, mesh);
}

#[test]
fn a_modifier_stays_and_loses_the_deleted_steps_input() {
    let (mut e, mesh, op, locator) = setup();
    let mut p = rig::Piece::new(e.scene.next_id, "mod.math", locator, Vec::new());
    e.scene.next_id += 1;
    p.names.insert("driven".into(), "pos.Z".into());
    p.names
        .insert("in.a".into(), format!("{mesh}:op{op}.{VALUE}"));
    p.names.insert("in.b".into(), format!("{locator}:pos.X"));
    e.scene.animation.rig.pieces.push(p);
    ok(&mut e, &format!("item.delete item:op:{mesh}:{op}"));
    let pieces = &e.scene.animation.rig.pieces;
    assert_eq!(pieces.len(), 1);
    assert!(!pieces[0].names.contains_key("in.a"));
    assert!(pieces[0].names.contains_key("in.b"));
    assert_eq!(pieces[0].names["driven"], "pos.Z");
}

#[test]
fn freezing_the_stack_takes_its_steps_wires() {
    let (mut e, mesh, _, _) = setup();
    e.dispatch(Command::SelectItem(Some(mesh))).unwrap();
    ok(&mut e, "mesh.freeze");
    assert!(e.scene.item(mesh).unwrap().mesh_stack.is_none());
    assert_clean(&e, mesh);
}

#[test]
fn a_leftover_from_an_older_file_doesnt_reach_a_new_step() {
    let (mut e, mesh, _, _) = setup();
    e.scene.item_mut(mesh).unwrap().mesh_stack = None;
    add_cube(&mut e, mesh);
    assert_clean(&e, mesh);
}
