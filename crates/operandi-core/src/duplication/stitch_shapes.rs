//! Operandi's own stitch shapes (Stitch Mesh spec: ship our own simple
//! stitches), made from formulas: a tube of thread that dives into the
//! cloth at both ends. Along Y, +Z up, as a stitch sits (STM-03), with the
//! cloth at Z = 0.
use crate::{Face, Mesh};
use glam::DVec3;
use std::f64::consts::{PI, TAU};

/// A stitch from end to end, metres (about what upholstery uses).
const LENGTH: f64 = 0.008;
/// The thread's radius.
const THREAD: f64 = 0.0006;
/// Rings along a stitch and points round it.
const RINGS: u32 = 16;
const ROUND: u32 = 10;
/// Whole turns the two strands of a Twisted stitch take.
const TWISTS: f64 = 2.;
/// A Flat stitch's thickness as a share of its width.
const FLATNESS: f64 = 0.35;
/// How much of each end curves down into the cloth.
const DIVE: f64 = 0.3;

/// The shapes to pick from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StitchShape {
    /// One round thread.
    #[default]
    Thread,
    /// Two strands wound round each other.
    Twisted,
    /// A wide, flat thread.
    Flat,
}

impl StitchShape {
    pub const ALL: [StitchShape; 3] =
        [StitchShape::Thread, StitchShape::Twisted, StitchShape::Flat];
    pub fn label(self) -> &'static str {
        match self {
            StitchShape::Thread => "Thread Stitch",
            StitchShape::Twisted => "Twisted Stitch",
            StitchShape::Flat => "Flat Stitch",
        }
    }
    /// The word commands take.
    pub fn key(self) -> &'static str {
        match self {
            StitchShape::Thread => "thread",
            StitchShape::Twisted => "twisted",
            StitchShape::Flat => "flat",
        }
    }
    pub fn named(word: &str) -> crate::Result<Self> {
        (Self::ALL.into_iter())
            .find(|s| s.key().eq_ignore_ascii_case(word))
            .ok_or_else(|| format!("shape is thread, twisted or flat (not {word})"))
    }

    pub fn mesh(self) -> Mesh {
        let mut mesh = Mesh::default();
        match self {
            StitchShape::Thread => strand(&mut mesh, THREAD, 1., |_| DVec3::ZERO),
            StitchShape::Flat => strand(&mut mesh, THREAD * 1.6, FLATNESS, |_| DVec3::ZERO),
            StitchShape::Twisted => {
                // Each strand is half as thick and winds round the middle.
                let r = THREAD / 2.;
                for phase in [0., PI] {
                    strand(&mut mesh, r, 1., |t| {
                        let a = phase + t * TWISTS * TAU;
                        DVec3::new(a.cos(), 0., a.sin()) * r
                    });
                }
            }
        }
        mesh
    }
}

/// How high the middle of the thread is at `t` (0 to 1 along it): resting
/// on the cloth, and under it at both ends.
fn height(t: f64, up: f64) -> f64 {
    let end = (t.min(1. - t) / DIVE).min(1.);
    let ease = (end * PI / 2.).sin();
    up * (2. * ease - 1.)
}

/// Adds one closed tube of radius `r` (its height times `squash`) along Y,
/// its middle moved by `wind`.
fn strand(mesh: &mut Mesh, r: f64, squash: f64, wind: impl Fn(f64) -> DVec3) {
    let base = mesh.vertices.len() as u32;
    // Room for the end caps' half-thickness keeps the length exact.
    for ring in 0..=RINGS {
        let t = f64::from(ring) / f64::from(RINGS);
        let center = DVec3::new(0., (t - 0.5) * LENGTH, height(t, r * squash)) + wind(t);
        for k in 0..ROUND {
            let a = TAU * f64::from(k) / f64::from(ROUND);
            mesh.vertices
                .push(center + DVec3::new(a.cos() * r, 0., a.sin() * r * squash));
        }
    }
    let at = |ring: u32, k: u32| base + ring * ROUND + k % ROUND;
    for ring in 0..RINGS {
        for k in 0..ROUND {
            let (a, b) = (ring, ring + 1);
            mesh.faces
                .push(face(vec![at(a, k), at(b, k), at(b, k + 1), at(a, k + 1)]));
        }
    }
    mesh.faces
        .push(face((0..ROUND).map(|k| at(0, k)).collect()));
    mesh.faces
        .push(face((0..ROUND).rev().map(|k| at(RINGS, k)).collect()));
}

fn face(vertices: Vec<u32>) -> Face {
    Face {
        vertices,
        uv: None,
        material: crate::material::DEFAULT_MATERIAL.into(),
        smooth: true,
        part: None,
        material_label: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each shape is a closed, outward-facing solid of the stated length
    /// that starts and ends in the cloth and shows above it between.
    #[test]
    fn shapes_are_closed_and_dive_into_the_cloth() {
        for shape in StitchShape::ALL {
            let mesh = shape.mesh();
            mesh.validate().unwrap();
            let (lo, hi) = crate::MeshSlot::from(mesh.clone()).bounds().unwrap();
            assert!((hi.y - lo.y - LENGTH).abs() < 1e-12, "{shape:?}");
            assert!((hi - lo).max_element() == hi.y - lo.y, "{shape:?}");
            assert!(lo.z < 0. && hi.z > 0., "{shape:?}");
            assert!(mesh.edge_counts().values().all(|n| *n == 2), "{shape:?}");
            let volume: f64 = (0..mesh.faces.len())
                .flat_map(|f| {
                    let corners = &mesh.faces[f].vertices;
                    let at = |c: usize| mesh.vertices[corners[c] as usize];
                    mesh.surface_triangles(f)
                        .unwrap()
                        .into_iter()
                        .map(|[a, b, c]| at(a).dot(at(b).cross(at(c))) / 6.)
                        .collect::<Vec<_>>()
                })
                .sum();
            assert!(volume > 0., "{shape:?} faces outward");
            assert_eq!(StitchShape::named(shape.key()), Ok(shape));
        }
    }
}
