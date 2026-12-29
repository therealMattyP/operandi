//! Auto Rig retargeting, ACS3 port phase 3: moving the motion of another
//! skeleton (motion capture, another character's joints) onto an ACS3
//! Biped's controllers. Pick the source skeleton's root, link its joints
//! to the rig's controllers (by name, automatically, or one by one), then
//! bake: every frame of the range gets keys on the linked controllers.
//!
//! Adapted from Auto Character System 3 by Lukasz Pazera
//! (github.com/lukpazera/AutoCharacterSystem at 6805cdf6), Copyright (c)
//! 2024 Lukasz Pazera, MIT licence: LICENSES/MIT-AutoCharacterSystem.txt
//! (also in NOTICE). What comes from where:
//!
//! - `LINKS`: ACS3's retarget map (`rs/retarget.py`, `_RETARGET_MAP`: which
//!   source joint names match which retarget skeleton joint, tried in that
//!   order) joined with its skeleton map (`modules/retarget.py`,
//!   `SKELETON_MAP`: which controller each retarget joint drives).
//! - `source_key`: how ACS3 turns a source joint's name into the key it
//!   matches (`_collectSourceJointsByReferenceName`: the part after the last
//!   `:` and `-`, before any `(`, no spaces, lower case).
//! - `auto_links`: ACS3's `setLinks` (map order decides; a source joint is
//!   used once, so a chest a spine key took isn't taken again).
//! - Hinge joints: the second and third finger segments turn about their
//!   own X only (`_HINGE_RETARGET_JOINTS`, `_tuneIKSettings`).
//! - Bake keys rotation on every linked controller and position on the
//!   root only, never scale (`_cleanUpBakedChannels`), into channels that
//!   start empty (ACS3 bakes into a new action).
//! - Reduce Keys (`reduceKeys`).
//!
//! ACS3 hands the solve to Modo's Full Body IK retargeting, which this
//! port can't use. Here each linked controller takes its source joint's
//! turn since the rest pose, in world space (`R = S(t) · S₀⁻¹ · C₀`), and
//! the hips go where the source's root goes, scaled by the two hip heights.
//! The full-body solve (the default) then bends the arms and legs so the
//! hands and feet reach the source's (acs3_retarget_reach.rs).
//!
//! PROVISIONAL (ACSF-Q40..Q44 in docs/SPECIFICATION_QUESTIONS.md): the
//! world-space solve; the source root drives the Root controller so the
//! hips land where the source's do (ACS3's `CRoot` → `Root_Main`); the
//! spline spine takes the source's chest on Upper and leaves the
//! vertebra Tweaks alone (ACS3's Retarget Biped has an FK spine); baking
//! puts the arms and legs in FK; underscores are dropped from source names
//! too (ACS3's comment says so, its code drops only spaces).
use crate::character_rig::CharacterRig;
use crate::scene::Scene;
use crate::time_tick::Tick;
use crate::{Result, acs3_controllers};
use glam::{DMat4, DQuat, DVec3};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// What a rig retargets from (saved on the rig, native 87).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Retarget {
    /// The source skeleton's root item.
    pub source: u64,
    /// Which source item drives which controller.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<Link>,
}

/// One link: the controller with `role` follows source item `source`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Link {
    pub role: String,
    pub source: u64,
}

impl Retarget {
    /// The source item linked to controller `role`.
    pub fn source_of(&self, role: &str) -> Option<u64> {
        self.links.iter().find(|l| l.role == role).map(|l| l.source)
    }
}

/// The controller the source root drives (ACS3 `CRoot` → `CRootMain`).
pub const ROOT_ROLE: &str = "root.C.main";
/// The rig joint the source root stands for: the hips.
const HIPS_JOINT: &str = "spine.C.root";

