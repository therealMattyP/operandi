//! `operandi.Mesh` with the interpreter: kits' Mesh Stack steps, reading and
//! writing items, in whole and in part.
use super::*;
use operandi_core::command_line::run_line;
use operandi_core::evaluate::Purpose;
use operandi_core::kits::mesh_packet::{Outgoing, Picked, apply};
use operandi_core::{Command, Mesh, Mode};
use operandi_kit_api::tool_event::{PlanEntry, ToolStep, pack, unpack};

/// Runs `source` when no other test's script holds the one script slot
/// (`tests::TURN`); without it a test elsewhere finds the slot taken.
fn script(e: &mut Editor, source: Source) -> Outcome {
    let _turn = crate::tests::TURN.lock().unwrap_or_else(|p| p.into_inner());
    run_blocking(&mut EditorHost(e), source)
}

fn ok(e: &mut Editor, code: &str) -> String {
    let out = script(e, Source::file_text(code, "t.py"));
    assert!(out.ok, "{:?}", out.error);
    out.output
}

fn fails(e: &mut Editor, code: &str) -> String {
    let out = script(e, Source::file_text(code, "t.py"));
    assert!(!out.ok, "{}", out.output);
    out.error.unwrap()
}

/// Two quads side by side, points 0-5, active, with a map of every kind.
fn quads() -> (Editor, u64) {
    let mut e = Editor::default();
    run_line(&mut e, "mesh.new").unwrap().unwrap();
    let id = e.scene.selection.item.unwrap();
    let points = (0..6).map(|i| [f64::from(i % 3), f64::from(i / 3), 0.0]);
    let corners = [[0, 1, 4, 3], [1, 2, 5, 4]];
    e.set_mesh_data(
        None,
        points.collect(),
        Some(corners.iter().map(|c| c.to_vec()).collect()),
    )
    .unwrap();
    let mut mesh = e.scene.item(id).unwrap().mesh.open().clone();
    let at = |p: u32| mesh.vertices[p as usize];
    let uvs = corners.map(|c| c.map(|p| Some(at(p).truncate())).to_vec());
    mesh.uv_maps.insert("Texture".into(), uvs.to_vec());
    mesh.faces[0].material = "Red".into();
    mesh.faces[1].material = "Blue".into();
    mesh.faces[1].part = Some("Lid".into());
    let points = mesh.vertices.clone();
    let a = &mut *mesh.attributes;
    a.point_weights
        .insert("Bend".into(), [(1, 0.25), (5, 1.0)].into());
    a.relative_morphs
        .insert("Smile".into(), [(2, points[1])].into());
    a.vertex_sets.insert("Right".into(), [2, 5].into());
    a.polygon_sets.insert("Second".into(), [1].into());
    mesh.validate().unwrap();
    e.scene.item_mut(id).unwrap().mesh = mesh.into();
    (e, id)
}

fn mesh(e: &Editor, id: u64) -> Mesh {
    e.scene.item(id).unwrap().mesh.open().clone()
}

#[test]
fn a_script_reads_a_mesh_and_writes_it_back_as_one_step() {
    let (mut e, id) = quads();
    let before = mesh(&e, id);
    let steps = e.history.undo.len();
    let said = ok(
        &mut e,
        "import operandi
m = operandi.mesh_read()
print(m, m.item, m.name, list(m.materials), list(m.parts), m.weights['Bend'][5])
m.points[2] = (2, 5, 0)
m.weights['Bend'][0] = 0.75
m.weights['New'] = {3: 0.5}
del m.morphs['Smile']
print(operandi.mesh_write(m))
m.points[2] = (2, 6, 0)
operandi.mesh_write(m)",
    );
    assert!(
        said.starts_with(&format!("<Mesh: 6 points, 2 polygons> {id} ")),
        "{said}"
    );
    assert!(
        said.contains("['Red', 'Blue'] [None, 'Lid'] 1.0\n[]\n"),
        "{said}"
    );
    let after = mesh(&e, id);
    assert_eq!(after.vertices[2].y, 6.0, "written twice from one read");
    assert_eq!(after.uv_maps, before.uv_maps);
    assert_eq!(after.faces, before.faces);
    let a = &after.attributes;
    assert_eq!(
        a.point_weights["Bend"],
        [(0, 0.75), (1, 0.25), (5, 1.0)].into()
    );
    assert_eq!(a.point_weights["New"], [(3, 0.5)].into());
    assert!(a.relative_morphs.is_empty());
    assert_eq!(a.vertex_sets, before.attributes.vertex_sets);
    assert_eq!(e.history.undo.len(), steps + 1, "a script is one step");
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(mesh(&e, id), before);
}

/// What was put back to how it was read isn't mistaken for untouched.
#[test]
fn a_second_write_puts_back_what_the_first_one_changed() {
    let (mut e, id) = quads();
    let before = mesh(&e, id);
    ok(
        &mut e,
        "import operandi
m = operandi.mesh_read()
bend, smile = m.weights['Bend'], m.morphs['Smile']
del m.weights['Bend'], m.morphs['Smile']
m.creases = {(1, 4): 0.5}
operandi.mesh_write(m)
m.weights['Bend'], m.morphs['Smile'] = bend, smile
m.creases = {}
operandi.mesh_write(m)",
    );
    assert_eq!(mesh(&e, id), before);
}

