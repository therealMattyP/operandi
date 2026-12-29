//! Picking Instancer copies on their own and moving them with the
//! transform tools (RP2-Q13, provisional). Acceptance criteria:
//!
//! 1. Picking copies selects their Instancer; Shift (add) toggles copies
//!    in the pick; picking is one undo step.
//! 2. Any other item selection drops the pick.
//! 3. With a pick, the tool's handle sits on the picked copies.
//! 4. Item-mode Move, Rotate and Scale write the picked copies' overrides;
//!    the Instancer and the other copies stay put; one undo step.
//! 5. A move lands in world space even when the Instancer is turned.
//! 6. Without a pick the tools move the whole Instancer, as before.
//! 7. The pick is scriptable (`operandi.replicator.pickCopies`).
use glam::DVec3;
use operandi_core::item_list::AddItemKind;
use operandi_core::replicator::{self, Replicator};
use operandi_core::*;

/// Three points along X, 2 m apart, each with a copy of a small box.
fn scene() -> (Editor, u64) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let cloud = e.scene.active().unwrap().id;
    e.scene.item_mut(cloud).unwrap().mesh = Mesh {
        vertices: vec![DVec3::ZERO, DVec3::new(2., 0., 0.), DVec3::new(4., 0., 0.)],
        ..Default::default()
    }
    .into();
    e.dispatch(Command::NewMesh).unwrap();
    let cube = e.scene.active().unwrap().id;
    e.scene.item_mut(cube).unwrap().mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::splat(0.2), 0)
        .unwrap()
        .into();
    e.dispatch(Command::AddItem(AddItemKind::Replicator))
        .unwrap();
    let rep = e.scene.selection.item.unwrap();
    e.dispatch(Command::SetReplicator {
        item: rep,
        settings: Box::new(Replicator {
            point_source: cloud,
            prototype: cube,
            ..Default::default()
        }),
    })
    .unwrap();
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    e.history.undo.clear();
    (e, rep)
}

fn places(e: &Editor, rep: u64) -> Vec<DVec3> {
    let mut out: Vec<_> = replicator::copies(&e.scene, rep, true)
        .into_iter()
        .map(|c| (c.id, c.world.w_axis.truncate()))
        .collect();
    out.sort_by_key(|c| c.0);
    out.into_iter().map(|c| c.1).collect()
}

fn pick(e: &mut Editor, rep: u64, ids: Vec<u64>, add: bool) {
    e.dispatch(Command::PickInstanceCopies {
        item: rep,
        ids,
        add,
    })
    .unwrap();
}

fn picked(e: &Editor) -> Vec<u64> {
    e.scene
        .selection
        .picked_copies()
        .map(|p| p.ids.clone())
        .unwrap_or_default()
}

fn run(e: &mut Editor, tool: Tool, delta: DVec3) {
    e.dispatch(Command::Activate(tool)).unwrap();
    e.dispatch(Command::Preview(Parameters {
        delta,
        ..e.session.live.as_ref().unwrap().params.clone()
    }))
    .unwrap();
    e.dispatch(Command::Drop).unwrap();
}

fn close(a: DVec3, b: DVec3) -> bool {
    (a - b).length() < 1e-9
}

#[test]
fn picking_selects_the_instancer_and_shift_toggles_copies() {
    let (mut e, rep) = scene();
    e.dispatch(Command::SelectItem(None)).unwrap();
    pick(&mut e, rep, vec![1], false);
    assert_eq!(e.scene.selection.item, Some(rep));
    assert_eq!(picked(&e), [1]);
    pick(&mut e, rep, vec![2], true);
    assert_eq!(picked(&e), [1, 2]);
    pick(&mut e, rep, vec![1], true);
    assert_eq!(picked(&e), [2]);
    // Without add a pick starts over.
    pick(&mut e, rep, vec![0], false);
    assert_eq!(picked(&e), [0]);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(picked(&e), [2]);
}

