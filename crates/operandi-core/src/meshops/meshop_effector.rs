//! Effector items (MFP-05..08, DVM-01..04): a deformer's effector is a
//! scene item with its own transform, not values on its Mesh Stack step.
//! It is a plain Locator named after the deformer ("Transform Effector"),
//! listed in the Items list, drawn and moved in the viewport and keyable
//! like any item. Its step links it by its `effector` value; the mesh
//! deforms by how far the effector has moved from its rest pose
//! (DVM-03): an effector at rest changes nothing.
//!
//! The effector's rest pose and Deformation Mode live on the item
//! (`ItemCommon::effector`, native version 136), so every mesh whose step
//! links the same effector reads the same pose (DVM-08: one effector, many
//! meshes; each mesh is deformed by the effector's place relative to it).
//!
//! Provisional:
//! - EFI-Q1: the rest pose is the effector's local transform when it was
//!   made, and changes only by Set Rest Pose (Operandi has no separate
//!   setup action yet). An item without effector settings linked as an
//!   effector rests at its setup pose (skin.rs), so an unkeyed one never
//!   deforms.
//! - EFI-Q2: the three Local rotation modes (MFP-07) all act as Local,
//!   applying only the effector's change of rotation.
//! - EFI-Q3: the effector's rest is read under its parent as the parent is
//!   now, so moving a parent of both mesh and effector deforms nothing.
use crate::scene::Transform;
use crate::{Result, Scene};
use glam::{DMat4, DQuat, DVec3};
use serde::{Deserialize, Serialize};

/// The step value that names the effector item (0 = none).
pub const EFFECTOR_KEY: &str = "effector";
/// A step value kept only from files saved before effectors were items:
/// the placement the step's own numbers made, turned into an effector
/// item when the scene opens or the step is added ([`Placement`]).
pub const PLACEMENT_KEY: &str = "placement";

/// The deformer types whose step is driven by an effector item, sorted.
const EFFECTOR_OPS: [&str; 6] = [
    crate::meshop_bend::BEND_ID,
    crate::meshop_lattice::LATTICE_ID,
    crate::meshop_magnet::MAGNET_ID,
    crate::meshop_rotate_effector::ROTATE_EFFECTOR_ID,
    crate::meshop_transform_effector::TRANSFORM_EFFECTOR_ID,
    crate::meshop_twist::TWIST_ID,
];

/// Whether steps of `type_id` are driven by an effector item.
pub fn takes_effector(type_id: &str) -> bool {
    EFFECTOR_OPS.binary_search(&type_id).is_ok()
}

/// Deformation Mode (DVM-04, MFP-07), in the reference's order; saved as
/// its word.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DeformationMode {
    /// From the effector's world placement.
    #[default]
    World,
    /// Relative to the target's setup placement, as if the target were
    /// still at rest wherever it has moved (for rigs).
    Local,
    /// As Local, applying only rotation (EFI-Q2).
    LocalYz,
    LocalXz,
    LocalXy,
}
impl DeformationMode {
    pub const ALL: [Self; 5] = [
        Self::World,
        Self::Local,
        Self::LocalYz,
        Self::LocalXz,
        Self::LocalXy,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::World => "World",
            Self::Local => "Local",
            Self::LocalYz => "Local YZ Rotation",
            Self::LocalXz => "Local XZ Rotation",
            Self::LocalXy => "Local XY Rotation",
        }
    }
    /// Whether the target is read at its setup placement.
    fn local(self) -> bool {
        self != Self::World
    }
    /// Whether only the effector's change of rotation counts.
    fn rotation_only(self) -> bool {
        matches!(self, Self::LocalYz | Self::LocalXz | Self::LocalXy)
    }
    fn code(self) -> f64 {
        Self::ALL.iter().position(|&m| m == self).unwrap_or(0) as f64
    }
    /// The script word: `world`, `local`, `localYZ`, `localXZ`, `localXY`.
    pub fn word(self) -> &'static str {
        match self {
            Self::World => "world",
            Self::Local => "local",
            Self::LocalYz => "localYZ",
            Self::LocalXz => "localXZ",
            Self::LocalXy => "localXY",
        }
    }
    /// Reads a script word, any case.
    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|m| m.word().eq_ignore_ascii_case(word))
    }
}

