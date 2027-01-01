//! Boolean Seam's button (BOOL-30, GitHub #928).
use crate::tests::draw;
use crate::toolbox_form_tests::click_line;
use crate::*;
use operandi_core::{BooleanOp, BooleanOptions, DriveMesh, Mesh};

const SIZE: Vec2 = vec2(1440., 1400.);

/// A block with a square hole cut through it by a Boolean, nothing
/// selected, and the toolbox on `tab`.
pub(crate) fn holed(ctx: &Context, tab: toolbox::Category) -> Operandi {
    theme::install(ctx);
    let mut a = Operandi::empty();
    let boxes = [DVec3::ONE, DVec3::new(0.4, 0.4, 2.)];
    let ids = boxes.map(|size| {
        a.run(Command::NewMesh);
        let item = a.editor.scene.active_mut().unwrap();
        item.mesh = Mesh::box_mesh(DVec3::ZERO, size, 0).unwrap().into();
        item.id
    });
    a.editor.scene.select_item(Some(ids[0]));
    a.run(Command::Boolean(BooleanOptions {
        op: BooleanOp::Subtract,
        drive: DriveMesh::Item,
        item: Some(ids[1]),
        children: false,
        close_holes: false,
    }));
    a.editor.scene.select_item(Some(ids[0]));
    a.camera.view = View::Perspective;
    a.category = tab;
    draw(&mut a, ctx, SIZE, vec![]);
    a
}

/// One click takes the hole's two outlines, in Edges mode, as one undo step.
#[test]
fn the_button_selects_the_booleans_seam() {
    let ctx = Context::default();
    let mut a = holed(&ctx, toolbox::Category::Select);
    let steps = a.editor.history.undo.len();
    click_line(&mut a, &ctx, "operandi.select.booleanSeam", Modifiers::NONE);
    let s = &a.editor.scene.selection;
    assert_eq!((s.mode, s.edges.len()), (Mode::Edge, 8), "{}", a.status);
    assert_eq!(a.editor.history.undo.len(), steps + 1);
}
