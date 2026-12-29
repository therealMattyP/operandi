//! Which point of which mesh each pixel of a bake shows: the target's own
//! surface, or the source surface found by looking along the target's
//! normal.
use super::{BakeMeshes, BakeSetup};
use crate::RenderMesh;
use glam::{DVec2, Mat3, Vec2, Vec3, Vec4};
use operandi_core::bake::bvh::Bvh;
use operandi_core::bake::padding::DilationMap;
use operandi_core::bake::{for_each_pixel, uv_triangle_pixels};

/// Marks a pixel no triangle covers.
const EMPTY: i32 = -1;

/// One triangle's place in the UV map a bake goes into.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TargetTriangle {
    pub uvs: [DVec2; 3],
    /// How far the cage morph map moves each corner, in the world; `None`
    /// without one (the setup's distance is used).
    pub reach: Option<[Vec3; 3]>,
}

/// What a bake knows of a mesh's triangles.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BakeFaces {
    /// For a target: each triangle's place in the baked UV map, `None`
    /// where the map leaves a corner out.
    pub targets: Vec<Option<TargetTriangle>>,
    /// The material is Double Sided: a source seen from behind counts.
    pub double_sided: bool,
}

/// A point on one of the render's meshes, as a pixel shows it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Point {
    pub mesh: u32,
    pub triangle: u32,
    /// The weights of the triangle's first two corners.
    pub weights: [f32; 2],
    /// How those change per pixel: d first / dx, d first / dy,
    /// d second / dx, d second / dy (x right, y down).
    pub spread: [f32; 4],
    /// A double-sided surface seen from behind.
    pub behind: bool,
}

/// The pixels of one mesh, as Cycles reads them (`OcBake`), top row first.
#[derive(Clone, Debug, PartialEq)]
pub struct BakePoints {
    /// Index into the render's meshes.
    pub(super) mesh: u32,
    /// The triangle, or [`EMPTY`].
    pub(super) triangles: Vec<i32>,
    pub(super) weights: Vec<[f32; 2]>,
    pub(super) spread: Vec<[f32; 4]>,
}

impl BakePoints {
    /// The pixels of `points` that lie on `mesh`.
    pub(super) fn of_mesh(points: &[Option<Point>], mesh: u32) -> Self {
        let mine = |p: &Option<Point>| p.filter(|p| p.mesh == mesh);
        let of = |p| {
            mine(p).unwrap_or(Point {
                mesh,
                triangle: 0,
                weights: [0.0; 2],
                spread: [0.0; 4],
                behind: false,
            })
        };
        Self {
            mesh,
            triangles: points
                .iter()
                .map(|p| mine(p).map_or(EMPTY, |p| p.triangle as i32))
                .collect(),
            weights: points.iter().map(|p| of(p).weights).collect(),
            spread: points.iter().map(|p| of(p).spread).collect(),
        }
    }

    /// The same points, repeated `margin` pixels past the mesh's edge from
    /// the nearest pixel that shows it.
    pub(super) fn padded(&self, width: u32, height: u32, margin: u32) -> Self {
        let mut all = self.clone();
        let covered: Vec<bool> = all.triangles.iter().map(|&t| t != EMPTY).collect();
        let nearest = DilationMap::new(&covered, width, height, Some(margin));
        nearest.apply(&mut all.triangles, 1);
        nearest.apply(&mut all.weights, 1);
        nearest.apply(&mut all.spread, 1);
        all
    }

    /// The same points without their spread: Cycles spreads its samples
    /// over the pixel by it, so every sample then takes the pixel's centre.
    pub(super) fn centred(mut self) -> Self {
        self.spread.fill([0.0; 4]);
        self
    }

    /// Whether these are points of `meshes` for a picture this size: the
    /// library reads them without checking.
    pub fn fits(&self, meshes: &[RenderMesh], width: u32, height: u32) -> bool {
        let pixels = width as usize * height as usize;
        let Some(mesh) = meshes.get(self.mesh as usize) else {
            return false;
        };
        let count = mesh.triangles.len();
        self.triangles.len() == pixels
            && self.weights.len() == pixels
            && self.spread.len() == pixels
            && self
                .triangles
                .iter()
                .all(|&t| t == EMPTY || usize::try_from(t).is_ok_and(|t| t < count))
    }
}