/// One change to an effector item ([`crate::Command::EditEffector`]).
#[derive(Clone, Debug, PartialEq)]
pub enum EffectorEdit {
    /// Its rest pose becomes where it is now (EFI-Q1).
    SetRest,
    Mode(DeformationMode),
    /// Its Enable and shaping settings (EFX-03): these values merged in,
    /// by their saved names (`enable` for Enable). Checked as its
    /// deformer type checks them (meshop_effector_settings.rs).
    Set(serde_json::Map<String, serde_json::Value>),
}

/// An effector item's own settings (`ItemCommon::effector`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Effector {
    /// The local transform it deforms nothing at (DVM-03, EFI-Q1).
    pub rest: Transform,
    #[serde(default, skip_serializing_if = "is_world")]
    pub mode: DeformationMode,
    /// EFX-01/03: the deformer type it is (its step's type id), which
    /// names its section ("Bend Effector") and lists its settings. Empty
    /// on one saved before its settings moved here: it takes the type of
    /// the first step that links it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub kind: String,
    /// EFX-03: its own Enable; it and its operator's must both be on.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub enabled: bool,
    /// EFX-03: the settings that shape the deformation (Bend's Axis,
    /// Angle ...), by their saved names; one left out is at its default.
    /// Native version 141 (meshop_effector_settings.rs).
    #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub settings: serde_json::Map<String, serde_json::Value>,
}
impl Default for Effector {
    fn default() -> Self {
        Self {
            rest: Transform::default(),
            mode: DeformationMode::World,
            kind: String::new(),
            enabled: true,
            settings: serde_json::Map::new(),
        }
    }
}
fn is_world(m: &DeformationMode) -> bool {
    *m == DeformationMode::World
}
fn yes() -> bool {
    true
}
fn is_yes(b: &bool) -> bool {
    *b
}

impl crate::ItemData {
    /// An effector item (MFP-05).
    pub fn is_effector(&self) -> bool {
        self.common.effector.is_some()
    }
}

/// Where an effector is, in the deformed mesh's own space: now and at
/// rest. What an effector step reads ([`crate::meshop_types::OpContext::effector`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EffectorFrame {
    /// Effector space to mesh space, now.
    pub current: DMat4,
    /// Effector space to mesh space, at rest.
    pub rest: DMat4,
}
impl EffectorFrame {
    /// The frame of an effector that hasn't moved from `at`.
    pub fn at_rest(at: DMat4) -> Self {
        Self {
            current: at,
            rest: at,
        }
    }
    /// How the effector moved from rest, as a move of mesh-space points
    /// (MFP-07: Transform Effector).
    pub fn delta(&self) -> DMat4 {
        self.current * self.rest.inverse()
    }
    /// The effector's position now.
    pub fn position(&self) -> DVec3 {
        self.current.w_axis.truncate()
    }
    /// How the effector turned from rest (MFP-08: Rotation Effector).
    pub fn turn(&self) -> DQuat {
        let (_, now, _) = self.current.to_scale_rotation_translation();
        let (_, rest, _) = self.rest.to_scale_rotation_translation();
        (now * rest.inverse()).normalize()
    }
    /// Where the effector is now and which way it faces, its scale left
    /// out (DVM-02: Bend and Twist take their base and direction from it;
    /// scale only sizes its drawing).
    pub fn pose(&self) -> (DQuat, DVec3) {
        let (_, turn, at) = self.current.to_scale_rotation_translation();
        (turn.normalize(), at)
    }
    fn reads(&self) -> [f64; 32] {
        let mut out = [0.; 32];
        out[..16].copy_from_slice(&self.current.to_cols_array());
        out[16..].copy_from_slice(&self.rest.to_cols_array());
        out
    }
    fn from_reads(r: &[f64]) -> Option<Self> {
        let current = DMat4::from_cols_slice(r.get(..16)?);
        let rest = DMat4::from_cols_slice(r.get(16..32)?);
        (current.is_finite() && rest.is_finite()).then_some(Self { current, rest })
    }
}

