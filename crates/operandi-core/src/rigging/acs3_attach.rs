//! ACS3 port, attachments and resolutions (BEHAVIOR-ACS-FEATURES ACS-13,
//! ACS-41): **rigid meshes** (parts that just follow one joint: a helmet,
//! buttons), **bind proxies** (light stand-ins, one rigid piece per joint)
//! and **resolutions** (named sets of meshes shown together: the full
//! mesh, the proxies...).
//!
//! Ported from Auto Character System 3 by Lukasz Pazera
//! (github.com/lukpazera/AutoCharacterSystem), Copyright (c) 2024 Lukasz
//! Pazera, MIT licence: LICENSES/MIT-AutoCharacterSystem.txt (also in
//! NOTICE). Sources: `rs/attach_op.py`, `rs/attach_set.py`
//! (`attachItem`: the item keeps its place and follows its bind locator
//! through a transform link), `rs/resolutions.py`,
//! `servers/rs_cmd_bind_proxyAutoSetup.py` (proxies cut from the bind
//! mesh by weight map), `servers/rs_cmd_bind_boxProxyAutoSetup.py` (a box
//! per bone, 0.3 of its length across) and `servers/rs_cmd_bind_resolution.py`.
//!
//! An attachment is a Transform constraint (rig.rs) from the item to its
//! joint holding the item's rest offset, tagged with the rig (acs3_links
//! tags), so it follows the joint rigidly.
//!
//! PROVISIONAL (ACSF-Q35..Q37 in docs/SPECIFICATION_QUESTIONS.md): a
//! polygon of a proxy goes to the joint with the most weight summed over
//! its points; proxies aren't doubled-sided or subdivided; the first
//! proxy setup on a rig with no resolutions puts its bind meshes in a
//! "Default" resolution first, so switching shows one or the other.
use crate::character_rig::CharacterRig;
use crate::rig::Piece;
use crate::skin_commands::skin_op;
use crate::{Face, Mesh, Result, Scene};
use glam::{DMat4, DVec3};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What an attached item is to the rig (ACS3 attachment set types).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AttachKind {
    /// A rigid mesh (ACS3 `RIGID_MESHES`).
    Rigid,
    /// A bind proxy (ACS3 `BIND_PROXIES`).
    Proxy,
}

impl AttachKind {
    pub fn name(self) -> &'static str {
        match self {
            AttachKind::Rigid => "rigid",
            AttachKind::Proxy => "proxy",
        }
    }
}

/// An item that follows one joint of the rig.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Attachment {
    pub kind: AttachKind,
    pub item: u64,
    pub joint: u64,
}

/// ACS-13: a named set of meshes shown together.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Resolution {
    pub name: String,
    #[serde(default)]
    pub meshes: Vec<u64>,
}

/// The resolution the first proxy setup puts a rig's bind meshes in.
pub const DEFAULT_RESOLUTION: &str = "Default";
/// ACS3 `rs.bind.proxyAutoSetup`'s default resolution name.
pub const PROXY_RESOLUTION: &str = "Proxy";
/// ACS3 `rs.bind.boxProxyAutoSetup`'s default resolution name.
pub const BOX_PROXY_RESOLUTION: &str = "Box Proxy";
/// A box proxy's width and height as a share of its bone's length (ACS3
/// boxProxyAutoSetup, sizeFrom length).
const BOX_WIDTH: f64 = 0.3;
/// A weight at or below this doesn't claim a polygon for its joint.
const NO_WEIGHT: f64 = 1e-9;

fn name(scene: &Scene, id: u64) -> String {
    scene
        .item(id)
        .map_or_else(|| id.to_string(), |i| i.name.clone())
}

/// The tag on the constraints attachments make for the rig at `root`.
fn tag(root: u64) -> String {
    crate::acs3_links::tag("attach", root)
}

fn rig_mut(scene: &mut Scene, root: u64) -> Result<&mut CharacterRig> {
    scene
        .character_rig_mut(root)
        .ok_or_else(|| "No such rig".into())
}

