//! The Vertex Color tool (spec vertex-maps-2026-12-22/SPEC-COLOUR-MAPS.md,
//! CLR-20..29c): one colour on the selection, in the first-picked colour
//! map.
//!
//! | Mode | Selected | Writes |
//! |---|---|---|
//! | Vertex | points | their point values (CLR-21) |
//! | Edge | edges | their points' point values (CLR-29a) |
//! | Vertex, Edge | nothing | every point value (CLR-22, 29) |
//! | Polygon | polygons | their points and their own corners (CLR-24) |
//! | Polygon, Discontinuous | polygons | only their own corners (CLR-25) |
//! | Polygon | nothing | every point value (CLR-29) |
//! | Polygon, Discontinuous | nothing | every corner (CLR-29) |
//!
//! A corner that has a value of its own and isn't in that table keeps it
//! (CLR-27, 28).
//!
//! The tool waits for the first click in a view, then every change of a
//! setting rewrites the result (CLR-29c, 29d): the shared click to start
//! layer (`tools/click_start.rs`), by its row in the preset table. A falloff
//! blends from the old colour to the new one (CLR-26a).
use crate::color_maps::{self, ColorKind};
use crate::{Editor, Mesh, Mode, Parameters, Result, Scene};
use glam::{DVec3, DVec4};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// The tool's settings (CLR-20).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct VertexColorOptions {
    pub color: DVec3,
    /// 0 to 1, shown in percent.
    pub alpha: f64,
    /// Write `alpha` to an RGBA map; off writes 1 (CLR-23).
    pub use_alpha: bool,
    /// Colour the selected polygons' corners only (CLR-25).
    pub discontinuous: bool,
}
impl Default for VertexColorOptions {
    fn default() -> Self {
        Self {
            // The first use's (CLR-20a).
            color: DVec3::ZERO,
            alpha: 0.,
            use_alpha: false,
            discontinuous: false,
        }
    }
}
impl VertexColorOptions {
    /// What a reset gives (CLR-20): the colour stays, Alpha is 100 %.
    pub fn reset(self) -> Self {
        Self {
            color: self.color,
            alpha: 1.,
            ..Self::default()
        }
    }
    /// CLR-23: what a map of `kind` stores. An RGB map keeps alpha 1.
    fn value(&self, kind: ColorKind) -> DVec4 {
        let own_alpha = kind == ColorKind::Rgba && self.use_alpha;
        self.color.extend(if own_alpha { self.alpha } else { 1. })
    }
}

/// Which values a use writes: points, and every corner of `polygons`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ColorTarget {
    pub points: BTreeSet<u32>,
    pub polygons: BTreeSet<u32>,
}

/// The table above, for the active mesh of `scene`.
pub fn target(scene: &Scene, mesh: &Mesh, discontinuous: bool) -> ColorTarget {
    let s = &scene.selection;
    let every_point = || (0..mesh.vertices.len() as u32).collect();
    let (points, polygons) = match s.mode {
        Mode::Vertex if !s.vertices.is_empty() => {
            (s.vertices.iter().copied().collect(), BTreeSet::new())
        }
        Mode::Edge if !s.edges.is_empty() => (
            s.edges.iter().flat_map(|&(a, b)| [a, b]).collect(),
            BTreeSet::new(),
        ),
        Mode::Polygon if !s.faces.is_empty() => {
            let polygons: BTreeSet<u32> = s.faces.iter().copied().collect();
            let points = if discontinuous {
                BTreeSet::new()
            } else {
                (polygons.iter())
                    .filter_map(|&f| mesh.faces.get(f as usize))
                    .flat_map(|face| face.vertices.iter().copied())
                    .collect()
            };
            (points, polygons)
        }
        Mode::Polygon if discontinuous => (BTreeSet::new(), (0..mesh.faces.len() as u32).collect()),
        _ => (every_point(), BTreeSet::new()),
    };
    ColorTarget { points, polygons }
}

/// `value` blended over `old` by falloff strength `f` (CLR-26a); no old
/// value counts as black. `None` where the falloff doesn't reach.
fn blended(old: Option<DVec4>, value: DVec4, f: f64, kind: ColorKind) -> Option<DVec4> {
    if f <= 0. {
        return None;
    }
    let old = old.unwrap_or(DVec4::ZERO);
    Some(color_maps::of_kind(old + f * (value - old), kind))
}

