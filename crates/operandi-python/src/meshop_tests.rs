//! Python Mesh Ops on the embedded interpreter (operandi-core
//! `meshop_python.rs`, meshop.rs here): scripts in a mesh stack, the
//! sandbox, errors with tracebacks, the time limit, the presets.
use super::*;
use operandi_core::Command;
use operandi_core::mesh_stack::OpStatus;
use operandi_core::mesh_stack_editor::OpRef;
use operandi_core::meshop_python::{self as py, PYTHON_MESHOP, PyOpValues};

/// An editor with a unit cube, active, and a Python Mesh Op on it.
pub(crate) fn cube_with_op() -> (Editor, OpRef) {
    install_meshop_engine();
    let mut e = Editor::default();
    operandi_core::command_line::run_line(&mut e, "mesh.new")
        .expect("mesh.new is headless")
        .expect("mesh.new");
    let item = e.scene.selection.item.expect("the new mesh is active");
    e.set_mesh_data(
        None,
        vec![
            [-0.5, -0.5, -0.5],
            [0.5, -0.5, -0.5],
            [0.5, 0.5, -0.5],
            [-0.5, 0.5, -0.5],
            [-0.5, -0.5, 0.5],
            [0.5, -0.5, 0.5],
            [0.5, 0.5, 0.5],
            [-0.5, 0.5, 0.5],
        ],
        Some(vec![
            vec![0, 3, 2, 1],
            vec![4, 5, 6, 7],
            vec![0, 1, 5, 4],
            vec![2, 3, 7, 6],
            vec![1, 2, 6, 5],
            vec![0, 4, 7, 3],
        ]),
    )
    .unwrap();
    e.dispatch(Command::MeshOpCreate(PYTHON_MESHOP.into()))
        .unwrap();
    let op = e.scene.item(item).unwrap().mesh_stack.as_ref().unwrap().ops[0].id;
    (e, OpRef { item, op })
}

/// Sets the op's code (approved unless `approve` is false) with the
/// channels its header declares.
pub(crate) fn set(e: &mut Editor, r: OpRef, code: &str, approve: bool) {
    let mut v = PyOpValues::default();
    py::add_declared(&mut v, code);
    v.code = code.into();
    if approve {
        v.trust = py::trust_token(code);
    }
    let serde_json::Value::Object(values) = v.to_value() else {
        unreachable!()
    };
    e.dispatch(Command::MeshOpSet { op: r, values }).unwrap();
}

/// Held for reading while a test runs a script, and for writing by the
/// one test that shortens the time limit for every script: a script queued
/// behind its looping one gave up after three times the short limit on a
/// busy machine ("an earlier mesh op script is still running").
static SHORT_LIMIT: std::sync::RwLock<()> = std::sync::RwLock::new(());

/// The stack's result and the op's status.
pub(crate) fn evaluate(e: &Editor, r: OpRef) -> (operandi_core::Mesh, OpStatus) {
    let _turn = SHORT_LIMIT
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    evaluate_now(e, r)
}

/// [`evaluate`] for the test already holding [`SHORT_LIMIT`].
fn evaluate_now(e: &Editor, r: OpRef) -> (operandi_core::Mesh, OpStatus) {
    let item = e.scene.item(r.item).unwrap();
    let ev = e.mesh_stack.current(&e.scene, item).unwrap();
    (ev.mesh.to_owned_value(), ev.statuses[0].clone())
}

fn failed(status: &OpStatus) -> &str {
    match status {
        OpStatus::Failed(why) => why,
        other => panic!("expected a failure, got {other:?}"),
    }
}

