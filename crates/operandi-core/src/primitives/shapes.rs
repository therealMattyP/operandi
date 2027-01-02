//! Torus, Capsule, Arc and Tube: the four numeric primitives of
//! `specifications/new-primitives-2026-11-03` (NPR-*). Each has its own
//! parameters (with the spec's Reset values as `Default`) and a generator
//! that returns new geometry; the shared numeric session in
//! `shape_editor.rs` appends it to the active mesh.
//!
//! Angles around an axis follow NPR's convention: measured from the first
//! perpendicular axis toward the second, starting at -90° and decreasing,
//! so the first point of a ring sits on the negative second axis.
use crate::tube_paths::Mitre;
use crate::{Face, Mesh, Result};
use glam::{DVec2, DVec3};
use std::f64::consts::{FRAC_PI_2, TAU};

/// Which of the four primitives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShapeKind {
    Torus,
    Capsule,
    Arc,
    Tube,
    /// Create panel Text (text.rs); it shares this numeric session.
    Text,
    /// Teapot (teapot.rs, MT6); numeric too.
    Teapot,
}
impl ShapeKind {
    pub const ALL: [ShapeKind; 6] = [
        Self::Torus,
        Self::Capsule,
        Self::Arc,
        Self::Tube,
        Self::Text,
        Self::Teapot,
    ];
    /// Whether the tool falloff shapes it while it's open (#35).
    pub fn takes_falloff(self) -> bool {
        matches!(self, Self::Torus | Self::Capsule)
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Torus => "Torus",
            Self::Capsule => "Capsule",
            Self::Arc => "Arc",
            Self::Tube => "Tube",
            Self::Text => "Text",
            Self::Teapot => "Teapot",
        }
    }
}

/// One primitive's settings.
#[derive(Clone, Debug, PartialEq)]
pub enum ShapeParameters {
    Torus(TorusParameters),
    Capsule(CapsuleParameters),
    Arc(ArcParameters),
    Tube(TubeParameters),
    Text(crate::TextParameters),
    Teapot(crate::teapot::TeapotParameters),
}
impl ShapeParameters {
    pub fn reset(kind: ShapeKind) -> Self {
        match kind {
            ShapeKind::Torus => Self::Torus(Default::default()),
            ShapeKind::Capsule => Self::Capsule(Default::default()),
            ShapeKind::Arc => Self::Arc(Default::default()),
            ShapeKind::Tube => Self::Tube(Default::default()),
            ShapeKind::Text => Self::Text(Default::default()),
            ShapeKind::Teapot => Self::Teapot(Default::default()),
        }
    }
    pub fn kind(&self) -> ShapeKind {
        match self {
            Self::Torus(_) => ShapeKind::Torus,
            Self::Capsule(_) => ShapeKind::Capsule,
            Self::Arc(_) => ShapeKind::Arc,
            Self::Tube(_) => ShapeKind::Tube,
            Self::Text(_) => ShapeKind::Text,
            Self::Teapot(_) => ShapeKind::Teapot,
        }
    }
    pub fn geometry(&self) -> Result<Mesh> {
        match self {
            Self::Torus(p) => torus_mesh(p),
            Self::Capsule(p) => capsule_mesh(p),
            Self::Arc(p) => arc_geometry(p),
            Self::Tube(p) => tube_geometry(p),
            Self::Text(p) => crate::text::text_geometry(p),
            Self::Teapot(p) => crate::teapot::teapot_geometry(p),
        }
    }
}

/// The last settings of each primitive, offered when it is used again.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ShapePresets {
    pub torus: TorusParameters,
    pub capsule: CapsuleParameters,
    pub arc: ArcParameters,
    pub tube: TubeParameters,
    pub text: crate::TextParameters,
    pub teapot: crate::teapot::TeapotParameters,
}
impl ShapePresets {
    pub fn get(&self, kind: ShapeKind) -> ShapeParameters {
        match kind {
            ShapeKind::Torus => ShapeParameters::Torus(self.torus.clone()),
            ShapeKind::Capsule => ShapeParameters::Capsule(self.capsule.clone()),
            ShapeKind::Arc => ShapeParameters::Arc(self.arc.clone()),
            ShapeKind::Tube => ShapeParameters::Tube(self.tube.clone()),
            ShapeKind::Text => ShapeParameters::Text(self.text.clone()),
            ShapeKind::Teapot => ShapeParameters::Teapot(self.teapot.clone()),
        }
    }
    pub fn set(&mut self, p: ShapeParameters) {
        match p {
            ShapeParameters::Torus(p) => self.torus = p,
            ShapeParameters::Capsule(p) => self.capsule = p,
            ShapeParameters::Arc(p) => self.arc = p,
            ShapeParameters::Tube(p) => self.tube = p,
            ShapeParameters::Text(p) => self.text = p,
            ShapeParameters::Teapot(p) => self.teapot = p,
        }
    }
}

// Shared limits: the same coordinate budget and preview face budget as the
// other numeric primitives.
const COORDINATE_LIMIT: f64 = 1e9;
const SIZE_LIMIT: f64 = 1e8;
const FACE_BUDGET: u64 = 250_000;

fn check_budget(name: &str, faces: u64) -> Result<()> {
    if faces > FACE_BUDGET {
        return Err(format!(
            "{name} exceeds the 250,000-polygon preview budget; reduce Sides/Segments"
        ));
    }
    Ok(())
}
fn finite_size(name: &str, values: &[f64]) -> Result<()> {
    if values
        .iter()
        .any(|v| !v.is_finite() || v.abs() > SIZE_LIMIT)
    {
        return Err(format!(
            "{name} values must be finite and within the size budget"
        ));
    }
    Ok(())
}
fn finite_position(name: &str, p: DVec3) -> Result<()> {
    if !p.is_finite() || p.abs().max_element() > COORDINATE_LIMIT {
        return Err(format!(
            "{name} position must be finite and within the coordinate budget"
        ));
    }
    Ok(())
}

/// Superellipse shaping shared with Ellipsoid's bulge: exponent 2/(2+bulge).
/// Bulge 0 is a plain circle (NPR-TOR-05, NPR-CAP-04 data).
fn signed_power(x: f64, exponent: f64) -> f64 {
    if x == 0. {
        0.
    } else {
        x.signum() * x.abs().powf(exponent)
    }
}
fn bulge_exponent(bulge: f64) -> f64 {
    2. / (2. + bulge)
}
fn clamp_bulge(b: f64) -> f64 {
    // Same lower bound as Ellipsoid so the exponent stays positive.
    if b.is_finite() { b.max(-1.5) } else { b }
}

/// Place a point given its height along `axis` and its two perpendicular
/// coordinates: `u` (cosine side) and `v` (sine side). For Axis Y, u is X
/// and v is Z; the mapping turns cyclically for X and Z (NPR-TOR-04).
fn on_axis(axis: usize, h: f64, u: f64, v: f64) -> DVec3 {
    let mut p = DVec3::ZERO;
    p[axis] = h;
    p[(axis + 1) % 3] = v;
    p[(axis + 2) % 3] = u;
    p
}
/// Ring angle of point `i` of `n`: -90° first, then decreasing.
fn ring_angle(i: u32, n: u32) -> f64 {
    -FRAC_PI_2 - TAU * f64::from(i) / f64::from(n)
}

