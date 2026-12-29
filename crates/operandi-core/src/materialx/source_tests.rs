//! Edits of a stored graph change what they name and nothing else (J1).
use super::*;
use crate::materialx::{doc, export};
use crate::node_graph::MaterialXGraph;
use crate::shader_tree::NodeKind;
use crate::{Command, Editor};

/// A graph with everything the plain writer would lose: a comment, slider
/// ranges, an unknown attribute, a surface that isn't wired up, odd spacing.
const FULL: &str = r#"<?xml version="1.0"?>
<!-- Made by hand -->
<materialx version='1.39' colorspace="lin_rec709"
           fancy="a &lt; b">
  <!-- the pattern -->
  <noise3d name="Noise" type="color3" xpos="-2.5" ypos="0.5">
    <input name="amplitude" type="vector3" value="0.5,0.5,0.5" uimin="0,0,0" uimax="1, 1, 1" doc="How &quot;strong&quot;" />
  </noise3d>


  <nodegraph name="Rough">
    <input name="base" type="float" value="0.4" uisoftmax="0.8"/>
    <add name="Sum" type="float">
      <input name="in1" type="float" interfacename="base"/><input name="in2" type="float" value="0.1"/>
    </add>
    <output name="out" type="float" nodename="Sum"/>
  </nodegraph>
  <open_pbr_surface name="Shown" type="surfaceshader">
    <input name="base_color" type="color3" nodename="Noise" />
    <input name="specular_roughness" type="float" nodegraph="Rough" output="out" />
  </open_pbr_surface>
  <open_pbr_surface name="Spare" type="surfaceshader" xpos="4" ypos="4">
    <input name="base_metalness" type="float" value="1" />
  </open_pbr_surface>
  <surfacematerial name="M" type="material">
    <input name="surfaceshader" type="surfaceshader" nodename="Shown" />
  </surfacematerial>
</materialx>
<!-- the end -->
"#;

fn editor(text: &str) -> (Editor, crate::shader_tree::NodeId) {
    editor_in(text, Path::new("/pictures"))
}

/// A scene with `text` imported as a graph layer, and that layer's group.
fn editor_in(text: &str, folder: &Path) -> (Editor, crate::shader_tree::NodeId) {
    let doc = doc::parse(text).unwrap();
    let (preset, _) =
        crate::materialx::import::preset_from_text(&doc, text, None, folder, &|_| Some((2, 2)))
            .unwrap();
    let mut e = Editor::default();
    e.dispatch(Command::InsertMaterialPreset {
        preset: Box::new(preset),
        beside: None,
    })
    .unwrap();
    let nodes = &e.scene.shader_tree.nodes;
    let layer = nodes
        .iter()
        .find(|n| matches!(n.kind, NodeKind::NodeMaterial(_)))
        .expect("a graph layer");
    let group = layer.parent.unwrap();
    (e, group)
}

fn stored(e: &Editor) -> &MaterialXGraph {
    let graphs = &e.scene.shader_tree.node_graphs.graphs;
    graphs[0].materialx.as_ref().unwrap()
}

#[test]
fn the_text_comes_back_as_it_was() {
    let mut texts = vec![
        FULL.to_string(),
        FULL.replace('\n', "\r\n"),
        "\u{feff}<materialx/>".to_string(),
        "<materialx version=\"1.39\"><a name=\"é &amp; &#x41;\"></a ></materialx>".to_string(),
        "<materialx><!-- <b> --><?x > ?><![CDATA[<c>]]></materialx>\n\n".to_string(),
    ];
    // Every library file bundled with Operandi, 1.6 MB of them.
    let library = Path::new(env!("CARGO_MANIFEST_DIR")).join("materialx");
    for f in std::fs::read_dir(library).unwrap() {
        let path = f.unwrap().path();
        if path.extension().is_some_and(|x| x == "mtlx") {
            texts.push(std::fs::read_to_string(path).unwrap());
        }
    }
    assert!(texts.len() > 10);
    for t in texts {
        assert_eq!(Source::parse(&t).unwrap().text(), t);
    }
}

#[test]
fn text_that_is_not_materialx_is_refused() {
    for bad in [
        "",
        "<materialx",
        "<other/>",
        "<materialx><a></b></materialx>",
    ] {
        assert!(Source::parse(bad).is_err(), "{bad}");
    }
    let deep = format!(
        "<materialx>{}{}</materialx>",
        "<a>".repeat(100),
        "</a>".repeat(100)
    );
    let err = Source::parse(&deep).unwrap_err();
    assert!(err.contains("too deeply"), "{err}");
}

#[test]
fn attribute_values_read_as_the_xml_reader_reads_them() {
    let text = "<materialx version=\"1.39\"><a name=\"n\" type='x \"&#65;&#x42;&lt;&gt;&apos;&quot;&amp;amp; é\ta\r\nb'/></materialx>";
    let read = doc::parse(text).unwrap().elements[0].ty.clone();
    let source = Source::parse(text).unwrap();
    let el = source.node(&NodeAt::top("n")).unwrap();
    assert_eq!(el.attr("type"), Some(read));
}