// ------------------------------------------------------------ attach

/// Removes `item`'s attachment constraint of rig `root`.
fn drop_link(scene: &mut Scene, root: u64, item: u64) {
    let t = tag(root);
    scene
        .animation
        .rig
        .pieces
        .retain(|p| !(p.item == item && p.names.get("acs3") == Some(&t)));
}

/// ACS3 `AttachmentSet.attachItem`: `items` keep where they are and follow
/// `joint` rigidly from now on (a tagged Transform constraint with their
/// rest offset). An item attached before moves to the new joint. Run in
/// Setup mode, so the offset is from the rest pose.
pub fn attach(
    scene: &mut Scene,
    root: u64,
    items: &[u64],
    joint: u64,
    kind: AttachKind,
) -> Result<()> {
    let rig = scene.character_rig(root).ok_or("No such rig")?.clone();
    if !rig.joints.iter().any(|p| p.item == joint) {
        return Err(format!("{} isn't a joint of this rig", name(scene, joint)));
    }
    let joint_world = scene.world_matrix(joint)?;
    for &item in items {
        if scene.item(item).is_none() || rig.owns(item) {
            return Err(format!(
                "{} can't be attached to the rig",
                name(scene, item)
            ));
        }
        let offset = joint_world.inverse() * scene.world_matrix(item)?;
        drop_link(scene, root, item);
        let id = crate::acs3_links::new_id(scene)?;
        let mut piece = Piece::new(id, "transform", item, vec![joint]);
        piece.set_offset_matrix(offset);
        piece.names.insert("acs3".into(), tag(root));
        scene.animation.rig.pieces.push(piece);
        let c = rig_mut(scene, root)?;
        c.attachments.retain(|a| a.item != item);
        c.attachments.push(Attachment { kind, item, joint });
    }
    Ok(())
}

/// ACS3 `detachItem`: `items` stop following the rig and stay where they
/// are now.
pub fn detach(scene: &mut Scene, root: u64, items: &[u64]) -> Result<()> {
    let rig = scene.character_rig(root).ok_or("No such rig")?;
    for &item in items {
        if !rig.attachments.iter().any(|a| a.item == item) {
            return Err(format!("{} isn't attached to the rig", name(scene, item)));
        }
    }
    for &item in items {
        // Keep it where the rig had it.
        let world = crate::rig_commands::evaluated_world(scene, item);
        drop_link(scene, root, item);
        let parent = scene
            .item(item)
            .and_then(|i| i.parent)
            .map_or(DMat4::IDENTITY, |p| {
                scene.world_matrix(p).unwrap_or_default()
            });
        let local = parent.inverse() * world;
        let it = scene.item_mut(item).ok_or("No item")?;
        let (s, q, t) = local.to_scale_rotation_translation();
        it.transform.translation = t;
        it.transform.rotation = it.transform.angles_for(q);
        it.transform.scale = s;
    }
    rig_mut(scene, root)?
        .attachments
        .retain(|a| !items.contains(&a.item));
    Ok(())
}

// ------------------------------------------------------------ proxies

/// `mesh`'s polygons cut into one mesh per joint (ACS3
/// `rs.mesh.partitionByWeights`): each polygon goes to the joint whose map
/// has the most weight summed over its points. Points are in `world`.
fn cut_by_weights(mesh: &Mesh, world: DMat4, joints: &[(u64, String)]) -> Vec<(usize, Mesh)> {
    let maps = &mesh.attributes.point_weights;
    let mut pieces: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (f, face) in mesh.faces.iter().enumerate() {
        let best = joints
            .iter()
            .enumerate()
            .map(|(k, (_, map))| {
                let sum: f64 = maps
                    .get(map)
                    .map_or(0., |w| face.vertices.iter().filter_map(|v| w.get(v)).sum());
                (k, sum)
            })
            .filter(|(_, s)| *s > NO_WEIGHT)
            .max_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((k, _)) = best {
            pieces.entry(k).or_default().push(f);
        }
    }
    pieces
        .into_iter()
        .map(|(k, faces)| (k, sub_mesh(mesh, &faces, world)))
        .collect()
}