fn face(vertices: Vec<u32>) -> Face {
    Face {
        vertices,
        uv: None,
        material: Default::default(),
        smooth: false,
        part: None,
        material_label: None,
    }
}

/// Validate a generated mesh. Polygons that collapse to zero area (a hole
/// closed to the axis, a 180° Arc of one segment) are kept as explicit
/// degenerate records rather than refused, so counts and order stay as the
/// settings say.
fn finish(mut mesh: Mesh, uvs: Option<Vec<Vec<Option<DVec2>>>>) -> Result<Mesh> {
    for fi in 0..mesh.faces.len() {
        if mesh.normal(fi) == DVec3::ZERO {
            mesh.attributes.degenerate_faces.insert(fi as u32);
        }
    }
    if let Some(uvs) = uvs {
        if uvs.iter().flatten().flatten().any(|v| !v.is_finite()) {
            return Err("Primitive produced nonfinite UVs".into());
        }
        mesh.uv_maps.insert(crate::PRIMITIVE_UV_MAP.into(), uvs);
    }
    mesh.validate()?;
    Ok(mesh)
}

// ---------------------------------------------------------------- Torus

/// NPR Torus. Ring Radius, Cross Section and Height are the stored sizes;
/// Radius X/Y/Z and Hole Size are derived and linked (NPR-TOR-03).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct TorusParameters {
    pub position: DVec3,
    pub sides: u32,
    pub segments: u32,
    pub ring_radius: f64,
    pub cross_section: f64,
    pub height: f64,
    pub bulge_top: f64,
    pub bulge_side: f64,
    pub axis: usize,
    pub make_uvs: bool,
    /// What a falloff's weight does to the shape as it's made (#35,
    /// shape_falloff.rs); the weights come from the tool falloff or the
    /// op's own copy.
    pub falloff: crate::ShapeFalloff,
    /// Flip Plane, UV Distortion Compensation and Gaps (spec
    /// transform-parity-2026-12-03 PR-02..04).
    pub common: crate::PrimitiveCommon,
}
impl Default for TorusParameters {
    fn default() -> Self {
        Self {
            position: DVec3::ZERO,
            sides: 24,
            segments: 12,
            ring_radius: 0.5,
            cross_section: 0.25,
            height: 0.25,
            bulge_top: 0.,
            bulge_side: 0.,
            axis: 1,
            make_uvs: true,
            falloff: crate::ShapeFalloff::default(),
            common: crate::PrimitiveCommon::default(),
        }
    }
}
impl TorusParameters {
    /// Radius along the axis is Height; the two across it are Cross Section.
    pub fn radius(&self) -> DVec3 {
        let mut r = DVec3::splat(self.cross_section);
        r[self.axis.min(2)] = self.height;
        r
    }
    /// Hole Size = Ring Radius ÷ Cross Section (0 when Cross Section is 0).
    pub fn hole(&self) -> f64 {
        if self.cross_section == 0. {
            0.
        } else {
            self.ring_radius / self.cross_section
        }
    }
    /// Setting Hole Size keeps Cross Section and moves Ring Radius.
    pub fn set_hole(&mut self, hole: f64) {
        self.ring_radius = hole * self.cross_section;
    }
    /// Setting a Radius component: along the axis it is Height; across it,
    /// Cross Section changes and Hole Size is kept, so Ring Radius follows
    /// (NPR-O-TOR-03-size1).
    pub fn set_radius(&mut self, component: usize, value: f64) {
        if component == self.axis {
            self.height = value;
        } else {
            let hole = self.hole();
            self.cross_section = value;
            self.ring_radius = hole * value;
        }
    }
    /// Bounding values shown as Min/Max: Position ± Radius, as the tool
    /// reports them (not the torus' outer extent).
    pub fn min(&self) -> DVec3 {
        self.position - self.radius()
    }
    pub fn max(&self) -> DVec3 {
        self.position + self.radius()
    }
    /// PR-01: typing Min or Max keeps the other bound where it is; Position
    /// and Size follow (Size across the axis is the Cross Section, and Ring
    /// Radius follows it as `set_radius` says).
    pub fn set_bound(&mut self, axis: usize, max: bool, value: f64) -> Result<()> {
        let (centre, half) = edited_bounds(self.min()[axis], self.max()[axis], max, value)?;
        self.position[axis] = centre;
        self.set_radius(axis, half);
        Ok(())
    }
    pub fn normalized(mut self) -> Self {
        self.sides = self.sides.max(3);
        self.segments = self.segments.max(3);
        self.axis = self.axis.min(2);
        self.bulge_top = clamp_bulge(self.bulge_top);
        self.bulge_side = clamp_bulge(self.bulge_side);
        self
    }
    pub fn validate(&self) -> Result<()> {
        finite_position("Torus", self.position)?;
        finite_size(
            "Torus",
            &[
                self.ring_radius,
                self.cross_section,
                self.height,
                self.bulge_top,
                self.bulge_side,
            ],
        )?;
        if self.ring_radius < 0. || self.cross_section < 0. || self.height < 0. {
            return Err("Torus sizes can't be negative".into());
        }
        if self.ring_radius == 0. && self.cross_section == 0. {
            return Err("Torus needs a Ring Radius or Cross Section above zero".into());
        }
        check_budget(
            "Torus",
            u64::from(self.sides.max(3)) * u64::from(self.segments.max(3)),
        )
    }
}

/// The Torus with its UV options applied (PR-03, PR-04): the tool, its
/// MeshOp and the unit Torus all build through this.
pub fn torus_mesh(parameters: &TorusParameters) -> Result<Mesh> {
    let mut mesh = torus_geometry(parameters)?;
    if parameters.make_uvs {
        let p = parameters;
        // U runs round the ring at the tube's centre, V round the tube.
        let extent = DVec2::new(
            TAU * p.ring_radius,
            crate::primitives::primitive_common::ellipse_perimeter(p.cross_section, p.height),
        );
        finish_uv_options(&mut mesh, &p.common, extent)?;
    }
    Ok(mesh)
}

/// The Capsule with its UV options applied (PR-03, PR-04; provisional for
/// the Capsule, as the spec says).
pub fn capsule_mesh(parameters: &CapsuleParameters) -> Result<Mesh> {
    let mut mesh = capsule_geometry(parameters)?;
    if parameters.make_uvs {
        let p = parameters;
        let a = p.axis.min(2);
        let (ru, rv) = (p.radius[(a + 2) % 3], p.radius[(a + 1) % 3]);
        let half = p.radius[a].abs();
        let end = p.end_size.clamp(0., half);
        let ellipse = crate::primitives::primitive_common::ellipse_perimeter;
        // U round the body; V pole to pole: the straight body plus a
        // quarter of each end's profile, twice.
        let extent = DVec2::new(
            ellipse(ru, rv),
            2. * (half - end) + ellipse(end, 0.5 * (ru + rv)) / 2.,
        );
        finish_uv_options(&mut mesh, &p.common, extent)?;
    }
    Ok(mesh)
}

