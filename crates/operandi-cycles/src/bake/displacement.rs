//! A bake's displacement map (bake items spec v2, section 12): how far the
//! source surface lies from the target. 0.5 is the target's own surface, 1
//! the reach above it and 0 the reach below. The points say it all, so
//! nothing is rendered, except for sources with Displacement layers: those
//! bake their layers' value (TBE-10).
use super::points::{Placed, Point, bake_points, target_meshes, target_points};
use super::{BakeMeshes, BakeSetup, Baked, empty_image};
use crate::{RenderControl, Settings};
use operandi_core::Result;

/// Bakes the displacement map of `setup`, which looks at sources by its
/// distance, at `settings`' size. The picture is grey; pixels without a
/// source in reach are not covered.
pub fn displacement(
    meshes: &BakeMeshes,
    setup: &BakeSetup,
    settings: &Settings,
    control: &RenderControl,
) -> Result<Baked> {
    let sources = setup.sources.as_ref();
    let reach = sources.map_or(0.0, |s| s.distance as f32);
    if reach <= 0.0 {
        return Err("A displacement bake needs a distance".into());
    }
    let (width, height) = (settings.width, settings.height);
    let targets = target_meshes(meshes, setup);
    let on_target: Vec<Placed> = targets.iter().map(Placed::new).collect();
    let on_source: Vec<Placed> = meshes.rendered.iter().map(Placed::new).collect();
    let from = target_points(meshes, setup, width, height);
    let to = bake_points(meshes, setup, width, height);
    if control.cancelled() {
        return Err("Cancelled".into());
    }
    let mut image = empty_image(settings);
    let pixels = image.rgba.as_chunks_mut::<4>().0.iter_mut();
    for (pixel, points) in pixels.zip(from.iter().zip(&to)) {
        let (Some(target), Some(source)) = points else {
            continue;
        };
        let (t, s) = (target.mesh as usize, source.mesh as usize);
        let Some(normal) = on_target[t].normal(&targets[t], *target) else {
            continue;
        };
        let surface = on_target[t].at(&targets[t], *target);
        let above = on_source[s].at(&meshes.rendered[s], *source) - surface;
        let value = 0.5 + above.dot(normal) / (2.0 * reach);
        *pixel = [value, value, value, 1.0];
    }
    let covered = to.iter().map(Option::is_some).collect();
    Ok(Baked { image, covered })
}

/// The pixels of a `width` x `height` bake that show a surface with
/// Displacement layers of its own; empty when none does.
pub fn with_own_layers(
    meshes: &BakeMeshes,
    setup: &BakeSetup,
    width: u32,
    height: u32,
) -> Vec<bool> {
    let own: Vec<bool> = (meshes.rendered.iter())
        .map(|m| m.shader.as_ref().is_some_and(|s| s.displacement >= 0))
        .collect();
    if !own.contains(&true) {
        return Vec::new();
    }
    let points = bake_points(meshes, setup, width, height);
    let shows_own = |p: &Option<_>| p.as_ref().is_some_and(|p: &Point| own[p.mesh as usize]);
    points.iter().map(shows_own).collect()
}

#[cfg(test)]
#[path = "displacement_tests.rs"]
mod tests;
