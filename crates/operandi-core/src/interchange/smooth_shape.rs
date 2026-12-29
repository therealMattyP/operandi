//! Smoothed meshes in formats that hold plain polygons only (OBJ, STL, PLY,
//! glTF, FBX, Alembic, 3MF, GEO, SVG): write the smooth shape, or the rough
//! cage with a note that says so. LXO, LWO, LWS and USD keep smoothing, and
//! STEP and IGES have exact patches (`cad.rs`), so they never come here.
//!
//! Measured in the reference (2026-12-24): STL holds the smooth shape at the
//! render level, the others the cage. It writes no 3MF; ours follows STL,
//! as both are for 3D printing.
use super::{ExportFormat, ExportReport};
use crate::subdivision::{SubdivisionSettings, freeze, is_smooth_polygon};
use crate::{Item, Mesh, Result, Scene};
use glam::DVec3;
use std::borrow::Cow;

/// Whether an export would write a rough cage for `item`.
fn has_cage(item: &Item) -> bool {
    item.visible
        && item.is_mesh()
        && (0..item.mesh.faces.len()).any(|f| is_smooth_polygon(&item.mesh, f))
}

/// Whether `format` gets the smooth shape when nothing says otherwise.
fn smooth_by_default(format: ExportFormat) -> bool {
    matches!(
        format,
        ExportFormat::StlBinary | ExportFormat::StlAscii | ExportFormat::ThreeMf
    )
}

/// `scene` ready for a plain-polygon format, and what to tell the user.
/// `smooth` overrules the format's default. Smooth, smoothed meshes are swapped for their surface at the
/// render level, as the CAD formats write Catmull-Clark meshes.
pub(super) fn prepare(
    scene: &Scene,
    format: ExportFormat,
    smooth: Option<bool>,
) -> Result<(Cow<'_, Scene>, Option<String>)> {
    let ids: Vec<u64> = (scene.items.iter().filter(|i| has_cage(i)))
        .map(|i| i.id)
        .collect();
    if ids.is_empty() {
        return Ok((Cow::Borrowed(scene), None));
    }
    if !smooth.unwrap_or_else(|| smooth_by_default(format)) {
        let note = format!(
            "{} smoothed mesh(es) written as their rough, unsmoothed shape; turn on \
             Preferences > File I/O > Smooth Shape (smooth:true in a script) to write what you see",
            ids.len()
        );
        return Ok((Cow::Borrowed(scene), Some(note)));
    }
    let mut copy = scene.clone();
    for &id in &ids {
        let item = copy.item_mut(id).ok_or("Missing item")?;
        let settings = item.subdivision.clone().unwrap_or_default();
        let mesh = smooth_mesh(&item.mesh, &settings).map_err(|e| format!("{}: {e}", item.name))?;
        item.mesh = mesh.into();
    }
    Ok((Cow::Owned(copy), None))
}

/// Add `note` to an export's report.
pub(super) fn noted(mut report: ExportReport, note: Option<String>) -> ExportReport {
    report.notes.extend(note);
    report
}

/// `mesh` frozen at its render level, with its morph maps.
fn smooth_mesh(mesh: &Mesh, settings: &SubdivisionSettings) -> Result<Mesh> {
    let mut settings = settings.clone();
    settings.subdivision_level = settings.subdivision_render_level;
    settings.catmull_clark_level = settings.catmull_clark_render_level;
    let mut out = freeze(mesh, &settings)?;
    // Freeze drops morphs. The surface has the same polygons whatever shape
    // the cage is in, so each morph is the difference between two surfaces.
    let maps = &mesh.attributes;
    for (name, values) in &maps.relative_morphs {
        let absolute = maps.absolute_morphs.contains(name);
        let mut posed = mesh.clone();
        for (&v, &value) in values {
            let Some(p) = posed.vertices.get_mut(v as usize) else {
                continue;
            };
            *p = if absolute { value } else { *p + value };
        }
        let shape = freeze(&posed, &settings)?;
        let moved = (shape.vertices.iter().zip(&out.vertices).enumerate())
            .filter(|(_, (to, from))| absolute || **to != **from)
            .map(|(v, (&to, &from))| (v as u32, if absolute { to } else { to - from }))
            .collect::<std::collections::BTreeMap<u32, DVec3>>();
        out.attributes.relative_morphs.insert(name.clone(), moved);
        if absolute {
            out.attributes.absolute_morphs.insert(name.clone());
        }
    }
    Ok(out)
}
