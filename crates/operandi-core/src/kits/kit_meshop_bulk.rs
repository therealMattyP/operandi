//! Kit Mesh Stack steps that run in a worker. A step either moves points
//! (`effect = "positions"`, a batch of its own) or returns a whole mesh
//! (`effect = "mesh"`, `mesh_packet.rs`). The worker binding owns transport;
//! the stack owns the input mesh, selection, falloff and validated result.

use super::kit_manifest::MeshOpDecl;
use super::kit_meshop::{KitOp, kit_on, step_result};
use super::mesh_packet::{self, Outgoing};
use crate::meshop_types::{OpContext, OpDef, register_replacing_legacy, unregister_batch};
use crate::{Mesh, Result};
use glam::DVec3;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// What a step's callback returns.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Effect {
    /// A new place for each input point.
    Positions,
    /// A whole mesh.
    Mesh,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WorkerMeshOp {
    pub(super) decl: MeshOpDecl,
    callback: String,
    effect: Effect,
}

impl WorkerMeshOp {
    /// Name to resolve in the worker before publishing the contribution.
    pub fn callback(&self) -> &str {
        &self.callback
    }

    pub fn effect(&self) -> Effect {
        self.effect
    }

    /// The values the step declares, in the manifest's order.
    pub fn fields(&self) -> &[super::kit_manifest::MeshOpField] {
        &self.decl.fields
    }

    /// A step that returns a whole mesh (a tool with `meshop = true`).
    pub(super) fn whole_mesh(decl: MeshOpDecl, callback: String) -> Self {
        Self {
            decl,
            callback,
            effect: Effect::Mesh,
        }
    }

    pub(super) fn parse(mut table: toml::Table) -> Result<Self> {
        let name = table
            .get("name")
            .and_then(toml::Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let callback = match table.remove("callback") {
            Some(toml::Value::String(name)) if is_callback_name(&name) => name,
            _ => {
                return Err(format!(
                    "Mesh operation {name} needs a worker callback name"
                ));
            }
        };
        let effect = match table
            .remove("effect")
            .as_ref()
            .and_then(toml::Value::as_str)
        {
            Some("positions") => Effect::Positions,
            Some("mesh") => Effect::Mesh,
            _ => {
                return Err(format!(
                    "Mesh operation {name} needs effect = \"positions\" or effect = \"mesh\""
                ));
            }
        };
        let decl: MeshOpDecl = toml::Value::Table(table)
            .try_into()
            .map_err(|e: toml::de::Error| e.to_string())?;
        if decl.function.is_some() {
            return Err(format!("Mesh operation {name} uses callback in API 4"));
        }
        if decl.data.is_some() {
            return Err(format!(
                "Mesh operation {name} uses effect = \"mesh\" in API 4, not data"
            ));
        }
        Ok(Self {
            decl,
            callback,
            effect,
        })
    }
}

pub(super) fn is_callback_name(name: &str) -> bool {
    name.starts_with(|c: char| c == '_' || c.is_ascii_alphabetic())
        && name.bytes().all(|b| b == b'_' || b.is_ascii_alphanumeric())
}

/// Contiguous XYZ doubles in item-space metres and indexed polygons.
/// Offsets bracket each polygon in the corner-index stream.
pub struct MeshBatch {
    pub positions: Vec<[f64; 3]>,
    pub face_offsets: Vec<u32>,
    pub corner_points: Vec<u32>,
    pub tag_names: Vec<String>,
    pub face_tags: Vec<FaceTags>,
}

/// Tag indices refer to `MeshBatch::tag_names`.
pub struct FaceTags {
    pub material: u32,
    pub part: Option<u32>,
    pub smooth: bool,
}

impl MeshBatch {
    fn read(mesh: &Mesh) -> Result<Self> {
        let mut face_offsets = Vec::with_capacity(mesh.faces.len() + 1);
        let mut corner_points = Vec::new();
        let mut tag_names = Vec::new();
        let mut tag_indices = BTreeMap::new();
        let mut face_tags = Vec::with_capacity(mesh.faces.len());
        face_offsets.push(0);
        let mut tag = |name: &str| {
            if let Some(&index) = tag_indices.get(name) {
                return index;
            }
            // The mesh limits leave room for two tag names per face in a u32.
            let index = tag_names.len() as u32;
            tag_names.push(name.to_owned());
            tag_indices.insert(name.to_owned(), index);
            index
        };
        for face in mesh.faces.iter() {
            let corner_end = corner_points
                .len()
                .checked_add(face.vertices.len())
                .and_then(|end| u32::try_from(end).ok())
                .ok_or("Mesh Stack input has too many polygon corners for a worker batch")?;
            corner_points.extend_from_slice(&face.vertices);
            face_offsets.push(corner_end);
            face_tags.push(FaceTags {
                material: tag(&face.material),
                part: face.part.as_deref().map(&mut tag),
                smooth: face.smooth,
            });
        }
        Ok(Self {
            positions: mesh.vertices.iter().map(|point| point.to_array()).collect(),
            face_offsets,
            corner_points,
            tag_names,
            face_tags,
        })
    }
}

pub struct LinkedMesh {
    pub item: u64,
    /// In the space of the item holding the step.
    pub mesh: MeshBatch,
}

pub struct PositionCall<'a> {
    pub callback: &'a str,
    pub mesh: MeshBatch,
    pub links: Vec<LinkedMesh>,
    pub values: &'a Value,
    /// Seconds. Absent when the step does not declare time.
    pub time: Option<f64>,
    /// Resolved polygon indices, when the Selection input picks a subset.
    pub selection: Option<&'a [u32]>,
    /// One combined Selection and Falloffs weight per input point.
    pub weights: Vec<f64>,
}

