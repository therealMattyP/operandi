//! Structure edits of a Node Material's graph, through their commands (J4).
use super::*;
use crate::materialx::doc::Document;
use crate::node_graph::MaterialXGraph;
use std::path::Path;

pub(crate) const GRAPH: &str = r#"<?xml version="1.0"?>
<materialx version="1.39">
  <!-- keep me -->
  <noise3d name="Noise" type="color3" xpos="0" ypos="0" />
  <noise2d name="Fine" type="float" />
  <nodegraph name="Rough">
    <input name="base" type="float" value="0.4" />
    <add name="Sum" type="float">
      <input name="in1" type="float" interfacename="base" />
      <input name="in2" type="float" value="0.1" />
    </add>
    <output name="out" type="float" nodename="Sum" />
  </nodegraph>
  <mix name="Mix" type="color3">
    <input name="fg" type="color3" nodename="Noise" />
    <input name="bg" type="color3" value="0.1, 0.2, 0.3" uimax="1, 1, 1" />
    <input name="mix" type="float" value="0.3" />
  </mix>
  <multiply name="Times" type="color3">
    <input name="in1" type="color3" nodename="Mix" />
    <input name="in2" type="color3" value="1, 1, 1" />
  </multiply>
  <open_pbr_surface name="Surface" type="surfaceshader">
    <input name="base_color" type="color3" nodename="Times" />
    <input name="specular_roughness" type="float" nodegraph="Rough" output="out" />
  </open_pbr_surface>
  <surfacematerial name="M" type="material">
    <input name="surfaceshader" type="surfaceshader" nodename="Surface" />
  </surfacematerial>
</materialx>
"#;

pub(crate) fn editor() -> (Editor, u64) {
    let doc = crate::materialx::doc::parse(GRAPH).unwrap();
    let (preset, _) = crate::materialx::import::preset_from_text(
        &doc,
        GRAPH,
        None,
        Path::new("/pictures"),
        &|_| None,
    )
    .unwrap();
    let mut e = Editor::default();
    e.dispatch(Command::InsertMaterialPreset {
        preset: Box::new(preset),
        beside: None,
    })
    .unwrap();
    let id = e.scene.shader_tree.node_graphs.graphs[0].id;
    (e, id)
}

pub(crate) fn graph(e: &Editor) -> &MaterialXGraph {
    let graph = &e.scene.shader_tree.node_graphs.graphs[0];
    graph.materialx.as_ref().unwrap()
}

pub(crate) fn doc(e: &Editor) -> Document {
    (*graph(e).document().unwrap()).clone()
}

/// Runs `operandi.graph.<rest>` on the graph's top level.
pub(crate) fn run_line(e: &mut Editor, id: u64, rest: &str) -> Result<(), String> {
    let (verb, args) = rest.split_once(' ').unwrap();
    let line = format!("operandi.graph.{verb} level:mtlx:{id} {args}");
    crate::command_line::run_line(e, &line)
        .expect("a command")
        .map(|_| ())
}

/// What input `input` of `node` reads: its node and output.
pub(crate) fn source(d: &Document, node: &str, input: &str) -> Option<(String, Option<String>)> {
    let p = d.element(node)?.input(input)?;
    let from = p.nodename.clone().or(p.nodegraph.clone())?;
    Some((from, p.output.clone()))
}

pub(crate) fn value(d: &Document, node: &str, input: &str) -> Option<String> {
    d.element(node)?.input(input)?.value.clone()
}

/// Every wire's ends exist and match, and no input has both a wire and a
/// value: what MaterialX asks of a document.
pub(crate) fn check_valid(d: &Document) {
    for e in d.elements.iter().filter(|e| e.category != "nodegraph") {
        for p in &e.inputs {
            let at = format!("{}.{}", e.name, p.name);
            let wires = [&p.nodename, &p.nodegraph, &p.interfacename];
            let bound = wires.iter().filter(|w| w.is_some()).count();
            assert_eq!(bound + usize::from(p.value.is_some()), 1, "{at}: {p:?}");
            let Some(name) = p.nodename.as_ref().or(p.nodegraph.as_ref()) else {
                continue;
            };
            let from = d.element(name).unwrap_or_else(|| panic!("{at}: no {name}"));
            let ty = match &p.output {
                Some(o) => &from.outputs.iter().find(|q| &q.name == o).unwrap().ty,
                None => &from.ty,
            };
            assert_eq!(ty, &p.ty, "{at}");
        }
    }
}

