//! UIC-78 in the app: a plain click in the viewport applies a tool that
//! waits for Apply and the tool stays live on the result (values reshape
//! it, one undo step); a drag still drives it, a click never selects, and
//! a click that can't apply changes nothing and says why.
use crate::tests::{draw, pointer};
use crate::*;

const SIZE: Vec2 = vec2(1440., 1600.);

/// Two facing quads selected in Polygon mode, Bridge picked, seen from the
/// front, as the Bridge panel tests build them.
fn bridge_app(ctx: &Context) -> Operandi {
    theme::install(ctx);
    let mut a = Operandi::empty();
    a.editor.dispatch(Command::NewMesh).unwrap();
    let m = &mut a.editor.scene.active_mut().unwrap().mesh;
    m.vertices = vec![
        DVec3::new(-2., -1., 0.),
        DVec3::new(3., -1., 0.),
        DVec3::new(2., 2., 0.),
        DVec3::new(-1., 1., 0.),
        DVec3::new(-1.5, -0.5, 4.),
        DVec3::new(2., -0.5, 4.),
        DVec3::new(1.5, 1.5, 4.),
        DVec3::new(-0.5, 1., 4.),
    ];
    for vertices in [vec![0, 1, 2, 3], vec![4, 7, 6, 5]] {
        m.faces.push(operandi_core::Face {
            vertices,
            uv: None,
            material: "Default".into(),
            material_label: None,
            part: None,
            smooth: false,
        });
    }
    a.editor.scene.selection.mode = Mode::Polygon;
    a.editor.scene.selection.faces = vec![0, 1].into();
    a.camera.view = View::Front;
    a.editor.history.undo.clear();
    a.execute("Bridge");
    assert!(a.editor.session.bridge.is_some(), "{}", a.status);
    for _ in 0..3 {
        draw(&mut a, ctx, SIZE, vec![]);
    }
    a
}

/// Press at `from`, move by `by` in four steps, release.
fn drag(a: &mut Operandi, ctx: &Context, from: Pos2, by: Vec2, modifiers: Modifiers) {
    draw(a, ctx, SIZE, vec![Event::PointerMoved(from)]);
    draw(a, ctx, SIZE, vec![pointer(from, true, modifiers)]);
    for step in 1..=4 {
        draw(
            a,
            ctx,
            SIZE,
            vec![Event::PointerMoved(from + by * (step as f32 / 4.))],
        );
    }
    draw(a, ctx, SIZE, vec![pointer(from + by, false, modifiers)]);
}

fn click(a: &mut Operandi, ctx: &Context) {
    let at = a.viewport_rect.center();
    drag(a, ctx, at, Vec2::ZERO, Modifiers::NONE);
}

fn faces(a: &Operandi) -> usize {
    a.editor.scene.active().unwrap().mesh.faces.len()
}

/// The click bridges with the panel's values as one undo step, Bridge
/// stays on, and the click on the mesh selected nothing.
#[test]
fn a_click_applies_bridge_and_keeps_it_live() {
    let ctx = Context::default();
    let mut a = bridge_app(&ctx);
    let before = a.editor.scene.clone();
    click(&mut a, &ctx);
    assert!(a.editor.session.bridge.is_some(), "{}", a.status);
    assert!(a.editor.bridge_result_live(), "{}", a.status);
    assert_ne!(a.editor.scene, before, "{}", a.status);
    assert!(faces(&a) > 2);
    assert_eq!(a.editor.history.undo.len(), 1);
    assert_eq!(a.status, "Bridge applied · change a value to reshape it");
    // A second click makes no second bridge.
    let applied = a.editor.scene.clone();
    click(&mut a, &ctx);
    assert_eq!(a.editor.scene, applied);
    assert_eq!(a.editor.history.undo.len(), 1);
}