/// Writes `options`' colour to `target` in map `name`; `falloff` is each
/// point's strength.
pub fn paint(
    mesh: &mut Mesh,
    name: &str,
    target: &ColorTarget,
    options: &VertexColorOptions,
    falloff: Option<&[f64]>,
) -> Result<()> {
    if !options.color.is_finite() || !options.alpha.is_finite() {
        return Err("The colour and alpha must be numbers".into());
    }
    let kind = editable_kind(mesh, name)?;
    let value = options.value(kind);
    let strength = |v: u32| falloff.map_or(1., |w| w.get(v as usize).copied().unwrap_or(0.));
    let point_count = mesh.vertices.len();
    let old_points = (mesh.attributes.point_colors.get(name)).cloned();
    let old_point = |v: u32| old_points.as_ref().and_then(|m| m.get(&v).copied());

    if !target.points.is_empty() {
        let a = &mut *mesh.attributes;
        let points = a.point_colors.entry(name.to_owned()).or_default();
        for &v in target
            .points
            .iter()
            .filter(|&&v| (v as usize) < point_count)
        {
            if let Some(c) = blended(old_point(v), value, strength(v), kind) {
                points.insert(v, c);
            }
        }
    }
    if target.polygons.is_empty() {
        return Ok(());
    }
    let new_points = (mesh.attributes.point_colors.get(name)).cloned();
    let new_point = |v: u32| new_points.as_ref().and_then(|m| m.get(&v).copied());
    let mut rows = match mesh.attributes.corner_colors.get(name) {
        Some(rows) => rows.clone(),
        None => (mesh.faces.iter())
            .map(|f| vec![None; f.vertices.len()])
            .collect(),
    };
    for &f in &target.polygons {
        let (Some(row), Some(face)) = (rows.get_mut(f as usize), mesh.faces.get(f as usize)) else {
            continue;
        };
        for (corner, &v) in row.iter_mut().zip(&face.vertices) {
            // CLR-26d: a corner blends from its own colour, else from its
            // point's, as it is after this write (CLR-26b).
            let old = corner.or_else(|| new_point(v));
            if let Some(c) = blended(old, value, strength(v), kind) {
                *corner = Some(c);
            }
        }
    }
    (mesh.attributes.corner_colors).insert(name.to_owned(), rows);
    Ok(())
}

/// The kind of colour map `name`, or why the tool can't write it.
fn editable_kind(mesh: &Mesh, name: &str) -> Result<ColorKind> {
    let kind = color_maps::kind_of(mesh, name)
        .ok_or_else(|| format!("No colour map \u{201c}{name}\u{201d} on this mesh"))?;
    if color_maps::in_typed_storage(mesh, name) {
        return Err("This colour map's storage can't be edited yet".into());
    }
    Ok(kind)
}

impl Editor {
    /// CLR-20: the tool needs a picked colour map, on `mesh` or another
    /// active mesh (VML-22).
    pub(crate) fn check_start_vertex_color(&self, mesh: &Mesh) -> Result<()> {
        let name = self.vertex_color_map()?;
        let meshes = self.scene.active_meshes().into_iter();
        let mut items = meshes.filter_map(|id| self.scene.item(id));
        if items.any(|i| editable_kind(&i.mesh, name).is_ok()) {
            return Ok(());
        }
        editable_kind(mesh, name).map(|_| ())
    }

    fn vertex_color_map(&self) -> Result<&str> {
        self.edit_color_map()
            .ok_or_else(|| "Pick an RGB or RGBA map in the Vertex Maps list first".into())
    }

    /// The live tool's result on the active mesh.
    pub(crate) fn preview_vertex_color(&self, scene: &mut Scene, p: &Parameters) -> Result<()> {
        let name = self.vertex_color_map()?;
        let item = scene.active().ok_or("Select a mesh for Vertex Color")?;
        // VML-22: a mesh without the picked map is left alone.
        if !color_maps::exists(&item.mesh, name) {
            return Ok(());
        }
        let target = target(scene, &item.mesh, p.vertex_color.discontinuous);
        let falloff = self.falloff_weights(scene, item.id)?;
        let item = scene.active_mut().ok_or("Select a mesh for Vertex Color")?;
        paint(
            &mut item.mesh,
            name,
            &target,
            &p.vertex_color,
            falloff.as_deref(),
        )
    }
}
