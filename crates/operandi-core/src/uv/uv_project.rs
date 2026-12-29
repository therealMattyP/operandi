//! Project (E2, BEHAVIOR-UV-TOOLS §2, UVT-10..19): writes UVs by projecting
//! polygons from 3D onto a flat shape. One engine; Project and Project from
//! View are its two tools.
//!
//! - **Planar** (UVT-11): seen straight down the Axis.
//! - **Cylindrical** (UVT-12): U once round the Axis from Seam Angle, V
//!   along it; a polygon across the seam is cut so it doesn't span the tile.
//! - **Spherical** (UVT-13): U as Cylindrical, V pole to pole.
//! - **Cubic** (UVT-14): each polygon flat along the one of six directions
//!   it faces most, never mirrored.
//! - **Barycentric** (UVT-15): every polygon fills the tile by itself.
//! - **View** (UVT-19, UVE-1 §4): each point's place on screen.
//!
//! Atlas and Atlas 2 (UVT-16/17) are the xatlas port, built separately.
//!
//! Planar and Cubic Automatic fill each axis independently (UVT-331/334).
//! Cylindrical fits the selection's height in V, and Spherical uses latitude.
//! Project can measure in world or item space. Project from View uses world
//! space and keeps the screen-space aspect when fitting the result.
use crate::topology::edge_key;
use crate::uv_tools::{Axis3, target_uv_map};
use crate::{Mesh, Mode, Result, Scene};
use glam::{DMat3, DMat4, DVec2, DVec3};
use std::collections::BTreeSet;

/// UV coordinates of the tile's centre.
const TILE_CENTER: DVec2 = DVec2::splat(0.5);
/// Minimum usable length for divisors in the existing Manual and angular frames.
const MIN_FRAME_LENGTH: f64 = 1e-12;
/// Smallest Automatic frame height for angular projection.
const MIN_RADIAL_HEIGHT: f64 = 1e-9;

/// Projection Type (UVT-10 order; Atlas types come later).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ProjectionKind {
    /// UVT-330: the starting type.
    #[default]
    Planar,
    Cylindrical,
    Spherical,
    Barycentric,
    Cubic,
    /// Automatic charts, many and small (UVT-16; uv_charts.rs).
    Atlas,
    /// Automatic charts, fewer and better shaped (UVT-17).
    Atlas2,
}
impl ProjectionKind {
    /// In UVT-10 order.
    pub const ALL: [Self; 7] = [
        Self::Planar,
        Self::Cylindrical,
        Self::Spherical,
        Self::Atlas,
        Self::Barycentric,
        Self::Atlas2,
        Self::Cubic,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Planar => "Planar",
            Self::Cylindrical => "Cylindrical",
            Self::Spherical => "Spherical",
            Self::Barycentric => "Barycentric",
            Self::Cubic => "Cubic",
            Self::Atlas => "Atlas",
            Self::Atlas2 => "Atlas 2",
        }
    }
    pub fn is_atlas(self) -> bool {
        matches!(self, Self::Atlas | Self::Atlas2)
    }
    /// Whether Axis means anything for this type.
    pub fn uses_axis(self) -> bool {
        !matches!(self, Self::Barycentric | Self::Atlas | Self::Atlas2)
    }
    /// Whether Seam Angle means anything for this type.
    pub fn uses_seam(self) -> bool {
        matches!(self, Self::Cylindrical | Self::Spherical)
    }
    /// Whether Size, Center and Rotation (Settings) mean anything.
    pub fn uses_frame(self) -> bool {
        !matches!(self, Self::Barycentric | Self::Atlas | Self::Atlas2)
    }
}

