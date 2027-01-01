//! Every tool with the tool falloff, one by one (Greg, 2026-12-29: "some
//! tools, like Spikey, don't let you add a falloff once the tool is
//! active"). A tool that works with a falloff takes one while it is open,
//! at any point: the result is the one it gives when the falloff was there
//! first. A tool that doesn't says so and changes nothing.
//!
//! `setup` matches every tool with no catch-all, so a new tool doesn't
//! compile until it has a row here (or a reason it has none).
use glam::DVec3;
use operandi_core::*;

type Values = fn(&mut Parameters);

/// The mode a tool is used in and values that change the grid.
enum Setup {
    Ready(Mode, Values),
    /// Runs as if there were no falloff, and leaves it on (FET-01, FET-20).
    Ignores(Mode, Values),
    /// Refuses a falloff, whatever its values.
    Refuses,
    /// Works with one, but needs a scene this grid isn't; why, and where
    /// its falloff is tested.
    Elsewhere(#[allow(dead_code)] &'static str),
}

fn setup(tool: Tool) -> Setup {
    use Mode::{Edge, Polygon, Vertex};
    use Setup::{Elsewhere, Ignores, Ready, Refuses};
    match tool {
        Tool::Box | Tool::Sphere | Tool::Cylinder => Elsewhere("draws new points: shape_falloff"),
        Tool::Move | Tool::Transform => Ready(Polygon, |p| p.delta.z = 0.2),
        Tool::Rotate => Ready(Polygon, |p| p.delta.z = 20.),
        Tool::Scale => Ready(Polygon, |p| p.delta = DVec3::splat(1.5)),
        Tool::Tweak => Elsewhere("moves what is grabbed: element_move tests"),
        Tool::Bevel => Ready(Polygon, |p| {
            p.inset = 0.05;
            p.shift = 0.1;
        }),
        Tool::TwistBevel => Ready(Polygon, |p| {
            p.twist_bevel.shift = 0.2;
            p.twist_bevel.inset = 0.02;
        }),
        Tool::Chamfer => Elsewhere("needs bevelled strips: chamfer_edit tests"),
        Tool::Extrude => Ready(Polygon, |p| p.extent = DVec3::Z * 0.1),
        Tool::SmoothShift | Tool::Thicken => Ready(Polygon, |p| p.smooth_shift.offset = 0.1),
        Tool::Inset => Ready(Polygon, |p| p.inset = 0.05),
        Tool::Shift => Ready(Polygon, |p| p.shift = 0.1),
        Tool::EdgeExtend => Ready(Edge, |p| p.delta.z = 0.1),
        Tool::EdgeExtrude => Ready(Edge, |p| {
            p.shift = 0.1;
            p.inset = 0.05;
        }),
        Tool::EdgeCrease => Ready(Edge, |p| p.shift = 0.8),
        Tool::EdgeSlide => Ready(Edge, |p| p.shift = 0.4),
        Tool::EdgeBevel | Tool::EdgeChamfer => Ready(Edge, |p| p.chamfer.offset = 0.05),
        Tool::EdgeRelax => Elsewhere("needs a bevelled corner: edge_relax tests"),
        Tool::VertexBevel => Ready(Vertex, |p| p.inset = 0.05),
        Tool::VertexExtrude => Ready(Vertex, |p| {
            p.shift = 0.1;
            p.inset = 0.05;
        }),
        Tool::VertexMerge => Ready(Vertex, |p| p.shift = 0.6),
        Tool::VertexSlide => Ready(Vertex, |p| {
            p.shift = 0.2;
            p.delta = DVec3::X;
        }),
        Tool::Push => Ready(Polygon, |p| p.shift = 0.1),
        Tool::Smooth => Ready(Vertex, |p| p.smooth.strength = 0.5),
        Tool::Jitter => Ready(Vertex, |p| p.jitter.range = DVec3::splat(0.1)),
        Tool::Quantize => Ready(Vertex, |p| p.quantize.step = DVec3::splat(0.3)),
        Tool::RadialAlign => Ready(Polygon, |p| p.radial_align.weight = 0.8),
        Tool::LinearAlign => Elsewhere("needs a bent run of points: deform_finish"),
        Tool::VertexColor => Elsewhere("needs a picked colour map: color_maps"),
        Tool::Bend => Ready(Polygon, |p| p.bend.angle = 40.),
        Tool::BendBox => Ready(Polygon, |p| p.bend_box.strength = 40.),
        Tool::UvBoxTransform | Tool::UvRelax | Tool::UvPelt => {
            Elsewhere("works on a UV map: uv tests")
        }
        Tool::Kit(_) => Elsewhere("the kit says so in its manifest: kit_tools"),
        Tool::Mirror => Ignores(Polygon, |p| {
            p.duplicate.mirror.center.x = 3.;
            p.duplicate.placed = true;
        }),
        Tool::Array | Tool::RadialArray | Tool::Clone | Tool::ScatterClone | Tool::Lathe => {
            Ignores(Polygon, |p| p.duplicate.placed = true)
        }
        Tool::Symmetrize | Tool::UvProject => Ignores(Polygon, |_| {}),
        Tool::UvUnwrap => Ignores(Polygon, |p| {
            p.uv_unwrap_applied = Some(p.uv_unwrap.clone());
        }),
        Tool::CurveExtrude => Ignores(Polygon, |p| draw_path(&mut p.duplicate.curve_extrude)),
        Tool::CurveClone => Ignores(Polygon, |p| draw_path(&mut p.duplicate.curve_clone)),
        Tool::SketchExtrude => Ignores(Polygon, |p| p.sketch_path = path()),
        Tool::LoopSlice => Ignores(Edge, |_| {}),
        Tool::EdgeSlice => Ignores(Polygon, |p| {
            let half = |a, b| SlicePoint::Edge { a, b, t: 0.5 };
            p.slice.edge_slice.points = vec![half(16, 17), half(23, 24)];
        }),
        Tool::PolygonSlice => Ignores(Polygon, |p| {
            p.slice.polygon_slice.cuts = vec![slice::PlaneCut {
                start: DVec3::new(-2., -0.2, 0.),
                end: DVec3::new(2., -0.2, 0.),
                up: DVec3::Z,
            }];
        }),
        Tool::AxisSlice => Ignores(Polygon, |p| {
            p.slice.axis_slice.number = [2, 0, 0];
            p.slice.axis_slice.started = true;
        }),
        Tool::CurveSlice => Ignores(Polygon, |p| {
            p.slice.curve_slice.plane_normal = DVec3::Z;
            p.slice.curve_slice.cutter.axis = SliceAxis::Z;
            p.slice.curve_slice.points = vec![
                DVec3::new(-2., -0.2, 0.),
                DVec3::new(0., 0.2, 0.),
                DVec3::new(2., -0.2, 0.),
            ];
        }),
        Tool::PrimitiveSlice => Ignores(Polygon, |p| {
            let cut = &mut p.slice.primitive_slice;
            cut.place = Some(ShapePlace::on(DVec3::ZERO, DVec3::Z));
            cut.half_x = 0.4;
            cut.half_y = 0.4;
        }),
        Tool::PolyHaul => Ready(Polygon, |p| p.poly_haul_offset = 0.3),
        Tool::OffsetCut
        | Tool::SmartInset
        | Tool::VertexCreate
        | Tool::VertexTear
        | Tool::UvViewProject
        | Tool::UvPeeler
        | Tool::SymmetryTool
        | Tool::PenSlice
        | Tool::Contour => Refuses,
    }
}

fn path() -> Vec<DVec3> {
    vec![DVec3::ZERO, DVec3::Z, DVec3::new(1., 0., 2.)]
}

fn draw_path(tool: &mut path_tools::PathTool) {
    tool.curve.points = path();
    tool.steps.number = 4;
}

/// 6 x 6 quads on a gentle wave, 0.5 m apart, centred on the origin.
fn grid() -> Mesh {
    let mut m = Mesh::default();
    for j in 0..=6u32 {
        for i in 0..=6u32 {
            let (x, y) = ((f64::from(i) - 3.) * 0.5, (f64::from(j) - 3.) * 0.5);
            m.vertices
                .push(DVec3::new(x, y, 0.1 * (x * 3.).sin() * (y * 2.).cos()));
        }
    }
    for j in 0..6 {
        for i in 0..6 {
            let a = j * 7 + i;
            m.faces.push(Face {
                vertices: vec![a, a + 1, a + 8, a + 7],
                uv: None,
                material: Default::default(),
                part: None,
                material_label: None,
                smooth: false,
            });
        }
    }
    m
}

fn editor(tool: Option<Tool>, mode: Mode) -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = grid().into();
    e.dispatch(Command::Mode(mode)).unwrap();
    let s = &mut e.scene.selection;
    match mode {
        // An open border edge for Extend, two inner ones for the rest.
        Mode::Edge if tool == Some(Tool::EdgeExtend) => s.edges = vec![(2, 3)].into(),
        Mode::Edge => s.edges = vec![(16, 17), (17, 18)].into(),
        Mode::Vertex => s.vertices = vec![16, 17, 18].into(),
        _ => s.faces = vec![14, 15, 20, 21].into(),
    }
    e.history.undo.clear();
    e
}