/// Why a step has no effector frame (shown on its row).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoEffector {
    /// Its Effector value is none.
    Unset,
    /// The linked item is gone, or its placement can't be read.
    Missing,
}
impl NoEffector {
    fn code(self) -> f64 {
        match self {
            Self::Unset => 0.,
            Self::Missing => 2.,
        }
    }
    pub fn why(self) -> &'static str {
        match self {
            Self::Unset => "No effector: pick one in its Effector row; nothing moves",
            Self::Missing => "Its effector item is gone; nothing moves",
        }
    }
}
/// The status code of a read that found the effector.
const FOUND: f64 = 1.;
/// How many numbers a found effector's reads take: status, mode and two
/// 4x4 matrices.
const FOUND_LEN: usize = 2 + 32;

/// How many of reads `r` are the effector's place ([`scene_reads`]); its
/// settings follow when it was found (meshop_effector_settings.rs).
pub fn found_len(r: &[f64]) -> usize {
    match r.first() {
        Some(&s) if s == FOUND => FOUND_LEN,
        Some(_) => 1,
        None => 0,
    }
}

/// How many of reads `r` are the effector's own (its place and, when
/// found, its settings); the rest belong to the step (its control places).
pub fn reads_len(r: &[f64]) -> usize {
    let n = found_len(r);
    if n == FOUND_LEN {
        n + crate::meshops::meshop_effector_settings::reads_len(r.get(n..).unwrap_or(&[]))
    } else {
        n
    }
}

/// What a step linking `effector` reads for mesh `item`: a status, then
/// (when found) the Deformation Mode and the [`EffectorFrame`].
pub fn scene_reads(scene: &Scene, item: u64, effector: u64) -> Vec<f64> {
    match frame_in(scene, item, effector) {
        Ok((mode, frame)) => [&[FOUND, mode.code()][..], &frame.reads()].concat(),
        Err(why) => vec![why.code()],
    }
}
/// The frame [`scene_reads`] measured, or why there is none.
pub fn frame_from_reads(r: &[f64]) -> std::result::Result<EffectorFrame, NoEffector> {
    match r.first() {
        Some(&s) if s == FOUND => EffectorFrame::from_reads(&r[2..]).ok_or(NoEffector::Missing),
        Some(&s) if s == NoEffector::Unset.code() => Err(NoEffector::Unset),
        _ => Err(NoEffector::Missing),
    }
}

/// The effector `effector` seen from mesh `item` (DVM-04 picks which
/// placement of the mesh it is read against).
fn frame_in(
    scene: &Scene,
    item: u64,
    effector: u64,
) -> std::result::Result<(DeformationMode, EffectorFrame), NoEffector> {
    if effector == 0 {
        return Err(NoEffector::Unset);
    }
    let e = scene.item(effector).ok_or(NoEffector::Missing)?;
    let settings = e.common.effector.as_deref();
    let mode = settings.map_or(DeformationMode::World, |s| s.mode);
    let now = scene
        .world_matrix(effector)
        .map_err(|_| NoEffector::Missing)?;
    let parent = match e.parent {
        Some(p) => scene.world_matrix(p).map_err(|_| NoEffector::Missing)?,
        None => DMat4::IDENTITY,
    };
    let rest_local = match settings {
        Some(s) => s.rest.matrix(),
        None => crate::skin::setup_local(scene, effector),
    };
    let rest = parent * rest_local;
    let mesh = if mode.local() {
        crate::skin::setup_world(scene, item).map_err(|_| NoEffector::Missing)?
    } else {
        scene.world_matrix(item).map_err(|_| NoEffector::Missing)?
    };
    let into = mesh.inverse();
    if !into.is_finite() {
        return Err(NoEffector::Missing);
    }
    let mut frame = EffectorFrame {
        current: into * now,
        rest: into * rest,
    };
    if mode.rotation_only() {
        // EFI-Q2: only the turn counts, about where the effector rests.
        let (_, turn, _) = frame.current.to_scale_rotation_translation();
        let (scale, rest_turn, at) = frame.rest.to_scale_rotation_translation();
        let _ = rest_turn;
        frame.current = DMat4::from_scale_rotation_translation(scale, turn, at);
    }
    Ok((mode, frame))
}