/// The polygons `faces` of `mesh` as a mesh of their own, points placed by
/// `world`.
fn sub_mesh(mesh: &Mesh, faces: &[usize], world: DMat4) -> Mesh {
    let mut remap: BTreeMap<u32, u32> = BTreeMap::new();
    let mut out = Mesh::default();
    let mut list: Vec<Face> = Vec::with_capacity(faces.len());
    for &f in faces {
        let mut face = mesh.faces[f].clone();
        for v in &mut face.vertices {
            let next = remap.len() as u32;
            *v = *remap.entry(*v).or_insert_with(|| {
                out.vertices
                    .push(world.transform_point3(mesh.vertices[*v as usize]));
                next
            });
        }
        list.push(face);
    }
    out.faces = list.into();
    out
}

/// A box from joint `a` to `b` (world points), `BOX_WIDTH` of its length
/// across, square to the joint's own X axis `side` where it can be.
fn bone_box(a: DVec3, b: DVec3, side: DVec3) -> Mesh {
    let along = b - a;
    let z = along.normalize_or_zero();
    let mut x = (side - z * side.dot(z)).normalize_or_zero();
    if x == DVec3::ZERO {
        x = z.any_orthonormal_vector();
    }
    let y = z.cross(x);
    let half = along.length() * BOX_WIDTH * 0.5;
    let mut mesh = Mesh::default();
    for k in 0..8 {
        let end = if k & 4 == 0 { a } else { b };
        let sx = if k & 1 == 0 { -half } else { half };
        let sy = if k & 2 == 0 { -half } else { half };
        mesh.vertices.push(end + x * sx + y * sy);
    }
    // Outward facing quads of the eight corners above.
    let quads: [[u32; 4]; 6] = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    mesh.faces = quads
        .iter()
        .map(|q| Face {
            vertices: q.to_vec(),
            uv: None,
            material: Default::default(),
            smooth: false,
            part: None,
            material_label: None,
        })
        .collect::<Vec<_>>()
        .into();
    mesh
}

/// A new mesh item named `label` holding `mesh` (points in world space,
/// the item at the origin).
fn add_mesh_item(scene: &mut Scene, label: &str, mesh: Mesh) -> Result<u64> {
    scene.new_mesh_named(Some(label.to_owned()))?;
    let id = scene.items.last().expect("made").id;
    scene.item_mut(id).expect("made").mesh = mesh.into();
    Ok(id)
}

/// The rig's bound bind meshes in its current resolution (ACS3
/// `RESOLUTION_BIND_MESHES`): all of them when it has none.
fn resolution_bind_meshes(scene: &Scene, rig: &CharacterRig) -> Vec<u64> {
    let current = current(rig);
    rig.bind_meshes
        .iter()
        .copied()
        .filter(|&m| crate::rigging::acs3_bind::is_bound(scene, rig, m))
        .filter(|m| current.is_none_or(|r| r.meshes.contains(m)))
        .collect()
}

/// Before the first proxies: the bind meshes go in a "Default"
/// resolution, so switching to the proxies hides them.
fn ensure_default_resolution(scene: &mut Scene, root: u64) -> Result<()> {
    let rig = rig_mut(scene, root)?;
    if rig.resolutions.is_empty() && !rig.bind_meshes.is_empty() {
        rig.resolutions.push(Resolution {
            name: DEFAULT_RESOLUTION.into(),
            meshes: rig.bind_meshes.clone(),
        });
    }
    Ok(())
}

/// Puts `meshes` in a new resolution `label` and shows it.
fn add_proxy_resolution(scene: &mut Scene, root: u64, label: &str, meshes: Vec<u64>) -> Result<()> {
    ensure_default_resolution(scene, root)?;
    add_resolution(scene, root, label, &meshes)?;
    rig_mut(scene, root)?.resolution = Some(label.to_owned());
    Ok(())
}

