//! Copies of one mesh (an Instancer's, instances) share the buffers their
//! geometry is in (`Buffer`), so a render holds each mesh once however many
//! copies it shows. This file gives that sharing to the steps that read a
//! whole mesh, so that they read it once as well: the check before a render
//! and the key Cycles shares meshes by.
use crate::RenderMesh;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};

/// Where a mesh's buffers are. While the meshes are borrowed, equal places
/// mean equal contents; different places say nothing.
pub(crate) type Places = [usize; 8];

/// The places of everything `ffi::geometry_key` reads from `m`'s buffers.
pub(crate) fn places(m: &RenderMesh) -> Places {
    [
        m.positions.addr(),
        m.triangles.addr(),
        m.smooth.addr(),
        m.uvs.addr(),
        m.normals.addr(),
        m.attributes.addr(),
        m.curve_keys.addr(),
        m.curve_firsts.addr(),
    ]
}

/// Whether every mesh's triangles and corner values fit together; copies
/// that share their buffers are looked at once.
pub(crate) fn geometry_is_valid(meshes: &[RenderMesh]) -> bool {
    let mut seen = HashSet::new();
    meshes
        .iter()
        .filter(|m| seen.insert(places(m)))
        .all(fits_together)
}

fn fits_together(m: &RenderMesh) -> bool {
    let n = m.positions.len() as u64;
    let corners = m.triangles.len() * 3;
    n <= u64::from(u32::MAX)
        && m.smooth.len() == m.triangles.len()
        && (m.uvs.is_empty() || m.uvs.len() == corners)
        && (m.normals.is_empty() || m.normals.len() == corners)
        && m.triangles.iter().flatten().all(|&v| u64::from(v) < n)
}

/// `ffi::geometry_key` of every mesh, worked out once for copies that share
/// their buffers.
#[cfg(feature = "cycles")]
pub(crate) fn geometry_keys(meshes: &[RenderMesh]) -> Vec<u64> {
    let mut known = HashMap::new();
    meshes
        .iter()
        .map(|m| {
            // The key covers the names of the corner attributes too.
            let names = m.shader.as_ref().map(|s| s.attributes.as_slice());
            *known
                .entry((places(m), names))
                .or_insert_with(|| crate::ffi::geometry_key(m))
        })
        .collect()
}

/// A hash of each mesh's points and triangles, worked out once for copies
/// that share them. It borrows the meshes, so no buffer it knows can go and
/// leave its place to another.
#[derive(Default)]
pub(crate) struct ShapeHashes<'a> {
    known: HashMap<[usize; 2], u64>,
    meshes: std::marker::PhantomData<&'a RenderMesh>,
}

impl<'a> ShapeHashes<'a> {
    pub(crate) fn of(&mut self, m: &'a RenderMesh) -> u64 {
        *self
            .known
            .entry([m.positions.addr(), m.triangles.addr()])
            .or_insert_with(|| {
                let mut h = std::hash::DefaultHasher::new();
                m.triangles.hash(&mut h);
                m.positions.len().hash(&mut h);
                for p in &m.positions {
                    p.map(f32::to_bits).hash(&mut h);
                }
                h.finish()
            })
    }
}

#[cfg(test)]
#[path = "geometry_share_tests.rs"]
mod tests;
