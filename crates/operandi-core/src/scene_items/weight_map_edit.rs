//! The commands that edit the selected weight map's values (spec
//! SPEC-WEIGHT-EXTRAS, WX-xx): Clamp, Quantize, Jitter, Cull, Normalize and
//! Smooth, and Vertex Map Math and Falloff Weight, which write a named one. The maths is in
//! weight_map_values.rs, weight_map_math.rs and weight_map_falloff.rs.
//!
//! They act on that weight map on every active mesh that has it.
//! Selected points (the points of selected edges or polygons in those
//! modes) limit the change to those points; nothing selected on any of the
//! meshes means every point (WX-01, WX-02). Each mesh is worked out on its own.
use crate::weight_map_falloff::{FalloffWeight, falloff_weight};
use crate::weight_map_math::{
    MathOperation, MathSource, SourceMap, SourceMode, WeightMapMath, apply_math,
};
use crate::weight_map_values::{WeightMapEdit, edit_weight_map, refuse_corner_values};
use crate::{Command, Editor, Mesh, Mode, Result, Scene};
use std::collections::BTreeSet;

/// The points of mesh `id` that the current component selection covers.
pub(crate) fn selected_points(scene: &Scene, id: u64) -> BTreeSet<u32> {
    let s = &scene.selection;
    match s.mode {
        Mode::Vertex => s.vertices_of(id).iter().copied().collect(),
        Mode::Edge => s.edges_of(id).iter().flat_map(|&(a, b)| [a, b]).collect(),
        Mode::Polygon => {
            let Some(item) = scene.item(id) else {
                return BTreeSet::new();
            };
            s.faces_of(id)
                .iter()
                .filter_map(|&f| item.mesh.faces.get(f as usize))
                .flat_map(|f| f.vertices.iter().copied())
                .collect()
        }
        Mode::Item | Mode::Center | Mode::Pivot => BTreeSet::new(),
    }
}

impl Editor {
    /// The weight map the Edge Weight tool writes instead of subdivision
    /// weights (WX-90): the selected one, when an active mesh has it.
    pub fn weight_tool_map(&self) -> Option<&str> {
        let name = self.selected_weight_map.as_deref()?;
        self.scene
            .active_meshes()
            .into_iter()
            .filter_map(|id| self.scene.item(id))
            .any(|i| i.mesh.attributes.point_weights.contains_key(name))
            .then_some(name)
    }

    /// The weight map value commands; hands any other command on.
    pub(crate) fn route_weight_map_edit(&mut self, cmd: Command) -> Result<Option<Command>> {
        match cmd {
            Command::EditWeightMap(edit) => {
                self.require_idle()?;
                edit.validate()?;
                let name = self
                    .selected_weight_map
                    .clone()
                    .ok_or("Select a weight map in the Vertex Maps list first")?;
                self.change_weight_map(&name, edit.label(), |mesh, points| {
                    edit_weight_map(mesh, &name, points, edit)
                })
                .map(|()| None)
            }
            Command::WeightMapMath(math) => {
                self.require_idle()?;
                math.validate()?;
                self.change_weight_map(&math.destination, "Vertex Map Math", |mesh, points| {
                    apply_math(mesh, points, &math)
                })
                .map(|()| None)
            }
            Command::FalloffWeight(falloff) => {
                self.require_idle()?;
                falloff.validate()?;
                let meshes = self.scene.active_meshes();
                if meshes.is_empty() {
                    return Err("Select a mesh to add a weight map to".into());
                }
                self.change_meshes(&meshes, "Falloff Weight", |mesh, points| {
                    falloff_weight(mesh, points, &falloff)
                })?;
                self.selected_weight_map = Some(falloff.name);
                Ok(None)
            }
            Command::MirrorWeightMap { source, dest } => {
                self.mirror_weight_map(&source, &dest).map(|()| None)
            }
            Command::SetVertexWeight { name, point, value } => {
                self.set_vertex_weight(&name, point, value).map(|()| None)
            }
            cmd => Ok(Some(cmd)),
        }
    }

