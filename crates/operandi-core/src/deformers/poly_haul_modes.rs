//! Poly Haul's modes (spec `poly-haul-modes-2026-11-06`; by hand
//! 2026-12-22, MOUSE-RESULTS PH and PH2). Each acts on the element under the
//! pointer when the drag starts, whatever is selected (`poly_haul_pick.rs`).
//! With no target (a typed value, or a drag that starts off the mesh),
//! Offset, Extrude and Scale act on the selected polygons as below.
//!
//! * Offset: the selection moves along its normal (C1, `poly_haul_geometry`).
//! * Extrude: the same move with new side walls (C2).
//! * Bevel: the edge under the pointer is chamfered by Inset (C3).
//! * Scale: each selected polygon scales in its own plane about its centre
//!   (C4).
//! * Split: the quad under the pointer is cut across, parallel to the
//!   picked edge's neighbours, at Position along the picked edge (C5).
//! * Remove: the clicked polygon goes; its points stay while used (C7).
//! * Tear: the picked corner of the picked polygon gets its own point,
//!   moved by the drag (C8).
//! * Slide: the picked point slides along the incident edge best matching
//!   the drag, held exactly to it (decided sane rule for Q-PH-06).
//!
//! Add Loop is open (Q-PH-05) and not built.
use crate::{ExtrudeMode, ExtrudeUvs, Mesh, Result, Symmetry};
use glam::DVec3;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PolyHaulMode {
    #[default]
    Offset,
    Extrude,
    Bevel,
    Scale,
    Split,
    Remove,
    Tear,
    Slide,
}

impl PolyHaulMode {
    pub const ALL: [Self; 8] = [
        Self::Offset,
        Self::Extrude,
        Self::Bevel,
        Self::Scale,
        Self::Split,
        Self::Remove,
        Self::Tear,
        Self::Slide,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Offset => "Offset",
            Self::Extrude => "Extrude",
            Self::Bevel => "Bevel",
            Self::Scale => "Scale",
            Self::Split => "Split",
            Self::Remove => "Remove",
            Self::Tear => "Tear",
            Self::Slide => "Slide",
        }
    }
    /// Whether the mode acts on the selection when nothing was picked.
    pub fn uses_selection(self) -> bool {
        matches!(self, Self::Offset | Self::Extrude | Self::Scale)
    }
}

/// The element under the pointer when the drag started.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum HaulTarget {
    #[default]
    None,
    /// An edge, `a`→`b` as picked. Tear loosens the polygon that runs
    /// `a`→`b` (a neighbour runs the other way).
    Edge(u32, u32),
    /// A point, with the polygon it was picked on.
    Point {
        point: u32,
        polygon: u32,
    },
    Polygon(u32),
}

/// The drag's amounts; each mode reads its own.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HaulAmount {
    /// Offset and Extrude distance along the normal.
    pub offset: f64,
    /// Bevel inset.
    pub inset: f64,
    /// Scale factor in the polygon's plane.
    pub scale: f64,
    /// Split position along the picked edge, 0..1 from its first point.
    pub position: f64,
    /// Tear and Slide movement, in the mesh's space.
    pub vector: DVec3,
}

impl Default for HaulAmount {
    /// Settings after Reset (PH-D0): Offset 0, Scale 100 %, Position 50 %.
    fn default() -> Self {
        Self {
            offset: 0.,
            inset: 0.,
            scale: 1.,
            position: 0.5,
            vector: DVec3::ZERO,
        }
    }
}

/// The result and the polygon selection afterwards (`None`: unchanged).
pub struct HaulOutcome {
    pub mesh: Mesh,
    pub faces: Option<Vec<u32>>,
    /// Points to select, with the sides of the polygons they make (`None`:
    /// unchanged).
    pub points: Option<Vec<u32>>,
}

pub(crate) fn keep(mesh: Mesh) -> HaulOutcome {
    HaulOutcome {
        mesh,
        faces: None,
        points: None,
    }
}

