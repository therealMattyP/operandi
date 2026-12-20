//! ACS3 port, bind tools (BEHAVIOR-ACS-FEATURES ACS-41..43): the rig's
//! list of bind meshes, and the tools that bind, unbind, copy, transfer,
//! mirror and tidy a mesh's bind to the rig's bind skeleton.
//!
//! Ported from Auto Character System 3 by Lukasz Pazera
//! (github.com/lukpazera/AutoCharacterSystem), Copyright (c) 2024 Lukasz
//! Pazera, MIT licence: LICENSES/MIT-AutoCharacterSystem.txt (also in
//! NOTICE). Sources: `rs/bind.py` (`Bind.fromMap`, `transfer`, `copy`,
//! `disconnectDeformersWithNoInfluence`, `unbind`), `rs/bind_meshes_op.py`
//! (`assign`, `unassign`) and `servers/rs_cmd_bind_*.py`
//! (`rs.bind.assignMesh`, `rs.bind.unassignMesh`, `rs.unbind`,
//! `rs.bind.map`, `rs.bind.copy`, `rs.bind.transfer`,
//! `rs.bind.mirrorWeights`, `rs.bind.optimize`,
//! `rs.bind.selectDeforming`).
//!
//! ACS3 binds through its host application's deformers: one general influence per bind
//! locator, weight maps named after the locator. Operandi's equivalent is
//! the skin piece (skin.rs): one influence per joint, reading a weight map
//! named after the joint (SK-23). So "a deformer plugged into the mesh"
//! here is "a joint in the mesh's skin", and the tools change the skin's
//! influence lists and the mesh's weight maps.
//!
//! PROVISIONAL (ACSF-Q30..Q34 in docs/SPECIFICATION_QUESTIONS.md): Assign
//! doesn't freeze the mesh's transform (Operandi's skin works in the
//! mesh's own space, so it needn't); transfer samples in world space;
//! mirroring is across the rig root's YZ plane and rebuilds both sides'
//! maps; Optimize keeps the emptied maps on the mesh.
use crate::character_rig::{CharacterRig, Side, twin_role};
use crate::generator_ops::{TransferSampling, TransferType, transfer_vertex_map};
use crate::skin::{self, SkinValues};
use crate::skin_bind::insert_skin;
use crate::skin_commands::{skin_op, write_skin};
use crate::{Mesh, Result, Scene};
use glam::DVec3;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};

/// A weight at or below this counts as no influence (ACS3's
/// `rs.vertexMap.empty` treats a map with no non-zero value as empty).
const NO_WEIGHT: f64 = 1e-9;

/// Points closer than this to their mirror spot pair up (in metres;
/// Operandi's own Mirror Weights default, SK-42).
pub const MIRROR_TOLERANCE: f64 = 1e-4;

fn name(scene: &Scene, id: u64) -> String {
    scene
        .item(id)
        .map_or_else(|| id.to_string(), |i| i.name.clone())
}

fn is_mesh(scene: &Scene, id: u64) -> bool {
    scene.item(id).is_some_and(|i| i.is_mesh())
}

/// Whether weight map `map` of `mesh` has any weight (ACS3
/// `rs.vertexMap.empty`, inverted).
fn has_weight(mesh: &Mesh, map: &str) -> bool {
    mesh.attributes
        .point_weights
        .get(map)
        .is_some_and(|w| w.values().any(|v| *v > NO_WEIGHT))
}

// ------------------------------------------------------------ bind meshes

/// `rs.bind.assignMesh`: puts meshes on the rig's list of bind meshes
/// (ACS-41), to be bound later. Rig items can't be bind meshes. Returns
/// whether the list changed.
pub fn assign(scene: &mut Scene, root: u64, meshes: &[u64]) -> Result<bool> {
    let rig = scene.character_rig(root).ok_or("No such rig")?;
    for &m in meshes {
        if !is_mesh(scene, m) {
            return Err(format!("{} isn't a mesh item", name(scene, m)));
        }
        if scene.character_rig_of(m).is_some() {
            return Err(format!("{} is part of a rig", name(scene, m)));
        }
    }
    let mut list = rig.bind_meshes.clone();
    let before = list.len();
    for &m in meshes {
        if !list.contains(&m) {
            list.push(m);
        }
    }
    let changed = list.len() != before;
    scene.character_rig_mut(root).expect("checked").bind_meshes = list;
    Ok(changed)
}