/// A step's own placement, from before effectors were items: the rest and
/// current placement its numbers made, in the mesh's own space (16
/// numbers each, column by column). Turned into an effector item.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Placement {
    pub rest: Vec<f64>,
    pub current: Vec<f64>,
}
impl Placement {
    pub fn new(rest: DMat4, current: DMat4) -> Self {
        Self {
            rest: rest.to_cols_array().to_vec(),
            current: current.to_cols_array().to_vec(),
        }
    }
    /// The frame it stands for, when its numbers are whole.
    pub fn frame(&self) -> Option<EffectorFrame> {
        if self.rest.len() != 16 || self.current.len() != 16 {
            return None;
        }
        EffectorFrame::from_reads(&[&self.current[..], &self.rest[..]].concat())
    }
}

/// A step's [`Placement`] value, when it has one.
pub fn placement_of(values: &serde_json::Value) -> Option<Placement> {
    serde_json::from_value(values.get(PLACEMENT_KEY)?.clone()).ok()
}

impl Scene {
    /// Adds an effector item named after `label` ("Transform Effector")
    /// for mesh `mesh`: a plain Locator beside it (same parent), resting
    /// at `frame.rest` and placed at `frame.current` (both in the mesh's
    /// space). Returns its id.
    pub fn add_effector_item(
        &mut self,
        mesh: u64,
        label: &str,
        frame: EffectorFrame,
    ) -> Result<u64> {
        let mesh_item = self.item(mesh).ok_or("Missing mesh item")?;
        let parent = mesh_item.parent;
        let mesh_world = self.world_matrix(mesh)?;
        let parent_world = match parent {
            Some(p) => self.world_matrix(p)?,
            None => DMat4::IDENTITY,
        };
        let into_parent = parent_world.inverse();
        let local = |m: DMat4| {
            crate::item_shear::from_matrix(into_parent * mesh_world * m, &Transform::default())
                .ok_or("The effector's placement squashes it flat")
        };
        let rest = local(frame.rest)?;
        let now = local(frame.current)?;
        let id = self.add_locator_kind(crate::locator::LocatorKind::Plain, label)?;
        let item = self.item_mut(id).ok_or("Missing new effector")?;
        item.parent = parent;
        item.transform = now;
        item.common.effector = Some(Box::new(Effector {
            rest,
            ..Effector::default()
        }));
        self.place_after(mesh, id);
        Ok(id)
    }

    /// [`Command::EditEffector`](crate::Command): its undo step's name.
    pub fn edit_effector(&mut self, id: u64, edit: &EffectorEdit) -> Result<&'static str> {
        let changed = match edit {
            EffectorEdit::SetRest => self.set_effector_rest(id)?,
            EffectorEdit::Mode(m) => self.set_effector_mode(id, *m)?,
            EffectorEdit::Set(changes) => self.set_effector_settings(id, changes)?,
        };
        if !changed {
            return Err(match edit {
                EffectorEdit::SetRest => "The effector is at its rest pose already",
                EffectorEdit::Mode(_) => "The effector has that Deformation Mode already",
                EffectorEdit::Set(_) => "The effector has those settings already",
            }
            .into());
        }
        Ok(match edit {
            EffectorEdit::SetRest => "Set Rest Pose",
            EffectorEdit::Mode(_) => "Deformation Mode",
            EffectorEdit::Set(_) => "Effector Settings",
        })
    }

    /// Set Rest Pose: effector `id`'s rest becomes where it is now, so it
    /// stops deforming until moved again (EFI-Q1). Returns whether
    /// anything changed.
    pub fn set_effector_rest(&mut self, id: u64) -> Result<bool> {
        let item = self.item_mut(id).ok_or("Missing item")?;
        let now = item.transform.clone();
        let e = item
            .common
            .effector
            .as_deref_mut()
            .ok_or("That item isn't an effector")?;
        if e.rest == now {
            return Ok(false);
        }
        e.rest = now;
        Ok(true)
    }

    /// Effector `id`'s Deformation Mode becomes `mode`. Returns whether
    /// anything changed.
    pub fn set_effector_mode(&mut self, id: u64, mode: DeformationMode) -> Result<bool> {
        let e = self
            .item_mut(id)
            .ok_or("Missing item")?
            .common
            .effector
            .as_deref_mut()
            .ok_or("That item isn't an effector")?;
        if e.mode == mode {
            return Ok(false);
        }
        e.mode = mode;
        Ok(true)
    }

    /// The meshes whose stack has a step linking effector `id`, with the
    /// step ids, in item order.
    pub fn effector_users(&self, id: u64) -> Vec<(u64, u64)> {
        let mut out = Vec::new();
        for item in &self.items {
            for op in item.mesh_stack.iter().flat_map(|s| &s.ops) {
                if effector_of(&op.kind) == Some(id) {
                    out.push((item.id, op.id));
                }
            }
        }
        out
    }
}

