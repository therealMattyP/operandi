//! Whole-map edits of a colour map's values (spec
//! vertex-maps-2026-12-22/SPEC-WEIGHT-EXTRAS.md v1.8, WX-xx): Clamp,
//! Quantize, Jitter, Smooth and Unify on the picked colour map, on every
//! active mesh that has it. One undo step.
//!
//! - WX-05 Clamp, Quantize and Jitter act on every component of the point
//!   values and the corner values; WX-160 alpha is one of them on RGBA. The
//!   maths per number is the weight maps' (WX-10, 20, 21, 30, 31).
//! - WX-140, 149 Selected points, or a selected edge's points: only their
//!   point values. WX-141 Selected
//!   polygons: their points' values and the corners on those polygons.
//!   WX-142 Nothing selected: every value. Points with no value stay
//!   without one.
//! - WX-143..148 Smooth ([`smooth`]) writes one value per point, which
//!   replaces the point's corners. WX-161 It does nothing on RGBA maps, so
//!   it is refused there.
//! - WX-150..153 Unify removes a corner value within Cutoff of its point's
//!   value; it works by polygons, never by points.
//!
//! Cull and Normalize changed nothing on a colour map (WX-05), so there
//! are none here.
use crate::color_maps::{ColorKind, exists, kind_of};
use crate::weight_map_edit::{fresh_seed, selected_points};
use crate::weight_map_values::MAX_SMOOTH_PASSES;
use crate::{Command, Editor, Mesh, Mode, Result};
use glam::DVec4;
use std::collections::{BTreeMap, BTreeSet};

/// One edit of a colour map's values, with its settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ColorMapEdit {
    /// Components above `cutoff` become it.
    Clamp { cutoff: f64 },
    /// Components go to the nearest multiple of `amount`, halves up.
    Quantize { amount: f64 },
    /// Each component gets its own offset; the same seed gives the same
    /// ones.
    Jitter { amount: f64, seed: u32 },
    /// `count` passes; amount 1 = 100 %.
    Smooth { amount: f64, count: u32 },
    /// Corner values within `cutoff` of their point's value go.
    Unify { cutoff: f64 },
}

impl ColorMapEdit {
    /// The undo step's name.
    pub fn label(self) -> &'static str {
        match self {
            Self::Clamp { .. } => "Clamp Colour Map",
            Self::Quantize { .. } => "Quantize Colour Map",
            Self::Jitter { .. } => "Jitter Colour Map",
            Self::Smooth { .. } => "Smooth Colour Map",
            Self::Unify { .. } => "Unify Colour Map",
        }
    }

    /// Refuses settings no value can be worked out from.
    pub fn validate(self) -> Result<()> {
        let (Self::Clamp { cutoff: n }
        | Self::Unify { cutoff: n }
        | Self::Quantize { amount: n }
        | Self::Jitter { amount: n, .. }
        | Self::Smooth { amount: n, .. }) = self;
        if !n.is_finite() {
            return Err("The settings must be numbers".into());
        }
        match self {
            Self::Quantize { amount } if amount <= 0. => {
                Err("Quantize needs an Amount above 0".into())
            }
            Self::Jitter { amount, .. } if amount < 0. => {
                Err("Jitter needs an Amount of 0 or more".into())
            }
            Self::Smooth { amount, .. } if amount < 0. => {
                Err("Smooth needs an Amount of 0 or more".into())
            }
            Self::Smooth { count, .. } if count > MAX_SMOOTH_PASSES => {
                Err(format!("Count must be at most {MAX_SMOOTH_PASSES}"))
            }
            Self::Unify { cutoff } if cutoff < 0. => {
                Err("Unify needs a Cutoff of 0 or more".into())
            }
            _ => Ok(()),
        }
    }
}

/// What an edit acts on in one mesh.
#[derive(Clone, Debug)]
pub enum Chosen {
    /// Nothing is selected: everything.
    All,
    /// Selected points, or the points of selected edges (WX-02).
    Points(BTreeSet<u32>),
    /// Selected polygons and their points.
    Polygons {
        faces: BTreeSet<u32>,
        points: BTreeSet<u32>,
    },
}

impl Chosen {
    fn point(&self, v: u32) -> bool {
        match self {
            Self::All => true,
            Self::Points(points) | Self::Polygons { points, .. } => points.contains(&v),
        }
    }

    /// Whether polygon `f`'s own corner values change (WX-140..142).
    fn corners_of(&self, f: u32) -> bool {
        match self {
            Self::All => true,
            Self::Points(_) => false,
            Self::Polygons { faces, .. } => faces.contains(&f),
        }
    }

    fn is_empty(&self) -> bool {
        match self {
            Self::All => false,
            Self::Points(points) | Self::Polygons { points, .. } => points.is_empty(),
        }
    }
}

type PointColors = BTreeMap<u32, DVec4>;
type CornerColors = Vec<Vec<Option<DVec4>>>;