/// ACS3's retarget map in its order: the controller (Operandi role; `X`
/// is the side) and the lower-case source names that match it. ACS3's
/// `CVertebra_1` and `_2` drive FK spine segments; on the spline spine
/// they drive nothing but still take their source joints (map order).
const LINKS: &[(&str, &[&str])] = &[
    ("head.C.base", &["head"]),
    ("neck.C.seg1", &["neck", "neck1"]),
    (
        "spine.C.upper",
        &["spine4", "spine2", "spine1", "chest3", "chest"],
    ),
    ("", &["spine", "abdomen", "chest"]),
    ("", &["spine3", "spine2", "spine1", "chest2"]),
    (
        "shoulder.R.base",
        &["rightcollar", "rightshoulder", "rcollar"],
    ),
    ("arm.R.arm", &["rightshoulder", "rightarm", "rshldr"]),
    ("arm.R.forearm", &["rightelbow", "rightforearm", "rforearm"]),
    ("arm.R.hand", &["righthand", "rhand"]),
    (
        "thumb.R.seg1",
        &["righthandthumb1", "rightfinger1metacarpal"],
    ),
    ("thumb.R.seg2", &["righthandthumb2", "rightfinger1proximal"]),
    ("thumb.R.seg3", &["righthandthumb3", "rightfinger1distal"]),
    ("index.R.seg1", &["righthandindex1", "rightfinger2proximal"]),
    ("index.R.seg2", &["righthandindex2", "rightfinger2medial"]),
    ("index.R.seg3", &["righthandindex3", "rightfinger2distal"]),
    (
        "middle.R.seg1",
        &["righthandmiddle1", "rightfinger3proximal"],
    ),
    ("middle.R.seg2", &["righthandmiddle2", "rightfinger3medial"]),
    ("middle.R.seg3", &["righthandmiddle3", "rightfinger3distal"]),
    ("ring.R.seg1", &["righthandring1", "rightfinger4proximal"]),
    ("ring.R.seg2", &["righthandring2", "rightfinger4medial"]),
    ("ring.R.seg3", &["righthandring3", "rightfinger4distal"]),
    ("pinky.R.seg1", &["righthandpinky1", "rightfinger5proximal"]),
    ("pinky.R.seg2", &["righthandpinky2", "rightfinger5medial"]),
    ("pinky.R.seg3", &["righthandpinky3", "rightfinger5distal"]),
    (
        "shoulder.L.base",
        &["leftcollar", "leftshoulder", "lcollar"],
    ),
    ("arm.L.arm", &["leftshoulder", "leftarm", "lshldr"]),
    ("arm.L.forearm", &["leftelbow", "leftforearm", "lforearm"]),
    ("arm.L.hand", &["lefthand", "lhand"]),
    ("thumb.L.seg1", &["lefthandthumb1", "leftfinger1metacarpal"]),
    ("thumb.L.seg2", &["lefthandthumb2", "leftfinger1proximal"]),
    ("thumb.L.seg3", &["lefthandthumb3", "leftfinger1distal"]),
    ("index.L.seg1", &["lefthandindex1", "leftfinger2proximal"]),
    ("index.L.seg2", &["lefthandindex2", "leftfinger2medial"]),
    ("index.L.seg3", &["lefthandindex3", "leftfinger2distal"]),
    ("middle.L.seg1", &["lefthandmiddle1", "leftfinger3proximal"]),
    ("middle.L.seg2", &["lefthandmiddle2", "leftfinger3medial"]),
    ("middle.L.seg3", &["lefthandmiddle3", "leftfinger3distal"]),
    ("ring.L.seg1", &["lefthandring1", "leftfinger4proximal"]),
    ("ring.L.seg2", &["lefthandring2", "leftfinger4medial"]),
    ("ring.L.seg3", &["lefthandring3", "leftfinger4distal"]),
    ("pinky.L.seg1", &["lefthandpinky1", "leftfinger5proximal"]),
    ("pinky.L.seg2", &["lefthandpinky2", "leftfinger5medial"]),
    ("pinky.L.seg3", &["lefthandpinky3", "leftfinger5distal"]),
    (
        "leg.R.thigh",
        &["righthip", "rightupleg", "rthigh", "rightthigh"],
    ),
    (
        "leg.R.shin",
        &["rightknee", "rightleg", "rshin", "rightshin"],
    ),
    ("leg.R.foot", &["rightankle", "rightfoot", "rfoot"]),
    ("leg.R.footToes", &["righttoe", "righttoebase"]),
    (
        "leg.L.thigh",
        &["lefthip", "leftupleg", "lthigh", "leftthigh"],
    ),
    ("leg.L.shin", &["leftknee", "leftleg", "lshin", "leftshin"]),
    ("leg.L.foot", &["leftankle", "leftfoot", "lfoot"]),
    ("leg.L.footToes", &["lefttoe", "lefttoebase"]),
];