/// Project's Tool Properties (UVT §2.3, in order).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ProjectOptions {
    /// The map written; an unspecified name starts at "Texture" (UVT-330).
    #[serde(skip)]
    pub uv_map: Option<String>,
    /// Allow creating the named map when the mesh does not have it.
    pub create_new_map: bool,
    /// Measure using the item's complete scene transform.
    pub world_space: bool,
    pub kind: ProjectionKind,
    /// UVT-330: Y.
    pub axis: Axis3,
    /// Settings: Automatic (false) sizes the shape to the selection's
    /// bounds; Manual (true) uses Size, Center and Rotation.
    pub manual: bool,
    pub size: DVec3,
    pub center: DVec3,
    /// Degrees about X, Y, Z (applied X, then Y, then Z).
    pub rotation: DVec3,
    /// Degrees: where Cylindrical and Spherical wrap, turned about Axis.
    pub seam_angle: f64,
    /// Atlas types (UVT §2.3): Relative Gap Size, segment borders,
    /// Orientation, Atlas 2's Segments and Iterations.
    pub atlas: crate::uv_charts::AtlasChartOptions,
}
impl Default for ProjectOptions {
    fn default() -> Self {
        // UVT-330 defaults shown in the existing Tool Properties rows (UIC-117).
        const ATLAS_SEGMENTS: u32 = 6;
        const ATLAS_ITERATIONS: u32 = 2;
        Self {
            uv_map: Some(crate::user_defaults::texture_map()),
            create_new_map: true,
            world_space: true,
            kind: ProjectionKind::Planar,
            axis: Axis3::Y,
            manual: false,
            size: DVec3::ONE,
            center: DVec3::ZERO,
            rotation: DVec3::ZERO,
            seam_angle: 0.,
            atlas: crate::uv_charts::AtlasChartOptions {
                orientation: true,
                segments: ATLAS_SEGMENTS,
                iterations: ATLAS_ITERATIONS,
                ..Default::default()
            },
        }
    }
}
impl ProjectOptions {
    pub fn validate(&self) -> Result<()> {
        if !self.size.is_finite() || self.size.min_element() <= MIN_FRAME_LENGTH {
            return Err("Project Size must be more than zero on every axis".into());
        }
        if !self.center.is_finite() || !self.rotation.is_finite() || !self.seam_angle.is_finite() {
            return Err("Project Center, Rotation and Seam Angle must be numbers".into());
        }
        Ok(())
    }
}

/// Project from View's options (UVT-19). `view` is where the last click
/// was made; until then the tool has nothing to project.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ViewProjectOptions {
    #[serde(skip)]
    pub uv_map: Option<String>,
    /// Fit the result into the 0–1 tile (on, build guess).
    pub auto_scale: bool,
    /// Leave out polygons facing away from the view (off, build guess).
    pub hidden_face: bool,
    #[serde(skip)]
    pub view: Option<ViewFrame>,
}
impl Default for ViewProjectOptions {
    fn default() -> Self {
        Self {
            uv_map: None,
            auto_scale: true,
            hidden_face: false,
            view: None,
        }
    }
}

/// The view a Project from View click was made in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewFrame {
    /// World point → the view's screen, x right and y up, the view's
    /// height spanning −1..1 (so its width spans more on a wide view and a
    /// round thing stays round). `project_point3` divides by depth.
    pub matrix: DMat4,
    /// The eye (perspective) or `None` for an orthographic view.
    pub eye: Option<DVec3>,
    /// The direction the view looks.
    pub forward: DVec3,
}