/// One axis's new (centre, half size) after typing its Min or Max.
fn edited_bounds(min: f64, max: f64, edit_max: bool, value: f64) -> Result<(f64, f64)> {
    let (min, max) = if edit_max { (min, value) } else { (value, max) };
    if !value.is_finite() || max < min {
        return Err("Min can't be above Max".into());
    }
    Ok((0.5 * (min + max), 0.5 * (max - min)))
}

fn finish_uv_options(
    mesh: &mut Mesh,
    common: &crate::PrimitiveCommon,
    extent: DVec2,
) -> Result<()> {
    if common.uv_compensation {
        crate::primitives::primitive_common::compensate_sheet(mesh, extent);
    }
    common.finish_uvs(mesh)
}

/// NPR-TOR-01/02 (shape, order), -04 (axis), -05 (bulge; formula
/// provisional, NPR-Q03).
pub fn torus_geometry(parameters: &TorusParameters) -> Result<Mesh> {
    // A first drag's flat base: no height is a flat ring.
    if parameters.height == 0. {
        let (r, c) = (parameters.ring_radius, parameters.cross_section);
        return crate::flat_annulus(
            parameters.position,
            parameters.axis.min(2),
            r - c,
            r + c,
            parameters.sides,
        );
    }
    let p = parameters.clone().normalized();
    p.validate()?;
    let (n, m) = (p.sides, p.segments);
    let et = bulge_exponent(p.bulge_top);
    let es = bulge_exponent(p.bulge_side);
    let mut mesh = Mesh::default();
    mesh.vertices.reserve((n * m) as usize);
    for k in 0..m {
        let phi = TAU * f64::from(k) / f64::from(m);
        let distance = p.ring_radius - p.cross_section * signed_power(phi.cos(), et);
        let h = -p.height * signed_power(phi.sin(), et);
        for i in 0..n {
            let theta = ring_angle(i, n);
            let u = distance * signed_power(theta.cos(), es);
            let v = distance * signed_power(theta.sin(), es);
            mesh.vertices.push(p.position + on_axis(p.axis, h, u, v));
        }
    }
    let at = |k: u32, i: u32| (k % m) * n + i % n;
    mesh.faces.reserve((n * m) as usize);
    let mut uvs = p.make_uvs.then(|| Vec::with_capacity((n * m) as usize));
    for k in 0..m {
        for i in 0..n {
            mesh.faces.push(face(vec![
                at(k, i),
                at(k, i + 1),
                at(k + 1, i + 1),
                at(k + 1, i),
            ]));
            if let Some(uvs) = &mut uvs {
                // U around the ring, V along the cross-section; the seams
                // get their own corners at 1 (oracle NPR-O-TOR-01 UVs).
                let uv = |i: u32, k: u32| {
                    Some(DVec2::new(
                        f64::from(i) / f64::from(n),
                        f64::from(k) / f64::from(m),
                    ))
                };
                uvs.push(vec![uv(i, k), uv(i + 1, k), uv(i + 1, k + 1), uv(i, k + 1)]);
            }
        }
    }
    finish(mesh, uvs)
}