/// Every controller role a source joint can be linked to, root first.
pub fn linkable_roles() -> Vec<&'static str> {
    std::iter::once(ROOT_ROLE)
        .chain(LINKS.iter().map(|(r, _)| *r).filter(|r| !r.is_empty()))
        .collect()
}

/// ACS3's hinge joints: the second and third segment of every finger.
pub fn is_hinge(role: &str) -> bool {
    let mut parts = role.split('.');
    let finger = parts.next().unwrap_or("");
    let _side = parts.next();
    let piece = parts.next().unwrap_or("");
    ["thumb", "index", "middle", "ring", "pinky"].contains(&finger)
        && (piece == "seg2" || piece == "seg3")
}

/// The key a source joint's name matches by (ACS3
/// `_collectSourceJointsByReferenceName`): `mixamorig:LeftArm` →
/// `leftarm`, `Bip01-Spine (1)` → `spine`.
pub fn source_key(name: &str) -> String {
    let name = name.rsplit(':').next().unwrap_or(name);
    let name = name.rsplit('-').next().unwrap_or(name);
    let name = name.split('(').next().unwrap_or(name);
    name.chars()
        .filter(|c| *c != ' ' && *c != '_')
        .collect::<String>()
        .to_lowercase()
}

/// `root` and every item below it, parents first.
pub fn hierarchy(scene: &Scene, root: u64) -> Vec<u64> {
    let mut out = vec![root];
    let mut i = 0;
    while i < out.len() {
        let parent = out[i];
        out.extend(
            scene
                .items
                .iter()
                .filter(|it| it.parent == Some(parent))
                .map(|it| it.id),
        );
        i += 1;
    }
    out
}

/// ACS3 `setLinks`: links the rig's controllers to the source skeleton's
/// joints by name. The source root drives the Root controller; each other
/// controller takes the first of its names the source has and no earlier
/// controller took. Controllers the rig doesn't have are skipped.
pub fn auto_links(scene: &Scene, rig: &CharacterRig, source: u64) -> Vec<Link> {
    let mut by_key: HashMap<String, u64> = HashMap::new();
    // Later joints with the same key win, as in ACS3's dictionary.
    for id in hierarchy(scene, source) {
        if let Some(item) = scene.item(id) {
            by_key.insert(source_key(&item.name), id);
        }
    }
    let mut links = Vec::new();
    if rig.controller(ROOT_ROLE).is_some() {
        links.push(Link {
            role: ROOT_ROLE.into(),
            source,
        });
    }
    let mut taken: Vec<&str> = Vec::new();
    for (role, names) in LINKS {
        let has_controller = role.is_empty() || rig.controller(role).is_some();
        if !has_controller {
            continue;
        }
        let Some(name) = names
            .iter()
            .find(|n| by_key.contains_key(**n) && !taken.contains(n))
        else {
            continue;
        };
        taken.push(name);
        if !role.is_empty() {
            links.push(Link {
                role: (*role).into(),
                source: by_key[*name],
            });
        }
    }
    links
}