    /// WX-110, WX-111.
    fn set_vertex_weight(&mut self, name: &str, point: u32, value: f64) -> Result<()> {
        self.require_idle()?;
        if !value.is_finite() {
            return Err("Value must be a number".into());
        }
        let Some(item) = self.scene.active().filter(|i| i.is_mesh()) else {
            return Err("Select a mesh first".into());
        };
        let id = item.id;
        if point as usize >= item.mesh.vertices.len()
            || !item.mesh.attributes.point_weights.contains_key(name)
        {
            return Ok(());
        }
        refuse_corner_values(&item.mesh, name)?;
        let before = self.scene.clone();
        let item = self.scene.item_mut(id).ok_or("A mesh went away")?;
        let map = item.mesh.attributes.point_weights.get_mut(name);
        if map.is_some_and(|m| m.insert(point, value) != Some(value)) {
            self.record("Set Vertex Weight".into(), before);
        }
        Ok(())
    }

    /// Runs `change` (which says whether it changed anything) on every
    /// active mesh with weight map `name`, given the points to act on, as
    /// one undo step named `label`. No step when nothing changed; an error
    /// on any mesh leaves them all as they were.
    pub(crate) fn change_weight_map(
        &mut self,
        name: &str,
        label: &str,
        change: impl Fn(&mut Mesh, &BTreeSet<u32>) -> Result<bool>,
    ) -> Result<()> {
        let meshes: Vec<u64> = self
            .scene
            .active_meshes()
            .into_iter()
            .filter(|&id| {
                self.scene
                    .item(id)
                    .is_some_and(|i| i.mesh.attributes.point_weights.contains_key(name))
            })
            .collect();
        if meshes.is_empty() {
            return Err(format!(
                "No active mesh has the weight map \u{201c}{name}\u{201d}"
            ));
        }
        self.change_meshes(&meshes, label, change)
    }

    /// `change_weight_map` on the meshes given.
    fn change_meshes(
        &mut self,
        meshes: &[u64],
        label: &str,
        change: impl Fn(&mut Mesh, &BTreeSet<u32>) -> Result<bool>,
    ) -> Result<()> {
        let targets: Vec<(u64, BTreeSet<u32>)> = meshes
            .iter()
            .map(|&id| (id, selected_points(&self.scene, id)))
            .collect();
        // With points selected on one mesh, a mesh with none stays as it is.
        let any_selected = targets.iter().any(|(_, points)| !points.is_empty());
        let before = self.scene.clone();
        let mut changed = false;
        for (id, points) in targets {
            if any_selected && points.is_empty() {
                continue;
            }
            let item = self.scene.item_mut(id).ok_or("A mesh went away")?;
            match change(&mut item.mesh, &points) {
                Ok(c) => changed |= c,
                Err(e) => {
                    self.scene = before;
                    return Err(e);
                }
            }
        }
        if changed {
            self.record(label.into(), before);
        } else {
            self.scene = before;
        }
        Ok(())
    }
}

/// A seed no earlier Jitter is likely to have used, so running it again
/// gives new offsets (WX-30).
pub fn fresh_seed() -> u32 {
    use std::hash::{BuildHasher, Hasher, RandomState};
    RandomState::new().build_hasher().finish() as u32
}

/// A number argument that may be left out.
pub(crate) fn opt_num(
    a: &serde_json::Map<String, serde_json::Value>,
    key: &str,
) -> Result<Option<f64>> {
    match a.get(key) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(_) => crate::command_exec::req_num(a, key).map(Some),
    }
}

/// A whole number argument from 0 up.
pub(crate) fn whole(
    a: &serde_json::Map<String, serde_json::Value>,
    key: &str,
) -> Result<Option<u32>> {
    crate::command_exec::opt_u64(a, key)?
        .map(|n| u32::try_from(n).map_err(|_| format!("{key} is too large")))
        .transpose()
}