// ---------------------------------------------------------------- Capsule

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CapsuleEnds {
    /// Triangle fans to a pole point.
    #[default]
    Polar,
    /// Quads only: a grid patch inside the last end ring.
    QuadGrid,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct CapsuleParameters {
    pub position: DVec3,
    /// Half-length along the axis and the radii across it.
    pub radius: DVec3,
    pub sides: u32,
    pub segments: u32,
    pub end_segments: u32,
    /// Height of each rounded end, up to half the length: a longer End Size
    /// leaves no straight middle. Only the built shape is limited; drawing
    /// and resizing never write this setting (CES-01..04).
    pub end_size: f64,
    pub ends: CapsuleEnds,
    pub bulge: f64,
    pub axis: usize,
    pub make_uvs: bool,
    /// What a falloff's weight does to the shape as it's made (#35,
    /// shape_falloff.rs); the weights come from the tool falloff or the
    /// op's own copy.
    pub falloff: crate::ShapeFalloff,
    /// Flip Plane, UV Distortion Compensation and Gaps (spec
    /// transform-parity-2026-12-03 PR-02..04).
    pub common: crate::PrimitiveCommon,
}
impl Default for CapsuleParameters {
    fn default() -> Self {
        Self {
            position: DVec3::ZERO,
            radius: DVec3::new(0.25, 0.75, 0.25),
            sides: 24,
            segments: 1,
            end_segments: 5,
            end_size: 0.25,
            ends: CapsuleEnds::Polar,
            bulge: 0.,
            axis: 1,
            make_uvs: true,
            falloff: crate::ShapeFalloff::default(),
            common: crate::PrimitiveCommon::default(),
        }
    }
}
impl CapsuleParameters {
    pub fn min(&self) -> DVec3 {
        self.position - self.radius
    }
    pub fn max(&self) -> DVec3 {
        self.position + self.radius
    }
    /// PR-01: typing Min or Max keeps the other bound where it is; Position
    /// and Size (Radius) follow.
    pub fn set_bound(&mut self, axis: usize, max: bool, value: f64) -> Result<()> {
        let (centre, half) = edited_bounds(self.min()[axis], self.max()[axis], max, value)?;
        self.position[axis] = centre;
        self.radius[axis] = half;
        Ok(())
    }
    pub fn normalized(mut self) -> Self {
        self.sides = self.sides.max(3);
        self.segments = self.segments.max(1);
        self.end_segments = self.end_segments.max(1);
        self.axis = self.axis.min(2);
        self.bulge = clamp_bulge(self.bulge);
        self
    }
    pub fn validate(&self) -> Result<()> {
        finite_position("Capsule", self.position)?;
        finite_size("Capsule", &[self.radius.x, self.radius.y, self.radius.z])?;
        finite_size("Capsule", &[self.end_size, self.bulge])?;
        if self.radius.min_element() <= 0. {
            return Err("Capsule radii must be above zero".into());
        }
        if self.end_size < 0. {
            return Err("Capsule End Size can't be negative".into());
        }
        let rings = u64::from(self.segments.max(1)) + 2 * u64::from(self.end_segments.max(1));
        check_budget("Capsule", u64::from(self.sides.max(3)) * rings)
    }
}

/// Grid cells per side for Quad Grid ends; `None` falls back to Polar ends
/// (Sides not a multiple of 4; provisional, NPR-Q04).
fn quad_grid_cells(sides: u32) -> Option<u32> {
    sides.is_multiple_of(4).then_some(sides / 4)
}

/// Grid coordinate of boundary point `i` for `n` cells per side: point 0
/// is the middle of the low-v side, then the walk goes toward low u
/// (NPR-O-CAP-03-ends1 for 8 sides).
fn grid_boundary(i: u32, n: u32) -> (u32, u32) {
    let s = n.div_ceil(2);
    let mut steps = i;
    // Leg 1: (s,0) down to (0,0).
    if steps <= s {
        return (s - steps, 0);
    }
    steps -= s;
    if steps <= n {
        return (0, steps);
    }
    steps -= n;
    if steps <= n {
        return (steps, n);
    }
    steps -= n;
    if steps <= n {
        return (n, n - steps);
    }
    steps -= n;
    (n - steps, 0)
}

/// NPR-CAP-01..04. Body length 0 (End Size equal to the half-length)
/// collapses the body to one ring (NPR-O-CAP-04-axisX; provisional, NPR-Q09).
pub fn capsule_geometry(parameters: &CapsuleParameters) -> Result<Mesh> {
    // A first drag's flat base: no length along the axis is one disc.
    let a = parameters.axis.min(2);
    if parameters.radius[a] == 0. {
        return crate::flat_ngon(
            parameters.position,
            a,
            parameters.radius[(a + 1) % 3],
            parameters.radius[(a + 2) % 3],
            parameters.sides,
        );
    }
    let p = parameters.clone().normalized();
    p.validate()?;
    let n = p.sides;
    let a = p.axis;
    let half = p.radius[a];
    let ru = p.radius[(a + 2) % 3];
    let rv = p.radius[(a + 1) % 3];
    let end = p.end_size.min(half);
    let body = half - end;
    let eb = bulge_exponent(p.bulge);
    let grid = match p.ends {
        CapsuleEnds::QuadGrid => quad_grid_cells(n),
        CapsuleEnds::Polar => None,
    };
    // Ring levels from bottom to top as (height, scale across the axis).
    let mut rings: Vec<(f64, f64)> = Vec::new();
    let e = p.end_segments;
    let end_ring = |j: u32| {
        let angle = FRAC_PI_2 * f64::from(j) / f64::from(e);
        (body + end * angle.cos(), angle.sin())
    };
    for j in 1..e {
        let (h, s) = end_ring(j);
        rings.push((-h, s));
    }
    if body <= half * 1e-12 {
        rings.push((0., 1.));
    } else {
        for k in 0..=p.segments {
            let t = f64::from(k) / f64::from(p.segments);
            rings.push((-body + 2. * body * t, 1.));
        }
    }
    for j in (1..e).rev() {
        rings.push(end_ring(j));
    }
    let ring_point = |h: f64, s: f64, i: u32| {
        let theta = ring_angle(i, n);
        p.position
            + on_axis(
                a,
                h,
                s * ru * signed_power(theta.cos(), eb),
                s * rv * signed_power(theta.sin(), eb),
            )
    };
    // Interior grid points of one end, from the boundary ring by a Coons
    // patch, lifted onto the rounded end (provisional beyond 8 sides).
    let grid_interior = |cells: u32, ring: &[DVec3], top: bool| -> Vec<DVec3> {
        let local: Vec<DVec2> = ring
            .iter()
            .map(|q| {
                let d = *q - p.position;
                DVec2::new(d[(a + 2) % 3], d[(a + 1) % 3])
            })
            .collect();
        let mut boundary = std::collections::HashMap::new();
        for i in 0..4 * cells {
            boundary.insert(grid_boundary(i, cells), local[i as usize]);
        }
        let b = |x: u32, z: u32| boundary[&(x, z)];
        let nf = f64::from(cells);
        let mut out = Vec::new();
        for x in 1..cells {
            for z in 1..cells {
                let (s, t) = (f64::from(x) / nf, f64::from(z) / nf);
                let q = (1. - t) * b(x, 0) + t * b(x, cells) + (1. - s) * b(0, z) + s * b(cells, z)
                    - ((1. - s) * (1. - t) * b(0, 0)
                        + s * (1. - t) * b(cells, 0)
                        + (1. - s) * t * b(0, cells)
                        + s * t * b(cells, cells));
                let rho2 = ((q.x / ru).powi(2) + (q.y / rv).powi(2)).min(1.);
                let h = body + end * (1. - rho2).sqrt();
                out.push(p.position + on_axis(a, if top { h } else { -h }, q.x, q.y));
            }
        }
        out
    };
    let mut mesh = Mesh::default();
    let mut ring_start = Vec::with_capacity(rings.len());
    let mut bottom_interior = Vec::new();
    let mut top_interior = Vec::new();
    let pole_offset = |h: f64| p.position + on_axis(a, h, 0., 0.);
    let bottom_pole;
    let top_pole;
    match grid {
        None => {
            bottom_pole = Some(mesh.vertices.len() as u32);
            mesh.vertices.push(pole_offset(-half));
            for &(h, s) in &rings {
                ring_start.push(mesh.vertices.len() as u32);
                mesh.vertices.extend((0..n).map(|i| ring_point(h, s, i)));
            }
            top_pole = Some(mesh.vertices.len() as u32);
            mesh.vertices.push(pole_offset(half));
        }
        Some(cells) => {
            bottom_pole = None;
            top_pole = None;
            for (r, &(h, s)) in rings.iter().enumerate() {
                ring_start.push(mesh.vertices.len() as u32);
                let points: Vec<_> = (0..n).map(|i| ring_point(h, s, i)).collect();
                mesh.vertices.extend(points.iter().copied());
                if r == 0 {
                    // The bottom centre comes right after the first ring.
                    let first = mesh.vertices.len() as u32;
                    let inner = grid_interior(cells, &points, false);
                    bottom_interior = (first..first + inner.len() as u32).collect();
                    mesh.vertices.extend(inner);
                }
            }
            let last = rings.len() - 1;
            let points: Vec<_> = (0..n)
                .map(|i| mesh.vertices[(ring_start[last] + i) as usize])
                .collect();
            let first = mesh.vertices.len() as u32;
            let inner = grid_interior(cells, &points, true);
            top_interior = (first..first + inner.len() as u32).collect();
            mesh.vertices.extend(inner);
        }
    }
    let ring = |r: usize, i: u32| ring_start[r] + i % n;
    // UVs: U around (seam copy at 1), V by ring level with the poles at 0
    // and 1 (NPR-O-CAP-01 UVs). Grid ends have no published layout, so their
    // corners are left without UVs (provisional, NPR-Q02).
    let levels = rings.len() as f64 + 1.;
    let uv = |i: u32, level: usize| {
        Some(DVec2::new(
            f64::from(i) / f64::from(n),
            level as f64 / levels,
        ))
    };
    let pole_uv = |i: u32, level: usize| {
        Some(DVec2::new(
            (f64::from(i) + 0.5) / f64::from(n),
            level as f64 / levels,
        ))
    };
    let mut uvs: Vec<Vec<Option<DVec2>>> = Vec::new();
    let last = rings.len() - 1;
    let grid_cells = |mesh: &mut Mesh,
                      uvs: &mut Vec<Vec<Option<DVec2>>>,
                      cells: u32,
                      r: usize,
                      interior: &[u32],
                      top: bool| {
        let mut index = std::collections::HashMap::new();
        for i in 0..4 * cells {
            index.insert(grid_boundary(i, cells), ring(r, i));
        }
        let mut next = interior.iter();
        for x in 1..cells {
            for z in 1..cells {
                index.insert((x, z), *next.next().expect("interior point"));
            }
        }
        for cx in 0..cells {
            for cz in 0..cells {
                let corners = if top {
                    [(cx + 1, cz), (cx, cz), (cx, cz + 1), (cx + 1, cz + 1)]
                } else {
                    [(cx + 1, cz), (cx + 1, cz + 1), (cx, cz + 1), (cx, cz)]
                };
                mesh.faces
                    .push(face(corners.iter().map(|c| index[c]).collect()));
                uvs.push(vec![None; 4]);
            }
        }
    };
    match grid {
        None => {
            let pole = bottom_pole.expect("polar pole");
            for i in 0..n {
                mesh.faces
                    .push(face(vec![ring(0, i), pole, ring(0, i + 1)]));
                uvs.push(vec![uv(i, 1), pole_uv(i, 0), uv(i + 1, 1)]);
            }
        }
        Some(cells) => grid_cells(&mut mesh, &mut uvs, cells, 0, &bottom_interior, false),
    }
    for r in 0..last {
        for i in 0..n {
            mesh.faces.push(face(vec![
                ring(r + 1, i),
                ring(r, i),
                ring(r, i + 1),
                ring(r + 1, i + 1),
            ]));
            uvs.push(vec![
                uv(i, r + 2),
                uv(i, r + 1),
                uv(i + 1, r + 1),
                uv(i + 1, r + 2),
            ]);
        }
    }
    match grid {
        None => {
            let pole = top_pole.expect("polar pole");
            for i in 0..n {
                mesh.faces
                    .push(face(vec![ring(last, i), ring(last, i + 1), pole]));
                uvs.push(vec![
                    uv(i, last + 1),
                    uv(i + 1, last + 1),
                    pole_uv(i, last + 2),
                ]);
            }
        }
        Some(cells) => grid_cells(&mut mesh, &mut uvs, cells, last, &top_interior, true),
    }
    finish(mesh, p.make_uvs.then_some(uvs))
}

// ---------------------------------------------------------------- Arc

/// NPR Arc: a pie-wedge polygon. Stored as Center, the unit direction to
/// Start, the plane normal, Radius and Angle; Start and End are derived so
/// they always agree with Radius and Angle (NPR-ARC-01..05).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ArcParameters {
    pub center: DVec3,
    pub start_direction: DVec3,
    pub normal: DVec3,
    pub radius: f64,
    /// Degrees, 0..=180 (NPR-ARC-03).
    pub angle: f64,
    pub segments: u32,
    pub reverse: bool,
}
impl Default for ArcParameters {
    fn default() -> Self {
        Self {
            center: DVec3::ZERO,
            start_direction: DVec3::X,
            normal: DVec3::Z,
            radius: 1.,
            angle: 90.,
            segments: 15,
            reverse: false,
        }
    }
}
/// Right-handed rotation of `v` about the unit `axis`.
fn rotate(v: DVec3, axis: DVec3, angle: f64) -> DVec3 {
    let (s, c) = angle.sin_cos();
    v * c + axis.cross(v) * s + axis * axis.dot(v) * (1. - c)
}
const ARC_MAX_ANGLE: f64 = 180.;
impl ArcParameters {
    pub fn start(&self) -> DVec3 {
        self.center + self.start_direction * self.radius
    }
    pub fn end(&self) -> DVec3 {
        self.center
            + rotate(self.start_direction, self.normal, self.angle.to_radians()) * self.radius
    }
    /// Angle entries above 180° become 180° (NPR-ARC-03); negative ones 0.
    pub fn set_angle(&mut self, degrees: f64) {
        self.angle = if degrees.is_finite() {
            degrees.clamp(0., ARC_MAX_ANGLE)
        } else {
            degrees
        };
    }
    /// Moving Center keeps Start and End's plane (the plane through the new
    /// Center and the old Start and End), points Start from the new Center
    /// toward the old Start, and keeps Radius and Angle, so End is rebuilt
    /// from them (NPR-O-ARC-05-center; NPR-Q06).
    pub fn set_center(&mut self, center: DVec3) {
        let (start, end) = (self.start(), self.end());
        let normal = (start - center).cross(end - center);
        if normal.length() > 1e-12 {
            self.normal = normal.normalize();
        }
        let direction = start - center;
        if direction.length() > 1e-12 {
            self.start_direction = direction.normalize();
            // Keep the start direction in the (possibly kept) plane.
            self.start_direction = (self.start_direction
                - self.normal * self.normal.dot(self.start_direction))
            .try_normalize()
            .unwrap_or(self.start_direction);
        }
        self.center = center;
    }
    /// Entering Start keeps End's direction: Radius becomes the distance
    /// from Center, and the plane and Angle follow the two directions.
    pub fn set_start(&mut self, start: DVec3) {
        let d = start - self.center;
        if d.length() <= 1e-12 || !d.is_finite() {
            return;
        }
        let end_direction = self.end() - self.center;
        self.radius = d.length();
        self.start_direction = d.normalize();
        self.reorient(end_direction);
    }
    /// Entering End keeps Start and Radius; the plane and Angle follow
    /// (NPR-O-ARC-06-start-end).
    pub fn set_end(&mut self, end: DVec3) {
        let d = end - self.center;
        if d.length() <= 1e-12 || !d.is_finite() {
            return;
        }
        self.reorient(d);
    }
    /// Turns the whole arc about Center so that Start points at `start`,
    /// and takes the radius from it (the Start handle, ARC-02). The angle
    /// and the plane stay, so the arc never changes sides.
    pub fn turn_start_to(&mut self, start: DVec3) {
        let d = start - self.center;
        let flat = d - self.normal * self.normal.dot(d);
        if flat.length() <= 1e-12 || !flat.is_finite() {
            return;
        }
        self.radius = flat.length();
        self.start_direction = flat.normalize();
    }
    /// The signed turn from Start along the drawn edge, in degrees: the
    /// angle, or with Reverse the rest of the circle the other way.
    fn sweep(&self) -> f64 {
        if self.reverse {
            self.angle - 360.
        } else {
            self.angle
        }
    }
    /// How far the drawn edge runs, in degrees.
    pub fn drawn_angle(&self) -> f64 {
        self.sweep().abs()
    }
    /// The middle of the drawn edge.
    pub fn middle(&self) -> DVec3 {
        let half = self.sweep().to_radians() * 0.5;
        self.center + rotate(self.start_direction, self.normal, half) * self.radius
    }
    fn reorient(&mut self, end_direction: DVec3) {
        let normal = self.start_direction.cross(end_direction);
        if normal.length() > 1e-12 * end_direction.length() {
            self.normal = normal.normalize();
        } else {
            // Collinear: keep the plane, but make sure it still contains Start.
            let n = self.normal - self.start_direction * self.start_direction.dot(self.normal);
            self.normal = n
                .try_normalize()
                .unwrap_or_else(|| self.start_direction.any_orthonormal_vector());
        }
        let cos = self
            .start_direction
            .dot(end_direction.normalize())
            .clamp(-1., 1.);
        self.angle = cos.acos().to_degrees().min(ARC_MAX_ANGLE);
    }
    pub fn normalized(mut self) -> Self {
        self.segments = self.segments.max(1);
        if self.angle.is_finite() {
            self.angle = self.angle.clamp(0., ARC_MAX_ANGLE);
        }
        self
    }
    pub fn validate(&self) -> Result<()> {
        finite_position("Arc", self.center)?;
        finite_size("Arc", &[self.radius, self.angle])?;
        if !self.start_direction.is_finite()
            || !self.normal.is_finite()
            || (self.start_direction.length() - 1.).abs() > 1e-6
            || (self.normal.length() - 1.).abs() > 1e-6
        {
            return Err("Arc direction is invalid; use Reset".into());
        }
        if self.radius <= 0. {
            return Err("Arc Radius must be above zero".into());
        }
        if self.angle <= 0. && !self.reverse {
            return Err("Arc Angle must be above zero".into());
        }
        check_budget("Arc", 1)?;
        if self.segments > 100_000 {
            return Err("Arc has too many segments; use 100,000 or fewer".into());
        }
        Ok(())
    }
}

