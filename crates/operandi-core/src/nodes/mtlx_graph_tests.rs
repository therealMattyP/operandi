use super::*;
use crate::{Editor, Scene, command_line};
use serde_json::Value;
use std::path::Path;

const SAMPLE: &str = include_str!("../../../../fixtures/material-graph/painted-wood.mtlx");
const EXAMPLES: &str =
    include_str!("../../../../docs/design/node-graph/material-graph-examples.md");

/// `text` as the only graph layer of a scene.
fn editor(text: &str) -> Editor {
    let doc = crate::materialx::doc::parse(text).unwrap();
    let (preset, _) = crate::materialx::graph::preset(&doc, None, Path::new("")).unwrap();
    let mut e = Editor {
        scene: Scene::default(),
        ..Editor::default()
    };
    e.scene.shader_tree = preset.scene.shader_tree;
    e
}

fn level(e: &Editor, address: &str) -> Result<GraphLevel, String> {
    build(
        &e.scene.shader_tree,
        &Address::parse(address).expect("a graph level")?,
    )
}

fn read(e: &mut Editor, line: &str) -> Value {
    let undo = e.history.undo.len();
    let answer = command_line::run_line(e, line)
        .expect("headless")
        .unwrap_or_else(|err| panic!("{line}: {err}"));
    assert_eq!(e.history.undo.len(), undo, "{line} is no undo step");
    serde_json::from_str(&answer.expect("an answer")).unwrap()
}

fn refusal(e: &mut Editor, line: &str) -> String {
    command_line::run_line(e, line)
        .expect("headless")
        .expect_err("refused")
}

fn at<'a>(g: &'a GraphLevel, node: &str) -> &'a Node {
    g.graph
        .node(&NodeKey::parse(node).unwrap())
        .unwrap_or_else(|| panic!("no {node}"))
}

fn wired(g: &GraphLevel, from: &str, to: &str) -> bool {
    g.graph
        .wires
        .iter()
        .any(|w| w.from.to_string() == from && w.to.to_string() == to)
}

fn own<'a>(g: &'a GraphLevel, port: &str) -> &'a OwnValue {
    &g.values[&PortRef::parse(port).unwrap()]
}

#[test]
fn ng21_a_graph_s_ports_have_their_materialx_types() {
    let g = level(&editor(SAMPLE), "mtlx:1").unwrap();
    let ty = |node: &str, d, port: &str| at(&g, node).port(d, port).unwrap().ty.clone();
    use Direction::{Input, Output};
    assert_eq!(ty("free:Noise", Output, "out"), PortType::Color3);
    assert_eq!(ty("free:Noise", Input, "amplitude"), PortType::Vector3);
    assert_eq!(ty("free:Mix", Input, "mix"), PortType::Number);
    assert_eq!(ty("group:Wear", Input, "amount"), PortType::Number);
    assert_eq!(ty("group:Wear", Output, "rough"), PortType::Number);
    assert_eq!(ty("level:output", Input, "surfaceshader"), PortType::Shader);
    // Every input the definition declares is there, set or not.
    let metal = own(&g, "free:Surface.base_metalness");
    assert!(!metal.set, "{metal:?}");
    assert_eq!(at(&g, "level:output").role, NodeRole::Locked);
    // A node nothing reads shows too.
    assert_eq!(at(&g, "free:Spare").kind, "free:constant:float");
}

#[test]
fn values_and_places_come_beside_the_graph() {
    let g = level(&editor(SAMPLE), "mtlx:1").unwrap();
    let bg = own(&g, "free:Mix.bg");
    assert_eq!((bg.text.as_str(), bg.set), ("0.8, 0.3, 0.1", true));
    assert_eq!(bg.colorspace.as_deref(), Some("lin_rec709"));
    assert_eq!(own(&g, "group:Wear.amount").text, "0.6");
    let mix = NodeKey::parse("free:Mix").unwrap();
    assert_eq!(g.places[&mix], [2. * CELL[0], 0.]);
    assert_eq!(to_mtlx_place(g.places[&mix]), [2., 0.]);
}

#[test]
fn ng270a_a_part_wire_names_the_node_behind_it() {
    let g = level(&editor(SAMPLE), "mtlx:1").unwrap();
    assert!(wired(&g, "free:Noise.out.g", "free:Mix.mix"));
    assert!(
        g.graph
            .node(&NodeKey::parse("free:Noise_green").unwrap())
            .is_none()
    );
    assert_eq!(
        g.helpers,
        [Helper::Extract {
            node: "Noise_green".into(),
            part: PortRef::parse("free:Noise.out.g").unwrap(),
        }]
    );
}

