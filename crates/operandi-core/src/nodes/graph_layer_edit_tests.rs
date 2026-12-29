//! Value edits of a Node Material's graph, their undo and their refusals (J3).
use super::*;
use crate::shader_tree::ShaderTreeEdit;
use crate::{Command, Editor};
use std::path::Path;

const GRAPH: &str = r#"<?xml version="1.0"?>
<materialx version="1.39">
  <!-- keep me -->
  <noise3d name="Noise" type="color3">
    <input name="amplitude" type="vector3" value="0.5,0.5,0.5" uimax="2, 2, 2" />
  </noise3d>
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
    <input name="mix" type="float" value="0.3" />
  </mix>
  <open_pbr_surface name="Surface" type="surfaceshader">
    <input name="base_color" type="color3" nodename="Mix" />
    <input name="specular_roughness" type="float" nodegraph="Rough" output="out" />
  </open_pbr_surface>
  <surfacematerial name="M" type="material">
    <input name="surfaceshader" type="surfaceshader" nodename="Surface" />
  </surfacematerial>
</materialx>
"#;

/// A scene with [`GRAPH`] as a layer, after an undone step, so Redo has
/// something to lose.
fn editor() -> (Editor, u64) {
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
    line(&mut e, "operandi.shader.addGroup tag:Wood").unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.history.redo.len(), 1);
    (e, id)
}

fn line(e: &mut Editor, text: &str) -> Result<()> {
    crate::command_line::run_line(e, text)
        .expect("a command")
        .map(|_| ())
}

fn text(e: &Editor) -> &str {
    let graph = &e.scene.shader_tree.node_graphs.graphs[0];
    &graph.materialx.as_ref().unwrap().text
}

fn mix_to(value: &str) -> GraphEdit {
    GraphEdit::SetValue {
        node: NodeAt::top("Mix"),
        input: "mix".into(),
        value: Some(value.into()),
    }
}

fn send(e: &mut Editor, graph: u64, edit: GraphEdit, gesture: Gesture) -> Result<()> {
    e.dispatch(Command::ShaderTree(ShaderTreeEdit::Graph {
        graph,
        edit,
        gesture,
    }))
}

fn cancel(e: &mut Editor, graph: u64) {
    e.dispatch(Command::ShaderTree(ShaderTreeEdit::CancelGraphDrag {
        graph,
    }))
    .unwrap();
}

/// What a drag must leave alone when it is taken back.
fn history(e: &Editor) -> (usize, usize, u64, Vec<String>) {
    let labels = e.history.undo.iter().map(|c| c.label.clone()).collect();
    (
        e.history.undo.len(),
        e.history.redo.len(),
        e.history.history_serial,
        labels,
    )
}

#[test]
fn a_script_changes_a_value_and_undo_redo_save_and_reopen_agree() {
    let (mut e, id) = editor();
    let steps = e.history.undo.len();
    line(
        &mut e,
        &format!("operandi.graph.set level:mtlx:{id} port:free:Noise.amplitude value:{{1,0.5,0}}"),
    )
    .unwrap();
    let edited = GRAPH.replace("0.5,0.5,0.5", "1,0.5,0");
    assert_eq!(text(&e), edited);
    assert_eq!(e.history.undo.len(), steps + 1);
    assert_eq!(e.history.undo.last().unwrap().label, "Edit Noise amplitude");
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(text(&e), GRAPH);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(text(&e), edited);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.opscene");
    crate::persistence::save(&path, &e.scene).unwrap();
    e.scene = crate::persistence::load(&path).unwrap();
    assert_eq!(text(&e), edited);
}