#[test]
fn the_pyramid_preset_builds_a_closed_pyramid_facing_out() {
    let (mut e, r) = cube_with_op();
    set(&mut e, r, py::preset("Pyramid").unwrap().code, true);
    let (mesh, status) = evaluate(&e, r);
    assert!(matches!(status, OpStatus::Ok), "{status:?}");
    assert_eq!((mesh.vertices.len(), mesh.faces.len()), (5, 5));
    // Every polygon faces away from the middle (Newell normal).
    // The zero vector, without naming the vector type (glam isn't a
    // dependency here).
    let zero = mesh.vertices[0] * 0.0;
    let centre = mesh.vertices.iter().fold(zero, |a, b| a + *b) / 5.0;
    for f in mesh.faces.iter() {
        let pts: Vec<_> = f
            .vertices
            .iter()
            .map(|&i| mesh.vertices[i as usize])
            .collect();
        let mut n = zero;
        for (a, b) in pts.iter().zip(pts.iter().cycle().skip(1)) {
            n += a.cross(*b);
        }
        let mid = pts.iter().fold(zero, |a, b| a + *b) / pts.len() as f64;
        assert!(
            n.dot(mid - centre) > 0.0,
            "polygon {:?} faces in",
            f.vertices
        );
    }
    // Channels change the result.
    let mut v = PyOpValues::read(
        &e.scene
            .item(r.item)
            .unwrap()
            .mesh_stack
            .as_ref()
            .unwrap()
            .ops[0]
            .kind
            .values(),
    )
    .unwrap();
    v.channels
        .iter_mut()
        .find(|c| c.name == "sides")
        .unwrap()
        .value = 6.into();
    let serde_json::Value::Object(values) = v.to_value() else {
        unreachable!()
    };
    e.dispatch(Command::MeshOpSet { op: r, values }).unwrap();
    let (mesh, _) = evaluate(&e, r);
    assert_eq!((mesh.vertices.len(), mesh.faces.len()), (7, 7));
}

#[test]
fn an_unapproved_script_does_not_run_and_passes_the_input_through() {
    let (mut e, r) = cube_with_op();
    set(&mut e, r, py::preset("Pyramid").unwrap().code, false);
    let (mesh, status) = evaluate(&e, r);
    assert_eq!(failed(&status), py::NOT_APPROVED);
    assert_eq!(mesh.vertices.len(), 8, "the cube passes through");
}

#[test]
fn a_python_error_fails_the_op_with_its_traceback() {
    let (mut e, r) = cube_with_op();
    let code = "def run(mesh, channels):\n    x = 1\n    return mesh.points[99]\n";
    set(&mut e, r, code, true);
    let (mesh, status) = evaluate(&e, r);
    let why = failed(&status);
    assert!(why.contains("line 3"), "{why}");
    assert!(why.contains("return mesh.points[99]"), "{why}");
    assert!(why.contains("IndexError"), "{why}");
    assert_eq!(mesh.vertices.len(), 8);
    // A missing channel names the ones there are.
    set(
        &mut e,
        r,
        "def run(mesh, channels):\n    return channels['size']\n",
        true,
    );
    let why = failed(&evaluate(&e, r).1).to_owned();
    assert!(why.contains("no channel 'size'"), "{why}");
    // A wrong return type says what run must return.
    set(&mut e, r, "def run(mesh, channels):\n    return 5\n", true);
    let why = failed(&evaluate(&e, r).1).to_owned();
    assert!(why.contains("run must return a Mesh"), "{why}");
    // A polygon through a point that isn't there.
    set(
        &mut e,
        r,
        "def run(mesh, channels):\n    return Mesh([(0,0,0)], [[0, 1, 2]])\n",
        true,
    );
    let why = failed(&evaluate(&e, r).1).to_owned();
    assert!(why.contains("polygon 0 names point 1"), "{why}");
}

