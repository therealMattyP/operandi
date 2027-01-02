//! Viewport level of detail for an Instancer's copies (Replicators 2.0,
//! RP2-Q11, provisional): copies far from the view (or all of them) draw
//! as a lighter proxy mesh, a bounding box or a point marker, so a field of
//! heavy copies stays quick to navigate. Only the viewport changes:
//! renders, exports and Freeze use the full copies.
use crate::{Result, Scene};
use glam::DVec3;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// How copies past the distance draw in the viewport.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LodStyle {
    /// The copies' own meshes.
    #[default]
    Full,
    /// The Proxy item's mesh, placed like the copy.
    Proxy,
    /// A wire box around the copy.
    BoundingBox,
    /// A small marker at the copy's centre.
    Point,
}

impl LodStyle {
    pub const ALL: [LodStyle; 4] = [
        LodStyle::Full,
        LodStyle::Proxy,
        LodStyle::BoundingBox,
        LodStyle::Point,
    ];
    pub fn label(self) -> &'static str {
        match self {
            LodStyle::Full => "Full",
            LodStyle::Proxy => "Proxy",
            LodStyle::BoundingBox => "Bounding Box",
            LodStyle::Point => "Point",
        }
    }
}

/// An Instancer's viewport level of detail.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct InstanceLod {
    pub style: LodStyle,
    /// Metres from the view's eye: copies nearer than this draw in full;
    /// 0 gives every copy `style`.
    pub distance: f64,
    /// The mesh item drawn for Proxy (0: none, copies draw in full).
    #[serde(skip_serializing_if = "is_zero")]
    pub proxy: u64,
}

fn is_zero(v: &u64) -> bool {
    *v == 0
}

impl InstanceLod {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn validate(&self) -> Result<()> {
        if !self.distance.is_finite() || self.distance < 0. {
            return Err("The detail distance is 0 or more metres".into());
        }
        Ok(())
    }
}

/// `scene` (an evaluated scene) with copies drawn at their Instancer's
/// level of detail as seen from `eye`, and the copies the view should draw
/// as wire boxes (Bounding Box and Point); `None` when nothing changes.
pub fn viewport_lod(scene: &Scene, eye: DVec3) -> Option<(Scene, BTreeSet<u64>)> {
    let lods: BTreeMap<u64, &InstanceLod> = scene
        .items
        .iter()
        .filter_map(|i| {
            let lod = &i.replicator.as_deref()?.lod;
            (lod.style != LodStyle::Full).then_some((i.id, lod))
        })
        .collect();
    if lods.is_empty() {
        return None;
    }
    let mut changes: Vec<(usize, LodStyle, u64)> = Vec::new();
    for (n, item) in scene.items.iter().enumerate() {
        let Some(lod) = super::replicator::copy_replicator(item.id).and_then(|r| lods.get(&r))
        else {
            continue;
        };
        if !item.is_mesh() {
            continue;
        }
        if lod.distance > 0. {
            let Ok(world) = scene.world_matrix(item.id) else {
                continue;
            };
            let centre = item
                .mesh
                .bounds()
                .map_or(DVec3::ZERO, |(lo, hi)| (lo + hi) / 2.);
            if world.transform_point3(centre).distance(eye) < lod.distance {
                continue;
            }
        }
        if lod.style == LodStyle::Proxy
            && !scene
                .item(lod.proxy)
                .is_some_and(|p| p.is_mesh() && p.replicator.is_none())
        {
            continue;
        }
        changes.push((n, lod.style, lod.proxy));
    }
    if changes.is_empty() {
        return None;
    }
    let mut out = scene.clone();
    let mut boxes = BTreeSet::new();
    for (n, style, proxy) in changes {
        let proxy = (style == LodStyle::Proxy)
            .then(|| {
                scene.item(proxy).map(|p| {
                    (
                        p.mesh.clone(),
                        p.subdivision.clone(),
                        scene.curve_rows(p).cloned().map(Box::new),
                    )
                })
            })
            .flatten();
        let item = &mut out.items[n];
        match style {
            LodStyle::Full => {}
            LodStyle::Proxy => {
                if let Some((mesh, subdivision, curves)) = proxy {
                    item.mesh = mesh;
                    item.subdivision = subdivision;
                    item.common.curves = curves;
                    item.instance_of = None;
                }
            }
            LodStyle::BoundingBox => {
                item.mesh = super::replicator::box_lines(item.mesh.shared());
                item.subdivision = None;
                item.instance_of = None;
                item.common.curves = None;
                boxes.insert(item.id);
            }
            LodStyle::Point => {
                item.mesh = point_lines(item.mesh.shared());
                item.subdivision = None;
                item.instance_of = None;
                item.common.curves = None;
                boxes.insert(item.id);
            }
        }
    }
    Some((out, boxes))
}

/// A small wire cube at `mesh`'s centre (2% of its size, cached per mesh).
fn point_lines(mesh: &crate::Shared<crate::Mesh>) -> crate::MeshSlot {
    // Scale with the prototype, with a visible marker for degenerate bounds.
    const MARKER_HALF_SIZE_FRACTION: f64 = 0.01;
    const MIN_MARKER_HALF_SIZE: f64 = 1e-3;
    let slot = mesh.derived(|m| {
        let (lo, hi) = m
            .vertices
            .iter()
            .fold(None, |b: Option<(DVec3, DVec3)>, p| {
                Some(b.map_or((*p, *p), |(lo, hi)| (lo.min(*p), hi.max(*p))))
            })
            .unwrap_or((DVec3::ZERO, DVec3::ZERO));
        let centre = (lo + hi) / 2.;
        let half = ((hi - lo).length() * MARKER_HALF_SIZE_FRACTION).max(MIN_MARKER_HALF_SIZE);
        let marker = crate::Mesh {
            vertices: vec![centre - DVec3::splat(half), centre + DVec3::splat(half)],
            ..Default::default()
        };
        PointLines(crate::MeshSlot::from(super::replicator::box_mesh(&marker)))
    });
    slot.0.clone()
}
struct PointLines(crate::MeshSlot);