#[test]
fn every_kind_of_value_can_be_set() {
    let (mut e, id) = editor();
    let mut set = |rest: &str| {
        line(
            &mut e,
            &format!("operandi.graph.set level:mtlx:{id} {rest}"),
        )
    };
    set("port:free:Mix.mix value:0.75").unwrap();
    // An input that wasn't set yet, a flag, and one number for a colour.
    set("port:free:Mix.bg value:0.2").unwrap();
    set("port:free:Surface.geometry_thin_walled value:true").unwrap();
    set("port:free:Noise.octaves value:4").unwrap_err();
    // A value a group's nodes read, and one inside the group.
    set("port:group:Rough.base value:0.6").unwrap();
    line(
        &mut e,
        &format!("operandi.graph.set level:mtlxgroup:{id}-n0 port:free:Sum.in2 value:0.2"),
    )
    .unwrap();
    for want in [
        r#"<input name="mix" type="float" value="0.75" />"#,
        r#"<input name="bg" type="color3" value="0.2, 0.2, 0.2" />"#,
        r#"<input name="geometry_thin_walled" type="boolean" value="true" />"#,
        r#"<input name="base" type="float" value="0.6" />"#,
        r#"<input name="in2" type="float" value="0.2" />"#,
        "<!-- keep me -->",
    ] {
        assert!(text(&e).contains(want), "{want}\n{}", text(&e));
    }
}

