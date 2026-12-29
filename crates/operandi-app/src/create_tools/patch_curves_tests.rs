//! #2171: Draw Patch where curves share points along the way (PAT-01,
//! measured by hand).
use crate::draw_tools_tests::{add_curve, frozen_patch_app, mesh, pick};
use crate::*;
use operandi_core::CurveKind;
use std::collections::BTreeSet;

const SMOOTH: CurveKind = CurveKind::Curve {
    start_control: false,
    end_control: false,
};

fn at(x: f64, z: f64) -> DVec3 {
    DVec3::new(x, 0., z)
}

/// Makes the active mesh's points that sit in one place one point, as
/// Join does.
fn share_points(a: &mut Operandi) {
    let m = &mut a.editor.scene.active_mut().unwrap().mesh;
    let first: Vec<u32> = (0..m.vertices.len())
        .map(|i| {
            let same = |j: &usize| (m.vertices[*j] - m.vertices[i]).length() < 1e-9;
            (0..=i).find(same).unwrap() as u32
        })
        .collect();
    for f in 0..m.faces.len() {
        let joined = m.faces[f].vertices.iter().map(|&v| first[v as usize]);
        m.faces[f].vertices = joined.collect();
    }
}

/// Two rails through three points each, joined at both ends and in the
/// middle: two zones of four sides. The rails bow sideways.
fn ladder(share: bool) -> (Operandi, Context) {
    let (mut a, ctx) = frozen_patch_app();
    for (z, bow) in [(-1., -0.4), (1., 0.4)] {
        let rail = [at(-2., z), at(0., z + bow), at(2., z)];
        add_curve(&mut a, &rail, SMOOTH);
    }
    for (x, half) in [(-2., 1.), (0., 1.4), (2., 1.)] {
        add_curve(&mut a, &[at(x, -half), at(x, half)], CurveKind::Line);
    }
    if share {
        share_points(&mut a);
    }
    (a, ctx)
}

/// The middle of the piece of curve `face` numbered `piece`.
fn middle(a: &Operandi, face: u32, piece: u32) -> DVec3 {
    let pieces = a.patch_pieces_for_test();
    let found = pieces.iter().find(|(key, _)| *key == (face, piece));
    found
        .unwrap_or_else(|| panic!("no piece {face}.{piece}: {pieces:?}"))
        .1
}

#[test]
fn a_curve_shared_along_the_way_has_a_square_for_each_part() {
    let (a, _) = ladder(true);
    let keys: Vec<_> = a.patch_pieces_for_test().iter().map(|p| p.0).collect();
    assert_eq!(
        keys,
        [(0, 0), (0, 1), (1, 0), (1, 1), (2, 0), (3, 0), (4, 0)]
    );
    assert!(middle(&a, 0, 0).x < -0.5 && middle(&a, 0, 1).x > 0.5);
    // Points that only sit in the same place don't count.
    let (a, _) = ladder(false);
    assert_eq!(a.patch_pieces_for_test().len(), 5);
}

#[test]
fn one_zone_of_a_curve_network_makes_a_patch() {
    for freeze in [true, false] {
        let (mut a, ctx) = ladder(true);
        a.draw.as_mut().unwrap().patch.freeze = freeze;
        let before = mesh(&a).clone();
        let undo = a.editor.history.undo.len();
        // The right-hand zone: half a rail, the end, half the other, the
        // middle.
        let squares = [(0, 1), (4, 0), (1, 1), (3, 0)].map(|(f, p)| middle(&a, f, p));
        pick(&mut a, &ctx, &squares);
        assert_eq!(a.editor.history.undo.len(), undo + 1, "{}", a.status);
        let shown = a.editor.evaluated(operandi_core::evaluate::Purpose::Final);
        let m = &shown.items[0].mesh;
        let cells: Vec<usize> = (0..m.faces.len()).filter(|&f| !m.is_polyline(f)).collect();
        assert_eq!(cells.len(), if freeze { 100 } else { 256 }, "{}", a.status);
        let used: BTreeSet<u32> = cells
            .iter()
            .flat_map(|&f| m.faces[f].vertices.clone())
            .collect();
        let places = used.iter().map(|&v| m.vertices[v as usize]);
        let (mut left, mut wide) = (f64::MAX, 0f64);
        for p in places {
            left = left.min(p.x);
            wide = wide.max(p.z.abs());
        }
        assert!(left > -1e-9, "only the picked half: {left}");
        assert!((wide - 1.4).abs() < 1e-9, "follows the bowed half: {wide}");
        // The curves themselves aren't cut.
        for f in 0..5 {
            assert_eq!(mesh(&a).faces[f].vertices, before.faces[f].vertices);
        }
    }
}

#[test]
fn a_live_patch_on_half_a_curve_follows_it() {
    let (mut a, ctx) = ladder(true);
    a.draw.as_mut().unwrap().patch.freeze = false;
    let squares = [(0, 1), (4, 0), (1, 1), (3, 0)].map(|(f, p)| middle(&a, f, p));
    pick(&mut a, &ctx, &squares);
    let shared = mesh(&a).faces[0].vertices[1] as usize;
    a.editor.scene.active_mut().unwrap().mesh.vertices[shared].y = 1.;
    let shown = a.editor.evaluated(operandi_core::evaluate::Purpose::Final);
    let m = &shown.items[0].mesh;
    let raised = (0..m.faces.len())
        .filter(|&f| !m.is_polyline(f))
        .flat_map(|f| m.faces[f].vertices.clone())
        .filter(|&v| m.vertices[v as usize].y > 0.1)
        .count();
    assert!(raised > 50, "{raised}");
}

#[test]
fn undo_clears_the_picks_first_and_then_the_patch() {
    let (mut a, ctx) = ladder(true);
    let squares = [(0, 1), (4, 0), (1, 1), (3, 0)].map(|(f, p)| middle(&a, f, p));
    let faces = mesh(&a).faces.len();
    let undo = a.editor.history.undo.len();
    pick(&mut a, &ctx, &squares[..2]);
    a.run(Command::Undo);
    let tool = a.draw.as_ref().unwrap();
    assert!(tool.picks.is_empty() && !tool.patch_zones);
    assert_eq!(a.editor.history.undo.len(), undo, "no step undone");
    pick(&mut a, &ctx, &squares);
    assert!(mesh(&a).faces.len() > faces, "{}", a.status);
    a.run(Command::Undo);
    assert_eq!(mesh(&a).faces.len(), faces);
}
