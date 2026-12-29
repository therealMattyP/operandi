//! A Custom constraint's axis sections in the real app
//! (physics_constraint_axes_ui.rs): the tab draws with them, a changed
//! axis row becomes the one `ConstraintEdit::Axis` the command line makes,
//! and its rows map to `operandi.physics.constraint.set`.
use crate::tests::draw;
use crate::*;
use operandi_core::physics_constraint_axes::{AxisEdit, AxisMode};
use operandi_core::physics_constraints::ConstraintEdit;

const SIZE: Vec2 = vec2(1440., 900.);

#[test]
fn a_custom_constraint_draws_its_axes_and_maps_each_change_to_one_edit() {
    let mut a = Operandi::empty();
    let ctx = Context::default();
    theme::install(&ctx);
    draw(&mut a, &ctx, SIZE, vec![]);
    a.run(Command::NewMesh);
    let bob = a.editor.scene.active().unwrap().id;
    a.run_command_line(&format!("operandi.physics.makeDynamic item:{bob}"));
    a.editor.scene.select_item(Some(bob));
    a.run_command_line("operandi.physics.constraint.add type:custom");
    let joint = a.editor.scene.active().unwrap().id;
    assert!(a.editor.scene.item(joint).unwrap().is_physics_constraint());
    assert!(
        a.property_tabs()
            .contains(&physics_constraint_ui::CONSTRAINT_TAB)
    );
    draw(&mut a, &ctx, SIZE, vec![]);
    let old = a
        .editor
        .scene
        .item(joint)
        .unwrap()
        .physics_constraint()
        .unwrap()
        .clone();
    let mut new = old.clone();
    new.axes[3].mode = AxisMode::Free;
    assert_eq!(
        physics_constraint_axes_ui::axes_change(&old, &new),
        Some(ConstraintEdit::Axis(3, AxisEdit::Mode(AxisMode::Free)))
    );
    assert_eq!(physics_constraint_axes_ui::axes_change(&old, &old), None);
    for label in ["Mode", "Drive", "Motor Speed", "Stiffness", "Target"] {
        assert_eq!(
            physics_ui::control_command(physics_constraint_ui::CONSTRAINT_TAB, label),
            Some("operandi.physics.constraint.set")
        );
    }
}