#[test]
fn a_value_changed_and_changed_back_gives_the_same_text() {
    let cases = [
        (NodeAt::top("Noise"), "amplitude", "vector3", "0.5,0.5,0.5"),
        (NodeAt::top("Spare"), "base_metalness", "float", "1"),
        (NodeAt::inside("Rough", "Sum"), "in2", "float", "0.1"),
    ];
    for (node, input, ty, old) in cases {
        let mut s = Source::parse(FULL).unwrap();
        s.set_value(&node, input, ty, "0.25").unwrap();
        let changed = s.text();
        // One attribute value is all that differs.
        let differ = FULL.lines().zip(changed.lines()).filter(|(a, b)| a != b);
        assert_eq!(differ.count(), 1, "{changed}");
        assert_eq!(FULL.lines().count(), changed.lines().count());
        s.set_value(&node, input, ty, old).unwrap();
        assert_eq!(s.text(), FULL);
    }
}

#[test]
fn an_input_that_was_not_set_comes_and_goes_without_a_trace() {
    let mut s = Source::parse(FULL).unwrap();
    let node = NodeAt::top("Shown");
    s.set_value(&node, "coat_weight", "float", "0.5").unwrap();
    let text = s.text();
    assert!(
        text.contains(
            "output=\"out\" />\n    <input name=\"coat_weight\" type=\"float\" value=\"0.5\" />\n  </open"
        ),
        "{text}"
    );
    s.reset_value(&node, "coat_weight", None).unwrap();
    assert_eq!(s.text(), FULL);
    // A node with no inputs yet opens up, and closes again.
    let small =
        "<materialx version=\"1.39\">\n  <noise3d name=\"N\" type=\"float\" />\n</materialx>";
    let mut s = Source::parse(small).unwrap();
    s.set_value(&NodeAt::top("N"), "pivot", "float", "0.5")
        .unwrap();
    assert!(
        s.text().contains(
            "<noise3d name=\"N\" type=\"float\">\n    <input name=\"pivot\" type=\"float\" value=\"0.5\" />\n  </noise3d>"
        ),
        "{}",
        s.text()
    );
    s.reset_value(&NodeAt::top("N"), "pivot", None).unwrap();
    assert_eq!(s.text(), small);
}

#[test]
fn an_input_keeps_what_else_it_says_when_its_value_is_reset() {
    let mut s = Source::parse(FULL).unwrap();
    let node = NodeAt::top("Noise");
    s.reset_value(&node, "amplitude", Some("1, 1, 1")).unwrap();
    let input = s.node(&node).unwrap().port("input", "amplitude").unwrap();
    assert_eq!(input.attr("value").as_deref(), Some("1, 1, 1"));
    assert_eq!(input.attr("uimax").as_deref(), Some("1, 1, 1"));
    let node = NodeAt::top("Shown");
    s.set_value(&node, "base_color", "color3", "1, 0, 0")
        .unwrap();
    let input = s.node(&node).unwrap().port("input", "base_color").unwrap();
    assert_eq!(input.attr("nodename").as_deref(), Some("Noise"));
    assert!(s.reset_value(&NodeAt::top("Gone"), "a", None).is_err());
}

#[test]
fn a_picture_path_is_not_read_with_a_prefix_from_further_up() {
    let text = r#"<materialx version="1.39" fileprefix="tex/">
  <image name="a" type="color3" fileprefix="sub/"><input name="file" type="filename" value="a.png"/></image>
  <image name="b" type="color3"><input name="file" type="filename" value="b.png"/></image>
</materialx>"#;
    let mut s = Source::parse(text).unwrap();
    s.set_value(&NodeAt::top("b"), "file", "filename", "new.png")
        .unwrap();
    let doc = doc::parse(&s.text()).unwrap();
    let folder = Path::new("/p");
    let pictures = crate::materialx::pictures(&doc, folder);
    assert_eq!(
        pictures,
        [folder.join("tex/sub/a.png"), folder.join("new.png")]
    );
}

#[test]
fn an_unplugged_surface_survives_import_an_edit_save_and_reopen() {
    let (mut e, _) = editor(FULL);
    assert_eq!(stored(&e).text, FULL, "import keeps the file's text");
    // Unplug the surface that shows: nothing is wired to the material now.
    let mut s = Source::parse(FULL).unwrap();
    s.node_mut(&NodeAt::top("M"))
        .unwrap()
        .remove(|e| e.name() == "surfaceshader");
    let edited = stored(&e).with_source(&s).unwrap();
    assert!(!edited.unsupported().is_empty(), "it can't render");
    e.scene.shader_tree.node_graphs.graphs[0].materialx = Some(edited);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.opscene");
    crate::persistence::save(&path, &e.scene).unwrap();
    let back = crate::persistence::load(&path).unwrap();
    let text = &back.shader_tree.node_graphs.graphs[0]
        .materialx
        .as_ref()
        .unwrap()
        .text;
    assert_eq!(*text, s.text());
    let doc = doc::parse(text).unwrap();
    assert!(doc.element("Shown").is_some() && doc.element("Spare").is_some());
}

