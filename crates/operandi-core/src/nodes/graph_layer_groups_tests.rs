//! Groups in a Node Material's graph (J8), mostly through their commands.
use super::*;
use crate::materialx::cycles::{Translated, translate};
use crate::materialx::doc::Document;
use crate::materialx::source::Source;
use crate::node_graph::MaterialXGraph;
use crate::nodes::graph_layer_commands::tests::{
    GRAPH, check_valid, doc, editor, graph, run_line, source, value,
};
use crate::nodes::graph_layer_edit::GraphEdit;
use crate::{Command, Editor};
use std::path::Path;

/// What Cycles is given: the same before and after when the picture is.
/// The nodes' names say nothing about it.
fn render(d: &Document) -> Translated {
    let mut out = translate(d, Some("M"), Path::new("/pictures")).unwrap();
    for n in &mut out.graph.nodes {
        n.name.clear();
    }
    out
}

/// Runs a line and checks that the picture stays.
fn quietly(e: &mut Editor, id: u64, line: &str) {
    let before = render(&doc(e));
    run_line(e, id, line).unwrap_or_else(|why| panic!("{line}: {why}"));
    check_valid(&doc(e));
    assert_eq!(render(&doc(e)), before, "{line}\n{}", graph(e).text);
}

#[test]
fn grouping_keeps_the_render_and_ungrouping_gives_the_graph_back() {
    let (mut e, id) = editor();
    quietly(&mut e, id, "group nodes:{free:Mix,free:Times}");
    assert_eq!(e.command_note.as_deref(), Some("Added group:Group"));
    assert_eq!(e.history.undo.last().unwrap().label, "Group");
    let d = doc(&e);
    let g = d.element("Group").unwrap();
    assert_eq!(g.inputs.len(), 1, "one wire comes in");
    assert_eq!(g.inputs[0].nodename.as_deref(), Some("Noise"));
    assert_eq!(
        source(&d, "Surface", "base_color"),
        Some(("Group".into(), Some("out".into())))
    );
    quietly(&mut e, id, "ungroup group:group:Group");
    assert_eq!(graph(&e).text, GRAPH, "as it was, to the letter");
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(graph(&e).text, GRAPH);
}

#[test]
fn one_input_serves_every_member_that_reads_the_same_output() {
    let (mut e, id) = editor();
    run_line(&mut e, id, "connect from:free:Noise.out to:free:Times.in2").unwrap();
    run_line(&mut e, id, "connect from:free:Fine.out to:free:Mix.mix").unwrap();
    quietly(&mut e, id, "group nodes:{free:Mix,free:Times} name:Paint");
    let d = doc(&e);
    let g = d.element("Paint").unwrap();
    let names: Vec<&str> = g.inputs.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["fg", "mix"]);
    // Unplugged, an input has the value its node had.
    run_line(&mut e, id, "disconnect to:group:Paint.mix").unwrap();
    assert_eq!(value(&doc(&e), "Paint", "mix").as_deref(), Some("0.3"));
}

#[test]
fn part_wires_go_into_the_group_with_their_nodes() {
    let (mut e, id) = editor();
    run_line(&mut e, id, "connect from:free:Noise.out.g to:free:Mix.bg.b").unwrap();
    run_line(
        &mut e,
        id,
        "connect from:free:Times.out.r to:free:Surface.coat_weight",
    )
    .unwrap();
    let before = graph(&e).text.clone();
    quietly(&mut e, id, "group nodes:{free:Mix,free:Times}");
    let d = doc(&e);
    let g = d.element("Group").unwrap();
    assert!(d.all("extract").count() == 1 && d.all("combine3").count() == 0);
    assert_eq!(g.children.len(), 4, "with a combine and an extract");
    assert!(g.input("bg_b").is_some(), "{:?}", g.inputs);
    assert_eq!(g.outputs.len(), 2);
    quietly(&mut e, id, "ungroup group:group:Group");
    let words = |t: &str| {
        let mut w: Vec<String> = t.lines().map(|l| l.trim().to_owned()).collect();
        w.sort();
        w
    };
    assert_eq!(words(&graph(&e).text), words(&before));
}

#[test]
fn an_imported_group_opens_up_with_its_values_names_and_comments() {
    let (mut e, id) = editor();
    // A node beside the group has the name of one inside, and the group
    // reads colours and pictures its own way.
    let text = GRAPH
        .replace(
            r#"<nodegraph name="Rough">"#,
            r#"<constant name="Sum" type="float" />
  <nodegraph name="Rough" colorspace="srgb_texture" fileprefix="maps/">
    <!-- inside -->
    <image name="Map" type="color3"><input name="file" type="filename" value="a.png" /></image>
    <luminance name="Grey" type="color3"><input name="in" type="color3" nodename="Map" /></luminance>
    <extract name="Red" type="float"><input name="in" type="color3" nodename="Grey" /><input name="index" type="integer" value="0" /></extract>"#,
        )
        .replace(
            r#"<input name="in2" type="float" value="0.1" />"#,
            r#"<input name="in2" type="float" nodename="Red" />"#,
        );
    let stored = &mut e.scene.shader_tree.node_graphs.graphs[0];
    let old = stored.materialx.clone().unwrap();
    stored.materialx = Some(old.with_source(&Source::parse(&text).unwrap()).unwrap());
    quietly(&mut e, id, "ungroup group:group:Rough");
    let d = doc(&e);
    assert!(d.element("Rough").is_none());
    assert_eq!(value(&d, "Sum2", "in1").as_deref(), Some("0.4"));
    assert_eq!(
        source(&d, "Surface", "specular_roughness"),
        Some(("Sum2".into(), None))
    );
    assert!(graph(&e).text.contains("<!-- inside -->"));
}

