//! Morph Influence (SPEC-MORPH-INFLUENCE MIF-01..10, MRF-50..52): its
//! settings, missing map / Enable off, absolute maps and keyed Strength.
use crate::mesh_stack_tools::{cube, ok, with_base};
use glam::DVec3;
use operandi_core::meshop_morph_influence::{
    MorphInfluenceOp, add_morph_influence, morph_influences,
};
use operandi_core::morph_maps::MorphKind;
use operandi_core::*;

const MOVED: u32 = 6;
const OFFSET: DVec3 = DVec3::new(0., 0.25, 0.);

/// The cube with relative "M" (point 6 up 0.25) and absolute "A" (point 6
/// at its position + (0, 0, 0.2)).
fn editor() -> (Editor, u64) {
    let mut m = cube();
    morph_maps::new_morph(&mut m, "M", MorphKind::Relative, true).unwrap();
    morph_maps::new_morph(&mut m, "A", MorphKind::Absolute, true).unwrap();
    let p = m.vertices[MOVED as usize];
    let a = &mut m.attributes.relative_morphs;
    a.get_mut("M").unwrap().insert(MOVED, OFFSET);
    a.get_mut("A").unwrap().insert(MOVED, p + DVec3::Z * 0.2);
    with_base(m)
}

fn with(e: &mut Editor, item: u64, op: MorphInfluenceOp) -> u64 {
    add_morph_influence(&mut e.scene, item, &op, None, &[], &[]).unwrap()
}

fn moved(e: &Editor, item: u64) -> DVec3 {
    let base = e.scene.item(item).unwrap().mesh.vertices[MOVED as usize];
    ok(e, item).vertices[MOVED as usize] - base
}

#[test]
fn mif_01_starting_values_and_name() {
    let op = MorphInfluenceOp::default();
    assert!(op.enable);
    assert_eq!(op.strength, 1.);
    assert!(!op.use_local);
    let (mut e, item) = editor();
    let id = with(
        &mut e,
        item,
        MorphInfluenceOp {
            map_name: "M".into(),
            ..op
        },
    );
    let found = morph_influences(&e.scene, item, Some("M"), e.scene.time.current);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].op, id);
    // Named after its map.
    assert_eq!(found[0].label.as_deref(), Some("M"));
    assert!(moved(&e, item).abs_diff_eq(OFFSET, 1e-12));
}

#[test]
fn mif_03_missing_map_or_enable_off_does_nothing() {
    let (mut e, item) = editor();
    with(
        &mut e,
        item,
        MorphInfluenceOp {
            map_name: "Nope".into(),
            ..Default::default()
        },
    );
    with(
        &mut e,
        item,
        MorphInfluenceOp {
            map_name: "M".into(),
            enable: false,
            ..Default::default()
        },
    );
    assert_eq!(moved(&e, item), DVec3::ZERO);
}

#[test]
fn mrf_51_strength_any_value_absolute_blends_and_influences_add() {
    let (mut e, item) = editor();
    let op = |map: &str, strength| MorphInfluenceOp {
        map_name: map.into(),
        strength,
        ..Default::default()
    };
    // An absolute map blends from the point it gets (MRF-51), so it goes
    // first here to read the base.
    with(&mut e, item, op("A", 0.5));
    with(&mut e, item, op("M", -2.));
    let want = OFFSET * -2. + DVec3::Z * 0.1;
    assert!(
        moved(&e, item).abs_diff_eq(want, 1e-12),
        "{:?}",
        moved(&e, item)
    );
}

#[test]
fn mif_10_keyed_strength() {
    let (mut e, item) = editor();
    let rate = e.scene.time.rate;
    let keys = [(rate.tick_of(0), 0.), (rate.tick_of(10), 1.)];
    let op = MorphInfluenceOp {
        map_name: "M".into(),
        ..Default::default()
    };
    add_morph_influence(&mut e.scene, item, &op, None, &keys, &[]).unwrap();
    let at = |e: &mut Editor, frame| {
        e.set_current_time(rate.tick_of(frame), false).unwrap();
        let shown = e.evaluated(evaluate::Purpose::Final);
        let p = shown.item(item).unwrap().mesh.vertices[MOVED as usize];
        let strength = morph_influences(&e.scene, item, None, rate.tick_of(frame))[0]
            .settings
            .strength;
        (
            p - e.scene.item(item).unwrap().mesh.vertices[MOVED as usize],
            strength,
        )
    };
    for (frame, s) in [(0, 0.), (5, 0.5), (10, 1.), (15, 1.)] {
        let (d, strength) = at(&mut e, frame);
        assert!((strength - s).abs() < 1e-9, "frame {frame}: {strength}");
        assert!(d.abs_diff_eq(OFFSET * s, 1e-9), "frame {frame}: {d:?}");
    }
}

#[test]
fn settings_save_and_reopen_and_old_files_read() {
    let (mut e, item) = editor();
    let op = MorphInfluenceOp {
        map_name: "M".into(),
        enable: false,
        use_local: true,
        strength: 0.3,
    };
    with(&mut e, item, op.clone());
    let text = serde_json::to_string(&e.scene).unwrap();
    let back: Scene = serde_json::from_str(&text).unwrap();
    let found = morph_influences(&back, item, None, back.time.current);
    assert_eq!(found[0].settings, op);
    // A file from before Enable / Use Local: on and off.
    let old: MorphInfluenceOp = serde_json::from_str(r#"{"mapName":"M","strength":0.5}"#).unwrap();
    assert!(old.enable && !old.use_local);
}

#[test]
fn mif_01_a_new_influence_uses_the_picked_morph() {
    let (mut e, item) = editor();
    e.picked_morphs = vec!["M".into()];
    e.dispatch(Command::MeshOpCreate(
        meshop_morph_influence::MORPH_INFLUENCE_ID.into(),
    ))
    .unwrap();
    let found = morph_influences(&e.scene, item, None, e.scene.time.current);
    assert_eq!(found[0].settings.map_name, "M");
}