/// `rs.bind.unassignMesh`: takes meshes off the list. A bound one must be
/// unbound first ([`unbind`]; the command does it with `autoUnbind`).
pub fn unassign(scene: &mut Scene, root: u64, meshes: &[u64]) -> Result<()> {
    let rig = scene.character_rig(root).ok_or("No such rig")?;
    for &m in meshes {
        if !rig.bind_meshes.contains(&m) {
            return Err(format!(
                "{} isn't one of the rig's bind meshes",
                name(scene, m)
            ));
        }
        if is_bound(scene, rig, m) {
            return Err(format!("{} is bound; unbind it first", name(scene, m)));
        }
    }
    let c = scene.character_rig_mut(root).expect("checked");
    c.bind_meshes.retain(|m| !meshes.contains(m));
    Ok(())
}

/// Whether `mesh` has a skin that uses one of the rig's joints (ACS3
/// `BindMeshItem.isBound`).
pub fn is_bound(scene: &Scene, rig: &CharacterRig, mesh: u64) -> bool {
    skin_op(scene, mesh).is_ok_and(|(_, v)| v.joints.iter().any(|j| rig.role_of(*j).is_some()))
}

/// The skin of `mesh`, refusing one that isn't bound to `rig`.
fn rig_skin(scene: &Scene, rig: &CharacterRig, mesh: u64) -> Result<(u64, SkinValues)> {
    if !is_bound(scene, rig, mesh) {
        return Err(format!("{} isn't bound to this rig", name(scene, mesh)));
    }
    skin_op(scene, mesh)
}

/// `rs.unbind` (`Bind.unbind`): removes the skin. With `keep_maps` (ACS3's
/// backupWeights, its default) the weight maps stay, so Bind from Maps can
/// bind it again as it was; without, the skin's maps are deleted.
pub fn unbind(scene: &mut Scene, rig: &CharacterRig, mesh: u64, keep_maps: bool) -> Result<()> {
    rig_skin(scene, rig, mesh)?;
    crate::skin_bind::remove_skin(scene, mesh, keep_maps)
}

/// The rig's bind meshes and whether each is bound, for the query.
pub fn meshes_json(scene: &Scene, rig: &CharacterRig) -> Value {
    rig.bind_meshes
        .iter()
        .map(|&m| json!({ "id": m, "name": name(scene, m), "bound": is_bound(scene, rig, m) }))
        .collect()
}

// ------------------------------------------------------------ bind map

/// One joint of the rig and the weight map that drives it (ACS-42 bind
/// map).
#[derive(Clone, Debug, PartialEq)]
pub struct MapMatch {
    pub role: String,
    pub joint: u64,
    pub map: Option<String>,
}

/// ACS-42: the weight map of `mesh` each of the rig's joints would bind
/// to. `given` (role or joint name → map) comes first; otherwise a map
/// named like the joint (as Bind names them), then like its role, ignoring
/// case; a role given an empty map gets none. Only maps with some weight
/// count (ACS3 skips empty maps).
pub fn map_matches(
    scene: &Scene,
    rig: &CharacterRig,
    mesh: u64,
    given: &BTreeMap<String, String>,
) -> Result<Vec<MapMatch>> {
    let item = scene.item(mesh).filter(|i| i.is_mesh());
    let m = item
        .ok_or_else(|| format!("{} isn't a mesh item", name(scene, mesh)))?
        .mesh
        .open();
    let usable = |map: &str| has_weight(m, map);
    let lookup = |want: &str| -> Option<String> {
        m.attributes
            .point_weights
            .keys()
            .find(|k| k.as_str() == want)
            .or_else(|| {
                m.attributes
                    .point_weights
                    .keys()
                    .find(|k| k.eq_ignore_ascii_case(want))
            })
            .filter(|k| usable(k))
            .cloned()
    };
    let excluded = super::acs3_muscle_joint::non_deforming(rig);
    Ok(rig
        .joints
        .iter()
        .filter(|p| !excluded.contains(&p.item))
        .map(|p| {
            let joint_name = name(scene, p.item);
            let map = match given.get(&p.role).or_else(|| given.get(&joint_name)) {
                // An empty pick is ACS3's "(none)": the joint gets no map.
                Some(g) if g.is_empty() => None,
                g => g
                    .and_then(|g| lookup(g))
                    .or_else(|| lookup(&joint_name))
                    .or_else(|| lookup(&p.role)),
            };
            MapMatch {
                role: p.role.clone(),
                joint: p.item,
                map,
            }
        })
        .collect())
}

