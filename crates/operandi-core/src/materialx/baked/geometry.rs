//! The polygons a picture is baked into, and those that stop its rays, as
//! a render has them (operandi-cycles `scene_meshes`, `item_surfaces`).
use super::{Digest, Unbaked};
use crate::bake::{BakeMesh, bvh::Bvh, uv_triangle_pixels};
use crate::shader_eval::{Context, Principled};
use crate::shader_tree::ShaderTree;
use crate::texture_locator::{IMPLICIT_UV_MAP, implicit_uv};
use crate::{Item, Mesh, Scene, subdivision};
use glam::{DMat3, DMat4, DVec3, Vec2, Vec3};
use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

/// How far past the edge of the 0..1 square a UV may lie: rounding.
const UV_OVER: f32 = 1e-4;
/// The share of the surface that may have no place in the UVs (or of the
/// texels, more than one polygon) before a picture would show it: slivers.
const STRAY_SHARE: f32 = 1e-3;
/// How far inside a UV triangle, in pixels, a pixel's middle is in it
/// alone: nearer its edge the neighbour may have it too.
const INSIDE_PIXELS: f32 = 0.05;

/// The scene round the item being baked.
pub(super) struct Geometry<'a> {
    scene: &'a Scene,
    tree: Cow<'a, ShaderTree>,
    item: Option<u64>,
    /// The surface the target's polygons have.
    surface: Principled,
    target: Option<Result<Rc<Target>, Unbaked>>,
    /// By which rays they stop: what [`Occluders::gather`] took.
    occluders: Vec<((bool, u32), Rc<Occluders>)>,
    /// Shapes of Instancer copies, by mesh and prototype.
    shapes: HashMap<(u64, u64), Rc<Shape>>,
}

/// The polygons baked into, placed in the world with `centre` at the
/// origin (so far-off items keep their detail in 32-bit numbers).
pub(super) struct Target {
    pub triangles: Vec<[Vec3; 3]>,
    pub normals: Vec<[Vec3; 3]>,
    pub uvs: Vec<Option<[Vec2; 3]>>,
    pub centre: DVec3,
    /// The item's triangles of other surfaces, as far as they cast shadows.
    rest: Vec<[Vec3; 3]>,
    /// Corners of the box round it.
    pub bounds: [Vec3; 2],
    pub digest: Digest,
}

/// What stops a target's rays.
pub(super) struct Occluders {
    /// The target's own triangles first, then the others.
    triangles: Vec<[Vec3; 3]>,
    /// Whether the target's own do.
    pub own: bool,
    pub digest: Digest,
}

/// An item's polygons as triangles in its own space.
struct Shape {
    triangles: Vec<[DVec3; 3]>,
    /// Per triangle, the polygon it is of.
    faces: Vec<u32>,
    /// Per triangle, its corners in the polygon.
    corners: Vec<[usize; 3]>,
    /// Per polygon, its surface in `surfaces`.
    surface_of: Vec<usize>,
    surfaces: Vec<Principled>,
}

/// An item's mesh at its render subdivision level, and the cage polygon
/// each polygon comes from.
fn render_mesh(item: &Item) -> (Cow<'_, Mesh>, Option<Vec<usize>>) {
    let cage: &Mesh = &item.mesh;
    if subdivision::has_smooth(cage) {
        let mut s = item.subdivision.clone().unwrap_or_default();
        s.subdivision_level = s.subdivision_render_level;
        s.catmull_clark_level = s.catmull_clark_render_level;
        if let Ok((mesh, sources, _)) = subdivision::display_surface_edges(cage, &s) {
            return (Cow::Owned(mesh), Some(sources));
        }
    }
    (Cow::Borrowed(cage), None)
}

/// The shading normal at every polygon corner, in the mesh's own space: the
/// viewport's; on subdivided polygons the average round the point, and flat
/// on a material without smoothing.
fn corner_normals(
    scene: &Scene,
    cage: &Mesh,
    mesh: &Mesh,
    sources: Option<&[usize]>,
) -> Vec<Vec<DVec3>> {
    let mut out = crate::shading::mesh_corner_normals(mesh, &scene.smoothing);
    let flat: Vec<DVec3> = (0..mesh.faces.len())
        .map(|f| mesh.normal(f).normalize_or_zero())
        .collect();
    let around = mesh.point_faces();
    for (f, face) in mesh.faces.iter().enumerate() {
        if !sources.is_some_and(|s| subdivision::is_smooth_polygon(cage, s[f])) {
            if scene.material(&face.material).is_some_and(|m| !m.smoothing) {
                out[f].fill(flat[f]);
            }
            continue;
        }
        for (corner, &v) in face.vertices.iter().enumerate() {
            let sum: DVec3 = around.of(v).iter().map(|&g| flat[g as usize]).sum();
            out[f][corner] = sum.normalize_or(flat[f]);
        }
    }
    out
}