/// What the bake needs of the rest pose: worlds of the sources and the
/// controllers, and the controllers' own rest rotations.
pub(crate) struct Rest {
    pub(crate) source: HashMap<u64, DMat4>,
    pub(crate) controller: HashMap<u64, DMat4>,
    local_rot: HashMap<u64, DQuat>,
    /// Root controller relative to the hips joint: `H₀⁻¹ · Root₀`.
    root_from_hips: DMat4,
    hips: DMat4,
    source_root: DMat4,
    /// Target hip height over source hip height.
    pub(crate) scale: f64,
}

/// A source skeleton shorter than this (metres) is treated as level with
/// the ground and isn't scaled.
const MIN_HIP_HEIGHT: f64 = 1e-6;

/// The world of `id` in an evaluated rig (or the hierarchy's).
pub(crate) fn world(scene: &Scene, posed: &crate::rig_eval::RigResult, id: u64) -> DMat4 {
    posed
        .world
        .get(&id)
        .copied()
        .unwrap_or_else(|| scene.world_matrix(id).unwrap_or(DMat4::IDENTITY))
}

/// The scene in its rest pose: every animated channel at its rest value
/// and the rig's controllers back where Build Skeleton puts them (a
/// controller turned without a key keeps its turn in its own channels,
/// which aren't its rest).
pub(crate) fn rest_scene(scene: &Scene, rig: &CharacterRig) -> Result<Scene> {
    let mut rest = scene.clone();
    rest.animation.setup = true;
    let now = rest.time.current;
    crate::animation::pose(&mut rest, now);
    acs3_controllers::build(&mut rest, rig.root)?;
    Ok(rest)
}

fn rest_pose(scene: &Scene, rig: &CharacterRig, links: &[(u64, Link)]) -> Result<Rest> {
    let rest = rest_scene(scene, rig)?;
    let posed = crate::rig_eval::evaluate(&rest);
    let mut out = Rest {
        source: HashMap::new(),
        controller: HashMap::new(),
        local_rot: HashMap::new(),
        root_from_hips: DMat4::IDENTITY,
        hips: DMat4::IDENTITY,
        source_root: DMat4::IDENTITY,
        scale: 1.,
    };
    for (ctrl, link) in links {
        out.source
            .insert(link.source, world(&rest, &posed, link.source));
        out.controller.insert(*ctrl, world(&rest, &posed, *ctrl));
        let item = rest.item(*ctrl).ok_or("A linked controller is missing")?;
        out.local_rot
            .insert(*ctrl, item.transform.rotation_quat().normalize());
    }
    if let Some((ctrl, link)) = links.iter().find(|(_, l)| l.role == ROOT_ROLE) {
        let hips_joint = rig
            .joint(HIPS_JOINT)
            .ok_or("The rig has no hips joint; Build Skeleton first")?;
        out.hips = world(&rest, &posed, hips_joint);
        out.root_from_hips = out.hips.inverse() * out.controller[ctrl];
        out.source_root = out.source[&link.source];
        let ground = scene.world_matrix(rig.root)?.w_axis.y;
        let target = out.hips.w_axis.y - ground;
        let source = out.source_root.w_axis.y;
        if source.abs() > MIN_HIP_HEIGHT && target.abs() > MIN_HIP_HEIGHT {
            out.scale = target / source;
        }
    }
    Ok(out)
}

/// The rotation of a matrix with its scale taken out.
pub(crate) fn rotation(m: &DMat4) -> DQuat {
    m.to_scale_rotation_translation().1.normalize()
}

/// `q` with only its turn about X kept (swing-twist split).
fn twist_x(q: DQuat) -> DQuat {
    let t = DQuat::from_xyzw(q.x, 0., 0., q.w);
    if t.length_squared() < 1e-24 {
        DQuat::IDENTITY
    } else {
        t.normalize()
    }
}