/// The point of `meshes.rendered` each pixel of a `width` x `height` bake
/// shows; `None` where no target polygon lies, or no source surface is in
/// reach. Where UVs overlap the later polygon wins.
pub(super) fn bake_points(
    meshes: &BakeMeshes,
    setup: &BakeSetup,
    width: u32,
    height: u32,
) -> Vec<Option<Point>> {
    let mut points = target_points(meshes, setup, width, height);
    if let Some(sources) = &setup.sources {
        let targets = target_meshes(meshes, setup);
        let placed: Vec<Placed> = targets.iter().map(Placed::new).collect();
        let surfaces = SourceSurfaces::new(&meshes.rendered, &sources.items);
        for_each_pixel(&mut points, |_, point| {
            *point = point.and_then(|p| {
                let m = p.mesh as usize;
                let look = Look::at(&targets[m], &placed[m], p, sources.distance)?;
                surfaces.seen(&look)
            });
        });
    }
    points
}

/// The meshes a [`target_points`] point's `mesh` counts in.
pub(super) fn target_meshes<'a>(meshes: &'a BakeMeshes, setup: &BakeSetup) -> &'a [RenderMesh] {
    match setup.sources {
        Some(_) => &meshes.targets,
        None => &meshes.rendered,
    }
}

/// The point of the target meshes at each pixel, wherever their look comes
/// from.
pub(super) fn target_points(
    meshes: &BakeMeshes,
    setup: &BakeSetup,
    width: u32,
    height: u32,
) -> Vec<Option<Point>> {
    let targets = target_meshes(meshes, setup);
    let mut points = vec![None; width as usize * height as usize];
    for (m, mesh) in targets.iter().enumerate() {
        for (t, target) in mesh.bake.targets.iter().enumerate() {
            let Some(target) = target else { continue };
            let uvs = target.uvs.map(|uv| (uv - setup.tile_corner()).as_vec2());
            let spread = weight_spread(uvs, width, height);
            uv_triangle_pixels(uvs, width, height, |pixel, [first, second, _]| {
                points[pixel] = Some(Point {
                    mesh: m as u32,
                    triangle: t as u32,
                    weights: [first, second],
                    spread,
                    behind: false,
                });
            });
        }
    }
    points
}

/// How a UV triangle's first two corner weights change per pixel
/// (`Point::spread`).
fn weight_spread(uvs: [Vec2; 3], width: u32, height: u32) -> [f32; 4] {
    let p = uvs.map(|t| Vec2::new(t.x * width as f32, (1.0 - t.y) * height as f32));
    let area = (p[1] - p[0]).perp_dot(p[2] - p[0]);
    let first = p[2] - p[1];
    let second = p[0] - p[2];
    [-first.y, first.x, -second.y, second.x].map(|v| v / area)
}

/// A mesh's points and normal matrix in the world.
pub(super) struct Placed {
    pub positions: Vec<Vec3>,
    normals: Mat3,
    /// Its matrix mirrors it, so its triangles run the other way round.
    mirrored: bool,
}

impl Placed {
    pub fn new(mesh: &RenderMesh) -> Self {
        let turn = mesh.transform.map_or(Mat3::IDENTITY, |m| {
            let row = |r: usize| Vec3::new(m[r * 4], m[r * 4 + 1], m[r * 4 + 2]);
            Mat3::from_cols(row(0), row(1), row(2)).transpose()
        });
        let mirrored = turn.determinant() < 0.0;
        // The cofactor matrix: the inverse transpose up to its length and,
        // for a mirror, its sign. It exists for flattened items too.
        let [x, y, z] = [turn.x_axis, turn.y_axis, turn.z_axis];
        let cofactor = Mat3::from_cols(y.cross(z), z.cross(x), x.cross(y));
        Self {
            positions: mesh.world_positions().into_iter().map(Vec3::from).collect(),
            normals: if mirrored { -cofactor } else { cofactor },
            mirrored,
        }
    }

    /// The corners of triangle `t` of `mesh`, this one's mesh.
    pub fn corners(&self, mesh: &RenderMesh, t: usize) -> [Vec3; 3] {
        mesh.triangles[t].map(|v| self.positions[v as usize])
    }

    /// Where `p` of `mesh`, this one's mesh, lies.
    pub fn at(&self, mesh: &RenderMesh, p: Point) -> Vec3 {
        p.blend(self.corners(mesh, p.triangle as usize))
    }

    /// The blended shading normal of `mesh` at `p`, or the polygon's own
    /// where there is none, at unit length.
    pub fn normal(&self, mesh: &RenderMesh, p: Point) -> Option<Vec3> {
        let t = p.triangle as usize;
        let shading = mesh
            .normals
            .get(t * 3..t * 3 + 3)
            .map(|n| self.normals * p.blend([n[0], n[1], n[2]].map(Vec3::from)));
        let corners = self.corners(mesh, t);
        let flat = (corners[1] - corners[0]).cross(corners[2] - corners[0]);
        let flat = if self.mirrored { -flat } else { flat };
        shading
            .and_then(Vec3::try_normalize)
            .or_else(|| flat.try_normalize())
    }
}

