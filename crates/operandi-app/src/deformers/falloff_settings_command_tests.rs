//! GitHub #3220: a falloff's settings by `tool.attr`.
use crate::tests::box_app;
use crate::*;
use operandi_core::{FalloffShape, FalloffSymmetric, LinearFalloff};

fn app() -> Operandi {
    let mut a = box_app();
    a.run(Command::Mode(Mode::Vertex));
    a.run(Command::Selection(SelectionOperation::All));
    a
}

fn linear(a: &Operandi) -> LinearFalloff {
    match a.editor.spatial_falloff {
        Some(Falloff::Linear(l)) => l,
        other => panic!("not Linear: {other:?}"),
    }
}

/// Runs a line that must work, and returns what it answered.
fn ok(a: &mut Operandi, line: &str) -> String {
    a.last_failure = None;
    a.execute(line);
    assert_eq!(a.last_failure, None, "{line}");
    a.status.clone()
}

/// Runs a line that must be refused and change nothing.
fn refused(a: &mut Operandi, line: &str) -> String {
    let before = (a.editor.spatial_falloff, a.editor.added_falloffs.clone());
    let steps = a.editor.history.undo.len();
    a.execute(line);
    let after = (a.editor.spatial_falloff, a.editor.added_falloffs.clone());
    assert_eq!(after, before, "{line}");
    assert_eq!(a.editor.history.undo.len(), steps, "{line}");
    a.status.clone()
}

#[test]
fn a_script_places_a_linear_falloff_with_no_tool_on() {
    let mut a = app();
    ok(&mut a, "Falloff Linear");
    ok(&mut a, "tool.attr falloff.linear start {1 2 3}");
    ok(&mut a, "tool.attr falloff.linear end.X -4");
    ok(&mut a, "tool.attr falloff.linear end.y 50cm");
    ok(&mut a, "tool.attr falloff.linear end.Z 0");
    ok(&mut a, "tool.attr falloff.linear shape Smooth");
    ok(&mut a, "tool.attr falloff.linear symmetric End");
    let l = linear(&a);
    assert_eq!(l.start, DVec3::new(1., 2., 3.));
    assert_eq!(l.end, DVec3::new(-4., 0.5, 0.));
    assert_eq!(l.shape, FalloffShape::Smooth);
    assert_eq!(l.symmetric, FalloffSymmetric::End);
    assert!(!a.falloff_draw_armed, "the next press is the tool's");
    // Read back.
    let mut ask = |line: &str| ok(&mut a, line);
    assert_eq!(ask("tool.attr falloff.linear start.Y ?"), "2");
    assert_eq!(ask("tool.attr falloff.linear start ?"), "1 2 3");
    assert_eq!(ask("tool.attr falloff.linear shape ?"), "Smooth");
}

/// The mesh follows with a tool on, and one undo takes a line back.
#[test]
fn a_live_move_follows_and_a_line_undoes() {
    let mut a = app();
    ok(&mut a, "Falloff Linear");
    ok(&mut a, "tool.attr falloff.linear start {0 1 0}");
    ok(&mut a, "tool.attr falloff.linear end {0 -1 0}");
    a.activate(Tool::Move);
    let live = a.editor.session.live.as_ref().unwrap();
    let params = Parameters {
        delta: DVec3::X * 2.,
        ..live.params.clone()
    };
    a.run(Command::Preview(params));
    let moved = |a: &Operandi, high: bool| {
        let points = a.editor.scene.active().unwrap().mesh.vertices.to_vec();
        let mut row = points.iter().filter(|p| (p.y > 0.) == high);
        row.any(|p| (p.x - 3.).abs() < 1e-9)
    };
    assert!(moved(&a, true) && !moved(&a, false), "strong at the top");
    ok(&mut a, "tool.attr falloff.linear start {0 -5 0}");
    ok(&mut a, "tool.attr falloff.linear end {0 9 0}");
    assert!(!moved(&a, true), "the mesh follows");
    a.run(Command::Undo);
    assert_eq!(linear(&a).end, DVec3::NEG_Y);
    assert_eq!(linear(&a).start, DVec3::Y * -5.);
}

#[test]
fn auto_size_fits_along_the_named_axis() {
    let mut a = app();
    ok(&mut a, "Falloff Linear");
    ok(&mut a, "tool.attr falloff.linear start {9 9 9}");
    ok(&mut a, "tool.attr falloff.linear autoSize x");
    let l = linear(&a);
    assert_eq!((l.start - l.end).abs(), DVec3::X * 2.);
    let why = refused(&mut a, "tool.attr falloff.linear autoSize w");
    assert!(why.contains("x, y or z"), "{why}");
}

#[test]
fn a_number_picks_one_falloff_of_several() {
    let mut a = app();
    ok(&mut a, "Falloff Linear");
    let second = LinearFalloff::default();
    a.run(Command::AddedFalloffs(vec![(
        second.into(),
        operandi_core::MixMode::Multiply,
    )]));
    let first = linear(&a);
    ok(&mut a, "tool.attr falloff.2 start {0 7 0}");
    assert_eq!(linear(&a), first);
    let Falloff::Linear(l) = a.editor.added_falloffs[0].0 else {
        panic!("still Linear");
    };
    assert_eq!(l.start, DVec3::Y * 7.);
}

#[test]
fn a_refused_line_says_why_and_changes_nothing() {
    let mut a = app();
    let why = refused(&mut a, "tool.attr falloff.linear start.X 1");
    assert_eq!(why, "No falloff is active");
    ok(&mut a, "Falloff Linear");
    let why = refused(&mut a, "tool.attr falloff.radial size.X 1");
    assert!(why.contains("No radial falloff"), "{why}");
    let why = refused(&mut a, "tool.attr falloff.linear begin.X 1");
    assert!(why.contains("start.X, start.Y"), "{why}");
    refused(&mut a, "tool.attr falloff.linear start {1 2}");
    refused(&mut a, "tool.attr falloff.linear start.X far");
    refused(&mut a, "tool.attr falloff.3 start.X 1");
    // Both ends in one place is no falloff.
    let end = linear(&a).end;
    let line = format!(
        "tool.attr falloff.linear start {{{} {} {}}}",
        end.x, end.y, end.z
    );
    refused(&mut a, &line);
}