#[test]
fn ng270a_a_combine_becomes_parts_and_the_input_s_own_numbers() {
    let text = SAMPLE.replace(
        r#"<input name="bg" type="color3" value="0.8, 0.3, 0.1" />"#,
        r#"<input name="bg" type="color3" nodename="Build" />"#,
    );
    let text = text.replace(
        "  <constant name=\"Spare\"",
        r#"  <combine3 name="Build" type="color3">
    <input name="in1" type="float" value="0.2" />
    <input name="in2" type="float" nodename="Spare" />
    <input name="in3" type="float" value="0.6" />
  </combine3>
  <constant name="Spare""#,
    );
    let g = level(&editor(&text), "mtlx:1").unwrap();
    assert!(wired(&g, "free:Spare.out", "free:Mix.bg.g"));
    assert_eq!(own(&g, "free:Mix.bg").text, "0.2, 0, 0.6");
    assert!(g.helpers.contains(&Helper::Combine {
        node: "Build".into(),
        input: PortRef::parse("free:Mix.bg").unwrap(),
    }));
    // One that feeds two inputs can't be shown as parts: it stays a node.
    let twice = text.replace(
        r#"<input name="fg" type="color3" nodename="Noise" />"#,
        r#"<input name="fg" type="color3" nodename="Build" />"#,
    );
    let g = level(&editor(&twice), "mtlx:1").unwrap();
    assert!(wired(&g, "free:Build.out", "free:Mix.bg"));
    assert!(wired(&g, "free:Spare.out", "free:Build.in2"));
}

#[test]
fn ng311a_a_nodegraph_opens_as_its_own_level() {
    let e = editor(SAMPLE);
    let g = level(&e, "mtlxgroup:1-n0").unwrap();
    assert_eq!(g.name, "Wear");
    assert!(wired(&g, "level:input.amount", "free:Half.in1"));
    assert!(wired(&g, "free:Half.out", "level:output.rough"));
    let tree = &e.scene.shader_tree;
    let find = |level: &str, key: &str| locate(tree, &Address::parse(level).unwrap()?, key);
    assert_eq!(
        find("mtlxgroup:1-n0", "free:Half"),
        Ok((Some("Wear".into()), "Half".into()))
    );
    assert_eq!(find("mtlx:1", "free:Mix"), Ok((None, "Mix".into())));
    assert_eq!(
        find("mtlx:1", "level:output"),
        Ok((None, "Painted_Wood".into()))
    );
    assert_eq!(
        find("mtlx:1", "free:Gone").unwrap_err(),
        "There's no node free:Gone on this level"
    );
    assert!(level(&e, "mtlxgroup:1-n1").is_err());
}

