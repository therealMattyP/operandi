//! A run of Morph Influence steps added up in one go.
//!
//! A talking head has one Morph Influence per expression, often hundreds
//! in a row. Run one at a time, each step copies every point and checks
//! every polygon, even at 0 %. Here a whole run copies the points once,
//! adds each morph's own points, and checks the polygons once.
//!
//! The sums are the ones the steps make on their own, in the same order,
//! so the result is the same to the last bit. Only plain steps join
//! ([`Morph::of`]): one with an Influence, a falloff or a value it would
//! refuse runs by itself in `mesh_stack.rs`, as does a whole run whose
//! result doesn't pass the mesh check, so the step at fault says so.
//!
//! The meshes between the steps are made only when somebody asks
//! ([`Between`]): selecting a row, or editing a step part way up, which
//! then starts from the mesh below it.
use crate::mesh_stack::{MeshOp, OpKind};
use crate::meshop_morph_influence::{MORPH_INFLUENCE_ID, MorphInfluenceOp};
use crate::{Mesh, Shared};
use glam::DVec3;
use rayon::prelude::*;
use std::sync::{Arc, OnceLock};

/// Points each worker thread takes at a time: enough that finding a
/// morph's first point in the block costs little beside adding it.
const BLOCK: usize = 2048;

/// One step of a run: a morph map and how much of it.
#[derive(Clone, Debug)]
pub(crate) struct Morph {
    map: String,
    strength: f64,
}

impl Morph {
    /// `op` as a step that only adds a morph to every point; `None` when
    /// it must run by itself. The caller has checked that it has no
    /// falloffs and no Selection rows.
    pub(crate) fn of(op: &MeshOp) -> Option<Self> {
        let OpKind::Op { type_id, values } = &op.kind else {
            return None;
        };
        if type_id != MORPH_INFLUENCE_ID {
            return None;
        }
        let own = crate::meshops::meshop_deformer_influence::entire_mesh_values(values)?;
        let step: MorphInfluenceOp = serde_json::from_value(own).ok()?;
        (step.strength.is_finite() || !step.enable).then(|| Self::new(&step))
    }
    fn new(step: &MorphInfluenceOp) -> Self {
        Self {
            map: step.map_name.clone(),
            strength: if step.enable { step.strength } else { 0. },
        }
    }
}

/// `input` after `step` alone.
pub(crate) fn add_one(input: &Mesh, step: &MorphInfluenceOp) -> crate::Result<Mesh> {
    let morph = Morph::new(step);
    if !morph.strength.is_finite() {
        return Err("Strength must be a number".into());
    }
    Ok(add(input, &[morph]))
}

/// `input` with `morphs` added in order. Points no morph moves keep their
/// exact place, and everything but the points is shared with `input`.
pub(crate) fn add(input: &Mesh, morphs: &[Morph]) -> Mesh {
    let attributes = &input.attributes;
    // A morph at 0 %, or one this mesh doesn't have, moves nothing (MIF-03).
    let used: Vec<_> = (morphs.iter())
        .filter(|m| m.strength != 0.)
        .filter_map(|m| {
            let values = attributes.relative_morphs.get(&m.map)?;
            Some((
                values,
                attributes.absolute_morphs.contains(&m.map),
                m.strength,
            ))
        })
        .collect();
    let mut points = input.vertices.clone();
    if !used.is_empty() {
        (points.par_chunks_mut(BLOCK).enumerate()).for_each(|(block, points)| {
            let first = (block * BLOCK) as u32;
            let last = first + (points.len() - 1) as u32;
            for &(values, absolute, strength) in &used {
                for (&v, &value) in values.range(first..=last) {
                    let p = &mut points[(v - first) as usize];
                    let offset = if absolute { value - *p } else { value };
                    // Written as the step on its own does it
                    // (`deform_points`), so both round alike.
                    let to: DVec3 = *p + offset;
                    if to.is_finite() {
                        *p += (to - *p) * strength;
                    }
                }
            }
        });
    }
    Mesh {
        vertices: points,
        ..input.clone_without_points()
    }
}

/// The mesh after a step inside a run, made the first time it is read.
/// Copies share it, so it is made once.
#[derive(Clone, Debug)]
pub(crate) struct Between {
    input: Shared<Mesh>,
    morphs: Arc<[Morph]>,
    /// How many of `morphs` are in it.
    count: usize,
    made: Arc<OnceLock<Shared<Mesh>>>,
}

impl Between {
    pub(crate) fn mesh(&self) -> &Shared<Mesh> {
        self.made.get_or_init(|| {
            let out = Shared::new(add(&self.input, &self.morphs[..self.count]));
            // Marks it checked when it passes; a reader that needs a
            // checked mesh checks it in full otherwise.
            let _ = out.prove_points_moved(&self.input);
            out
        })
    }
}

/// `morphs` run on `input`: the meshes after each step but the last, and
/// the last one, checked. `None` when the result doesn't pass the check,
/// so the caller runs the steps one by one.
pub(crate) fn run(
    input: &Shared<Mesh>,
    morphs: Vec<Morph>,
) -> Option<(Vec<Between>, Shared<Mesh>)> {
    let top = Shared::new(add(input, &morphs));
    // The short check needs an input that passed the full one, which reads
    // every value of every morph: a mesh straight from a file or script gets
    // it here, once, instead of the result on every frame.
    if input.validate().is_err() || !top.prove_points_moved(input) {
        top.validate().ok()?;
    }
    let morphs: Arc<[Morph]> = morphs.into();
    let between = (1..morphs.len())
        .map(|count| Between {
            input: input.clone(),
            morphs: morphs.clone(),
            count,
            made: Default::default(),
        })
        .collect();
    Some((between, top))
}
