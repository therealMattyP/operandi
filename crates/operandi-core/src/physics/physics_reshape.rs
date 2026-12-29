//! Reshape Each Frame, core side (stage 6 of the physics plan): the
//! shape hook that runs a body's Mesh Stack after every simulated frame
//! (operandi-physics reshape.rs). The stack gets the shape the body had in
//! that frame, turned the way the body lies in the world, with a weight
//! map `hit` that is 1 on the polygons that touched something; what it gives back is the
//! body's next shape. A stack whose last step selects by `hit` and
//! extrudes grows the body where it touches the ground.
//!
//! The hook works on the stack and the selection rows as they were when
//! the setup was built, so it gives the same shape for the same input
//! (a resumed run matches); its key names them.

use std::collections::BTreeMap;

use glam::DVec3;
use operandi_physics as op;

use crate::meshop_selection_items::SelectionItems;
use crate::{Face, Mesh, Scene, Shared};

/// The weight map the stack reads: 1 on the points of every polygon that
/// touched something at the end of the frame, else 0.
pub const HIT_MAP: &str = op::reshape::HIT;

/// One reshaping body: its stack, its scale (physics has none: shapes
/// travel scaled into world size), and the look of its polygons.
#[derive(Clone)]
struct Reshaper {
    stack: crate::mesh_stack::MeshStack,
    scale: DVec3,
    material: String,
    smooth: bool,
}

/// The shape hook of one solver's reshaping bodies.
#[derive(Clone, Default)]
pub struct StackHook {
    bodies: BTreeMap<u64, Reshaper>,
    selection_items: SelectionItems,
    key: u64,
}

impl std::fmt::Debug for StackHook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let bodies: Vec<&u64> = self.bodies.keys().collect();
        write!(f, "StackHook {{ bodies: {bodies:?}, key: {} }}", self.key)
    }
}

impl StackHook {
    /// Body `id` (item and body share it) reshapes with `item`'s stack;
    /// an item without one keeps its shape.
    pub(crate) fn add(&mut self, scene: &Scene, item: &crate::scene::Item, scale: DVec3) {
        let Some(stack) = item.mesh_stack.clone() else {
            return;
        };
        let first = item.mesh.faces.first();
        self.bodies.insert(
            item.id,
            Reshaper {
                stack,
                scale,
                material: first.map_or_else(|| "Default".into(), |f| f.material.to_string()),
                smooth: first.is_some_and(|f| f.smooth),
            },
        );
        self.selection_items = scene.selection_items.clone();
        self.key = self.make_key();
    }

    pub fn is_empty(&self) -> bool {
        self.bodies.is_empty()
    }

    pub fn key(&self) -> u64 {
        self.key
    }

    fn make_key(&self) -> u64 {
        let mut text = String::new();
        for (id, r) in &self.bodies {
            text.push_str(&format!(
                "{id} {} {:?} {} {}\n",
                serde_json::to_string(&r.stack).unwrap_or_default(),
                r.scale,
                r.material,
                r.smooth
            ));
        }
        text.push_str(&serde_json::to_string(&self.selection_items).unwrap_or_default());
        crate::scene_items::statistics::stable_hash(&text)
    }
}

impl op::reshape::ShapeHook for StackHook {
    fn key(&self) -> u64 {
        self.key
    }

    fn reshape(&self, step: &op::reshape::ShapeStep<'_>) -> Option<op::reshape::BodyShape> {
        let r = self.bodies.get(&step.body.0)?;
        // The stack sees the body turned the way it lies in the world, so
        // an extrude along -Y grows it toward the ground.
        let turn = glam::DQuat::from_array(step.pose.rotation.map(f64::from)).normalize();
        let base = Shared::new(item_mesh(step.shape, step.hit, r, turn));
        let out = crate::mesh_stack::evaluate_stack_with(
            &base,
            &r.stack,
            &self.selection_items,
            Default::default(),
        );
        // A step that fails leaves the shape as it was.
        let failed =
            (out.statuses.iter()).any(|s| matches!(s, crate::mesh_stack::OpStatus::Failed(_)));
        (!failed).then(|| turned_back(body_shape(&out.mesh, r.scale), turn))
    }
}

/// `shape`'s points turned by the inverse of `turn`.
fn turned_back(mut shape: op::reshape::BodyShape, turn: glam::DQuat) -> op::reshape::BodyShape {
    let back = turn.inverse();
    for p in &mut shape.points {
        *p = (back * DVec3::from_array(p.map(f64::from)))
            .as_vec3()
            .to_array();
    }
    shape
}

/// A body's shape as a mesh in its item's space turned by `turn`, with
/// the hit map. The scale is taken out after turning, which is exact
/// for a uniform scale.
fn item_mesh(shape: &op::reshape::BodyShape, hit: &[f32], r: &Reshaper, turn: glam::DQuat) -> Mesh {
    let mut mesh = Mesh {
        vertices: (shape.points.iter())
            .map(|p| turn * DVec3::from_array(p.map(f64::from)) / r.scale)
            .collect(),
        faces: Shared::new(
            (shape.faces.iter())
                .map(|f| Face {
                    vertices: f.clone(),
                    uv: None,
                    material: r.material.as_str().into(),
                    smooth: r.smooth,
                    part: None,
                    material_label: None,
                })
                .collect(),
        ),
        ..Default::default()
    };
    let weights: BTreeMap<u32, f64> = (hit.iter().enumerate())
        .map(|(i, &h)| (i as u32, f64::from(h)))
        .collect();
    mesh.attributes
        .point_weights
        .insert(HIT_MAP.into(), weights);
    mesh
}

/// A mesh in an item's space as a body's shape: its points scaled into
/// world size, its polygons of three or more points.
pub(crate) fn body_shape(mesh: &Mesh, scale: DVec3) -> op::reshape::BodyShape {
    op::reshape::BodyShape {
        points: (mesh.vertices.iter())
            .map(|p| (*p * scale).as_vec3().to_array())
            .collect(),
        faces: (mesh.faces.iter())
            .filter(|f| f.vertices.len() >= 3)
            .map(|f| f.vertices.clone())
            .collect(),
    }
}

/// A body's shape as the mesh its item shows: in the item's space, its
/// polygons in the item's first material.
pub fn shown_mesh(shape: &op::reshape::BodyShape, scale: DVec3, item: &crate::scene::Item) -> Mesh {
    let first = item.mesh.faces.first();
    let r = Reshaper {
        stack: Default::default(),
        scale,
        material: first.map_or_else(|| "Default".into(), |f| f.material.to_string()),
        smooth: first.is_some_and(|f| f.smooth),
    };
    item_mesh(shape, &[], &r, glam::DQuat::IDENTITY)
}
