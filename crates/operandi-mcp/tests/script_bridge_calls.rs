//! The bridge calls scripts gained: render settings and outputs, presets,
//! primitives and Python Mesh Ops.
use operandi_mcp::bridge::Bridge;
use serde_json::{Value, json};

fn run(b: &mut Bridge, code: &str) -> Result<String, String> {
    let out = b.call("python_run", &json!({ "code": code }))?;
    Ok(out["output"].as_str().unwrap_or_default().to_owned())
}

fn read(b: &mut Bridge, tool: &str) -> Value {
    b.call(tool, &json!({})).expect("a read answers")
}

#[test]
fn a_script_sets_render_settings_and_outputs() {
    let mut b = Bridge::new();
    run(
        &mut b,
        "import operandi\noperandi.render_settings_set(samples=77)\n\
         operandi.render_output_set(effect='final_color', name='Beauty')\n",
    )
    .unwrap();
    assert_eq!(read(&mut b, "render_settings_get")["samples"], 77);
    let outputs = read(&mut b, "render_outputs_get").to_string();
    assert!(outputs.contains("Beauty"), "{outputs}");
}

#[test]
fn a_script_makes_a_primitive_and_takes_it_through_a_preset() {
    let mut b = Bridge::new();
    let path =
        std::env::temp_dir().join(format!("operandi-script-{}.oppreset", std::process::id()));
    let code = format!(
        "import operandi\noperandi.primitive_add('torus')\n\
         path = {:?}\nprint(operandi.preset_save(path, 'item')['kind'])\n\
         operandi.preset_load(path)\n",
        path.display().to_string()
    );
    let before = read(&mut b, "scene_info")["items"]
        .as_array()
        .unwrap()
        .len();
    let printed = run(&mut b, &code);
    let _ = std::fs::remove_file(&path);
    assert_eq!(printed.unwrap().trim(), "item");
    let after = read(&mut b, "scene_info")["items"]
        .as_array()
        .unwrap()
        .len();
    assert!(after > before, "{before} then {after}");
}

#[test]
fn a_script_writes_a_mesh_op_but_cannot_approve_it() {
    let mut b = Bridge::new();
    let code = "import operandi\n\
        r = operandi.pymeshop_set_code('def run(mesh, channels):\\n    pass\\n')\n\
        operandi.pymeshop_channels(op=r['op'], set=[{'name': 'size', 'value': 2}])\n\
        got = operandi.pymeshop_get(op=r['op'])\n\
        print(got['approved'], len(operandi.pymeshop_list()['ops']), got['channels'][0]['name'])\n";
    assert_eq!(run(&mut b, code).unwrap().trim(), "False 1 size");
    let refused = "import operandi\noperandi._bridge('pymeshop_set_code', \
        {'code': 'def run(mesh, channels):\\n    pass\\n', 'approve': True})\n";
    let error = run(&mut b, refused).unwrap_err();
    assert!(error.contains("can't approve"), "{error}");
}
