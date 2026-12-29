//! A MaterialX graph's text is read once, however many copies of the scene
//! hold it, and an edit never sees the reading of the text it replaced.
use crate::materialx::source::{NodeAt, Source};
use crate::node_graph::{FlatValue, MaterialXGraph};
use std::path::Path;
use std::sync::Arc;

fn text(roughness: f64) -> String {
    format!(
        r#"<materialx version="1.39">
  <image name="picture" type="color3">
    <input name="file" type="filename" value="wood.png" />
  </image>
  <open_pbr_surface name="s" type="surfaceshader">
    <input name="base_color" type="color3" nodename="picture" />
    <input name="specular_roughness" type="float" value="{roughness}" />
  </open_pbr_surface>
  <surfacematerial name="M" type="material">
    <input name="surfaceshader" type="surfaceshader" nodename="s" />
  </surfacematerial>
</materialx>"#
    )
}

fn graph() -> MaterialXGraph {
    MaterialXGraph::new("M", Path::new("/a"), text(0.25))
}

fn roughness(g: &MaterialXGraph) -> Option<FlatValue> {
    let flat = g.cycles_nodes().unwrap();
    let (surface, _) = flat.feeding("Surface").unwrap();
    flat.value(surface, "Roughness").cloned()
}

fn picture(g: &MaterialXGraph) -> String {
    let flat = g.cycles_nodes().unwrap();
    flat.nodes
        .iter()
        .flat_map(|n| &n.values)
        .find_map(|(socket, v)| match v {
            FlatValue::Text(t) if socket == "Filename" => Some(t.replace('\\', "/")),
            _ => None,
        })
        .unwrap()
}

#[test]
fn copies_share_one_reading() {
    let g = graph();
    // Copied before anything read it, as a render's snapshot is.
    let copy = g.clone();
    assert!(Arc::ptr_eq(
        &g.document().unwrap(),
        &copy.document().unwrap()
    ));
    assert!(Arc::ptr_eq(
        &g.cycles_nodes().unwrap(),
        &copy.cycles_nodes().unwrap()
    ));
    assert!(Arc::ptr_eq(&g.shown().unwrap(), &copy.shown().unwrap()));
}

#[test]
fn an_edit_is_the_graph_its_text_reads_as() {
    let before = graph();
    let was = roughness(&before);
    let new = text(0.75);
    let mut source = Source::parse(&text(0.25)).unwrap();
    source
        .set_value(&NodeAt::top("s"), "specular_roughness", "float", "0.75")
        .unwrap();
    let after = before.with_source(&source).unwrap();
    let read = MaterialXGraph::new("M", Path::new("/a"), new);
    assert_eq!(after, read);
    assert_eq!(after.document(), read.document());
    assert_eq!(after.cycles_nodes(), read.cycles_nodes());
    assert_ne!(roughness(&after), was);
    assert_eq!(roughness(&before), was, "undo's copy keeps its own");
}

#[test]
fn a_moved_folder_moves_the_pictures() {
    let mut g = graph();
    let copy = g.clone();
    assert_eq!(picture(&g), "/a/wood.png");
    g.set_folder("/b".into());
    assert_eq!(picture(&g), "/b/wood.png");
    assert_eq!(picture(&copy), "/a/wood.png");
}

#[test]
fn text_that_does_not_read_says_so_every_time() {
    let g = MaterialXGraph::new("M", Path::new(""), "<materialx".into());
    for _ in 0..2 {
        assert!(g.document().is_err() && g.cycles_nodes().is_err() && g.shown().is_err());
        assert_eq!(g.unsupported()[0].0, "M");
    }
}

/// The scene file's shape: the three fields, no wrapper, no readings.
#[test]
fn saves_as_it_always_has() {
    let g = graph();
    g.cycles_nodes().unwrap();
    let json = serde_json::to_string(&g).unwrap();
    let text = serde_json::to_string(&text(0.25)).unwrap();
    assert_eq!(
        json,
        format!(r#"{{"material":"M","folder":"/a","text":{text}}}"#)
    );
    assert_eq!(serde_json::from_str::<MaterialXGraph>(&json).unwrap(), g);
}
