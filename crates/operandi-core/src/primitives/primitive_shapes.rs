//! The Cube, Sphere and Cylinder as shapes: every option their tools show,
//! and the one generator that the tools and their MeshOps share (GitHub
//! #14, Jason 2026-11-25: one generator per primitive, so the two can't
//! drift). The other primitives already have one parameter struct and one
//! generator each (`ConeParameters` / `cone_geometry`, ...).
//!
//! A shape is built in its own space: centred on `position`, unmoved by
//! Symmetry or the target mesh's transform. The tools then double it for
//! Symmetry and move it into the mesh; a MeshOp appends it as it is.
//!
//! `falloff` says what a falloff's weight does to the shape (GitHub #15,
//! shape_falloff.rs); the weights come with [`CubeShape::mesh_weighted`]
//! and its siblings, from the tool falloff or the op's own copy.
pub use crate::primitives::primitive_common::{MIN_CYLINDER_BULGE, PrimitiveCommon};
use crate::{CylinderCap, Mesh, RadialParameters, Result, ShapeFalloff};
use glam::DVec3;

/// The Cube tool's shape.
#[derive(Clone, Debug, PartialEq)]
pub struct CubeShape {
    pub position: DVec3,
    /// Full widths along X, Y and Z.
    pub size: DVec3,
    pub segments: [u32; 3],
    /// Rounded edges and corners (RC-01); Radius 0 is a plain box.
    pub rounding: CubeRounding,
    /// The "Texture" UV map.
    pub make_uvs: bool,
    /// The rounding axis (RC-04), and the spine a falloff shapes the cube
    /// along: 0 X, 1 Y, 2 Z.
    pub axis: usize,
    pub falloff: ShapeFalloff,
    /// Patch (PR-05): subdivision polygons instead of plain faces.
    pub patch: bool,
    /// Flip Plane, UV Distortion Compensation and Gaps (PR-02..04).
    pub common: PrimitiveCommon,
}
impl Default for CubeShape {
    fn default() -> Self {
        Self {
            position: DVec3::ZERO,
            size: DVec3::ONE,
            segments: [1; 3],
            rounding: CubeRounding::default(),
            make_uvs: true,
            axis: 1,
            falloff: ShapeFalloff::default(),
            patch: false,
            common: PrimitiveCommon::default(),
        }
    }
}

/// The Cube's rounding options (spec rounded-cube-quad-ball-2026-12-02,
/// RC-01): Radius, Radius Segments, Sharp and Bulge.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct CubeRounding {
    /// Edge and corner radius in metres; 0 is a sharp box.
    pub radius: f64,
    /// Rows across each rounded edge.
    pub segments: u32,
    /// Holding rows next to each rounded edge, for crisp subdivision.
    pub sharp: bool,
    /// Fuller (positive) or flatter (negative) rounding; needs a Radius.
    pub bulge: f64,
}
impl Default for CubeRounding {
    fn default() -> Self {
        Self {
            radius: 0.,
            segments: 3,
            sharp: true,
            bulge: 0.,
        }
    }
}
impl CubeRounding {
    /// Most Radius Segments accepted. The real guard is the Cube's polygon
    /// budget (the mesh size limit); this only keeps the count sane.
    pub const MAX_SEGMENTS: u32 = 4096;
    /// Refuses values no box can be built with.
    pub fn validate(&self) -> Result<()> {
        if !self.radius.is_finite() || self.radius < 0. {
            return Err("Radius must be zero or more".into());
        }
        if self.segments == 0 || self.segments > Self::MAX_SEGMENTS {
            return Err(format!(
                "Radius Segments must be a whole number from 1 to {}",
                Self::MAX_SEGMENTS
            ));
        }
        let (floor, limit) = (
            crate::primitives::rounded_cube::BULGE_FLOOR,
            crate::primitives::rounded_cube::BULGE_LIMIT,
        );
        if !self.bulge.is_finite() || self.bulge < floor || self.bulge > limit {
            return Err(format!("Bulge must be from {floor} to {limit}"));
        }
        Ok(())
    }
    /// Whether the box is rounded at all.
    pub fn rounds(&self) -> bool {
        self.radius > 0.
    }
}
impl CubeShape {
    pub fn mesh(&self) -> Result<Mesh> {
        self.mesh_weighted(None)
    }
    /// The cube, shaped by `weight` (a position's falloff weight) when
    /// given. Follow Falloff spacing moves its segments.
    pub fn mesh_weighted(&self, weight: Weight) -> Result<Mesh> {
        let mut mesh = self.plain()?;
        if self.make_uvs && !mesh.faces.is_empty() {
            crate::primitive_uv::add_cube_uvs_with(
                &mut mesh,
                self.position,
                self.size,
                self.common.uv_compensation,
            )?;
            self.common.finish_uvs(&mut mesh)?;
        }
        if self.patch {
            // PR-05: the same points and UVs, as subdivision polygons.
            mesh.attributes.representations =
                vec![crate::PolygonRepresentation::Subdivs; mesh.faces.len()];
        }
        shaped(mesh, &self.falloff, self.position, self.axis, true, weight)
    }
    /// The box before UVs and falloff. A flat draft (a zero side) or
    /// Radius 0 is the plain segmented box; Bulge without a Radius does
    /// nothing (RC-05: refused, and the plain box is still made).
    fn plain(&self) -> Result<Mesh> {
        self.rounding.validate()?;
        if self.rounding.rounds() && self.size.abs().min_element() > 0. {
            crate::primitives::rounded_cube::rounded_cube(
                self.position,
                self.size,
                self.segments,
                &self.rounding,
                self.axis,
            )
        } else {
            crate::segmented_cube(self.position, self.size, self.segments)
        }
    }
}