/// NPR-ARC-01..04: corners from Start along the sweep, then Center.
/// Reverse sweeps the rest of the disc the other way round.
pub fn arc_geometry(parameters: &ArcParameters) -> Result<Mesh> {
    let p = parameters.clone().normalized();
    p.validate()?;
    let sweep = p.sweep().to_radians();
    let mut mesh = Mesh::default();
    for k in 0..=p.segments {
        let t = f64::from(k) / f64::from(p.segments);
        mesh.vertices
            .push(p.center + rotate(p.start_direction, p.normal, sweep * t) * p.radius);
    }
    mesh.vertices.push(p.center);
    mesh.faces
        .push(face((0..mesh.vertices.len() as u32).collect()));
    finish(mesh, None)
}

// ---------------------------------------------------------------- Tube

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct TubeParameters {
    /// Control points in order; the curve passes through each.
    pub points: Vec<DVec3>,
    pub sides: u32,
    /// Steps per span between consecutive control points.
    pub segments: u32,
    /// The whole tube's radius, or its start's with `taper`.
    pub radius: f64,
    /// Go evenly from `radius` at the first point to `end_radius` at the
    /// last (#1460). A closed tube has no ends, so it ignores this.
    pub taper: bool,
    pub end_radius: f64,
    pub caps: bool,
    pub closed: bool,
    pub by_length: bool,
    /// Straight from point to point, with mitred corners, instead of a
    /// smooth curve through them (#3122).
    pub straight: bool,
    /// Degrees of turn from the first ring to the last.
    pub twist: f64,
    pub make_uvs: bool,
    /// Narrows the tube along its length (#1457).
    pub profile: crate::TubeProfile,
    /// More tubes with the same settings, as from several runs of edges.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub more: Vec<crate::TubePath>,
    /// What selected edges changed here, for the next tube to go back to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before_edges: Option<crate::DrawnTube>,
}
impl Default for TubeParameters {
    fn default() -> Self {
        Self {
            points: Vec::new(),
            sides: 12,
            segments: 10,
            radius: 0.2,
            taper: false,
            end_radius: 0.,
            caps: true,
            closed: false,
            by_length: false,
            straight: false,
            twist: 0.,
            make_uvs: true,
            profile: Default::default(),
            more: Vec::new(),
            before_edges: None,
        }
    }
}
impl TubeParameters {
    pub fn normalized(mut self) -> Self {
        self.sides = self.sides.max(3);
        self.segments = self.segments.max(1);
        // Closed tubes have no ends to cap (NPR-O-TUB-04 values).
        if self.all_closed() {
            self.caps = false;
        }
        self
    }
    /// The radius at the first point and at the last of a tube that is
    /// `closed` or not: only Taper on one with ends makes them differ.
    fn end_radii(&self, closed: bool) -> (f64, f64) {
        let end = if self.taper && !closed {
            self.end_radius
        } else {
            self.radius
        };
        (self.radius, end)
    }
    pub fn validate(&self) -> Result<()> {
        finite_size("Tube", &[self.radius, self.end_radius, self.twist])?;
        let mut faces = 0;
        for (points, closed) in self.paths() {
            self.validate_path(points, closed)?;
            let spans = tube_spans(points, closed);
            let rings = spans as u64 * u64::from(self.segments.max(1)) + 1;
            faces += rings * u64::from(self.sides.max(3));
        }
        check_budget("Tube", faces)
    }
    fn validate_path(&self, points: &[DVec3], closed: bool) -> Result<()> {
        let needed = if closed { 3 } else { 2 };
        if points.len() < needed {
            return Err(if closed {
                "Closed Tube needs at least 3 control points".into()
            } else {
                "Tube needs at least 2 control points; add points".into()
            });
        }
        for &q in points {
            finite_position("Tube point", q)?;
        }
        let n = points.len();
        for i in 0..tube_spans(points, closed) {
            if (points[(i + 1) % n] - points[i]).length() <= crate::tube_paths::SAME_PLACE {
                return Err(
                    "Tube control points next to each other can't be in the same place".into(),
                );
            }
        }
        let (start, end) = self.end_radii(closed);
        if start < 0. || end < 0. {
            return Err("Tube Radius and End Radius can't be below zero".into());
        }
        if start.max(end) <= 0. {
            return Err(if self.taper && !closed {
                "Tube Radius or End Radius must be above zero".into()
            } else {
                "Tube Radius must be above zero".into()
            });
        }
        Ok(())
    }
}

