//! Telling UV islands apart (Greg, 2026-12-17; Jason picked "both"): every
//! island's open outline is drawn a little wider than the inside wire (the
//! split sides between islands already are, as the seam layer), and the
//! optional Islands tint gives each island its own soft fill.
use super::UvGeometry;
use eframe::egui::{self, Color32};

/// The island outline's width in points: a step above the 1-point wire,
/// the same as the seam layer, so it reads without shouting (Jason: "not
/// super heavy ... but bolder than the rest of the UVs").
pub(super) const BORDER_WIDTH: f32 = 1.5;
/// The tint's opacity, out of 255: soft enough to keep the wire readable.
const TINT_ALPHA: f32 = 56.;
/// The golden-ratio turn between neighbouring islands' hues, so islands
/// next to each other in the list never share a colour.
const HUE_STEP: f32 = 0.618_034;

/// A polygon side: its edge (low point, high point), its polygon, and its
/// UVs' bits in the edge's low-to-high direction.
type Side = ((u32, u32), usize, [[u64; 2]; 2]);

/// Each polygon's island, in `geometry.polygons` order: polygons that share
/// an edge with the same UVs on both sides are one island.
pub(super) fn island_of_polygons(geometry: &UvGeometry) -> Vec<usize> {
    let polygons = &geometry.polygons;
    let mut sides: Vec<Side> = Vec::new();
    for (k, (_, points, uv)) in polygons.iter().enumerate() {
        let n = points.len();
        for i in 0..n {
            let j = (i + 1) % n;
            let key = |p: glam::DVec2| p.to_array().map(f64::to_bits);
            let (a, b) = (points[i], points[j]);
            sides.push(if a < b {
                ((a, b), k, [key(uv[i]), key(uv[j])])
            } else {
                ((b, a), k, [key(uv[j]), key(uv[i])])
            });
        }
    }
    sides.sort_unstable_by_key(|s| s.0);
    let mut parent: Vec<usize> = (0..polygons.len()).collect();
    fn root(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    for uses in sides.chunk_by(|x, y| x.0 == y.0) {
        for u in &uses[1..] {
            if u.2 == uses[0].2 {
                let (a, b) = (root(&mut parent, uses[0].1), root(&mut parent, u.1));
                parent[a.max(b)] = a.min(b);
            }
        }
    }
    // Number islands in order of their first polygon.
    let mut number = vec![usize::MAX; polygons.len()];
    let mut next = 0;
    (0..polygons.len())
        .map(|k| {
            let r = root(&mut parent, k);
            if number[r] == usize::MAX {
                number[r] = next;
                next += 1;
            }
            number[r]
        })
        .collect()
}

/// Island `n`'s soft fill colour.
pub(super) fn island_tint(n: usize) -> Color32 {
    let hue = (n as f32 * HUE_STEP).fract();
    let rgb = egui::ecolor::Hsva::new(hue, 0.55, 0.9, 1.).to_srgb();
    Color32::from_rgba_unmultiplied(rgb[0], rgb[1], rgb[2], TINT_ALPHA as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec2;

    fn quad(points: [u32; 4], at: DVec2) -> (u32, Vec<u32>, Vec<DVec2>) {
        let uv = [(0., 0.), (1., 0.), (1., 1.), (0., 1.)]
            .map(|(x, y)| at + DVec2::new(x, y))
            .to_vec();
        (0, points.to_vec(), uv)
    }

    #[test]
    fn polygons_join_only_across_edges_with_matching_uvs() {
        // Two quads sharing edge 1-2 with the same UVs, and a third sharing
        // edge 4-5 with the second but torn off elsewhere in UV.
        let mut g = super::super::uv_geometry(&operandi_core::Mesh::default(), "Texture", vec![]);
        g.polygons = vec![
            quad([0, 1, 2, 3], DVec2::ZERO),
            (
                0,
                vec![1, 4, 5, 2],
                vec![
                    DVec2::new(1., 0.),
                    DVec2::new(2., 0.),
                    DVec2::new(2., 1.),
                    DVec2::new(1., 1.),
                ],
            ),
            quad([4, 6, 7, 5], DVec2::new(5., 5.)),
        ];
        assert_eq!(island_of_polygons(&g), vec![0, 0, 1]);
        assert_ne!(island_tint(0), island_tint(1));
    }
}
