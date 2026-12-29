//! Drawing a primitive as a new item (Jason, 2026-12-24): the ordinary
//! draggable tool, on a new mesh named after the shape.
use glam::DVec3;
use operandi_core::*;

/// A scene with one selected mesh holding a unit Cube, in Item mode.
fn with_a_cube() -> (Editor, u64) {
    let mut e = Editor::default();
    e.dispatch(Command::InsertUnit {
        tool: Tool::Box,
        destination: UnitDestination::NewMesh,
    })
    .unwrap();
    e.scene.selection.mode = Mode::Item;
    let id = e.scene.selection.item.unwrap();
    (e, id)
}

fn start(e: &mut Editor, shape: NewItemPrimitive) -> Result<()> {
    e.dispatch(Command::PrimitiveInNewItem(shape))
}

fn polygons(e: &Editor, id: u64) -> usize {
    e.scene.item(id).map_or(0, |i| i.mesh.faces.len())
}

/// Draws the open Cube, Sphere or Cylinder 2 m wide.
fn draw(e: &mut Editor) {
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.size = DVec3::splat(2.);
    if let Some(radial) = p.radial.as_mut() {
        radial.radius = DVec3::ONE;
    }
    e.dispatch(Command::Preview(p)).unwrap();
}

#[test]
fn a_drawn_shape_is_a_new_item_and_the_selected_mesh_is_untouched() {
    let (mut e, old) = with_a_cube();
    let items = e.scene.items.len();
    let steps = e.history.undo.len();
    start(&mut e, NewItemPrimitive::Cube).unwrap();
    let new = e.scene.selection.item.unwrap();
    assert_ne!(new, old);
    assert_eq!(polygons(&e, new), 0, "nothing until the drag");
    draw(&mut e);
    e.dispatch(Command::Drop).unwrap();
    assert_eq!(e.scene.items.len(), items + 1);
    assert_eq!(e.scene.item(new).unwrap().name, "Cube");
    assert_eq!((polygons(&e, old), polygons(&e, new)), (6, 6));
    assert_eq!(e.scene.selection.mode, Mode::Item);
    // As a primitive with no mesh (PNM-D1): the shape, then its item.
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.items.len(), items);
    assert_eq!(e.history.undo.len(), steps);
    e.dispatch(Command::Redo).unwrap();
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(polygons(&e, new), 6);
}

#[test]
fn every_shape_starts_and_leaves_nothing_when_nothing_is_drawn() {
    // Text shows its remembered lettering at once, so Drop keeps it.
    for shape in NewItemPrimitive::ALL {
        for end in [Command::Drop, Command::Cancel] {
            if shape == NewItemPrimitive::Text && matches!(end, Command::Drop) {
                continue;
            }
            let (mut e, _) = with_a_cube();
            let (scene, steps) = (e.scene.clone(), e.history.undo.len());
            start(&mut e, shape).unwrap();
            assert!(e.draws_in_new_item(shape), "{shape:?}");
            assert_eq!(e.scene.items.len(), scene.items.len() + 1, "{shape:?}");
            e.dispatch(end).unwrap();
            assert_eq!(e.scene, scene, "{shape:?}");
            assert_eq!(e.history.undo.len(), steps, "{shape:?}: no step left");
        }
    }
}

#[test]
fn the_same_button_drops_the_tool_and_keeps_the_shape() {
    let (mut e, _) = with_a_cube();
    start(&mut e, NewItemPrimitive::Sphere).unwrap();
    let new = e.scene.selection.item.unwrap();
    draw(&mut e);
    start(&mut e, NewItemPrimitive::Sphere).unwrap();
    assert!(!e.session.has_active_task());
    assert!(polygons(&e, new) > 0);
}

#[test]
fn another_shape_keeps_a_drawn_one_and_replaces_an_empty_one() {
    let (mut e, _) = with_a_cube();
    let items = e.scene.items.len();
    start(&mut e, NewItemPrimitive::Cube).unwrap();
    start(&mut e, NewItemPrimitive::Cylinder).unwrap();
    assert_eq!(e.scene.items.len(), items + 1, "the empty Cube item went");
    draw(&mut e);
    start(&mut e, NewItemPrimitive::Cone).unwrap();
    assert_eq!(e.scene.items.len(), items + 2, "the Cylinder stays");
    e.dispatch(Command::Drop).unwrap();
    assert_eq!(e.scene.items.len(), items + 1);
}

/// The ordinary Cube is open on the selected mesh: the new-item button
/// finishes that one and starts its own, rather than only closing it.
#[test]
fn it_starts_over_an_ordinary_primitive_on_the_selected_mesh() {
    let (mut e, old) = with_a_cube();
    e.dispatch(Command::Activate(Tool::Box)).unwrap();
    assert!(!e.draws_in_new_item(NewItemPrimitive::Cube));
    draw(&mut e);
    start(&mut e, NewItemPrimitive::Cube).unwrap();
    assert_eq!(polygons(&e, old), 12);
    assert!(e.draws_in_new_item(NewItemPrimitive::Cube));
    assert_ne!(e.scene.selection.item, Some(old));
}

#[test]
fn a_refused_start_changes_nothing() {
    let (mut e, _) = with_a_cube();
    // The Torus works with Action Center (none) or Automatic only.
    e.dispatch(Command::ActionContext(ActionContext {
        center: CenterMode::Origin,
        ..Default::default()
    }))
    .unwrap();
    let (scene, steps) = (e.scene.clone(), e.history.undo.len());
    assert!(start(&mut e, NewItemPrimitive::Torus).is_err());
    assert_eq!(e.scene, scene);
    assert_eq!(e.history.undo.len(), steps);
    assert!(!e.session.has_active_task());
}

/// Another tool picked before drawing works on the mesh that was selected,
/// with no empty item left behind; a drawn shape stays and keeps the tool.
#[test]
fn another_tool_before_drawing_goes_back_to_the_selected_mesh() {
    for tool in [Tool::Move, Tool::Sphere] {
        let (mut e, old) = with_a_cube();
        let (items, steps) = (e.scene.items.len(), e.history.undo.len());
        start(&mut e, NewItemPrimitive::Cube).unwrap();
        e.dispatch(Command::Activate(tool)).unwrap();
        assert_eq!(e.session.live.as_ref().unwrap().tool, tool);
        assert_eq!(e.scene.selection.item, Some(old));
        assert_eq!((e.scene.items.len(), e.history.undo.len()), (items, steps));
    }
    let (mut e, old) = with_a_cube();
    start(&mut e, NewItemPrimitive::Cube).unwrap();
    let new = e.scene.selection.item.unwrap();
    draw(&mut e);
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    assert_ne!(new, old);
    assert_eq!(e.scene.selection.item, Some(new));
    assert_eq!(polygons(&e, new), 6);
}