#[test]
fn deleting_and_adding_polygons_keeps_the_others_data() {
    let (mut e, id) = quads();
    let before = mesh(&e, id);
    ok(
        &mut e,
        "import operandi
m = operandi.mesh_read()
parts = m.parts
del m.polygons[0]
assert list(parts) == ['Lid']
tip = m.add_point((1, 3, 0))
m.add_polygon((4, 5, tip), material='Copper')
operandi.mesh_write(m)",
    );
    let after = mesh(&e, id);
    let row = |m: &Mesh, f: usize| m.uv_maps["Texture"].get(f).cloned();
    assert_eq!(after.faces.len(), 2);
    assert_eq!(after.faces[0], before.faces[1]);
    assert_eq!(row(&after, 0), row(&before, 1));
    assert_eq!(after.faces[1].material.to_string(), "Copper");
    assert_eq!(after.attributes.polygon_sets["Second"], [0].into());
    assert_eq!(
        after.attributes.point_weights,
        before.attributes.point_weights
    );
}

/// The guide's example (kits/mesh-packet.md): points taken out of the middle.
#[test]
fn maps_and_sets_follow_renumbered_points() {
    let (mut e, id) = quads();
    ok(
        &mut e,
        "import operandi
mesh = operandi.mesh_read()
keep = [n for n, p in enumerate(mesh.points) if p[0] >= 1.0]
new = {old: n for n, old in enumerate(keep)}
mesh.points = [mesh.points[n] for n in keep]
mesh.source_points = keep
mesh.polygons = [
    [new[p] for p in polygon]
    for polygon in mesh.polygons
    if all(p in new for p in polygon)
]
operandi.mesh_write(mesh)",
    );
    let after = mesh(&e, id);
    assert_eq!((after.vertices.len(), after.faces.len()), (4, 1));
    let face = &after.faces[0];
    assert_eq!(face.material.to_string(), "Blue");
    assert_eq!(face.part.map(|p| p.to_string()), Some("Lid".into()));
    for (&p, uv) in face.vertices.iter().zip(&after.uv_maps["Texture"][0]) {
        assert_eq!(uv.unwrap(), after.vertices[p as usize].truncate());
    }
    let a = &after.attributes;
    assert_eq!(a.point_weights["Bend"], [(0, 0.25), (3, 1.0)].into());
    assert_eq!(a.vertex_sets["Right"], [1, 3].into());
    assert_eq!(a.polygon_sets["Second"], [0].into());
}

#[test]
fn a_mesh_goes_to_another_item_or_is_made_from_nothing() {
    let (mut e, id) = quads();
    let before = mesh(&e, id);
    let said = ok(
        &mut e,
        "import operandi
m = operandi.mesh_read()
copy = operandi.create_item('mesh', name='Copy')
operandi.mesh_write(m, copy)
made = operandi.create_item('mesh', name='Made')
new = operandi.Mesh([(0, 0, 0), (1, 0, 0), (0, 1, 0)], [(0, 1, 2)], materials=['Tin'],
                    uvs={'Texture': [((0, 0), (1, 0), None)]}, colors={'Tint': {0: (1, 0, 0)}})
operandi.mesh_write(new, made)
print(copy, made)",
    );
    let ids: Vec<u64> = said
        .split_whitespace()
        .map(|n| n.parse().unwrap())
        .collect();
    assert_eq!(mesh(&e, ids[0]), before);
    assert_eq!(mesh(&e, id), before);
    let made = mesh(&e, ids[1]);
    assert_eq!(made.faces[0].material.to_string(), "Tin");
    assert_eq!(made.uv_maps["Texture"][0][2], None);
    assert_eq!(made.attributes.point_colors["Tint"][&0].w, 1.0);
}

#[test]
fn what_cannot_be_written_is_refused_and_changes_nothing() {
    let (mut e, id) = quads();
    let before = mesh(&e, id);
    for (code, why) in [
        ("m.points[1] = (float('nan'), 0, 0)", "finite"),
        ("m.polygons[0] = (0, 1, 9)", "names point 9"),
        ("m.polygons[0] = (0, 1)", "olygon"),
        ("m.weights['Bend'] = {7: 1.0}", ""),
        ("m.materials = ['One']", "1 for 2 polygons"),
        ("m = operandi.mesh_read(world=True)", "give the item"),
        ("m = operandi.mesh_read(evaluated=True)", "give the item"),
        ("m = [1]", "operandi.Mesh"),
        (
            "operandi.mesh_set([(x + 1, y, z) for x, y, z in m.points]); m.points[0] = (0, 0, 1)",
            "read it again",
        ),
        ("m = operandi.mesh_read(subdivided=9)", "level from 0 to 6"),
        (
            "m = operandi.mesh_read(subdivided='x')",
            "level from 0 to 6",
        ),
        ("m = operandi.mesh_read(99)", "99"),
    ] {
        let script =
            format!("import operandi\nm = operandi.mesh_read()\n{code}\noperandi.mesh_write(m)");
        let steps = e.history.undo.len();
        let said = fails(&mut e, &script);
        assert!(said.contains(why), "{code}: {said}");
        if code.contains("mesh_set") {
            e.dispatch(Command::Undo).unwrap();
        }
        assert_eq!(e.history.undo.len(), steps, "{code}");
        assert_eq!(mesh(&e, id), before, "{code}");
    }
}

#[test]
fn a_script_reads_the_other_forms_of_a_mesh() {
    let (mut e, id) = quads();
    e.scene.item_mut(id).unwrap().transform.translation.y = 10.0;
    let said = ok(
        &mut e,
        "import operandi
w = operandi.mesh_read(world=True)
print(w.points[0], w.world[3][:3])
operandi.mesh_set([(p[0], p[1], p[2]) for p in operandi.mesh_read().points], [(0, 1, 4, 3)], kinds=['subdiv'])
s = operandi.mesh_read(subdivided=1)
print(len(s.polygons), list(s.cage_polygons))
print(len(operandi.mesh_read(evaluated=True, subdivided=True).polygons) > 1)",
    );
    assert_eq!(
        said,
        "(0.0, 10.0, 0.0) [0.0, 10.0, 0.0]\n4 [0, 0, 0, 0]\nTrue\n"
    );
}