/// The polygons a UV tool writes (UVT-02, UVT-10): the selected polygons;
/// in Edge and Vertex mode those whose corners are all selected; all
/// visible polygons when nothing is selected. Hidden polygons and
/// polylines never.
pub fn target_faces(scene: &Scene) -> Result<Vec<u32>> {
    let item = scene.active().ok_or("Select a mesh")?;
    let mesh = &item.mesh;
    let hidden = crate::Protection::of(mesh, &item.elements)
        .map(|p| p.face_hidden)
        .unwrap_or_default();
    let usable = |f: usize| !hidden.get(f).copied().unwrap_or(false) && !mesh.is_polyline(f);
    let s = &scene.selection;
    let chosen: Option<Vec<u32>> = match s.mode {
        Mode::Polygon if !s.faces.is_empty() => Some(s.faces.to_vec()),
        Mode::Vertex if !s.vertices.is_empty() => {
            let on: BTreeSet<u32> = s.vertices.iter().copied().collect();
            Some(
                (0..mesh.faces.len() as u32)
                    .filter(|&f| {
                        mesh.faces[f as usize]
                            .vertices
                            .iter()
                            .all(|v| on.contains(v))
                    })
                    .collect(),
            )
        }
        Mode::Edge if !s.edges.is_empty() => {
            let on: BTreeSet<(u32, u32)> = s.edges.iter().map(|&(a, b)| edge_key(a, b)).collect();
            Some(
                (0..mesh.faces.len() as u32)
                    .filter(|&f| {
                        let v = &mesh.faces[f as usize].vertices;
                        (0..v.len()).all(|i| on.contains(&edge_key(v[i], v[(i + 1) % v.len()])))
                    })
                    .collect(),
            )
        }
        _ => None,
    };
    let faces: Vec<u32> = match chosen {
        Some(list) => list
            .into_iter()
            .filter(|&f| (f as usize) < mesh.faces.len() && usable(f as usize))
            .collect(),
        None => (0..mesh.faces.len() as u32)
            .filter(|&f| usable(f as usize))
            .collect(),
    };
    if faces.is_empty() {
        return Err("No visible polygons to project".into());
    }
    Ok(faces)
}

/// (U origin, up, U quarter turn) for the angular projections.
fn axis_frame(axis: Axis3) -> (DVec3, DVec3, DVec3) {
    match axis {
        Axis3::X => (DVec3::Y, DVec3::X, DVec3::Z),
        // UVT-332: U starts at −Z and increases toward −X.
        Axis3::Y => (DVec3::NEG_Z, DVec3::Y, DVec3::NEG_X),
        Axis3::Z => (DVec3::X, DVec3::Z, DVec3::Y),
    }
}

/// Planar U and V. UVT-332 specifies +X and +Z for Axis Y.
fn planar(p: DVec3, axis: Axis3) -> DVec2 {
    match axis {
        Axis3::X => DVec2::new(-p.z, p.y),
        Axis3::Y => DVec2::new(p.x, p.z),
        Axis3::Z => DVec2::new(p.x, p.y),
    }
}

fn rotation(degrees: DVec3) -> DMat3 {
    let r = degrees * (std::f64::consts::PI / 180.);
    DMat3::from_rotation_z(r.z) * DMat3::from_rotation_y(r.y) * DMat3::from_rotation_x(r.x)
}

/// Bounds of `points`.
fn bounds(points: impl Iterator<Item = DVec3>) -> (DVec3, DVec3) {
    points.fold((DVec3::MAX, DVec3::MIN), |(lo, hi), p| {
        (lo.min(p), hi.max(p))
    })
}

/// Writes `uvs` (one row per entry of `faces`) into `map` of a copy of
/// `mesh`, making the map when missing (UVT-01). Other polygons keep theirs.
pub(crate) fn write_rows(
    mesh: &Mesh,
    map: &str,
    faces: &[u32],
    uvs: &[Vec<DVec2>],
) -> Result<Mesh> {
    let mut out = mesh.clone();
    let rows = out.uv_maps.entry(map.to_owned()).or_insert_with(|| {
        mesh.faces
            .iter()
            .map(|f| vec![None; f.vertices.len()])
            .collect()
    });
    for (&f, row) in faces.iter().zip(uvs) {
        if row.iter().any(|p| !p.is_finite()) {
            return Err("Projected UVs must be numbers".into());
        }
        rows[f as usize] = row.iter().map(|&p| Some(p)).collect();
    }
    out.attributes.point_uvs.remove(map);
    if out.attributes.uv_records.contains_key(map) {
        let records = crate::corner_uv::records_from_uvs(&out.faces, &out.uv_maps[map]);
        out.attributes.uv_records.insert(map.to_owned(), records);
    }
    if out.attributes.current_uv_map.is_none() {
        out.attributes.current_uv_map = Some(map.to_owned());
    }
    Ok(out)
}