/// Full on the grid's left, none from x = 0.5 on (the selection's right).
fn linear() -> Falloff {
    Falloff::Linear(LinearFalloff {
        start: DVec3::new(-1.5, 0., 0.),
        end: DVec3::new(0.5, 0., 0.),
        ..Default::default()
    })
}

fn radial() -> Falloff {
    Falloff::Radial(RadialFalloff {
        center: DVec3::new(-0.5, -0.5, 0.),
        size: DVec3::splat(1.2),
        ..Default::default()
    })
}

fn pick(e: &mut Editor) -> Result<()> {
    e.dispatch(Command::SpatialFalloff(Some(linear())))
}

fn stack(e: &mut Editor) -> Result<()> {
    e.dispatch(Command::AddedFalloffs(vec![(radial(), MixMode::Multiply)]))
}

fn mesh(e: &Editor) -> Mesh {
    (*e.scene.active().unwrap().mesh).clone()
}

/// Opens `tool` and gives it its values.
fn run(e: &mut Editor, tool: Tool, values: Values) -> Result<()> {
    e.dispatch(Command::Activate(tool))?;
    let mut p = e.session.live.as_ref().ok_or("not live")?.params.clone();
    values(&mut p);
    e.dispatch(Command::Preview(p))
}

/// Picked, stacked and cleared with the tool open; `Err` says what broke.
fn falloff_while_open(tool: Tool, mode: Mode, values: Values) -> Result<()> {
    let mut e = editor(Some(tool), mode);
    let start = mesh(&e);
    run(&mut e, tool, values)?;
    let plain = mesh(&e);
    if plain == start {
        return Err("its values change nothing here".into());
    }
    // The same with the falloff there first.
    let mut first = editor(Some(tool), mode);
    pick(&mut first)?;
    run(&mut first, tool, values).map_err(|e| format!("falloff first: {e}"))?;

    pick(&mut e).map_err(|e| format!("picking: {e}"))?;
    if mesh(&e) == plain {
        return Err("a falloff picked while open changes nothing".into());
    }
    if mesh(&e) != mesh(&first) {
        return Err("picked while open differs from picked first".into());
    }
    let one = mesh(&e);
    stack(&mut e).map_err(|e| format!("stacking: {e}"))?;
    stack(&mut first)?;
    // Merge only asks whether a weight is above 0 (SSF-06).
    if mesh(&e) == one && tool != Tool::VertexMerge {
        return Err("a second falloff changes nothing".into());
    }
    if mesh(&e) != mesh(&first) {
        return Err("stacked while open differs from picked first".into());
    }
    e.dispatch(Command::SpatialFalloff(None))
        .map_err(|e| format!("clearing: {e}"))?;
    if mesh(&e) != plain {
        return Err("clearing it doesn't bring the full result back".into());
    }
    Ok(())
}

