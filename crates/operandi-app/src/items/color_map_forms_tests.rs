//! The picked colour map's Edit Values forms (color_map_forms.rs).
use crate::items::color_map_forms::{ITEMS, items};
use crate::items::weight_map_forms::WeightMapDrafts;
use crate::*;
use egui::RawInput;
use operandi_core::color_map_edit::ColorMapEdit;
use operandi_core::color_maps::ColorKind;

#[test]
fn the_forms_draw_and_start_with_the_measured_settings() {
    let ctx = Context::default();
    theme::install(&ctx);
    let mut drafts = WeightMapDrafts::default();
    let mut edits = Vec::new();
    let _ = ctx.run(RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            edits = ITEMS.iter().map(|i| (i.form)(ui, &mut drafts)).collect();
        });
    });
    assert_eq!(
        edits,
        [
            ColorMapEdit::Clamp { cutoff: 1. },
            ColorMapEdit::Quantize { amount: 0. },
            ColorMapEdit::Jitter {
                amount: 0.,
                seed: 0
            },
            ColorMapEdit::Smooth {
                amount: 0.,
                count: 3
            },
            ColorMapEdit::Unify { cutoff: 1. },
        ]
    );
    assert_eq!(items(ColorKind::Rgb).count(), 5);
    assert!(items(ColorKind::Rgba).all(|i| i.label != "Smooth…"));
}

#[test]
fn jitter_draws_new_numbers_each_time() {
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.editor.scene.active_mut().unwrap().mesh =
        operandi_core::cube_geometry(DVec3::ZERO, DVec3::ONE)
            .unwrap()
            .into();
    a.run(Command::NewColorMap {
        name: "Tint".into(),
        kind: ColorKind::Rgb,
        value: Some(operandi_core::color_maps::start_color()),
    });
    let value = |a: &Operandi| {
        let mesh = &a.editor.scene.active().unwrap().mesh;
        mesh.attributes.point_colors["Tint"][&0]
    };
    let jitter = ColorMapEdit::Jitter {
        amount: 0.1,
        seed: 0,
    };
    assert!(a.run_color_edit(jitter));
    let first = value(&a);
    a.run(Command::Undo);
    assert!(a.run_color_edit(jitter));
    assert_ne!(value(&a), first);
}