/// `<which>Map`, `<which>Type`, ... of `operandi.weightMap.math`; `None`
/// when the source has no map.
fn math_source(
    a: &serde_json::Map<String, serde_json::Value>,
    which: &str,
) -> Result<Option<MathSource>> {
    use crate::command_exec::opt_str;
    let key = |part: &str| format!("{which}{part}");
    let Some(name) = opt_str(a, &key("Map"))?.map(str::to_owned) else {
        return Ok(None);
    };
    let map = match opt_str(a, &key("Type"))?.unwrap_or("weight") {
        "weight" => SourceMap::Weight(name),
        "morf" => SourceMap::Morph(
            name,
            match opt_str(a, &key("Mode"))?.unwrap_or("direct") {
                "direct" => SourceMode::Direct,
                "component" => {
                    // `validate` refuses an index past 2.
                    SourceMode::Component(whole(a, &key("Index"))?.unwrap_or(0) as usize)
                }
                "magnitude" => SourceMode::Magnitude,
                "maximum" => SourceMode::Maximum,
                "minimum" => SourceMode::Minimum,
                _ => {
                    return Err(format!(
                        "{} is direct, component, magnitude, maximum or minimum",
                        key("Mode")
                    ));
                }
            },
        ),
        _ => return Err(format!("{} is weight or morf", key("Type"))),
    };
    Ok(Some(MathSource {
        map,
        scale: opt_num(a, &key("Scale"))?.unwrap_or(1.),
        offset: opt_num(a, &key("Offset"))?.unwrap_or(0.),
    }))
}

/// The script lines `operandi.weightMap.*`, `None` for any other line.
pub(crate) fn script_command(
    name: &str,
    a: &serde_json::Map<String, serde_json::Value>,
) -> Result<Option<Command>> {
    use crate::command_exec::{opt_bool, opt_str, req_num, req_str};
    let Some(op) = name.strip_prefix("operandi.weightMap.") else {
        return Ok(None);
    };
    let edit = match op {
        "clamp" => WeightMapEdit::Clamp {
            cutoff: req_num(a, "cutoff")?,
        },
        "quantize" => WeightMapEdit::Quantize {
            amount: req_num(a, "amount")?,
        },
        "jitter" => WeightMapEdit::Jitter {
            amount: req_num(a, "amount")?,
            seed: whole(a, "seed")?.unwrap_or_else(fresh_seed),
        },
        "math" => {
            return Ok(Some(Command::WeightMapMath(Box::new(WeightMapMath {
                destination: req_str(a, "destination")?.to_owned(),
                operation: match opt_str(a, "operation")? {
                    None => MathOperation::Add,
                    Some(word) => MathOperation::parse(word)
                        .ok_or("operation is add, multiply, average, subtract or divide")?,
                },
                amount: opt_num(a, "amount")?.unwrap_or(1.),
                a: math_source(a, "a")?.ok_or("aMap is required")?,
                b: math_source(a, "b")?,
            }))));
        }
        "mirror" => {
            // `dest` defaults to the source.
            let source = req_str(a, "source")?.to_owned();
            let dest = opt_str(a, "dest")?.map_or_else(|| source.clone(), str::to_owned);
            return Ok(Some(Command::MirrorWeightMap { source, dest }));
        }
        "setVertex" => {
            return Ok(Some(Command::SetVertexWeight {
                name: req_str(a, "name")?.to_owned(),
                point: whole(a, "point")?.ok_or("point is required")?,
                value: req_num(a, "value")?,
            }));
        }
        // WX-130: the measured defaults.
        "falloff" => {
            return Ok(Some(Command::FalloffWeight(FalloffWeight {
                name: opt_str(a, "name")?.unwrap_or("Weight").trim().to_owned(),
                radius: opt_num(a, "radius")?.unwrap_or(0.1),
                connectivity: opt_bool(a, "connectivity")?.unwrap_or(true),
            })));
        }
        "cull" => WeightMapEdit::Cull {
            cutoff: req_num(a, "cutoff")?,
            hollow: opt_bool(a, "hollow")?.unwrap_or(false),
        },
        // WX-70: the defaults are -100 % and 100 %.
        "normalize" => WeightMapEdit::Normalize {
            min: opt_num(a, "min")?.unwrap_or(-1.),
            max: opt_num(a, "max")?.unwrap_or(1.),
        },
        // WX-83: Amount starts at 0 and Count at 3.
        "smooth" => WeightMapEdit::Smooth {
            amount: opt_num(a, "amount")?.unwrap_or(0.),
            count: whole(a, "count")?.unwrap_or(3),
        },
        _ => return Ok(None),
    };
    Ok(Some(Command::EditWeightMap(edit)))
}