/// The weight maps of `mesh` a joint can bind to (those with some weight),
/// sorted by name, as ACS3's per-joint map popup lists them.
pub fn usable_maps(scene: &Scene, mesh: u64) -> Vec<String> {
    scene
        .item(mesh)
        .filter(|i| i.is_mesh())
        .map_or_else(Vec::new, |i| {
            let m = i.mesh.open();
            // point_weights is a BTreeMap, so the names come sorted.
            m.attributes
                .point_weights
                .keys()
                .filter(|k| has_weight(m, k))
                .cloned()
                .collect()
        })
}

/// `rs.bind.map` (`Bind.fromMap`): binds `mesh` with the weight maps it
/// already has, one joint per matching map ([`map_matches`]). Joints with
/// no map are left out. Returns how many joints were bound.
pub fn bind_from_maps(
    scene: &mut Scene,
    rig: &CharacterRig,
    mesh: u64,
    given: &BTreeMap<String, String>,
) -> Result<usize> {
    if skin_op(scene, mesh).is_ok() {
        return Err(format!("{} is bound already", name(scene, mesh)));
    }
    let found: Vec<MapMatch> = map_matches(scene, rig, mesh, given)?
        .into_iter()
        .filter(|m| m.map.is_some())
        .collect();
    if found.is_empty() {
        return Err(format!(
            "None of {}'s weight maps matches a joint of the rig; name them after the joints, or give map",
            name(scene, mesh)
        ));
    }
    let mut values = SkinValues::default();
    for m in &found {
        values.add(m.joint, m.map.as_deref().expect("filtered"));
    }
    insert_skin(scene, mesh, &values)?;
    for m in &found {
        skin::ensure_setup_channels(scene, m.joint);
    }
    Ok(found.len())
}

// ------------------------------------------------------------ copy, transfer

/// Keeps the influences of `v` whose map passes `keep`.
fn keep_influences(v: &SkinValues, keep: impl Fn(&str) -> bool) -> SkinValues {
    let mut out = SkinValues {
        joints: Vec::new(),
        maps: Vec::new(),
        enabled: Vec::new(),
        smooth: Vec::new(),
        ..v.clone()
    };
    for k in 0..v.joints.len() {
        if keep(&v.maps[k]) {
            out.joints.push(v.joints[k]);
            out.maps.push(v.maps[k].clone());
            out.enabled.push(v.enabled[k]);
            out.smooth.push(v.smooth[k]);
        }
    }
    out
}

/// Writes `values` as `mesh`'s skin, replacing the one it has.
fn set_skin(scene: &mut Scene, mesh: u64, values: &SkinValues) -> Result<()> {
    match skin_op(scene, mesh) {
        Ok((op, _)) => write_skin(scene, mesh, op, values),
        Err(_) => insert_skin(scene, mesh, values),
    }
}

/// `rs.bind.copy` (`Bind.copy`): `to` gets `from`'s skin (its joints and
/// settings), keeping only the joints whose weight map `to` already has
/// with some weight in it. Returns how many joints `to` is bound to.
pub fn copy_bind(scene: &mut Scene, rig: &CharacterRig, from: u64, to: u64) -> Result<usize> {
    if from == to {
        return Err("Copy the bind to another mesh".into());
    }
    let (_, src) = rig_skin(scene, rig, from)?;
    let target = scene
        .item(to)
        .filter(|i| i.is_mesh())
        .ok_or_else(|| format!("{} isn't a mesh item", name(scene, to)))?
        .mesh
        .open()
        .clone();
    let values = keep_influences(&src, |map| has_weight(&target, map));
    if values.joints.is_empty() {
        return Err(format!(
            "{} has none of {}'s weight maps; Transfer Bind brings them over",
            name(scene, to),
            name(scene, from)
        ));
    }
    set_skin(scene, to, &values)?;
    Ok(values.joints.len())
}

/// `mesh`'s points (a copy of it) placed in world space.
fn world_mesh(scene: &Scene, id: u64) -> Result<Mesh> {
    let m = scene.world_matrix(id)?;
    let mut mesh = scene.item(id).ok_or("No mesh")?.mesh.open().clone();
    for v in &mut mesh.vertices {
        *v = m.transform_point3(*v);
    }
    Ok(mesh)
}