#[test]
fn a_wire_goes_in_and_out_and_the_own_value_comes_back() {
    let (mut e, id) = editor();
    run_line(&mut e, id, "connect from:free:Noise.out to:free:Mix.bg").unwrap();
    assert_eq!(
        e.history.undo.last().unwrap().label,
        "Connect Noise > Mix.bg"
    );
    let d = doc(&e);
    check_valid(&d);
    assert_eq!(source(&d, "Mix", "bg"), Some(("Noise".into(), None)));
    assert!(graph(&e).unsupported().is_empty());
    run_line(&mut e, id, "disconnect to:free:Mix.bg").unwrap();
    assert_eq!(graph(&e).text, GRAPH, "as it was, to the letter");
    // An input nobody had set comes and goes too.
    run_line(
        &mut e,
        id,
        "connect from:free:Fine.out to:free:Surface.coat_weight",
    )
    .unwrap();
    check_valid(&doc(&e));
    run_line(&mut e, id, "disconnect to:free:Surface.coat_weight").unwrap();
    assert_eq!(graph(&e).text, GRAPH);
}

#[test]
fn a_wire_is_replaced_and_groups_and_surfaces_wire_too() {
    let (mut e, id) = editor();
    for line in [
        "connect from:free:Fine.out to:free:Surface.specular_roughness",
        "connect from:group:Rough.out to:free:Mix.mix",
        "connect from:free:Fine.out to:group:Rough.base",
        "disconnect to:level:output.surfaceshader",
        "connect from:free:Surface.out to:level:output.surfaceshader",
    ] {
        run_line(&mut e, id, line).unwrap_or_else(|why| panic!("{line}: {why}"));
    }
    let d = doc(&e);
    check_valid(&d);
    assert_eq!(
        source(&d, "Surface", "specular_roughness"),
        Some(("Fine".into(), None))
    );
    assert_eq!(
        source(&d, "Mix", "mix"),
        Some(("Rough".into(), Some("out".into())))
    );
    assert_eq!(source(&d, "Rough", "base"), Some(("Fine".into(), None)));
    assert_eq!(
        source(&d, "M", "surfaceshader"),
        Some(("Surface".into(), None))
    );
}

#[test]
fn a_number_goes_into_a_color_where_the_node_allows_it() {
    let (mut e, id) = editor();
    run_line(&mut e, id, "connect from:free:Fine.out to:free:Times.in2").unwrap();
    let d = doc(&e);
    check_valid(&d);
    assert_eq!(
        d.element("Times").unwrap().input("in2").unwrap().ty,
        "float"
    );
    assert!(graph(&e).unsupported().is_empty());
    run_line(&mut e, id, "disconnect to:free:Times.in2").unwrap();
    // MaterialX also has a Mix with a colour for its amount, which Operandi
    // can't render.
    run_line(&mut e, id, "connect from:free:Noise.out to:free:Mix.mix").unwrap_err();
    // A colour goes back into a colour times a number.
    run_line(&mut e, id, "connect from:free:Fine.out to:free:Times.in2").unwrap();
    run_line(&mut e, id, "connect from:free:Noise.out to:free:Times.in2").unwrap();
    let d = doc(&e);
    check_valid(&d);
    assert_eq!(
        d.element("Times").unwrap().input("in2").unwrap().ty,
        "color3"
    );
    run_line(&mut e, id, "disconnect to:free:Times.in2").unwrap();
    assert_eq!(graph(&e).text, GRAPH);
}

