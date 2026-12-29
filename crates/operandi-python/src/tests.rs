//! Python scripts run headless on an editor (the Python test scripts of
//! the plan): keys from Python, bulk mesh round trip, undo groups, errors.
use super::*;
use std::sync::Mutex;

#[path = "tests_meshop_bulk.rs"]
mod meshop_bulk;
#[path = "tests_volume.rs"]
mod volume;

/// One Python thread serves one script at a time; tests take turns.
pub(crate) static TURN: Mutex<()> = Mutex::new(());

fn run(e: &mut Editor, code: &str) -> Outcome {
    let _turn = TURN.lock().unwrap_or_else(|p| p.into_inner());
    run_blocking(&mut EditorHost(e), Source::file_text(code, "<test>"))
}

fn ok(e: &mut Editor, code: &str) -> String {
    let out = run(e, code);
    assert!(out.ok, "script failed:\n{}\n{:?}", out.output, out.error);
    out.output
}

/// An editor with a one-triangle mesh item, active.
fn triangle() -> (Editor, u64) {
    let mut e = Editor::default();
    operandi_core::command_line::run_line(&mut e, "mesh.new")
        .expect("mesh.new is headless")
        .expect("mesh.new");
    let id = e.scene.selection.item.expect("the new mesh is active");
    e.set_mesh_data(
        None,
        vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
        Some(vec![vec![0, 1, 2]]),
    )
    .unwrap();
    (e, id)
}

#[test]
fn print_and_python_values_come_back() {
    let mut e = Editor::default();
    let out = ok(
        &mut e,
        "print('hello', 6 * 7)\nimport sys\nprint('to stderr', file=sys.stderr)",
    );
    assert_eq!(out, "hello 42\nto stderr\n");
    assert!(version().is_some_and(|v| v.starts_with('3')));
}

#[test]
fn a_python_error_ends_the_script_with_its_traceback_and_python_keeps_working() {
    let mut e = Editor::default();
    let out = run(&mut e, "print('before')\n1 / 0\nprint('after')");
    assert!(!out.ok);
    assert_eq!(out.output, "before\n");
    let tb = out.error.expect("a traceback");
    assert!(tb.contains("ZeroDivisionError"), "{tb}");
    assert!(tb.contains("<test>"), "{tb}");
    // A syntax error too, and the next script runs as usual.
    let out = run(&mut e, "def broken(:\n");
    assert!(out.error.is_some_and(|t| t.contains("SyntaxError")));
    assert_eq!(ok(&mut e, "print('fine')"), "fine\n");
}

#[test]
fn run_reports_the_commands_own_result() {
    let (mut e, _) = triangle();
    let out = ok(
        &mut e,
        "import operandi
print(operandi.run('operandi.time.set frame:12'))
print(operandi.run('operandi.time.set', frame=6))
print(operandi.run('no.such.command', check=False))
try:
    operandi.run('operandi.time.set frame:nonsense')
except operandi.CommandError as err:
    print('refused:', err)
",
    );
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines[0], "True");
    assert_eq!(lines[1], "True");
    assert_eq!(lines[2], "False");
    assert!(lines[3].starts_with("refused: "), "{out}");
    assert_eq!(
        operandi_core::animation::frames(e.scene.time.rate, e.scene.time.current),
        6.
    );
}

#[test]
fn key_a_bouncing_ball_from_python_and_read_it_back() {
    let (mut e, id) = triangle();
    let undo_before = e.history.undo.len();
    let out = ok(
        &mut e,
        &format!(
            "import operandi
ball = {id}
for frame, y in [(0, 2.0), (12, 0.0), (24, 2.0)]:
    operandi.set_time(frame)
    operandi.set_channel(ball, 'pos.Y', y)
    operandi.set_key(ball, 'pos.Y')
q = operandi.query('operandi.anim.query', frames='0,6,12,24')
channel = [c for c in q['channels'] if c['channel'] == f'{{ball}}:pos.Y'][0]
print([k['frame'] for k in channel['keys']])
print([round(channel['values'][f], 4) for f in ('0', '6', '12', '24')])
"
        ),
    );
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines[0], "[0.0, 12.0, 24.0]", "{out}");
    // At 0, 12 and 24 the keys; 6 lies between 2 and 0.
    let values = lines[1];
    assert!(
        values.starts_with("[2.0, ") && values.ends_with(", 0.0, 2.0]"),
        "{values}"
    );
    // The whole script is one undo step (UIC-227).
    assert_eq!(e.history.undo.len(), undo_before + 1);
    assert_eq!(e.history.undo.last().unwrap().label, "Script <test>");
}

#[test]
fn undo_group_makes_one_step() {
    let (mut e, id) = triangle();
    let before = e.history.undo.len();
    let y0 = e.scene.item(id).unwrap().transform.translation.y;
    ok(
        &mut e,
        &format!(
            "import operandi
with operandi.undo_group('Raise three times'):
    for y in (1, 2, 3):
        operandi.set_channel({id}, 'pos.Y', y)
"
        ),
    );
    assert_eq!(e.history.undo.len(), before + 1, "one step");
    assert_eq!(e.history.undo.last().unwrap().label, "Raise three times");
    assert_eq!(e.scene.item(id).unwrap().transform.translation.y, 3.);
    e.dispatch(operandi_core::Command::Undo).unwrap();
    assert_eq!(e.scene.item(id).unwrap().transform.translation.y, y0);
}

#[test]
fn an_error_inside_an_undo_group_still_closes_it() {
    let (mut e, id) = triangle();
    let before = e.history.undo.len();
    let out = run(
        &mut e,
        &format!(
            "import operandi
with operandi.undo_group('Half'):
    operandi.set_channel({id}, 'pos.X', 1)
    operandi.set_channel({id}, 'pos.X', 2)
    raise ValueError('stop here')
"
        ),
    );
    assert!(out.error.is_some_and(|t| t.contains("stop here")));
    assert_eq!(e.history.undo.len(), before + 1);
}

