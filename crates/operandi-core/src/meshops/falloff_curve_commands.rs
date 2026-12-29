//! Commands, live previews and saved tool stacks for Curve falloffs.
use crate::deformers::falloff_curve::FalloffCurve;
use crate::{Command, Editor, Falloff, FalloffShape, Result as OperandiResult};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

const SET: &str = "operandi.falloff.setCurve";
const GET: &str = "operandi.falloff.getCurve";

fn target(args: &Map<String, Value>) -> OperandiResult<(Option<u64>, usize)> {
    let item = crate::command_exec::opt_u64(args, "falloff")?;
    let layer = usize::try_from(crate::command_exec::opt_u64(args, "layer")?.unwrap_or(0))
        .map_err(|_| "Falloff layer is out of range")?;
    Ok((item, layer))
}

pub(crate) fn script_command(
    editor: &Editor,
    name: &str,
    args: &Map<String, Value>,
) -> OperandiResult<Option<Command>> {
    if name != SET {
        return Ok(None);
    }
    let (item, layer) = target(args)?;
    let parsed = match args.get("keys").ok_or("keys is required")? {
        Value::String(text) => serde_json::from_str::<Vec<[f32; 2]>>(text),
        keys => serde_json::from_value(keys.clone()),
    };
    let keys = parsed.map_err(|_| "keys must be a JSON array of [position, weight] pairs")?;
    set_curve(editor, item, layer, FalloffCurve::new(&keys)?).map(Some)
}

/// The preview and the script make the same edit. A layer is explicit so
/// replay does not depend on which falloff properties tab is visible.
fn set_curve(
    editor: &Editor,
    item: Option<u64>,
    layer: usize,
    curve: FalloffCurve,
) -> OperandiResult<Command> {
    if let Some(falloff) = item {
        let mut layers = item_layers(editor, falloff)?.clone();
        let field = if layer == 0 {
            Some(&mut layers.first)
        } else {
            layers.added.get_mut(layer - 1).map(|(field, _)| field)
        };
        set_shape(field, curve)?;
        return Ok(Command::MeshOpFalloff(Box::new(
            crate::meshop_tool_chain::FalloffEdit::Set { falloff, layers },
        )));
    }
    if layer == 0 {
        let mut field = editor.spatial_falloff;
        set_shape(field.as_mut(), curve)?;
        return Ok(Command::SpatialFalloff(field));
    }
    let mut added = editor.added_falloffs.clone();
    set_shape(added.get_mut(layer - 1).map(|(field, _)| field), curve)?;
    Ok(Command::AddedFalloffs(added))
}

fn item_layers(editor: &Editor, id: u64) -> OperandiResult<&crate::ShapeWeights> {
    editor
        .scene
        .item(id)
        .and_then(|i| i.falloff.as_deref())
        .filter(|f| !f.is_group())
        .map(|f| &f.layers)
        .ok_or_else(|| "Choose a falloff item with a Shape".into())
}

fn set_shape(field: Option<&mut Falloff>, curve: FalloffCurve) -> OperandiResult<()> {
    let shape = field
        .ok_or("That falloff layer does not exist")?
        .shape_mut()
        .ok_or("That falloff has no Shape field")?;
    *shape = FalloffShape::Curve(curve);
    Ok(())
}

pub(crate) fn answer(
    editor: &Editor,
    name: &str,
    args: &Map<String, Value>,
) -> Option<OperandiResult<String>> {
    (name == GET).then(|| {
        crate::command_exec::check_args(name, args)?;
        let (item, layer) = target(args)?;
        let (first, added) = match item {
            Some(id) => {
                let layers = item_layers(editor, id)?;
                (Some(layers.first), layers.added.as_slice())
            }
            None => (editor.spatial_falloff, editor.added_falloffs.as_slice()),
        };
        let field = if layer == 0 {
            first
        } else {
            added.get(layer - 1).map(|(f, _)| *f)
        };
        match field.and_then(|f| f.shape()) {
            Some(FalloffShape::Curve(curve)) => {
                serde_json::to_string(curve.keys()).map_err(|e| e.to_string())
            }
            _ => Err("That falloff layer does not use Shape Curve".into()),
        }
    })
}

pub(crate) fn scene_has_curves(scene: &crate::Scene) -> bool {
    scene.tool_curve_stack.is_some()
        || scene
            .items
            .iter()
            .filter_map(|item| item.falloff.as_deref())
            .any(|item| {
                !item.is_group()
                    && (item.layers.first.has_curve()
                        || item.layers.added.iter().any(|(field, _)| field.has_curve()))
            })
}

impl Editor {
    /// Set a falloff item's drag preview without publishing an undo step.
    /// The caller restores the old value before committing the final command.
    pub fn preview_mesh_falloff_curve(
        &mut self,
        item: u64,
        curve: FalloffCurve,
    ) -> OperandiResult<()> {
        let mut layers = item_layers(self, item)?.clone();
        set_shape(Some(&mut layers.first), curve)?;
        if self.scene.replace_falloff_layers(item, layers)?.is_some() {
            self.revision = self.revision.wrapping_add(1);
        }
        Ok(())
    }
}

impl Editor {
    /// Build the same tool-curve command the command field runs.
    pub fn tool_curve_command(&self, layer: usize, curve: FalloffCurve) -> OperandiResult<Command> {
        set_curve(self, None, layer, curve)
    }
}

/// A tool stack enters the scene file only while it contains an editable
/// Curve. Other tool falloffs keep their existing runtime-only behavior.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolCurveStack {
    first: Falloff,
    mix: crate::MixMode,
    added: Vec<(Falloff, crate::MixMode)>,
}

impl ToolCurveStack {
    pub(crate) fn has_kit_falloff(&self) -> bool {
        let mut layers = std::iter::once(&self.first).chain(self.added.iter().map(|(f, _)| f));
        layers.any(|f| matches!(f, Falloff::Kit(_)))
    }

    pub(crate) fn validate(&self) -> crate::Result<()> {
        self.first.validate()?;
        for (field, _) in &self.added {
            field.validate()?;
        }
        if self.first.has_curve() || self.added.iter().any(|(field, _)| field.has_curve()) {
            Ok(())
        } else {
            Err("A saved tool Curve stack must include a Curve falloff".into())
        }
    }
}

impl Editor {
    pub(crate) fn remember_tool_curves(&mut self) {
        self.scene.tool_curve_stack = self
            .spatial_falloff
            .filter(|first| {
                first.has_curve()
                    || self
                        .added_falloffs
                        .iter()
                        .any(|(field, _)| field.has_curve())
            })
            .map(|first| ToolCurveStack {
                first,
                mix: self.spatial_falloff_mix,
                added: self.added_falloffs.clone(),
            });
    }

    pub(crate) fn clear_tool_curves(&mut self) {
        self.spatial_falloff = None;
        self.spatial_falloff_mix = Default::default();
        self.added_falloffs.clear();
    }

    /// Reopen the curves that belong to this scene's tool context.
    pub fn restore_tool_curves(&mut self) {
        if let Some(saved) = &self.scene.tool_curve_stack {
            self.spatial_falloff = Some(saved.first);
            self.spatial_falloff_mix = saved.mix;
            self.added_falloffs.clone_from(&saved.added);
        }
    }
}