#[test]
fn part_wires_become_extract_and_combine_nodes_and_go_with_the_wire() {
    let (mut e, id) = editor();
    run_line(&mut e, id, "connect from:free:Noise.out.g to:free:Mix.bg.b").unwrap();
    run_line(&mut e, id, "connect from:free:Fine.out to:free:Mix.bg.r").unwrap();
    let d = doc(&e);
    check_valid(&d);
    assert!(graph(&e).unsupported().is_empty());
    let (combine, _) = source(&d, "Mix", "bg").unwrap();
    let c = d.element(&combine).unwrap();
    assert_eq!((c.category.as_str(), c.ty.as_str()), ("combine3", "color3"));
    assert_eq!(value(&d, &combine, "in2").as_deref(), Some("0.2"));
    let (extract, _) = source(&d, &combine, "in3").unwrap();
    assert_eq!(value(&d, &extract, "index").as_deref(), Some("1"));
    // The parts without a wire still take values; the wired one says no.
    run_line(&mut e, id, "set port:free:Mix.bg.g value:0.9").unwrap();
    assert_eq!(value(&doc(&e), &combine, "in2").as_deref(), Some("0.9"));
    let why = run_line(&mut e, id, "set port:free:Mix.bg.r value:0.9").unwrap_err();
    assert_eq!(why, "Mix's bg.r is wired: unplug it to give it a value");
    run_line(&mut e, id, "set port:free:Mix.bg.g value:0.2").unwrap();
    // One wire off: the other stays. Both off: no trace.
    run_line(&mut e, id, "disconnect to:free:Mix.bg.b").unwrap();
    let d = doc(&e);
    assert!(d.element(&extract).is_none() && d.element(&combine).is_some());
    run_line(&mut e, id, "disconnect to:free:Mix.bg.r").unwrap();
    assert_eq!(graph(&e).text, GRAPH);
    // A whole wire takes the place of part wires.
    run_line(&mut e, id, "connect from:free:Fine.out to:free:Mix.bg.r").unwrap();
    run_line(&mut e, id, "connect from:free:Noise.out to:free:Mix.bg").unwrap();
    let d = doc(&e);
    check_valid(&d);
    assert!(d.all("combine3").next().is_none());
    run_line(&mut e, id, "disconnect to:free:Mix.bg").unwrap();
    assert_eq!(graph(&e).text, GRAPH);
}

#[test]
fn a_part_can_be_set_on_its_own() {
    let (mut e, id) = editor();
    run_line(&mut e, id, "set port:free:Mix.bg.g value:0.9").unwrap();
    assert_eq!(
        value(&doc(&e), "Mix", "bg").as_deref(),
        Some("0.1, 0.9, 0.3")
    );
    let why = run_line(&mut e, id, "set port:free:Mix.bg.x value:0.9").unwrap_err();
    assert!(why.contains("has no part x"), "{why}");
}

#[test]
fn a_cut_line_is_one_step() {
    let (mut e, id) = editor();
    let steps = e.history.undo.len();
    run_line(
        &mut e,
        id,
        "disconnect to:{free:Mix.fg,free:Times.in1,free:Mix.fg}",
    )
    .unwrap();
    assert_eq!(e.history.undo.len(), steps + 1);
    assert_eq!(e.history.undo.last().unwrap().label, "Cut 2 Wires");
    let d = doc(&e);
    check_valid(&d);
    assert!(source(&d, "Mix", "fg").is_none() && source(&d, "Times", "in1").is_none());
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(graph(&e).text, GRAPH);
}

#[test]
fn a_node_is_added_with_a_name_of_its_own_and_can_be_wired() {
    let (mut e, id) = editor();
    run_line(&mut e, id, "add kind:noise3d:color3 along:440 across:-60").unwrap();
    assert_eq!(e.command_note.as_deref(), Some("Added free:Noise2"));
    let d = doc(&e);
    let n = d.element("Noise2").unwrap();
    assert_eq!(
        (n.attrs["xpos"].as_str(), n.attrs["ypos"].as_str()),
        ("2", "-0.5")
    );
    run_line(&mut e, id, "connect from:free:Noise2.out to:free:Mix.bg").unwrap();
    check_valid(&doc(&e));
    assert!(graph(&e).unsupported().is_empty());
    run_line(&mut e, id, "add kind:noise3d:float name:Grain").unwrap();
    assert!(doc(&e).element("Grain").is_some());
    for (line, why) in [
        (
            "add kind:noise3d:color3 name:Mix",
            "This level already has something called Mix",
        ),
        (
            "add kind:surfacematerial:material",
            "surfacematerial (material) isn't on the list of nodes to add",
        ),
    ] {
        assert_eq!(run_line(&mut e, id, line).unwrap_err(), why);
    }
    assert!(run_line(&mut e, id, "add kind:noise3d:color3 name:{a b}").is_err());
}

#[test]
fn every_listed_node_can_be_added_alone() {
    let (mut e, id) = editor();
    for k in crate::nodes::graph_add_list::graph_kinds() {
        let line = format!("add kind:{}:{}", k.category, k.ty);
        run_line(&mut e, id, &line).unwrap_or_else(|why| panic!("{line}: {why}"));
        let d = doc(&e);
        let name = e.command_note.clone().unwrap().replace("Added free:", "");
        let el = d.element(&name).unwrap();
        let declared = crate::materialx::declared::of(&d, el).unwrap();
        assert_eq!(declared.def, k.nodedef, "{line}");
    }
}