#[test]
fn mesh_bulk_round_trip_is_one_undo_step() {
    let (mut e, id) = triangle();
    let before = e.history.undo.len();
    let out = ok(
        &mut e,
        "import operandi, array
m = operandi.mesh_get()
print(len(m['points']), m['polygons'])
# A quad, as lists.
operandi.mesh_set([(0, 0, 0), (2, 0, 0), (2, 2, 0), (0, 2, 0)], [[0, 1, 2, 3]])
# Move the points through a flat buffer of doubles.
flat = operandi.mesh_get(flat=True)['points']
moved = array.array('d', [v + 1 for v in flat])
operandi.mesh_set(moved)
m = operandi.mesh_get()
print(m['points'][2], m['polygons'])
try:
    operandi.mesh_set([(0, 0, 0)], [[0, 1, 2]])
except operandi.CommandError as err:
    print('refused')
",
    );
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines[0], "3 [[0, 1, 2]]");
    assert_eq!(lines[1], "(3.0, 3.0, 1.0) [[0, 1, 2, 3]]");
    assert_eq!(lines[2], "refused");
    // Two writes, folded with the rest of the script (UIC-227).
    assert_eq!(e.history.undo.len(), before + 1);
    let mesh = e.scene.item(id).unwrap().mesh.open();
    assert_eq!(mesh.vertices.len(), 4);
    assert_eq!(mesh.faces.len(), 1);
}

/// `evaluated=True` reads what the Mesh Operations make, as the bridge does.
#[test]
fn mesh_get_evaluated_reads_the_finished_mesh() {
    let (mut e, _) = triangle();
    let out = ok(
        &mut e,
        "import operandi
print(operandi.mesh_get(evaluated=True) == operandi.mesh_get())
",
    );
    assert_eq!(out, "True\n");
    // The step adds a cube to the triangle.
    e.dispatch(operandi_core::Command::MeshOpCreate(
        "prim.cube.item".into(),
    ))
    .unwrap();
    let out = ok(
        &mut e,
        "import operandi
after = operandi.mesh_get(evaluated=True, data=True)
print(len(operandi.mesh_get()['polygons']), len(after['polygons']), len(after['materials']))
",
    );
    assert_eq!(out, "1 7 7\n");
}

#[test]
fn mesh_get_data_reads_back_what_mesh_set_wrote() {
    let (mut e, _) = triangle();
    let out = ok(
        &mut e,
        "import operandi
m = operandi.mesh_get()
operandi.mesh_set(m['points'], m['polygons'], materials=['Red'],
    uvs={'UVMap': [[(0, 0), (1, 0), (0, 1)]]}, weights={'W': {1: 0.5}},
    morphs={'Up': {2: (0, 0, 1)}})
d = operandi.mesh_get(data=True)
print(d['materials'], d['uvs']['UVMap'][0], d['weights'], d['morphs'])
# Written back unchanged, it stays the same.
operandi.mesh_set(d['points'], d['polygons'], materials=d['materials'],
    uvs=d['uvs'], weights=d['weights'], morphs=d['morphs'])
print(operandi.mesh_get(data=True) == d)
",
    );
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(
        lines[0],
        "['Red'] [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]] {'W': {1: 0.5}} {'Up': {2: [0.0, 0.0, 1.0]}}"
    );
    assert_eq!(lines[1], "True");
}

#[test]
fn stop_interrupts_a_long_script() {
    let _turn = TURN.lock().unwrap_or_else(|p| p.into_inner());
    let mut e = Editor::default();
    let mut script = Script::start(Source::file_text(
        "print('start')\nwhile True:\n    pass\n",
        "<loop>",
    ))
    .unwrap();
    let mut host = EditorHost(&mut e);
    assert!(script.pump(&mut host, Duration::from_millis(200)).is_none());
    script.stop();
    let outcome = loop {
        if let Some(o) = script.pump(&mut host, Duration::from_millis(100)) {
            break o;
        }
    };
    assert!(!outcome.ok);
    assert!(
        outcome
            .error
            .is_some_and(|t| t.contains("KeyboardInterrupt"))
    );
    // Nor is a Stop lost that comes before the script's first line runs.
    for _ in 0..50 {
        let script = Script::start(Source::file_text("while True:\n    pass\n", "<loop>"));
        let mut script = script.unwrap();
        script.stop();
        let end = Instant::now() + Duration::from_secs(10);
        while script.pump(&mut host, Duration::from_millis(100)).is_none() {
            assert!(Instant::now() < end, "the script didn't stop");
        }
    }
    // The next script isn't hit by a stale Stop.
    drop(_turn);
    assert_eq!(ok(&mut e, "print('next')"), "next\n");
}

#[test]
fn one_script_at_a_time() {
    let _turn = TURN.lock().unwrap_or_else(|p| p.into_inner());
    let mut e = Editor::default();
    let mut first =
        Script::start(Source::file_text("import time\ntime.sleep(0.3)", "<a>")).unwrap();
    let second = Script::start(Source::file_text("pass", "<b>"));
    assert_eq!(second.err().as_deref(), Some("A script is already running"));
    let mut host = EditorHost(&mut e);
    while first.pump(&mut host, Duration::from_millis(100)).is_none() {}
}

#[test]
fn console_lines_echo_values_and_keep_names() {
    let _turn = TURN.lock().unwrap_or_else(|p| p.into_inner());
    let mut e = Editor::default();
    let mut host = EditorHost(&mut e);
    let a = run_blocking(&mut host, Source::console("x = 20"));
    assert!(a.ok && a.output.is_empty());
    let b = run_blocking(&mut host, Source::console("x + 1"));
    assert_eq!(b.output, "21\n");
}

#[test]
fn query_refuses_a_line_that_is_not_a_query() {
    let (mut e, _) = triangle();
    let out = ok(
        &mut e,
        "import operandi
try:
    operandi.query('operandi.time.set frame:3')
except operandi.CommandError as err:
    print(err)
",
    );
    assert!(out.contains("isn't a query"), "{out}");
    assert_eq!(e.scene.time.current, operandi_core::time_tick::Tick::ZERO);
}

/// The standard library a script can count on (help(), inspect, json...),
/// and help(operandi) itself (pydoc reads every function's text).
#[test]
fn the_standard_library_and_help_work() {
    let mut e = Editor::default();
    let out = ok(&mut e, STDLIB_PROBE);
    assert!(out.contains("missing []"), "{out}");
    assert!(out.contains("help True"), "{out}");
}

