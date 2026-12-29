//! Polygon groups kept in an item tag (kit API 2): a bridge from a CAD
//! program writes which CAD face each polygon came from, and these
//! commands work with whole faces:
//!
//! - `operandi.groups.select tag:<T> [fillets:true]`: the polygon
//!   selection grows to the whole groups it touches (with `fillets`, also
//!   the fillets next to them, again and again);
//! - `operandi.groups.borders tag:<T>`: the edges between groups are
//!   selected (the CAD borders);
//! - `operandi.groups.parts tag:<T> [prefix:]`: each group becomes a Part
//!   tag (`Face 12`);
//! - `operandi.groups.sets tag:<T> [prefix:]`: each group becomes a
//!   polygon selection set.
//!
//! The tag holds runs in polygon order, `group:count` separated by spaces
//! (`0:6 1:2 0:1`), as [`encode`] writes them. It is only right while the
//! polygons are the ones it was written for: a mesh with another polygon
//! count is refused.
use crate::{Command, Editor, Mode};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

type Args = Map<String, Value>;
type Out = Result<Option<Command>, String>;

/// The most polygon selection sets a mesh may have (mesh_attributes.rs).
const MAX_SETS: usize = 1024;

/// `groups` (one per polygon) as tag text.
pub fn encode(groups: &[u32]) -> String {
    let mut out = String::new();
    let mut at = 0;
    while at < groups.len() {
        let g = groups[at];
        let run = groups[at..].iter().take_while(|&&x| x == g).count();
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&format!("{g}:{run}"));
        at += run;
    }
    out
}

/// Tag text back as one group per polygon.
pub fn decode(text: &str) -> Result<Vec<u32>, String> {
    let mut groups = Vec::new();
    for run in text.split_whitespace() {
        let (g, n) = run
            .split_once(':')
            .ok_or(format!("\"{run}\" isn't group:count"))?;
        let g: u32 = g
            .parse()
            .map_err(|_| format!("\"{run}\" isn't group:count"))?;
        let n: usize = n
            .parse()
            .map_err(|_| format!("\"{run}\" isn't group:count"))?;
        if groups.len() + n > 50_000_000 {
            return Err("Too many polygons in the group tag".into());
        }
        groups.extend(std::iter::repeat_n(g, n));
    }
    Ok(groups)
}

/// The mesh item the command works on (`item:`, else the active item)
/// and its polygon groups, checked against its polygons.
fn target(e: &Editor, a: &Args) -> Result<(u64, Vec<u32>), String> {
    let tag = a
        .get("tag")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .ok_or("Give tag: the item tag that holds the polygon groups")?;
    let id = match a.get("item") {
        Some(v) => v
            .as_u64()
            .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
            .ok_or("item: is an item id")?,
        None => e.scene.selection.item.ok_or("Select a mesh item")?,
    };
    let item = e.scene.item(id).ok_or(format!("No item {id}"))?;
    if !item.is_mesh() {
        return Err(format!("{} isn't a mesh", item.name));
    }
    let text = item
        .common
        .extras
        .tags
        .iter()
        .find(|t| t.kind == tag)
        .map(|t| t.value.as_str())
        .ok_or(format!("{} has no {tag} tag (no face groups)", item.name))?;
    let groups = decode(text)?;
    if groups.len() != item.mesh.faces.len() {
        return Err(format!(
            "{} has changed since its face groups were written ({} polygons, the tag says {}): refresh it",
            item.name,
            item.mesh.faces.len(),
            groups.len()
        ));
    }
    Ok((id, groups))
}

/// Per group: its area and how far (degrees) its polygons turn from the
/// group's mean normal; and each group's neighbours.
struct GroupShape {
    area: Vec<f64>,
    bend: Vec<f64>,
    neighbours: Vec<BTreeSet<u32>>,
}

/// Newell's vector of a polygon: along its normal, twice its area long.
fn newell(mesh: &crate::Mesh, vertices: &[u32]) -> glam::DVec3 {
    crate::geometry::polygon_maths::newell_indexed(&mesh.vertices, vertices)
}

