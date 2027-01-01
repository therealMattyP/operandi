use operandi_core::kits::kit_folder;
use operandi_core::kits::kit_get::sha256_hex;
use operandi_core::kits::kit_manifest::this_platform;
use operandi_core::kits::kit_worker_package::LOCK_FILE;
use operandi_core::kits::kit_worker_package::WorkerPackage;
use operandi_kit_worker::api::fixture::{Recording, Reply};
use operandi_kit_worker::api::identity::{Sequence, SnapshotBasis};
use operandi_kit_worker::{Event, WORKER_ARG, Worker};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const CONTRACT: &str = include_str!("../../../fixtures/kit-api/v1/contract.toml");
const RECORDING: &str = include_str!("../../../fixtures/kit-api/v1/exchanges.json");
const WAIT: Duration = Duration::from_secs(10);
// The full suite may launch a newly linked debug app cold while other test
// programs start. Production uses the already-running host executable.
// 30 s timed out in Mac merge checks (2026-12-17: 7 tests at once).
const COLD_APP_START: Duration = Duration::from_secs(90);

struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("operandi-worker-{tag}-{}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn wait(worker: &mut Worker, basis: Option<SnapshotBasis>) -> Event {
    let timeout = if basis.is_none() {
        COLD_APP_START
    } else {
        WAIT
    };
    let end = Instant::now() + timeout;
    loop {
        if let Some(event) = worker.poll(basis).unwrap() {
            return event;
        }
        assert!(Instant::now() < end, "worker delivered no event");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn start(package: WorkerPackage) -> Worker {
    let stage = package.stage().unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_operandi-app"));
    command.arg(WORKER_ARG).arg(stage.directory());
    let mut worker = Worker::spawn(&mut command, COLD_APP_START).unwrap();
    worker.keep_alive(stage);
    assert!(matches!(wait(&mut worker, None), Event::Ready));
    worker
}

fn expect_echo(worker: &mut Worker, sequence: u64, bulk: Option<&[u8]>) {
    let recording: Recording = serde_json::from_str(RECORDING).unwrap();
    let mut request = recording.exchanges[0].request.clone();
    request.stamp.generation = worker.generation();
    request.stamp.sequence = Sequence(sequence);
    let input = bulk.map(|bytes| worker.pages().publish(bytes).unwrap());
    worker.submit_bulk(request.clone(), input, WAIT).unwrap();
    let reply = match wait(worker, Some(request.basis)) {
        Event::Reply(reply) if bulk.is_none() => reply,
        Event::BulkReply(reply, range) => {
            assert_eq!(worker.pages().read(range).unwrap().as_ref(), bulk.unwrap());
            worker.pages().release(range);
            reply
        }
        event => panic!("unexpected event {event:?}"),
    };
    assert_eq!(reply.stamp, request.stamp);
    assert_eq!(reply.body, Reply::Echo { value: request });
}

#[test]
fn kit_worker_app_executable_starts_an_installed_echo_without_a_window() {
    let root = Scratch::new("app-echo");
    fs::write(root.0.join("kit.toml"), CONTRACT).unwrap();
    let kits = root.0.join("installed");
    // Put the source and the destination beside one another.
    let source = root.0.join("source");
    fs::create_dir(&source).unwrap();
    fs::rename(root.0.join("kit.toml"), source.join("kit.toml")).unwrap();
    kit_folder::install(&source, &kits, false).unwrap();
    let mut worker = start(WorkerPackage::read(&kits.join("loom")).unwrap());
    expect_echo(&mut worker, 1, Some(b"fixture bytes"));
}

fn lock_entry(path: &str, bytes: &[u8], version: &str) -> String {
    format!(
        "\n[[file]]\npath = {path:?}\nsha256 = {:?}\nversion = {version:?}\nlicence = \"GPL-3.0-or-later\"\n",
        sha256_hex(bytes)
    )
}

#[cfg(feature = "python")]
fn python_package(root: &std::path::Path, version: u32) -> WorkerPackage {
    let entry = format!(
        r#"import json
from pathlib import Path
import worker_number
import operandi_kit

assert worker_number.VERSION == {version}
assert operandi_kit.has_dependency('worker-number')
assert operandi_kit.capability('fixture.echo', 1) is not None
assert operandi_kit.capability('scene.raycast', 1) is None
assert 'site' not in __import__('sys').modules
with Path(__file__).with_name('fixture.json').open(encoding='utf-8') as file:
    replies = {{x['request']['target']['kind']: x['reply']['body'] for x in json.load(file)['exchanges']}}

def callback(request):
    kind = request['target']['kind']
    if kind == 'echo':
        return {{'kind': 'echo', 'value': request}}
    return replies[kind]

def callback_bulk(request, data):
    return callback(request), data
"#
    );
    let (wheel, bytes): (&str, &[u8]) = match version {
        1 => (
            "worker_number-1.0-py3-none-any.whl",
            include_bytes!("../../../fixtures/kit-worker/worker_number-1.0-py3-none-any.whl"),
        ),
        2 => (
            "worker_number-2.0-py3-none-any.whl",
            include_bytes!("../../../fixtures/kit-worker/worker_number-2.0-py3-none-any.whl"),
        ),
        _ => unreachable!("wheel version fixture"),
    };
    let version_num = operandi_python::version().expect("this build links Python");
    let minor = version_num.split('.').nth(1).unwrap();
    let mut lock = format!(
        "target = {:?}\npython_tag = \"cpython-3{minor}\"\n",
        this_platform()
    );
    lock.push_str(&lock_entry("entry.py", entry.as_bytes(), "1"));
    lock.push_str(&lock_entry(wheel, bytes, &format!("{version}.0")));
    lock.push_str(&lock_entry("fixture.json", RECORDING.as_bytes(), "1"));
    fs::create_dir_all(root).unwrap();
    fs::write(
        root.join("kit.toml"),
        format!("{CONTRACT}\n[runtime]\npython = \"entry.py\"\n"),
    )
    .unwrap();
    fs::write(root.join(LOCK_FILE), lock).unwrap();
    fs::write(root.join("entry.py"), entry).unwrap();
    fs::write(root.join("fixture.json"), RECORDING).unwrap();
    fs::write(root.join(wheel), bytes).unwrap();
    WorkerPackage::read(root).unwrap()
}

#[cfg(feature = "python")]
#[test]
fn kit_worker_python_children_keep_private_imports_and_run_the_same_fixture() {
    let root = Scratch::new("app-python");
    let mut first = start(python_package(&root.0.join("first"), 1));
    let mut second = start(python_package(&root.0.join("second"), 2));
    expect_echo(&mut first, 1, None);
    let recording: Recording = serde_json::from_str(RECORDING).unwrap();
    for exchange in recording.exchanges.into_iter().skip(1) {
        let mut request = exchange.request;
        request.stamp.generation = first.generation();
        first.submit(request.clone(), WAIT).unwrap();
        let Event::Reply(reply) = wait(&mut first, Some(request.basis)) else {
            panic!("expected a typed reply");
        };
        assert_eq!(reply.stamp, request.stamp);
        assert_eq!(reply.body, exchange.reply.body);
    }
    expect_echo(&mut second, 1, Some(b"copied Python bytes"));
    first.stop();
    expect_echo(&mut second, 2, None);
}

#[cfg(unix)]
#[test]
fn kit_worker_native_child_loads_lane_a_frozen_binary() {
    let root = Scratch::new("native");
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/kit-api/v1");
    let library = format!("fixture{}", std::env::consts::DLL_SUFFIX);
    assert!(
        Command::new("cc")
            .args(["-shared", "-fPIC"])
            .arg(fixtures.join("old_kit.c"))
            .arg("-o")
            .arg(root.0.join(&library))
            .status()
            .unwrap()
            .success()
    );
    let bytes = fs::read(root.0.join(&library)).unwrap();
    let target = this_platform();
    fs::write(
        root.0.join("kit.toml"),
        format!("{CONTRACT}\n[runtime.native]\n{target} = {library:?}\n"),
    )
    .unwrap();
    fs::write(
        root.0.join(LOCK_FILE),
        format!(
            "target = {target:?}\n{}",
            lock_entry(&library, &bytes, "4.0")
        ),
    )
    .unwrap();
    expect_echo(&mut start(WorkerPackage::read(&root.0).unwrap()), 1, None);
}

#[cfg(feature = "python")]
#[path = "kit_worker/jobs.rs"]
mod jobs;

#[cfg(feature = "python")]
mod live_sample {
    use super::*;
    use operandi_core::editor::kit_edit::{Unit, describe};
    use operandi_core::editor::kit_events::EventKind;
    use operandi_core::editor::kit_request::{EditGrant, EditRequest};
    use operandi_core::{Command as EditCommand, Editor, persistence};
    use operandi_kit_api::fixture::{Request, Response, Target};
    use operandi_kit_api::identity::{
        Element, ElementBasis, ElementKind, ItemId, RequestStamp, SurfaceId, ToolSession,
        TopologyGeneration, ViewInstance, WidgetId,
    };
    use operandi_kit_api::interaction::{Button, Input, Modifiers, Pick};
    use operandi_kit_api::value::{ChannelAddress, Value};

    const ENTRY: &str = include_str!("../../../examples/kits/loom/worker/entry.py");
    const MANIFEST: &str = include_str!("../../../examples/kits/loom/worker/kit.toml");

    fn install(root: &std::path::Path) -> WorkerPackage {
        let source = root.join("source");
        fs::create_dir(&source).unwrap();
        fs::write(source.join("kit.toml"), MANIFEST).unwrap();
        fs::write(source.join("entry.py"), ENTRY).unwrap();
        let python = operandi_python::version().unwrap();
        let minor = python.split('.').nth(1).unwrap();
        let lock = format!(
            "target = {:?}\npython_tag = \"cpython-3{minor}\"\n{}",
            this_platform(),
            lock_entry("entry.py", ENTRY.as_bytes(), "0.1.0"),
        );
        fs::write(source.join(LOCK_FILE), lock).unwrap();
        let kits = root.join("installed");
        kit_folder::install(&source, &kits, false).unwrap();
        WorkerPackage::read(&kits.join("loom_worker")).unwrap()
    }

    fn exchange(
        worker: &mut Worker,
        basis: SnapshotBasis,
        sequence: u64,
        target: Target,
        input: Input,
    ) -> (Request, Response) {
        let request = Request {
            stamp: RequestStamp {
                generation: worker.generation(),
                document: basis.document,
                sequence: Sequence(sequence),
            },
            basis,
            target,
            modifiers: Modifiers::default(),
            input,
        };
        worker.submit(request.clone(), WAIT).unwrap();
        let Event::Reply(response) = wait(worker, Some(basis)) else {
            panic!("worker must return a regular callback reply");
        };
        (request, *response)
    }

    fn apply(editor: &mut Editor, request: &Request, response: Response, grant: &EditGrant) {
        let edit = EditRequest::from_callback(editor, request).unwrap();
        let plan = edit.resolve(response, grant).unwrap().unwrap();
        edit.commit(editor, grant, plan).unwrap();
    }

    fn height(editor: &Editor, id: ItemId) -> f64 {
        let channel = describe(
            &editor.scene,
            ChannelAddress {
                item: id,
                key: "pos.Y".into(),
            },
        )
        .unwrap();
        assert_eq!(channel.unit, Unit::Metres);
        let Value::Number(value) = channel.value else {
            panic!("expected numeric height")
        };
        value
    }

    #[test]
    fn kit_worker_live_sample_edits_notifies_undoes_and_reopens() {
        let root = Scratch::new("live-sample");
        let package = install(&root.0);
        assert!(package.interaction.events);
        let mut worker = start(package);
        let grant = EditGrant {
            generation: worker.generation(),
            packages: Default::default(),
            package_fields: Default::default(),
            builtin_channels: true,
        };
        let mut editor = Editor::default();
        let sub = editor
            .subscribe_kit_events(worker.generation(), &[EventKind::SceneLoaded])
            .unwrap();
        editor.kit_scene_loaded();
        let event = editor
            .take_kit_events(worker.generation(), sub)
            .unwrap()
            .batch;
        let (_, reply) = exchange(
            &mut worker,
            editor.kit_callback_basis(),
            1,
            Target::Observe,
            Input::Events { batch: event },
        );
        assert_eq!(reply.body, Reply::Observed);
        editor.dispatch(EditCommand::NewMesh).unwrap();
        let item = editor.scene.active().unwrap();
        let id = ItemId(item.id);
        let element = Element {
            basis: ElementBasis {
                item: id,
                surface: SurfaceId(1),
                topology: TopologyGeneration(item.mesh.stamp()),
            },
            kind: ElementKind::Polygon,
            index: 0,
        };
        let tool = Target::Tool {
            session: ToolSession(1),
            view: ViewInstance(1),
            handle: None,
        };
        let press = Input::PickedPress {
            point: [0.0, 120.0],
            button: Button::Primary,
            pick: Pick::Hit {
                position: [0.0; 3],
                normal: [0.0, 1.0, 0.0],
                distance: 2.0,
                item: id,
                element: Some(element),
                source: Some(element),
            },
        };
        let (_, reply) = exchange(
            &mut worker,
            editor.kit_callback_basis(),
            2,
            tool.clone(),
            press,
        );
        assert!(matches!(reply.body, Reply::Tool { ref draw, edit: None, .. } if !draw.is_empty()));
        let release = |y| Input::Release {
            point: [0.0, y],
            button: Button::Primary,
        };
        let (request, response) = exchange(
            &mut worker,
            editor.kit_callback_basis(),
            3,
            tool,
            release(60.0),
        );
        apply(&mut editor, &request, response, &grant);
        assert_eq!(height(&editor, id), 0.5);

        let widget = Target::Widget {
            view: ViewInstance(2),
            widget: WidgetId(1),
        };
        let (request, response) = exchange(
            &mut worker,
            editor.kit_callback_basis(),
            4,
            widget,
            release(0.0),
        );
        apply(&mut editor, &request, response, &grant);
        assert_eq!(height(&editor, id), 1.0);
        assert!(EditRequest::from_callback(&mut editor, &request).is_err());
        editor.dispatch(EditCommand::Undo).unwrap();
        assert_eq!(height(&editor, id), 0.5);
        editor.dispatch(EditCommand::Redo).unwrap();
        assert_eq!(height(&editor, id), 1.0);

        let scene_file = root.0.join("live.opscene");
        persistence::save(&scene_file, &editor.scene).unwrap();
        drop(worker);
        let reopened = Editor {
            scene: persistence::load(&scene_file).unwrap(),
            ..Default::default()
        };
        assert_eq!(height(&reopened, id), 1.0);
    }
}

#[cfg(feature = "python")]
#[test]
fn kit_worker_runs_the_named_python_mesh_positions_callback() {
    let root = Scratch::new("mesh-positions");
    let path = &root.0;
    let manifest = lift_manifest();
    let entry = include_bytes!("../../../fixtures/kit-api/lift/lift.py");
    fs::write(path.join("lift.py"), entry).unwrap();
    fs::write(
        path.join("kit.toml"),
        format!("{manifest}\n[runtime]\npython = \"lift.py\"\n"),
    )
    .unwrap();
    let version = operandi_python::version().unwrap();
    let minor = version.split('.').nth(1).unwrap();
    fs::write(
        path.join(LOCK_FILE),
        format!(
            "target = {:?}\npython_tag = \"cpython-3{minor}\"\n{}",
            this_platform(),
            lock_entry("lift.py", entry, "0.2.0"),
        ),
    )
    .unwrap();
    expect_lift(start(WorkerPackage::read(path).unwrap()));
}

#[cfg(unix)]
#[test]
fn kit_worker_runs_the_named_native_mesh_positions_callback() {
    let root = Scratch::new("native-mesh-positions");
    let path = &root.0;
    let manifest = lift_manifest();
    let crate_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let library = format!("lift{}", std::env::consts::DLL_SUFFIX);
    let compiled = Command::new("cc")
        .args(["-std=c11", "-shared", "-fPIC"])
        .arg("-I")
        .arg(crate_path.join("../operandi-kit-api/include"))
        .arg(crate_path.join("../../fixtures/kit-api/lift/lift_worker.c"))
        .arg("-o")
        .arg(path.join(&library))
        .status()
        .unwrap();
    assert!(compiled.success());
    let target = this_platform();
    let bytes = fs::read(path.join(&library)).unwrap();
    fs::write(
        path.join("kit.toml"),
        format!("{manifest}\n[runtime.native]\n{target} = {library:?}\n"),
    )
    .unwrap();
    fs::write(
        path.join(LOCK_FILE),
        format!(
            "target = {target:?}\n{}",
            lock_entry(&library, &bytes, "0.2.0")
        ),
    )
    .unwrap();
    expect_lift(start(WorkerPackage::read(path).unwrap()));
}

#[cfg(any(feature = "python", unix))]
fn lift_manifest() -> String {
    include_str!("../../../fixtures/kit-api/lift/kit.toml")
        .replace(
            "api_version = 4",
            "api_version = 4\nrequired_capabilities = [\"mesh.positions@1\"]",
        )
        .replace("callback = \"lift\"", "callback = \"lift_worker\"")
}

#[cfg(any(feature = "python", unix))]
fn expect_lift(mut worker: Worker) {
    use operandi_kit_api::fixture::{EvaluationKind, Target};
    use operandi_kit_api::interaction::Input;
    use serde_json::json;

    expect_echo(&mut worker, 1, None);
    let mut request = serde_json::from_str::<Recording>(RECORDING)
        .unwrap()
        .exchanges
        .remove(0)
        .request;
    request.stamp.generation = worker.generation();
    request.stamp.sequence = Sequence(2);
    request.target = Target::Evaluate {
        callback: "lift_worker".into(),
        kind: EvaluationKind::MeshPositions,
    };
    request.input = Input::Evaluate {
        arguments: json!({ "mesh": { "points": 1 }, "values": { "height": 2.0 } }),
    };
    let packet: Vec<u8> = [1.0f64, 2.0, 3.0, 0.25]
        .into_iter()
        .flat_map(f64::to_le_bytes)
        .collect();
    let page = worker.pages().publish(&packet).unwrap();
    worker
        .submit_bulk(request.clone(), Some(page), WAIT)
        .unwrap();
    worker.pages().release(page);
    let Event::BulkReply(reply, page) = wait(&mut worker, Some(request.basis)) else {
        panic!("expected a Mesh Stack position packet");
    };
    assert_eq!(reply.stamp, request.stamp);
    assert_eq!(
        reply.body,
        Reply::Evaluated {
            basis: request.basis,
            values: Vec::new()
        }
    );
    let output: Vec<u8> = [1.0f64, 2.5, 3.0]
        .into_iter()
        .flat_map(f64::to_le_bytes)
        .collect();
    assert_eq!(worker.pages().read(page).unwrap().as_ref(), output);
    worker.pages().release(page);
}

#[cfg(feature = "python")]
#[test]
fn kit_worker_runs_a_typed_channel_driver_as_one_batch() {
    use operandi_kit_api::fixture::{EvaluationKind, Target};
    use operandi_kit_api::interaction::Input;
    use operandi_kit_api::value::Value;
    use serde_json::json;

    let scratch = Scratch::new("channel-drivers");
    let root = &scratch.0;
    let manifest = include_str!("../../../fixtures/kit-api/channel-drivers/kit.toml");
    let source = include_bytes!("../../../fixtures/kit-api/channel-drivers/drivers.py");
    let python = operandi_python::version().unwrap();
    let minor = python.split('.').nth(1).unwrap();
    fs::write(root.join("drivers.py"), source).unwrap();
    fs::write(
        root.join(LOCK_FILE),
        format!(
            "target = {:?}\npython_tag = \"cpython-3{minor}\"\n{}",
            this_platform(),
            lock_entry("drivers.py", source, "0.1.0")
        ),
    )
    .unwrap();
    let path = root.join("kit.toml");
    fs::write(
        &path,
        manifest.replace("kind = \"number\"", "kind = \"bool\""),
    )
    .unwrap();
    assert!(
        WorkerPackage::read(root).is_err(),
        "reject a wrongly typed port default"
    );
    fs::write(&path, manifest).unwrap();
    let package = WorkerPackage::read(root).unwrap();
    assert_eq!(package.drivers()[0].outputs.len(), 2);
    assert!(package.drivers()[2].inputs[0].repeat);
    let mut worker = start(package);
    let mut request = serde_json::from_str::<Recording>(RECORDING)
        .unwrap()
        .exchanges
        .remove(0)
        .request;
    request.stamp.generation = worker.generation();
    request.stamp.sequence = Sequence(1);
    request.target = Target::Evaluate {
        callback: "split".into(),
        kind: EvaluationKind::ChannelDriver,
    };
    request.input = Input::Evaluate {
        arguments: json!({ "inputs": [{ "type": "number", "value": 3.0 }] }),
    };
    worker.submit(request.clone(), WAIT).unwrap();
    let Event::Reply(reply) = wait(&mut worker, Some(request.basis)) else {
        panic!("expected a typed channel reply");
    };
    assert_eq!(reply.stamp, request.stamp);
    assert_eq!(
        reply.body,
        Reply::Evaluated {
            basis: request.basis,
            values: vec![Value::Number(3.0), Value::Number(6.0)]
        }
    );
}

/// Kit items that draw themselves: the sample kit's `draw_marker` runs in a
/// real Python worker and answers one request with its whole draw list,
/// which the shared validator accepts as an item drawing.
#[cfg(feature = "python")]
#[test]
fn kit_worker_runs_an_item_drawing_callback() {
    use operandi_core::kits::kit_draw_check::{self, Profile};
    use operandi_kit_api::fixture::{EvaluationKind, Target};
    use operandi_kit_api::interaction::{Input, Primitive, Space};
    use serde_json::json;

    let scratch = Scratch::new("item-draw");
    let root = &scratch.0;
    let manifest = include_str!("../../../fixtures/kit-api/item-draw/kit.toml");
    let source = include_bytes!("../../../fixtures/kit-api/item-draw/marker.py");
    let python = operandi_python::version().unwrap();
    let minor = python.split('.').nth(1).unwrap();
    fs::write(root.join("marker.py"), source).unwrap();
    fs::write(
        root.join(LOCK_FILE),
        format!(
            "target = {:?}\npython_tag = \"cpython-3{minor}\"\n{}",
            this_platform(),
            lock_entry("marker.py", source, "0.1.0")
        ),
    )
    .unwrap();
    fs::write(root.join("kit.toml"), manifest).unwrap();
    let package = WorkerPackage::read(root).unwrap();
    assert_eq!(package.items()[0].draw.as_deref(), Some("draw_marker"));
    let mut worker = start(package);
    let mut request = serde_json::from_str::<Recording>(RECORDING)
        .unwrap()
        .exchanges
        .remove(0)
        .request;
    request.stamp.generation = worker.generation();
    request.stamp.sequence = Sequence(1);
    request.target = Target::Evaluate {
        callback: "draw_marker".into(),
        kind: EvaluationKind::ItemDraw,
    };
    request.input = Input::Evaluate {
        arguments: json!({
            "item": 5,
            "name": "Ring Marker",
            "values": { "radius": 2.0, "spokes": 3, "outline": true, "solid": true },
        }),
    };
    worker.submit(request.clone(), WAIT).unwrap();
    let Event::Reply(reply) = wait(&mut worker, Some(request.basis)) else {
        panic!("expected an item drawing");
    };
    assert_eq!(reply.stamp, request.stamp);
    let Reply::Drawn { basis, draw } = reply.body else {
        panic!("expected a drawn reply");
    };
    assert_eq!(basis, request.basis);
    // Ring, centre, label, three spokes, the dashed outline and the
    // shaded pyramid.
    assert_eq!(draw.len(), 8);
    assert!(draw.iter().all(|mark| mark.space == Space::ItemMetres));
    assert!(matches!(
        draw[0].primitive,
        Primitive::Ring { radius, .. } if radius == 2.0
    ));
    assert!(matches!(
        &draw[6].primitive,
        Primitive::Polyline { points, closed: true, dashed: true } if points.len() == 4
    ));
    assert_eq!(
        draw[6].color,
        Some([1., 0.5, 0.]),
        "the outline's own colour"
    );
    assert_eq!(draw[0].color, None, "the ring keeps the theme's");
    assert!(matches!(
        &draw[7].primitive,
        Primitive::Mesh { points, triangles, colors }
            if points.len() == 5 && triangles.len() == 6 && colors.len() == 5
    ));
    assert_eq!(
        kit_draw_check::check(&draw, &Profile::item(1 << 20)),
        Ok(())
    );
    // A ray marched surface: its numbers come as the reply's bulk data.
    request.stamp.sequence = Sequence(2);
    request.input = Input::Evaluate {
        arguments: json!({
            "item": 5,
            "name": "Ring Marker",
            "values": { "radius": 2.0, "spokes": 0, "outline": false, "surface": true },
            "shaders": [],
        }),
    };
    worker.submit(request.clone(), WAIT).unwrap();
    let Event::BulkReply(reply, page) = wait(&mut worker, Some(request.basis)) else {
        panic!("expected a drawing with bulk data");
    };
    let bulk = worker.pages().read(page).unwrap().as_ref().to_vec();
    worker.pages().release(page);
    let Reply::Drawn { draw, .. } = reply.body else {
        panic!("expected a drawn reply");
    };
    let Primitive::Sdf {
        shader_id,
        shader,
        params,
        params_packet: Some([start, count]),
        ..
    } = &draw[3].primitive
    else {
        panic!(
            "expected a surface with its numbers in the bulk data: {:?}",
            draw[3]
        );
    };
    assert_eq!((shader_id.as_str(), params.len()), ("sphere", 0));
    assert!(shader.as_deref().is_some_and(|s| s.contains("kit_dist")));
    assert_eq!((*start, *count), (0, 4));
    let floats: Vec<f32> = bulk
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
        .collect();
    assert_eq!(floats, [1.0, 0.9, 0.3, 0.1]);
}

/// Compiled kits' tools and whole-mesh steps (`op_mesh_evaluate_<name>`),
/// with the example kits `examples/kits/native_demo` (C) and `rust_demo`,
/// which have the same two tools. The C one needs `cc`, so only the Rust one
/// runs on Windows.
mod native_mesh {
    use super::*;
    use glam::{DVec2, DVec3};
    use operandi_core::kits::mesh_packet::{Applied, Outgoing, apply};
    use operandi_core::meshop_types::SelElement;
    use operandi_core::{Face, Mesh};
    use operandi_kit_api::fixture::{EvaluationKind, Request, Target};
    use operandi_kit_api::interaction::Input;
    use operandi_kit_api::tool_event::{pack, unpack};
    use serde_json::{Value, json};

    const BASIS: u64 = 41;

    fn example() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/kits")
    }

    /// The package of the example kit `id` with `built` as its library.
    fn package(root: &Scratch, id: &str, built: &Path) -> WorkerPackage {
        let path = &root.0;
        let library = format!("{id}{}", std::env::consts::DLL_SUFFIX);
        fs::copy(example().join(id).join("kit.toml"), path.join("kit.toml")).unwrap();
        let bytes = fs::read(built).unwrap();
        fs::write(path.join(&library), &bytes).unwrap();
        fs::write(
            path.join(LOCK_FILE),
            format!(
                "target = {:?}\n{}",
                this_platform(),
                lock_entry(&library, &bytes, "1.0.0")
            ),
        )
        .unwrap();
        WorkerPackage::read(path).unwrap()
    }

    /// `source` as a library in `folder`, compiled the way the C example's
    /// package.py does it.
    #[cfg(unix)]
    fn compile_c(folder: &Path, source: &Path, define: Option<&str>) -> PathBuf {
        let built = folder.join("built");
        let compiled = Command::new("cc")
            .args([
                "-std=c11", "-Wall", "-Wextra", "-Werror", "-shared", "-fPIC",
            ])
            .args(define)
            .arg("-I")
            .arg(example().join("../../crates/operandi-kit-api/include"))
            .arg(source)
            .arg("-o")
            .arg(&built)
            .arg("-lm")
            .status()
            .unwrap();
        assert!(compiled.success());
        built
    }

    /// The Rust example at `source` built in `folder`. Cargo downloads the
    /// few small crates in its Cargo.lock when they aren't here yet, as in a
    /// CI job that only runs tests; with the versions Operandi's own
    /// Cargo.lock names, a build of Operandi has them already.
    fn compile_rust(source: &Path, folder: &Path) -> PathBuf {
        let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
        let compiled = Command::new(cargo)
            .args(["build", "--locked", "--manifest-path"])
            .arg(source.join("Cargo.toml"))
            .arg("--target-dir")
            .arg(folder)
            // rustup reads which Rust to use from the folder it starts in: a
            // copy outside the repository has no rust-toolchain.toml, and
            // not every computer has a default Rust.
            .current_dir(example())
            .status()
            .unwrap();
        assert!(compiled.success());
        let (prefix, suffix) = (std::env::consts::DLL_PREFIX, std::env::consts::DLL_SUFFIX);
        folder.join(format!("debug/{prefix}rust_demo{suffix}"))
    }

    /// The example kits, by their language.
    const DEMOS: &[&str] = if cfg!(unix) {
        &["c", "rust"]
    } else {
        &["rust"]
    };

    /// An example kit, running.
    fn demo(root: &Scratch, language: &str) -> Worker {
        // Outside the kit's folder: every file in there is part of the kit.
        let build = Scratch(root.0.with_extension("build"));
        fs::create_dir_all(&build.0).unwrap();
        start(match language {
            #[cfg(unix)]
            "c" => {
                let source = example().join("native_demo/native_demo.c");
                package(root, "native_demo", &compile_c(&build.0, &source, None))
            }
            _ => package(
                root,
                "rust_demo",
                &compile_rust(&example().join("rust_demo"), &build.0),
            ),
        })
    }

    /// A kit with the example's two tools whose library was built for
    /// another layout of the evaluators: calling one would read the wrong
    /// bytes, so each stops the program. `SAYS` is the revision it names.
    #[cfg(unix)]
    const OTHER_BUILD: &str = r#"
#include "operandi_kit_v4.h"
#include <stdlib.h>

OP_EXPORT OpStatus op_kit_open(const OpHostV4 *host, OpKitV4 *kit) {
    (void)host;
#ifdef SAYS
    kit->mesh_evaluate_revision = SAYS;
#else
    (void)kit;
#endif
    return OP_OK;
}

OP_EXPORT OpStatus op_mesh_evaluate_lift(const OpHostV4 *host, const OpMeshCall *call) {
    (void)host;
    (void)call;
    abort();
}

OP_EXPORT OpStatus op_mesh_evaluate_poke(const OpHostV4 *host, const OpMeshCall *call) {
    (void)host;
    (void)call;
    abort();
}
"#;

    /// Why a kit built from [`OTHER_BUILD`] isn't started.
    #[cfg(unix)]
    fn turned_down(tag: &str, define: Option<&str>) -> String {
        let root = Scratch::new(tag);
        // Outside the kit's folder: every file in there is part of the kit.
        let sources = Scratch::new(&format!("{tag}-source"));
        let source = sources.0.join("other_build.c");
        fs::write(&source, OTHER_BUILD).unwrap();
        let built = compile_c(&sources.0, &source, define);
        let package = package(&root, "native_demo", &built);
        let stage = package.stage().unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_operandi-app"));
        command.arg(WORKER_ARG).arg(stage.directory());
        let mut worker = Worker::spawn(&mut command, COLD_APP_START).unwrap();
        worker.keep_alive(stage);
        let end = Instant::now() + COLD_APP_START;
        loop {
            match worker.poll(None) {
                Ok(None) => {
                    assert!(
                        Instant::now() < end,
                        "the kit neither started nor said why not"
                    );
                    std::thread::sleep(Duration::from_millis(1));
                }
                Ok(Some(event)) => panic!("the kit was started: {event:?}"),
                Err(error) => return error.to_string(),
            }
        }
    }

    /// While compiled tools are experimental their layout may change. A kit
    /// built for another version of it, or one that doesn't say, is turned
    /// down when it starts, in words, and none of its functions is called.
    #[cfg(unix)]
    #[test]
    fn a_kit_built_for_another_version_of_compiled_tools_is_turned_down_in_words() {
        const REBUILD: &str = "Its maker needs to build it again with this Operandi's kit headers.";
        let other = turned_down("native-other-revision", Some("-DSAYS=99"));
        assert_eq!(
            other,
            format!(
                "This kit's compiled tools were built for version 99 of the experimental \
                 compiled-tool interface, and this Operandi has version 1. {REBUILD}"
            )
        );
        let silent = turned_down("native-no-revision", None);
        assert_eq!(
            silent,
            format!(
                "This kit's compiled tools don't say which version of the experimental \
                 compiled-tool interface they were built for. {REBUILD}"
            )
        );
    }

    /// Two quads side by side, points 0-5, with a UV map and a weight map:
    /// "Red" on the left, "Blue" on the right.
    fn quads() -> Mesh {
        let face = |vertices: [u32; 4], material: &str| Face {
            vertices: vertices.to_vec(),
            uv: None,
            material: material.into(),
            smooth: true,
            part: None,
            material_label: None,
        };
        let mut mesh = Mesh {
            vertices: (0..6)
                .map(|i| DVec3::new(f64::from(i % 3), 0.0, f64::from(i / 3)))
                .collect(),
            faces: vec![face([0, 3, 4, 1], "Red"), face([1, 4, 5, 2], "Blue")].into(),
            ..Default::default()
        };
        let corner = |p: &u32| {
            let at = mesh.vertices[*p as usize];
            Some(DVec2::new(at.x, at.z))
        };
        let uvs: Vec<Vec<_>> = mesh
            .faces
            .iter()
            .map(|f| f.vertices.iter().map(corner).collect())
            .collect();
        mesh.uv_maps.insert("Texture".into(), uvs);
        mesh.attributes
            .point_weights
            .insert("Bend".into(), [(1, 0.25), (5, 1.0)].into());
        mesh.validate().unwrap();
        mesh
    }

    struct Session {
        worker: Worker,
        sequence: u64,
        root: Scratch,
    }

    impl Session {
        /// The example kit in `language`, for the test called `tag`.
        fn new(tag: &str, language: &str) -> Self {
            let root = Scratch::new(&format!("{tag}-{language}"));
            Self {
                worker: demo(&root, language),
                sequence: 0,
                root,
            }
        }

        fn request(&mut self, callback: &str, arguments: Value) -> Request {
            self.sequence += 1;
            let mut request = serde_json::from_str::<Recording>(RECORDING)
                .unwrap()
                .exchanges
                .remove(0)
                .request;
            request.stamp.generation = self.worker.generation();
            request.stamp.sequence = Sequence(self.sequence);
            request.target = Target::Evaluate {
                callback: callback.into(),
                kind: EvaluationKind::Mesh,
            };
            request.input = Input::Evaluate { arguments };
            request
        }

        /// The reply packet of `callback` for `arguments` and the mesh
        /// packet `packet` (empty: one the kit already has).
        fn call(&mut self, callback: &str, arguments: Value, packet: &[u8]) -> Vec<u8> {
            let request = self.request(callback, arguments);
            self.exchange(&request, packet)
        }

        fn exchange(&mut self, request: &Request, packet: &[u8]) -> Vec<u8> {
            let page = (!packet.is_empty()).then(|| {
                let page = operandi_kit_worker::publish(
                    self.worker.pages(),
                    &request.target,
                    packet.into(),
                );
                page.unwrap()
            });
            self.worker
                .submit_bulk(request.clone(), page, WAIT)
                .unwrap();
            if let Some(page) = page {
                self.worker.pages().release(page);
            }
            let Event::BulkReply(reply, page) = wait(&mut self.worker, Some(request.basis)) else {
                panic!("expected a mesh packet");
            };
            assert_eq!(reply.stamp, request.stamp);
            let bytes = self.worker.pages().read(page).unwrap().as_ref().to_vec();
            self.worker.pages().release(page);
            bytes
        }

        /// What the event tool `callback` answers when it is told `told`.
        fn hear(&mut self, callback: &str, told: &Value) -> Value {
            let mut request = self.request(callback, json!({}));
            request.target = Target::Evaluate {
                callback: callback.into(),
                kind: EvaluationKind::ToolEvent,
            };
            let answer = self.exchange(&request, &pack(&told.to_string(), &[]));
            serde_json::from_str(unpack(&answer).unwrap().0).unwrap()
        }

        /// What `callback` makes of `mesh` with polygon 1 selected.
        fn step(&mut self, callback: &str, mesh: &Mesh, height: f64) -> Applied {
            let mut out = Outgoing::new(mesh, BASIS);
            out.selection = Some((SelElement::Polygon, &[1]));
            out.falloff = Some((0..mesh.vertices.len()).map(|p| p as f64 / 5.0).collect());
            let arguments = json!({ "values": { "height": height }, "seconds": null });
            let reply = self.call(callback, arguments, &out.encode().unwrap());
            apply(&reply, mesh, BASIS).unwrap()
        }
    }

    #[test]
    fn a_compiled_step_moves_points_and_keeps_everything_else() {
        for language in DEMOS {
            let mut kit = Session::new("native-lift", language);
            let mesh = quads();
            let made = kit.step("lift", &mesh, 2.0);
            assert!(made.same_elements);
            // Polygon 1 has points 1, 2, 4 and 5; each moves by its falloff.
            for (p, (now, was)) in made.mesh.vertices.iter().zip(&mesh.vertices).enumerate() {
                let moved = if [1, 2, 4, 5].contains(&p) {
                    2.0 * p as f64 / 5.0
                } else {
                    0.0
                };
                assert_eq!(*now, *was + DVec3::Y * moved, "point {p}");
            }
            assert_eq!(made.mesh.uv_maps, mesh.uv_maps);
            assert_eq!(made.mesh.attributes, mesh.attributes);
            assert_eq!(made.mesh.faces, mesh.faces);
            // No result at all means "as it was".
            let same = kit.step("lift", &mesh, 0.0);
            assert!(same.same_elements);
            assert_eq!(same.mesh, mesh);
        }
    }

    /// Room for later versions: a row of a kind the kit's header doesn't
    /// know (here with a number type, a domain and reserved fields from the
    /// future) is skipped, and the rest of the packet reads as before.
    #[test]
    fn a_compiled_kit_skips_streams_of_a_kind_it_does_not_know() {
        for language in DEMOS {
            const FALLOFF: u32 = 51;
            let field = |bytes: &[u8], at: usize| {
                u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize
            };
            let mut kit = Session::new("native-later", language);
            let mesh = quads();
            let mut out = Outgoing::new(&mesh, BASIS);
            out.selection = Some((SelElement::Polygon, &[1]));
            out.falloff = Some(vec![0.5; mesh.vertices.len()]);
            let mut packet = out.encode().unwrap();
            let (entry_bytes, table, count) =
                (field(&packet, 20), field(&packet, 40), field(&packet, 48));
            let row = (0..count)
                .map(|i| table + i * entry_bytes)
                .find(|&row| field(&packet, row + 4) == FALLOFF as usize)
                .expect("the packet has a falloff");
            // kind, number type, domain, reserved0, reserved1.
            for (at, value) in [(4, 9999u32), (8, 77), (20, 99), (28, 7), (56, 7)] {
                packet[row + at..row + at + 4].copy_from_slice(&value.to_le_bytes());
            }
            for height in [2.0, 0.0] {
                let arguments = json!({ "values": { "height": height }, "seconds": null });
                let reply = kit.call("lift", arguments, &packet);
                let made = apply(&reply, &mesh, BASIS).unwrap();
                // With the falloff gone from what the kit knows, every point of
                // polygon 1 moves the whole way.
                for p in [1, 2, 4, 5] {
                    assert_eq!(made.mesh.vertices[p].y, height, "point {p}");
                }
                assert_eq!(made.mesh.vertices[0].y, 0.0);
            }
        }
    }

    #[test]
    fn a_compiled_step_adds_points_and_polygons_and_maps_follow() {
        for language in DEMOS {
            let mut kit = Session::new("native-poke", language);
            let mesh = quads();
            let made = kit.step("poke", &mesh, 0.0);
            assert!(!made.same_elements);
            let new = &made.mesh;
            new.validate().unwrap();
            assert_eq!((new.vertices.len(), new.faces.len()), (7, 5));
            assert_eq!(new.vertices[6], DVec3::new(1.5, 0.0, 0.5));
            assert_eq!(new.faces[0], mesh.faces[0]);
            for face in &new.faces[1..] {
                assert_eq!(face.material, mesh.faces[1].material);
                assert_eq!(face.vertices[2], 6);
            }
            // Old corners keep their UVs; the new middle has none yet.
            let uvs = &new.uv_maps["Texture"];
            assert_eq!(uvs[0], mesh.uv_maps["Texture"][0]);
            assert_eq!(uvs[1][..2], mesh.uv_maps["Texture"][1][..2]);
            assert_eq!(uvs[1][2], None);
            assert_eq!(new.attributes.point_weights, mesh.attributes.point_weights);
        }
    }

    /// Pin puts a locator where it is clicked. What it remembers comes back
    /// from Operandi, so an older state is an Undo.
    #[test]
    fn a_compiled_tool_hears_clicks_and_remembers_only_its_state() {
        // C writes 2.0 as 2.
        let spot = |answer: &Value, entry: usize| -> [f64; 3] {
            let position = &answer["plan"][entry]["position"];
            std::array::from_fn(|axis| position[axis].as_f64().unwrap())
        };
        for language in DEMOS {
            let mut kit = Session::new("pin", language);
            let mut hear = |event: Value, state: &Value| {
                let told = json!({"values": {}, "seconds": null, "input": null,
                    "context": {"item": null}, "event": event, "state": state});
                kit.hear("pin", &told)
            };
            let at = |x: f64| json!({"kind": "press", "position": [x, 0.5, 0.0]});
            let first = hear(at(1.0), &Value::Null);
            let second = hear(at(2.0), &first["state"]);
            assert_eq!(second["plan"].as_array().unwrap().len(), 2, "{language}");
            assert_eq!(spot(&second, 1), [2.0, 0.5, 0.0]);
            assert_eq!(second["plan"][1]["type"], "locator");
            assert_eq!(second["draw"][1]["role"], "handle");
            let hold = json!({"kind": "press", "handle": 0, "position": [1.0, 0.5, 0.0]});
            let held = hear(hold, &second["state"]);
            let drag = json!({"kind": "drag", "handle": 0, "position": [7.0, 0.0, 0.0]});
            let moved = hear(drag, &held["state"]);
            assert_eq!(spot(&moved, 0), [7.0, 0.0, 0.0]);
            assert_eq!(hear(json!({"kind": "release"}), &moved["state"]), json!({}));
            let key = json!({"kind": "key", "key": "backspace"});
            let fewer = hear(key, &moved["state"]);
            assert_eq!(fewer["plan"].as_array().unwrap().len(), 1);
            // Back at the first state, whatever came after it.
            let again = hear(at(3.0), &first["state"]);
            assert_eq!(spot(&again, 0), [1.0, 0.5, 0.0]);
            assert_eq!(again["plan"].as_array().unwrap().len(), 2);
        }
    }

    #[test]
    fn a_compiled_tool_keeps_its_mesh_between_values_and_says_why_it_fails() {
        for language in DEMOS {
            let mut kit = Session::new("native-tool", language);
            let mesh = quads();
            let out = Outgoing::new(&mesh, BASIS);
            let tool = |height: f64| {
                json!({
                    "values": { "height": height },
                    "seconds": null,
                    "tool": { "input": BASIS, "context": {} },
                })
            };
            let first = kit.call("lift", tool(1.0), &out.encode().unwrap());
            let first = apply(&first, &mesh, BASIS).unwrap();
            assert_eq!(first.mesh.vertices[0].y, 1.0);
            // The same mesh again: only the values travel.
            let second = kit.call("lift", tool(3.0), &[]);
            let second = apply(&second, &mesh, BASIS).unwrap();
            assert_eq!(second.mesh.vertices[0].y, 3.0);
            let forget = json!({ "tool": { "forget": [BASIS] } });
            let request = kit.request("lift", forget);
            kit.worker.submit_bulk(request.clone(), None, WAIT).unwrap();
            assert!(matches!(
                wait(&mut kit.worker, Some(request.basis)),
                Event::Reply(_)
            ));
            // A mesh with nothing to poke: the kit's own sentence comes back.
            let points = Mesh {
                vertices: vec![DVec3::ZERO],
                ..Default::default()
            };
            let packet = Outgoing::new(&points, BASIS).encode().unwrap();
            let request = kit.request("poke", json!({ "values": { "height": 0.0 } }));
            let page =
                operandi_kit_worker::publish(kit.worker.pages(), &request.target, packet.into());
            let basis = request.basis;
            kit.worker.submit_bulk(request, page, WAIT).unwrap();
            let Event::Refused(why) = wait(&mut kit.worker, Some(basis)) else {
                panic!("expected the kit's reason");
            };
            assert_eq!(why, "Poke needs a polygon with three or more points");
            // Saying no is an answer like any other: the kit takes the next call.
            let after = kit.step("lift", &mesh, 1.0);
            assert_eq!(after.mesh.vertices[5].y, 1.0);
        }
    }

    /// What Reload does for a kit's author: the library is built again and
    /// put in place while the kit runs, and the kit starts anew with it. On
    /// Windows a running program's files can't be replaced, so this holds
    /// only because the kit runs from a copy.
    #[test]
    fn a_rebuilt_rust_kit_can_replace_the_one_that_runs() {
        let mut kit = Session::new("native-rebuilt", "rust");
        let mesh = quads();
        let height = |kit: &mut Session| kit.step("lift", &mesh, 1.0).mesh.vertices[5].y;
        assert_eq!(height(&mut kit), 1.0);

        // The author's change, in a copy of the example.
        let source = Scratch::new("native-rebuilt-source");
        let original = example().join("rust_demo");
        let read = |file: &str| fs::read_to_string(original.join(file)).unwrap();
        fs::create_dir_all(source.0.join("src")).unwrap();
        let sdk = original.join("../../../crates/operandi-kit");
        // Forward slashes work on every system and need no escaping.
        let sdk = sdk.to_str().unwrap().replace('\\', "/");
        let manifest = read("Cargo.toml").replace("../../../crates/operandi-kit", &sdk);
        fs::write(source.0.join("Cargo.toml"), manifest).unwrap();
        fs::write(source.0.join("Cargo.lock"), read("Cargo.lock")).unwrap();
        let code = read("src/lib.rs").replace("+= height", "+= 3.0 * height");
        assert_ne!(code, read("src/lib.rs"));
        fs::write(source.0.join("src/lib.rs"), code).unwrap();

        let built = compile_rust(&source.0, &source.0.join("target"));
        let package = package(&kit.root, "rust_demo", &built);
        // The one that runs is still the old one.
        assert_eq!(height(&mut kit), 1.0);
        kit.worker = start(package);
        assert_eq!(height(&mut kit), 3.0);
    }
}