#[test]
fn a_new_picture_node_draws_before_and_after_a_picture_is_picked() {
    let (mut e, id) = editor();
    run_line(&mut e, id, "add kind:image:color3 name:Photo").unwrap();
    run_line(
        &mut e,
        id,
        "connect from:free:Photo.out to:free:Surface.base_color",
    )
    .unwrap();
    assert!(graph(&e).unsupported().is_empty());
    check_valid(&doc(&e));
    run_line(&mut e, id, "set port:free:Photo.file value:wood.png").unwrap();
    assert!(graph(&e).unsupported().is_empty());
    let d = doc(&e);
    let file = d.element("Photo").unwrap().input("file").unwrap();
    assert_eq!(file.value.as_deref(), Some("wood.png"));
    assert_eq!(file.colorspace.as_deref(), Some("srgb_texture"));
}

/// The whole way: a new Node Material layer, then a picture in its graph.
#[test]
fn a_new_layers_graph_takes_a_picture() {
    use crate::shader_tree::{NewLayer, ShaderTreeEdit};
    let mut e = Editor::default();
    e.dispatch(Command::ShaderTree(ShaderTreeEdit::Add {
        layer: NewLayer::NodeMaterial,
        selected: None,
    }))
    .unwrap();
    let id = e.scene.shader_tree.node_graphs.graphs[0].id;
    run_line(&mut e, id, "add kind:image:color3 name:Photo").unwrap();
    run_line(
        &mut e,
        id,
        "connect from:free:Photo.out to:free:surface.base_color",
    )
    .unwrap();
    check_valid(&doc(&e));
    assert!(graph(&e).unsupported().is_empty());
}

#[test]
fn a_new_surface_can_take_over_the_material() {
    let (mut e, id) = editor();
    run_line(
        &mut e,
        id,
        "add kind:open_pbr_surface:surfaceshader name:Coat",
    )
    .unwrap();
    run_line(
        &mut e,
        id,
        "connect from:free:Coat.out to:level:output.surfaceshader",
    )
    .unwrap();
    let d = doc(&e);
    check_valid(&d);
    let wired = d.element("M").unwrap().input("surfaceshader").unwrap();
    assert_eq!(wired.nodename.as_deref(), Some("Coat"));
    assert!(graph(&e).unsupported().is_empty());
}

#[test]
fn the_add_menu_lists_pictures_and_a_surface_with_their_ports() {
    let (e, id) = editor();
    let mut a = serde_json::Map::new();
    a.insert("level".into(), format!("mtlx:{id}").into());
    let list = crate::nodes::mtlx_graph_query::answer(&e, "operandi.graph.kinds", &a)
        .unwrap()
        .unwrap();
    for (kind, port) in [
        ("free:image:color3", "file"),
        ("free:open_pbr_surface:surfaceshader", "base_color"),
        ("free:noise3d:color3", "amplitude"),
    ] {
        let k = list.as_array().unwrap().iter().find(|k| k["kind"] == kind);
        let inputs = k.unwrap_or_else(|| panic!("no {kind}"))["inputs"].clone();
        let has = inputs.as_array().unwrap().iter().any(|p| p["name"] == port);
        assert!(has, "{kind} has no {port}");
    }
}

#[test]
fn deleting_a_node_takes_its_wires_and_hidden_nodes() {
    let (mut e, id) = editor();
    run_line(&mut e, id, "connect from:free:Noise.out.g to:free:Mix.bg.b").unwrap();
    run_line(&mut e, id, "delete nodes:{free:Noise}").unwrap();
    assert_eq!(e.history.undo.last().unwrap().label, "Delete Node Noise");
    let d = doc(&e);
    check_valid(&d);
    assert!(d.element("Noise").is_none());
    assert!(d.all("extract").next().is_none() && d.all("combine3").next().is_none());
    assert_eq!(value(&d, "Mix", "bg").as_deref(), Some("0.1, 0.2, 0.3"));
    assert!(graph(&e).text.contains("<!-- keep me -->"));
    // Several at once, a group among them, and one that feeds another.
    run_line(&mut e, id, "delete nodes:{free:Mix,group:Rough,free:Times}").unwrap();
    let d = doc(&e);
    check_valid(&d);
    let names: Vec<&str> = d.elements.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["Fine", "Surface", "M"]);
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(graph(&e).text, GRAPH);
}

