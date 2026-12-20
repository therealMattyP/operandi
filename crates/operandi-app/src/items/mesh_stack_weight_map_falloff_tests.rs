//! Weight Map Falloff in the Mesh Stack panel (#1376,
//! mesh_stack_weight_map_falloff_ui.rs): offered only where it works
//! (WMF-Q6, Jason 2026-12-14), added from the browser, and its tab draws.
use crate::items::mesh_stack_weight_map_falloff_ui::NEW_WEIGHT_MAP_ID;
use crate::mesh_stack_falloff_ui::{falloff_catalog, picked_edit};
use crate::tests::draw;
use crate::*;
use operandi_core::mesh_stack_editor::OpRef;

const SIZE: Vec2 = vec2(1440., 900.);

fn offered(a: &Operandi, op_type: &str) -> bool {
    falloff_catalog(&a.editor.scene, Some(op_type))
        .entries
        .iter()
        .any(|e| e.id == NEW_WEIGHT_MAP_ID)
}

/// Point-moving ops offer it; primitives and type ops don't.
#[test]
fn offered_on_ops_that_weigh_points_only() {
    let a = Operandi::empty();
    assert!(offered(&a, "xfrm.push.item"));
    assert!(offered(&a, "poly.bevel.item"));
    assert!(!offered(&a, "prim.cube.item"));
    assert!(!offered(&a, "typeop.modifier.item"));
    // Without an op (nothing to add it to) it isn't offered either.
    assert!(
        !falloff_catalog(&a.editor.scene, None)
            .entries
            .iter()
            .any(|e| e.id == NEW_WEIGHT_MAP_ID)
    );
}

/// Picking it adds a "Weight Map Falloff (None)" row, and its tab with the
/// Weight Map and Strength rows draws.
#[test]
fn picking_it_adds_one_and_its_tab_draws() {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.run(Command::MeshOpCreate("xfrm.push.item".into()));
    let item = a.editor.scene.items[0].id;
    let op = OpRef {
        item,
        op: a.editor.scene.items[0].mesh_stack.as_ref().unwrap().ops[0].id,
    };
    let edit = picked_edit(NEW_WEIGHT_MAP_ID, op).unwrap();
    a.run(Command::MeshOpFalloff(Box::new(edit)));
    let f = a
        .editor
        .scene
        .items
        .iter()
        .find(|i| i.is_falloff())
        .expect("a falloff item");
    assert_eq!(f.name, "Weight Map Falloff (None)");
    assert!(f.falloff.as_ref().unwrap().weight_map.is_some());
    let f = f.id;
    a.pick_op_falloff(op, f);
    let ctx = Context::default();
    theme::install(&ctx);
    for _ in 0..3 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    // Drawing alone changes nothing.
    let w = a.editor.scene.item(f).unwrap().falloff.as_ref().unwrap();
    assert_eq!(w.weight_map, Some(Default::default()));
}
