//! A kit in its own process calling Operandi: the same module, the same
//! answers and the same undo steps as a script in this process.
use super::*;
use operandi_core::Editor;
use operandi_kit_worker::api::fixture::Request;
use operandi_kit_worker::api::interaction::Input;
use operandi_kit_worker::{Notice, Post};
use operandi_python::kit_jobs::{self, KitJob};
use operandi_python::{EditorHost, Outcome, Script, Source, run_blocking};

const ENTRY: &str = r#"
import threading
import operandi

def callback(request):
    if request['input'].get('text') == 'call':
        operandi.run('mesh.new')
    return {'kind': 'echo', 'value': request}

def start(kit):
    print('start', kit.id, kit.name)
    operandi.run('mesh.new')

def stop():
    print('stop')

def from_a_thread():
    def work():
        try:
            operandi.run('mesh.new')
        except RuntimeError as e:
            print('refused:', e)
        operandi.post(lambda: operandi.run('mesh.new'), 'Handed Over', kit='jobs_kit')
    threading.Thread(target=work).start()

def spin():
    while True:
        pass
"#;

/// Everything a script reads or writes takes another way through the pipe.
const SCRIPT: &str = r#"
import array
import operandi
operandi.run("mesh.new")
cube = operandi.query("operandi.selection.query")["item"]
points = [(0, 0, 0), (1, 0, 0), (1, 1, 0), (0, 1, 0.1)]
operandi.mesh_set(points, [[0, 1, 2, 3]], materials=["Red"])
print(operandi.mesh_get(data=True))
print(list(array.array("d", operandi.mesh_get(flat=True)["points"])))
with operandi.undo_group("Two Meshes"):
    print(operandi.put_items([
        {"name": "A", "points": points, "polygons": [[0, 1, 2]], "tags": {"k": "v"}},
        {"name": "B", "kind": "group"},
    ]))
for bad in (
    lambda: operandi.run("mesh.new nonsense:1"),
    lambda: operandi.mesh_get(999999),
    lambda: operandi.put_items([{"points": points, "polygons": [[0, 1, 9]]}]),
):
    try:
        bad()
        print("no error")
    except Exception as e:
        print("error:", e)
print(operandi.selection())
print(operandi.history())
"#;

fn jobs_kit(root: &std::path::Path) -> Worker {
    let python = operandi_python::version().unwrap();
    let minor = python.split('.').nth(1).unwrap();
    fs::write(
        root.join("kit.toml"),
        "[kit]\nid = \"jobs_kit\"\nname = \"Jobs Kit\"\nversion = \"0.1.0\"\napi_version = 4\nlicence = \"MIT\"\n\n[runtime]\npython = \"entry.py\"\n",
    )
    .unwrap();
    fs::write(root.join("entry.py"), ENTRY).unwrap();
    fs::write(
        root.join(LOCK_FILE),
        format!(
            "target = {:?}\npython_tag = \"cpython-3{minor}\"\n{}",
            this_platform(),
            lock_entry("entry.py", ENTRY.as_bytes(), "0.1.0")
        ),
    )
    .unwrap();
    start(WorkerPackage::read(root).unwrap())
}

fn begin(worker: &Worker, job: KitJob) -> Script {
    Script::start_in(&worker.jobs(), Source::kit(job.code, &job.kit, job.label)).unwrap()
}

fn finish(mut script: Script, editor: &mut Editor) -> Outcome {
    let end = Instant::now() + WAIT;
    loop {
        if let Some(done) = script.pump(&mut EditorHost(editor), Duration::from_millis(20)) {
            return done;
        }
        assert!(Instant::now() < end, "the job didn't end");
    }
}

fn command(name: &str) -> KitJob {
    kit_jobs::command_job("jobs_kit", name, name, &serde_json::Map::new())
}

fn labels(editor: &Editor) -> Vec<String> {
    let steps = editor.history.undo.iter();
    steps.map(|step| step.label.clone()).collect()
}

fn text_request(worker: &Worker, sequence: u64, text: &str) -> Request {
    let recording: Recording = serde_json::from_str(RECORDING).unwrap();
    let mut request = recording.exchanges[0].request.clone();
    request.stamp.generation = worker.generation();
    request.stamp.sequence = Sequence(sequence);
    request.input = Input::Text { text: text.into() };
    request
}