#[test]
fn each_run_is_logged_with_what_it_printed_and_the_line_it_failed_on() {
    use operandi_core::meshop_python_log::LogKind;
    let (mut e, r) = cube_with_op();
    let code = "def run(mesh, channels):\n    print('before')\n    return mesh.points[99]\n";
    set(&mut e, r, code, true);
    let (_, status) = evaluate(&e, r);
    let why = failed(&status);
    assert!(
        why.contains("IndexError") && why.ends_with("before"),
        "{why}"
    );
    let log = e.mesh_stack.script_log(r.item, r.op).unwrap();
    let entries: Vec<_> = log.entries().cloned().collect();
    // Applying the script may evaluate the stack too; a run that prints
    // and fails the same way again only counts up its entries.
    let runs = log.runs;
    assert!(runs >= 1);
    assert_eq!(
        entries.iter().map(|x| (x.kind, x.line)).collect::<Vec<_>>(),
        [(LogKind::Printed, None), (LogKind::Error, Some(3))]
    );
    assert_eq!(entries[0].text, "before");
    assert!(!entries[1].text.contains("before"));
    assert_eq!(log.last_error_line(), Some(3));
    // A cached result is no new run.
    evaluate(&e, r);
    assert_eq!(e.mesh_stack.script_log(r.item, r.op).unwrap().runs, runs);
    // A refused script names its line too.
    set(
        &mut e,
        r,
        "import os\ndef run(mesh, channels):\n    return mesh\n",
        true,
    );
    evaluate(&e, r);
    let log = e.mesh_stack.script_log(r.item, r.op).unwrap();
    assert_eq!(log.last_error_line(), Some(1));
    // A good run ends the error; Clear empties the log, not the count.
    set(
        &mut e,
        r,
        "def run(mesh, channels):\n    print('fine')\n",
        true,
    );
    evaluate(&e, r);
    let log = e.mesh_stack.script_log(r.item, r.op).unwrap();
    assert!(log.runs > runs);
    assert_eq!(log.last_error_line(), None);
    let runs = log.runs;
    assert_eq!(log.entries().last().unwrap().text, "fine");
    e.mesh_stack.clear_script_log(r.item, r.op);
    let log = e.mesh_stack.script_log(r.item, r.op).unwrap();
    assert!(log.is_empty() && log.runs == runs);
}