/// Runs `edit` on colour map `name` of `mesh`. `false` when no value
/// changed.
pub fn edit_color_map(
    mesh: &mut Mesh,
    name: &str,
    chosen: &Chosen,
    edit: ColorMapEdit,
) -> Result<bool> {
    edit.validate()?;
    let kind =
        kind_of(mesh, name).ok_or_else(|| format!("No colour map \u{201c}{name}\u{201d}"))?;
    let a = &mesh.attributes;
    if a.typed_maps.contains_key(name)
        && !a.point_colors.contains_key(name)
        && !a.corner_colors.contains_key(name)
    {
        return Err("This colour map's storage can't be edited yet".into());
    }
    let mut points = a.point_colors.get(name).cloned().unwrap_or_default();
    let mut corners = a.corner_colors.get(name).cloned().unwrap_or_default();
    let used = kind.components();
    match edit {
        ColorMapEdit::Clamp { cutoff } => {
            each_component(&mut points, &mut corners, chosen, used, |c, _| {
                c.min(cutoff)
            });
        }
        ColorMapEdit::Quantize { amount } => {
            each_component(&mut points, &mut corners, chosen, used, |c, _| {
                (c / amount + 0.5).floor() * amount
            });
        }
        ColorMapEdit::Jitter { amount, seed } => {
            let seed = u64::from(seed) << 32;
            each_component(&mut points, &mut corners, chosen, used, |c, n| {
                let r = crate::vertex_map_texture::random01(seed.wrapping_add(n));
                c + (2. * r - 1.) * amount
            });
        }
        ColorMapEdit::Smooth { amount, count } => {
            if kind == ColorKind::Rgba {
                return Err("Smooth works on RGB maps, not RGBA".into());
            }
            smooth(mesh, &mut points, &mut corners, chosen, amount, count);
        }
        ColorMapEdit::Unify { cutoff } => {
            if matches!(chosen, Chosen::Points(_)) {
                return Err(
                    "Unify works on selected polygons, or on the whole mesh with nothing selected"
                        .into(),
                );
            }
            unify(mesh, &points, &mut corners, chosen, cutoff);
        }
    }
    let a = &mut *mesh.attributes;
    let mut changed = false;
    if a.point_colors.get(name).is_some_and(|old| *old != points)
        || (!a.point_colors.contains_key(name) && !points.is_empty())
    {
        a.point_colors.insert(name.to_owned(), points);
        changed = true;
    }
    if a.corner_colors.get(name).is_some_and(|old| *old != corners) {
        a.corner_colors.insert(name.to_owned(), corners);
        changed = true;
    }
    Ok(changed)
}

/// Runs `f` on the first `used` components of the chosen values. Its
/// second argument is different for every number in the map.
fn each_component(
    points: &mut PointColors,
    corners: &mut CornerColors,
    chosen: &Chosen,
    used: usize,
    f: impl Fn(f64, u64) -> f64,
) {
    let mut number = 0u64;
    let mut run = |c: &mut DVec4, acts: bool| {
        for i in 0..used {
            if acts {
                c[i] = f(c[i], number);
            }
            number += 1;
        }
    };
    for (&v, c) in points.iter_mut() {
        run(c, chosen.point(v));
    }
    for (face, row) in corners.iter_mut().enumerate() {
        let acts = chosen.corners_of(face as u32);
        for c in row.iter_mut().flatten() {
            run(c, acts);
        }
    }
}

/// WX-150..152: each corner is judged on its own, at Cutoff counts as
/// within it, and a point with no value keeps its corners.
fn unify(
    mesh: &Mesh,
    points: &PointColors,
    corners: &mut CornerColors,
    chosen: &Chosen,
    cutoff: f64,
) {
    for (f, (face, row)) in mesh.faces.iter().zip(corners).enumerate() {
        if !chosen.corners_of(f as u32) {
            continue;
        }
        for (v, c) in face.vertices.iter().zip(row) {
            let near = |c: &DVec4| {
                points
                    .get(v)
                    .is_some_and(|p| (*c - *p).abs().max_element() <= cutoff)
            };
            if c.as_ref().is_some_and(near) {
                *c = None;
            }
        }
    }
}

/// Smooth on an RGB map: the weight maps' passes (WX-80, 81), where a
/// point's value is the mean of its point value and its corner values
/// (WX-143, WX-147) and a point with neither counts as 0. The result
/// becomes the point's value and its corner values go (WX-144).
fn smooth(
    mesh: &Mesh,
    points: &mut PointColors,
    corners: &mut CornerColors,
    chosen: &Chosen,
    amount: f64,
    count: u32,
) {
    if amount == 0. || count == 0 {
        return;
    }
    let n = mesh.vertices.len();
    let mut near = vec![Vec::new(); n];
    for (a, b) in mesh.edges() {
        near[a as usize].push(b);
        near[b as usize].push(a);
    }
    let acting: Vec<u32> = (0..n as u32).filter(|&v| chosen.point(v)).collect();
    let mut now = point_means(mesh, points, corners);
    for _ in 0..count {
        for &v in &acting {
            let around = &near[v as usize];
            let sum: DVec4 = around.iter().map(|&u| now[u as usize]).sum();
            now[v as usize] =
                (now[v as usize] + amount * sum) / (1. + amount * around.len() as f64);
        }
    }
    for &v in &acting {
        // RGB maps keep alpha 1.
        points.insert(v, now[v as usize].truncate().extend(1.));
    }
    for (face, row) in mesh.faces.iter().zip(corners) {
        for (&v, c) in face.vertices.iter().zip(row) {
            if chosen.point(v) {
                *c = None;
            }
        }
    }
}