/// One Poly Haul result from `source`. Pure.
pub fn poly_haul_mode_geometry(
    source: &Mesh,
    selected: &[u32],
    mode: PolyHaulMode,
    target: HaulTarget,
    amount: HaulAmount,
) -> Result<HaulOutcome> {
    source.validate()?;
    if let Some(result) =
        crate::deformers::poly_haul_pick::picked_geometry(source, selected, mode, target, amount)
    {
        return result;
    }
    let need_target = || "Poly Haul: start the drag on an element for this mode".to_string();
    match mode {
        PolyHaulMode::Offset => {
            crate::poly_haul_geometry(source, selected, amount.offset).map(keep)
        }
        PolyHaulMode::Extrude => {
            if selected.is_empty() {
                return Err("Poly Haul requires selected polygons".into());
            }
            if amount.offset == 0. {
                return Ok(keep(source.clone()));
            }
            // Along the selection's summed normal, like Offset.
            let normal: DVec3 = selected
                .iter()
                .map(|&f| source.normal(f as usize))
                .sum::<DVec3>()
                .try_normalize()
                .ok_or("Poly Haul: the selection has no normal")?;
            let r = crate::extrude_geometry(
                source,
                selected,
                normal * amount.offset,
                1,
                ExtrudeMode::Auto,
                ExtrudeUvs::default(),
                None,
                None,
            )?;
            Ok(HaulOutcome {
                mesh: r.mesh,
                faces: Some(r.caps),
                points: None,
            })
        }
        PolyHaulMode::Scale => {
            if selected.is_empty() {
                return Err("Poly Haul requires selected polygons".into());
            }
            if !amount.scale.is_finite() {
                return Err("Poly Haul Scale must be finite".into());
            }
            let mut out = source.clone();
            let mut moved = vec![false; source.vertices.len()];
            for &f in selected {
                let f = f as usize;
                if f >= source.faces.len() || source.is_polyline(f) {
                    return Err("Poly Haul supports surface polygons only".into());
                }
                let centre = source.center(f);
                let normal = source.normal(f).normalize_or_zero();
                for &v in &source.faces[f].vertices {
                    if moved[v as usize] {
                        continue;
                    }
                    moved[v as usize] = true;
                    let d = source.vertices[v as usize] - centre;
                    let along = normal * d.dot(normal);
                    out.vertices[v as usize] = centre + along + (d - along) * amount.scale;
                }
            }
            out.validate()?;
            Ok(keep(out))
        }
        PolyHaulMode::Bevel => {
            let HaulTarget::Edge(a, b) = target else {
                return Err(need_target());
            };
            let (mesh, _) =
                crate::edge_bevel_geometry(source, &[(a, b)], amount.inset, 1, 100., true)?;
            Ok(keep(mesh))
        }
        PolyHaulMode::Split => split(source, target, amount.position),
        // Every target it takes is a picked one.
        PolyHaulMode::Remove => Err(need_target()),
        PolyHaulMode::Tear => {
            let HaulTarget::Point { point, polygon } = target else {
                return Err(need_target());
            };
            let (mesh, _) =
                crate::vertex_tear_geometry(source, &[point], &[polygon], amount.vector)?;
            Ok(keep(mesh))
        }
        PolyHaulMode::Slide => {
            let point = match target {
                HaulTarget::Point { point, .. } => point,
                _ => return Err(need_target()),
            };
            let p = *source
                .vertices
                .get(point as usize)
                .ok_or("Poly Haul: that point no longer exists")?;
            // The incident edge best matching the drag; the point moves
            // along it only (Q-PH-06), never past its far end.
            let best = source
                .edges()
                .into_iter()
                .filter_map(|(a, b)| match point {
                    _ if a == point => Some(b),
                    _ if b == point => Some(a),
                    _ => None,
                })
                .map(|other| source.vertices[other as usize] - p)
                .max_by(|x, y| {
                    let score = |d: &DVec3| d.normalize_or_zero().dot(amount.vector);
                    score(x).total_cmp(&score(y))
                })
                .ok_or("Poly Haul: that point has no edges to slide along")?;
            let along = best.normalize_or_zero();
            let distance = along.dot(amount.vector).clamp(0., best.length());
            let mut out = source.clone();
            out.vertices[point as usize] = p + along * distance;
            for f in 0..out.faces.len() {
                if !out.is_polyline(f) && out.normal(f) == DVec3::ZERO {
                    out.attributes.degenerate_faces.insert(f as u32);
                }
            }
            out.validate()?;
            Ok(keep(out))
        }
    }
}