/// #1951: Select Through lets Bridge keep working on another pair.
#[test]
fn bridge_select_through_bridges_a_second_pair() {
    let ctx = Context::default();
    let mut a = bridge_app(&ctx);
    let mesh = &mut a.editor.scene.active_mut().unwrap().mesh;
    for x in [-4., 5.] {
        let start = mesh.vertices.len() as u32;
        for (dx, y) in [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)] {
            mesh.vertices.push(DVec3::new(x + dx, y, 0.));
        }
        let mut face = mesh.faces[0].clone();
        face.vertices = (start..start + 4).collect();
        mesh.faces.push(face);
    }
    a.camera.distance = 20.;
    a.selection_preferences.select_through = true;
    a.execute("bridge segments 2");
    draw(&mut a, &ctx, SIZE, vec![]);
    let empty = a.viewport_rect.min + vec2(60., 120.);
    assert!(a.pick_component(empty, a.viewport_rect).is_none());
    drag(&mut a, &ctx, empty, Vec2::ZERO, Modifiers::NONE);
    assert!(a.editor.bridge_result_live(), "{}", a.status);
    assert_eq!(faces(&a), 10);
    let first = a.editor.scene.active().unwrap().mesh.clone();

    let picks = [-4., 5.].map(|x| {
        let (at, _) = a
            .camera
            .project(DVec3::new(x, 0., 0.), a.viewport_rect)
            .unwrap();
        let Some((_, Component::Polygon(face))) = a.pick_component(at, a.viewport_rect) else {
            panic!("no polygon at {at:?}");
        };
        (at, face)
    });
    for ((at, _), mods) in picks.into_iter().zip([Modifiers::NONE, Modifiers::SHIFT]) {
        for event in [
            Event::PointerMoved(at),
            pointer(at, true, mods),
            pointer(at, false, mods),
        ] {
            crate::tests::draw_held(&mut a, &ctx, SIZE, vec![event], mods);
        }
        assert!(a.editor.session.bridge.is_some(), "{}", a.status);
    }
    assert_eq!(
        a.editor.scene.selection.faces.as_slice(),
        &[picks[0].1, picks[1].1]
    );
    assert_eq!(a.editor.scene.active().unwrap().mesh, first);
    assert!(!a.editor.bridge_result_live());
    assert_eq!(
        a.editor.session.bridge.as_ref().unwrap().requested.segments,
        2
    );

    drag(&mut a, &ctx, empty, Vec2::ZERO, Modifiers::NONE);
    assert!(a.editor.bridge_result_live(), "{}", a.status);
    assert_eq!(faces(&a), 16);
}

/// After the click, a drag and a typed value reshape the same bridge in
/// one undo step; Undo takes it back to the two quads.
#[test]
fn values_reshape_the_live_bridge_in_one_step() {
    let ctx = Context::default();
    let mut a = bridge_app(&ctx);
    let before = a.editor.scene.clone();
    click(&mut a, &ctx);
    let at = a.viewport_rect.center();
    drag(&mut a, &ctx, at, vec2(40., 0.), Modifiers::NONE);
    assert_eq!(
        a.editor.session.bridge.as_ref().unwrap().requested.segments,
        3
    );
    // Four sides, three segments: twelve bridge polygons.
    assert_eq!(faces(&a), 12, "{}", a.status);
    a.execute("bridge segments 1");
    assert_eq!(faces(&a), 4, "{}", a.status);
    assert_eq!(a.editor.history.undo.len(), 1);
    assert!(a.editor.bridge_result_live());
    a.execute("undo");
    assert_eq!(
        a.editor.scene.active().unwrap().mesh,
        before.active().unwrap().mesh
    );
    assert!(!a.editor.bridge_result_live());
}

/// #1475, mouse-down rule (the maintainer, 2026-12-15): the press of a
/// drag bridges at once and the drag sets Segments on that bridge, one
/// undo step; before, a drag only changed the panel.
#[test]
fn a_drag_bridges_on_the_press_and_sets_segments() {
    let ctx = Context::default();
    let mut a = bridge_app(&ctx);
    let at = a.viewport_rect.center();
    drag(&mut a, &ctx, at, vec2(40., 0.), Modifiers::NONE);
    assert_eq!(
        a.editor.session.bridge.as_ref().unwrap().requested.segments,
        3
    );
    assert_eq!(faces(&a), 12, "{}", a.status);
    assert_eq!(a.editor.history.undo.len(), 1);
    assert!(a.editor.bridge_result_live());
}