/// Euler `angles` for `q` in `order`, the solution nearest `near` (so a
/// baked curve doesn't jump by whole turns or flip between the two
/// solutions every Euler order has).
pub fn angles_near(order: crate::RotationOrder, q: DQuat, near: DVec3) -> DVec3 {
    use std::f64::consts::{PI, TAU};
    let a = order.angles(q);
    let [first, middle, last] = order.axes();
    let mut alt = a;
    alt[first] += PI;
    alt[middle] = PI - a[middle];
    alt[last] += PI;
    let wrap = |v: DVec3| {
        DVec3::from_array([0, 1, 2].map(|i| v[i] + ((near[i] - v[i]) / TAU).round() * TAU))
    };
    let (a, alt) = (wrap(a), wrap(alt));
    if (a - near).length_squared() <= (alt - near).length_squared() {
        a
    } else {
        alt
    }
}

/// One linked controller, ordered for solving: `depth` counts linked
/// controllers above it, so a level solves after everything it hangs from.
pub(crate) struct Target {
    pub(crate) ctrl: u64,
    pub(crate) link: Link,
    depth: usize,
}

/// How many of `roles` hang above each of them in the controller plan:
/// a pose solved in this order meets every parent already placed.
pub(crate) fn solve_depths(rig: &CharacterRig, roles: &[&str]) -> Vec<usize> {
    let plan = acs3_controllers::plan(rig);
    let parent_of: BTreeMap<&str, Option<&str>> = plan
        .iter()
        .map(|p| (p.role.as_str(), p.parent.as_deref()))
        .collect();
    roles
        .iter()
        .map(|role| {
            let mut depth = 0;
            let mut at = parent_of.get(role).copied().flatten();
            while let Some(p) = at {
                depth += usize::from(roles.contains(&p));
                at = parent_of.get(p).copied().flatten();
            }
            depth
        })
        .collect()
}

/// The links whose controller and source both exist, with their solving
/// depth.
fn targets(scene: &Scene, rig: &CharacterRig, retarget: &Retarget) -> Vec<Target> {
    let live: Vec<(u64, &Link)> = retarget
        .links
        .iter()
        .filter(|l| scene.item(l.source).is_some())
        .filter_map(|l| Some((rig.controller(&l.role)?, l)))
        .collect();
    let roles: Vec<&str> = live.iter().map(|(_, l)| l.role.as_str()).collect();
    let depths = solve_depths(rig, &roles);
    let mut out: Vec<Target> = live
        .into_iter()
        .zip(depths)
        .map(|((ctrl, link), depth)| Target {
            ctrl,
            link: link.clone(),
            depth,
        })
        .collect();
    out.sort_by_key(|t| t.depth);
    out
}

/// Baked keys, by controller and channel name.
pub type Baked = BTreeMap<(u64, &'static str), Vec<(Tick, f64)>>;

const ROT: [&str; 3] = ["rot.X", "rot.Y", "rot.Z"];
const POS: [&str; 3] = ["pos.X", "pos.Y", "pos.Z"];

/// How the bake solves each frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Solve {
    /// Each controller takes its source joint's turn, nothing more.
    Rotations,
    /// Then the arms and legs bend to reach where the source's hands and
    /// feet are (acs3_retarget_reach.rs), as ACS3's full-body IK does.
    FullBody,
}

/// Solves every frame from `first` to `last` (whole frames) and returns the
/// keys: rotation on each linked controller, position on the Root.
pub fn solve(
    scene: &Scene,
    rig: &CharacterRig,
    retarget: &Retarget,
    (first, last): (i64, i64),
    how: Solve,
) -> Result<Baked> {
    let targets = targets(scene, rig, retarget);
    if targets.is_empty() {
        return Err("No links to bake; link the source skeleton first (Auto Link)".into());
    }
    let pairs: Vec<(u64, Link)> = targets.iter().map(|t| (t.ctrl, t.link.clone())).collect();
    let rest = rest_pose(scene, rig, &pairs)?;
    let mut work = scene.clone();
    clear_channels(&mut work, &targets);
    let mut baked = Baked::new();
    let mut cache = crate::rig_eval::RigCache::default();
    let rate = scene.time.rate;
    for f in first..=last {
        let t = rate.tick_of(f);
        crate::animation::pose(&mut work, t);
        work.time.current = t;
        solve_frame(&mut work, &targets, &rest, &mut cache)?;
        if how == Solve::FullBody {
            crate::rigging::acs3_retarget_reach::reach(&mut work, &targets, &rest, &mut cache)?;
        }
        for target in &targets {
            let item = work.item(target.ctrl).ok_or("A controller went missing")?;
            for (axis, name) in ROT.iter().enumerate() {
                baked
                    .entry((target.ctrl, name))
                    .or_default()
                    .push((t, item.transform.rotation[axis]));
            }
            if target.link.role == ROOT_ROLE {
                for (axis, name) in POS.iter().enumerate() {
                    baked
                        .entry((target.ctrl, name))
                        .or_default()
                        .push((t, item.transform.translation[axis]));
                }
            }
        }
    }
    Ok(baked)
}