#[test]
fn the_try_these_lines_all_work_in_the_console() {
    let _turn = TURN.lock().unwrap_or_else(|p| p.into_inner());
    let mut e = Editor::default();
    let mut host = EditorHost(&mut e);
    let mut outputs = Vec::new();
    for line in TRY_THESE {
        let out = run_blocking(&mut host, Source::console(*line));
        assert!(out.ok, "{line}\n{}{:?}", out.output, out.error);
        outputs.push(out.output);
    }
    // The cube rose to 2, eased to 1 by frame 12, the nudge was undone,
    // it has 8 points, and help lists the API.
    assert!(outputs[4].contains('2'), "{}", outputs[4]);
    assert_eq!(outputs[7].trim(), "1.0");
    assert_eq!(outputs[9].trim(), "True");
    assert_eq!(outputs[10].trim(), "8");
    assert!(outputs[11].contains("undo_group") && outputs[11].contains("mesh_get"));
    let id = e.scene.items.last().unwrap().id;
    assert_eq!(
        e.scene.item(id).unwrap().transform.translation.x,
        0.,
        "undone"
    );
}

#[test]
fn undo_and_redo_report_truthfully() {
    let mut e = Editor::default();
    let out = ok(
        &mut e,
        "import operandi\nprint(operandi.run('app.undo', check=False))\ntry:\n    operandi.redo()\nexcept operandi.CommandError as err:\n    print(err)",
    );
    assert_eq!(out, "False\nNothing to redo\n");
}

/// Runs the waiting kit jobs on `e`, as the app does between scripts.
fn run_kit_jobs(e: &mut Editor) -> Vec<Outcome> {
    let mut out = Vec::new();
    while let Some(job) = kit_jobs::next() {
        let _turn = TURN.lock().unwrap_or_else(|p| p.into_inner());
        out.push(run_blocking(
            &mut EditorHost(e),
            Source::kit(job.code, &job.kit, job.label),
        ));
    }
    out
}

