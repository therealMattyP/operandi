//! Select Error UVs (UVT-81; measured rules SEU-01..08, 2026-12-22): the
//! polygons of every selected mesh that fail any ticked check on one named
//! UV map join the polygon selection.
//!
//! This file has the command and the checks that look at one polygon.
//! `uv_errors/pairs.rs` has the two that compare polygons, Cross
//! Intersection and Stacked.
//!
//! Different from the measured behaviour on purpose, or not measured:
//! - Cross Intersection finds every overlap (the maintainer, 2026-12-22).
//!   The measured rule misses some, such as two bars forming a plus sign.
//! - With no map named, the command checks the primary mesh's selected map
//!   (UVT-01), as the other UV commands do.
//! - Hidden and locked polygons are checked but not selected: they never
//!   stay in a selection (LCK-22, HID-04). The message counts them.
//! - With nothing to select, the selection and the mode stay as they were.
use crate::geometry::polygon_maths::signed_area;
use crate::uv::uv_maps::{UvRows, current_map};
use crate::{Mesh, Mode, Result};
use glam::DVec2;
use rayon::prelude::*;

mod pairs;

/// Select Error UVs' checks (SEU-01) and the map they read.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ErrorTests {
    /// `None`: the primary mesh's selected UV map.
    pub map: Option<String>,
    pub cross: bool,
    pub self_intersection: bool,
    pub flipped: bool,
    pub stacked: bool,
    pub udim_border: bool,
    pub zero_area: bool,
}

impl Default for ErrorTests {
    fn default() -> Self {
        Self {
            map: None,
            cross: true,
            self_intersection: true,
            flipped: true,
            stacked: false,
            udim_border: false,
            zero_area: true,
        }
    }
}

impl ErrorTests {
    fn any(&self) -> bool {
        self.cross
            || self.self_intersection
            || self.flipped
            || self.stacked
            || self.udim_border
            || self.zero_area
    }
}

/// Zero Area (SEU-07), in UV units squared, whatever the map's size.
const ZERO_AREA: f64 = 1e-10;
/// Rounding left in a computed area, as a share of the polygon's size
/// squared, so a polygon squashed to a slanted line isn't Flipped.
const AREA_ROUNDING: f64 = 1e-14;
/// Rounding left in a computed distance, as a share of the polygon's size.
/// Far below the smallest crossing that was measured to count (1e-7).
const DISTANCE_ROUNDING: f64 = 1e-9;

/// One polygon with UVs: its number and its corners in the map.
struct Outline {
    face: u32,
    uvs: Vec<DVec2>,
}

fn bounds(uvs: &[DVec2]) -> (DVec2, DVec2) {
    uvs.iter().fold(
        (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
        |(lo, hi), &p| (lo.min(p), hi.max(p)),
    )
}

/// How far `p` is to the left of the line from `a` to `b` (negative on the
/// right); 0 when the line has no length.
fn left_of(a: DVec2, b: DVec2, p: DVec2) -> f64 {
    (b - a).normalize_or_zero().perp_dot(p - a)
}

/// Whether the segments a-b and c-d pass through each other, each end more
/// than `slack` beyond the other segment's line. Touching isn't crossing.
fn segments_cross(a: DVec2, b: DVec2, c: DVec2, d: DVec2, slack: f64) -> bool {
    let apart = |x: f64, y: f64| (x > slack && y < -slack) || (x < -slack && y > slack);
    apart(left_of(c, d, a), left_of(c, d, b)) && apart(left_of(a, b, c), left_of(a, b, d))
}

fn edges(uvs: &[DVec2]) -> impl Iterator<Item = (DVec2, DVec2)> + '_ {
    (0..uvs.len()).map(|i| (uvs[i], uvs[(i + 1) % uvs.len()]))
}

/// SEU-03. Neighbouring edges share a corner, so they never count.
fn crosses_itself(uvs: &[DVec2], size: f64) -> bool {
    let slack = size * DISTANCE_ROUNDING;
    edges(uvs).enumerate().any(|(i, (a, b))| {
        edges(uvs)
            .skip(i + 1)
            .any(|(c, d)| segments_cross(a, b, c, d, slack))
    })
}