/// The Sphere tool's shape.
#[derive(Clone, Debug, PartialEq)]
pub struct SphereShape {
    pub position: DVec3,
    /// World-named radii (semiaxes).
    pub radius: DVec3,
    pub sides: u32,
    pub segments: u32,
    /// The pole axis: 0 X, 1 Y, 2 Z.
    pub axis: usize,
    /// Sphere Mode: `None` is Globe, `Some(level)` Tessellated or Quad
    /// Ball (PRIM-S-02, QB-01).
    pub level: Option<u32>,
    /// With a level: Quad Ball instead of Tessellated.
    pub quad_ball: bool,
    pub make_uvs: bool,
    pub falloff: ShapeFalloff,
    /// Flip Plane, UV Distortion Compensation and Gaps (PR-02..04).
    pub common: PrimitiveCommon,
}
impl Default for SphereShape {
    fn default() -> Self {
        Self {
            position: DVec3::ZERO,
            radius: DVec3::splat(0.5),
            sides: 24,
            segments: 12,
            axis: 1,
            level: None,
            quad_ball: false,
            make_uvs: true,
            falloff: ShapeFalloff::default(),
            common: PrimitiveCommon::default(),
        }
    }
}
impl SphereShape {
    fn radial(&self) -> RadialParameters {
        RadialParameters {
            radius: self.radius,
            sides: self.sides,
            segments: self.segments,
        }
    }
    pub fn mesh(&self) -> Result<Mesh> {
        self.mesh_weighted(None)
    }
    /// The sphere, shaped by `weight` when given. Its rings never move
    /// (Follow Falloff would change the sphere).
    pub fn mesh_weighted(&self, weight: Weight) -> Result<Mesh> {
        let mut mesh = self.plain()?;
        if self.make_uvs {
            if self.common.uv_compensation {
                crate::primitives::primitive_common::compensate_sheet(&mut mesh, self.uv_extent());
            }
            self.common.finish_uvs(&mut mesh)?;
        }
        shaped(mesh, &self.falloff, self.position, self.axis, false, weight)
    }
    /// The real width (around the equator) and height (pole to pole) of
    /// the sphere's wrapped UV sheet, for Distortion Compensation (PR-04:
    /// a sphere's V range halves).
    fn uv_extent(&self) -> glam::DVec2 {
        use crate::primitives::primitive_common::ellipse_perimeter;
        let radius = self.radius.abs();
        let pole = radius[self.axis];
        let (a, b) = (radius[(self.axis + 1) % 3], radius[(self.axis + 2) % 3]);
        glam::DVec2::new(
            ellipse_perimeter(a, b),
            ellipse_perimeter(pole, 0.5 * (a + b)) / 2.,
        )
    }
    /// Negative radii mirror the shape (`signed_radius`); every radius 0
    /// makes nothing.
    fn plain(&self) -> Result<Mesh> {
        use crate::primitives::signed_radius::{self, Facing};
        if self.radius == DVec3::ZERO {
            return Ok(Mesh::default());
        }
        let facing = match self.level {
            Some(_) if !self.quad_ball => Facing::Mirror,
            _ => Facing::InwardWhenAllNegative,
        };
        let positive = Self {
            radius: self.radius.abs(),
            ..self.clone()
        };
        let mesh = positive.plain_positive()?;
        Ok(signed_radius::apply(
            mesh,
            self.position,
            self.radius,
            facing,
        ))
    }
    fn plain_positive(&self) -> Result<Mesh> {
        if let Some(disc) = flat_disc(self.position, self.radial())? {
            return Ok(disc);
        }
        match self.level {
            Some(level) if self.quad_ball => crate::primitives::quad_ball::quad_ball(
                self.position,
                self.radius,
                level,
                self.make_uvs,
            ),
            Some(level) => crate::tessellated_sphere(
                self.position,
                self.radius,
                level,
                self.axis,
                self.make_uvs,
            ),
            None => {
                crate::globe_geometry_with(self.position, self.radial(), self.axis, self.make_uvs)
            }
        }
    }
}