fn tube_spans(points: &[DVec3], closed: bool) -> usize {
    if closed {
        points.len()
    } else {
        points.len().saturating_sub(1)
    }
}

/// Smooth curve through the control points: one cubic Hermite piece per
/// span. A point's tangent blends its two chords weighted by the opposite
/// chord's length; open ends extrapolate a parabola through the first (or
/// last) three points. Matches NPR-O-TUB-02 and -04 exactly; provisional
/// (NPR-Q08).
struct TubeCurve {
    points: Vec<DVec3>,
    tangents: Vec<DVec3>,
    closed: bool,
    straight: bool,
}
impl TubeCurve {
    fn new(points: &[DVec3], closed: bool, straight: bool) -> Self {
        let n = points.len();
        let tangents = (0..n)
            .map(|i| {
                let (before, after) = if closed {
                    (points[(i + n - 1) % n], points[(i + 1) % n])
                } else if i == 0 {
                    let before = if n > 2 {
                        3. * points[0] - 3. * points[1] + points[2]
                    } else {
                        2. * points[0] - points[1]
                    };
                    (before, points[1])
                } else if i == n - 1 {
                    let after = if n > 2 {
                        3. * points[n - 1] - 3. * points[n - 2] + points[n - 3]
                    } else {
                        2. * points[n - 1] - points[n - 2]
                    };
                    (points[n - 2], after)
                } else {
                    (points[i - 1], points[i + 1])
                };
                let c_in = points[i] - before;
                let c_out = after - points[i];
                let (l_in, l_out) = (c_in.length(), c_out.length());
                // An end whose extrapolated chord comes out as nothing
                // (spans of 1 and 2) takes its real one (measured, #1457).
                if l_in == 0. {
                    c_out
                } else if l_out == 0. {
                    c_in
                } else {
                    (c_in * l_out + c_out * l_in) / (l_in + l_out)
                }
            })
            .collect();
        Self {
            points: points.to_vec(),
            tangents,
            closed,
            straight,
        }
    }
    fn spans(&self) -> usize {
        tube_spans(&self.points, self.closed)
    }
    /// Position and derivative at curve parameter `u` in 0..=spans.
    fn eval(&self, u: f64) -> (DVec3, DVec3) {
        let n = self.points.len();
        let span = (u.floor() as usize).min(self.spans() - 1);
        let t = u - span as f64;
        let (p0, p1) = (self.points[span], self.points[(span + 1) % n]);
        if self.straight {
            return (p0.lerp(p1, t), p1 - p0);
        }
        let (m0, m1) = (self.tangents[span], self.tangents[(span + 1) % n]);
        let (t2, t3) = (t * t, t * t * t);
        let position = p0 * (2. * t3 - 3. * t2 + 1.)
            + m0 * (t3 - 2. * t2 + t)
            + p1 * (-2. * t3 + 3. * t2)
            + m1 * (t3 - t2);
        let derivative = p0 * (6. * t2 - 6. * t)
            + m0 * (3. * t2 - 4. * t + 1.)
            + p1 * (-6. * t2 + 6. * t)
            + m1 * (3. * t2 - 2. * t);
        (position, derivative)
    }
    /// The direction of the ring at `u`, and its mitre at a straight
    /// tube's corners.
    fn frame(&self, u: f64) -> (DVec3, Option<Mitre>) {
        if self.straight {
            Mitre::at(&self.points, self.closed, u)
        } else {
            (self.direction(u), None)
        }
    }
    fn direction(&self, u: f64) -> DVec3 {
        let (p, d) = self.eval(u);
        if let Some(d) = d.try_normalize() {
            return d;
        }
        // A zero tangent (a control point whose chords cancel): look a
        // little along the curve instead.
        let step = 1e-4;
        let end = self.spans() as f64;
        let (a, b) = if u + step <= end {
            (p, self.eval(u + step).0)
        } else {
            (self.eval(u - step).0, p)
        };
        (b - a).try_normalize().unwrap_or(DVec3::Y)
    }
}

