//! Ray marched surfaces in item drawings (`{"kind": "sdf", …}`).
//!
//! A surface's numbers come as the reply's bulk data (`params_packet`:
//! the first byte and the count of little-endian floats), so a drag step
//! sends no JSON numbers. Its shader text may be left out under an id this
//! host still holds for the kit: the ids held are in the callback's
//! `shaders` argument, and an id is held while a kept answer uses it.
//!
//! After a graphics driver reset, the kits whose surfaces were showing are
//! written to `kit-surfaces-off.json`; the restarted copy draws their
//! items' boxes with a message until the user turns them on again
//! (`operandi.kit.surfaces`). A shader that took the driver down is not
//! run again without the user's say.

use super::{Drawing, Surface};
use crate::graphics::kit_raymarch_gpu;
use glam::DVec3;
use operandi_kit_api::interaction::{DrawPrimitive, Primitive};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

/// Each kit's shader texts by id.
pub(crate) type Shaders = BTreeMap<String, BTreeMap<String, Arc<str>>>;

/// Fill each surface's numbers from `bulk` and its left-out text from the
/// shaders `held`, ready for `kit_draw_check::check`. A missing text
/// stays missing for the check to refuse.
pub(crate) fn resolve(
    list: &mut [DrawPrimitive],
    bulk: &[u8],
    held: Option<&BTreeMap<String, Arc<str>>>,
) -> Result<(), String> {
    for draw in list {
        let Primitive::Sdf {
            shader_id,
            shader,
            params,
            params_packet,
            ..
        } = &mut draw.primitive
        else {
            continue;
        };
        if let Some([start, count]) = params_packet.take() {
            *params = floats(bulk, start, count)?;
        }
        if shader.is_none()
            && let Some(text) = held.and_then(|held| held.get(shader_id.as_str()))
        {
            *shader = Some(text.to_string());
        }
    }
    Ok(())
}

/// `count` little-endian floats from `bulk`, starting at byte `start`.
fn floats(bulk: &[u8], start: u64, count: u64) -> Result<Vec<f32>, String> {
    let outside = || "a surface's params_packet is outside the reply's bulk data".to_owned();
    let start = usize::try_from(start).map_err(|_| outside())?;
    let bytes = usize::try_from(count)
        .ok()
        .and_then(|count| count.checked_mul(size_of::<f32>()))
        .ok_or_else(outside)?;
    let end = start.checked_add(bytes).ok_or_else(outside)?;
    let slice = bulk.get(start..end).ok_or_else(outside)?;
    Ok(slice
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
        .collect())
}

/// Move the checked surfaces' text and numbers out of `list` (which keeps
/// their place), sharing text the kit already holds under the same id.
/// A new text is compiled with naga first: one that fails refuses the
/// drawing with naga's message.
pub(crate) fn take(
    list: &mut [DrawPrimitive],
    held: &mut BTreeMap<String, Arc<str>>,
) -> Result<Vec<Surface>, String> {
    let mut out = Vec::new();
    for draw in list {
        let Primitive::Sdf {
            shader_id,
            shader,
            params,
            bounds,
            ..
        } = &mut draw.primitive
        else {
            continue;
        };
        let text = shader.take().unwrap_or_default();
        let shared = match held.get(shader_id.as_str()) {
            Some(kept) if **kept == *text => kept.clone(),
            _ => {
                if let Some(problem) = kit_raymarch_gpu::shader_problem(&text) {
                    return Err(format!(
                        "its surface shader {shader_id} doesn't compile: {problem}"
                    ));
                }
                let fresh: Arc<str> = text.into();
                held.insert(shader_id.clone(), fresh.clone());
                fresh
            }
        };
        out.push(Surface {
            shader_id: shader_id.clone(),
            key: kit_raymarch_gpu::shader_key(&shared),
            shader: shared,
            params: Arc::new(std::mem::take(params)),
            bounds: bounds.map(DVec3::from_array),
        });
    }
    Ok(out)
}

/// Keep only the shader ids some kept answer uses.
pub(crate) fn prune<'a>(shaders: &mut Shaders, kept: impl Iterator<Item = (&'a str, &'a Drawing)>) {
    let mut used: BTreeSet<(&str, &str)> = BTreeSet::new();
    for (kit, drawing) in kept {
        for surface in &drawing.surfaces {
            used.insert((kit, surface.shader_id.as_str()));
        }
    }
    for (kit, ids) in shaders.iter_mut() {
        ids.retain(|id, _| used.contains(&(kit.as_str(), id.as_str())));
    }
    shaders.retain(|_, ids| !ids.is_empty());
}

/// Whether `list` has a ray marched surface.
pub(crate) fn has_surface(list: &[DrawPrimitive]) -> bool {
    list.iter()
        .any(|draw| matches!(draw.primitive, Primitive::Sdf { .. }))
}

