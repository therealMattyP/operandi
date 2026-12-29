//! Python Mesh Ops with `history` and `state` on the embedded interpreter
//! (operandi-core meshop_python_history.rs, meshop_runtime.py here):
//! state carried from frame to frame, reset, scrubbing back, fingerprint
//! invalidation, a watched keyed item re-running the op, the Jiggle
//! Follow preset and MDD export baking a state script in frame order.
use super::*;
use operandi_core::Command;
use operandi_core::mesh_stack::OpStatus;
use operandi_core::mesh_stack_editor::OpRef;
use operandi_core::meshop_python::{self as py, PYTHON_MESHOP, PyOpValues};
use std::sync::Mutex;

/// State snapshots live in one store for the process, keyed by item and
/// op id, and every test's editor numbers its items the same: these tests
/// take turns.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

pub(crate) fn lock() -> std::sync::MutexGuard<'static, ()> {
    ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner())
}

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = operandi_core::command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

/// A column of points along Y (a thin quad strip, 0 to 1) with a Python
/// Mesh Op on it.
fn strip_with_op() -> (Editor, OpRef) {
    install_meshop_engine();
    let mut e = Editor::default();
    ok(&mut e, "mesh.new");
    let item = e.scene.selection.item.expect("the new mesh is active");
    let mut points = Vec::new();
    for i in 0..=4 {
        let y = i as f64 / 4.0;
        points.push([0.0, y, 0.0]);
        points.push([0.1, y, 0.0]);
    }
    let polygons = (0..4u32)
        .map(|i| vec![2 * i, 2 * i + 1, 2 * i + 3, 2 * i + 2])
        .collect();
    e.set_mesh_data(None, points, Some(polygons)).unwrap();
    e.dispatch(Command::MeshOpCreate(PYTHON_MESHOP.into()))
        .unwrap();
    let op = e.scene.item(item).unwrap().mesh_stack.as_ref().unwrap().ops[0].id;
    (e, OpRef { item, op })
}

fn set(e: &mut Editor, r: OpRef, code: &str) {
    let mut v = PyOpValues::default();
    py::add_declared(&mut v, code);
    v.code = code.into();
    v.trust = py::trust_token(code);
    set_values(e, r, v);
}

fn set_values(e: &mut Editor, r: OpRef, v: PyOpValues) {
    let serde_json::Value::Object(values) = v.to_value() else {
        unreachable!()
    };
    e.dispatch(Command::MeshOpSet { op: r, values }).unwrap();
}

fn values(e: &Editor, r: OpRef) -> PyOpValues {
    let op = &e
        .scene
        .item(r.item)
        .unwrap()
        .mesh_stack
        .as_ref()
        .unwrap()
        .ops[0];
    let operandi_core::mesh_stack::OpKind::Op { values, .. } = &op.kind else {
        panic!("not an op")
    };
    PyOpValues::read(values).unwrap()
}

fn shown(e: &Editor, r: OpRef) -> (operandi_core::Mesh, OpStatus) {
    let item = e.scene.item(r.item).unwrap();
    let ev = e.mesh_stack.current(&e.scene, item).unwrap();
    (ev.mesh.to_owned_value(), ev.statuses[0].clone())
}

/// The mesh at `frame`, checked to have run cleanly.
fn at(e: &mut Editor, r: OpRef, frame: i64) -> operandi_core::Mesh {
    ok(e, &format!("operandi.time.set frame:{frame}"));
    let (mesh, status) = shown(e, r);
    assert!(matches!(status, OpStatus::Ok), "frame {frame}: {status:?}");
    mesh
}

/// Counts the frames played since the state last started over, and puts
/// the count in point 0's x (and whether this frame reset in its z).
const COUNTER: &str = "# python
# channels:
#   step: float = 1.0
def run(mesh, channels):
    if state_reset:
        state['n'] = 0
    state['n'] += channels['step']
    pts = list(mesh.points)
    x, y, z = pts[0]
    pts[0] = (state['n'], y, 1.0 if state_reset else 0.0)
    mesh.points = pts
";

fn count(m: &operandi_core::Mesh) -> (f64, bool) {
    (m.vertices[0].x, m.vertices[0].z == 1.0)
}