/// Scale and move `rows` so their bounds' longer side spans 0..1 from the
/// tile's lower-left corner, keeping the view's aspect (UVT-19).
fn fit_keep_aspect(rows: &mut [Vec<DVec2>]) {
    let (lo, hi) = rows
        .iter()
        .flatten()
        .fold((DVec2::MAX, DVec2::MIN), |(lo, hi), &p| {
            (lo.min(p), hi.max(p))
        });
    let span = (hi - lo).max_element();
    if span.is_nan() || span <= MIN_FRAME_LENGTH {
        return;
    }
    for p in rows.iter_mut().flatten() {
        *p = (*p - lo) / span;
    }
}

/// Keep a polygon crossing the seam continuous on the low side (UVT-332).
fn unwrap_seam(row: &mut [DVec2]) {
    const HALF_TURN: f64 = 0.5;
    let (lo, hi) = row.iter().fold((f64::MAX, f64::MIN), |(lo, hi), p| {
        (lo.min(p.x), hi.max(p.x))
    });
    if hi - lo > HALF_TURN {
        for p in row.iter_mut() {
            if p.x >= HALF_TURN {
                p.x -= 1.;
            }
        }
    }
}

/// The projection of `faces` of the scene's active mesh into its map.
pub fn project_mesh(scene: &Scene, faces: &[u32], o: &ProjectOptions) -> Result<Mesh> {
    o.validate()?;
    let item = scene.active().ok_or("Select a mesh")?;
    let mesh: &Mesh = &item.mesh;
    if faces.is_empty() {
        return Err("No visible polygons to project".into());
    }
    if faces.iter().any(|&f| f as usize >= mesh.faces.len()) {
        return Err("A polygon to project no longer exists".into());
    }
    let Some(map) = project_map(mesh, o) else {
        return Ok(mesh.clone());
    };
    let transform = if o.world_space {
        scene.world_matrix(item.id)?
    } else {
        DMat4::IDENTITY
    };
    let space = ProjectionSpace::new(mesh, transform);
    let frame = || projection_frame(&space, faces, o);
    let rows = match o.kind {
        ProjectionKind::Planar => project_planar_rows(&space, faces, o, &frame()),
        ProjectionKind::Cylindrical | ProjectionKind::Spherical => {
            project_radial_rows(&space, faces, o, &frame())
        }
        ProjectionKind::Cubic => project_cubic_rows(&space, faces, o, &frame()),
        ProjectionKind::Barycentric => faces.iter().map(|&f| barycentric(&space, f)).collect(),
        ProjectionKind::Atlas | ProjectionKind::Atlas2 => project_atlas_rows(&space, faces, o)?,
    };
    let mut out = write_rows(mesh, &map, faces, &rows)?;
    out.attributes.current_uv_map = Some(map);
    out.validate()?;
    Ok(out)
}

fn project_map(mesh: &Mesh, o: &ProjectOptions) -> Option<String> {
    let default = crate::user_defaults::texture_map();
    let name = o.uv_map.as_deref().unwrap_or(&default);
    if o.create_new_map || mesh.uv_maps.contains_key(name) {
        return Some(name.to_owned());
    }
    // Match Create UV Map: with creation off, a missing name uses the
    // current map when there is one.
    (!mesh.uv_maps.is_empty()).then(|| target_uv_map(mesh, None))
}

struct ProjectionSpace<'a> {
    mesh: &'a Mesh,
    transform: DMat4,
    normal_transform: DMat3,
}