/// Removes the curves the bake writes (ACS3 bakes into a new action, so
/// they start empty).
fn clear_channels(scene: &mut Scene, targets: &[Target]) {
    for target in targets {
        for name in ROT {
            scene
                .animation
                .channels
                .remove(&crate::animation::ChannelKey::new(target.ctrl, name));
        }
        if target.link.role == ROOT_ROLE {
            for name in POS {
                scene
                    .animation
                    .channels
                    .remove(&crate::animation::ChannelKey::new(target.ctrl, name));
            }
        }
    }
}

/// Poses the linked controllers of `work` (posed at the frame) level by
/// level, each from its source and its parent's new world.
fn solve_frame(
    work: &mut Scene,
    targets: &[Target],
    rest: &Rest,
    cache: &mut crate::rig_eval::RigCache,
) -> Result<()> {
    let mut sources: HashMap<u64, DMat4> = HashMap::new();
    let mut level = usize::MAX;
    let mut posed = crate::rig_eval::RigResult::default();
    for target in targets {
        if target.depth != level {
            level = target.depth;
            posed = crate::rig_eval::evaluate_cached(work, cache);
            if sources.is_empty() {
                for t in targets {
                    sources.insert(t.link.source, world(work, &posed, t.link.source));
                }
            }
        }
        let src = sources[&target.link.source];
        let turn = rotation(&src) * rotation(&rest.source[&target.link.source]).inverse();
        let mut desired = turn * rotation(&rest.controller[&target.ctrl]);
        let mut place = None;
        if target.link.role == ROOT_ROLE {
            let moved = (src.w_axis - rest.source_root.w_axis).truncate() * rest.scale;
            let hips = DMat4::from_rotation_translation(
                turn * rotation(&rest.hips),
                rest.hips.w_axis.truncate() + moved,
            );
            let root = hips * rest.root_from_hips;
            desired = rotation(&root);
            place = Some(root.w_axis.truncate());
        }
        let parent = work
            .item(target.ctrl)
            .and_then(|i| i.parent)
            .map_or(DMat4::IDENTITY, |p| world(work, &posed, p));
        let mut local = (rotation(&parent).inverse() * desired).normalize();
        if is_hinge(&target.link.role) {
            let rest_local = rest.local_rot[&target.ctrl];
            local = rest_local * twist_x(rest_local.inverse() * local);
        }
        let place = place.map(|p| parent.inverse().transform_point3(p));
        let item = work
            .item_mut(target.ctrl)
            .ok_or("A controller went missing")?;
        let near = item.transform.rotation;
        let order = item.transform.rotation_order();
        item.transform.rotation = angles_near(order, local, near);
        if let Some(p) = place {
            item.transform.translation = p;
        }
    }
    Ok(())
}

/// Writes baked keys into `scene` (each listed channel's curve replaced),
/// carrying on each curve's angles from frame to frame.
pub fn write_keys(scene: &mut Scene, baked: &Baked) -> Result<()> {
    for ((item, name), keys) in baked {
        let key = crate::animation::ChannelKey::new(*item, name);
        let mut curve = crate::anim_curve::Curve::default();
        for (t, v) in keys {
            curve.set(*t, crate::rig::clean(*v));
        }
        let rest = scene
            .animation
            .channels
            .get(&key)
            .map(|c| c.rest)
            .or_else(|| crate::animation::read(scene, &key))
            .unwrap_or(0.);
        scene
            .animation
            .channels
            .insert(key, crate::animation::AnimChannel { curve, rest });
    }
    let now = scene.time.current;
    crate::animation::pose(scene, now);
    Ok(())
}