/// Each point's value for [`smooth`] (WX-143, WX-147, WX-148): the mean of
/// its point value and of every corner value there, equal ones included.
/// 0 where it has none.
fn point_means(mesh: &Mesh, points: &PointColors, corners: &CornerColors) -> Vec<DVec4> {
    let n = mesh.vertices.len();
    let mut sums = vec![(DVec4::ZERO, 0u32); n];
    let mut add = |v: u32, c: DVec4| {
        if let Some((sum, count)) = sums.get_mut(v as usize) {
            *sum += c;
            *count += 1;
        }
    };
    for (&v, &c) in points {
        add(v, c);
    }
    for (face, row) in mesh.faces.iter().zip(corners) {
        for (&v, c) in face.vertices.iter().zip(row) {
            if let Some(c) = *c {
                add(v, c);
            }
        }
    }
    sums.into_iter()
        .map(|(sum, count)| sum / f64::from(count.max(1)))
        .collect()
}

impl Editor {
    /// Clamp, Quantize, Jitter, Smooth or Unify the picked colour map.
    pub(crate) fn edit_picked_color_map(&mut self, edit: ColorMapEdit) -> Result<()> {
        self.require_idle()?;
        edit.validate()?;
        let name = (self.edit_color_map().map(str::to_owned))
            .ok_or("Pick a colour map in the Vertex Maps list first")?;
        let targets: Vec<(u64, Chosen)> = (self.scene.active_meshes().into_iter())
            .filter(|&id| self.scene.item(id).is_some_and(|i| exists(&i.mesh, &name)))
            .map(|id| (id, self.chosen_on(id)))
            .collect();
        if targets.is_empty() {
            return Err(format!(
                "No active mesh has the colour map \u{201c}{name}\u{201d}"
            ));
        }
        // With a selection on one mesh, a mesh with none stays as it is.
        let any_selected = targets.iter().any(|(_, chosen)| !chosen.is_empty());
        let before = self.scene.clone();
        let mut changed = false;
        for (id, chosen) in targets {
            let chosen = match (any_selected, chosen.is_empty()) {
                (true, true) => continue,
                (false, _) => Chosen::All,
                _ => chosen,
            };
            let item = self.scene.item_mut(id).ok_or("A mesh went away")?;
            match edit_color_map(&mut item.mesh, &name, &chosen, edit) {
                Ok(c) => changed |= c,
                Err(e) => {
                    self.scene = before;
                    return Err(e);
                }
            }
        }
        if changed {
            self.record(edit.label().into(), before);
        } else {
            self.scene = before;
        }
        Ok(())
    }

    /// Mesh `id`'s component selection; empty when it has none.
    fn chosen_on(&self, id: u64) -> Chosen {
        let points = selected_points(&self.scene, id);
        let s = &self.scene.selection;
        if s.mode == Mode::Polygon {
            Chosen::Polygons {
                faces: s.faces_of(id).iter().copied().collect(),
                points,
            }
        } else {
            Chosen::Points(points)
        }
    }
}

/// The script lines `operandi.colorMap.clamp`, `quantize`, `jitter`,
/// `smooth` and `unify`, `None` for any other line.
pub(crate) fn script_command(
    name: &str,
    a: &serde_json::Map<String, serde_json::Value>,
) -> Result<Option<Command>> {
    use crate::command_exec::req_num;
    use crate::weight_map_edit::{opt_num, whole};
    let edit = match name.strip_prefix("operandi.colorMap.") {
        Some("clamp") => ColorMapEdit::Clamp {
            cutoff: req_num(a, "cutoff")?,
        },
        Some("quantize") => ColorMapEdit::Quantize {
            amount: req_num(a, "amount")?,
        },
        Some("jitter") => ColorMapEdit::Jitter {
            amount: req_num(a, "amount")?,
            seed: whole(a, "seed")?.unwrap_or_else(fresh_seed),
        },
        // WX-120: Amount starts at 0 and Count at 3, Unify's Cutoff at 1.
        Some("smooth") => ColorMapEdit::Smooth {
            amount: opt_num(a, "amount")?.unwrap_or(0.),
            count: whole(a, "count")?.unwrap_or(3),
        },
        Some("unify") => ColorMapEdit::Unify {
            cutoff: opt_num(a, "cutoff")?.unwrap_or(1.),
        },
        _ => return Ok(None),
    };
    Ok(Some(Command::EditColorMap(edit)))
}