impl<'a> ProjectionSpace<'a> {
    fn new(mesh: &'a Mesh, transform: DMat4) -> Self {
        let DMat3 {
            x_axis,
            y_axis,
            z_axis,
        } = DMat3::from_mat4(transform);
        // Cofactors transform oriented polygon normals, including through
        // reflected or flattened items.
        let normal_transform = DMat3::from_cols(
            y_axis.cross(z_axis),
            z_axis.cross(x_axis),
            x_axis.cross(y_axis),
        );
        Self {
            mesh,
            transform,
            normal_transform,
        }
    }

    fn corners(&self, face: u32) -> impl Iterator<Item = DVec3> + '_ {
        self.mesh.faces[face as usize].vertices.iter().map(|&v| {
            self.transform
                .transform_point3(self.mesh.vertices[v as usize])
        })
    }

    fn normal(&self, face: u32) -> DVec3 {
        self.normal_transform * self.mesh.normal(face as usize)
    }
}

struct ProjectionFrame {
    centre: DVec3,
    size: DVec3,
    turn: DMat3,
}

impl ProjectionFrame {
    fn local(&self, p: DVec3) -> DVec3 {
        self.turn.transpose() * (p - self.centre)
    }
}

fn projection_frame(
    space: &ProjectionSpace<'_>,
    faces: &[u32],
    o: &ProjectOptions,
) -> ProjectionFrame {
    // Manual uses its own frame. Automatic derives one from the selection's bounds.
    if o.manual {
        ProjectionFrame {
            centre: o.center,
            size: o.size,
            turn: rotation(o.rotation),
        }
    } else {
        let (lo, hi) = bounds(faces.iter().flat_map(|&f| space.corners(f)));
        ProjectionFrame {
            centre: lo + (hi - lo) * 0.5,
            size: hi - lo,
            turn: DMat3::IDENTITY,
        }
    }
}

/// Use each nonzero span independently. An edge-on projection lands at
/// the middle of the tile on the collapsed axis.
fn projection_divisor(span: DVec2) -> DVec2 {
    span.map(|s| if s == 0. { 1. } else { s })
}

fn project_planar_rows(
    space: &ProjectionSpace<'_>,
    faces: &[u32],
    o: &ProjectOptions,
    frame: &ProjectionFrame,
) -> Vec<Vec<DVec2>> {
    let span = projection_divisor(planar(frame.size, o.axis).abs());
    faces
        .iter()
        .map(|&f| {
            space
                .corners(f)
                .map(|p| planar(frame.local(p), o.axis) / span + TILE_CENTER)
                .collect()
        })
        .collect()
}

fn project_radial_rows(
    space: &ProjectionSpace<'_>,
    faces: &[u32],
    o: &ProjectOptions,
    frame: &ProjectionFrame,
) -> Vec<Vec<DVec2>> {
    let mut rows: Vec<Vec<DVec2>> = Vec::with_capacity(faces.len());
    let seam = o.seam_angle.to_radians();
    let tau = std::f64::consts::TAU;
    let (a, up, b) = axis_frame(o.axis);
    let min_height = if o.manual {
        MIN_FRAME_LENGTH
    } else {
        MIN_RADIAL_HEIGHT
    };
    let height = frame.size.dot(up).abs().max(min_height);
    for &f in faces {
        let pts: Vec<DVec3> = space.corners(f).map(|p| frame.local(p)).collect();
        // Corners on the axis take the polygon's own direction.
        let mid = pts.iter().sum::<DVec3>() / pts.len().max(1) as f64;
        let angle_of = |p: DVec3| {
            let q = if (p - up * p.dot(up)).length() < MIN_RADIAL_HEIGHT {
                mid
            } else {
                p
            };
            let ang = q.dot(b).atan2(q.dot(a)) - seam;
            (ang / tau).rem_euclid(1.)
        };
        let mut row: Vec<DVec2> = pts
            .iter()
            .map(|&p| {
                let v = if o.kind == ProjectionKind::Cylindrical {
                    p.dot(up) / height + 0.5
                } else {
                    let r = p.length().max(MIN_FRAME_LENGTH);
                    (p.dot(up) / r).clamp(-1., 1.).asin() / std::f64::consts::PI + 0.5
                };
                DVec2::new(angle_of(p), v)
            })
            .collect();
        unwrap_seam(&mut row);
        rows.push(row);
    }
    rows
}