#[test]
fn kit_worker_scripts_answer_the_same_here_and_in_a_kits_process() {
    let root = Scratch::new("jobs-parity");
    let worker = jobs_kit(&root.0);
    let source = Source::kit(SCRIPT, "jobs_kit", "Everything");
    let (mut here, mut there) = (Editor::default(), Editor::default());
    let local = run_blocking(&mut EditorHost(&mut here), source.clone());
    assert_eq!(local.error, None);
    assert!(!local.output.contains("no error"), "{}", local.output);
    let remote = finish(
        Script::start_in(&worker.jobs(), source).unwrap(),
        &mut there,
    );
    assert_eq!(remote, local);
    assert_eq!(labels(&there), ["Everything"]);
    assert_eq!(labels(&there), labels(&here));
    assert_eq!(there.scene.items.len(), here.scene.items.len());

    let failed = Source::file_text("import operandi\n1 / 0\n", "bad.py");
    let local = run_blocking(&mut EditorHost(&mut here), failed.clone());
    let remote = finish(
        Script::start_in(&worker.jobs(), failed).unwrap(),
        &mut there,
    );
    assert!(
        local
            .error
            .as_deref()
            .unwrap()
            .contains("ZeroDivisionError")
    );
    assert_eq!(remote, local);
}

#[test]
fn kit_worker_start_stop_and_posted_work_take_turns() {
    let root = Scratch::new("jobs-turns");
    let mut worker = jobs_kit(&root.0);
    let abilities = worker.abilities();
    assert!(abilities.jobs && abilities.start && abilities.stop);
    let mut editor = Editor::default();
    let begun = begin(&worker, kit_jobs::start_own_job("jobs_kit", "Jobs Kit"));
    let done = finish(begun, &mut editor);
    assert_eq!(done.error, None);
    assert_eq!(done.output, "start jobs_kit Jobs Kit\n");
    assert_eq!(labels(&editor), ["Start Jobs Kit"]);

    // The kit's own thread can't call Operandi; it hands its work over.
    let done = finish(begin(&worker, command("from_a_thread")), &mut editor);
    assert_eq!(done.error, None);
    let end = Instant::now() + WAIT;
    let mut printed = done.output;
    let post = loop {
        let mut posts = Vec::new();
        for notice in worker.take_notices() {
            match notice {
                Notice::Print { text, .. } => printed.push_str(&text),
                Notice::Post(post) => posts.push(post),
            }
        }
        if let Some(post) = posts.pop() {
            break post;
        }
        assert!(Instant::now() < end, "nothing was posted: {printed}");
        std::thread::sleep(Duration::from_millis(1));
    };
    assert!(printed.contains("refused: "), "{printed}");
    assert!(printed.contains("operandi.post"), "{printed}");
    let label = "Handed Over".to_owned();
    assert_eq!(post, Post { label, timer: None });
    let job = kit_jobs::posted_job("jobs_kit", &post.label, post.timer);
    assert_eq!(finish(begin(&worker, job), &mut editor).error, None);
    assert_eq!(labels(&editor), ["Start Jobs Kit", "Handed Over"]);

    let stop = kit_jobs::stop_job("jobs_kit", "Jobs Kit");
    assert_eq!(finish(begin(&worker, stop), &mut editor).output, "stop\n");
}

#[test]
fn kit_worker_answers_callbacks_during_a_job_which_stop_ends() {
    let root = Scratch::new("jobs-callbacks");
    let mut worker = jobs_kit(&root.0);
    let mut editor = Editor::default();
    let script = begin(&worker, command("spin"));
    let other = Source::kit("", "jobs_kit", "Other");
    let refused = Script::start_in(&worker.jobs(), other).err();
    assert_eq!(refused.as_deref(), Some(operandi_kit_worker::JOB_BUSY));
    // Far less than the job takes: its time only counts while no job runs.
    let request = text_request(&worker, 1, "hello");
    worker
        .submit(request.clone(), Duration::from_millis(1))
        .unwrap();
    let Event::Reply(reply) = wait(&mut worker, Some(request.basis)) else {
        panic!("expected the echo");
    };
    assert_eq!(reply.stamp, request.stamp);
    script.stop();
    let done = finish(script, &mut editor);
    assert!(done.error.unwrap().contains("KeyboardInterrupt"));

    // Nor is a Stop lost that comes before the job's first line runs.
    for _ in 0..50 {
        let script = begin(&worker, command("spin"));
        script.stop();
        let done = finish(script, &mut editor);
        assert!(done.error.unwrap().contains("KeyboardInterrupt"));
    }

    // Stop doesn't reach the next job, and a kit that dies ends its job.
    let done = finish(begin(&worker, command("stop")), &mut editor);
    assert_eq!(done.error, None);
    let script = begin(&worker, command("spin"));
    worker.stop();
    let done = finish(script, &mut editor);
    assert_eq!(done.error.as_deref(), Some("The kit's program stopped"));
}

#[test]
fn kit_worker_callbacks_may_not_call_operandi() {
    let root = Scratch::new("jobs-pure");
    let mut worker = jobs_kit(&root.0);
    let request = text_request(&worker, 1, "call");
    worker.submit(request.clone(), WAIT).unwrap();
    let end = Instant::now() + WAIT;
    let error = loop {
        match worker.poll(Some(request.basis)) {
            Err(error) => break error.to_string(),
            Ok(event) => assert!(event.is_none(), "{event:?}"),
        }
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(1));
    };
    assert!(error.contains("operandi.post"), "{error}");
}