/// `rs.bind.transfer` (`Bind.transfer`): `from`'s skin weight maps are
/// sampled onto `to` (Transfer Vertex Map's sampling, GO-30..35, in world
/// space), then the bind is copied ([`copy_bind`]), so joints whose
/// transferred map came out empty are left out. Returns how many joints
/// `to` is bound to.
pub fn transfer_bind(
    scene: &mut Scene,
    rig: &CharacterRig,
    from: u64,
    to: u64,
    sampling: TransferSampling,
) -> Result<usize> {
    if from == to {
        return Err("Transfer the bind to another mesh".into());
    }
    let (_, src) = rig_skin(scene, rig, from)?;
    if !is_mesh(scene, to) {
        return Err(format!("{} isn't a mesh item", name(scene, to)));
    }
    let source = world_mesh(scene, from)?;
    let mut sampled = world_mesh(scene, to)?;
    let points: Vec<u32> = (0..sampled.vertices.len() as u32).collect();
    let mut maps: Vec<&String> = src.maps.iter().collect();
    maps.dedup();
    for map in &maps {
        if !source.attributes.point_weights.contains_key(*map) {
            continue;
        }
        // A fresh map each time: no old values survive where a point
        // finds no spot (Raycast misses).
        sampled.attributes.point_weights.remove(*map);
        transfer_vertex_map(
            &mut sampled,
            &points,
            &source,
            TransferType::Weight,
            map,
            sampling,
        )?;
    }
    let item = scene.item_mut(to).expect("checked");
    let mut mesh = item.mesh.open().clone();
    for map in maps {
        if let Some(w) = sampled.attributes.point_weights.remove(map) {
            mesh.attributes.point_weights.insert(map.clone(), w);
        }
    }
    item.mesh = mesh.into();
    copy_bind(scene, rig, from, to)
}

// ------------------------------------------------------------ mirror

/// Mesh `mesh`'s points in the rig root's space.
fn rig_space_points(scene: &Scene, rig: &CharacterRig, mesh: u64) -> Result<Vec<DVec3>> {
    let to_rig = scene.world_matrix(rig.root)?.inverse() * scene.world_matrix(mesh)?;
    let m = scene.item(mesh).ok_or("No mesh")?.mesh.open();
    Ok(m.vertices
        .iter()
        .map(|v| to_rig.transform_point3(*v))
        .collect())
}

/// (point on the `from` side, its mirror point) pairs across the rig's
/// YZ plane; the character's left is +X (character_rig.rs). Points on the
/// plane pair with themselves.
fn mirror_pairs(points: &[DVec3], from: Side, tol: f64) -> Vec<(u32, u32)> {
    let cell = tol.max(1e-9) * 2.;
    let key = |p: DVec3| {
        let k = (p / cell).floor();
        (k.x as i64, k.y as i64, k.z as i64)
    };
    let mut grid: HashMap<(i64, i64, i64), Vec<u32>> = HashMap::new();
    for (i, p) in points.iter().enumerate() {
        grid.entry(key(*p)).or_default().push(i as u32);
    }
    let find = |q: DVec3| -> Option<u32> {
        let (x, y, z) = key(q);
        let mut best: Option<(f64, u32)> = None;
        for d in 0..27_i64 {
            let cellkey = (x + d % 3 - 1, y + (d / 3) % 3 - 1, z + d / 9 - 1);
            for &i in grid.get(&cellkey).into_iter().flatten() {
                let dist = points[i as usize].distance(q);
                if dist <= tol && best.is_none_or(|b| dist < b.0) {
                    best = Some((dist, i));
                }
            }
        }
        best.map(|b| b.1)
    };
    let on_from = |x: f64| match from {
        Side::Left => x > tol,
        _ => x < -tol,
    };
    points
        .iter()
        .enumerate()
        .filter_map(|(i, p)| {
            if p.x.abs() <= tol {
                return Some((i as u32, i as u32));
            }
            if !on_from(p.x) {
                return None;
            }
            find(DVec3::new(-p.x, p.y, p.z)).map(|j| (i as u32, j))
        })
        .collect()
}

/// How Mirror Weights finds each point's mirror point: by place within a
/// tolerance (ACS3's default symmetry), or through the mesh's connectivity
/// (ACS3's `symType topology`), which still pairs a posed or uneven mesh
/// whose two sides are built alike.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MirrorMatch {
    Position(f64),
    Topology,
}

/// Like [`mirror_pairs`], but each point's mirror point is its topology
/// counterpart across the rig's YZ plane (`symmetry::topology_counterparts`
/// on the mesh with its points in rig space). Points the walk can't pair
/// are left alone.
fn topology_pairs(mesh: &Mesh, points: &[DVec3], from: Side) -> Vec<(u32, u32)> {
    let mut m = mesh.clone();
    m.vertices = points.to_vec();
    let twins = crate::symmetry::topology_counterparts(&m, crate::symmetry::Symmetry::x());
    let on_from = |x: f64| match from {
        Side::Left => x > 0.,
        _ => x < 0.,
    };
    twins
        .iter()
        .enumerate()
        .filter_map(|(i, t)| {
            let j = (*t)?;
            let i = i as u32;
            (j == i || on_from(points[i as usize].x)).then_some((i, j))
        })
        .collect()
}