/// UVT-334: choose the closest of six faces and keep its outward winding.
fn cubic(p: DVec3, axis: usize, positive: bool) -> DVec2 {
    match (axis, positive) {
        (0, true) => DVec2::new(-p.z, p.y),
        (0, false) => DVec2::new(p.z, p.y),
        (1, true) => DVec2::new(-p.x, p.z),
        (1, false) => DVec2::new(p.x, p.z),
        (_, true) => DVec2::new(p.x, p.y),
        (_, false) => DVec2::new(-p.x, p.y),
    }
}

fn project_cubic_rows(
    space: &ProjectionSpace<'_>,
    faces: &[u32],
    o: &ProjectOptions,
    frame: &ProjectionFrame,
) -> Vec<Vec<DVec2>> {
    faces
        .iter()
        .map(|&f| {
            let normal = frame.turn.transpose() * space.normal(f);
            let axis = normal.abs().max_position();
            let positive = normal[axis] >= 0.;
            let span = if o.manual {
                DVec2::splat(frame.size.max_element())
            } else {
                // Every direction takes its two spans from the same 3D box.
                projection_divisor(cubic(frame.size, axis, positive).abs())
            };
            space
                .corners(f)
                .map(|p| cubic(frame.local(p), axis, positive) / span + TILE_CENTER)
                .collect()
        })
        .collect()
}

fn project_atlas_rows(
    space: &ProjectionSpace<'_>,
    faces: &[u32],
    o: &ProjectOptions,
) -> Result<Vec<Vec<DVec2>>> {
    let o2 = crate::uv_charts::AtlasChartOptions {
        fewer: o.kind == ProjectionKind::Atlas2,
        ..o.atlas
    };
    // Pack the charts alone (other polygons aren't obstacles: they
    // keep their UVs and may overlap), at one scale.
    let mut temp = Mesh {
        vertices: space.mesh.vertices.clone(),
        faces: space.mesh.faces.clone(),
        ..Default::default()
    };
    if space.transform != DMat4::IDENTITY {
        for p in &mut temp.vertices {
            *p = space.transform.transform_point3(*p);
        }
    }
    let charted = crate::uv_charts::atlas_uvs(&temp, faces, &o2)?;
    let mut temp_rows: Vec<Vec<Option<DVec2>>> = temp
        .faces
        .iter()
        .map(|f| vec![None; f.vertices.len()])
        .collect();
    for (&f, row) in faces.iter().zip(&charted) {
        temp_rows[f as usize] = row.iter().map(|&p| Some(p)).collect();
    }
    temp.uv_maps.insert("Atlas".into(), temp_rows);
    let packed = crate::uv_tools::pack_mesh(
        &temp,
        "Atlas",
        &[],
        &[],
        &crate::uv_tools::PackOptions {
            stretch: false,
            orient: o.kind == ProjectionKind::Atlas2,
            gaps: o2.relative_gap,
            // UVA-P04: charts pack by their boxes, so the live tool
            // stays quick (the shape packer's search is many
            // times slower on hundreds of charts).
            bounding_box: true,
            ..Default::default()
        },
    )?;
    let packed = &packed.uv_maps["Atlas"];
    Ok(faces
        .iter()
        .map(|&f| {
            packed[f as usize]
                .iter()
                .map(|p| p.unwrap_or_default())
                .collect()
        })
        .collect())
}

