//! A double-click on an Instancer copy picks it alone; a single click
//! still selects the whole Instancer (RP2-Q13, copy_pick_click.rs).
use crate::*;
use operandi_core::item_list::AddItemKind;
use operandi_core::replicator::Replicator;

const DELAY: f64 = 0.3;

/// Three cubes copied 2 m apart along X, seen from the front.
fn app() -> (Operandi, u64) {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    let cube = a.editor.scene.active_mut().unwrap();
    cube.mesh = operandi_core::cube_geometry(DVec3::ZERO, DVec3::splat(0.5))
        .unwrap()
        .into();
    let cube = cube.id;
    a.run(Command::NewMesh);
    let cloud = a.editor.scene.active_mut().unwrap();
    cloud.mesh = operandi_core::Mesh {
        vertices: (-1..2)
            .map(|k| DVec3::new(f64::from(k) * 2., 0., 0.))
            .collect(),
        ..Default::default()
    }
    .into();
    let cloud = cloud.id;
    a.run(Command::AddItem(AddItemKind::Replicator));
    let rep = a.editor.scene.selection.item.unwrap();
    a.run(Command::SetReplicator {
        item: rep,
        settings: Box::new(Replicator {
            point_source: cloud,
            prototype: cube,
            ..Default::default()
        }),
    });
    a.editor.scene.item_mut(cube).unwrap().visible = false;
    a.editor.scene.item_mut(cloud).unwrap().visible = false;
    a.run(Command::Mode(Mode::Item));
    a.run(Command::SelectItem(None));
    a.camera.view = crate::View::Front;
    a.camera.target = DVec3::ZERO;
    a.camera.distance = 12.;
    (a, rep)
}

fn rect() -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(900., 600.))
}

/// A press at `p` as the viewport's left press makes it: the double-click
/// check, then an ordinary click when it doesn't take the press.
fn press(a: &mut Operandi, p: Pos2, mods: Modifiers, at: f64) {
    if a.copy_double_click(p, rect(), mods, at, DELAY).is_none() {
        a.select_at(p, rect(), mods);
    }
}

#[test]
fn a_double_click_picks_one_copy_and_a_click_the_instancer() {
    let (mut a, rep) = app();
    let right = a.camera.project(DVec3::new(2., 0., 0.), rect()).unwrap().0;
    let left = a.camera.project(DVec3::new(-2., 0., 0.), rect()).unwrap().0;
    press(&mut a, right, Modifiers::NONE, 1.0);
    assert_eq!(a.editor.scene.selection.item, Some(rep));
    assert!(a.editor.scene.selection.picked_copies().is_none());
    press(&mut a, right, Modifiers::NONE, 1.1);
    let picked = a.editor.scene.selection.picked_copies().unwrap();
    assert_eq!((picked.instancer, picked.ids.clone()), (rep, vec![2]));
    // Shift+double-click adds another copy.
    press(&mut a, left, Modifiers::SHIFT, 2.0);
    press(&mut a, left, Modifiers::SHIFT, 2.1);
    let ids = &a.editor.scene.selection.picked_copies().unwrap().ids;
    assert_eq!(ids, &[2, 0]);
    // Too slow is two single clicks: the whole Instancer again.
    press(&mut a, right, Modifiers::NONE, 3.0);
    press(&mut a, right, Modifiers::NONE, 4.0);
    assert_eq!(a.editor.scene.selection.item, Some(rep));
    assert!(a.editor.scene.selection.picked_copies().is_none());
}

#[test]
fn the_move_tool_moves_the_double_clicked_copy() {
    let (mut a, rep) = app();
    let right = a.camera.project(DVec3::new(2., 0., 0.), rect()).unwrap().0;
    press(&mut a, right, Modifiers::NONE, 1.0);
    press(&mut a, right, Modifiers::NONE, 1.1);
    a.activate(Tool::Move);
    let frame = a
        .editor
        .session
        .live
        .as_ref()
        .unwrap()
        .action_frame
        .unwrap();
    assert!((frame.center - DVec3::new(2., 0., 0.)).length() < 1e-9);
    a.run(Command::Preview(Parameters {
        delta: DVec3::new(0., 1., 0.),
        ..a.editor.session.live.as_ref().unwrap().params.clone()
    }));
    a.run(Command::Drop);
    let overrides = &a
        .editor
        .scene
        .item(rep)
        .unwrap()
        .replicator
        .as_ref()
        .unwrap()
        .overrides;
    assert!((overrides[&2].offset - DVec3::Y).length() < 1e-9);
    assert_eq!(overrides.len(), 1);
}
