//! What Grow Strands roots its strands on: the surface as it is drawn.
//! Subdivs and Catmull-Clark polygons draw as a smooth surface inside
//! their cage, so roots on the cage would float beside it; plain polygons
//! are their own surface.
//!
//! The levels are the ones the views draw, for renders too, so strands
//! don't move between the viewport and a render.
use crate::meshops::meshop_strand_surface::point_values;
use crate::subdivision::{
    BoundaryRule, SubdivisionSettings, carry_corner_values, display_surface_edges, has_smooth,
};
use crate::{Mesh, Scene};
use glam::DVec4;
use std::borrow::Cow;

/// The surface strands grow from.
pub(crate) struct Ground<'a> {
    pub mesh: Cow<'a, Mesh>,
    /// The polygons of `mesh` strands grow on.
    pub faces: Vec<usize>,
    /// The Density Map's value at each point of `mesh`.
    pub density: Option<Vec<f64>>,
    /// The Length Map's.
    pub length: Option<Vec<f64>>,
}

impl<'a> Ground<'a> {
    /// The drawn surface of `cage` at `settings`, growing on what its
    /// polygons `faces` became. `maps` names the density and length maps.
    pub fn new(
        cage: &'a Mesh,
        faces: Vec<usize>,
        settings: &SubdivisionSettings,
        maps: [&str; 2],
    ) -> Ground<'a> {
        let on_cage = maps.map(|name| point_values(cage, name));
        let drawn = has_smooth(cage)
            .then(|| display_surface_edges(cage, settings).ok())
            .flatten();
        // A surface that can't be made draws as its cage.
        let Some((mesh, sources, _)) = drawn else {
            let [density, length] = on_cage;
            return Ground {
                mesh: Cow::Borrowed(cage),
                faces,
                density,
                length,
            };
        };
        let [density, length] =
            on_cage.map(|values| carried(cage, &mesh, &sources, settings, &values?));
        let mut chosen = vec![false; cage.faces.len()];
        for f in faces {
            if let Some(c) = chosen.get_mut(f) {
                *c = true;
            }
        }
        let faces = (0..sources.len()).filter(|&f| chosen[sources[f]]).collect();
        Ground {
            mesh: Cow::Owned(mesh),
            faces,
            density,
            length,
        }
    }
}

/// The cage's point `values` on each point of its drawn surface, spread
/// straight across each polygon as weight maps are in renders.
fn carried(
    cage: &Mesh,
    drawn: &Mesh,
    sources: &[usize],
    settings: &SubdivisionSettings,
    values: &[f64],
) -> Option<Vec<f64>> {
    let corners = carry_corner_values(cage, settings, sources, |f| {
        let points = &cage.faces[f].vertices;
        points
            .iter()
            .map(|&v| DVec4::splat(values[v as usize]))
            .collect()
    })?;
    let mut out = vec![0.0; drawn.vertices.len()];
    for (face, corners) in drawn.faces.iter().zip(&corners) {
        for (&v, value) in face.vertices.iter().zip(corners) {
            out[v as usize] = value.x;
        }
    }
    Some(out)
}

/// How `item` draws smooth polygons, as the numbers an op can read from
/// the scene ([`settings_of`] reads them back): the op runs again when one
/// changes.
pub(crate) fn settings_reads(scene: &Scene, item: u64) -> Vec<f64> {
    let own = scene.item(item).and_then(|i| i.subdivision.clone());
    let s = own.unwrap_or_default();
    vec![
        f64::from(s.subdivision_level),
        f64::from(s.catmull_clark_level),
        rule_number(s.boundary_rule),
        rule_number(s.uv_boundary_rule),
        f64::from(u8::from(s.linear_uvs)),
    ]
}

/// The settings [`settings_reads`] gave (a new mesh's without them).
pub(crate) fn settings_of(reads: &[f64]) -> SubdivisionSettings {
    let mut s = SubdivisionSettings::default();
    if let &[subdivs, catmull_clark, boundary, uv_boundary, linear_uvs] = reads {
        s.subdivision_level = subdivs as u8;
        s.catmull_clark_level = catmull_clark as u8;
        s.boundary_rule = rule_of(boundary);
        s.uv_boundary_rule = rule_of(uv_boundary);
        s.linear_uvs = linear_uvs != 0.0;
    }
    s
}

const RULES: [BoundaryRule; 3] = [
    BoundaryRule::Crease,
    BoundaryRule::Smooth,
    BoundaryRule::CreaseEdges,
];

fn rule_number(rule: BoundaryRule) -> f64 {
    RULES.iter().position(|r| *r == rule).unwrap_or(0) as f64
}

fn rule_of(number: f64) -> BoundaryRule {
    RULES.get(number as usize).copied().unwrap_or_default()
}