/// One synchronous batch on the Mesh Stack evaluator's thread. The binding
/// checks worker identity and request basis before returning owned positions.
pub type PositionRunner = dyn Fn(PositionCall<'_>) -> Result<Vec<[f64; 3]>> + Send + Sync;

pub struct MeshCall<'a> {
    pub callback: &'a str,
    /// The input, selection, falloff and linked items (mesh_packet.rs).
    pub packet: Vec<u8>,
    pub values: &'a Value,
    /// Seconds. Absent when the step does not declare time.
    pub time: Option<f64>,
}

/// As [`PositionRunner`], for whole meshes: the reply's packet.
pub type MeshRunner = dyn Fn(MeshCall<'_>) -> Result<Box<dyn AsRef<[u8]>>> + Send + Sync;

/// How a worker runs each kind of step.
pub struct Runners {
    pub positions: Box<PositionRunner>,
    pub mesh: Box<MeshRunner>,
}

pub(super) struct WorkerBinding {
    generation: u64,
    active: AtomicBool,
    runners: Runners,
}

impl WorkerBinding {
    pub(super) fn revision(&self) -> f64 {
        // OpInputs compares scene reads by their bits, including NaNs.
        f64::from_bits(self.generation)
    }

    pub(super) fn run(
        &self,
        effect: Effect,
        callback: &str,
        uses_time: bool,
        ctx: &OpContext<'_>,
        values: &Value,
    ) -> Result<Mesh> {
        if !self.active.load(Ordering::Acquire)
            || ctx
                .reads
                .first()
                .is_some_and(|r| r.to_bits() != self.generation)
        {
            return Err("Mesh operation worker changed during evaluation".into());
        }
        let time = uses_time.then(|| ctx.time.seconds());
        let mesh = match effect {
            Effect::Positions => self.move_points(callback, time, ctx, values),
            Effect::Mesh => self.whole_mesh(callback, time, ctx, values),
        }?;
        if !self.active.load(Ordering::Acquire) {
            return Err("Mesh operation worker stopped during evaluation".into());
        }
        Ok(mesh)
    }

    fn whole_mesh(
        &self,
        callback: &str,
        time: Option<f64>,
        ctx: &OpContext<'_>,
        values: &Value,
    ) -> Result<Mesh> {
        let outgoing = Outgoing::step(ctx)?;
        let reply = (self.runners.mesh)(MeshCall {
            callback,
            packet: outgoing.encode()?,
            values,
            time,
        })?;
        let reply = (*reply).as_ref();
        step_result(ctx, mesh_packet::apply(reply, ctx.input, outgoing.basis)?)
    }

    fn move_points(
        &self,
        callback: &str,
        time: Option<f64>,
        ctx: &OpContext<'_>,
        values: &Value,
    ) -> Result<Mesh> {
        let mesh = MeshBatch::read(ctx.input)?;
        let links = ctx
            .sources()?
            .into_iter()
            .map(|source| {
                Ok(LinkedMesh {
                    item: source.item,
                    mesh: MeshBatch::read(&source.local_mesh())?,
                })
            })
            .collect::<Result<_>>()?;
        let weights = weights(ctx);
        if weights.iter().any(|weight| !(0.0..=1.0).contains(weight)) {
            return Err("Mesh operation falloffs produced an invalid weight".into());
        }
        let fixed: Vec<_> = weights.iter().map(|&weight| weight == 0.0).collect();
        let reply = (self.runners.positions)(PositionCall {
            callback,
            mesh,
            links,
            values,
            time,
            selection: ctx.selection,
            weights,
        })?;
        position_patch(ctx.input, &fixed, reply)
    }
}

fn weights(ctx: &OpContext<'_>) -> Vec<f64> {
    let mut weights = ctx
        .point_weights()
        .unwrap_or_else(|| vec![1.0; ctx.input.vertices.len()]);
    if let Some(selection) = ctx.selection {
        let mut picked = vec![false; weights.len()];
        for &face in selection {
            for &vertex in &ctx.input.faces[face as usize].vertices {
                picked[vertex as usize] = true;
            }
        }
        for (weight, picked) in weights.iter_mut().zip(picked) {
            if !picked {
                *weight = 0.0;
            }
        }
    }
    weights
}

fn position_patch(input: &Mesh, fixed: &[bool], reply: Vec<[f64; 3]>) -> Result<Mesh> {
    if reply.len() != input.vertices.len() {
        return Err("Mesh operation worker must return one position per input point".into());
    }
    let vertices = reply
        .into_iter()
        .zip(fixed.iter().zip(&input.vertices))
        .map(|(position, (&fixed, &original))| {
            let position = DVec3::from_array(position);
            if !position.is_finite() {
                return Err("Mesh operation worker returned a non-finite position".into());
            }
            if fixed {
                if position != original {
                    return Err("Mesh operation worker moved a point with zero weight".into());
                }
                return Ok(original);
            }
            Ok(position)
        })
        .collect::<Result<_>>()?;
    Ok(Mesh {
        vertices,
        faces: input.faces.clone(),
        uv_maps: input.uv_maps.clone(),
        attributes: input.attributes.clone(),
    })
}

/// Owns the registered operations for one enabled worker generation. Drop this
/// before a worker is replaced or when it disconnects.
pub struct WorkerMeshOps {
    binding: Arc<WorkerBinding>,
    defs: Vec<Arc<dyn OpDef>>,
}

static GENERATION: AtomicU64 = AtomicU64::new(1);

impl WorkerMeshOps {
    /// For a worker whose steps only move points.
    pub fn register(
        contract: &super::kit_contract::KitContract,
        positions: Box<PositionRunner>,
    ) -> Result<Self> {
        let mesh = Box::new(|_: MeshCall<'_>| Err("This worker returns no whole meshes".into()));
        Self::register_all(contract, Runners { positions, mesh })
    }

    pub fn register_all(
        contract: &super::kit_contract::KitContract,
        runners: Runners,
    ) -> Result<Self> {
        let generation = GENERATION
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
            .map_err(|_| "Mesh operation worker generations exhausted")?;
        let binding = Arc::new(WorkerBinding {
            generation,
            active: AtomicBool::new(true),
            runners,
        });
        let kit = &contract.kit;
        let defs: Vec<Arc<dyn OpDef>> = contract
            .meshops
            .iter()
            .map(|op| {
                let def = KitOp::new_worker(&kit.id, &kit.name, op, binding.clone())?;
                Ok(Arc::new(def) as Arc<dyn OpDef>)
            })
            .collect::<Result<_>>()?;
        let legacy = (!kit_on(&kit.id)).then_some(kit.id.as_str());
        register_replacing_legacy(&defs, legacy)?;
        Ok(Self { binding, defs })
    }
}

impl Drop for WorkerMeshOps {
    fn drop(&mut self) {
        self.binding.active.store(false, Ordering::Release);
        unregister_batch(&self.defs);
    }
}