/// A copy's prototype: what its materials and item masks go by.
fn shaded_as(item: &Item) -> u64 {
    match crate::replicator::copy_replicator(item.id) {
        Some(_) => item.instance_of.unwrap_or(item.id),
        None => item.id,
    }
}

/// The surface of each polygon of `mesh`, as a render groups them: by
/// material tag, part and the selection sets of the cage polygon.
fn surfaces(
    scene: &Scene,
    tree: &ShaderTree,
    item: &Item,
    mesh: &Mesh,
    sources: Option<&[usize]>,
) -> (Vec<usize>, Vec<Principled>) {
    let shade_id = shaded_as(item);
    let ancestors = scene.item_ancestors(shade_id);
    let locators = scene.locator_frames(item.id);
    let mut sets: Vec<Vec<&str>> = vec![Vec::new(); item.mesh.faces.len()];
    for (name, faces) in &item.mesh.attributes.polygon_sets {
        for &f in faces {
            if let Some(list) = sets.get_mut(f as usize) {
                list.push(name.as_str());
            }
        }
    }
    let mut known: HashMap<(&str, Option<&str>, &[&str]), usize> = HashMap::new();
    let mut found: Vec<Principled> = Vec::new();
    let mut of = Vec::with_capacity(mesh.faces.len());
    for (f, face) in mesh.faces.iter().enumerate() {
        let source = sources.map_or(f, |s| s[f]);
        let key = (
            face.material.as_str(),
            face.part.as_deref(),
            sets.get(source).map_or(&[][..], Vec::as_slice),
        );
        let surface = *known.entry(key).or_insert_with(|| {
            let ctx = Context {
                item: shade_id,
                ancestors: &ancestors,
                material: key.0,
                part: key.1,
                sets: key.2,
                locators: &locators,
            };
            let p = tree.evaluate(&ctx).principled();
            found.iter().position(|q| *q == p).unwrap_or_else(|| {
                found.push(p);
                found.len() - 1
            })
        });
        of.push(surface);
    }
    (of, found)
}

/// `p` as far as it tells polygons apart: a render may have been asked for
/// material values too, and drops a normal map on a mesh without UVs.
fn told_apart(p: &Principled) -> Principled {
    let mut p = p.normalized().without_uvs();
    p.values.clear();
    p
}

impl Shape {
    fn new(
        scene: &Scene,
        tree: &ShaderTree,
        item: &Item,
        mesh: &Mesh,
        sources: Option<&[usize]>,
    ) -> Self {
        let (surface_of, surfaces) = surfaces(scene, tree, item, mesh, sources);
        let mut out = Self {
            triangles: Vec::new(),
            faces: Vec::new(),
            corners: Vec::new(),
            surface_of,
            surfaces,
        };
        for (f, face) in mesh.faces.iter().enumerate() {
            // Polylines and polygons without a surface have no triangles.
            for t in mesh.surface_triangles(f).unwrap_or_default() {
                let place = |c: usize| mesh.vertices[face.vertices[c] as usize];
                out.triangles.push(t.map(place));
                out.faces.push(f as u32);
                out.corners.push(t);
            }
        }
        out
    }
    fn surface(&self, triangle: usize) -> usize {
        self.surface_of[self.faces[triangle] as usize]
    }
}

impl<'a> Geometry<'a> {
    pub fn new(scene: &'a Scene, item: Option<u64>, p: &Principled) -> Self {
        Self {
            scene,
            tree: scene.shading_tree(),
            item,
            surface: told_apart(p),
            target: None,
            occluders: Vec::new(),
            shapes: HashMap::new(),
        }
    }

    pub fn tree(&self) -> &ShaderTree {
        &self.tree
    }

    /// Whether copies of the item (Mesh Instances) show its surface too.
    pub fn has_copies(&self) -> bool {
        let copies = |i: &Item| i.instance_of.is_some() && i.instance_of == self.item;
        self.scene.items.iter().any(copies)
    }

    /// Whether Displacement moves the surface in renders.
    pub fn is_displaced(&self) -> bool {
        self.surface.displacement.is_some()
    }

    fn casts_shadows(&self) -> bool {
        self.surface.shader.cast_shadows
    }