fn group_shape(mesh: &crate::Mesh, groups: &[u32]) -> GroupShape {
    let n = groups.iter().max().map_or(0, |g| *g as usize + 1);
    let mut area = vec![0.0; n];
    let mut sum = vec![glam::DVec3::ZERO; n];
    let mut normals = Vec::with_capacity(groups.len());
    let mut sides: BTreeMap<(u32, u32), BTreeSet<u32>> = BTreeMap::new();
    for (face, &g) in mesh.faces.iter().zip(groups) {
        let v = newell(mesh, &face.vertices);
        let k = face.vertices.len();
        for c in 0..k {
            let (p, q) = (face.vertices[c], face.vertices[(c + 1) % k]);
            sides.entry((p.min(q), p.max(q))).or_default().insert(g);
        }
        let normal = v.normalize_or_zero();
        area[g as usize] += v.length() * 0.5;
        sum[g as usize] += normal;
        normals.push(normal);
    }
    let mut bend = vec![0.0f64; n];
    for (normal, &g) in normals.iter().zip(groups) {
        let mean = sum[g as usize].normalize_or_zero();
        let angle = normal.dot(mean).clamp(-1.0, 1.0).acos().to_degrees();
        bend[g as usize] = bend[g as usize].max(angle);
    }
    let mut neighbours = vec![BTreeSet::new(); n];
    for gs in sides.values().filter(|gs| gs.len() > 1) {
        for &g in gs {
            neighbours[g as usize].extend(gs.iter().filter(|&&o| o != g));
        }
    }
    GroupShape {
        area,
        bend,
        neighbours,
    }
}

/// A fillet: a bent group between two or more others, small next to its
/// largest neighbour (`ratio` of its area at most).
fn is_fillet(s: &GroupShape, g: u32, min_bend: f64, ratio: f64) -> bool {
    let g = g as usize;
    if s.bend[g] < min_bend || s.neighbours[g].len() < 2 {
        return false;
    }
    let largest = s.neighbours[g]
        .iter()
        .map(|&o| s.area[o as usize])
        .fold(0.0, f64::max);
    largest > 0.0 && s.area[g] <= largest * ratio
}

fn number(a: &Args, key: &str, default: f64) -> Result<f64, String> {
    match a.get(key) {
        None => Ok(default),
        Some(v) => v
            .as_f64()
            .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
            .filter(|x| x.is_finite() && *x >= 0.0)
            .ok_or(format!("{key}: is a number, 0 or more")),
    }
}

fn prefix(a: &Args) -> String {
    a.get("prefix")
        .and_then(Value::as_str)
        .unwrap_or("Face ")
        .to_owned()
}

/// The edges between groups. With `angle` (degrees) above 0, only where
/// the two groups meet at more than it: a pair of groups is weighed as a
/// whole, its edges' bends averaged by their lengths, so a tangent fillet
/// joins its face and one odd triangle can't split a smooth panel.
fn borders(mesh: &crate::Mesh, groups: &[u32], angle: f64) -> Vec<(u32, u32)> {
    // Each edge's polygons: a border has polygons of two groups.
    let mut sides: BTreeMap<(u32, u32), Vec<usize>> = BTreeMap::new();
    for (f, face) in mesh.faces.iter().enumerate() {
        let n = face.vertices.len();
        for k in 0..n {
            let (p, q) = (face.vertices[k], face.vertices[(k + 1) % n]);
            sides.entry((p.min(q), p.max(q))).or_default().push(f);
        }
    }
    let between = |fs: &[usize]| {
        let first = groups[fs[0]];
        fs.iter().any(|&f| groups[f] != first)
    };
    let candidates: Vec<((u32, u32), Vec<usize>)> =
        sides.into_iter().filter(|(_, fs)| between(fs)).collect();
    if angle <= 0.0 {
        return candidates.into_iter().map(|(edge, _)| edge).collect();
    }
    let normal = |f: usize| newell(mesh, &mesh.faces[f].vertices).normalize_or_zero();
    // Per pair of groups: the length-weighted sum of bends and of lengths.
    let mut pairs: BTreeMap<(u32, u32), (f64, f64)> = BTreeMap::new();
    let mut edge_pair = Vec::with_capacity(candidates.len());
    for ((p, q), fs) in &candidates {
        let a = fs[0];
        let Some(&b) = fs.iter().find(|&&f| groups[f] != groups[a]) else {
            continue;
        };
        let bend = normal(a)
            .dot(normal(b))
            .clamp(-1.0, 1.0)
            .acos()
            .to_degrees();
        let length = mesh.vertices[*p as usize].distance(mesh.vertices[*q as usize]);
        let key = (groups[a].min(groups[b]), groups[a].max(groups[b]));
        let sum = pairs.entry(key).or_default();
        sum.0 += bend * length;
        sum.1 += length;
        edge_pair.push(((*p, *q), key));
    }
    edge_pair
        .into_iter()
        .filter(|(_, key)| {
            let (bend, length) = pairs[key];
            length > 0.0 && bend / length > angle
        })
        .map(|(edge, _)| edge)
        .collect()
}