#[test]
fn the_sandbox_refuses_files_processes_and_dunders() {
    let (mut e, r) = cube_with_op();
    for (code, says) in [
        (
            "import os\ndef run(mesh, channels):\n    pass\n",
            "import 'os'",
        ),
        (
            "from subprocess import run as r\ndef run(mesh, channels):\n    pass\n",
            "subprocess",
        ),
        (
            "def run(mesh, channels):\n    open('/tmp/x', 'w')\n",
            "open() isn't available",
        ),
        (
            "def run(mesh, channels):\n    return ().__class__.__bases__\n",
            "double underscores",
        ),
        (
            "def run(mesh, channels):\n    eval('1')\n",
            "eval() isn't available",
        ),
        (
            "def run(mesh, channels):\n    return '{0.__class__}'.format(mesh)\n",
            "format templates",
        ),
        // A dynamic import is refused when it runs.
        (
            "def run(mesh, channels):\n    m = __import__\n",
            "double underscores",
        ),
    ] {
        let report = py::check(code).unwrap();
        assert!(
            report
                .issues
                .iter()
                .any(|i| i.is_error() && i.message.contains(says)),
            "{code}: {:?}",
            report.issues
        );
        set(&mut e, r, code, true);
        let why = failed(&evaluate(&e, r).1).to_owned();
        assert!(why.contains(says), "{code}: {why}");
    }
    // Allowed modules import; the guard refuses others at run time too.
    let code =
        "import math, random, itertools, json\ndef run(mesh, channels):\n    print(math.pi)\n";
    assert!(py::check(code).unwrap().issues.is_empty());
    set(&mut e, r, code, true);
    let (_, status) = evaluate(&e, r);
    match status {
        OpStatus::Noted(notes) => assert!(notes[0].text.starts_with("Printed: 3.14"), "{notes:?}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_script_without_run_or_with_bad_syntax_is_refused_by_the_check() {
    // The check runs on the shared engine: install it here rather than
    // count on another test having done so first.
    install_meshop_engine();
    let r = py::check("x = 1\n").unwrap();
    assert!(
        r.issues
            .iter()
            .any(|i| i.message.contains("defines no run")),
        "{r:?}"
    );
    let r = py::check("def run(mesh, channels)\n    pass\n").unwrap();
    assert_eq!(r.issues[0].line, Some(1));
    assert!(r.issues[0].message.starts_with("syntax error"), "{r:?}");
    let r = py::check("def run(mesh):\n    pass\n").unwrap();
    assert!(
        r.issues.iter().any(|i| i.message.contains("two arguments")),
        "{r:?}"
    );
    // The channels a script reads are found.
    let r =
        py::check("def run(mesh, channels):\n    a = channels['size'] + channels.get('gap', 0)\n")
            .unwrap();
    assert_eq!(r.channels_used, ["size", "gap"]);
}

#[test]
fn a_script_that_loops_for_ever_is_stopped() {
    let (mut e, r) = cube_with_op();
    let _alone = SHORT_LIMIT
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    meshop::set_time_limit(std::time::Duration::from_millis(500));
    set(
        &mut e,
        r,
        "def run(mesh, channels):\n    while True:\n        pass\n",
        true,
    );
    let (mesh, status) = evaluate_now(&e, r);
    meshop::set_time_limit(std::time::Duration::from_secs(10));
    assert!(failed(&status).contains("ran too long"), "{status:?}");
    assert_eq!(mesh.vertices.len(), 8);
    // Asking again doesn't run it again: the failure is kept.
    let runs = e.mesh_stack.op_runs();
    assert!(failed(&evaluate_now(&e, r).1).contains("ran too long"));
    assert_eq!(e.mesh_stack.op_runs(), runs);
    // The thread is free again for the next script.
    set(&mut e, r, py::preset("Pyramid").unwrap().code, true);
    assert!(matches!(evaluate_now(&e, r).1, OpStatus::Ok));
}

#[test]
fn a_deformer_keeps_the_polygons_and_their_materials() {
    let (mut e, r) = cube_with_op();
    let before = e.scene.item(r.item).unwrap().mesh.open().clone();
    set(&mut e, r, py::preset("Jitter").unwrap().code, true);
    let (mesh, status) = evaluate(&e, r);
    assert!(matches!(status, OpStatus::Ok), "{status:?}");
    assert_eq!(mesh.faces, before.faces);
    assert_ne!(mesh.vertices, before.vertices);
    let moved = mesh
        .vertices
        .iter()
        .zip(&before.vertices)
        .map(|(a, b)| (*a - *b).abs().max_element())
        .fold(0.0, f64::max);
    assert!(moved <= 0.02 + 1e-12, "{moved}");
}

#[test]
fn every_preset_passes_the_check_and_runs_on_a_cube() {
    // Presets such as Jiggle Follow keep state in the shared store that
    // meshop_history_tests use; take their turn so neither wipes the other's.
    let _turn = crate::meshop_history_tests::lock();
    let (mut e, r) = cube_with_op();
    for p in py::presets() {
        let report = py::check(p.code).unwrap();
        assert!(report.issues.is_empty(), "{}: {:?}", p.name, report.issues);
        // Every channel it reads is declared.
        let (declared, _) = py::declared_channels(p.code);
        for used in &report.channels_used {
            assert!(
                declared.iter().any(|d| &d.name == used),
                "{}: {used} isn't declared",
                p.name
            );
        }
        set(&mut e, r, p.code, true);
        let (mesh, status) = evaluate(&e, r);
        // Presets that need an input item say so and pass the cube on.
        assert!(
            !matches!(status, OpStatus::Failed(_)),
            "{}: {status:?}",
            p.name
        );
        assert!(!mesh.faces.is_empty(), "{}", p.name);
    }
    // Fish Scales: 4 rows of 4 and 5 staggered, on each of 6 quads, plus the cube.
    set(&mut e, r, py::preset("Fish Scales").unwrap().code, true);
    let (mesh, _) = evaluate(&e, r);
    assert_eq!(mesh.faces.len(), 6 + 6 * (4 + 5 + 4 + 5));
    assert!(mesh.faces.iter().any(|f| f.material == "Scales"));
}

#[test]
fn the_wave_preset_follows_the_scene_time() {
    let (mut e, r) = cube_with_op();
    set(&mut e, r, py::preset("Wave").unwrap().code, true);
    let (at0, _) = evaluate(&e, r);
    e.scene.time.current = operandi_core::time_tick::Tick::from_seconds(0.25);
    let (later, status) = evaluate(&e, r);
    assert!(matches!(status, OpStatus::Ok), "{status:?}");
    assert_ne!(at0.vertices, later.vertices);
}

// ---- what a script sees besides points and polygons (meshop_python_data.rs) ----

/// Sets the op's values from `v`.
pub(crate) fn put(e: &mut Editor, r: OpRef, v: &PyOpValues) {
    let serde_json::Value::Object(values) = v.to_value() else {
        unreachable!()
    };
    e.dispatch(Command::MeshOpSet { op: r, values }).unwrap();
}

/// The op's values.
pub(crate) fn values_of(e: &Editor, r: OpRef) -> PyOpValues {
    let item = e.scene.item(r.item).unwrap();
    let op = item
        .mesh_stack
        .as_ref()
        .unwrap()
        .ops
        .iter()
        .find(|o| o.id == r.op)
        .unwrap();
    PyOpValues::read(&op.kind.values()).unwrap()
}

#[test]
fn the_selection_input_reaches_the_script() {
    use operandi_core::mesh_stack_editor::SelOpEdit;
    use operandi_core::meshop_selection::{SelKind, SelOp};
    let (mut e, r) = cube_with_op();
    set(
        &mut e,
        r,
        "def run(mesh, channels):\n    print(mesh.selected, len(mesh.selection()))\n",
        true,
    );
    // No Selection rows: the whole mesh.
    match evaluate(&e, r).1 {
        OpStatus::Noted(n) => assert_eq!(n[0].text, "Printed: None 6"),
        other => panic!("{other:?}"),
    }
    e.dispatch(Command::MeshOpSelOp {
        op: r,
        edit: SelOpEdit::Add(SelOp::new(SelKind::Index {
            index: "0,2".into(),
            made_on: None,
        })),
    })
    .unwrap();
    match evaluate(&e, r).1 {
        OpStatus::Noted(n) => assert_eq!(n[0].text, "Printed: [0, 2] 2"),
        other => panic!("{other:?}"),
    }
    // Flip Poly with nothing picked turns the whole closed cube round:
    // still a valid mesh, every polygon reversed.
    let (mut e, r) = cube_with_op();
    let before = e.scene.item(r.item).unwrap().mesh.open().clone();
    set(&mut e, r, py::preset("Flip Poly").unwrap().code, true);
    let (mesh, status) = evaluate(&e, r);
    assert!(matches!(status, OpStatus::Ok), "{status:?}");
    for (a, b) in mesh.faces.iter().zip(before.faces.iter()) {
        let reversed: Vec<u32> = b.vertices.iter().rev().copied().collect();
        assert_eq!(a.vertices, reversed);
    }
}

#[test]
fn every_map_kind_is_written_and_read_back_by_the_next_op() {
    let (mut e, r) = cube_with_op();
    set(&mut e, r, py::preset("Vertex Maps").unwrap().code, true);
    let (mesh, status) = evaluate(&e, r);
    assert!(matches!(status, OpStatus::Ok), "{status:?}");
    let a = &mesh.attributes;
    assert_eq!(a.point_weights["Height"].len(), 8);
    assert_eq!(
        a.point_weights["Height"]
            .values()
            .cloned()
            .fold(0.0, f64::max),
        1.0
    );
    assert_eq!(a.point_colors["Normal Color"].len(), 8);
    assert_eq!(a.relative_morphs["Inflate"].len(), 8);
    assert_eq!(mesh.uv_maps["Top View"].len(), 6);
    assert!(
        mesh.uv_maps["Top View"]
            .iter()
            .all(|p| p.len() == 4 && p.iter().all(Option::is_some))
    );
    assert_eq!(a.creases.len(), 12, "every cube edge");
    assert!(mesh.validate().is_ok());
    // A second op reads them back, and writes kinds and parts.
    e.dispatch(Command::MeshOpCreate(PYTHON_MESHOP.into()))
        .unwrap();
    let ops = &e
        .scene
        .item(r.item)
        .unwrap()
        .mesh_stack
        .as_ref()
        .unwrap()
        .ops;
    let second = OpRef {
        item: r.item,
        op: ops[1].id,
    };
    let code = "def run(mesh, channels):\n    print(len(mesh.weights['Height']), len(mesh.uvs['Top View']), len(mesh.creases))\n    mesh.kinds = ['subdiv'] * len(mesh.polygons)\n    mesh.parts[0] = 'Lid'\n    del mesh.colors['Normal Color']\n";
    set(&mut e, second, code, true);
    let item = e.scene.item(r.item).unwrap();
    let ev = e.mesh_stack.current(&e.scene, item).unwrap();
    match &ev.statuses[1] {
        OpStatus::Noted(n) => assert_eq!(n[0].text, "Printed: 8 6 12"),
        other => panic!("{other:?}"),
    }
    let mesh = &ev.mesh;
    assert!(
        mesh.attributes
            .representations
            .iter()
            .all(|r| *r == operandi_core::PolygonRepresentation::Subdivs)
    );
    assert_eq!(mesh.faces[0].part.as_deref(), Some("Lid"));
    assert!(
        !mesh.attributes.point_colors.contains_key("Normal Color"),
        "dropped"
    );
    assert!(
        mesh.attributes.point_weights.contains_key("Height"),
        "left as it was"
    );
}

#[test]
fn a_bad_map_is_an_error_naming_it() {
    let (mut e, r) = cube_with_op();
    set(
        &mut e,
        r,
        "def run(mesh, channels):\n    mesh.weights['w'] = {99: 1.0}\n",
        true,
    );
    let why = failed(&evaluate(&e, r).1).to_owned();
    assert!(why.contains("weight map “w” names point 99"), "{why}");
    set(
        &mut e,
        r,
        "def run(mesh, channels):\n    mesh.kinds[0] = 'blob'\n",
        true,
    );
    let why = failed(&evaluate(&e, r).1).to_owned();
    assert!(why.contains("“blob” isn't a polygon kind"), "{why}");
}

#[test]
fn the_falloff_reaches_the_script_and_weighs_moved_points() {
    use operandi_core::meshop_tool_chain::{FalloffEdit, FalloffKind};
    let (mut e, r) = cube_with_op();
    set(&mut e, r, py::preset("Falloff Weight").unwrap().code, true);
    // Without a falloff every point gets Strength.
    let (mesh, _) = evaluate(&e, r);
    assert!(
        mesh.attributes.point_weights["Falloff"]
            .values()
            .all(|&w| w == 1.0)
    );
    e.dispatch(Command::MeshOpFalloff(Box::new(FalloffEdit::Add {
        op: r,
        kind: FalloffKind::Linear,
    })))
    .unwrap();
    let (mesh, status) = evaluate(&e, r);
    assert!(matches!(status, OpStatus::Ok), "{status:?}");
    let w: Vec<f64> = mesh.attributes.point_weights["Falloff"]
        .values()
        .copied()
        .collect();
    assert!(w.iter().any(|&x| x < 0.999), "the falloff shapes it: {w:?}");
    // A script that moves points is weighed like a deformer.
    set(
        &mut e,
        r,
        "def run(mesh, channels):\n    mesh.points = [(x, y + 1.0, z) for x, y, z in mesh.points]\n",
        true,
    );
    let (mesh, _) = evaluate(&e, r);
    let base = e.scene.item(r.item).unwrap().mesh.open().clone();
    let moved: Vec<f64> = mesh
        .vertices
        .iter()
        .zip(&base.vertices)
        .map(|(a, b)| a.y - b.y)
        .collect();
    assert!(moved.iter().any(|&m| m < 0.999), "weighed: {moved:?}");
}

/// A second mesh item holding an open polyline along X, from 0 to 4.
fn rail(e: &mut Editor) -> u64 {
    operandi_core::command_line::run_line(e, "mesh.new")
        .unwrap()
        .unwrap();
    let id = e.scene.selection.item.unwrap();
    let attributes = operandi_core::MeshAttributes {
        representations: vec![operandi_core::PolygonRepresentation::Polyline {
            closed: false,
            curve: operandi_core::CurveKind::Line,
        }],
        ..Default::default()
    };
    let mesh = operandi_core::Mesh {
        vertices: (0..5)
            .map(|i| glam::DVec3::new(i as f64, 0.0, 0.0))
            .collect(),
        faces: operandi_core::Shared::new(vec![operandi_core::Face {
            vertices: (0..5).collect(),
            uv: None,
            material: "Default".into(),
            smooth: true,
            part: None,
            material_label: None,
        }]),
        attributes: operandi_core::Shared::new(attributes),
        ..Default::default()
    };
    e.scene.item_mut(id).unwrap().mesh = mesh.into();
    id
}

#[test]
fn input_items_reach_the_script_in_this_items_space() {
    let (mut e, r) = cube_with_op();
    let line = rail(&mut e);
    let mut v = values_of(&e, r);
    v.sources = vec![line];
    put(&mut e, r, &v);
    set_keep_sources(
        &mut e,
        r,
        "def run(mesh, channels):\n    i = inputs[0]\n    print(i.name, len(i.points), i.kinds[0], len(i.lines()))\n",
    );
    let item = e.scene.item(r.item).unwrap();
    let ev = e.mesh_stack.current(&e.scene, item).unwrap();
    match &ev.statuses[0] {
        OpStatus::Noted(n) => assert!(n[0].text.ends_with(" 5 line 1"), "{n:?}"),
        other => panic!("{other:?}"),
    }
    // Curve Deform lays the cube along the line: still 8 points and 6
    // polygons, now spanning the line's 4 m (Fit).
    set_keep_sources(&mut e, r, py::preset("Curve Deform").unwrap().code);
    let (mesh, status) = evaluate(&e, r);
    assert!(
        matches!(status, OpStatus::Ok | OpStatus::Noted(_)),
        "{status:?}"
    );
    let xs: Vec<f64> = mesh.vertices.iter().map(|p| p.x).collect();
    let span =
        xs.iter().cloned().fold(f64::MIN, f64::max) - xs.iter().cloned().fold(f64::MAX, f64::min);
    assert!((span - 4.0).abs() < 1e-9, "{span}");
    assert_eq!(mesh.faces.len(), 6);
    // Rail Curve: 8 copies of the cube along it.
    set_keep_sources(&mut e, r, py::preset("Rail Curve").unwrap().code);
    let (mesh, _) = evaluate(&e, r);
    assert_eq!((mesh.vertices.len(), mesh.faces.len()), (64, 48));
}

#[test]
fn replicator_merge_puts_the_input_on_every_point() {
    let (mut e, r) = cube_with_op();
    // The cube copies itself onto a second cube's points: use another
    // item as the source.
    let (_, other) = {
        operandi_core::command_line::run_line(&mut e, "mesh.new")
            .unwrap()
            .unwrap();
        let id = e.scene.selection.item.unwrap();
        e.set_mesh_data(
            None,
            vec![[0., 0., 0.], [0.1, 0., 0.], [0., 0.1, 0.]],
            Some(vec![vec![0, 1, 2]]),
        )
        .unwrap();
        ((), id)
    };
    let mut v = values_of(&e, r);
    v.sources = vec![other];
    put(&mut e, r, &v);
    set_keep_sources(&mut e, r, py::preset("Replicator Merge").unwrap().code);
    let (mesh, status) = evaluate(&e, r);
    assert!(matches!(status, OpStatus::Ok), "{status:?}");
    assert_eq!((mesh.vertices.len(), mesh.faces.len()), (8 + 8 * 3, 6 + 8));
}

/// `set`, keeping the op's input items.
pub(crate) fn set_keep_sources(e: &mut Editor, r: OpRef, code: &str) {
    let mut v = values_of(e, r);
    py::add_declared(&mut v, code);
    v.code = code.into();
    v.trust = py::trust_token(code);
    put(e, r, &v);
}

#[test]
fn the_matrix_preset_moves_only_the_selected_polygons_points() {
    use operandi_core::mesh_stack_editor::SelOpEdit;
    use operandi_core::meshop_selection::{SelKind, SelOp};
    let (mut e, r) = cube_with_op();
    set(&mut e, r, py::preset("Matrix").unwrap().code, true);
    e.dispatch(Command::MeshOpSelOp {
        op: r,
        edit: SelOpEdit::Add(SelOp::new(SelKind::Index {
            index: "1".into(),
            made_on: None,
        })),
    })
    .unwrap();
    let mut v = values_of(&e, r);
    v.channels
        .iter_mut()
        .find(|c| c.name == "move")
        .unwrap()
        .value = serde_json::json!([0.0, 0.0, 1.0]);
    put(&mut e, r, &v);
    let base = e.scene.item(r.item).unwrap().mesh.open().clone();
    let (mesh, status) = evaluate(&e, r);
    assert!(matches!(status, OpStatus::Ok), "{status:?}");
    let picked = &base.faces[1].vertices;
    for (i, (a, b)) in mesh.vertices.iter().zip(&base.vertices).enumerate() {
        let dz = a.z - b.z;
        if picked.contains(&(i as u32)) {
            assert!((dz - 1.0).abs() < 1e-12, "point {i}");
        } else {
            assert_eq!(dz, 0.0, "point {i}");
        }
    }
}