/// The effector item a step links, if it takes one and links one.
pub fn effector_of(kind: &crate::mesh_stack::OpKind) -> Option<u64> {
    if !takes_effector(kind.type_id()) {
        return None;
    }
    kind.values()
        .get(EFFECTOR_KEY)
        .and_then(|v| v.as_u64())
        .filter(|&id| id != 0)
}

/// Gives step `op` of mesh `item` a new effector item when it takes one
/// and links none: placed where its old [`Placement`] put it (and the
/// placement value dropped), or at rest at the mesh's origin. Returns the
/// new item's id. Steps that already link an effector are left alone.
pub fn adopt_effector(scene: &mut Scene, item: u64, op: u64) -> Result<Option<u64>> {
    let Some(kind) = scene
        .item(item)
        .and_then(|i| i.mesh_stack.as_ref())
        .and_then(|s| s.ops.iter().find(|o| o.id == op))
        .map(|o| o.kind.clone())
    else {
        return Ok(None);
    };
    if !takes_effector(kind.type_id()) || effector_of(&kind).is_some() {
        return Ok(None);
    }
    let values = kind.values();
    let frame = placement_of(&values)
        .and_then(|p| p.frame())
        .unwrap_or(EffectorFrame::at_rest(DMat4::IDENTITY));
    let id = scene.add_effector_item(item, &effector_name(&kind.label()), frame)?;
    let mut changes = serde_json::Map::new();
    changes.insert(EFFECTOR_KEY.into(), id.into());
    if values.get(PLACEMENT_KEY).is_some() {
        changes.insert(PLACEMENT_KEY.into(), serde_json::Value::Null);
    }
    if kind.type_id() == crate::meshop_lattice::LATTICE_ID {
        // MFP-05: the Lattice's grid of control locators.
        let own = crate::meshop_lattice::make_controls(scene, &values, id, &frame)?;
        for key in [
            crate::meshops::meshop_effector_controls::CONTROLS_KEY,
            "offsets",
        ] {
            changes.insert(key.into(), own[key].clone());
        }
    }
    let new_kind = kind.with_values(&changes)?;
    if let Some(o) = scene
        .item_mut(item)
        .and_then(|i| i.mesh_stack.as_mut())
        .and_then(|s| s.ops.iter_mut().find(|o| o.id == op))
    {
        o.kind = new_kind;
    }
    Ok(Some(id))
}

/// The name of a new effector item for a step labelled `label`: "Bend"
/// makes a "Bend Effector" (DVM-09); "Transform Effector" stays as it is.
pub fn effector_name(label: &str) -> String {
    if label.ends_with("Effector") {
        label.into()
    } else {
        format!("{label} Effector")
    }
}

/// At open: every effector step saved before effectors were items (it
/// still has its own [`Placement`]) gets an effector item, placed so the
/// scene deforms as it did when it was saved (MFP-05). A newer step whose
/// Effector was set to none stays that way, so a scene reopens as saved.
pub fn adopt_effector_items(scene: &mut Scene) {
    let steps: Vec<(u64, u64)> = scene
        .items
        .iter()
        .flat_map(|i| {
            i.mesh_stack
                .iter()
                .flat_map(|s| &s.ops)
                .filter(|o| {
                    takes_effector(o.kind.type_id())
                        && effector_of(&o.kind).is_none()
                        && placement_of(&o.kind.values()).is_some()
                })
                .map(move |o| (i.id, o.id))
        })
        .collect();
    for (item, op) in steps {
        // A step whose item can't be made keeps its placement and runs
        // from it ([`effector_frame`]); nothing is lost.
        let _ = adopt_effector(scene, item, op);
    }
}