/// UVT-333: quads take the tile corners. Other polygons flatten onto
/// their own plane and scale uniformly, preserving their proportions.
fn barycentric(space: &ProjectionSpace<'_>, face: u32) -> Vec<DVec2> {
    let count = space.mesh.faces[face as usize].vertices.len();
    if count == 4 {
        return vec![DVec2::ZERO, DVec2::X, DVec2::ONE, DVec2::Y];
    }

    let origin = space.corners(face).next().unwrap_or_default();
    let offsets = || space.corners(face).map(|p| p - origin);
    let normal = space.normal(face).normalize_or_zero();
    let in_plane = |p: DVec3| p - normal * p.dot(normal);
    if count == 3 {
        // Provisional (UVT-Q33): first edge along +U, with a centred UV box.
        let u = offsets()
            .nth(1)
            .map(in_plane)
            .unwrap_or_default()
            .normalize_or_zero();
        let v = normal.cross(u);
        let mut row: Vec<_> = offsets().map(|p| DVec2::new(p.dot(u), p.dot(v))).collect();
        centre_triangle(&mut row);
        return row;
    }

    let centre = offsets().sum::<DVec3>() / count as f64;
    // The first corner points up from the centre, with the farthest
    // corner on the inscribed circle (the whole ring for a regular n-gon).
    let v = in_plane(-centre)
        .try_normalize()
        .or_else(|| offsets().find_map(|p| in_plane(p - centre).try_normalize()))
        .unwrap_or_default();
    let u = v.cross(normal);
    let mut row: Vec<_> = offsets()
        .map(|p| {
            let p = p - centre;
            DVec2::new(p.dot(u), p.dot(v))
        })
        .collect();
    let radius = row.iter().map(|p| p.length()).fold(0., f64::max);
    let radius = if radius == 0. { 1. } else { radius };
    for p in &mut row {
        *p = *p / radius * TILE_CENTER.x + TILE_CENTER;
    }
    row
}

fn centre_triangle(row: &mut [DVec2]) {
    let (lo, hi) = row.iter().fold((DVec2::MAX, DVec2::MIN), |(lo, hi), &p| {
        (lo.min(p), hi.max(p))
    });
    let span = (hi - lo).max_element();
    let span = if span == 0. { 1. } else { span };
    let centre = lo + (hi - lo) * 0.5;
    for p in row {
        *p = (*p - centre) / span + TILE_CENTER;
    }
}

/// Project from View (UVT-19): each corner's place in the clicked view.
pub fn view_project_mesh(scene: &Scene, faces: &[u32], o: &ViewProjectOptions) -> Result<Mesh> {
    let view = o.view.ok_or("Click in a 3D view to project from it")?;
    let item = scene.active().ok_or("Select a mesh")?;
    let mesh = &item.mesh;
    let world = scene.world_matrix(item.id)?;
    let map = crate::uv_tools::target_uv_map(mesh, o.uv_map.as_deref());
    let normal_matrix = DMat3::from_mat4(world).inverse().transpose();
    let mut kept = Vec::new();
    let mut rows = Vec::new();
    for &f in faces {
        let face = &mesh.faces[f as usize];
        let pts: Vec<DVec3> = face
            .vertices
            .iter()
            .map(|&v| world.transform_point3(mesh.vertices[v as usize]))
            .collect();
        if o.hidden_face {
            let n = normal_matrix * mesh.normal(f as usize);
            let mid = pts.iter().sum::<DVec3>() / pts.len().max(1) as f64;
            let towards = view.eye.map_or(-view.forward, |eye| eye - mid);
            if n.dot(towards) <= 0. {
                continue;
            }
        }
        let row: Vec<DVec2> = pts
            .iter()
            .map(|&p| {
                let q = view.matrix.project_point3(p);
                // The view's height is the tile; its middle the tile's.
                DVec2::new((q.x + 1.) * 0.5, (q.y + 1.) * 0.5)
            })
            .collect();
        kept.push(f);
        rows.push(row);
    }
    if kept.is_empty() {
        return Err("Every polygon faces away from this view".into());
    }
    if o.auto_scale {
        fit_keep_aspect(&mut rows);
    }
    let out = write_rows(mesh, &map, &kept, &rows)?;
    out.validate()?;
    Ok(out)
}