#[test]
fn a_moved_group_takes_its_nodes_along() {
    let (mut e, id) = editor();
    for (node, along) in [("Mix", 440), ("Times", 880)] {
        let line = format!("place nodes:{{free:{node}}} along:{along} across:0");
        run_line(&mut e, id, &line).unwrap();
    }
    run_line(&mut e, id, "group nodes:{free:Mix,free:Times}").unwrap();
    assert_eq!(doc(&e).element("Group").unwrap().attrs["xpos"], "3");
    run_line(&mut e, id, "place nodes:{group:Group} along:660 across:120").unwrap();
    run_line(&mut e, id, "ungroup group:group:Group").unwrap();
    let d = doc(&e);
    let at = |n: &str| {
        let a = &d.element(n).unwrap().attrs;
        (a["xpos"].clone(), a["ypos"].clone())
    };
    assert_eq!(at("Mix"), ("2".into(), "1".into()));
    assert_eq!(at("Times"), ("4".into(), "1".into()));
}

#[test]
fn a_group_and_its_ports_can_be_renamed_and_moved() {
    let (mut e, id) = editor();
    quietly(&mut e, id, "groupRename group:group:Rough name:Wear");
    quietly(
        &mut e,
        id,
        "groupPortSet group:group:Wear port:base name:amount",
    );
    quietly(
        &mut e,
        id,
        "groupPortSet group:group:Wear port:out name:rough",
    );
    let d = doc(&e);
    assert_eq!(
        source(&d, "Surface", "specular_roughness"),
        Some(("Wear".into(), Some("rough".into())))
    );
    quietly(
        &mut e,
        id,
        "groupPortAdd group:group:Wear feeds:free:Sum.in2 name:more",
    );
    assert_eq!(value(&doc(&e), "Wear", "more").as_deref(), Some("0.1"));
    quietly(
        &mut e,
        id,
        "groupPortSet group:group:Wear port:more index:0",
    );
    let d = doc(&e);
    let names: Vec<&str> = d
        .element("Wear")
        .unwrap()
        .inputs
        .iter()
        .map(|p| &*p.name)
        .collect();
    assert_eq!(names, ["more", "amount"]);
}

#[test]
fn a_port_comes_with_its_wires_and_goes_with_them() {
    let (mut e, id) = editor();
    let steps = e.history.undo.len();
    run_line(
        &mut e,
        id,
        "groupPortAdd group:group:Rough source:free:Fine.out feeds:free:Sum.in2",
    )
    .unwrap();
    assert_eq!(e.history.undo.len(), steps + 1);
    let d = doc(&e);
    check_valid(&d);
    let g = d.element("Rough").unwrap();
    assert_eq!(g.input("in2_").map(|_| ()), None);
    let port = &g.inputs[1];
    assert_eq!(
        (port.ty.as_str(), port.nodename.as_deref()),
        ("float", Some("Fine"))
    );
    let fed = g.child("Sum").unwrap().input("in2").unwrap();
    assert_eq!(fed.interfacename.as_deref(), Some(&*port.name));
    // Off again: the node has its own value back.
    let line = format!("groupPortRemove group:group:Rough port:{}", port.name);
    run_line(&mut e, id, &line).unwrap();
    assert_eq!(graph(&e).text, GRAPH);
    // An output, wired on both sides.
    run_line(
        &mut e,
        id,
        "groupPortAdd group:group:Rough side:output name:sum source:free:Sum.out targets:free:Mix.mix",
    )
    .unwrap();
    let d = doc(&e);
    check_valid(&d);
    assert_eq!(
        source(&d, "Mix", "mix"),
        Some(("Rough".into(), Some("sum".into())))
    );
    run_line(&mut e, id, "groupPortRemove group:group:Rough port:sum").unwrap();
    assert_eq!(graph(&e).text, GRAPH);
    // Removing an input nothing is wired to leaves its value inside.
    quietly(&mut e, id, "groupPortRemove group:group:Rough port:base");
    // An unwired one needs its type.
    run_line(
        &mut e,
        id,
        "groupPortAdd group:group:Rough name:spare type:color3",
    )
    .unwrap();
    assert_eq!(
        value(&doc(&e), "Rough", "spare").as_deref(),
        Some("0, 0, 0")
    );
}