/// (source map, target map) for every joint of the skin: a side joint's
/// map goes to its twin's map, a centre joint's map to itself. `only`
/// limits it to those roles and their twins.
fn mirror_maps(
    rig: &CharacterRig,
    v: &SkinValues,
    only: Option<&[String]>,
) -> Vec<(String, String)> {
    let map_of = |role: &str| {
        let joint = rig.joint(role)?;
        let k = v.joints.iter().position(|j| *j == joint)?;
        Some(v.maps[k].clone())
    };
    let wanted =
        |role: &str| only.is_none_or(|o| o.iter().any(|r| r == role || *r == twin_role(role)));
    rig.joints
        .iter()
        .filter(|p| wanted(&p.role))
        .filter_map(|p| Some((map_of(&p.role)?, map_of(&twin_role(&p.role))?)))
        .collect()
}

/// `rs.bind.mirrorWeights`: rebuilds the weights on the side away from
/// `from` as the mirror image of the `from` side, across the rig's centre:
/// a point takes, in each joint's map, the weight its mirror point has in
/// the twin joint's map (a centre joint's map mirrors onto itself). ACS3
/// mirrors from the right by default. Returns how many points were
/// mirrored.
pub fn mirror_weights(
    scene: &mut Scene,
    rig: &CharacterRig,
    mesh: u64,
    from: Side,
    only: Option<&[String]>,
    by: MirrorMatch,
) -> Result<usize> {
    if from == Side::Centre {
        return Err("Mirror from the left or the right".into());
    }
    let (_, v) = rig_skin(scene, rig, mesh)?;
    let points = rig_space_points(scene, rig, mesh)?;
    let pairs = match by {
        MirrorMatch::Position(tol) => mirror_pairs(&points, from, tol),
        MirrorMatch::Topology => {
            let m = scene.item(mesh).ok_or("No mesh")?.mesh.open();
            topology_pairs(m, &points, from)
        }
    };
    let moved = pairs.iter().filter(|(i, j)| i != j).count();
    if moved == 0 {
        return Err("No points match across the rig's centre".into());
    }
    let maps = mirror_maps(rig, &v, only);
    if maps.is_empty() {
        return Err("None of those joints has a weight map on this mesh".into());
    }
    let item = scene.item_mut(mesh).expect("checked");
    let mut m = item.mesh.open().clone();
    let before = m.attributes.point_weights.clone();
    for (src, dst) in &maps {
        let from_map = before.get(src).cloned().unwrap_or_default();
        let target = m.attributes.point_weights.entry(dst.clone()).or_default();
        for &(i, j) in &pairs {
            // A centre map keeps its values on the plane.
            if i == j && src == dst {
                continue;
            }
            match from_map.get(&i) {
                Some(w) => target.insert(j, *w),
                None => target.remove(&j),
            };
        }
    }
    item.mesh = m.into();
    Ok(moved)
}

// ------------------------------------------------------------ tidy, select

/// `rs.bind.optimize` (`disconnectDeformersWithNoInfluence`): takes the
/// joints whose weight map is missing or empty out of `mesh`'s skin. The
/// maps stay. Returns how many were taken out.
pub fn optimize(scene: &mut Scene, rig: &CharacterRig, mesh: u64) -> Result<usize> {
    let (op, v) = rig_skin(scene, rig, mesh)?;
    let m = scene.item(mesh).expect("checked").mesh.open().clone();
    let kept = keep_influences(&v, |map| has_weight(&m, map));
    if kept.joints.is_empty() {
        return Err(format!("No joint has any weight on {}", name(scene, mesh)));
    }
    let removed = v.joints.len() - kept.joints.len();
    if removed > 0 {
        write_skin(scene, mesh, op, &kept)?;
    }
    Ok(removed)
}

/// `rs.bind.selectDeforming`: the joints that move `mesh` (in its skin,
/// with some weight).
pub fn deforming_joints(scene: &Scene, rig: &CharacterRig, mesh: u64) -> Result<Vec<u64>> {
    let (_, v) = rig_skin(scene, rig, mesh)?;
    let m = scene.item(mesh).expect("checked").mesh.open();
    Ok((0..v.joints.len())
        .filter(|&k| scene.item(v.joints[k]).is_some() && has_weight(m, &v.maps[k]))
        .map(|k| v.joints[k])
        .collect())
}
