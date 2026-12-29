//! A weight map row's Edit Values forms (weight_map_forms.rs).
use crate::items::weight_map_forms::{ITEMS, WeightMapDrafts, falloff_form};
use crate::*;
use egui::RawInput;
use operandi_core::statistics::MapKind;
use operandi_core::weight_map_values::WeightMapEdit;

fn app(ctx: &Context) -> Operandi {
    theme::install(ctx);
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.editor.scene.active_mut().unwrap().mesh =
        operandi_core::cube_geometry(DVec3::ZERO, DVec3::ONE)
            .unwrap()
            .into();
    for (name, value) in [("Mask", 0.5), ("Bend", 0.9)] {
        a.run(Command::NewWeightMap {
            name: name.into(),
            value: Some(value),
        });
    }
    a
}

fn value(a: &Operandi, map: &str) -> f64 {
    a.editor
        .scene
        .active()
        .unwrap()
        .mesh
        .attributes
        .point_weights[map][&0]
}

#[test]
fn an_edit_runs_on_the_rows_map_and_selects_it() {
    let ctx = Context::default();
    let mut a = app(&ctx);
    assert_eq!(a.editor.selected_weight_map.as_deref(), Some("Bend"));
    assert!(a.run_weight_edit("Mask", WeightMapEdit::Clamp { cutoff: 0.2 }));
    assert_eq!(a.editor.selected_weight_map.as_deref(), Some("Mask"));
    assert_eq!((value(&a, "Mask"), value(&a, "Bend")), (0.2, 0.9));
    a.run(Command::Undo);
    assert_eq!(value(&a, "Mask"), 0.5);
    // The form's own Jitter draws a new seed each time.
    let jitter = WeightMapEdit::Jitter {
        amount: 0.1,
        seed: 0,
    };
    assert!(a.run_weight_edit("Mask", jitter));
    let first = value(&a, "Mask");
    a.run(Command::Undo);
    assert!(a.run_weight_edit("Mask", jitter));
    assert_ne!(value(&a, "Mask"), first);
}

#[test]
fn the_forms_draw_and_start_with_the_measured_settings() {
    let ctx = Context::default();
    theme::install(&ctx);
    let mut drafts = WeightMapDrafts::default();
    let mut edits = Vec::new();
    let mut falloff = None;
    let _ = ctx.run(RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            edits = ITEMS.iter().map(|i| (i.form)(ui, &mut drafts)).collect();
            falloff = Some(falloff_form(ui, "Mask", &mut drafts));
        });
    });
    assert_eq!(
        falloff,
        Some(operandi_core::weight_map_falloff::FalloffWeight {
            name: "Mask".into(),
            radius: 0.1,
            connectivity: true,
        })
    );
    assert_eq!(
        edits,
        [
            WeightMapEdit::Clamp { cutoff: 1. },
            WeightMapEdit::Quantize { amount: 0. },
            WeightMapEdit::Jitter {
                amount: 0.,
                seed: 0
            },
            WeightMapEdit::Cull {
                cutoff: 0.01,
                hollow: false
            },
            WeightMapEdit::Normalize { min: -1., max: 1. },
            WeightMapEdit::Smooth {
                amount: 0.,
                count: 3
            },
        ]
    );
}

#[test]
fn math_offers_weight_maps_and_relative_morphs() {
    use operandi_core::morph_maps::MorphKind;
    let ctx = Context::default();
    let mut a = app(&ctx);
    for (name, kind) in [("Rel", MorphKind::Relative), ("Abs", MorphKind::Absolute)] {
        a.run(Command::NewMorph {
            name: name.into(),
            kind,
            init: true,
        });
    }
    let maps = a.math_source_maps();
    for (kind, name, offered) in [
        (MapKind::Weight, "Mask", true),
        (MapKind::Weight, "Bend", true),
        (MapKind::Morph, "Rel", true),
        (MapKind::Morph, "Abs", false),
    ] {
        assert_eq!(maps.contains(&(kind, name.to_owned())), offered, "{name}");
    }
}