    /// The polygons of the item with this surface, and their UVs in `map`
    /// (the mesh's usual one when `None`), worked out once.
    pub fn target(&mut self, map: Option<&str>) -> Result<Rc<Target>, Unbaked> {
        if let Some(known) = &self.target {
            return known.clone();
        }
        let made = self.make_target(map).map(Rc::new);
        self.target = Some(made.clone());
        made
    }

    fn make_target(&self, map: Option<&str>) -> Result<Target, Unbaked> {
        let item = self
            .item
            .and_then(|id| self.scene.item(id))
            .filter(|i| i.is_mesh())
            .ok_or("Occlusion and Stitch Holes need a mesh item to bake for")?;
        let (mesh, sources) = render_mesh(item);
        let shape = Shape::new(self.scene, &self.tree, item, &mesh, sources.as_deref());
        let own = self.own_surface(&shape);
        let normals = corner_normals(self.scene, &item.mesh, &mesh, sources.as_deref());
        let world = self.scene.world_matrix(item.id)?;
        // Normals keep their side of the surface through any scaling.
        let turn = DMat3::from_mat4(world).inverse().transpose();
        let uvs = Uvs::new(&mesh, map);
        let (mut placed, mut rest) = (Vec::new(), Vec::new());
        let (mut tri_normals, mut tri_uvs) = (Vec::new(), Vec::new());
        for (t, triangle) in shape.triangles.iter().enumerate() {
            let triangle = triangle.map(|p| world.transform_point3(p));
            let surface = shape.surface(t);
            if own.is_some_and(|s| s != surface) {
                if shape.surfaces[surface].shader.cast_shadows {
                    rest.push(triangle);
                }
                continue;
            }
            let (f, corners) = (shape.faces[t] as usize, shape.corners[t]);
            placed.push(triangle);
            tri_normals.push(corners.map(|c| (turn * normals[f][c]).normalize_or_zero().as_vec3()));
            tri_uvs.push(uvs.triangle(f, corners));
        }
        let centre =
            middle(&placed).ok_or_else(|| format!("{} has no polygons to bake", item.name))?;
        let moved = |t: &[DVec3; 3]| t.map(|p| (p - centre).as_vec3());
        let triangles: Vec<[Vec3; 3]> = placed.iter().map(moved).collect();
        let bounds = bounds_of(triangles.iter().flatten().copied());
        let mut digest = Digest::new("target");
        for ((t, n), uv) in triangles.iter().zip(&tri_normals).zip(&tri_uvs) {
            hash_triangle(&mut digest, t);
            hash_triangle(&mut digest, n);
            let uv = uv.map_or([f32::NAN; 6], |[a, b, c]| [a.x, a.y, b.x, b.y, c.x, c.y]);
            digest.numbers(&uv);
        }
        let target = Target {
            triangles,
            normals: tri_normals,
            uvs: tri_uvs,
            centre,
            rest: rest.iter().map(moved).collect(),
            bounds,
            digest,
        };
        target.check_uvs(&item.name, map)?;
        Ok(target)
    }

    /// Which of the shape's surfaces is the one being baked; `None` (all of
    /// them) when the caller's is none of the item's, for example already
    /// changed on its way here.
    fn own_surface(&self, shape: &Shape) -> Option<usize> {
        let mut all = shape.surfaces.iter();
        all.position(|p| told_apart(p) == self.surface)
    }

    /// What stops the target's rays within `reach` metres: with
    /// `same_surface` its own polygons, else everything a render shows that
    /// casts shadows.
    pub fn occluders(
        &mut self,
        target: &Target,
        same_surface: bool,
        reach: f32,
    ) -> Result<Rc<Occluders>, Unbaked> {
        let key = (same_surface, reach.to_bits());
        if let Some((_, known)) = self.occluders.iter().find(|(k, _)| *k == key) {
            return Ok(known.clone());
        }
        let mut triangles = target.triangles.clone();
        if !same_surface {
            self.gather(target, reach, &mut triangles)?;
        }
        let own = same_surface || self.casts_shadows();
        let mut digest = Digest::new("occluders");
        digest.word(u64::from(own));
        for t in &triangles[target.triangles.len()..] {
            hash_triangle(&mut digest, t);
        }
        let made = Rc::new(Occluders {
            triangles,
            own,
            digest,
        });
        self.occluders.push((key, made.clone()));
        Ok(made)
    }