#[test]
fn every_falloff_tool_takes_one_while_it_is_open() {
    let mut failures = Vec::new();
    for tool in Tool::ALL {
        let takes = tool.card().layers.falloff;
        match setup(tool) {
            Setup::Ready(mode, values) => {
                assert!(takes, "{tool:?} is listed as taking a falloff");
                if let Err(e) = falloff_while_open(tool, mode, values) {
                    failures.push(format!("{}: {e}", tool.label()));
                }
            }
            Setup::Ignores(..) => assert!(tool.ignores_falloff() && !takes, "{tool:?}"),
            Setup::Refuses => assert!(!takes, "{tool:?} is listed as refusing a falloff"),
            Setup::Elsewhere(_) => assert!(takes, "{tool:?} is listed as taking a falloff"),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// FET-01, FET-02: with a falloff on, these tools make what they make
/// without one, and the falloff is still there for the next tool.
#[test]
fn the_tools_that_ignore_a_falloff_run_as_if_it_were_off() {
    let mut failures = Vec::new();
    for tool in Tool::ALL {
        let Setup::Ignores(mode, values) = setup(tool) else {
            continue;
        };
        let outcome = (|| {
            let mut plain = editor(Some(tool), mode);
            let start = mesh(&plain);
            run(&mut plain, tool, values)?;
            if mesh(&plain) == start {
                return Err("its values change nothing here".into());
            }
            let mut e = editor(Some(tool), mode);
            pick(&mut e)?;
            stack(&mut e)?;
            run(&mut e, tool, values)?;
            if mesh(&e) != mesh(&plain) {
                return Err("the falloff changed the result".into());
            }
            for editor in [&mut e, &mut plain] {
                editor.dispatch(Command::Drop)?;
            }
            if mesh(&e) != mesh(&plain) {
                return Err("the falloff changed what was kept".into());
            }
            if e.spatial_falloff != Some(linear()) || e.added_falloffs.len() != 1 {
                return Err("the falloff is gone".into());
            }
            Ok(())
        })();
        if let Err(e) = outcome {
            let e: String = e;
            failures.push(format!("{}: {e}", tool.label()));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// FET-01, FET-20: Arc, Tube and Pen draw the same shape with a falloff on.
#[test]
fn arc_tube_and_pen_draw_the_same_under_a_falloff() {
    type Draw = fn(&mut Editor) -> Result<()>;
    let shapes: [(&str, Draw); 3] = [
        ("Arc", |e| {
            e.dispatch(Command::ArmShape(ShapeKind::Arc))?;
            let arc = ArcParameters {
                center: DVec3::X * 4.,
                ..Default::default()
            };
            e.dispatch(Command::ConfigureShape(ShapeParameters::Arc(arc)))
        }),
        ("Tube", |e| {
            e.dispatch(Command::ArmShape(ShapeKind::Tube))?;
            let tube = TubeParameters {
                points: path(),
                ..Default::default()
            };
            e.dispatch(Command::ConfigureShape(ShapeParameters::Tube(tube)))
        }),
        ("Pen", |e| {
            e.dispatch(Command::PenStart)?;
            for at in [DVec3::X * 3., DVec3::X * 4., DVec3::new(4., 1., 0.)] {
                e.dispatch(Command::PenCapture(at))?;
            }
            Ok(())
        }),
    ];
    for (name, draw) in shapes {
        let mut plain = editor(None, Mode::Polygon);
        let mut under = editor(None, Mode::Polygon);
        pick(&mut under).unwrap();
        for e in [&mut plain, &mut under] {
            draw(e).unwrap_or_else(|e| panic!("{name}: {e}"));
        }
        assert!(under.open_tool_ignores_falloff(), "{name}");
        assert!(!under.open_tool_takes_falloff(), "{name}");
        for e in [&mut plain, &mut under] {
            e.dispatch(Command::Drop)
                .unwrap_or_else(|e| panic!("{name}: {e}"));
        }
        assert!(mesh(&plain) != grid(), "{name} drew nothing");
        assert!(mesh(&under) == mesh(&plain), "{name} differs");
        assert_eq!(under.spatial_falloff, Some(linear()), "{name}");
    }
}

/// A tool without a falloff refuses one while it is open: it says why, and
/// neither the falloff nor the mesh changes.
#[test]
fn the_other_tools_refuse_one_and_change_nothing() {
    let mut opened = 0;
    for tool in Tool::ALL.into_iter().filter(|t| !t.card().layers.falloff) {
        let mode = [Mode::Polygon, Mode::Edge, Mode::Vertex]
            .into_iter()
            .find(|&m| tool.card().modes.contains(m))
            .unwrap();
        let mut e = editor(None, mode);
        if e.dispatch(Command::Activate(tool)).is_err() {
            continue;
        }
        opened += 1;
        assert!(!e.open_tool_takes_falloff(), "{tool:?}");
        let before = e.clone();
        let said = pick(&mut e).unwrap_err();
        if tool.ignores_falloff() {
            assert!(said.starts_with(tool_card::IGNORES_FALLOFF), "{said}");
        } else {
            assert_eq!(said, tool_card::falloff_refusal());
        }
        assert!(e == before, "{tool:?} changed something");
    }
    assert!(opened > 15, "only {opened} opened");
}

/// The tools with a session of their own (`active_task.rs`): their menus
/// offer a falloff exactly when picking and stacking one works.
#[test]
fn the_panel_tools_offer_a_falloff_exactly_when_it_works() {
    let tools = [
        ("Spikey", Command::ArmSpike, true),
        ("Cone", Command::ArmCone, true),
        ("Ellipsoid", Command::ArmEllipsoid, true),
        ("Torus", Command::ArmShape(ShapeKind::Torus), true),
        ("Capsule", Command::ArmShape(ShapeKind::Capsule), true),
        ("Arc", Command::ArmShape(ShapeKind::Arc), false),
        ("Tube", Command::ArmShape(ShapeKind::Tube), false),
        ("Text", Command::ArmShape(ShapeKind::Text), false),
        ("Teapot", Command::ArmShape(ShapeKind::Teapot), false),
        ("Bridge", Command::ArmBridge, true),
        ("Polygon Reduction", Command::ArmReduction, false),
    ];
    for (name, arm, takes) in tools {
        let mut e = editor(None, Mode::Polygon);
        e.dispatch(arm).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(e.session.has_active_task(), "{name}");
        assert_eq!(e.open_tool_takes_falloff(), takes, "{name}");
        let picked = pick(&mut e).and_then(|()| stack(&mut e));
        assert_eq!(picked.is_ok(), takes, "{name}: {picked:?}");
        assert_eq!(e.spatial_falloff.is_some(), takes, "{name}");
    }
}

/// Spikey open with four polygons selected and its spikes made.
fn spiked() -> Editor {
    let mut e = editor(None, Mode::Polygon);
    e.dispatch(Command::ArmSpike).unwrap();
    e.dispatch(Command::ConfigureSpike(0.5)).unwrap();
    e.dispatch(Command::Apply).unwrap();
    e
}

/// The spikes as they come out with the falloffs there before Apply.
fn spiked_under(stacked: bool) -> Mesh {
    let mut e = editor(None, Mode::Polygon);
    pick(&mut e).unwrap();
    if stacked {
        stack(&mut e).unwrap();
    }
    e.dispatch(Command::ArmSpike).unwrap();
    e.dispatch(Command::ConfigureSpike(0.5)).unwrap();
    e.dispatch(Command::Apply).unwrap();
    mesh(&e)
}

/// FO-14, UIC-78: a falloff picked, stacked or cleared after the spikes are
/// made reshapes them, and Strength still does after that.
#[test]
fn a_falloff_reshapes_the_live_spikes_in_their_one_step() {
    let mut e = spiked();
    let plain = mesh(&e);
    let steps = e.history.undo.len();
    pick(&mut e).unwrap();
    assert_ne!(mesh(&e), plain);
    assert_eq!(mesh(&e), spiked_under(false));
    stack(&mut e).unwrap();
    assert_eq!(mesh(&e), spiked_under(true));
    assert!(e.spike_result_live());
    let strong = mesh(&e);
    e.dispatch(Command::ConfigureSpike(0.25)).unwrap();
    assert_ne!(mesh(&e), strong);
    e.dispatch(Command::ConfigureSpike(0.5)).unwrap();
    assert_eq!(mesh(&e), strong);
    assert_eq!(e.history.undo.len(), steps);
    e.dispatch(Command::SpatialFalloff(None)).unwrap();
    assert_eq!(mesh(&e), plain);
}

/// Undo takes back the spikes with the falloff that reshaped them, Redo
/// brings both back, and Cancel does what Undo does.
#[test]
fn undo_redo_and_cancel_keep_spikes_and_falloff_together() {
    let mut e = spiked();
    let flat = grid();
    pick(&mut e).unwrap();
    let shaped = mesh(&e);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(mesh(&e).vertices, flat.vertices);
    assert_eq!(e.spatial_falloff, None);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(mesh(&e), shaped);
    assert_eq!(e.spatial_falloff, Some(linear()));

    let mut e = spiked();
    pick(&mut e).unwrap();
    e.dispatch(Command::Cancel).unwrap();
    assert_eq!(mesh(&e).vertices, flat.vertices);
    assert_eq!(e.spatial_falloff, None);
    assert!(e.session.spike.is_none());
}

/// A handle drag sends many edits as one; Esc in the middle puts the
/// falloff and the spikes back, and a finished drag adds no step.
#[test]
fn a_held_falloff_drag_reshapes_spikes_and_can_be_cancelled() {
    let mut e = spiked();
    pick(&mut e).unwrap();
    let before = mesh(&e);
    let steps = e.history.undo.len();
    let moved = |x: f64| {
        Some(Falloff::Linear(LinearFalloff {
            start: DVec3::new(-1.5, 0., 0.),
            end: DVec3::new(x, 0., 0.),
            ..Default::default()
        }))
    };
    assert!(e.begin_falloff_edit());
    e.dispatch(Command::SpatialFalloff(moved(1.))).unwrap();
    let mid = mesh(&e);
    e.dispatch(Command::SpatialFalloff(moved(2.))).unwrap();
    assert!(mid != before && mesh(&e) != mid);
    e.cancel_falloff_edit().unwrap();
    assert_eq!(mesh(&e), before);
    assert_eq!(e.spatial_falloff, Some(linear()));

    assert!(e.begin_falloff_edit());
    e.dispatch(Command::SpatialFalloff(moved(1.))).unwrap();
    e.dispatch(Command::SpatialFalloff(moved(2.))).unwrap();
    e.finish_falloff_edit();
    assert_eq!(e.history.undo.len(), steps);
    assert!(e.spike_result_live());
}
