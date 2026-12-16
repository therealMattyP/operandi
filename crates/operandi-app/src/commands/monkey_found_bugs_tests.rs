//! Bugs the monkey sessions found (Windows test run of 2026-12-15,
//! upstream main `998d4d098`, seeds 1053, 1984, 2661, 2838), cut down by
//! `monkey_replay_tests.rs` to steps no single step can be removed from.
//! Both were fixed in #1517 and #1518; these keep the monkey's own steps
//! passing. Equal bytes alone don't prove much (a command that did nothing
//! saves the same too), so each case first checks that its setup and its
//! command really took effect.
use crate::command_contract_tests::Setup;
use operandi_core::persistence;

/// The scene saves and reopens to the same bytes.
fn saves_and_reopens_the_same(a: &crate::Operandi, after: &str) {
    let bytes = persistence::encode(&a.editor.scene)
        .unwrap_or_else(|e| panic!("after {after}: can't save: {e}"));
    let reopened = persistence::decode(&bytes).expect("reopens");
    let again = persistence::encode(&reopened).expect("the reopened scene saves");
    assert!(
        again == bytes,
        "after {after}: saves and reopens differently"
    );
}

/// Points and polygons of the active mesh.
fn counts(a: &crate::Operandi) -> (usize, usize) {
    let mesh = &a.editor.scene.active().expect("an active item").mesh;
    (mesh.vertices.len(), mesh.faces.len())
}

/// Monkey seeds 2661 and 2838 (#1517): a script command that replaces a
/// mesh wholesale (Set Mesh Data with polygons, Set Point Cloud) left the
/// item's locked and hidden sets numbering the old elements, so the scene
/// could not be saved.
#[test]
fn replacing_a_mesh_by_script_leaves_no_lock_or_hide_on_missing_elements() {
    let mesh_data = "operandi.mesh.setData points:[[0,0,0],[1,0,0],[0,1,0]] polygons:[[0,1,2]]";
    let cloud = "operandi.cloud.set points:[[0,0,0],[1,0,0]] rotations:[[0,0,0],[0,1.5708,0]] scales:[1,0.5]";
    // (setup, guard, replacement, points and polygons after it)
    let cases = [
        (Setup::Points, "lock.unsel", mesh_data, (3, 1)),
        (Setup::Polygons, "lock.invert", cloud, (2, 0)),
        (Setup::Polygons, "hide.unsel", mesh_data, (3, 1)),
    ];
    for (setup, protect, replace, after) in cases {
        let mut a = setup.app();
        let start = counts(&a);
        a.execute(protect);
        let guarded = &a.editor.scene.active().expect("the box").elements;
        assert!(
            !guarded.is_empty(),
            "{setup:?}: {protect} should lock or hide something first"
        );
        a.execute(replace);
        assert_ne!(
            counts(&a),
            start,
            "{setup:?}: {replace} should replace the mesh"
        );
        if replace == mesh_data {
            assert_eq!(counts(&a), after, "{setup:?}: {replace}");
        }
        for item in &a.editor.scene.items {
            item.elements.validate(&item.mesh).unwrap_or_else(|e| {
                panic!("{setup:?}, {protect} then {replace}: {:?}: {e}", item.name)
            });
        }
        saves_and_reopens_the_same(&a, replace);
    }
}

/// Monkey seeds 1053 and 1984 (#1518): an item with a keyed channel, then
/// a character rig command whose rig is in its Setup context. Setup mode
/// itself isn't saved; since 151467cb1 the file holds the items in the
/// pose the scene reopens in, so saving, reopening and saving again give
/// the same bytes.
#[test]
fn a_scene_saved_in_rig_setup_reopens_the_same() {
    let cases = [
        (
            Setup::Points,
            [
                "operandi.key.add channel:1:pos.Y frame:6 value:1",
                "operandi.acs.rigAdd height:1.8",
                "operandi.acs.guideMirror from:left",
            ],
        ),
        (
            Setup::Nothing,
            [
                "operandi.acs.rigAdd height:1.8",
                "operandi.key.add channel:1:pos.Y frame:6 value:1",
                "operandi.acs.eyelids",
            ],
        ),
    ];
    for (setup, steps) in cases {
        let mut a = setup.app();
        for (n, step) in steps.into_iter().enumerate() {
            let history = a.editor.history.undo.len();
            a.execute(step);
            // The key and the rig must really be made. The last step may
            // change nothing (mirroring already-symmetric guides); the
            // monkey's failure was the save after it.
            assert!(
                n == 2 || a.editor.history.undo.len() > history,
                "{setup:?}: {step} should take effect (an undo step)"
            );
            saves_and_reopens_the_same(&a, step);
        }
        assert!(
            !a.editor.scene.animation.rig.characters.is_empty(),
            "{setup:?}: the rig was added"
        );
    }
}
