//! `operandi-mcp --kits`: approved kits in a session without a window.
#![cfg(feature = "python")]
use operandi_core::kits::kit_folder::KitState;
use operandi_core::kits::kit_get::sha256_hex;
use operandi_core::kits::kit_manifest::this_platform;
use operandi_core::kits::kit_worker_package::{LOCK_FILE, WorkerPackage};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const MANIFEST: &str = r#"
[kit]
id = "headless_kit"
name = "Headless Kit"
version = "1.0.0"
api_version = 4
licence = "MIT"
required_capabilities = ["scene.channels.driver@1", "mesh.positions@1"]

[runtime]
python = "entry.py"

[[command]]
name = "headlessKit.add"
help = "Adds meshes."
callback = "add"
[[command.arg]]
name = "count"
type = "integer"

[[command]]
name = "headlessKit.addTwo"
help = "Adds two meshes."
run = ["headlessKit.add count:2"]

[[command]]
name = "headlessKit.fail"
help = "Changes something, then fails."
callback = "fail"

[[meshop]]
name = "lift"
label = "Lift"
folder = "Deform"
callback = "lift"
effect = "positions"

[[tool]]
id = "drop_pins"
label = "Drop Pins"
events = "pin"

[[channel_driver]]
id = "double"
version = 1
label = "Double"
callback = "double"
inputs = [{ name = "Source", kind = "number", default = { type = "number", value = 2.0 } }]
outputs = [{ name = "Double", kind = "number" }]
"#;

const ENTRY: &str = r#"
import os, struct
import operandi

def add(count):
    for _ in range(count):
        operandi.run('mesh.new')
    print('added')
    return {'made': count}

def fail():
    operandi.run('mesh.new')
    raise ValueError('no luck')

def lift(arguments, packet):
    out = bytearray()
    for i in range(arguments['mesh']['points']):
        x, y, z, weight = struct.unpack_from('<dddd', packet, i * 32)
        out += struct.pack('<ddd', x, y + 3, z)
    return [], bytes(out)

def double(arguments, bulk):
    return [{'type': 'number', 'value': 2 * arguments['inputs'][0]['value']}], b''

def pin(event, values, context):
    pins = context.state or []
    if event.kind == 'press':
        pins.append(event.position)
    return {'state': pins, 'plan': [
        {'kind': 'item', 'key': str(n), 'type': 'locator', 'name': f'Pin {n}', 'position': at}
        for n, at in enumerate(pins)]}

def tick():
    if not os.path.exists(FOLDER + '/ticked'):
        operandi.run('mesh.new')
        open(FOLDER + '/ticked', 'w').close()

def start(kit):
    operandi.every(0.05, tick, 'Tick')

def stop():
    open(FOLDER + '/stopped', 'w').close()
"#;

struct Data(PathBuf);