#[test]
fn an_unplugged_surface_stays() {
    let (mut e, id) = editor();
    run_line(&mut e, id, "disconnect to:level:output.surfaceshader").unwrap();
    assert!(doc(&e).element("Surface").is_some());
    assert!(!graph(&e).unsupported().is_empty(), "and the graph says so");
}

#[test]
fn moving_a_node_leaves_the_picture_alone() {
    let (mut e, id) = editor();
    let before = e.scene.shader_tree.clone();
    run_line(
        &mut e,
        id,
        "place nodes:{free:Noise,level:output} along:{220,-440} across:{60,0}",
    )
    .unwrap();
    let d = doc(&e);
    assert_eq!(d.element("Noise").unwrap().attrs["xpos"], "1");
    assert_eq!(d.element("M").unwrap().attrs["xpos"], "-2");
    let after = &e.scene.shader_tree;
    assert!(before != *after && before.same_picture(after));
    // A value does change it.
    run_line(&mut e, id, "set port:free:Mix.mix value:0.9").unwrap();
    assert!(!before.same_picture(&e.scene.shader_tree));
}

#[test]
fn a_refused_edit_says_why_and_changes_nothing() {
    let (mut e, id) = editor();
    let steps = e.history.undo.len();
    let scene = e.scene.clone();
    for (line, why) in [
        (
            "connect from:free:Times.out to:free:Mix.fg",
            "That wire would make a loop",
        ),
        (
            "connect from:free:Mix.out.r to:free:Mix.mix",
            "That wire would make a loop",
        ),
        (
            "connect from:free:Noise.out to:free:Surface.coat_weight",
            "A color3 output can't drive a float input",
        ),
        (
            "connect from:free:Fine.out to:free:Mix.fg",
            "A float output can't drive a color3 input",
        ),
        (
            "connect from:free:Gone.out to:free:Mix.mix",
            "There's no node free:Gone on this level",
        ),
        (
            "connect from:free:Fine.out to:free:Gone.mix",
            "There's no node free:Gone on this level",
        ),
        (
            "connect from:free:Fine.uot to:free:Mix.mix",
            "Fine has no output uot",
        ),
        (
            "connect from:free:Fine.out to:free:Mix.mxi",
            "Mix has no input mxi",
        ),
        (
            "connect from:level:output.out to:free:Mix.mix",
            "M is where the graph ends: nothing comes out of it",
        ),
        ("disconnect to:free:Mix.bg", "Mix's bg has no wire"),
        (
            "disconnect to:{free:Mix.fg,free:Mix.bg}",
            "Mix's bg has no wire",
        ),
        (
            "delete nodes:{free:Noise,level:output}",
            "M is where the graph ends, so it stays",
        ),
        (
            "place nodes:{free:Noise} along:{1,2} across:{1,2}",
            "Give one along and one across per node",
        ),
    ] {
        assert_eq!(run_line(&mut e, id, line).unwrap_err(), why, "{line}");
        assert_eq!(e.history.undo.len(), steps, "{line}");
        assert!(e.scene == scene, "{line}");
    }
    let why = run_line(&mut e, id, "connect from:free:Fine.out to:free:Mix.fg.r").unwrap_err();
    assert!(why.contains("cut it to wire its parts"), "{why}");
}

#[test]
fn can_connect_gives_the_edits_own_answer() {
    let (e, id) = editor();
    let ask = |from: &str, to: &str| {
        let args = json!({ "level": format!("mtlx:{id}"), "from": from, "to": to });
        can_connect(&e, args.as_object().unwrap()).unwrap().unwrap()
    };
    let yes = ask("free:Noise.out", "free:Mix.bg");
    assert_eq!(yes["ok"], true);
    assert_eq!(
        yes["line"],
        format!("operandi.graph.connect level:mtlx:{id} from:free:Noise.out to:free:Mix.bg")
    );
    let no = ask("free:Times.out", "free:Mix.bg");
    assert_eq!(no["reason"], "That wire would make a loop");
}