#[test]
fn state_carries_from_the_frame_before_and_starts_over_after_a_jump() {
    let _turn = lock();
    let (mut e, r) = strip_with_op();
    set(&mut e, r, COUNTER);
    // Played from the start: frame 0 starts over, then each frame adds one.
    assert_eq!(count(&at(&mut e, r, 0)), (1.0, true));
    for f in 1..=5 {
        assert_eq!(
            count(&at(&mut e, r, f)),
            (f as f64 + 1.0, false),
            "frame {f}"
        );
    }
    // Scrubbing back inside what was played is exact.
    assert_eq!(count(&at(&mut e, r, 3)), (4.0, false));
    assert_eq!(count(&at(&mut e, r, 2)), (3.0, false));
    // A jump past what was played starts over.
    assert_eq!(count(&at(&mut e, r, 20)), (1.0, true));
    assert_eq!(count(&at(&mut e, r, 21)), (2.0, false));
    // And the earlier frames are still there, kept by the engine.
    assert_eq!(count(&at(&mut e, r, 5)), (6.0, false));
    let (kept, bytes) = crate::meshop::state_stats();
    assert!(kept >= 8 && bytes > 0, "{kept} snapshots, {bytes} bytes");
}

#[test]
fn a_changed_fingerprint_drops_the_state() {
    let _turn = lock();
    let (mut e, r) = strip_with_op();
    set(&mut e, r, COUNTER);
    for f in 0..=3 {
        at(&mut e, r, f);
    }
    assert_eq!(count(&at(&mut e, r, 4)), (5.0, false));
    // A channel value: the state starts over at once and builds with it.
    let mut v = values(&e, r);
    v.channels[0].value = serde_json::json!(10.0);
    set_values(&mut e, r, v);
    assert_eq!(count(&shown(&e, r).0), (10.0, true));
    // Frame 3's snapshot was made with the old value: gone too.
    assert_eq!(count(&at(&mut e, r, 4)), (10.0, true));
    assert_eq!(count(&at(&mut e, r, 5)), (20.0, false));
    // Moving points (not the topology) keeps it.
    let item = e.scene.item(r.item).unwrap();
    let mut points: Vec<[f64; 3]> = item.mesh.vertices.iter().map(|p| p.to_array()).collect();
    points[3][0] += 0.5;
    e.set_mesh_data(None, points, None).unwrap();
    assert_eq!(count(&at(&mut e, r, 6)), (30.0, false));
    // New polygons start over.
    let item = e.scene.item(r.item).unwrap();
    let points: Vec<[f64; 3]> = item.mesh.vertices.iter().map(|p| p.to_array()).collect();
    e.set_mesh_data(None, points, Some(vec![vec![0, 1, 3, 2]]))
        .unwrap();
    assert_eq!(count(&at(&mut e, r, 7)), (10.0, true));
}

#[test]
fn state_refuses_values_it_cannot_keep() {
    let _turn = lock();
    let (mut e, r) = strip_with_op();
    set(
        &mut e,
        r,
        "def run(mesh, channels):\n    state['m'] = mesh\n",
    );
    let (_, status) = shown(&e, r);
    let OpStatus::Failed(why) = status else {
        panic!("{status:?}")
    };
    assert!(why.contains("state['m']") && why.contains("Mesh"), "{why}");
    // Numbers, text, lists, tuples and dicts are kept.
    set(
        &mut e,
        r,
        "def run(mesh, channels):\n    state['a'] = [1.0, (2, 3), {'k': 'v'}, None, True]\n",
    );
    assert!(matches!(shown(&e, r).1, OpStatus::Ok));
}

/// A locator named Arm, keyed from x = 0 at frame 0 to x = 1 at frame 4,
/// then held.
fn keyed_arm(e: &mut Editor) -> u64 {
    let back = e.scene.time.current;
    ok(e, "operandi.skel.add position:0,0,0");
    let arm = e.scene.items.last().unwrap().id;
    e.scene.item_mut(arm).unwrap().name = "Arm".into();
    ok(e, "operandi.time.set frame:0");
    ok(e, &format!("operandi.key.set channels:{arm}:pos.X"));
    ok(e, "operandi.time.set frame:4");
    let mut t = e.scene.item(arm).unwrap().transform.clone();
    t.translation.x = 1.0;
    e.dispatch(Command::ItemTransform {
        item: arm,
        transform: t,
    })
    .unwrap();
    ok(e, &format!("operandi.key.set channels:{arm}:pos.X"));
    e.set_current_time(back, false).unwrap();
    arm
}