#[test]
fn a_refused_group_edit_says_why_and_changes_nothing() {
    let (mut e, id) = editor();
    let (steps, scene) = (e.history.undo.len(), e.scene.clone());
    for (line, why) in [
        (
            "group nodes:{free:Mix}",
            "Select two or more nodes to group",
        ),
        (
            "group nodes:{free:Mix,free:Mix}",
            "Select two or more nodes to group",
        ),
        (
            "group nodes:{free:Mix,group:Rough}",
            "MaterialX has no groups inside groups: ungroup Rough first",
        ),
        (
            "group nodes:{free:Mix,free:Surface}",
            "Surface stays outside groups, where every renderer looks for it",
        ),
        (
            "group nodes:{free:Mix,level:output}",
            "M stays outside groups, where every renderer looks for it",
        ),
        (
            "group nodes:{free:Noise,free:Times}",
            "Mix sits between those nodes: add it to the group too",
        ),
        (
            "group nodes:{free:Mix,free:Times} name:Fine",
            "This level already has something called Fine",
        ),
        (
            "ungroup group:free:Mix",
            "A group is group:<name>, not free:Mix",
        ),
        (
            "ungroup group:group:Gone",
            "There's no node group:Gone on this level",
        ),
        (
            "ungroup group:group:Mix",
            "There's no group Mix on this level",
        ),
        (
            "groupPortAdd group:group:Rough",
            "Give the port's type, or what it is wired to",
        ),
        (
            "groupPortAdd group:group:Rough type:surfaceshader",
            "A group can't have a surfaceshader port",
        ),
        (
            "groupPortAdd group:group:Rough name:Sum type:float",
            "Rough already has something called Sum inside",
        ),
        (
            "groupPortAdd group:group:Rough source:free:Noise.out feeds:free:Sum.in2",
            "A color3 output can't drive a float input",
        ),
        (
            "groupPortRemove group:group:Rough port:gone",
            "Rough has no port gone",
        ),
    ] {
        assert_eq!(run_line(&mut e, id, line).unwrap_err(), why, "{line}");
        assert_eq!(e.history.undo.len(), steps, "{line}");
        assert!(e.scene == scene, "{line}");
    }
    let line = format!("operandi.graph.group level:mtlxgroup:{id}-n0 nodes:{{free:Sum,free:Sum}}");
    let why = crate::command_line::run_line(&mut e, &line)
        .unwrap()
        .unwrap_err();
    assert_eq!(why, "MaterialX has no groups inside groups");
}

/// Every example material looks the same with all its loose nodes in one
/// group, and with all its groups opened.
#[test]
fn every_example_renders_the_same_grouped_and_ungrouped() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/materialx-examples");
    let (mut grouped, mut opened) = (0, 0);
    for folder in std::fs::read_dir(dir).unwrap().flatten() {
        let Ok(files) = std::fs::read_dir(folder.path()) else {
            continue;
        };
        for file in files.flatten().map(|f| f.path()) {
            if file.extension().is_none_or(|x| x != "mtlx") {
                continue;
            }
            let text = std::fs::read_to_string(&file).unwrap();
            let d = crate::materialx::doc::parse(&text).unwrap();
            for m in d.all("surfacematerial") {
                let made = crate::materialx::graph::preset(&d, Some(&m.name), &folder.path());
                let Ok((preset, _)) = made else { continue };
                let graph = &preset.scene.shader_tree.node_graphs.graphs[0];
                let (g, o) = round_trip(graph.materialx.as_ref().unwrap());
                grouped += g;
                opened += o;
            }
        }
    }
    assert!(
        grouped >= 5 && opened >= 5,
        "{grouped} grouped, {opened} opened"
    );
}

fn round_trip(start: &MaterialXGraph) -> (usize, usize) {
    let picture = |g: &MaterialXGraph| {
        let folder = Path::new(&g.folder);
        translate(&g.document().unwrap(), Some(&g.material), folder).unwrap()
    };
    let before = picture(start);
    let mut now = start.clone();
    let mut opened = 0;
    let groups = |g: &MaterialXGraph| -> Vec<String> {
        let d = g.document().unwrap();
        let all = d.all("nodegraph");
        all.filter(|e| !e.attrs.contains_key("nodedef"))
            .map(|e| e.name.clone())
            .collect()
    };
    for name in groups(&now) {
        let (next, _) = now
            .edited_by(&GraphEdit::Ungroup(NodeAt::top(&name)))
            .unwrap();
        check_valid(&next.document().unwrap());
        assert_eq!(
            picture(&next),
            before,
            "{name} opened in {}",
            start.material
        );
        now = next;
        opened += 1;
    }
    let d = now.document().unwrap();
    let nodes: Vec<NodeAt> = d
        .elements
        .iter()
        .filter(|e| !e.ty.is_empty() && !e.ty.ends_with("shader") && e.ty != "material")
        .filter(|e| {
            !matches!(
                e.category.as_str(),
                "nodedef" | "typedef" | "geompropdef" | "output"
            )
        })
        .map(|e| NodeAt::top(&e.name))
        .collect();
    if nodes.len() < MIN_NODES {
        return (0, opened);
    }
    let group = GraphEdit::Group { nodes, name: None };
    let (next, _) = now.edited_by(&group).unwrap();
    check_valid(&next.document().unwrap());
    assert_eq!(picture(&next), before, "{} grouped", start.material);
    (1, opened)
}