/// Why a kit kept off after a reset draws boxes.
pub(crate) fn off_reason(kit: &str) -> String {
    format!(
        "its ray marched surfaces are off since a graphics driver reset; turn them on again with \
         operandi.kit.surfaces id:{kit} on:true"
    )
}

/// The kits kept off, from `path` (none when it is missing or unreadable).
pub(crate) fn read_off(path: &Path) -> BTreeSet<String> {
    std::fs::read(path)
        .ok()
        .filter(|bytes| bytes.len() <= OFF_FILE_MAX_BYTES)
        .and_then(|bytes| serde_json::from_slice::<BTreeSet<String>>(&bytes).ok())
        .unwrap_or_default()
}

/// Write the kits kept off to `path`; an empty set removes the file.
pub(crate) fn write_off(path: &Path, kits: &BTreeSet<String>) -> std::io::Result<()> {
    if kits.is_empty() {
        return match std::fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    let text = serde_json::to_vec(kits).map_err(std::io::Error::other)?;
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::write(path, text)
}

/// Bigger files are not read: a few hundred kit ids.
const OFF_FILE_MAX_BYTES: usize = 64 * 1024;

#[cfg(test)]
mod tests {
    use super::*;
    use operandi_kit_api::interaction::{Depth, Space};

    fn sdf(id: &str, shader: Option<&str>, packet: Option<[u64; 2]>) -> DrawPrimitive {
        DrawPrimitive {
            space: Space::ItemMetres,
            depth: Depth::Tested,
            role: operandi_kit_api::interaction::ThemeRole::Guide,
            handle: None,
            color: None,
            primitive: Primitive::Sdf {
                shader_id: id.into(),
                shader: shader.map(str::to_owned),
                params: Vec::new(),
                params_packet: packet,
                bounds: [[-1.0; 3], [1.0; 3]],
            },
        }
    }

    const SPHERE: &str = "fn kit_map(p: vec3<f32>) -> vec4<f32> { return vec4<f32>(length(p) - 1.0, 1.0, 1.0, 1.0); }\nfn kit_dist(p: vec3<f32>) -> f32 { return kit_map(p).x; }";

    fn params(draw: &DrawPrimitive) -> &[f32] {
        match &draw.primitive {
            Primitive::Sdf { params, .. } => params,
            _ => unreachable!(),
        }
    }

    #[test]
    fn numbers_come_from_the_bulk_data() {
        let bulk: Vec<u8> = [0.0f32, 1.5, -2.0, 4.0, 8.0]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        let mut list = vec![sdf("a", Some("x"), Some([4, 4]))];
        resolve(&mut list, &bulk, None).unwrap();
        assert_eq!(params(&list[0]), [1.5, -2.0, 4.0, 8.0]);
        let mut outside = vec![sdf("a", Some("x"), Some([8, 4]))];
        assert!(resolve(&mut outside, &bulk, None).is_err());
        let mut huge = vec![sdf("a", Some("x"), Some([0, u64::MAX]))];
        assert!(resolve(&mut huge, &bulk, None).is_err());
    }

    #[test]
    fn a_left_out_shader_comes_from_the_held_ones() {
        let mut held = BTreeMap::new();
        let mut first = vec![sdf("tree", Some(SPHERE), None)];
        let surfaces = take(&mut first, &mut held).unwrap();
        assert_eq!(&*surfaces[0].shader, SPHERE);
        let mut again = vec![sdf("tree", None, None), sdf("other", None, None)];
        resolve(&mut again, &[], Some(&held)).unwrap();
        let shared = take(&mut again[..1], &mut held).unwrap();
        assert!(Arc::ptr_eq(&shared[0].shader, &surfaces[0].shader));
        // An id not held stays without text, for the check to refuse.
        assert!(matches!(
            &again[1].primitive,
            Primitive::Sdf { shader: None, .. }
        ));
    }

    #[test]
    fn a_shader_that_does_not_compile_is_refused_and_not_held() {
        let mut held = BTreeMap::new();
        let mut list = vec![sdf(
            "bad",
            Some("fn kit_map(p: vec3<f32>) -> f32 { return 1; }"),
            None,
        )];
        let refused = take(&mut list, &mut held).unwrap_err();
        assert!(refused.contains("bad"), "{refused}");
        assert!(held.is_empty());
    }

    #[test]
    fn the_off_list_survives_a_restart_and_clears() {
        let dir = std::env::temp_dir().join(format!("kit-surfaces-off-{}", std::process::id()));
        let path = dir.join("kit-surfaces-off.json");
        assert!(read_off(&path).is_empty());
        write_off(&path, &BTreeSet::from(["sdf_kit".to_owned()])).unwrap();
        assert_eq!(read_off(&path), BTreeSet::from(["sdf_kit".to_owned()]));
        write_off(&path, &BTreeSet::new()).unwrap();
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(dir);
    }
}
