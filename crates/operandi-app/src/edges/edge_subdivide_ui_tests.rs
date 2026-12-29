//! Edge Subdivide's options (edge_subdivide_ui.rs, ESD-01..11).
use crate::tests::{draw, key};
use crate::*;
use create_tools::curve_hands_on::CurveDialog;

const SIZE: Vec2 = vec2(1400., 900.);

/// A cube in Edge mode with one edge selected.
fn cube_edge() -> (Operandi, Context, (u32, u32)) {
    let mut a = crate::tests::box_app();
    a.run(Command::Mode(Mode::Edge));
    let edge = a.editor.scene.active().unwrap().mesh.edges()[0];
    a.editor.scene.selection.edges = vec![edge].into();
    (a, Context::default(), edge)
}

fn points(a: &Operandi) -> Vec<DVec3> {
    a.editor.scene.active().unwrap().mesh.vertices.to_vec()
}

fn dialog(a: &mut Operandi) -> &mut form::Dialog {
    match a.curve_dialog.as_mut() {
        Some(CurveDialog::EdgeSubdivide(form)) => form,
        _ => panic!("no dialog: {}", a.status),
    }
}

/// How far along `edge` each point after `old` sits, 0..1.
fn along(a: &Operandi, old: usize, edge: (u32, u32)) -> Vec<f64> {
    let all = points(a);
    let (from, to) = (all[edge.0 as usize], all[edge.1 as usize]);
    all[old..]
        .iter()
        .map(|p| p.distance(from) / to.distance(from))
        .collect()
}

#[test]
fn the_dialog_starts_at_fifty_percent_and_two_and_cancel_changes_nothing() {
    let (mut a, ctx, _) = cube_edge();
    let before = a.editor.scene.clone();
    a.execute("Edge Subdivide Options");
    let values = &dialog(&mut a).values;
    assert_eq!(
        (values.number("percent"), values.number("segments")),
        (50., 2.)
    );
    draw(&mut a, &ctx, SIZE, vec![]);
    draw(&mut a, &ctx, SIZE, vec![key(Key::Escape)]);
    assert!(a.curve_dialog.is_none());
    assert_eq!(a.editor.scene, before);
}

#[test]
fn ok_places_the_points_as_measured_in_one_undo_step() {
    for (segments, percent, want) in [
        (1., 25., vec![0.25]),
        (2., 75., vec![0.75]),
        (3., 25., vec![1. / 3., 2. / 3.]),
        (4., 25., vec![0.25, 0.5, 0.75]),
    ] {
        let (mut a, ctx, edge) = cube_edge();
        let edge = (edge.0.min(edge.1), edge.0.max(edge.1));
        let (old, steps) = (points(&a).len(), a.editor.history.undo.len());
        a.execute("Edge Subdivide Options");
        let values = &mut dialog(&mut a).values;
        values.set("segments", form::Value::Number(segments));
        values.set("percent", form::Value::Number(percent));
        draw(&mut a, &ctx, SIZE, vec![]);
        draw(&mut a, &ctx, SIZE, vec![key(Key::Enter)]);
        assert!(a.curve_dialog.is_none(), "{}", a.status);
        let got = along(&a, old, edge);
        assert_eq!(got.len(), want.len(), "{segments} at {percent}");
        for (g, w) in got.iter().zip(&want) {
            assert!((g - w).abs() < 1e-9, "{segments} at {percent}: {got:?}");
        }
        assert_eq!(a.editor.history.undo.len(), steps + 1);
        a.run(Command::Undo);
        assert_eq!(points(&a).len(), old);
        // ESD-02: the plain button still puts one point in the middle.
        a.execute("Edge Subdivide");
        let plain = along(&a, old, edge);
        assert!(
            plain.len() == 1 && (plain[0] - 0.5).abs() < 1e-9,
            "{plain:?}"
        );
    }
}