/// SEU-06: a whole number lies strictly between `lo` and `hi`.
fn crosses_whole_number(lo: f64, hi: f64) -> bool {
    lo.floor() + 1. < hi
}

/// The checks that need only the polygon itself (SEU-03, 04, 06, 07).
fn fails_alone(uvs: &[DVec2], tests: &ErrorTests) -> bool {
    let (lo, hi) = bounds(uvs);
    let size = (hi - lo).max_element();
    // Measured from a corner, so a far-away tile costs no precision.
    let local: Vec<DVec2> = uvs.iter().map(|&p| p - uvs[0]).collect();
    let area = signed_area(&local);
    (tests.zero_area && area.abs() < ZERO_AREA)
        || (tests.flipped && area < -size * size * AREA_ROUNDING)
        || (tests.udim_border
            && (crosses_whole_number(lo.x, hi.x) || crosses_whole_number(lo.y, hi.y)))
        || (tests.self_intersection && crosses_itself(uvs, size))
}

/// The polygons of `mesh` that fail any ticked check on `rows`, lowest
/// first. Curves and polygons without UVs in the map are skipped.
fn error_faces(mesh: &Mesh, rows: &UvRows, tests: &ErrorTests) -> Vec<u32> {
    let outlines: Vec<Outline> = mesh
        .faces
        .iter()
        .enumerate()
        .filter(|&(f, _)| !mesh.is_polyline(f))
        .filter_map(|(f, face)| {
            let row = rows.get(f)?;
            let uvs = row.iter().copied().collect::<Option<Vec<_>>>()?;
            (!uvs.is_empty() && uvs.len() == face.vertices.len()).then_some(Outline {
                face: f as u32,
                uvs,
            })
        })
        .collect();
    let mut bad: Vec<bool> = outlines
        .par_iter()
        .map(|o| fails_alone(&o.uvs, tests))
        .collect();
    for i in pairs::failing(mesh, &outlines, tests.cross, tests.stacked) {
        bad[i as usize] = true;
    }
    outlines
        .iter()
        .zip(bad)
        .filter_map(|(o, bad)| bad.then_some(o.face))
        .collect()
}

/// How one mesh's UV map is laid out, for reports (`mesh_check`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UvReport {
    pub islands: usize,
    /// Polygons with no UVs in the map, curves left out.
    pub without_uvs: usize,
    /// Polygons lying over another, facing away, or squashed to nothing.
    pub overlapping: usize,
    pub flipped: usize,
    pub zero_area: usize,
    /// Polygons reaching outside the 0-1 tile.
    pub outside_tile: usize,
}

/// `map` on `mesh`, or `None` when it has no such map.
pub fn report(mesh: &Mesh, map: &str) -> Option<UvReport> {
    let rows = mesh.uv_maps.get(map)?;
    let count = |tests: ErrorTests| error_faces(mesh, rows, &tests).len();
    let none = ErrorTests {
        map: None,
        cross: false,
        self_intersection: false,
        flipped: false,
        stacked: false,
        udim_border: false,
        zero_area: false,
    };
    let mapped: Vec<Vec<(u32, DVec2)>> = (mesh.faces.iter().enumerate())
        .filter(|&(f, _)| !mesh.is_polyline(f))
        .filter_map(|(f, face)| {
            let uvs = rows.get(f)?.iter().copied().collect::<Option<Vec<_>>>()?;
            Some(face.vertices.iter().copied().zip(uvs).collect())
        })
        .collect();
    let polygons = (0..mesh.faces.len())
        .filter(|&f| !mesh.is_polyline(f))
        .count();
    let outside = |p: DVec2| p.min_element() < -ZERO_AREA || p.max_element() > 1. + ZERO_AREA;
    Some(UvReport {
        islands: operandi_uv::pack::uv_islands(&mapped).1,
        without_uvs: polygons - mapped.len(),
        overlapping: count(ErrorTests {
            cross: true,
            stacked: true,
            ..none.clone()
        }),
        flipped: count(ErrorTests {
            flipped: true,
            ..none.clone()
        }),
        zero_area: count(ErrorTests {
            zero_area: true,
            ..none
        }),
        outside_tile: (mapped.iter())
            .filter(|f| f.iter().any(|c| outside(c.1)))
            .count(),
    })
}