/// A kit from before API 4 whose step says `data = "full"`, beside one that
/// doesn't.
#[test]
fn an_older_kits_step_can_ask_for_everything() {
    let manifest = operandi_core::kit_manifest::KitManifest::parse(
        r#"
[kit]
id = "full_ops"
name = "Full Ops"
version = "0.1.0"
api_version = 2
licence = "MIT"
[python]
[[meshop]]
name = "bend"
label = "Bend"
data = "full"
selection = true
[[meshop.field]]
key = "height"
label = "Height"
kind = "distance"
default = 2.0
[[meshop]]
name = "plain"
label = "Plain"
"#,
    )
    .unwrap();
    let dir = std::env::temp_dir().join(format!("operandi-full-ops-{}", std::process::id()));
    let pkg = dir.join("python").join("full_ops");
    std::fs::create_dir_all(&pkg).unwrap();
    std::fs::write(
        pkg.join("__init__.py"),
        "def bend(mesh, values, time):
    assert time == 0.0
    if values['height'] < 0:
        raise ValueError('too low')
    for p, weight in mesh.weights['Bend'].items():
        x, y, z = mesh.points[p]
        mesh.points[p] = (x, y, z + weight * values['height'])

def plain(mesh, values, time):
    assert type(mesh) is dict and sorted(mesh) == ['links', 'points', 'polygons', 'selection']
    return {'points': mesh['points'], 'polygons': mesh['polygons'][:1]}
",
    )
    .unwrap();
    let (mut e, id) = quads();
    kit_jobs::own_queue_on_this_thread();
    kit_jobs::push(kit_jobs::start_job(
        "full_ops",
        "Full Ops",
        &dir.to_string_lossy(),
        &dir.join("python").to_string_lossy(),
    ));
    while let Some(job) = kit_jobs::next() {
        let out = script(&mut e, Source::file_text(job.code, "kit"));
        assert!(out.ok, "{:?}", out.error);
    }
    kit_jobs::install_meshop_runner();
    use operandi_core::kit_meshop::{register_kit_ops, set_kit_on};
    assert!(register_kit_ops("full_ops", "Full Ops", &manifest.meshops).is_empty());
    set_kit_on("full_ops", true);
    let shown = |e: &Editor| {
        let shown = e.evaluated(Purpose::Final);
        shown.item(id).unwrap().mesh.open().clone()
    };
    let before = mesh(&e, id);
    run_line(&mut e, "meshop.create type:full_ops.bend.item")
        .unwrap()
        .unwrap();
    let after = shown(&e);
    assert_eq!(
        after.vertices.iter().map(|p| p.z).collect::<Vec<_>>(),
        [0.0, 0.5, 0.0, 0.0, 0.0, 2.0]
    );
    assert_eq!(after.faces, before.faces);
    assert_eq!(after.uv_maps, before.uv_maps);
    assert_eq!(after.attributes, before.attributes);
    // The plain step still gets points and polygons and nothing else.
    run_line(&mut e, "meshop.create type:full_ops.plain.item")
        .unwrap()
        .unwrap();
    assert_eq!(shown(&e).faces.len(), 1);
    set_kit_on("full_ops", false);
    e.mesh_stack.forget_results();
    assert_eq!(shown(&e), before, "off: the input as it was");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The step function a kit writes, on the packet a worker gets.
fn stepped(code: &str, input: &Mesh, selection: Option<&[u32]>) -> Result<Mesh, String> {
    use pyo3::prelude::*;
    use pyo3::types::PyModule;
    embed::ensure().unwrap();
    let code = std::ffi::CString::new(code).unwrap();
    let function = Python::attach(|py| {
        let module = PyModule::from_code(py, &code, c"step.py", c"a_step").unwrap();
        module.getattr("step").unwrap().unbind()
    });
    let mut out = Outgoing::new(input, 5);
    out.selection = selection.map(|s| (operandi_core::meshop_types::SelElement::Polygon, s));
    let arguments = serde_json::json!({"values": {"height": 1.5}, "seconds": 2.0});
    let reply = whole_mesh::evaluate(&function, &arguments, &out.encode()?)?;
    let made = apply(&reply, input, 5)?.mesh;
    made.validate()?;
    Ok(made)
}

#[test]
fn a_step_answers_with_the_mesh_nothing_a_dict_or_a_new_mesh() {
    let (e, id) = quads();
    let input = mesh(&e, id);
    for code in [
        "def step(mesh, values, context): pass",
        "def step(mesh, values, context): return mesh",
        "def step(mesh, values, context): return {}",
    ] {
        assert_eq!(stepped(code, &input, None).unwrap(), input, "{code}");
    }
    let told = "def step(mesh, values, context):
    assert (values, context.time) == ({'height': 1.5}, 2.0)
    assert mesh.selected == [1] and mesh.selected_element == 'polygon'
    for p in {p for f in mesh.selected for p in mesh.polygons[f]}:
        x, y, z = mesh.points[p]
        mesh.points[p] = (x, y, values['height'])";
    let made = stepped(told, &input, Some(&[1])).unwrap();
    let up: Vec<f64> = made.vertices.iter().map(|p| p.z).collect();
    assert_eq!(up, [0.0, 1.5, 1.5, 0.0, 1.5, 1.5]);
    assert_eq!(made.uv_maps, input.uv_maps);

    let dict = "def step(mesh, values, context):
    return {'points': [(x, y, 1) for x, y, z in mesh.points], 'parts': ['A', None]}";
    let made = stepped(dict, &input, None).unwrap();
    assert_eq!(made.vertices[0].z, 1.0);
    assert_eq!(made.faces[0].part, Some("A".into()));
    assert_eq!(made.faces[1].part, None);
    assert_eq!(made.uv_maps, input.uv_maps);

    let new = "from operandi import Mesh
def step(mesh, values, context):
    return Mesh([(0, 0, 0), (1, 0, 0), (0, 1, 0)], [(0, 1, 2)])";
    let made = stepped(new, &input, None).unwrap();
    assert_eq!((made.vertices.len(), made.faces.len()), (3, 1));
    assert!(made.uv_maps.is_empty() && made.attributes.vertex_sets.is_empty());

    for (code, why) in [
        (
            "def step(mesh, values, context): return 5",
            "return the mesh",
        ),
        (
            "def step(mesh, values, context): mesh.points[9]",
            "IndexError",
        ),
        (
            "def step(mesh, values, context): mesh.pionts = 1",
            "AttributeError",
        ),
    ] {
        let said = stepped(code, &input, None).unwrap_err();
        assert!(said.contains(why) && !said.contains('\n'), "{said}");
    }
}

/// A tool's function on packets as the kit's process gets them: `calls` are
/// the arguments' `tool` part and whether the mesh comes along.
fn tool_calls(
    code: &str,
    out: &Outgoing<'_>,
    calls: &[(serde_json::Value, bool)],
) -> Vec<Result<Vec<u8>, String>> {
    use pyo3::prelude::*;
    use pyo3::types::PyModule;
    embed::ensure().unwrap();
    let code = std::ffi::CString::new(code).unwrap();
    let function = Python::attach(|py| {
        let module = PyModule::from_code(py, &code, c"tool.py", c"a_tool").unwrap();
        module.getattr("tool").unwrap().unbind()
    });
    let packet = out.encode().unwrap();
    let call = |(tool, with_mesh): &(serde_json::Value, bool)| {
        let arguments = serde_json::json!({
            "values": {"height": 1.5}, "seconds": null, "tool": tool,
        });
        let sent = if *with_mesh { &packet[..] } else { &[] };
        whole_mesh::evaluate(&function, &arguments, sent)
    };
    calls.iter().map(call).collect()
}

#[test]
fn a_tool_sees_its_context_and_the_mirror_points() {
    let (e, id) = quads();
    let input = mesh(&e, id);
    let partners = [Some(2), None, Some(0), None, None, None];
    let mut out = Outgoing::new(&input, 71);
    out.partners = Some(&partners);
    let code = "def tool(mesh, values, context):
    assert context.time is None
    center = context.action_center
    assert center.position == (1.0, 2.0, 3.0) and center.axes[2] == (0.0, 0.0, 1.0)
    assert context.symmetry.mirror((3.0, 5.0, 0.0)) == (-1.0, 5.0, 0.0)
    assert list(mesh.mirror_points) == [2, None, 0, None, None, None]
    assert mesh.selected is None
    mesh.points[0] = (0, 0, values['height'])";
    let context = serde_json::json!({
        "action_center": {
            "position": [1.0, 2.0, 3.0],
            "axes": [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        },
        "symmetry": {"normal": [1.0, 0.0, 0.0], "offset": 1.0},
    });
    let tool = serde_json::json!({"input": 71, "context": context});
    let made = tool_calls(code, &out, &[(tool, true)]).remove(0).unwrap();
    let made = apply(&made, &input, 71).unwrap();
    assert_eq!(made.mesh.vertices[0].z, 1.5);
    assert_eq!(made.selection(None), Ok(None), "it set no selection");

    // Without the layers there is nothing to see.
    let code = "def tool(mesh, values, context):
    assert context.action_center is None and context.symmetry is None
    assert mesh.mirror_points is None";
    let tool = serde_json::json!({"input": 72, "context": {}});
    let out = Outgoing::new(&input, 72);
    tool_calls(code, &out, &[(tool, true)]).remove(0).unwrap();
}

#[test]
fn a_tool_can_choose_what_is_selected_on_its_result() {
    let (e, id) = quads();
    let input = mesh(&e, id);
    let mut out = Outgoing::new(&input, 73);
    out.selection = Some((operandi_core::meshop_types::SelElement::Polygon, &[1]));
    let tool = serde_json::json!({"input": 73, "context": {}});
    let selected = |code: &str| {
        let made = tool_calls(code, &out, &[(tool.clone(), true)]).remove(0);
        apply(&made.unwrap(), &input, 73)
            .unwrap()
            .selection(None)
            .unwrap()
    };
    assert_eq!(selected("def tool(mesh, values, context): pass"), None);
    let chosen = selected("def tool(mesh, values, context): mesh.selected = [0]");
    assert_eq!(chosen, Some(Picked::Polygons(vec![0])));
}

#[test]
fn a_tools_mesh_is_sent_once_and_kept_until_told() {
    let (e, id) = quads();
    let input = mesh(&e, id);
    let out = Outgoing::new(&input, 74);
    let code = "def tool(mesh, values, context):
    assert mesh.points[0][2] == 0.0, 'every call gets the mesh as it was sent'
    mesh.points[0] = (0, 0, values['height'])";
    let tool = serde_json::json!({"input": 74, "context": {}});
    let forget = serde_json::json!({"forget": [74]});
    let calls = [
        (tool.clone(), true),
        (tool.clone(), false),
        (forget, false),
        (tool, false),
    ];
    let answers = tool_calls(code, &out, &calls);
    for answer in &answers[..2] {
        let made = apply(answer.as_ref().unwrap(), &input, 74).unwrap();
        assert_eq!(made.mesh.vertices[0].z, 1.5);
    }
    assert_eq!(answers[2].as_ref().unwrap(), &Vec::<u8>::new());
    assert!(answers[3].is_err(), "it is gone");
}

/// The example kit's function, on what a worker sends it.
#[test]
fn the_panel_press_example_makes_a_border_and_a_middle() {
    let (e, id) = quads();
    let input = mesh(&e, id);
    let press = include_str!("../../../examples/kits/panel_press/press.py");
    let code = format!(
        "{press}\ndef tool(mesh, values, context):\n    \
         press(mesh, dict(width=0.25, depth=0.5, turn=0.0, border='Trim'), context)"
    );
    let mut out = Outgoing::new(&input, 75);
    out.selection = Some((operandi_core::meshop_types::SelElement::Polygon, &[1]));
    let tool = serde_json::json!({"input": 75, "context": {}});
    let made = tool_calls(&code, &out, &[(tool, true)]).remove(0).unwrap();
    let made = apply(&made, &input, 75).unwrap().mesh;
    made.validate().unwrap();
    assert_eq!((made.vertices.len(), made.faces.len()), (10, 6));
    assert_eq!(made.faces[0], input.faces[0]);
    let middle = &made.faces[1];
    assert_eq!(
        (middle.material.as_str(), &middle.part),
        ("Blue", &Some("Lid".into()))
    );
    let corners = middle.vertices.iter().map(|&p| made.vertices[p as usize]);
    let corners: Vec<_> = corners.map(|p| (p.x, p.y, p.z)).collect();
    let expected = [(1.25, 0.25), (1.75, 0.25), (1.75, 0.75), (1.25, 0.75)];
    assert_eq!(corners, expected.map(|(x, y)| (x, y, 0.5)));
    assert!(made.faces[2..].iter().all(|f| f.material == "Trim"));
}

/// A function that hears of changes may look at a mesh, not write one.
#[test]
fn a_listener_reads_a_mesh_but_cannot_write_it() {
    let (mut e, id) = quads();
    let (before, steps) = (mesh(&e, id), e.history.undo.len());
    let mut listener = Source::file_text(
        "import operandi\nm = operandi.mesh_read()\nprint(len(m.points))\noperandi.mesh_write(m)",
        "t.py",
    );
    listener.reads_only = true;
    let out = script(&mut e, listener);
    assert_eq!(out.output.trim(), "6");
    assert!(out.error.unwrap().contains("can only read"));
    assert_eq!((mesh(&e, id), e.history.undo.len()), (before, steps));
}

/// An event tool's function as the kit's process calls it: what it answered,
/// and its meshes.
fn event_calls(code: &str, mesh: &[u8], calls: &[serde_json::Value]) -> Vec<(ToolStep, Vec<u8>)> {
    use pyo3::prelude::*;
    use pyo3::types::PyModule;
    embed::ensure().unwrap();
    let code = std::ffi::CString::new(code).unwrap();
    let function = Python::attach(|py| {
        let module = PyModule::from_code(py, &code, c"tool.py", c"an_event_tool").unwrap();
        module.getattr("tool").unwrap().unbind()
    });
    let mut state = serde_json::Value::Null;
    let mut sent = false;
    let mut call = |more: &serde_json::Value| {
        let mut told = serde_json::json!({
            "values": {"size": 0.5, "height": 2.0}, "seconds": null, "input": null,
            "context": {}, "state": state,
        });
        for (name, value) in more.as_object().unwrap() {
            told[name] = value.clone();
        }
        let with_mesh = !told["input"].is_null() && !std::mem::replace(&mut sent, true);
        let packet = pack(&told.to_string(), if with_mesh { mesh } else { &[] });
        let answer = whole_mesh::tool_event(&function, &serde_json::json!({}), &packet).unwrap();
        let (step, meshes) = unpack(&answer).unwrap();
        let step: ToolStep = serde_json::from_str(step).unwrap();
        if let Some(new) = &step.state {
            state = new.clone();
        }
        (step, meshes.to_vec())
    };
    calls.iter().map(&mut call).collect()
}

#[test]
fn an_event_tool_hears_its_event_and_gets_its_state_back() {
    let code = "def tool(event, values, context):
    if event.kind == 'start':
        assert context.state is None and event.position is None and event.hit is None
        return {'state': {'clicks': 1}, 'values': {'size': 3}, 'draw': [
            {'handle': 4, 'primitive': {'kind': 'point', 'position': (1, 2, 3)}}]}
    if event.kind == 'press':
        assert event.position == (1.0, 2.0, 3.0) and event.hit.normal == (0.0, 1.0, 0.0)
        assert event.hit.item == 9 and event.shift and not event.alt
        context.state['clicks'] += 1
        return {'state': context.state}
    assert context.state == {'clicks': 2}, 'what it answered last'
    context.state['clicks'] = 7";
    let press = serde_json::json!({"kind": "press", "position": [1.0, 2.0, 3.0], "shift": true,
        "hit": {"item": 9, "position": [1.0, 2.0, 3.0], "normal": [0.0, 1.0, 0.0]}});
    let release = serde_json::json!({"event": {"kind": "release"}});
    let steps = event_calls(
        code,
        &[],
        &[
            serde_json::json!({"event": {"kind": "start"}}),
            serde_json::json!({"event": press}),
            release.clone(),
            release,
        ],
    );
    let start = &steps[0].0;
    assert_eq!(start.values.as_ref().unwrap()["size"], 3);
    assert_eq!(
        start.draw.as_ref().unwrap()[0].handle.map(|id| id.0),
        Some(4)
    );
    assert_eq!(start.plan, None);
    assert_eq!(
        steps[1].0.state,
        Some(serde_json::json!({"clicks": 2})),
        "it answered with a new one"
    );
    assert_eq!(steps[3].0, ToolStep::default(), "None changes nothing");
}

#[test]
fn an_event_tools_plan_brings_the_changed_mesh_and_a_new_one() {
    let (e, id) = quads();
    let input = mesh(&e, id);
    let sent = Outgoing::new(&input, 76).encode().unwrap();
    let code = "import operandi
def tool(event, values, context):
    assert context.mesh.points[0][2] == 0.0, 'every event gets the mesh as it was sent'
    context.mesh.points[0] = (0, 0, values['height'])
    made = operandi.Mesh()
    made.add_polygon([made.add_point(p) for p in ((0, 0, 0), (1, 0, 0), (0, 1, 0))])
    return {'plan': [
        {'kind': 'mesh', 'key': 'a', 'mesh': context.mesh},
        {'kind': 'item', 'key': 'new', 'type': 'mesh', 'name': 'New'},
        {'kind': 'mesh', 'key': 'b', 'item': 'new', 'mesh': made}]}";
    let call = serde_json::json!({"event": {"kind": "press"}, "input": 76});
    for (step, meshes) in event_calls(code, &sent, &[call.clone(), call]) {
        let plan = step.plan.unwrap();
        assert_eq!(plan.len(), 3);
        let part = |entry: &PlanEntry| match entry {
            PlanEntry::Mesh { packet, .. } => meshes[packet[0]..packet[0] + packet[1]].to_vec(),
            _ => panic!("{entry:?}"),
        };
        let made = apply(&part(&plan[0]), &input, 76).unwrap().mesh;
        assert_eq!(made.vertices[0].z, 2.0);
        assert_eq!(made.faces, input.faces);
        let made = apply(&part(&plan[2]), &Mesh::default(), 0).unwrap().mesh;
        assert_eq!((made.vertices.len(), made.faces.len()), (3, 1));
    }
}

/// The example kit's function: two clicks, the second one moved, one taken
/// back with the key.
#[test]
fn the_stud_placer_example_places_moves_and_removes() {
    let studs = include_str!("../../../examples/kits/stud_placer/studs.py");
    let code = format!("{studs}\ntool = place\n");
    let at = |kind: &str, x: f64, handle: Option<u64>| {
        serde_json::json!({"event":
            {"kind": kind, "position": [x, 0.0, 0.0], "handle": handle}})
    };
    let steps = event_calls(
        &code,
        &[],
        &[
            at("press", 0.0, None),
            at("release", 0.0, None),
            at("press", 4.0, None),
            at("drag", 6.0, None),
            at("press", 0.0, Some(0)),
            at("drag", 1.0, Some(0)),
            serde_json::json!({"event": {"kind": "key", "key": "backspace"}}),
            serde_json::json!({"event": {"kind": "key", "key": "backspace"}}),
        ],
    );
    let made = |n: usize| {
        let (step, meshes) = &steps[n];
        let packet = step.plan.as_ref().unwrap().iter().find_map(|e| match e {
            PlanEntry::Mesh { packet, .. } => Some(*packet),
            _ => None,
        });
        packet.map(|[start, length]| {
            let made = apply(&meshes[start..start + length], &Mesh::default(), 0);
            let made = made.unwrap().mesh;
            made.validate().unwrap();
            let x = made.vertices.iter().map(|p| p.x);
            let (low, high) = (
                x.clone().fold(f64::MAX, f64::min),
                x.fold(f64::MIN, f64::max),
            );
            assert!(made.vertices.iter().all(|p| p.y == 0.0 || p.y == 2.0));
            for face in &made.faces {
                let at = |n: usize| made.vertices[face.vertices[n] as usize];
                let normal = (at(1) - at(0)).cross(at(2) - at(1));
                let studs = [low + 0.25, high - 0.25].map(|x| glam::DVec3::new(x, 1.0, 0.0));
                let middle = (at(0) + at(2)) / 2.0;
                let own = studs
                    .into_iter()
                    .min_by(|a, b| a.distance(middle).total_cmp(&b.distance(middle)));
                assert!(
                    normal.dot(middle - own.unwrap()) > 0.0,
                    "inside out: {face:?}"
                );
            }
            (made.faces.len(), low, high)
        })
    };
    assert_eq!(made(0), Some((6, -0.25, 0.25)));
    assert_eq!(steps[1].0, ToolStep::default());
    assert_eq!(made(3), Some((12, -0.25, 6.25)));
    assert_eq!(made(5), Some((12, 0.75, 6.25)));
    assert_eq!(made(6), Some((6, 0.75, 1.25)));
    assert_eq!(made(7), None);
    assert_eq!(steps[7].0.plan, Some(Vec::new()), "nothing is left");
}

/// A kit's falloff function (`tool` in `code`) as the kit's process calls
/// it, on `input` with `selection`.
fn weigh(
    code: &str,
    input: &Mesh,
    selection: &operandi_core::Selection,
    values: serde_json::Value,
) -> Result<Vec<f64>, String> {
    use pyo3::prelude::*;
    use pyo3::types::PyModule;
    embed::ensure().unwrap();
    let code = std::ffi::CString::new(code).unwrap();
    let function = Python::attach(|py| {
        let module = PyModule::from_code(py, &code, c"tool.py", c"a_falloff").unwrap();
        module.getattr("tool").unwrap().unbind()
    });
    use operandi_core::meshop_types::SelElement;
    let all_edges = input.edges();
    let place = |edge| all_edges.iter().position(|e| e == edge).unwrap() as u32;
    let edges = selection.edges.iter().map(place);
    let (word, element, picked): (_, _, Vec<u32>) = match selection.mode {
        Mode::Vertex => ("point", SelElement::Point, selection.vertices.to_vec()),
        Mode::Edge => ("edge", SelElement::Edge, edges.collect()),
        Mode::Polygon => ("polygon", SelElement::Polygon, selection.faces.to_vec()),
        _ => ("item", SelElement::Polygon, Vec::new()),
    };
    let mut out = Outgoing::new(input, 91);
    if !picked.is_empty() {
        out.selection = Some((element, &picked));
    }
    let arguments = serde_json::json!({
        "values": values, "tool": {"input": 91, "context": {"mode": word}},
    });
    let bytes = whole_mesh::falloff(&function, &arguments, &out.encode().unwrap())?;
    let (weights, rest) = bytes.as_chunks::<8>();
    assert!(rest.is_empty());
    Ok(weights.iter().map(|w| f64::from_le_bytes(*w)).collect())
}

/// Two joined quads and one on its own, points 6-9.
fn three_quads() -> Mesh {
    let (e, id) = quads();
    let mut mesh = mesh(&e, id);
    let mut face = mesh.faces[1].clone();
    face.vertices = vec![6, 7, 8, 9];
    let corners = [(5.0, 0.0), (6.0, 0.0), (6.0, 1.0), (5.0, 1.0)];
    let corners = corners.map(|(x, y)| glam::DVec3::new(x, y, 0.0));
    mesh.vertices.extend(corners);
    mesh.faces.push(face);
    mesh
}

/// The example kit draws the very numbers of the Random falloff, for every
/// source, mode and selection.
#[test]
fn the_random_falloff_example_draws_what_the_built_in_one_does() {
    use operandi_core::falloff_random::{RandomFalloff, RandomSource, random_weights};
    let input = three_quads();
    let scatter = include_str!("../../../examples/kits/random_falloff/scatter.py");
    let code = format!("{scatter}\ntool = scatter\n");
    let mut selections = Vec::new();
    for mode in [Mode::Vertex, Mode::Edge, Mode::Polygon, Mode::Item] {
        let nothing = operandi_core::Selection {
            mode,
            ..Default::default()
        };
        let mut some = nothing.clone();
        match mode {
            Mode::Vertex => some.vertices = vec![1, 4, 8].into(),
            Mode::Edge => some.edges = vec![(1, 4), (0, 1), (6, 7)].into(),
            Mode::Polygon => some.faces = vec![1, 2].into(),
            _ => {}
        }
        selections.extend([nothing, some]);
    }
    for selection in &selections {
        for (choice, source) in RandomSource::ALL.into_iter().enumerate() {
            for (seed, bipolar) in [(1074, false), (7, true)] {
                let values = serde_json::json!(
                    {"source": choice, "seed": seed, "bipolar": bipolar});
                let drawn = weigh(&code, &input, selection, values).unwrap();
                let falloff = RandomFalloff {
                    source,
                    seed,
                    bipolar,
                };
                let expected = random_weights(&input, selection, falloff);
                assert_eq!(drawn, expected, "{source:?} {selection:?}");
            }
        }
    }
}

/// The example kit with handles: full in the middle, half way out half.
#[test]
fn the_box_falloff_example_fades_toward_its_sides() {
    let (e, id) = quads();
    let code = include_str!("../../../examples/kits/box_falloff/box.py");
    let code = format!("{code}\ntool = box\n");
    // The quads go from 0 to 2 along X, and from 0 to 1 along Y.
    let weights = |half: f64, soft: f64| {
        let values = serde_json::json!({
            "centerX": 0.0, "centerY": 0.0, "centerZ": 0.0,
            "sizeX": half, "sizeY": 4.0, "sizeZ": 0.0, "soft": soft,
        });
        weigh(&code, &mesh(&e, id), &Default::default(), values).unwrap()
    };
    assert_eq!(weights(4.0, 1.0), [1.0, 0.75, 0.5, 0.75, 0.75, 0.5]);
    assert_eq!(weights(4.0, 0.5), [1.0, 1.0, 1.0, 1.0, 1.0, 1.0]);
    assert_eq!(weights(1.0, 0.0), [1.0, 1.0, 0.0, 1.0, 1.0, 0.0]);
    assert_eq!(weights(0.0, 0.0), [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
}

#[test]
fn a_falloffs_answer_can_be_any_row_of_numbers() {
    let (e, id) = quads();
    let input = mesh(&e, id);
    let run = |body: &str| {
        let code = format!("def tool(mesh, values, context):\n    {body}");
        weigh(&code, &input, &Default::default(), serde_json::json!({}))
    };
    let half = Ok(vec![0.5; 6]);
    assert_eq!(run("return [0.5] * len(mesh.points)"), half);
    assert_eq!(
        run("import array; return array.array('f', [0.5] * 6)"),
        half
    );
    assert_eq!(run("return (0.5 for p in mesh.points)"), half);
    for (body, said) in [
        ("pass", "return a weight for every point, not NoneType"),
        ("return {0: 1.0}", "not dict"),
        ("return 1 / 0", "division by zero"),
        ("return ['a'] * 6", "must be real number"),
    ] {
        let error = run(body).unwrap_err();
        assert!(error.contains(said), "{body}: {error}");
    }
}

/// What a `[[selection_op]]` function picks, as Operandi reads it.
fn picks(
    code: &str,
    input: &Mesh,
    below: (operandi_core::meshop_types::SelElement, &[u32]),
) -> Result<Picked, String> {
    use pyo3::prelude::*;
    use pyo3::types::PyModule;
    embed::ensure().unwrap();
    let code = std::ffi::CString::new(code).unwrap();
    let function = Python::attach(|py| {
        let module = PyModule::from_code(py, &code, c"rule.py", c"a_rule").unwrap();
        module.getattr("step").unwrap().unbind()
    });
    let mut out = Outgoing::new(input, 5);
    out.selection = Some(below);
    let arguments = serde_json::json!({"values": {"angle": 0.0}, "seconds": 2.0});
    let reply = whole_mesh::selection(&function, &arguments, &out.encode()?)?;
    let picked = operandi_core::kits::mesh_packet::picked(&reply, input, 5)?;
    picked.ok_or_else(|| "nothing said".into())
}

#[test]
fn a_selection_step_answers_with_numbers_or_yes_and_no() {
    use operandi_core::meshop_types::SelElement::{Edge, Point, Polygon};
    let (e, id) = quads();
    let input = mesh(&e, id);
    let step = |body: &str| format!("def step(mesh, values, context):\n    {body}");
    let polygons = |numbers: &[u32]| Picked::Polygons(numbers.to_vec());
    for (body, expected) in [
        ("return [1]", polygons(&[1])),
        ("return {1, 0}", polygons(&[0, 1])),
        ("return (f for f in mesh.selected)", polygons(&[0])),
        ("return [False, True]", polygons(&[1])),
        (
            "return [m == 'Blue' for m in mesh.materials]",
            polygons(&[1]),
        ),
        ("return []", polygons(&[])),
        // What it does to the mesh stays with it.
        ("del mesh.polygons[0]; return [1]", polygons(&[1])),
        (
            "assert (values, context.time) == ({'angle': 0.0}, 2.0); return [0]",
            polygons(&[0]),
        ),
    ] {
        let made = picks(&step(body), &input, (Polygon, &[0]));
        assert_eq!(made.unwrap(), expected, "{body}");
    }
    let points = "return [x > 1 for x, y, z in mesh.points]";
    let made = picks(&step(points), &input, (Point, &[])).unwrap();
    assert_eq!(made, Picked::Points(vec![2, 5]));
    let made = picks(&step("return [(1, 0)]"), &input, (Edge, &[])).unwrap();
    assert_eq!(made, Picked::Edges(vec![(0, 1)]));

    for (body, element, why) in [
        ("pass", Polygon, "return the polygon numbers it picks"),
        ("return mesh", Polygon, "not Mesh"),
        ("return {'polygons': [0]}", Polygon, "not dict"),
        ("return 'all'", Polygon, "not str"),
        ("return [True]", Polygon, "there are 2"),
        ("return [True]", Edge, "by their two points"),
        ("return [2]", Polygon, "2"),
        ("return [(0, 5)]", Edge, "0"),
        ("mesh.points[9]", Polygon, "IndexError"),
    ] {
        let said = picks(&step(body), &input, (element, &[])).unwrap_err();
        assert!(said.contains(why) && !said.contains('\n'), "{body}: {said}");
    }
}

/// The example kit's rule, as a step and as a tool that answers a click.
#[test]
fn the_same_way_example_selects_edges_by_the_way_they_run() {
    use operandi_core::meshop_types::SelElement::Edge;
    let kit = include_str!("../../../examples/kits/same_way/same_way.py");
    let (e, id) = quads();
    let input = mesh(&e, id);
    let across: Vec<[u32; 2]> = vec![[0, 1], [3, 4], [1, 2], [4, 5]];
    let up: Vec<[u32; 2]> = vec![[0, 3], [1, 4], [2, 5]];
    let sorted = |mut edges: Vec<[u32; 2]>| {
        edges.sort_unstable();
        edges
    };
    let edges = input.edges();
    let number = edges.iter().position(|&edge| edge == (1, 4)).unwrap() as u32;
    let Picked::Edges(made) = picks(kit, &input, (Edge, &[number])).unwrap() else {
        panic!("not edges");
    };
    let made = made.into_iter().map(|(a, b)| [a, b]).collect();
    assert_eq!(sorted(made), up);
    let none = picks(kit, &input, (Edge, &[])).unwrap();
    assert_eq!(none, Picked::Edges(Vec::new()));

    let sent = Outgoing::new(&input, 76).encode().unwrap();
    let world = glam::DMat4::IDENTITY.to_cols_array();
    let at = |x: f64, y: f64, more: serde_json::Value| {
        let mut event = serde_json::json!({"kind": "press", "position": [x, y, 0.0],
            "hit": {"item": 9, "polygon": 0, "position": [x, y, 0.0], "normal": [0.0, 0.0, 1.0]}});
        for (name, value) in more.as_object().unwrap() {
            event[name] = value.clone();
        }
        serde_json::json!({"event": event, "input": 76, "values": {"angle": 0.0},
            "context": {"item": 9, "world": world}})
    };
    let calls = [
        at(0.5, 0.1, serde_json::json!({})),
        at(0.9, 0.5, serde_json::json!({"shift": true})),
        at(0.9, 0.5, serde_json::json!({})),
        at(0.9, 0.5, serde_json::json!({"kind": "release"})),
        at(0.9, 0.5, serde_json::json!({"hit": null})),
    ];
    let code = format!("{kit}\ntool = click\n");
    let steps = event_calls(&code, &sent, &calls);
    let selected = |n: usize| match steps[n].0.plan.as_deref() {
        Some([PlanEntry::Select { edges, .. }]) => sorted(edges.clone().unwrap()),
        other => panic!("{other:?}"),
    };
    assert_eq!(selected(0), sorted(across.clone()));
    assert_eq!(selected(1), sorted([across, up.clone()].concat()));
    assert_eq!(selected(2), up);
    assert_eq!(steps[3].0, ToolStep::default());
    assert_eq!(steps[4].0, ToolStep::default());
}