#[test]
fn another_item_selection_drops_the_pick() {
    let (mut e, rep) = scene();
    pick(&mut e, rep, vec![1], false);
    e.dispatch(Command::SelectItem(Some(rep))).unwrap();
    assert!(e.scene.selection.picked_copies().is_none());
    pick(&mut e, rep, vec![1], false);
    e.dispatch(Command::Mode(Mode::Vertex)).unwrap();
    assert!(e.scene.selection.picked_copies().is_none());
}

#[test]
fn the_handle_sits_on_the_picked_copies() {
    let (mut e, rep) = scene();
    pick(&mut e, rep, vec![1, 2], false);
    let frame = Editor::extrude_frame(e.action_context, Tool::Move, &e.scene).unwrap();
    assert!(close(frame.center, DVec3::new(3., 0., 0.)), "{frame:?}");
}

#[test]
fn move_rotate_and_scale_change_only_the_picked_copy() {
    let (mut e, rep) = scene();
    let instancer = e.scene.item(rep).unwrap().transform.clone();
    pick(&mut e, rep, vec![1], false);
    run(&mut e, Tool::Move, DVec3::new(0., 1., 0.));
    let after = places(&e, rep);
    assert!(close(after[0], DVec3::ZERO));
    assert!(close(after[1], DVec3::new(2., 1., 0.)), "{after:?}");
    assert!(close(after[2], DVec3::new(4., 0., 0.)));
    assert_eq!(e.scene.item(rep).unwrap().transform, instancer);
    // The pick stays for the next tool.
    assert_eq!(picked(&e), [1]);
    run(&mut e, Tool::Rotate, DVec3::new(0., 0., 90.));
    run(&mut e, Tool::Scale, DVec3::splat(2.));
    let o = e
        .scene
        .item(rep)
        .unwrap()
        .replicator
        .as_ref()
        .unwrap()
        .overrides[&1]
        .clone();
    assert!(close(o.offset, DVec3::new(0., 1., 0.)), "{o:?}");
    assert!(close(o.rotation, DVec3::new(0., 0., 90.)), "{o:?}");
    assert!(close(o.scale, DVec3::splat(2.)), "{o:?}");
    // Turned and scaled about its own place: it stays there.
    assert!(close(places(&e, rep)[1], DVec3::new(2., 1., 0.)));
    // Each drop is one undo step.
    for _ in 0..3 {
        e.dispatch(Command::Undo).unwrap();
    }
    assert!(
        e.scene
            .item(rep)
            .unwrap()
            .replicator
            .as_ref()
            .unwrap()
            .overrides
            .is_empty()
    );
}

#[test]
fn a_move_lands_in_world_space_under_a_turned_instancer() {
    let (mut e, rep) = scene();
    e.scene.item_mut(rep).unwrap().transform.rotation = DVec3::new(0., 0., 90f64.to_radians());
    let before = places(&e, rep);
    pick(&mut e, rep, vec![2], false);
    run(&mut e, Tool::Move, DVec3::new(1., 0., 0.));
    let after = places(&e, rep);
    assert!(
        close(after[2], before[2] + DVec3::X),
        "{before:?} {after:?}"
    );
    assert!(close(after[1], before[1]));
}

#[test]
fn without_a_pick_the_whole_instancer_moves() {
    let (mut e, rep) = scene();
    e.dispatch(Command::SelectItem(Some(rep))).unwrap();
    run(&mut e, Tool::Move, DVec3::new(0., 1., 0.));
    assert!(close(
        e.scene.item(rep).unwrap().transform.translation,
        DVec3::new(0., 1., 0.)
    ));
    assert!(
        e.scene
            .item(rep)
            .unwrap()
            .replicator
            .as_ref()
            .unwrap()
            .overrides
            .is_empty()
    );
}

#[test]
fn picking_is_scriptable() {
    let (mut e, rep) = scene();
    let line = format!("operandi.replicator.pickCopies item:{rep} ids:[0,2]");
    assert_eq!(command_line::run_line(&mut e, &line), Some(Ok(None)));
    assert_eq!(picked(&e), [0, 2]);
    let line = format!("operandi.replicator.pickCopies item:{rep} ids:[2] add:true");
    assert_eq!(command_line::run_line(&mut e, &line), Some(Ok(None)));
    assert_eq!(picked(&e), [0]);
}