/// The frame a step runs with: its effector item's (from `reads`), else
/// its old [`Placement`], else why it has none.
pub fn effector_frame(
    reads: &[f64],
    values: &serde_json::Value,
) -> std::result::Result<EffectorFrame, NoEffector> {
    match frame_from_reads(reads) {
        Ok(f) => Ok(f),
        Err(why) => placement_of(values).and_then(|p| p.frame()).ok_or(why),
    }
}

/// Values of an effector step saved before effectors were items (its
/// version below the current one): the [`Placement`] its own numbers made
/// and the values left for its current form. `None` when the type had no
/// placement numbers.
pub(crate) fn upgrade(
    type_id: &str,
    version: u32,
    values: &serde_json::Value,
) -> Result<Option<(Placement, serde_json::Value)>> {
    let _ = version;
    Ok(match type_id {
        crate::meshop_transform_effector::TRANSFORM_EFFECTOR_ID => {
            Some(crate::meshop_transform_effector::from_v1(values)?)
        }
        crate::meshop_rotate_effector::ROTATE_EFFECTOR_ID => {
            Some(crate::meshop_rotate_effector::from_v1(values)?)
        }
        crate::meshop_bend::BEND_ID => Some(crate::meshop_bend::from_v2(values)?),
        crate::meshop_twist::TWIST_ID => Some(crate::meshop_twist::from_v2(values)?),
        crate::meshop_magnet::MAGNET_ID => Some(crate::meshop_magnet::from_v1(values)?),
        crate::meshop_lattice::LATTICE_ID => Some(crate::meshop_lattice::from_v1(values)?),
        _ => None,
    })
}

/// Number `key` of old values `v`, or `default` when it isn't there.
pub(crate) fn old_number(v: &serde_json::Value, key: &str, default: f64) -> Result<f64> {
    match v.get(key) {
        None | Some(serde_json::Value::Null) => Ok(default),
        Some(x) => x
            .as_f64()
            .filter(|x| x.is_finite())
            .ok_or_else(|| format!("{key} must be a number")),
    }
}

/// Old values `v` without `keys`: what the current form reads.
pub(crate) fn without(v: &serde_json::Value, keys: &[&str]) -> serde_json::Value {
    let mut map = v.as_object().cloned().unwrap_or_default();
    for k in keys {
        map.remove(*k);
    }
    serde_json::Value::Object(map)
}

impl crate::Editor {
    /// After step `op` was added to mesh `item`: a new effector item when
    /// it links none, then the effector selected with the step picked
    /// (DVM-13: adding a deformer selects its effector and influence), so
    /// the ordinary W/E/R tools move it (MFP-16).
    /// An error puts the scene back as it was `before` the step.
    pub(crate) fn attach_effector(&mut self, item: u64, op: u64, before: &Scene) -> Result<()> {
        if let Err(e) = adopt_effector(&mut self.scene, item, op).and_then(|_| {
            crate::meshops::meshop_effector_settings::flush(&mut self.scene, item, op)
        }) {
            self.scene = before.clone();
            return Err(e);
        }
        let linked = self
            .scene
            .item(item)
            .and_then(|i| i.mesh_stack.as_ref())
            .and_then(|s| s.ops.iter().find(|o| o.id == op))
            .and_then(|o| effector_of(&o.kind));
        if let Some(e) = linked {
            self.scene.select_item(Some(e));
        }
        Ok(())
    }

    /// The mesh whose Mesh Stack is shown and edited: the active item when
    /// it has a stack, or, while an effector is selected (MFP-16), the
    /// mesh whose picked step links it, else the first mesh it drives.
    pub fn stack_owner(&self) -> Option<&crate::Item> {
        let active = self.scene.active()?;
        if active.takes_mesh_stack() {
            return Some(active);
        }
        if !active.is_effector() {
            return None;
        }
        let users = self.scene.effector_users(active.id);
        let picked = self
            .meshop_row
            .filter(|r| users.iter().any(|&(i, o)| i == r.item && Some(o) == r.op))
            .map(|r| r.item);
        let mesh = picked.or_else(|| users.first().map(|&(i, _)| i))?;
        self.scene.item(mesh)
    }
}