impl Drop for Data {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A data folder with the kit installed, approved unless `edited` changed its
/// program afterwards.
fn data(tag: &str, edited: bool) -> Data {
    let root = std::env::temp_dir().join(format!("operandi-mcp-kits-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let kit = root.join("Kits").join("headless_kit");
    std::fs::create_dir_all(&kit).unwrap();
    let write = |entry: &str| {
        let version = operandi_python::version().unwrap();
        let minor = version.split('.').nth(1).unwrap();
        let lock = format!(
            "target = {:?}\npython_tag = \"cpython-3{minor}\"\n\n[[file]]\npath = \"entry.py\"\nsha256 = {:?}\nversion = \"1\"\nlicence = \"MIT\"\n",
            this_platform(),
            sha256_hex(entry.as_bytes())
        );
        std::fs::write(kit.join("kit.toml"), MANIFEST).unwrap();
        std::fs::write(kit.join(LOCK_FILE), lock).unwrap();
        std::fs::write(kit.join("entry.py"), entry).unwrap();
    };
    let entry = format!("FOLDER = {:?}\n{ENTRY}", root.to_string_lossy());
    write(&entry);
    let mut state = KitState::default();
    let digest = WorkerPackage::read(&kit).unwrap().digest;
    state.approved.insert("headless_kit".into(), digest);
    state.write(&root.join("kits.toml")).unwrap();
    if edited {
        write(&format!("{entry}\n# edited\n"));
    }
    Data(root)
}

fn program(data: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_operandi-mcp"));
    command.arg("--kits").arg(data);
    command
}

/// Runs `steps`; each step's line, and what went to stderr.
fn recipe(data: &Path, steps: Value) -> (Vec<Value>, String) {
    let file = data.join("recipe.json");
    std::fs::write(&file, steps.to_string()).unwrap();
    let ran = program(data).arg("--recipe").arg(&file).output().unwrap();
    let lines = String::from_utf8(ran.stdout).unwrap();
    let lines = lines.lines().map(|l| serde_json::from_str(l).unwrap());
    (lines.collect(), String::from_utf8(ran.stderr).unwrap())
}

fn command(name: &str, args: Value) -> Value {
    json!({"tool": "command_run", "arguments": {"command": name, "args": args}})
}

#[test]
fn an_approved_kits_commands_steps_and_drivers_run_without_a_window() {
    let data = data("run", false);
    // The kit's timer has nothing left to do: its new mesh would take the
    // selection, and the Mesh Stack step with it.
    std::fs::write(data.0.join("ticked"), "").unwrap();
    let stack = json!([{
        "kind": "headless_kit.double", "version": 1, "settings": {}, "inputs": [null],
        "outputs": [{"channel": "pos.X", "mix": {"mode": "override"}}],
    }]);
    let script = "import operandi\nprint(operandi.run('headlessKit.add', count=1))";
    let (lines, stderr) = recipe(
        &data.0,
        json!([
            command("headlessKit.add", json!({"count": 2})),
            command("headlessKit.addTwo", json!({})),
            {"tool": "python_run", "arguments": {"code": script}},
            {"tool": "scene_new", "arguments": {"discard": true}},
            {"tool": "primitive_add", "arguments": {"shape": "cube"}},
            command("meshop.create", json!({"type": "headless_kit.lift.item"})),
            command("operandi.kit.driverStack", json!({"item": 1, "stack": stack.to_string()})),
            {"tool": "scene_info", "arguments": {}},
            command("headlessKit.fail", json!({})),
        ]),
    );
    let all = format!("{lines:#?}\n{stderr}");
    assert_eq!(lines.len(), 9, "{all}");
    assert!(lines[..8].iter().all(|l| l["ok"] == true), "{all}");
    let result = |i: usize| &lines[i]["result"];
    assert_eq!(result(0)["value"], json!({"made": 2}), "{all}");
    assert_eq!(result(0)["output"], "added\n");
    assert_eq!(result(1)["value"], json!({"made": 2}));
    assert_eq!(result(2)["output"], "added\n{'made': 1}\n");
    // Two metres doubled along X, and three up from the Mesh Stack.
    let bounds = &result(7)["items"][0]["bounds"];
    let middle = |axis: usize| {
        let at = |end: &str| bounds[end][axis].as_f64().unwrap();
        (at("min") + at("max")) / 2.0
    };
    assert_eq!((middle(0), middle(1)), (4.0, 3.0), "{all}");
    let error = lines[8]["error"].as_str().unwrap();
    assert!(error.contains("no luck"), "{all}");
    assert!(data.0.join("stopped").exists(), "{all}");
}

#[test]
fn tool_run_sends_clicks_to_a_kits_tool() {
    let data = data("events", false);
    std::fs::write(data.0.join("ticked"), "").unwrap();
    let click = |x: f64| {
        let at = |kind: &str| json!({"kind": kind, "position": [x, 0.0, 0.0]});
        [at("press"), at("release")]
    };
    let run = |tool: &str, events: Value| json!({"tool": "tool_run", "arguments": {"tool": tool, "events": events}});
    let pins = "kit.headless_kit.drop_pins";
    let (lines, stderr) = recipe(
        &data.0,
        json!([
            run(pins, json!([click(1.0), click(2.0)].concat())),
            {"tool": "scene_info", "arguments": {}},
            run("TransformMove", json!(click(1.0))),
        ]),
    );
    let all = format!("{lines:#?}\n{stderr}");
    assert_eq!(lines[0]["ok"], true, "{all}");
    let items = lines[1]["result"]["items"].as_array().unwrap();
    let pins = items.iter().filter_map(|i| i["name"].as_str());
    let pins: Vec<_> = pins.filter(|name| name.starts_with("Pin")).collect();
    assert_eq!(pins, ["Pin 0", "Pin 1"], "{all}");
    let error = lines[2]["error"].as_str().unwrap();
    assert!(error.contains("events are for a kit's tool"), "{all}");
}

#[test]
fn a_kit_changed_since_its_approval_stays_off() {
    let data = data("changed", true);
    let (lines, stderr) = recipe(
        &data.0,
        json!([command("headlessKit.add", json!({"count": 1}))]),
    );
    assert_eq!(lines[0]["ok"], false, "{lines:?}");
    assert!(stderr.contains("Changed since you approved it"), "{stderr}");
    assert!(!data.0.join("stopped").exists());
}

#[test]
fn timers_go_on_between_requests_and_the_kit_stops_with_the_session() {
    let data = data("timer", false);
    let mut child = program(&data.0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let end = Instant::now() + Duration::from_secs(60);
    while !data.0.join("ticked").exists() {
        assert!(Instant::now() < end, "the timer never ran");
        std::thread::sleep(Duration::from_millis(5));
    }
    let mut stdin = child.stdin.take().unwrap();
    let call = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {"name": "scene_info", "arguments": {}}});
    writeln!(stdin, "{call}").unwrap();
    let mut line = String::new();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    stdout.read_line(&mut line).unwrap();
    let answer: Value = serde_json::from_str(&line).unwrap();
    let items = &answer["result"]["structuredContent"]["items"];
    assert_eq!(items.as_array().unwrap().len(), 2, "{answer}");
    drop(stdin);
    assert!(child.wait().unwrap().success());
    assert!(data.0.join("stopped").exists());
}