    /// Adds the rendered triangles near `target` that aren't its own.
    fn gather(
        &mut self,
        target: &Target,
        reach: f32,
        out: &mut Vec<[Vec3; 3]>,
    ) -> Result<(), Unbaked> {
        let scene = self.scene;
        let glowing = mesh_light_prototypes(scene);
        let near = |b: [Vec3; 2]| gap(target.bounds, b) <= reach;
        out.extend(target.rest.iter().filter(|t| near(bounds_of(**t))));
        let rendered = |i: &&Item| {
            Some(i.id) != self.item
                && i.is_mesh()
                && !i.mesh.faces.is_empty()
                && scene.shows(i)
                && !glowing.contains(&i.id)
                && !crate::muscle::hidden_in_render(i)
        };
        for item in scene.items.iter().filter(rendered).collect::<Vec<_>>() {
            let world: DMat4 = scene.world_matrix(item.id)?;
            let place = |p: DVec3| (world.transform_point3(p) - target.centre).as_vec3();
            // Subdividing keeps inside the cage.
            let cage = item.mesh.bounds().map(|(lo, hi)| {
                let corner = |k: usize| {
                    let pick = |axis: usize| if k >> axis & 1 == 0 { lo } else { hi }[axis];
                    place(DVec3::new(pick(0), pick(1), pick(2)))
                };
                bounds_of((0..8).map(corner))
            });
            if !cage.is_some_and(near) {
                continue;
            }
            let shape = self.shape(item);
            for (t, triangle) in shape.triangles.iter().enumerate() {
                if !shape.surfaces[shape.surface(t)].shader.cast_shadows {
                    continue;
                }
                let placed = triangle.map(place);
                if near(bounds_of(placed)) {
                    out.push(placed);
                }
            }
        }
        Ok(())
    }

    /// The triangles of `item`, kept for its fellow copies.
    fn shape(&mut self, item: &Item) -> Rc<Shape> {
        let key = (item.mesh.stamp(), shaded_as(item));
        if let Some(known) = self.shapes.get(&key) {
            return known.clone();
        }
        let (mesh, sources) = render_mesh(item);
        let shape = Shape::new(self.scene, &self.tree, item, &mesh, sources.as_deref());
        let shape = Rc::new(shape);
        if crate::replicator::copy_replicator(item.id).is_some() {
            self.shapes.insert(key, shape.clone());
        }
        shape
    }
}

/// Meshes that render as a light's glow instead of themselves
/// (operandi-cycles `mesh_light_prototypes`).
fn mesh_light_prototypes(scene: &Scene) -> BTreeSet<u64> {
    let glows = |i: &Item| {
        let l = i.light.as_ref()?;
        let on = l.kind == crate::camera_light::LightKind::Mesh && l.renders(scene.shows(i));
        on.then_some(l.prototype).flatten()
    };
    scene.items.iter().filter_map(glows).collect()
}

fn hash_triangle(d: &mut Digest, [a, b, c]: &[Vec3; 3]) {
    d.numbers(&[a.x, a.y, a.z, b.x, b.y, b.z, c.x, c.y, c.z]);
}

fn bounds_of(points: impl IntoIterator<Item = Vec3>) -> [Vec3; 2] {
    let none = [Vec3::INFINITY, Vec3::NEG_INFINITY];
    (points.into_iter()).fold(none, |[lo, hi], p| [lo.min(p), hi.max(p)])
}

/// How far apart two boxes are.
fn gap(a: [Vec3; 2], b: [Vec3; 2]) -> f32 {
    (a[0] - b[1]).max(b[0] - a[1]).max(Vec3::ZERO).length()
}

/// The middle of the box round `triangles`.
fn middle(triangles: &[[DVec3; 3]]) -> Option<DVec3> {
    let first = *triangles.first()?.first()?;
    let points = triangles.iter().flatten();
    let (lo, hi) = points.fold((first, first), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
    Some((lo + hi) / 2.)
}

/// Where a mesh's polygons take their UVs from, the renderer's way
/// (`push_face`): the named map; without a name the polygon's own (older
/// files), else the first map.
struct Uvs<'a> {
    mesh: &'a Mesh,
    named: Option<&'a Vec<Vec<Option<glam::DVec2>>>>,
    first: Option<&'a Vec<Vec<Option<glam::DVec2>>>>,
    implicit: bool,
}