/// What a run found, for the status line.
#[derive(Default)]
struct Found {
    selected: usize,
    /// Failing polygons that are hidden or locked.
    protected: usize,
    /// Selected meshes without the map.
    without_map: usize,
}

fn polygons(n: usize) -> String {
    format!("{n} polygon{}", if n == 1 { "" } else { "s" })
}

impl Found {
    fn message(&self, map: &str) -> String {
        let mut text = match (self.selected, self.protected) {
            (0, 0) => "No UV problems found".to_owned(),
            (n, 0) => format!("{} with UV problems", polygons(n)),
            (0, n) => format!(
                "{} with UV problems, hidden or locked, so not selected",
                polygons(n)
            ),
            (n, more) => format!(
                "{} with UV problems; {more} more hidden or locked, not selected",
                polygons(n)
            ),
        };
        if self.without_map > 0 {
            text += &format!(
                " ({} selected mesh{} no UV map \"{map}\")",
                self.without_map,
                if self.without_map == 1 {
                    " has"
                } else {
                    "es have"
                }
            );
        }
        text
    }
}

impl crate::Editor {
    /// `UvOp::SelectErrors` (SEU-08): adds the failing polygons of every
    /// selected mesh to the polygon selection, one undo step. Each mesh is
    /// checked by itself.
    pub(crate) fn uv_select_errors(&mut self, tests: &ErrorTests, label: &str) -> Result<()> {
        if !tests.any() {
            return Err(format!("{label}: tick at least one check"));
        }
        // A Static Mesh's polygons can't be selected (HS-13).
        let meshes: Vec<u64> = self
            .scene
            .selected_meshes()
            .into_iter()
            .filter(|&id| self.scene.item(id).is_some_and(|i| !i.is_static_mesh()))
            .collect();
        if meshes.is_empty() {
            return Err(format!("Select a mesh for {label}"));
        }
        let map = match &tests.map {
            Some(name) => name.clone(),
            None => meshes
                .iter()
                .find_map(|&id| current_map(&self.scene.item(id)?.mesh))
                .ok_or_else(|| format!("{label}: the mesh has no UV map yet"))?,
        };
        let mut selection = self.scene.selection.clone();
        let mut found = Found::default();
        for &id in &meshes {
            let item = self.scene.item(id).ok_or("Missing mesh")?;
            let Some(rows) = item.mesh.uv_maps.get(&map) else {
                found.without_map += 1;
                continue;
            };
            let mut faces = error_faces(&item.mesh, rows, tests);
            if let Some(p) = crate::Protection::of(&item.mesh, &item.elements) {
                let all = faces.len();
                faces.retain(|&f| !p.face_blocked(f));
                found.protected += all - faces.len();
            }
            found.selected += faces.len();
            add_faces(&mut selection, id, faces, item.mesh.faces.len());
        }
        if found.without_map == meshes.len() {
            return Err(format!(
                "{label}: no selected mesh has a UV map called {map}"
            ));
        }
        self.command_note = Some(found.message(&map));
        if found.selected == 0 {
            return Ok(());
        }
        selection.mode = Mode::Polygon;
        selection.tag = None;
        if selection != self.scene.selection {
            let before = self.scene.clone();
            self.scene.selection = selection;
            self.record(label.into(), before);
        }
        Ok(())
    }
}

/// Adds `faces` to mesh `id`'s selected polygons, after those already there.
fn add_faces(selection: &mut crate::Selection, id: u64, faces: Vec<u32>, count: usize) {
    let mut components = selection.take_components(id);
    let mut on = vec![false; count];
    for &f in components.faces.iter() {
        on[f as usize] = true;
    }
    components
        .faces
        .extend(faces.into_iter().filter(|&f| !on[f as usize]));
    selection.put_components(id, components);
}

#[cfg(test)]
mod tests;