/// Split: cut the quad holding the picked edge `a`→`b` across it, from
/// `position` along `a`→`b` to the same share along the opposite edge. On a
/// polygon, see [`split_picked_polygon`].
fn split(source: &Mesh, target: HaulTarget, position: f64) -> Result<HaulOutcome> {
    let (a, b) = match target {
        HaulTarget::Edge(a, b) => (a, b),
        HaulTarget::Polygon(f) => {
            return split_picked_polygon(source, f, position, Symmetry::OFF);
        }
        _ => return Err("Poly Haul: start the drag on an edge or polygon to split".into()),
    };
    // The quad that has a→b (either winding).
    let (face, ia) = source
        .faces
        .iter()
        .enumerate()
        .filter(|(f, face)| !source.is_polyline(*f) && face.vertices.len() == 4)
        .find_map(|(f, face)| {
            let n = face.vertices.len();
            (0..n)
                .find(|&i| {
                    let (x, y) = (face.vertices[i], face.vertices[(i + 1) % n]);
                    (x, y) == (a, b) || (x, y) == (b, a)
                })
                .map(|i| (f, i))
        })
        .ok_or("Poly Haul Split needs an edge of a quad")?;
    let ring = &source.faces[face].vertices;
    let corner = |k: usize| ring[(ia + k) % 4];
    // Opposite edge, walked the same way as the picked one.
    let sides = if ring[ia] == a {
        [(corner(0), corner(1)), (corner(3), corner(2))]
    } else {
        [(corner(1), corner(0)), (corner(2), corner(3))]
    };
    cut_across(source, face, sides, position).map(cut_outcome)
}

/// Split's result: the selection is cleared.
fn cut_outcome(mesh: Mesh) -> HaulOutcome {
    HaulOutcome {
        mesh,
        faces: Some(Vec::new()),
        points: None,
    }
}

/// Split started on quad `f` (#1932, measured by hand 2026-12-22,
/// MOUSE-RESULTS PH4 and PH5). The corner order decides the cut: it joins
/// the first and third sides, `position` of the way from the second side to
/// the fourth. With `symmetry` the mirror polygon gets the mirrored cut,
/// whatever its own corner order.
pub(crate) fn split_picked_polygon(
    source: &Mesh,
    f: u32,
    position: f64,
    symmetry: Symmetry,
) -> Result<HaulOutcome> {
    let face = source
        .faces
        .get(f as usize)
        .ok_or("Poly Haul: that polygon no longer exists")?;
    let &[a, b, c, d] = face.vertices.as_slice() else {
        return Err("Poly Haul Split needs a four-sided polygon".into());
    };
    if source.is_polyline(f as usize) {
        return Err("Poly Haul supports surface polygons only".into());
    }
    let sides = [(b, a), (c, d)];
    let mut mesh = cut_across(source, f as usize, sides, position)?;
    if let Some((partner, twins)) = crate::symmetry_sides::mirrored_quad(source, f, symmetry) {
        let [a, b, c, d] = twins;
        // The first cut kept the numbers of the points and polygons.
        mesh = cut_across(&mesh, partner as usize, [(b, a), (c, d)], position)?;
    }
    Ok(cut_outcome(mesh))
}

/// Cut polygon `face` between two of its sides, `position` along each. A side
/// a cut on the other side of it already went through takes that point.
fn cut_across(source: &Mesh, face: usize, sides: [(u32, u32); 2], position: f64) -> Result<Mesh> {
    if !(position > 0. && position < 1.) {
        // At an end the cut would run along an existing edge: nothing.
        return Ok(source.clone());
    }
    let mut mesh = source.clone();
    let mut ends = [0; 2];
    for ((a, b), end) in sides.into_iter().zip(&mut ends) {
        *end = match point_between(&mesh.faces[face].vertices, a, b) {
            Some(point) => point,
            None => {
                let (next, point) = crate::add_point(&mesh, a, b, position)?;
                mesh = next;
                point
            }
        };
    }
    let place = |v: u32| {
        let ring = &mesh.faces[face].vertices;
        ring.iter().position(|&w| w == v)
    };
    let [p, q] = ends.map(place);
    let (p, q) = p.zip(q).ok_or("Split lost its cut point")?;
    crate::polygon_split::cut_face(&mesh, face, p, q)
}

/// The one point of `ring` between `a` and `b`, if they have one.
fn point_between(ring: &[u32], a: u32, b: u32) -> Option<u32> {
    let n = ring.len();
    (0..n).find_map(|i| {
        let (before, after) = (ring[(i + n - 1) % n], ring[(i + 1) % n]);
        ((before, after) == (a, b) || (before, after) == (b, a)).then_some(ring[i])
    })
}
