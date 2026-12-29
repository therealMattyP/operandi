//! `operandi.render.addOutput`: scripts and kits add Render Outputs.
use operandi_core::shader_tree::{NodeKind, OutputEffect};
use operandi_core::{Command, Editor};

fn outputs(e: &Editor) -> Vec<(u64, OutputEffect)> {
    e.scene
        .shader_tree
        .nodes
        .iter()
        .filter_map(|n| match n.kind {
            NodeKind::RenderOutput(effect) => Some((n.id, effect)),
            _ => None,
        })
        .collect()
}

fn run(e: &mut Editor, line: &str) -> Result<(), String> {
    let command =
        operandi_core::command_line::command_for_line(e, line).expect("a known command")?;
    if let Some(command) = command {
        e.dispatch(command)?;
    }
    Ok(())
}

#[test]
fn add_output_adds_one_layer_in_one_step_and_undoes() {
    let mut e = Editor::default();
    let before = outputs(&e);
    let steps = e.history.undo.len();
    run(
        &mut e,
        "operandi.render.addOutput effect:\"Shading Normal\"",
    )
    .unwrap();
    let after = outputs(&e);
    assert_eq!(after.len(), before.len() + 1);
    let (id, effect) = *after.iter().find(|o| !before.contains(o)).unwrap();
    assert_eq!(effect, OutputEffect::ShadingNormal);
    assert_eq!(
        e.scene.shader_tree.get(id).unwrap().name,
        "Shading Normal Output"
    );
    assert_eq!(e.history.undo.len(), steps + 1, "one undo step");
    // A kit then sets its values on the new layer.
    run(
        &mut e,
        &format!("item.channel normal_space ImageGeneration layer:{id}"),
    )
    .unwrap();
    let space = e.scene.shader_tree.output_settings(id).normal_space;
    assert_eq!(
        space,
        operandi_core::render_outputs::NormalSpace::ImageGeneration
    );
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(outputs(&e), before);
}

#[test]
fn unknown_or_missing_types_are_refused() {
    let mut e = Editor::default();
    let before = outputs(&e);
    assert!(run(&mut e, "operandi.render.addOutput effect:Sparkles").is_err());
    assert!(run(&mut e, "operandi.render.addOutput").is_err());
    assert_eq!(outputs(&e), before, "a refusal changes nothing");
}