/// ACS3 `rs.bind.proxyAutoSetup`: each bound bind mesh (in the current
/// resolution) is cut into one rigid piece per joint by its weights, each
/// piece attached to its joint as a proxy, all in a new resolution
/// `label` that is then shown. Returns the proxies.
pub fn proxy_setup(scene: &mut Scene, root: u64, label: &str) -> Result<Vec<u64>> {
    let rig = scene.character_rig(root).ok_or("No such rig")?.clone();
    let meshes = resolution_bind_meshes(scene, &rig);
    if meshes.is_empty() {
        return Err("Bind meshes to the rig first".into());
    }
    let mut made = Vec::new();
    for m in meshes {
        let (_, v) = skin_op(scene, m)?;
        let joints: Vec<(u64, String)> = v
            .joints
            .iter()
            .copied()
            .zip(v.maps.iter().cloned())
            .collect();
        let world = scene.world_matrix(m)?;
        let mesh = scene.item(m).expect("listed").mesh.open().clone();
        for (k, piece) in cut_by_weights(&mesh, world, &joints) {
            let (joint, map) = &joints[k];
            let label = format!("{} {map} (Proxy)", name(scene, m));
            let id = add_mesh_item(scene, &label, piece)?;
            attach(scene, root, &[id], *joint, AttachKind::Proxy)?;
            made.push(id);
        }
    }
    add_proxy_resolution(scene, root, label, made.clone())?;
    Ok(made)
}

/// ACS3 `rs.bind.boxProxyAutoSetup`: a box along each joint's bone (to
/// its first child joint), `BOX_WIDTH` of its length across, attached to
/// the joint as a proxy, all in a new resolution `label` that is then
/// shown. Returns the boxes.
pub fn box_proxy_setup(scene: &mut Scene, root: u64, label: &str) -> Result<Vec<u64>> {
    let rig = scene.character_rig(root).ok_or("No such rig")?.clone();
    let mut made = Vec::new();
    for p in &rig.joints {
        let Some(child) = rig
            .joints
            .iter()
            .find(|c| scene.item(c.item).and_then(|i| i.parent) == Some(p.item))
        else {
            continue;
        };
        let w = scene.world_matrix(p.item)?;
        let (a, b) = (
            w.w_axis.truncate(),
            scene.world_matrix(child.item)?.w_axis.truncate(),
        );
        if a.distance(b) <= NO_WEIGHT {
            continue;
        }
        let box_mesh = bone_box(a, b, w.x_axis.truncate());
        let id = add_mesh_item(
            scene,
            &format!("BoxProxy_{}", name(scene, p.item)),
            box_mesh,
        )?;
        attach(scene, root, &[id], p.item, AttachKind::Proxy)?;
        made.push(id);
    }
    if made.is_empty() {
        return Err("Build the skeleton first".into());
    }
    add_proxy_resolution(scene, root, label, made.clone())?;
    Ok(made)
}

// ------------------------------------------------------------ resolutions

/// The rig's current resolution, if it has one.
pub fn current(rig: &CharacterRig) -> Option<&Resolution> {
    let name = rig.resolution.as_deref()?;
    rig.resolutions.iter().find(|r| r.name == name)
}

/// ACS3 `Resolutions.addResolution`: a new resolution holding `meshes`.
pub fn add_resolution(scene: &mut Scene, root: u64, label: &str, meshes: &[u64]) -> Result<()> {
    let label = label.trim();
    if label.is_empty() {
        return Err("Give the resolution a name".into());
    }
    check_meshes(scene, meshes)?;
    let rig = rig_mut(scene, root)?;
    if rig.resolutions.iter().any(|r| r.name == label) {
        return Err(format!("There's a resolution called {label} already"));
    }
    rig.resolutions.push(Resolution {
        name: label.to_owned(),
        meshes: meshes.to_vec(),
    });
    Ok(())
}

fn check_meshes(scene: &Scene, meshes: &[u64]) -> Result<()> {
    for &m in meshes {
        if !scene.item(m).is_some_and(|i| i.is_mesh()) {
            return Err(format!("{} isn't a mesh item", name(scene, m)));
        }
    }
    Ok(())
}