/// The handler behind the `operandi.groups.*` entries.
pub fn run(e: &mut Editor, name: &str, a: &Args) -> Out {
    let (id, groups) = target(e, a)?;
    match name {
        "operandi.groups.select" => {
            let selected: Vec<u32> = if e.scene.selection.item == Some(id) {
                e.scene.selection.faces.to_vec()
            } else {
                Vec::new()
            };
            if selected.is_empty() {
                return Err("Select a polygon of each CAD face to select".into());
            }
            let mut wanted: BTreeSet<u32> = selected
                .iter()
                .filter_map(|&f| groups.get(f as usize).copied())
                .collect();
            let fillets = match a.get("fillets") {
                None => false,
                Some(Value::Bool(b)) => *b,
                Some(v) => crate::command_args::boolean(
                    "fillets",
                    v.as_str().ok_or("fillets: is true or false")?,
                )?,
            };
            if fillets {
                // Fillets next to the faces, and next to those, until none
                // is left (a fillet chain around a part).
                let min_bend = number(a, "angle", 5.0)?;
                let ratio = number(a, "ratio", 0.06)?;
                let shape = group_shape(e.scene.item(id).expect("checked").mesh.open(), &groups);
                loop {
                    let more: Vec<u32> = wanted
                        .iter()
                        .flat_map(|&g| shape.neighbours[g as usize].iter().copied())
                        .filter(|o| !wanted.contains(o) && is_fillet(&shape, *o, min_bend, ratio))
                        .collect();
                    if more.is_empty() {
                        break;
                    }
                    wanted.extend(more);
                }
            }
            let faces: Vec<u32> = (0..groups.len() as u32)
                .filter(|&f| wanted.contains(&groups[f as usize]))
                .collect();
            e.anim_step("Select Faces", |e| {
                let s = &mut e.scene.selection;
                s.item = Some(id);
                s.mode = Mode::Polygon;
                s.faces = faces.into();
                Ok(true)
            })?;
        }
        "operandi.groups.borders" => {
            let mesh = &e.scene.item(id).expect("checked").mesh;
            let edges = borders(mesh, &groups, number(a, "angle", 0.0)?);
            if edges.is_empty() {
                return Err("The mesh is one CAD face: it has no borders".into());
            }
            e.anim_step("Select CAD Borders", |e| {
                let s = &mut e.scene.selection;
                s.item = Some(id);
                s.mode = Mode::Edge;
                s.edges = edges.into();
                Ok(true)
            })?;
        }
        "operandi.groups.parts" => {
            let prefix = prefix(a);
            e.anim_step("Tag Parts", |e| {
                let item = e.scene.item_mut(id).expect("checked");
                let mut mesh = item.mesh.to_owned_value();
                let mut faces = mesh.faces.to_owned_value();
                for (face, g) in faces.iter_mut().zip(&groups) {
                    face.part = Some(format!("{prefix}{g}").into());
                }
                mesh.faces = crate::Shared::new(faces);
                item.mesh = crate::MeshSlot::from(mesh);
                Ok(true)
            })?;
        }
        "operandi.groups.sets" => {
            let prefix = prefix(a);
            let mut sets: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
            for (f, &g) in groups.iter().enumerate() {
                sets.entry(g).or_default().insert(f as u32);
            }
            e.anim_step("Make Selection Sets", |e| {
                let item = e.scene.item_mut(id).expect("checked");
                let mut mesh = item.mesh.to_owned_value();
                let mut attributes = mesh.attributes.to_owned_value();
                let others = attributes
                    .polygon_sets
                    .keys()
                    .filter(|k| !k.starts_with(&prefix))
                    .count();
                if others + sets.len() > MAX_SETS {
                    return Err(format!(
                        "{} CAD faces are more selection sets than a mesh can hold ({MAX_SETS})",
                        sets.len()
                    ));
                }
                attributes
                    .polygon_sets
                    .retain(|k, _| !k.starts_with(&prefix));
                for (g, faces) in sets {
                    attributes
                        .polygon_sets
                        .insert(format!("{prefix}{g}"), faces);
                }
                mesh.attributes = crate::Shared::new(attributes);
                item.mesh = crate::MeshSlot::from(mesh);
                Ok(true)
            })?;
        }
        other => return Err(format!("{other} isn't a groups command")),
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_survive_their_tag_text() {
        let groups = [0, 0, 0, 1, 1, 0, 7];
        assert_eq!(encode(&groups), "0:3 1:2 0:1 7:1");
        assert_eq!(decode(&encode(&groups)).unwrap(), groups);
        assert_eq!(decode("").unwrap(), Vec::<u32>::new());
        assert!(decode("3").is_err());
    }
}