/// First ring's reference direction for a tangent. For Y it is +X and for
/// X it is -Z; in between it turns with the tangent's lean (NPR-O-TUB-01,
/// -02, -04, -05). Provisional for tangents with a Z component (NPR-Q08).
fn tube_reference(t: DVec3) -> DVec3 {
    let a = t.cross(DVec3::Z);
    let b = t.cross(a);
    (a * t.y + b * t.x).try_normalize().unwrap_or_else(|| {
        (DVec3::X - t * t.dot(DVec3::X))
            .try_normalize()
            .unwrap_or(DVec3::X)
    })
}

/// How many straight pieces per span measure the curve for By Length.
const LENGTH_SAMPLES: usize = 64;

/// How far along the curve each parameter is, measured in straight pieces.
struct TubeLengths {
    parameters: Vec<f64>,
    lengths: Vec<f64>,
}
impl TubeLengths {
    fn new(curve: &TubeCurve) -> Self {
        let total = curve.spans() * LENGTH_SAMPLES;
        let parameters: Vec<f64> = (0..=total)
            .map(|k| k as f64 / LENGTH_SAMPLES as f64)
            .collect();
        let mut lengths = vec![0.];
        let mut previous = curve.eval(0.).0;
        for &u in &parameters[1..] {
            let q = curve.eval(u).0;
            lengths.push(lengths.last().unwrap() + (q - previous).length());
            previous = q;
        }
        Self {
            parameters,
            lengths,
        }
    }
    /// The curve parameter at `fraction` (0..=1) of the curve's length.
    fn parameter_at(&self, fraction: f64) -> f64 {
        let s = self.lengths.last().unwrap() * fraction;
        interpolate(&self.lengths, &self.parameters, s)
    }
    /// The share (0..=1) of the curve's length before parameter `u`.
    fn fraction_at(&self, u: f64) -> f64 {
        let s = interpolate(&self.parameters, &self.lengths, u);
        (s / self.lengths.last().unwrap()).clamp(0., 1.)
    }
}

/// The value at `x` between the matching entries of `from` (rising) and `to`.
fn interpolate(from: &[f64], to: &[f64], x: f64) -> f64 {
    let j = from
        .partition_point(|&v| v <= x)
        .saturating_sub(1)
        .min(from.len() - 2);
    let span = from[j + 1] - from[j];
    let f = if span > 0. { (x - from[j]) / span } else { 0. };
    to[j] + f * (to[j + 1] - to[j])
}

/// Each ring's radius: the profile's share of the Radius, which with Taper
/// goes evenly to the End Radius over the curve's real length, so points
/// placed unevenly don't show in it (#1460).
fn ring_radii(
    (start, end): (f64, f64),
    layout: &[crate::tube_profile::TubeRing],
    params: &[f64],
    lengths: Option<&TubeLengths>,
) -> Vec<f64> {
    layout
        .iter()
        .zip(params)
        .map(|(ring, &u)| {
            let along = lengths.map_or(0., |l| l.fraction_at(u));
            (start + (end - start) * along) * ring.width
        })
        .collect()
}

/// Each ring's reference direction, turned as little as possible from the
/// one before (rotation-minimizing frames from the first ring's).
fn ring_references(tangents: &[DVec3], between: &[DVec3]) -> Vec<DVec3> {
    let mut out = vec![tube_reference(tangents[0])];
    for (k, pair) in tangents.windows(2).enumerate() {
        out.push(carried_on(out[k], pair[0], between.get(k), pair[1]));
    }
    out
}

/// As [`carried`], by way of the direction of the row in between. A
/// straight tube needs it: its corner rings face half-way round the corner,
/// and going from one to the next directly would twist the row.
fn carried_on(reference: DVec3, previous: DVec3, between: Option<&DVec3>, t: DVec3) -> DVec3 {
    match between {
        Some(&row) => carried(carried(reference, previous, row), row, t),
        None => carried(reference, previous, t),
    }
}

/// `reference` carried from a ring facing `previous` to one facing `t`.
fn carried(reference: DVec3, previous: DVec3, t: DVec3) -> DVec3 {
    let turned = match previous.cross(t).try_normalize() {
        Some(axis) => rotate(reference, axis, previous.dot(t).clamp(-1., 1.).acos()),
        None => reference,
    };
    (turned - t * t.dot(turned))
        .try_normalize()
        .unwrap_or_else(|| t.any_orthonormal_vector())
}