/// The Cylinder tool's shape.
#[derive(Clone, Debug, PartialEq)]
pub struct CylinderShape {
    pub position: DVec3,
    /// World-named radii; the one along `axis` is half the height.
    pub radius: DVec3,
    pub sides: u32,
    pub segments: u32,
    /// 0 X, 1 Y, 2 Z.
    pub axis: usize,
    /// Bottom and top caps (PRIM-Y-01).
    pub caps: [CylinderCap; 2],
    pub make_uvs: bool,
    pub falloff: ShapeFalloff,
    /// Squarer (above 0) or pointier (below 0) rings (PR-06).
    pub bulge: f64,
    /// Flip Plane, UV Distortion Compensation and Gaps (PR-02..04).
    pub common: PrimitiveCommon,
}
impl Default for CylinderShape {
    fn default() -> Self {
        Self {
            position: DVec3::ZERO,
            radius: DVec3::new(0.5, 0.75, 0.5),
            sides: 24,
            segments: 1,
            axis: 1,
            caps: [CylinderCap::Single; 2],
            make_uvs: true,
            falloff: ShapeFalloff::default(),
            bulge: 0.,
            common: PrimitiveCommon::default(),
        }
    }
}
impl CylinderShape {
    pub fn mesh(&self) -> Result<Mesh> {
        self.mesh_weighted(None)
    }
    /// The cylinder, shaped by `weight` when given.
    pub fn mesh_weighted(&self, weight: Weight) -> Result<Mesh> {
        let mut mesh = self.plain()?;
        if self.make_uvs {
            self.common.finish_uvs(&mut mesh)?;
        }
        shaped(mesh, &self.falloff, self.position, self.axis, true, weight)
    }
    /// Negative radii mirror the shape (`signed_radius`); every radius 0
    /// makes nothing.
    fn plain(&self) -> Result<Mesh> {
        use crate::primitives::signed_radius::{self, Facing};
        if self.radius == DVec3::ZERO {
            return Ok(Mesh::default());
        }
        let positive = Self {
            radius: self.radius.abs(),
            ..self.clone()
        };
        let mesh = positive.plain_positive()?;
        let facing = Facing::Cylinder { axis: self.axis };
        Ok(signed_radius::apply(
            mesh,
            self.position,
            self.radius,
            facing,
        ))
    }
    fn plain_positive(&self) -> Result<Mesh> {
        let radial = RadialParameters {
            radius: self.radius,
            sides: self.sides,
            segments: self.segments,
        };
        if let Some(disc) = flat_disc(self.position, radial)? {
            return Ok(disc);
        }
        let style = crate::CylinderStyle {
            bulge: self.bulge,
            compensation: self.common.uv_compensation,
        };
        crate::cylinder_geometry_shaped(
            self.position,
            radial,
            self.caps,
            self.axis,
            self.make_uvs,
            style,
        )
    }
}

/// Whether Sphere/Cylinder radii have a preview: anything but a line
/// (exactly two radii 0); all three 0 previews as nothing.
pub fn radii_show(radius: DVec3) -> bool {
    crate::primitives::signed_radius::shows(radius)
}

/// A falloff weight per position, for the `mesh_weighted` generators.
pub type Weight<'a> = Option<&'a dyn Fn(glam::DVec3) -> f64>;

pub(crate) fn shaped(
    mut mesh: Mesh,
    falloff: &ShapeFalloff,
    centre: DVec3,
    axis: usize,
    respace: bool,
    weight: Weight,
) -> Result<Mesh> {
    falloff.validate()?;
    if let Some(weight) = weight {
        falloff.apply(&mut mesh, centre, axis, respace, weight)?;
    }
    Ok(mesh)
}

/// Drag creation's flat base (drag-creation-2026-11-06 rule 1): with exactly
/// one radius 0 the shape is one `sides`-gon in the other two axes, facing
/// that axis. A real disc that Drop keeps (rule 4).
fn flat_disc(position: DVec3, radial: RadialParameters) -> Result<Option<Mesh>> {
    let zero: Vec<usize> = (0..3).filter(|&a| radial.radius[a] == 0.).collect();
    let [normal] = zero[..] else {
        return Ok(None);
    };
    crate::flat_ngon(
        position,
        normal,
        radial.radius[(normal + 1) % 3],
        radial.radius[(normal + 2) % 3],
        radial.sides,
    )
    .map(Some)
}