impl Point {
    /// The value here of something known at the triangle's corners.
    fn blend(&self, v: [Vec3; 3]) -> Vec3 {
        let [first, second] = self.weights;
        v[0] * first + v[1] * second + v[2] * (1.0 - first - second)
    }
}

/// The line a pixel is looked along: from outside the target, through its
/// surface, to the same distance behind it.
struct Look {
    from: Vec3,
    /// Unit length.
    dir: Vec3,
    length: f32,
    /// How the point on the target moves per pixel across and down.
    step: [Vec3; 2],
}

impl Look {
    /// The line through target point `p` of `mesh`: along its cage offset,
    /// else `distance` along the shading normal. `None` with no reach.
    fn at(mesh: &RenderMesh, placed: &Placed, p: Point, distance: f64) -> Option<Self> {
        let t = p.triangle as usize;
        let corners = placed.corners(mesh, t);
        let reach = match mesh.bake.targets.get(t)?.as_ref()?.reach {
            Some(offsets) => p.blend(offsets),
            None => placed.normal(mesh, p)? * distance as f32,
        };
        let out = reach.try_normalize()?;
        let [first_x, first_y, second_x, second_y] = p.spread;
        let step = |first: f32, second: f32| {
            (corners[0] - corners[2]) * first + (corners[1] - corners[2]) * second
        };
        Some(Self {
            from: p.blend(corners) + reach,
            dir: -out,
            length: 2.0 * reach.length(),
            step: [step(first_x, second_x), step(first_y, second_y)],
        })
    }
}

/// Which side of a source triangle one of `SourceSurfaces`' is.
#[derive(Clone, Copy)]
struct Side {
    /// Its last two corners are swapped, so that it faces its side's way.
    swapped: bool,
    /// The back, of a double-sided mesh.
    behind: bool,
}

/// The source meshes' triangles, for finding what a [`Look`] sees.
struct SourceSurfaces {
    bvh: Bvh,
    /// Per triangle of `bvh`: its mesh, its index there and its side.
    from: Vec<(u32, u32, Side)>,
}

impl SourceSurfaces {
    fn new(meshes: &[RenderMesh], items: &[u64]) -> Self {
        let (mut corners, mut from) = (Vec::new(), Vec::new());
        for (m, mesh) in meshes.iter().enumerate() {
            if !items.contains(&mesh.item_id) {
                continue;
            }
            let placed = Placed::new(mesh);
            for (t, triangle) in mesh.triangles.iter().enumerate() {
                let [a, b, c] = triangle.map(|v| placed.positions[v as usize]);
                let mut add = |behind: bool| {
                    let swapped = placed.mirrored != behind;
                    corners.push(if swapped { [a, c, b] } else { [a, b, c] });
                    from.push((m as u32, t as u32, Side { swapped, behind }));
                };
                add(false);
                if mesh.bake.double_sided {
                    add(true);
                }
            }
        }
        Self {
            bvh: Bvh::new(corners),
            from,
        }
    }

    /// The first surface facing back along `look`: with several in reach
    /// that is the outermost one, and one turned away is passed through.
    fn seen(&self, look: &Look) -> Option<Point> {
        let hit = self.bvh.closest_facing(look.from, look.dir, look.length)?;
        let (mesh, triangle, side) = self.from[hit.tri as usize];
        let [a, b, c] = *self.bvh.triangle(hit.tri);
        let (b, c, at_b) = match side.swapped {
            true => (c, b, hit.v),
            false => (b, c, hit.u),
        };
        // Weights by `first (a - c) + second (b - c)`, solved for the point
        // each neighbouring pixel's line meets the triangle's plane at.
        let (ac, bc) = (a - c, b - c);
        let normal = ac.cross(bc);
        let change = |step: Vec3| {
            let on_plane = step - look.dir * (step.dot(normal) / look.dir.dot(normal));
            let scale = normal.length_squared();
            Vec2::new(
                on_plane.cross(bc).dot(normal) / scale,
                ac.cross(on_plane).dot(normal) / scale,
            )
        };
        let [x, y] = look.step.map(change);
        let spread = Vec4::new(x.x, y.x, x.y, y.y);
        Some(Point {
            mesh,
            triangle,
            weights: [1.0 - hit.u - hit.v, at_b],
            // A surface seen edge-on has no usable spread.
            spread: match spread.is_finite() {
                true => spread.to_array(),
                false => [0.0; 4],
            },
            behind: side.behind,
        })
    }
}