impl<'a> Uvs<'a> {
    fn new(mesh: &'a Mesh, map: Option<&str>) -> Self {
        let first = match map {
            None => crate::vertex_map_order::first_uv_map_name(mesh),
            Some(_) => None,
        };
        Self {
            mesh,
            named: map.and_then(|m| mesh.uv_maps.get(m)),
            first: first.and_then(|m| mesh.uv_maps.get(m)),
            implicit: map == Some(IMPLICIT_UV_MAP),
        }
    }
    fn triangle(&self, f: usize, corners: [usize; 3]) -> Option<[Vec2; 3]> {
        let face = &self.mesh.faces[f];
        let at = |c: usize| {
            if self.implicit {
                return Some(implicit_uv(face.vertices.len(), c));
            }
            let map = self.named.or(match face.uv {
                Some(_) => None,
                None => self.first,
            });
            match map {
                Some(m) => *m.get(f)?.get(c)?,
                None => face.uv.as_ref()?.get(c).copied(),
            }
        };
        let [a, b, c] = corners.map(at);
        Some([a?.as_vec2(), b?.as_vec2(), c?.as_vec2()])
    }
}

impl Target {
    /// Whether the UVs give every polygon a place of its own in the 0..1
    /// square, as far as the numbers tell ([`Self::check_overlaps`] is the
    /// rest).
    fn check_uvs(&self, name: &str, map: Option<&str>) -> Result<(), Unbaked> {
        let map = match map {
            Some(IMPLICIT_UV_MAP) => " in Implicit UV".to_owned(),
            Some(m) => format!(" in {m}"),
            None => String::new(),
        };
        if self.uvs.iter().all(Option::is_none) {
            return Err(format!("{name} has no UVs{map} to bake into"));
        }
        let outside = |uv: &Vec2| uv.min_element() < -UV_OVER || uv.max_element() > 1. + UV_OVER;
        if self.uvs.iter().flatten().flatten().any(outside) {
            return Err(format!(
                "{name}'s UVs{map} leave the 0-1 square, so nothing can be baked into them"
            ));
        }
        let (mut all, mut lost) = (0f32, 0f32);
        for (t, uv) in self.triangles.iter().zip(&self.uvs) {
            let area = (t[1] - t[0]).cross(t[2] - t[0]).length();
            all += area;
            let flat = |[a, b, c]: [Vec2; 3]| (b - a).perp_dot(c - a) == 0.;
            if uv.is_none_or(flat) {
                lost += area;
            }
        }
        if lost > all * STRAY_SHARE {
            return Err(format!(
                "{name} has polygons without UVs{map}, so nothing can be baked into them"
            ));
        }
        Ok(())
    }

    /// Whether two polygons share a place in a picture `size` across: they
    /// may stand apart in the world, so one pixel can't hold both.
    pub fn check_overlaps(&self, size: u32) -> Result<(), Unbaked> {
        let mut seen = vec![0u8; size as usize * size as usize];
        for uv in self.uvs.iter().flatten() {
            let p = uv.map(|t| t * size as f32);
            let area = (p[1] - p[0]).perp_dot(p[2] - p[0]).abs();
            // A corner's weight times its height is the distance from the
            // edge across.
            let height = [(1, 2), (2, 0), (0, 1)].map(|(a, b)| area / p[a].distance(p[b]));
            uv_triangle_pixels(*uv, size, size, |pixel, weights| {
                if (0..3).all(|k| weights[k] * height[k] > INSIDE_PIXELS) {
                    seen[pixel] = seen[pixel].saturating_add(1);
                }
            });
        }
        let count = |least: u8| seen.iter().filter(|n| **n >= least).count() as f32;
        if count(2) > count(1) * STRAY_SHARE {
            return Err("UVs that overlap can't be baked into: unwrap the mesh first".into());
        }
        Ok(())
    }

    /// Metres across a pixel of a picture `size` across, on average.
    pub fn pixel_size(&self, size: u32) -> f32 {
        let (mut world, mut flat) = (0f32, 0f32);
        for (t, uv) in self.triangles.iter().zip(&self.uvs) {
            let Some([a, b, c]) = uv else { continue };
            world += (t[1] - t[0]).cross(t[2] - t[0]).length();
            flat += (*b - *a).perp_dot(*c - *a).abs();
        }
        (world / flat.max(f32::MIN_POSITIVE)).sqrt() / size as f32
    }
}

impl Occluders {
    /// The target ready to walk pixel by pixel, its rays hitting these
    /// (`BakeMesh::uvs` and `normals` hold the target's alone, which are
    /// first).
    pub fn mesh(&self, target: &Target) -> BakeMesh {
        BakeMesh {
            bvh: Bvh::new(self.triangles.clone()),
            normals: target.normals.clone(),
            uvs: target.uvs.clone(),
            scale: (target.bounds[1] - target.bounds[0]).max_element(),
        }
    }
}