#[test]
fn ng32_a_loop_and_a_missing_node_show_broken_with_a_reason() {
    // A stored graph can hold both: they are checked at import only.
    let mut e = editor(SAMPLE);
    let graph = &mut e.scene.shader_tree.node_graphs.graphs[0];
    let mx = graph.materialx.as_ref().unwrap();
    let text = mx
        .text
        .replace(r#"value="0.5, 0.5, 0.5""#, r#"nodename="Mix""#)
        .replace(r#"nodename="Surface""#, r#"nodename="Lost""#);
    graph.materialx = Some(crate::node_graph::MaterialXGraph::new(
        &mx.material,
        Path::new(""),
        text,
    ));
    let g = level(&e, "mtlx:1").unwrap();
    assert!(at(&g, "free:Mix").broken && at(&g, "free:Noise").broken);
    assert!(!at(&g, "free:Spare").broken);
    assert_eq!(
        g.broken[&NodeKey::parse(OUTPUT_KEY).unwrap()],
        "surfaceshader reads Lost, which isn't here"
    );
    assert!(!g.problems.is_empty());
}

#[test]
fn a_graph_says_who_uses_it_and_why_it_can_t_be_edited() {
    let mut e = editor(SAMPLE);
    let g = level(&e, "mtlx:1").unwrap();
    assert_eq!(g.used_by, [2]);
    assert_eq!(g.read_only, None);
    // Its layer deleted, the graph's id is not handed to the next graph,
    // so an old address never shows another graph.
    let stored = e.scene.shader_tree.node_graphs.graphs[0].clone();
    e.dispatch(crate::Command::ShaderTree(crate::ShaderTreeEdit::Remove(
        vec![2],
    )))
    .unwrap();
    e.dispatch(crate::Command::ShaderTree(
        crate::ShaderTreeEdit::ImportNodeGraphs {
            graphs: vec![stored],
            images: Vec::new(),
            selected: None,
        },
    ))
    .unwrap();
    let old = level(&e, "mtlx:1").unwrap();
    assert_eq!(old.used_by, Vec::<u64>::new());
    assert_eq!(
        old.read_only.as_deref(),
        Some("No layer uses this graph any more")
    );
    assert_eq!(level(&e, "mtlx:2").unwrap().used_by.len(), 1);
    assert_eq!(
        level(&e, "mtlx:9").unwrap_err(),
        "There's no graph 9 in this scene any more"
    );
}

/// Every MaterialX example that imports as a graph layer reads as a typed
/// graph whose wires all join two real ports.
#[test]
fn every_materialx_example_reads_as_a_typed_graph() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/materialx-examples");
    let mut seen = 0;
    for folder in std::fs::read_dir(dir).unwrap().flatten() {
        let Ok(files) = std::fs::read_dir(folder.path()) else {
            continue;
        };
        for file in files.flatten().map(|f| f.path()) {
            if file.extension().is_none_or(|x| x != "mtlx") {
                continue;
            }
            let doc = crate::materialx::doc::parse(&std::fs::read_to_string(&file).unwrap());
            let doc = doc.unwrap();
            for m in doc.all("surfacematerial") {
                let made = crate::materialx::graph::preset(&doc, Some(&m.name), &folder.path());
                let Ok((preset, _)) = made else { continue };
                check_example(&preset.scene.shader_tree, &m.name);
                seen += 1;
            }
        }
    }
    assert!(seen >= 50, "{seen} graphs");
}

fn check_example(tree: &ShaderTree, name: &str) {
    let whole = Address::parse("mtlx:1").unwrap().unwrap();
    let doc = tree.node_graphs.graphs[0]
        .materialx
        .as_ref()
        .unwrap()
        .document()
        .unwrap();
    let groups = nodegraphs(&doc, name).len();
    let inside = (0..groups).map(|k| Address {
        graph: 1,
        path: vec![Step::NodeGraph(k)],
    });
    for address in std::iter::once(whole).chain(inside) {
        let g = build(tree, &address).unwrap_or_else(|e| panic!("{name} {address}: {e}"));
        assert!(g.broken.is_empty(), "{name} {address}: {:?}", g.broken);
        assert!(g.problems.is_empty(), "{name}: {:?}", g.problems);
        for w in &g.graph.wires {
            for (end, d) in [(&w.from, Direction::Output), (&w.to, Direction::Input)] {
                let p = g.graph.node(&end.node).and_then(|n| n.port(d, &end.port));
                let p = p.unwrap_or_else(|| panic!("{name} {address}: no port {end}"));
                if let Some(part) = &end.component {
                    assert!(p.ty.component(part).is_some(), "{name}: {end}");
                }
            }
        }
        for n in &g.graph.nodes {
            assert_eq!(NodeKey::parse(&n.key.to_string()).as_ref(), Ok(&n.key));
        }
    }
}

#[test]
fn a_blender_style_graph_reads_too_and_says_it_is_read_only() {
    let mut e = editor(SAMPLE);
    let g = &mut e.scene.shader_tree.node_graphs.graphs[0];
    g.materialx = None;
    g.material = serde_json::from_value(serde_json::json!({
        "name": "Old", "output": "Material Output",
        "nodes": [
            { "name": "Principled BSDF", "type": "ShaderNodeBsdfPrincipled",
              "location": [0, 100],
              "inputs": { "Roughness": { "type": "VALUE", "value": 0.5 } } },
            { "name": "Material Output", "type": "ShaderNodeOutputMaterial" }
        ],
        "links": [{ "from": ["Principled BSDF", "BSDF"], "to": ["Material Output", "Surface"] }]
    }))
    .unwrap();
    let g = level(&e, "mtlx:1").unwrap();
    let n = &g.graph.nodes[0];
    assert_eq!(
        n.port(Direction::Output, "BSDF").unwrap().ty,
        PortType::Shader
    );
    assert_eq!(g.places[&n.key], [0., -100.]);
    assert_eq!(g.graph.wires.len(), 1);
    assert!(g.read_only.unwrap().contains("Blender-style"));
}

/// Whether `shown`, as the examples page prints it, is what core answers:
/// every field shown is there with that value, and a list's entries are
/// each found by their key or name.
fn shows(shown: &Value, real: &Value, path: &str) {
    match (shown, real) {
        (Value::Object(a), Value::Object(b)) => {
            for (k, v) in a {
                let r = b.get(k).unwrap_or_else(|| panic!("{path}: no {k}"));
                shows(v, r, &format!("{path}.{k}"));
            }
        }
        (Value::Array(a), Value::Array(b)) if a.iter().all(Value::is_object) => {
            for v in a {
                let id = |x: &Value| {
                    ["key", "kind", "to", "name", "level"]
                        .iter()
                        .find_map(|k| x.get(*k).cloned())
                };
                let r = b.iter().find(|r| id(r) == id(v));
                let r = r.unwrap_or_else(|| panic!("{path}: core gives no {:?}", id(v)));
                shows(v, r, &format!("{path}[{:?}]", id(v)));
            }
        }
        _ => assert_eq!(shown, real, "{path}"),
    }
}

/// The examples page can't drift: each command on it marked `text read`
/// runs on the sample graph and gives what the next block shows.
#[test]
fn the_examples_page_shows_what_core_answers() {
    let mut e = editor(SAMPLE);
    assert!(EXAMPLES.contains(SAMPLE.trim()), "the page's sample graph");
    let mut checked = 0;
    let mut parts = EXAMPLES.split("```text read\n").skip(1);
    for part in &mut parts {
        let (line, rest) = part.split_once("\n```").unwrap();
        let answer = rest.split_once("```").unwrap().1;
        let (kind, answer) = answer.split_once('\n').unwrap();
        let answer = answer.split_once("\n```").unwrap().0;
        if kind == "json" {
            let shown: Value = serde_json::from_str(answer).unwrap();
            shows(&shown, &read(&mut e, line), line);
        } else {
            assert_eq!(refusal(&mut e, line), answer, "{line}");
        }
        checked += 1;
    }
    assert_eq!(checked, 4, "answers on the page");
}

/// Every edit on the page runs, one after the other, and a refused one gives
/// the sentence in the next block.
#[test]
fn the_examples_page_s_edits_do_what_it_says() {
    let mut e = editor(SAMPLE);
    let editing = EXAMPLES.split_once("\n## Editing\n").unwrap().1;
    // The blocks are every other piece between the fences.
    let blocks: Vec<(&str, &str)> = editing
        .split("```")
        .skip(1)
        .step_by(2)
        .map(|b| b.split_once('\n').unwrap())
        .collect();
    let mut checked = 0;
    for (k, (_, line)) in blocks.iter().enumerate() {
        if !line.starts_with("operandi.graph.") {
            continue;
        }
        let refusal = blocks
            .get(k + 1)
            .filter(|(kind, text)| *kind == "text" && !text.starts_with("operandi."))
            .map(|(_, text)| text.trim());
        let steps = e.history.undo.len();
        let done = crate::command_line::run_line(&mut e, line.trim()).expect("a command");
        match refusal {
            Some(why) => assert_eq!(done.unwrap_err(), why, "{line}"),
            None => drop(done.unwrap_or_else(|why| panic!("{line}: {why}"))),
        }
        let step = usize::from(refusal.is_none());
        assert_eq!(e.history.undo.len(), steps + step, "{line}");
        checked += 1;
    }
    assert_eq!(checked, 15, "edits on the page");
    // What each of them left behind.
    let g = level(&e, "mtlx:1").unwrap();
    assert!(wired(&g, "free:Spare.out", "free:Surface.base_metalness"));
    assert_eq!(at(&g, "free:Noise2").label, "Noise2");
    assert_eq!(g.places[&NodeKey::parse("free:Spare").unwrap()], [0., 480.]);
    assert!(g.graph.node(&NodeKey::parse("free:Mix").unwrap()).is_none());
    e.dispatch(crate::Command::Undo).unwrap();
    let g = level(&e, "mtlx:1").unwrap();
    assert_eq!(own(&g, "free:Mix.bg").text, "0.2, 0.4, 0.6");
}

#[test]
fn a_wired_input_shows_the_value_it_goes_back_to() {
    let mut e = editor(SAMPLE);
    let line = "operandi.graph.connect level:mtlx:1 from:free:Noise.out to:free:Mix.bg";
    crate::command_line::run_line(&mut e, line)
        .unwrap()
        .unwrap();
    let g = level(&e, "mtlx:1").unwrap();
    assert!(wired(&g, "free:Noise.out", "free:Mix.bg"));
    let bg = own(&g, "free:Mix.bg");
    assert_eq!((bg.text.as_str(), bg.set), ("0.8, 0.3, 0.1", true));
}