/// Default tolerance of Reduce Keys: 0.1° for angles, 0.1 mm for places.
pub const REDUCE_TOLERANCE: f64 = 0.001_745_329_25;

/// ACS3 Reduce Keys: drops keys of `channels` while the curve stays within
/// `tolerance` of every original key's value. Returns how many went.
pub fn reduce_keys(
    scene: &mut Scene,
    channels: &[crate::animation::ChannelKey],
    tolerance: f64,
) -> usize {
    let mut removed = 0;
    for key in channels {
        let Some(chan) = scene.animation.channels.get_mut(key) else {
            continue;
        };
        let original: Vec<(Tick, f64)> =
            chan.curve.keys.iter().map(|k| (k.time, k.value)).collect();
        let mut i = 1;
        while i + 1 < chan.curve.keys.len() {
            let trial = {
                let mut c = chan.curve.clone();
                c.keys.remove(i);
                c
            };
            let fits = original
                .iter()
                .all(|(t, v)| (trial.own_at(*t) - v).abs() <= tolerance);
            if fits {
                chan.curve = trial;
                removed += 1;
            } else {
                i += 1;
            }
        }
    }
    removed
}

/// The channels a bake of `retarget` writes (and Reduce Keys works on).
pub fn baked_channels(
    scene: &Scene,
    rig: &CharacterRig,
    retarget: &Retarget,
) -> Vec<crate::animation::ChannelKey> {
    let mut out = Vec::new();
    for t in targets(scene, rig, retarget) {
        let names: &[&str] = if t.link.role == ROOT_ROLE {
            &["pos.X", "pos.Y", "pos.Z", "rot.X", "rot.Y", "rot.Z"]
        } else {
            &ROT
        };
        out.extend(
            names
                .iter()
                .map(|n| crate::animation::ChannelKey::new(t.ctrl, n)),
        );
    }
    out
}

/// The rig's retargeting as JSON for `operandi.acs.query`.
pub fn query(scene: &Scene, rig: &CharacterRig) -> serde_json::Value {
    let Some(r) = &rig.retarget else {
        return serde_json::Value::Null;
    };
    let name = |id: u64| scene.item(id).map(|i| i.name.clone());
    serde_json::json!({
        "source": r.source,
        "sourceName": name(r.source),
        "links": r.links.iter().map(|l| serde_json::json!({
            "role": l.role,
            "controller": rig.controller(&l.role),
            "source": l.source,
            "sourceName": name(l.source),
        })).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_names_match_acs3_keys() {
        assert_eq!(source_key("mixamorig:LeftArm"), "leftarm");
        assert_eq!(source_key("Bip01-Spine (1)"), "spine");
        assert_eq!(source_key("Left Hand"), "lefthand");
        assert_eq!(source_key("Right_Up_Leg"), "rightupleg");
    }

    #[test]
    fn finger_tips_are_hinges() {
        assert!(is_hinge("index.L.seg2"));
        assert!(is_hinge("thumb.R.seg3"));
        assert!(!is_hinge("index.L.seg1"));
        assert!(!is_hinge("leg.L.shin"));
    }

    #[test]
    fn angles_near_keeps_curves_continuous() {
        let order = crate::RotationOrder::Xyz;
        let near = DVec3::new(0., 0., 3.1);
        let q = order.quat(DVec3::new(0., 0., -3.1));
        let a = angles_near(order, q, near);
        assert!((a.z - (std::f64::consts::TAU - 3.1)).abs() < 1e-9, "{a}");
        let back = order.quat(a);
        assert!(back.dot(q).abs() > 1. - 1e-9);
    }
}