/// Two polygons on one flat strip give a flat bridge at 0 segments, which
/// the press can't make. The drag makes it once its segments curve it; it
/// used to stay hidden until Apply.
#[test]
fn a_drag_bridges_once_its_segments_allow_it() {
    let ctx = Context::default();
    let mut a = bridge_app(&ctx);
    let m = &mut a.editor.scene.active_mut().unwrap().mesh;
    m.vertices = vec![
        DVec3::new(0., 0., 0.),
        DVec3::new(1., 0., 0.),
        DVec3::new(1., 1., 0.),
        DVec3::new(0., 1., 0.),
        DVec3::new(0., 3., 0.),
        DVec3::new(1., 3., 0.),
        DVec3::new(1., 4., 0.),
        DVec3::new(0., 4., 0.),
    ];
    m.faces[1].vertices = vec![4, 5, 6, 7];
    let mut p = a.editor.session.bridge.as_ref().unwrap().requested;
    p.mode = operandi_core::BridgeMode::Curve;
    p.segments = 0;
    p.tension = 1.;
    a.run(Command::ConfigureBridge(p));
    let at = a.viewport_rect.center();
    click(&mut a, &ctx);
    assert!(!a.editor.bridge_result_live(), "0 segments can't bridge");
    assert!(a.editor.history.undo.is_empty());
    drag(&mut a, &ctx, at, vec2(113., 0.), Modifiers::NONE);
    assert!(a.editor.bridge_result_live(), "{}", a.status);
    assert!(faces(&a) > 2);
    assert_eq!(a.editor.history.undo.len(), 1);
}

/// A press that wanders past the click slop still bridges (it used to do
/// nothing: neither a click nor a drag that applied).
#[test]
fn a_wobbly_click_still_bridges() {
    let ctx = Context::default();
    let mut a = bridge_app(&ctx);
    let at = a.viewport_rect.center();
    drag(&mut a, &ctx, at, vec2(5., 0.), Modifiers::NONE);
    assert!(a.editor.bridge_result_live(), "{}", a.status);
    assert_eq!(a.editor.history.undo.len(), 1);
}

/// Q keeps the live bridge and ends the tool; Cancel takes the live
/// bridge back with its undo step.
#[test]
fn drop_keeps_and_cancel_removes_the_live_bridge() {
    let ctx = Context::default();
    let mut a = bridge_app(&ctx);
    let before = a.editor.scene.clone();
    click(&mut a, &ctx);
    let applied = a.editor.scene.clone();
    a.execute("tool.drop");
    assert!(a.editor.session.bridge.is_none());
    assert_eq!(a.editor.scene, applied);
    assert_eq!(a.editor.history.undo.len(), 1);

    let mut b = bridge_app(&ctx);
    click(&mut b, &ctx);
    b.run(Command::Cancel);
    assert!(b.editor.session.bridge.is_none());
    assert_eq!(b.editor.scene, before);
    assert!(b.editor.history.undo.is_empty());
}

/// With only one polygon selected the click changes nothing; Bridge stays
/// on and the status line says why.
#[test]
fn a_click_that_cannot_bridge_keeps_the_tool() {
    let ctx = Context::default();
    let mut a = bridge_app(&ctx);
    a.editor.scene.selection.faces = vec![0].into();
    let before = a.editor.scene.clone();
    click(&mut a, &ctx);
    assert!(a.editor.session.bridge.is_some());
    assert_eq!(a.editor.scene, before);
    assert!(a.editor.history.undo.is_empty());
    assert!(a.status.starts_with("Bridge: "), "{}", a.status);
}

/// A Shift (or other modified) click neither applies nor selects.
#[test]
fn a_modified_click_does_not_apply() {
    let ctx = Context::default();
    let mut a = bridge_app(&ctx);
    let before = a.editor.scene.clone();
    let at = a.viewport_rect.center();
    drag(&mut a, &ctx, at, Vec2::ZERO, Modifiers::SHIFT);
    assert!(a.editor.session.bridge.is_some());
    assert_eq!(a.editor.scene, before);
    assert!(a.editor.history.undo.is_empty());
}