fn resolution_mut<'a>(rig: &'a mut CharacterRig, label: &str) -> Result<&'a mut Resolution> {
    rig.resolutions
        .iter_mut()
        .find(|r| r.name == label)
        .ok_or_else(|| format!("No resolution called {label}"))
}

/// ACS3 `removeResolution`; the meshes stay. Removing the current one
/// shows everything.
pub fn remove_resolution(scene: &mut Scene, root: u64, label: &str) -> Result<()> {
    let rig = rig_mut(scene, root)?;
    resolution_mut(rig, label)?;
    rig.resolutions.retain(|r| r.name != label);
    if rig.resolution.as_deref() == Some(label) {
        rig.resolution = None;
    }
    Ok(())
}

/// ACS3 `renameResolution`.
pub fn rename_resolution(scene: &mut Scene, root: u64, label: &str, to: &str) -> Result<()> {
    let to = to.trim();
    if to.is_empty() {
        return Err("Give the resolution a name".into());
    }
    let rig = rig_mut(scene, root)?;
    if to != label && rig.resolutions.iter().any(|r| r.name == to) {
        return Err(format!("There's a resolution called {to} already"));
    }
    resolution_mut(rig, label)?.name = to.to_owned();
    if rig.resolution.as_deref() == Some(label) {
        rig.resolution = Some(to.to_owned());
    }
    Ok(())
}

/// ACS3 `currentResolution`: shows `label`'s meshes and hides the other
/// resolutions' (meshes in none always show); `None` shows them all.
pub fn set_resolution(scene: &mut Scene, root: u64, label: Option<&str>) -> Result<()> {
    let rig = rig_mut(scene, root)?;
    if let Some(l) = label {
        resolution_mut(rig, l)?;
    }
    rig.resolution = label.map(str::to_owned);
    Ok(())
}

/// ACS3 `addToResolution` / `removeFromResolution` for `meshes`.
pub fn assign_resolution(
    scene: &mut Scene,
    root: u64,
    label: &str,
    meshes: &[u64],
    add: bool,
) -> Result<()> {
    check_meshes(scene, meshes)?;
    let r = resolution_mut(rig_mut(scene, root)?, label)?;
    if add {
        for &m in meshes {
            if !r.meshes.contains(&m) {
                r.meshes.push(m);
            }
        }
    } else {
        r.meshes.retain(|m| !meshes.contains(m));
    }
    Ok(())
}

/// ACS-13: whether a rig's current resolution hides item `id` (it is in
/// another of the rig's resolutions, not the current one).
pub fn hidden_by_resolution(rig: &CharacterRig, id: u64) -> bool {
    let Some(cur) = current(rig) else {
        return false;
    };
    !cur.meshes.contains(&id) && rig.resolutions.iter().any(|r| r.meshes.contains(&id))
}

/// Deleted items leave the rig's attachments and resolutions.
pub fn sync(rig: &mut CharacterRig, exists: &dyn Fn(u64) -> bool) {
    rig.attachments
        .retain(|a| exists(a.item) && exists(a.joint));
    for r in &mut rig.resolutions {
        r.meshes.retain(|m| exists(*m));
    }
}

/// The query's view of the rig's attachments and resolutions.
pub fn json(scene: &Scene, rig: &CharacterRig) -> serde_json::Value {
    let attachments: Vec<serde_json::Value> = rig
        .attachments
        .iter()
        .map(|a| {
            serde_json::json!({
                "kind": a.kind.name(), "item": a.item, "name": name(scene, a.item),
                "joint": a.joint, "role": rig.role_of(a.joint),
            })
        })
        .collect();
    serde_json::json!({
        "attachments": attachments,
        "resolutions": rig.resolutions.iter().map(|r| serde_json::json!({"name": r.name, "meshes": r.meshes})).collect::<Vec<_>>(),
        "resolution": rig.resolution,
    })
}