#[test]
fn reset_puts_the_default_back() {
    let (mut e, id) = editor();
    let mut reset = |port: &str| {
        line(
            &mut e,
            &format!("operandi.graph.set level:mtlx:{id} port:{port} reset:true"),
        )
    };
    reset("free:Mix.mix").unwrap();
    // It has a slider range too, so it stays, with the default in full.
    reset("free:Noise.amplitude").unwrap();
    let why = reset("group:Rough.base").unwrap_err();
    assert_eq!(why, "Rough's base has no default to go back to");
    assert!(!text(&e).contains(r#"name="mix""#), "{}", text(&e));
    assert!(
        text(&e).contains(r#"value="1.0, 1.0, 1.0" uimax="2, 2, 2""#),
        "{}",
        text(&e)
    );
}

#[test]
fn a_drag_is_one_undo_step() {
    let (mut e, id) = editor();
    let steps = e.history.undo.len();
    send(&mut e, id, mix_to("0.4"), Gesture::Start).unwrap();
    for v in ["0.5", "0.6", "0.7"] {
        send(&mut e, id, mix_to(v), Gesture::Continue).unwrap();
    }
    assert_eq!(e.history.undo.len(), steps + 1);
    // The next drag of the same value is a step of its own.
    send(&mut e, id, mix_to("0.8"), Gesture::Start).unwrap();
    send(&mut e, id, mix_to("0.9"), Gesture::Continue).unwrap();
    assert_eq!(e.history.undo.len(), steps + 2);
    e.dispatch(Command::Undo).unwrap();
    assert!(text(&e).contains(r#"value="0.7""#));
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(text(&e), GRAPH);
    e.dispatch(Command::Redo).unwrap();
    assert!(text(&e).contains(r#"value="0.7""#));
}

#[test]
fn a_cancelled_drag_leaves_no_trace() {
    let (mut e, id) = editor();
    // At the undo limit, recording the drag pushes the oldest step out.
    e.history.settings.max_undo_level = e.history.undo.len();
    let (before, scene) = (history(&e), e.scene.clone());
    send(&mut e, id, mix_to("0.4"), Gesture::Start).unwrap();
    send(&mut e, id, mix_to("0.5"), Gesture::Continue).unwrap();
    assert!(e.history.redo.is_empty());
    cancel(&mut e, id);
    assert_eq!(history(&e), before);
    assert!(e.scene == scene);
    // Redo still runs the step undone before the drag.
    e.dispatch(Command::Redo).unwrap();
    e.dispatch(Command::Undo).unwrap();
    // Nothing to cancel is no error and changes nothing.
    let now = history(&e);
    cancel(&mut e, id);
    assert_eq!(history(&e), now);
}

#[test]
fn dragging_back_to_the_start_leaves_no_step() {
    let (mut e, id) = editor();
    let before = history(&e);
    send(&mut e, id, mix_to("0.4"), Gesture::Start).unwrap();
    send(&mut e, id, mix_to("0.3"), Gesture::Continue).unwrap();
    assert_eq!(history(&e), before);
    assert_eq!(text(&e), GRAPH);
    // It is still the same drag.
    send(&mut e, id, mix_to("0.6"), Gesture::Continue).unwrap();
    send(&mut e, id, mix_to("0.7"), Gesture::Continue).unwrap();
    assert_eq!(e.history.undo.len(), before.0 + 1);
    cancel(&mut e, id);
    assert_eq!(history(&e), before);
}

#[test]
fn anything_done_in_between_ends_the_drag() {
    let (mut e, id) = editor();
    let steps = e.history.undo.len();
    send(&mut e, id, mix_to("0.4"), Gesture::Start).unwrap();
    line(&mut e, "operandi.shader.addGroup tag:Wood").unwrap();
    // Escape now must not take the new layer back.
    cancel(&mut e, id);
    assert_eq!(e.history.undo.len(), steps + 2);
    send(&mut e, id, mix_to("0.5"), Gesture::Continue).unwrap();
    assert_eq!(e.history.undo.len(), steps + 3);
    // Nor does an undone drag come back to life.
    e.dispatch(Command::Undo).unwrap();
    send(&mut e, id, mix_to("0.6"), Gesture::Continue).unwrap();
    assert_eq!(e.history.undo.len(), steps + 3);
    e.dispatch(Command::Undo).unwrap();
    assert!(text(&e).contains(r#"value="0.4""#));
}

#[test]
fn a_refused_edit_says_why_and_changes_nothing() {
    let (mut e, id) = editor();
    let (before, scene) = (history(&e), e.scene.clone());
    let set = format!("operandi.graph.set level:mtlx:{id} port:");
    let cases = [
        (
            format!("{set}free:Gone.mix value:1"),
            "There's no node free:Gone on this level".to_string(),
        ),
        (
            format!("{set}free:Mix.mxi value:1"),
            "Mix has no input mxi".into(),
        ),
        (
            format!("{set}free:Mix.fg value:1"),
            "Mix's fg is wired: unplug it to give it a value".into(),
        ),
        (
            format!("operandi.graph.set level:mtlxgroup:{id}-n0 port:free:Sum.in1 value:1"),
            "Sum takes in1 from base on the group Rough: change it there".into(),
        ),
        (
            format!("{set}free:Mix.mix value:{{1,2}}"),
            "'1,2' needs 1 number(s)".into(),
        ),
        (
            format!("{set}free:Mix.mix"),
            "Give value, or reset:true for the default".into(),
        ),
        (
            "operandi.graph.set level:mtlx:99 port:free:Mix.mix value:1".into(),
            "There's no graph 99 in this scene any more".into(),
        ),
        (
            format!("operandi.graph.set level:mtlxgroup:{id}-n4 port:free:Sum.in2 value:1"),
            format!("There's no group mtlxgroup:{id}-n4 in this graph any more"),
        ),
    ];
    for (text, why) in cases {
        assert_eq!(line(&mut e, &text).unwrap_err(), why, "{text}");
        assert_eq!(history(&e), before, "{text}");
        assert!(e.scene == scene, "{text}");
    }
}

#[test]
fn whole_numbers_and_picture_paths_are_checked_and_kept() {
    assert_eq!(tidy_value("integer", " 3 ").unwrap(), "3");
    assert!(tidy_value("integer", "1.5").is_err());
    assert!(tidy_value("float", "nan").is_err());
    assert_eq!(tidy_value("color3", "1.0,0,0").unwrap(), "1.0,0,0");
    assert_eq!(
        tidy_value("filename", "maps/a b.png").unwrap(),
        "maps/a b.png"
    );
}