/// One quad facing the front view, Spike picked.
fn spike_app(ctx: &Context) -> Operandi {
    theme::install(ctx);
    let mut a = Operandi::empty();
    a.editor.dispatch(Command::NewMesh).unwrap();
    a.editor.scene.active_mut().unwrap().mesh = operandi_core::Mesh {
        vertices: vec![
            DVec3::new(-1., -1., 0.),
            DVec3::new(1., -1., 0.),
            DVec3::new(1., 1., 0.),
            DVec3::new(-1., 1., 0.),
        ],
        faces: vec![operandi_core::Face {
            vertices: vec![0, 1, 2, 3],
            uv: None,
            material: "Default".into(),
            smooth: false,
            part: None,
            material_label: None,
        }]
        .into(),
        ..Default::default()
    }
    .into();
    a.camera.view = View::Front;
    a.editor.history.undo.clear();
    a.execute("Spike");
    assert!(a.editor.session.spike.is_some(), "{}", a.status);
    for _ in 0..3 {
        draw(&mut a, ctx, SIZE, vec![]);
    }
    a
}

fn tip(a: &Operandi) -> f64 {
    let m = &a.editor.scene.active().unwrap().mesh;
    m.vertices.iter().map(|v| v.z.abs()).fold(0., f64::max)
}

/// Spike: the click spikes, the tool stays on, a Strength drag reshapes
/// the same spike in one undo step, and a second click spikes again.
#[test]
fn spike_click_applies_and_strength_reshapes_it() {
    let ctx = Context::default();
    let mut a = spike_app(&ctx);
    let before = a.editor.scene.clone();
    click(&mut a, &ctx);
    assert!(a.editor.session.spike.is_some());
    assert_eq!(faces(&a), 4, "{}", a.status);
    assert_eq!(a.editor.history.undo.len(), 1);
    assert!(a.editor.spike_result_live());
    let first = tip(&a);
    let at = a.viewport_rect.center();
    // Right lengthens (Jason, 2026-12-14; was up).
    drag(&mut a, &ctx, at, vec2(100., 0.), Modifiers::NONE);
    assert_eq!(faces(&a), 4);
    assert!(tip(&a) > first + 0.1, "{} -> {}", first, tip(&a));
    assert_eq!(a.editor.history.undo.len(), 1);
    // The whole mesh was the target, so all four triangles spike again.
    click(&mut a, &ctx);
    assert_eq!(faces(&a), 12, "{}", a.status);
    assert_eq!(a.editor.history.undo.len(), 2);
    a.run(Command::Cancel);
    assert_eq!(faces(&a), 4, "Cancel takes back only the live spike");
    a.execute("undo");
    assert_eq!(
        a.editor.scene.active().unwrap().mesh,
        before.active().unwrap().mesh
    );
}

/// Polygon Reduction: the first click only sets the tool up; after a
/// drag reduces the preview, a click keeps it as Apply does and the tool
/// stays armed.
#[test]
fn reduction_click_after_a_drag_applies() {
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = crate::tests::box_app();
    // A one-segment box has only UV-seam points, which Reduction keeps
    // still (they carry more than one UV): the box without UVs.
    let item = a.editor.scene.active_mut().unwrap();
    let mut mesh = operandi_core::Mesh::clone(&item.mesh);
    mesh.uv_maps.clear();
    mesh.attributes = Default::default();
    let faces: Vec<operandi_core::Face> = mesh
        .faces
        .iter()
        .cloned()
        .map(|mut f| {
            f.uv = None;
            f
        })
        .collect();
    mesh.faces = faces.into();
    item.mesh = mesh.into();
    a.camera.view = View::Front;
    a.run(Command::Mode(Mode::Polygon));
    a.editor.history.undo.clear();
    a.execute("tool.set poly.reduct on");
    assert!(a.editor.session.reduction.is_some(), "{}", a.status);
    for _ in 0..3 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    let before = a.editor.scene.clone();
    click(&mut a, &ctx);
    assert!(
        a.editor.session.reduction.as_ref().unwrap().initialized(),
        "{}",
        a.status
    );
    assert_eq!(a.editor.scene, before);
    assert!(a.editor.history.undo.is_empty());
    let at = a.viewport_rect.center();
    drag(&mut a, &ctx, at, vec2(-120., 0.), Modifiers::NONE);
    assert_ne!(a.editor.scene, before, "{}", a.status);
    assert!(a.editor.history.undo.is_empty());
    click(&mut a, &ctx);
    assert_eq!(a.editor.history.undo.len(), 1, "{}", a.status);
    assert!(a.editor.session.reduction.is_some());
    assert_ne!(a.editor.scene, before);
}