#[test]
fn a_graph_exported_and_imported_again_is_the_same_graph() {
    // A graph simple enough to be plain layers stays a graph too.
    let simple = "<?xml version=\"1.0\"?>\n<materialx version=\"1.39\">\n  <open_pbr_surface name=\"S\" type=\"surfaceshader\" xpos=\"0\" ypos=\"0\">\n    <input name=\"base_color\" type=\"color3\" value=\"0.2, 0.4, 0.6\" />\n  </open_pbr_surface>\n  <surfacematerial name=\"M\" type=\"material\">\n    <input name=\"surfaceshader\" type=\"surfaceshader\" nodename=\"S\" />\n  </surfacematerial>\n</materialx>\n";
    let dir = tempfile::tempdir().unwrap();
    for text in [FULL, simple] {
        let (mut e, group) = editor(FULL);
        let graph = stored(&e).with_source(&Source::parse(text).unwrap());
        e.scene.shader_tree.node_graphs.graphs[0].materialx = Some(graph.unwrap());
        let path = dir.path().join("out.mtlx");
        assert_eq!(
            super::super::export(&e.scene, group, &path).unwrap(),
            Vec::<String>::new()
        );
        let (back, _) = super::super::material_preset(&path, None, &|_| None).unwrap();
        let graphs = &back.scene.shader_tree.node_graphs.graphs;
        assert_eq!(graphs.len(), 1, "a graph again");
        assert_eq!(graphs[0].materialx.as_ref().unwrap().text, text);
    }
}

#[test]
fn pictures_still_resolve_after_export_to_another_folder() {
    let text = r#"<materialx version="1.39" fileprefix="maps/">
  <!-- two pictures -->
  <image name="here" type="color3"><input name="file" type="filename" value="a.png" colorspace="srgb_texture"/></image>
  <image name="far" type="color3"><input name="file" type="filename" value="../../b.png"/></image>
  <noise3d name="n" type="color3"/>
  <multiply name="m" type="color3"><input name="in1" type="color3" nodename="here"/><input name="in2" type="color3" nodename="n"/></multiply>
  <mix name="x" type="color3"><input name="fg" type="color3" nodename="m"/><input name="bg" type="color3" nodename="far"/></mix>
  <open_pbr_surface name="s" type="surfaceshader"><input name="base_color" type="color3" nodename="x"/></open_pbr_surface>
  <surfacematerial name="M" type="material"><input name="surfaceshader" type="surfaceshader" nodename="s"/></surfacematerial>
</materialx>"#;
    let from = Path::new("/project/materials");
    let (e, group) = editor_in(text, from);
    let to = Path::new("/project");
    let (out, _) = export::covering_graph(&e.scene, group, to)
        .unwrap()
        .unwrap();
    assert!(out.contains("<!-- two pictures -->"));
    assert!(
        out.contains(r#"value="materials/maps/a.png" colorspace="srgb_texture"/>"#),
        "{out}"
    );
    let files = |t: &str, folder: &Path| -> Vec<std::path::PathBuf> {
        crate::materialx::pictures(&doc::parse(t).unwrap(), folder)
    };
    assert_eq!(files(&out, to), files(text, from));
    // The folder it came from: only the mark is new.
    let (same, _) = export::covering_graph(&e.scene, group, from)
        .unwrap()
        .unwrap();
    let mut s = Source::parse(&same).unwrap();
    s.take_graph_mark();
    assert_eq!(s.text(), stored(&e).text);
}

#[test]
fn one_material_of_several_leaves_the_others_behind() {
    let two = FULL.replace(
        "</materialx>",
        "  <noise3d name=\"Theirs\" type=\"color3\"/>
  <open_pbr_surface name=\"Other\" type=\"surfaceshader\"><input name=\"base_color\" type=\"color3\" nodename=\"Theirs\"/></open_pbr_surface>
  <surfacematerial name=\"Second\" type=\"material\"><input name=\"surfaceshader\" type=\"surfaceshader\" nodename=\"Other\"/></surfacematerial>
  <look name=\"L\"><materialassign name=\"a\" material=\"Second\" geom=\"*\"/></look>
</materialx>",
    );
    let (e, _) = editor(&two);
    let doc = stored(&e).document().unwrap();
    let names: Vec<&str> = doc.elements.iter().map(|x| x.name.as_str()).collect();
    assert_eq!(names, ["Noise", "Rough", "Shown", "M"]);
    assert!(stored(&e).text.contains("<!-- the pattern -->"));
}