#[test]
fn a_kit_starts_answers_commands_and_posts_its_own_undo_steps() {
    let _kits = KITS.lock().unwrap_or_else(|p| p.into_inner());
    let dir = std::env::temp_dir().join(format!("operandi-kit-py-{}", std::process::id()));
    let pkg = dir.join("python").join("toy_kit");
    std::fs::create_dir_all(&pkg).unwrap();
    std::fs::write(
        pkg.join("__init__.py"),
        "import threading, operandi
started = []
def start(kit):
    started.append(kit.id)
def grow(name='Grown'):
    # a command: may call Operandi directly
    operandi.run('mesh.new', name=name)
def later():
    # a thread of the kit's own can't call Operandi; it posts
    def work():
        operandi.run('mesh.new', name='Posted')
    t = threading.Thread(target=lambda: operandi.post(work, 'Toy Post', kit='toy_kit'))
    t.start(); t.join()
",
    )
    .unwrap();
    let mut e = Editor::default();
    kit_jobs::push(kit_jobs::start_job(
        "toy_kit",
        "Toy",
        &dir.to_string_lossy(),
        &dir.join("python").to_string_lossy(),
    ));
    let mut args = serde_json::Map::new();
    args.insert("name".into(), "From command".into());
    kit_jobs::push(kit_jobs::command_job("toy_kit", "grow", "Toy Grow", &args));
    kit_jobs::push(kit_jobs::command_job(
        "toy_kit",
        "later",
        "Toy Later",
        &serde_json::Map::new(),
    ));
    let outs = run_kit_jobs(&mut e);
    // start, grow, later, and the posted job later queued
    assert_eq!(outs.len(), 4, "{outs:?}");
    assert!(outs.iter().all(|o| o.ok), "{outs:?}");
    let names: Vec<&str> = e.scene.items.iter().map(|i| i.name.as_str()).collect();
    assert!(
        names.contains(&"From command") && names.contains(&"Posted"),
        "{names:?}"
    );
    let labels: Vec<&str> = e.history.undo.iter().map(|s| s.label.as_str()).collect();
    assert!(labels.ends_with(&["Toy Grow", "Toy Post"]), "{labels:?}");
    // Stopping forgets its functions; a command of a stopped kit fails.
    kit_jobs::push(kit_jobs::stop_job("toy_kit", "Toy"));
    assert!(run_kit_jobs(&mut e).iter().all(|o| o.ok));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Leo (2026-12-10): a timer's job that never ran stopped the timer for
/// good. A tick waiting past `LOST_AFTER` is handed over again.
#[test]
fn a_kit_timer_outlives_a_lost_job() {
    let _kits = KITS.lock().unwrap_or_else(|p| p.into_inner());
    let mut e = Editor::default();
    ok(
        &mut e,
        "import builtins, operandi
builtins.lost_ticks = []
operandi._Timer.LOST_AFTER = 0.2
builtins.lost_timer = operandi.every(0.05, lambda: builtins.lost_ticks.append(1), 'Lost', kit='lost_kit')",
    );
    // The first job goes missing, as if the app never ran it.
    std::thread::sleep(std::time::Duration::from_millis(150));
    while kit_jobs::next().is_some() {}
    // 10 intervals later (0.5 s) it is posted again.
    std::thread::sleep(std::time::Duration::from_millis(900));
    let outs = run_kit_jobs(&mut e);
    assert!(outs.iter().all(|o| o.ok), "{outs:?}");
    let out = ok(
        &mut e,
        "import builtins, operandi
builtins.lost_timer.stop()
operandi._Timer.LOST_AFTER = 5.0
print(len(builtins.lost_ticks) > 0)",
    );
    assert_eq!(out, "True\n");
    std::thread::sleep(std::time::Duration::from_millis(100));
    while kit_jobs::next().is_some() {}
}

#[test]
fn retried_timer_job_cannot_take_another_callback() {
    let _kits = KITS.lock().unwrap_or_else(|p| p.into_inner());
    let mut e = Editor::default();
    ok(
        &mut e,
        "import builtins, operandi
builtins.timer_calls = []
builtins.retry_timer = operandi.every(60, lambda: builtins.timer_calls.append('tick'), 'Timer', kit='retry_kit')
builtins.retry_timer._post_due(0)
builtins.retry_timer._post_due(600)",
    );
    let original = kit_jobs::next().unwrap();
    let retry = kit_jobs::next().unwrap();
    assert_eq!(original, retry);
    kit_jobs::push(original);
    assert!(run_kit_jobs(&mut e).iter().all(|o| o.ok));
    ok(
        &mut e,
        "import builtins, operandi
operandi.post(lambda: builtins.timer_calls.append('ordinary'), 'Ordinary', kit='retry_kit')
builtins.retry_timer._post_due(601)",
    );
    let ordinary = kit_jobs::next().unwrap();
    let next_tick = kit_jobs::next().unwrap();
    kit_jobs::push(retry);
    assert!(run_kit_jobs(&mut e).iter().all(|o| o.ok));
    assert_eq!(
        ok(&mut e, "import builtins; print(builtins.timer_calls)"),
        "['tick']\n"
    );
    kit_jobs::push(ordinary);
    kit_jobs::push(next_tick);
    assert!(run_kit_jobs(&mut e).iter().all(|o| o.ok));
    assert_eq!(
        ok(
            &mut e,
            "import builtins; builtins.retry_timer.stop(); print(builtins.timer_calls)",
        ),
        "['tick', 'ordinary', 'tick']\n"
    );
}

/// Kit tests share the one job queue.
static KITS: Mutex<()> = Mutex::new(());

#[test]
fn items_and_tags_from_python() {
    let (mut e, id) = triangle();
    let out = ok(
        &mut e,
        &format!(
            "import operandi
operandi.set_tag({id}, 'PLID', 11)
print(operandi.tag({id}, 'PLID'), repr(operandi.tag({id}, 'NONE')))
print([i['id'] for i in operandi.items(tag='PLID', value='11')])
print(operandi.items(tag='PLID')[0]['tags'])
operandi.set_tag({id}, 'PLID', '')
print(operandi.items(tag='PLID'))"
        ),
    );
    assert_eq!(out, format!("11 ''\n[{id}]\n{{'PLID': '11'}}\n[]\n"));
}

#[test]
fn a_kit_mesh_operation_runs_in_the_stack_through_python() {
    use operandi_core::command_line::run_line;
    use operandi_core::evaluate::Purpose;
    let _kits = KITS.lock().unwrap_or_else(|p| p.into_inner());
    let manifest = operandi_core::kit_manifest::KitManifest::parse(
        r#"
[kit]
id = "toy_ops"
name = "Toy Ops"
version = "0.1.0"
api_version = 2
licence = "MIT"
[python]
[[meshop]]
name = "lift"
label = "Lift"
folder = "Deform"
[[meshop.field]]
key = "height"
label = "Height"
kind = "distance"
default = 2.0
"#,
    )
    .unwrap();
    let dir = std::env::temp_dir().join(format!("operandi-kit-ops-{}", std::process::id()));
    let pkg = dir.join("python").join("toy_ops");
    std::fs::create_dir_all(&pkg).unwrap();
    std::fs::write(
        pkg.join("__init__.py"),
        "def lift(mesh, values, time):
    h = values['height']
    return {'points': [(x, y + h, z) for (x, y, z) in mesh['points']],
            'polygons': mesh['polygons']}
",
    )
    .unwrap();
    let (mut e, id) = triangle();
    kit_jobs::push(kit_jobs::start_job(
        "toy_ops",
        "Toy Ops",
        &dir.to_string_lossy(),
        &dir.join("python").to_string_lossy(),
    ));
    assert!(run_kit_jobs(&mut e).iter().all(|o| o.ok));
    kit_jobs::install_meshop_runner();
    assert!(
        operandi_core::kit_meshop::register_kit_ops("toy_ops", "Toy Ops", &manifest.meshops)
            .is_empty()
    );
    // Registering again (the kit turned on again) is fine.
    assert!(
        operandi_core::kit_meshop::register_kit_ops("toy_ops", "Toy Ops", &manifest.meshops)
            .is_empty()
    );
    run_line(&mut e, "meshop.create type:toy_ops.lift.item")
        .unwrap()
        .unwrap();
    let y = |e: &Editor| {
        let shown = e.evaluated(Purpose::Final);
        shown.item(id).unwrap().mesh.open().vertices[2].y
    };
    // Off: the op fails and passes its input through.
    operandi_core::kit_meshop::set_kit_on("toy_ops", false);
    e.mesh_stack.forget_results();
    assert_eq!(y(&e), 1.0);
    operandi_core::kit_meshop::set_kit_on("toy_ops", true);
    e.mesh_stack.forget_results();
    assert_eq!(y(&e), 3.0, "lifted by the default 2 m");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn export_file_writes_only_the_chosen_items() {
    let (mut e, first) = triangle();
    let dir = std::env::temp_dir().join(format!("operandi-chosen-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("chosen.obj");
    let code = format!(
        "import operandi
second = operandi.create_item('mesh', name='Second', position=(5, 0, 0))
operandi.mesh_set([(0, 0, 0), (1, 0, 0), (1, 1, 0), (0, 1, 0)], [[0, 1, 2, 3]], item=second)
print(type(operandi.export_file(r'{}', items=[second], local=True)).__name__)",
        path.display()
    );
    assert_eq!(ok(&mut e, &code).trim(), "list");
    let obj = std::fs::read_to_string(&path).unwrap();
    // Only the quad, at its own origin: the triangle and the move are left out.
    assert_eq!(
        obj.lines().filter(|l| l.starts_with("v ")).count(),
        4,
        "{obj}"
    );
    assert!(!obj.lines().any(|l| l.starts_with("v 5")), "{obj}");
    assert!(e.scene.item(first).is_some());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn export_file_without_sync_writes_the_same_file() {
    let (mut e, _) = triangle();
    let dir = std::env::temp_dir().join(format!("operandi-unsynced-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (waited, quick) = (dir.join("waited.lwo"), dir.join("quick.lwo"));
    let code = format!(
        "import operandi
operandi.export_file(r'{}', format='lwo3')
print(type(operandi.export_file(r'{}', format='lwo3', sync=False)).__name__)",
        waited.display(),
        quick.display()
    );
    assert_eq!(ok(&mut e, &code).trim(), "list");
    assert_eq!(
        std::fs::read(&waited).unwrap(),
        std::fs::read(&quick).unwrap()
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn file_meshes_reads_without_touching_the_scene() {
    let (mut e, _) = triangle();
    let dir = std::env::temp_dir().join(format!("operandi-file-meshes-py-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("quad.obj");
    std::fs::write(
        &path,
        "o Quad\nv 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nf 1 2 3 4\n",
    )
    .unwrap();
    let before = e.scene.clone();
    let out = ok(
        &mut e,
        &format!(
            "import operandi
r = operandi.file_meshes(r'{}')
m = r['meshes'][0]
print(len(r['meshes']), len(m['points']), m['polygons'])",
            path.display()
        ),
    );
    assert_eq!(out.trim(), "1 4 [[0, 1, 2, 3]]");
    assert_eq!(e.scene, before);
    std::fs::remove_dir_all(dir).unwrap();
}

/// Issue #2225: a name is an ordinary Python string.
#[test]
fn a_name_keeps_its_quotes_and_braces() {
    let (mut e, _) = triangle();
    ok(
        &mut e,
        r#"import operandi
names = ['5" pipe', 'A"B', 'A"B"', '"', '"A"', 'A{B', 'A}B', '{', '}', '}{', 'A{B}', '{A}',
         '{A} {B}', 'A{"B', '"}" {', 'a}"b"{c d', 'plain', 'two words', 'key:{v']
for name in names:
    item = operandi.create_item('locator', name=name)
    got = next(i['name'] for i in operandi.items() if i['id'] == item)
    assert got == name, (name, got)
"#,
    );
}

/// The same characters in the texts of a list, which goes as JSON, and in
/// a tag's value.
#[test]
fn lists_and_tag_values_keep_their_quotes_and_braces() {
    let (mut e, mesh) = triangle();
    ok(
        &mut e,
        &format!(
            r#"import operandi
for value in ['5" pipe', 'A{{B', 'A}}B', 'A{{B}}', '}}"{{']:
    operandi.set_tag({mesh}, 'note', value)
    got = operandi.tag({mesh}, 'note')
    assert got == value, (value, got)
"#
        ),
    );
    for text in ["A{B", "A}B", "A\"B", "A\"{B", "{A}"] {
        let line = ok(
            &mut e,
            &format!("import operandi\nprint(operandi._line('x', {{'list': [{text:?}]}}), end='')"),
        );
        let words = operandi_core::command_line::tokens(&line).unwrap();
        let json = words[1].strip_prefix("list:").unwrap();
        assert_eq!(serde_json::from_str::<Vec<String>>(json).unwrap(), [text]);
    }
}

#[test]
fn a_json_tag_value_reads_back_whole() {
    let (mut e, id) = triangle();
    let out = ok(
        &mut e,
        &format!(
            r#"import operandi, json
value = json.dumps({{"a": [1, 2], "b": "x y"}}, separators=(",", ":"))
operandi.set_tag({id}, "KIT.JSON", value)
print(operandi.tag({id}, "KIT.JSON") == value, operandi.tags({id})["KIT.JSON"] == value)"#
        ),
    );
    assert_eq!(out.trim(), "True True");
}

#[test]
fn material_group_round_trip() {
    let (mut e, _) = triangle();
    e.scene
        .shader_tree
        .ensure_material("Red", &operandi_core::Material::default())
        .unwrap();
    let out = ok(
        &mut e,
        r#"import operandi
m = operandi.material_group("Red")
m["group"]["name"] = "Red Paint"
operandi.set_material_group("Red", {"group": m["group"]})
print(operandi.material_group("Red")["group"]["name"])
try:
    operandi.set_material_group("Red", {"group": dict(m["group"], parent=12345)})
except operandi.CommandError as e:
    print("refused")"#,
    );
    assert_eq!(out.trim(), "Red Paint\nrefused");
}

#[test]
fn history_lists_the_steps_and_their_marks() {
    let (mut e, _) = triangle();
    let out = ok(
        &mut e,
        r#"import operandi
before = operandi.history()
operandi.create_item('locator', name='A')
after = operandi.history()
print(after['mark'] > before['mark'], after['undo'][-1]['mark'] == before['mark'] + 1)
operandi.undo()
print(operandi.history()['redo'][0]['mark'] == before['mark'] + 1)"#,
    );
    assert_eq!(out.trim(), "True True\nTrue");
}

#[test]
fn anim_get_and_set_round_trip() {
    let (mut e, first) = triangle();
    let out = ok(
        &mut e,
        &format!(
            r#"import operandi
a = operandi.anim_get({first})
t = a['time']['ticks_per_second']
operandi.anim_set({first}, {{'pos.X': {{'rest': 0.0, 'curve': {{'keys': [
    {{'time': 0, 'value': 0.0}}, {{'time': t, 'value': 3.0}}]}}}}}})
b = operandi.anim_get({first})
print(b['channels']['pos.X']['curve']['keys'][1]['value'], operandi.file_axes()[1])
operandi.anim_set({first}, {{'pos.X': None}})
t = a['transform']; t['translation'] = [0.0, 2.0, 0.0]
operandi.anim_set({first}, transform=t, pivot={{'position': [0.0, 1.0, 0.0]}})
b = operandi.anim_get({first})
print(len(b['channels']), b['transform']['translation'][1], b['pivot']['position'][1])"#
        ),
    );
    assert_eq!(out.trim(), "3.0 [0.0, 1.0, 0.0]\n0 2.0 1.0");
}

#[test]
fn file_items_reads_a_file_without_importing_it() {
    let path = std::env::temp_dir().join(format!("file-items-{}.obj", std::process::id()));
    std::fs::write(&path, "o Tri\nv 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n").unwrap();
    let mut e = Editor::default();
    let out = ok(
        &mut e,
        &format!(
            "import operandi\nf = operandi.file_items(r'{}')\nprint([(i['name'], i['kind'], sorted(i['channels'])) for i in f['items']], len(operandi.items()))",
            path.display()
        ),
    );
    std::fs::remove_file(&path).unwrap();
    assert_eq!(out.trim(), "[('Tri', 'mesh', [])] 0");
}

/// A host whose kit `answer_toy` has commands that answer.
struct AnsweringHost<'a>(&'a mut Editor);
impl Host for AnsweringHost<'_> {
    fn run(&mut self, line: &str) -> Result<Option<String>, String> {
        EditorHost(self.0).run(line)
    }
    fn editor(&mut self) -> &mut Editor {
        self.0
    }
    fn kit_call(&mut self, line: &str) -> Option<Result<KitCall, String>> {
        let (name, rest) = line.split_once(' ').unwrap_or((line, ""));
        let command = name.strip_prefix("answer_toy.")?.to_owned();
        let args = rest
            .split_whitespace()
            .map(|w| w.split_once(':').unwrap())
            .map(|(k, v)| (k.to_owned(), v.into()))
            .collect();
        Some(Ok(KitCall {
            kit: "answer_toy".into(),
            query: command.starts_with("ask"),
            command,
            args,
        }))
    }
}

#[test]
fn a_script_gets_a_kit_commands_answer_back() {
    let _kits = KITS.lock().unwrap_or_else(|p| p.into_inner());
    let _turn = TURN.lock().unwrap_or_else(|p| p.into_inner());
    let dir = std::env::temp_dir().join(format!("operandi-kit-answer-{}", std::process::id()));
    let pkg = dir.join("python").join("answer_toy");
    std::fs::create_dir_all(&pkg).unwrap();
    std::fs::write(
        pkg.join("__init__.py"),
        "import operandi
def make(count='1'):
    ids = []
    for i in range(int(count)):
        operandi.run('mesh.new', name='Made')
        ids.append(operandi.selection()['item'])
    return {'ids': tuple(ids), 'kit': operandi._current_kit(None)}
def nothing():
    pass
def broken():
    raise ValueError('no luck')
def strange():
    return object()
def outer():
    inner = operandi.run('answer_toy.make count:1')
    return [len(inner['ids']), operandi._current_kit(None)]
",
    )
    .unwrap();
    let mut e = Editor::default();
    let run = |e: &mut Editor, source: Source| run_blocking(&mut AnsweringHost(e), source);
    let start = kit_jobs::start_job(
        "answer_toy",
        "Toy",
        &dir.to_string_lossy(),
        &dir.join("python").to_string_lossy(),
    );
    assert!(run(&mut e, Source::kit(start.code, "answer_toy", "Start")).ok);
    let steps = e.history.undo.len();
    let out = run(
        &mut e,
        Source::file_text(
            "import operandi
made = operandi.run('answer_toy.make', count=2)
print(len(made['ids']), type(made['ids']).__name__, made['kit'])
print(operandi.run('answer_toy.nothing'))
print(operandi.run('answer_toy.outer'))
for name in ('broken', 'strange'):
    try:
        operandi.run('answer_toy.' + name)
    except operandi.CommandError as err:
        print(err)
print(operandi.run('answer_toy.broken', check=False))
",
            "<test>",
        ),
    );
    assert!(out.ok, "{:?}", out.error);
    let lines: Vec<&str> = out.output.lines().collect();
    assert_eq!(lines[0], "2 list answer_toy");
    assert_eq!(lines[1], "None");
    assert_eq!(lines[2], "[1, 'answer_toy']");
    assert_eq!(lines[3], "answer_toy.broken: ValueError: no luck");
    assert!(lines[4].contains("isn't plain data"), "{}", lines[4]);
    assert_eq!(lines[5], "False");
    assert_eq!(
        e.history.undo.len(),
        steps + 1,
        "the kit's edits are part of the script's one step"
    );

    // Run on its own (typed, a menu), the job carries the answer.
    let mut args = serde_json::Map::new();
    args.insert("count".into(), "1".into());
    let job = kit_jobs::answering_job("answer_toy", "make", "Toy Make", &args);
    let out = run(&mut e, Source::kit(job.code, &job.kit, job.label));
    assert!(out.answer.is_some_and(|a| a.contains("\"ids\"")));
    // Without `answers` the returned value is still dropped.
    let job = kit_jobs::command_job("answer_toy", "make", "Toy Make", &args);
    let out = run(&mut e, Source::kit(job.code, &job.kit, job.label));
    assert!(out.ok && out.answer.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_script_reads_the_selection() {
    let (mut e, id) = triangle();
    e.scene.selection.faces = vec![0].into();
    let out = ok(
        &mut e,
        "import operandi
s = operandi.selection()
print(s['item'], s['faces'], s['meshes'][0]['faces'])
print(operandi.selection(s['item'])['faces'])",
    );
    assert_eq!(out, format!("{id} [0] [0]\n[0]\n"));
}

#[test]
fn a_script_reads_the_tool_state_and_the_commands() {
    let (mut e, id) = triangle();
    let out = ok(
        &mut e,
        "import operandi
print(operandi.tool(), operandi.falloff_weights())
print(operandi.work_plane()['automatic'], operandi.symmetry()['on'])
print(len(operandi.action_center()['axes']))
hit = operandi.raycast((0.25, 0.25, 3), (0, 0, -1), items=[operandi.selection()['item']])
print(hit['item'], hit['face'], hit['distance'])
print(operandi.raycast((9, 9, 9), (0, 0, 1)))
print('poly.flip' in operandi.commands('poly.'))
print(operandi.command_help('poly.flip')['class'])
print(operandi.vertex_maps()['item'], operandi.vertex_maps(operandi.selection()['item'])['uv'])",
    );
    let read = format!("None None\nTrue False\n3\n{id} 0 3.0\nNone\nTrue\nundoable\n{id} None\n");
    assert_eq!(out, read);
}

/// With no window a script still runs to its end: words are printed and
/// questions take their default.
#[test]
fn questions_answer_themselves_without_a_window() {
    let mut e = Editor::default();
    let out = ok(
        &mut e,
        "import operandi
operandi.message('Saved', kind='warning')
operandi.status('Halfway')
print(operandi.ask('Replace?', ('Replace', 'Keep'), default=1))
print(operandi.ask_values('Scatter', [
    dict(key='count', kind='count', default=5),
    dict(key='far_away', kind='distance'),
    dict(key='name')]))
print(operandi.pick_file(), operandi.pick_file('folder'))",
    );
    assert_eq!(
        out,
        "Saved\nHalfway\n1\n{'count': 5, 'far_away': 0.0, 'name': ''}\nNone None\n"
    );
    for (bad, why) in [
        ("message('x', kind='loud')", "kind must be"),
        ("ask('x', ())", "at least one button"),
        ("ask('x', ('A',), default=1)", "default must be"),
        ("ask_values('T', [])", "at least one field"),
        (
            "ask_values('T', [dict(key='a', kind='file')])",
            "kind must be",
        ),
        ("ask_values('T', [dict(key='a', hint='b')])", "has no hint"),
        (
            "ask_values('T', [dict(key='a', kind='choice')])",
            "index of one",
        ),
        (
            "ask_values('T', [dict(key='a', kind='count', default=-1)])",
            "outside",
        ),
        ("pick_file('look')", "mode must be"),
        ("pick_file('save', multiple=True)", "only with mode"),
    ] {
        let out = run(&mut e, &format!("import operandi\noperandi.{bad}"));
        let error = out.error.unwrap_or_default();
        assert!(
            error.contains("ValueError") && error.contains(why),
            "{bad}: {error}"
        );
    }
}

/// `operandi.Cancelled` takes back everything the script did, also past
/// Max Undo Level; any other error keeps it, as before.
#[test]
fn a_canceled_script_undoes_what_it_did() {
    let (mut e, id) = triangle();
    let steps = e.history.undo.len();
    let y = |e: &Editor| e.scene.item(id).unwrap().transform.translation.y;
    let moves = |end: &str| {
        format!(
            "import operandi\nfor y in range(1, 6):\n    operandi.set_channel({id}, 'pos.Y', y)\n{end}"
        )
    };
    let out = run(&mut e, &moves("raise operandi.Cancelled"));
    assert_eq!(out.canceled, Some(Canceled::Undone));
    assert!(!out.ok);
    assert_eq!((y(&e), e.history.undo.len()), (0., steps));
    assert!(e.history.redo.is_empty());

    let out = run(&mut e, &moves("raise ValueError('x')"));
    assert_eq!(out.canceled, None);
    assert_eq!((y(&e), e.history.undo.len()), (5., steps + 1));

    // More steps than Undo keeps are taken back too (#2219).
    e.history.settings.max_undo_level = 3;
    e.dispatch(operandi_core::Command::Undo).unwrap();
    assert_eq!(y(&e), 0.);
    let out = run(&mut e, &moves("raise operandi.Cancelled"));
    assert_eq!(out.canceled, Some(Canceled::Undone));
    assert_eq!(y(&e), 0.);
}

/// GitHub #2219: a script that makes more steps than Max Undo Level is
/// still one undo step, and the steps from before it stay.
#[test]
fn a_script_longer_than_the_undo_limit_is_one_whole_step() {
    let script = "import operandi
for n in range(12):
    operandi.create_item('mesh', name='B%d' % n)
";
    let grouped = "import operandi
with operandi.undo_group('Many'):
    for n in range(12):
        operandi.create_item('mesh', name='B%d' % n)
";
    for (source, label) in [(script, "Script <test>"), (grouped, "Many")] {
        let (mut e, id) = triangle();
        for y in 1..=3 {
            ok(
                &mut e,
                &format!("import operandi\noperandi.set_channel({id}, 'pos.Y', {y})"),
            );
        }
        e.history.settings.max_undo_level = 4;
        let before = e.scene.clone();
        ok(&mut e, source);
        let after = e.scene.clone();
        assert_eq!(after.items.len(), before.items.len() + 12);
        assert_eq!(e.history.undo.len(), 4, "three from before and the script");
        assert_eq!(e.history.undo.last().unwrap().label, label);
        e.dispatch(operandi_core::Command::Undo).unwrap();
        assert_eq!(e.scene, before, "one Undo takes the whole script back");
        e.dispatch(operandi_core::Command::Redo).unwrap();
        assert_eq!(e.scene, after, "one Redo brings it all back");
        for _ in 0..2 {
            e.dispatch(operandi_core::Command::Undo).unwrap();
        }
        assert_eq!(
            e.scene.item(id).unwrap().transform.translation.y,
            2.,
            "the step before the script can still be undone"
        );
        assert_eq!(e.history.open_group, None);
    }
}

/// The same when the undo memory budget is what runs out.
#[test]
fn a_script_past_the_undo_memory_budget_is_one_whole_step() {
    let (mut e, _) = triangle();
    e.history.undo_memory_budget = Some(1);
    let before = e.scene.clone();
    ok(
        &mut e,
        "import operandi
for n in range(6):
    operandi.create_item('mesh', name='B%d' % n)
",
    );
    assert_eq!(e.history.undo.len(), 1);
    e.dispatch(operandi_core::Command::Undo).unwrap();
    assert_eq!(e.scene, before);
}

/// Inside the script, Undo still goes back one command at a time.
#[test]
fn undo_inside_a_long_script_takes_back_one_command() {
    let (mut e, id) = triangle();
    e.history.settings.max_undo_level = 3;
    ok(
        &mut e,
        &format!(
            "import operandi
for y in range(1, 9):
    operandi.set_channel({id}, 'pos.Y', y)
operandi.undo()
"
        ),
    );
    assert_eq!(e.scene.item(id).unwrap().transform.translation.y, 7.);
}

#[test]
fn progress_does_nothing_without_a_window() {
    let mut e = Editor::default();
    let out = ok(
        &mut e,
        "import operandi
with operandi.progress('Bake', total=2) as bar:
    bar.step('One')
    bar.set(2)
    print(bar.cancelled)",
    );
    assert_eq!(out, "False\n");
}

/// A host with a folder for kits' settings.
struct KeepingHost(Editor, std::path::PathBuf);

impl Host for KeepingHost {
    fn run(&mut self, line: &str) -> Result<Option<String>, String> {
        EditorHost(&mut self.0).run(line)
    }
    fn editor(&mut self) -> &mut Editor {
        &mut self.0
    }
    fn kit_settings_folder(&mut self) -> Option<std::path::PathBuf> {
        Some(self.1.clone())
    }
}

#[test]
fn a_kit_keeps_settings_between_runs() {
    let folder = std::env::temp_dir().join(format!("operandi-settings-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let mut host = KeepingHost(Editor::default(), folder.clone());
    let mut run = |code: &str| {
        let _turn = TURN.lock().unwrap_or_else(|p| p.into_inner());
        let code = format!("from operandi import settings\n{code}");
        run_blocking(&mut host, Source::file_text(code, "<test>"))
    };
    let out = run("settings.set('at', {'x': [1, 2.5], 'on': True}, kit='toy')
settings.set('none', None, kit='toy')
settings.set('gone', 1, kit='toy')
settings.remove('gone', kit='toy')");
    assert!(out.ok, "{:?}", out.error);
    let out = run(
        "print(settings.all(kit='toy'), settings.get('at', kit='other'))
print(settings.get('none', 5, kit='toy'), settings.get('gone', 5, kit='toy'))",
    );
    assert_eq!(
        out.output, "{'at': {'on': True, 'x': [1, 2.5]}, 'none': None} None\nNone 5\n",
        "{:?}",
        out.error
    );
    let bad = run("settings.set('a', 1)");
    assert!(bad.error.is_some_and(|e| e.contains("settings needs kit=")));
    let bad = run("settings.set('a', 1, kit='../toy')");
    assert!(bad.error.is_some_and(|e| e.contains("Kit id")));
    let _ = std::fs::remove_dir_all(&folder);
}

/// The rows of a kit's Preferences page are its settings too.
#[test]
fn a_kits_rows_answer_their_defaults_to_its_code() {
    use operandi_core::kit_manifest::KitManifest;
    use operandi_core::kits::kit_setting_rows;
    let folder = std::env::temp_dir().join(format!("operandi-setting-rows-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let kit = KitManifest::parse(
        "[kit]\nid = \"rows_kit\"\nname = \"R\"\nversion = \"1\"\napi_version = 2\nlicence = \"MIT\"
[[setting]]\nkey = \"size\"\nlabel = \"Size\"\nkind = \"number\"\ndefault = 2
[[setting]]\nkey = \"mode\"\nlabel = \"Mode\"\nkind = \"choice\"\nchoices = [\"Fast\", \"Good\"]",
    )
    .unwrap();
    kit_setting_rows::set_kit("rows_kit", "R", &kit.settings);
    let mut host = KeepingHost(Editor::default(), folder.clone());
    let mut run = |code: &str| {
        let _turn = TURN.lock().unwrap_or_else(|p| p.into_inner());
        let code = format!("from operandi import settings\n{code}");
        run_blocking(&mut host, Source::file_text(code, "<test>"))
    };
    let out = run("print(settings.get('size', 9, kit='rows_kit'))
settings.set('mode', 'Good', kit='rows_kit')
print(settings.get('mode', kit='rows_kit'))
settings.remove('mode', kit='rows_kit')
print(settings.get('mode', kit='rows_kit'))");
    assert_eq!(out.output, "2.0\n1\n0\n", "{:?}", out.error);
    let bad = run("settings.set('size', 'big', kit='rows_kit')");
    assert!(bad.error.is_some_and(|e| e.contains("size must be")));
    kit_setting_rows::forget_kit("rows_kit");
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn settings_last_for_the_session_without_a_folder() {
    let mut e = Editor::default();
    let set = "from operandi import settings\nsettings.set('a', [1], kit='session_toy')";
    ok(&mut e, set);
    let read = "from operandi import settings\nprint(settings.get('a', kit='session_toy'))\nsettings.remove('a', kit='session_toy')\nprint(settings.get('a', 2, kit='session_toy'))";
    assert_eq!(ok(&mut e, read), "[1]\n2\n");
}

#[test]
fn a_kit_keeps_data_in_the_scene_as_part_of_the_scripts_undo_step() {
    let mut e = Editor::default();
    let steps = e.history.undo.len();
    let out = ok(
        &mut e,
        "from operandi import scene_data
scene_data.set('at', {'x': [1, 2.5]}, kit='toy')
scene_data.set('none', None, kit='toy')
scene_data.set('gone', 1, kit='toy')
scene_data.remove('gone', kit='toy')
print(scene_data.all(kit='toy'), scene_data.get('at', kit='other'))
print(scene_data.get('none', 5, kit='toy'), scene_data.get('gone', 5, kit='toy'))",
    );
    assert_eq!(out, "{'at': {'x': [1, 2.5]}, 'none': None} None\nNone 5\n");
    assert_eq!(e.history.undo.len(), steps + 1);
    e.dispatch(operandi_core::Command::Undo).unwrap();
    let left = "from operandi import scene_data\nprint(scene_data.all(kit='toy'))";
    assert_eq!(ok(&mut e, left), "{}\n");
    let bad = run(
        &mut e,
        "from operandi import scene_data\nscene_data.set('', 1, kit='toy')",
    );
    assert!(bad.error.is_some_and(|e| e.contains("a name")));
    let bad = run(
        &mut e,
        "from operandi import scene_data\nscene_data.set('a', 1, kit='../toy')",
    );
    assert!(bad.error.is_some_and(|e| e.contains("Kit id")));
}

/// The kinds `operandi.on` checks are the ones the app looks for, and a
/// host that doesn't look says so instead of staying silent.
#[test]
fn on_knows_every_kind_of_change_and_needs_the_app() {
    let mut e = Editor::default();
    let kinds = operandi_core::kits::scene_changes::KINDS;
    let out = ok(
        &mut e,
        "import json, operandi
print(json.dumps(operandi._CHANGE_KINDS))
for args in (('weather', print), ('item_added', 3), ('item_added', print)):
    try:
        operandi.on(*args, kit='deaf')
    except (ValueError, TypeError, operandi.CommandError) as err:
        print(type(err).__name__)
print(operandi._kit_heard['deaf'])",
    );
    let expected = serde_json::to_string(kinds).unwrap().replace(",", ", ");
    assert_eq!(
        out,
        format!("{expected}\nValueError\nTypeError\nCommandError\n[]\n")
    );
}

#[test]
fn a_listener_hears_only_the_items_and_parts_it_asked_for() {
    let mut e = Editor::default();
    let out = ok(
        &mut e,
        "import operandi
S = operandi._Subscription
event = {'kind': 'item_changed', 'cause': 'edit', 'items': [
    {'id': 1, 'what': ['name']}, {'id': 2, 'what': ['mesh', 'transform']}]}
print([i['id'] for i in S('k', 'item_changed', print, None, None)._wanted(event)['items']])
print([i['id'] for i in S('k', 'item_changed', print, None, 'transform')._wanted(event)['items']])
print(S('k', 'item_changed', print, [1], ['mesh'])._wanted(event))
print(S('k', 'item_added', print, None, None)._wanted(event))
print(S('k', 'item_added', print, None, None)._wanted({'kind': 'resync', 'cause': 'edit'})['kind'])",
    );
    assert_eq!(out, "[1, 2]\n[2]\nNone\nNone\nresync\n");
}

/// Without a window there is no button to change, so a kit's `start` that
/// greys one still runs.
#[test]
fn command_state_does_nothing_without_a_window() {
    let mut e = Editor::default();
    let out = ok(
        &mut e,
        "import operandi
print(operandi.command_state('toy.go', enabled=False, reason='Connect first', lit=True))
print(operandi.command_state('go', enabled=True, kit='toy'))",
    );
    assert_eq!(out, "None\nNone\n");
    assert!(e.history.undo.is_empty());
}