#[test]
fn a_watched_keyed_item_moves_the_result_and_reruns_the_op() {
    let _turn = lock();
    let (mut e, r) = strip_with_op();
    let arm = keyed_arm(&mut e);
    set(
        &mut e,
        r,
        "# history: 0.05
# watch:
#   arm: item = \"Arm\"
def run(mesh, channels):
    first = history['arm'][0].position[0]
    vx = history.velocity('arm')[0]
    mesh.points = [(x + first, y, vx) for (x, y, z) in mesh.points]
",
    );
    let m = at(&mut e, r, 3);
    // The oldest frame of the window is behind the arm now, and the arm
    // is moving.
    assert!(
        m.vertices[0].x > 0.0 && m.vertices[0].x < 0.9,
        "{}",
        m.vertices[0].x
    );
    assert!(m.vertices[0].z > 0.0, "{}", m.vertices[0].z);
    // Editing the arm's key re-runs the op at the same frame.
    let before = m.vertices[0].x;
    ok(&mut e, "operandi.time.set frame:4");
    let mut t = e.scene.item(arm).unwrap().transform.clone();
    t.translation.x = 3.0;
    e.dispatch(Command::ItemTransform {
        item: arm,
        transform: t,
    })
    .unwrap();
    ok(&mut e, &format!("operandi.key.set channels:{arm}:pos.X"));
    let m = at(&mut e, r, 3);
    assert!(
        m.vertices[0].x > before + 1e-6,
        "{} vs {before}",
        m.vertices[0].x
    );
    // An unknown name is the op's error, naming the line.
    set(
        &mut e,
        r,
        "# watch:\n#   leg: item = \"Leg\"\ndef run(mesh, channels):\n    pass\n",
    );
    let (_, status) = shown(&e, r);
    let OpStatus::Failed(why) = status else {
        panic!("{status:?}")
    };
    assert!(why.contains("line 2") && why.contains("Leg"), "{why}");
}

#[test]
fn jiggle_follow_lags_in_the_middle_and_scrubs_back_exactly() {
    let _turn = lock();
    let (mut e, r) = strip_with_op();
    // The strip itself is keyed: x = 0 at frame 0, 1 at frame 4, held.
    let item = r.item;
    ok(&mut e, "operandi.time.set frame:0");
    ok(&mut e, &format!("operandi.key.set channels:{item}:pos.X"));
    ok(&mut e, "operandi.time.set frame:4");
    let mut t = e.scene.item(item).unwrap().transform.clone();
    t.translation.x = 1.0;
    e.dispatch(Command::ItemTransform { item, transform: t })
        .unwrap();
    ok(&mut e, &format!("operandi.key.set channels:{item}:pos.X"));
    set(&mut e, r, py::preset("Jiggle Follow").unwrap().code);
    let rest: Vec<f64> = (0..10).map(|i| [0.0, 0.1][i % 2]).collect();
    let played: Vec<operandi_core::Mesh> = (0..=12).map(|f| at(&mut e, r, f)).collect();
    // Moving right, the middle (y = 0.5, points 4 and 5) lags left; the
    // ends (y = 0 and 1) stay.
    let lag = |m: &operandi_core::Mesh, p: usize| m.vertices[p].x - rest[p];
    assert!(lag(&played[2], 4) < -1e-3, "{}", lag(&played[2], 4));
    for p in [0, 1, 8, 9] {
        assert!(lag(&played[2], p).abs() < 1e-9, "point {p}");
    }
    // After the hard stop it swings past and back.
    assert!(
        (5..=12).any(|f| lag(&played[f], 4) > 1e-3),
        "no overshoot: {:?}",
        (5..=12).map(|f| lag(&played[f], 4)).collect::<Vec<_>>()
    );
    // Scrubbing back gives what playing gave.
    for f in [9, 3, 7] {
        assert_eq!(
            at(&mut e, r, f).vertices,
            played[f as usize].vertices,
            "frame {f}"
        );
    }
}

#[test]
fn mdd_export_bakes_a_state_script_in_frame_order_from_its_first_frame() {
    let _turn = lock();
    let (mut e, r) = strip_with_op();
    // Points move by the count only (the topology stays, as MDD needs).
    set(
        &mut e,
        r,
        "def run(mesh, channels):
    if state_reset:
        state['n'] = 0
    state['n'] += 1
    mesh.points = [(x, y + state['n'], z) for (x, y, z) in mesh.points]
",
    );
    // A frame played earlier must not leak in: the bake starts over.
    at(&mut e, r, 7);
    let path = std::env::temp_dir().join(format!(
        "operandi-state-bake-{}-{:?}.mdd",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_file(&path);
    let args = serde_json::json!({ "filename": path, "item": r.item, "first": 10, "last": 14 });
    operandi_core::command_exec::run(&mut e, "operandi.mdd.export", args.as_object().unwrap())
        .unwrap();
    let clip = operandi_core::interchange::mdd::MddClip::from_bytes(std::fs::read(&path).unwrap())
        .unwrap();
    let _ = std::fs::remove_file(&path);
    let times: Vec<f64> = clip.times().collect();
    assert_eq!(times.len(), 5);
    for (k, t) in times.iter().enumerate() {
        let y = clip.sample(*t).unwrap()[0].y;
        // Point 0 rests at y = 0: frame 10 + k is the (k + 1)th in a row.
        assert!((y - (k as f64 + 1.0)).abs() < 1e-4, "frame {}: {y}", 10 + k);
    }
}