/// How far a loop's references have turned by the time they are back at
/// the first ring. A loop that isn't flat ends up turned.
fn loop_turn(references: &[DVec3], tangents: &[DVec3], between: &[DVec3]) -> f64 {
    let (first, last) = (references[0], references.len() - 1);
    let back = carried_on(
        references[last],
        tangents[last],
        between.get(last),
        tangents[0],
    );
    (tangents[0].dot(first.cross(back))).atan2(first.dot(back))
}

/// NPR-TUB-01..03, for each of the tubes.
pub fn tube_geometry(parameters: &TubeParameters) -> Result<Mesh> {
    let p = parameters.clone().normalized();
    p.validate()?;
    let mut mesh = Mesh::default();
    let mut uvs = Vec::new();
    for (points, closed) in p.paths() {
        uvs.extend(one_tube(&mut mesh, &p, points, closed)?);
    }
    // Make UVs: walls unrolled (U around, V along); caps have no published
    // layout and are left without UVs (provisional).
    finish(mesh, p.make_uvs.then_some(uvs))
}

/// One tube through `points`. By Length spaces rings evenly along the curve
/// (a straight tube keeps its corners instead); Twist turns ring k by
/// Twist·k/(rings−1) about the curve (provisional, NPR-Q08; per ring with a
/// profile too, TP-12).
fn one_tube(
    mesh: &mut Mesh,
    p: &TubeParameters,
    points: &[DVec3],
    closed: bool,
) -> Result<Vec<Vec<Option<DVec2>>>> {
    let curve = TubeCurve::new(points, closed, p.straight);
    let spans = curve.spans();
    let mut layout = p.profile.rings(spans, p.segments as usize, closed)?;
    if p.straight {
        layout = crate::tube_paths::with_corners(layout, spans, closed);
    }
    let rings = layout.len();
    let by_length = p.by_length && !p.straight;
    let lengths = (by_length || p.taper && !closed).then(|| TubeLengths::new(&curve));
    let params: Vec<f64> = layout
        .iter()
        .map(|r| match &lengths {
            Some(l) if by_length => l.parameter_at(r.along),
            _ => r.along * spans as f64,
        })
        .collect();
    let ends = p.end_radii(closed);
    let radii = ring_radii(ends, &layout, &params, lengths.as_ref());
    let (tangents, mitres): (Vec<DVec3>, Vec<Option<Mitre>>) =
        params.iter().map(|&u| curve.frame(u)).unzip();
    // The directions of a straight tube's rows, the one closing a loop last.
    let between: Vec<DVec3> = if p.straight {
        let ends = params.iter().skip(1).copied().chain([spans as f64]);
        let middles = params.iter().zip(ends).map(|(a, b)| (a + b) / 2.);
        middles.map(|u| curve.frame(u).0).collect()
    } else {
        Vec::new()
    };
    let references = ring_references(&tangents, &between);
    let n = p.sides;
    // A ring the profile or the taper closes to nothing is one point
    // (TP-28: no zero-size cap, a deliberate difference).
    let closed_radius = ends.0.max(ends.1) * CLOSED_WIDTH;
    let closes: Vec<bool> = radii.iter().map(|r| r.abs() <= closed_radius).collect();
    let bands = if closed { rings } else { rings - 1 };
    let mut starts = Vec::with_capacity(rings);
    mesh.vertices.reserve(rings * n as usize);
    let mut twist = p.twist.to_radians();
    if closed && p.straight {
        // Shared over the loop, so it doesn't all show in the last row.
        twist -= loop_turn(&references, &tangents, &between);
    }
    let twist_steps = bands.max(1) as f64;
    for k in 0..rings {
        let (t, reference) = (tangents[k], references[k]);
        let centre = curve.eval(params[k]).0;
        starts.push(mesh.vertices.len() as u32);
        if closes[k] {
            // Between two others closed to nothing it has no polygons.
            let open_after = (k < bands).then(|| closes[(k + 1) % rings]);
            let open_before = (k > 0 || closed).then(|| closes[(k + rings - 1) % rings]);
            if [open_before, open_after].contains(&Some(false)) {
                mesh.vertices.push(centre);
            }
            continue;
        }
        let turn = twist * k as f64 / twist_steps;
        for i in 0..n {
            let angle = TAU * f64::from(i) / f64::from(n) + turn;
            let offset = rotate(reference, t, angle) * radii[k];
            let offset = mitres[k].map_or(offset, |m| m.stretched(offset));
            mesh.vertices.push(centre + offset);
        }
    }
    Ok(tube_faces(
        mesh,
        n,
        p.caps && !closed,
        &starts,
        &closes,
        bands,
    ))
}

/// A ring this share of the Radius or less is a single point.
const CLOSED_WIDTH: f64 = 1e-9;

/// The tube's caps and walls, and their UVs. Ring `k` starts at vertex
/// `starts[k]`; one that `closes` is a single point, met by triangles.
fn tube_faces(
    mesh: &mut Mesh,
    n: u32,
    caps: bool,
    starts: &[u32],
    closes: &[bool],
    bands: usize,
) -> Vec<Vec<Option<DVec2>>> {
    let rings = starts.len();
    let at = |k: usize, i: u32| {
        let k = k % rings;
        starts[k] + if closes[k] { 0 } else { i % n }
    };
    let mut uvs = Vec::new();
    let wall_uv = |i: f64, k: usize| Some(DVec2::new(i / f64::from(n), k as f64 / bands as f64));
    if caps && !closes[0] {
        mesh.faces
            .push(face((0..n).map(|i| at(0, n - i)).collect()));
        uvs.push(vec![None; n as usize]);
    }
    for k in 0..bands {
        let (low, high) = (closes[k], closes[(k + 1) % rings]);
        if low && high {
            continue;
        }
        for i in 0..n {
            let (left, right) = (f64::from(i), f64::from(i + 1));
            let middle = (left + right) / 2.;
            let mut ids = Vec::with_capacity(4);
            let mut corners = Vec::with_capacity(4);
            if low {
                ids.push(at(k, i));
                corners.push(wall_uv(middle, k));
            } else {
                ids.extend([at(k, i), at(k, i + 1)]);
                corners.extend([wall_uv(left, k), wall_uv(right, k)]);
            }
            if high {
                ids.push(at(k + 1, i));
                corners.push(wall_uv(middle, k + 1));
            } else {
                ids.extend([at(k + 1, i + 1), at(k + 1, i)]);
                corners.extend([wall_uv(right, k + 1), wall_uv(left, k + 1)]);
            }
            mesh.faces.push(face(ids));
            uvs.push(corners);
        }
    }
    if caps && !closes[rings - 1] {
        mesh.faces
            .push(face((0..n).map(|i| at(rings - 1, i)).collect()));
        uvs.push(vec![None; n as usize]);
    }
    uvs
}

/// Shape's last-used values (preset_store.rs).
pub enum ShapePreset {}
impl crate::PresetKey for ShapePreset {
    const NAME: &str = "ShapePreset";
    type Value = ShapePresets;
}