#[test]
fn the_inside_of_a_group_wires_to_its_own_ports() {
    let (mut e, id) = editor();
    let inside = |e: &mut Editor, rest: &str| {
        let (verb, args) = rest.split_once(' ').unwrap();
        let line = format!("operandi.graph.{verb} level:mtlxgroup:{id}-n0 {args}");
        let done = crate::command_line::run_line(e, &line).expect("a command");
        done.map(|_| ()).map_err(|why| format!("{line}: {why}"))
    };
    let sum = |e: &Editor| {
        doc(e)
            .element("Rough")
            .unwrap()
            .child("Sum")
            .unwrap()
            .clone()
    };
    let out = |e: &Editor| doc(e).element("Rough").unwrap().outputs[0].clone();
    inside(&mut e, "connect from:level:input.base to:free:Sum.in2").unwrap();
    let in2 = sum(&e).input("in2").cloned().unwrap();
    assert_eq!(
        (in2.interfacename.as_deref(), in2.value),
        (Some("base"), None)
    );
    inside(&mut e, "disconnect to:free:Sum.in2").unwrap();
    assert_eq!(graph(&e).text, GRAPH);
    // A new node inside, and a wire to the group's output.
    inside(&mut e, "add kind:constant:float").unwrap();
    let name = e.command_note.clone().unwrap().replace("Added free:", "");
    inside(
        &mut e,
        &format!("connect from:free:{name}.out to:level:output.out"),
    )
    .unwrap();
    assert_eq!(out(&e).nodename, Some(name));
    assert!(graph(&e).unsupported().is_empty());
    inside(&mut e, "disconnect to:level:output.out").unwrap();
    assert_eq!(out(&e).nodename, None);
    for rest in [
        "delete nodes:{level:output}",
        "place nodes:{level:input} along:1 across:1",
        "connect from:free:Sum.out to:level:input.base",
        "connect from:level:output.out to:free:Sum.in1",
        "connect from:free:Sum.out to:level:output.gone",
        "connect from:free:Mix.out to:level:output.out",
        "connect from:level:input.base to:level:output.out",
    ] {
        let before = graph(&e).text.clone();
        inside(&mut e, rest).unwrap_err();
        assert_eq!(graph(&e).text, before, "{rest}");
    }
}

/// A file can wire a group's input without giving it a value, and have an
/// output of its own at the top.
#[test]
fn a_group_input_without_a_value_gets_one_when_its_wire_goes() {
    let (mut e, id) = editor();
    let text = GRAPH
        .replace(
            r#"name="base" type="float" value="0.4""#,
            r#"name="base" type="float" nodename="Fine""#,
        )
        .replace(
            "</materialx>",
            "  <output name=\"extra\" type=\"float\" nodename=\"Fine\" />\n</materialx>",
        );
    let tree = &mut e.scene.shader_tree.node_graphs.graphs[0];
    let old = tree.materialx.clone().unwrap();
    let source = crate::materialx::source::Source::parse(&text).unwrap();
    tree.materialx = Some(old.with_source(&source).unwrap());
    run_line(&mut e, id, "disconnect to:group:Rough.base").unwrap();
    // Add's in1 starts at 0.
    assert_eq!(value(&doc(&e), "Rough", "base").as_deref(), Some("0.0"));
    e.dispatch(Command::Undo).unwrap();
    run_line(&mut e, id, "delete nodes:{free:Fine}").unwrap();
    assert_eq!(value(&doc(&e), "Rough", "base").as_deref(), Some("0.0"));
    assert!(!graph(&e).text.contains("Fine"));
}

/// NG-311d: a move by hand keeps how wide each node was, for the drawing
/// only.
#[test]
fn arranging_keeps_places_and_widths_and_the_picture() {
    use crate::nodes::graph_layer_edit::{Gesture, GraphEdit};
    let (mut e, id) = editor();
    let before = e.scene.shader_tree.clone();
    let at = |name: &str| crate::materialx::source::NodeAt::top(name);
    let edit = ShaderTreeEdit::Graph {
        graph: id,
        edit: GraphEdit::Arrange(vec![
            (at("Noise"), [1., 0.5], 0.8),
            (at("Mix"), [2., 0.], 1.25),
        ]),
        gesture: Gesture::Once,
    };
    e.dispatch(Command::ShaderTree(edit)).unwrap();
    assert!(before.same_picture(&e.scene.shader_tree));
    check_valid(&doc(&e));
    let address = crate::nodes::mtlx_graph::Address {
        graph: id,
        path: vec![],
    };
    let level = crate::nodes::mtlx_graph::build(&e.scene.shader_tree, &address).unwrap();
    let widths: Vec<_> = (level.placed_widths.iter())
        .map(|(k, w)| (k.to_string(), *w))
        .collect();
    let expected = [("free:Mix".to_string(), 275.), ("free:Noise".into(), 176.)];
    assert_eq!(widths, expected);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(graph(&e).text, GRAPH);
}
