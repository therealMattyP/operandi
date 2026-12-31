//! Section cuts in renders: the boxes of the scene's Section Cut items
//! (`operandi_core::scene_items::section_cut`) cut out of the surfaces on
//! their way to the renderer, and the cut filled. The scene's meshes stay
//! as they are.
//!
//! An item reaches the renderer as one mesh per material, and those only
//! close together, so cut faces are worked out from all of them, over all
//! items at once: a pipe in a wall shows in the wall's cut face. The
//! geometry is `operandi_core::slicing::box_cut` and `section_fill`; this
//! file places the boxes, carries what a render mesh holds at its corners
//! (UVs, normals, vertex maps) through the cut and makes the cut faces'
//! meshes.
//!
//! What several boxes take away is everything inside any of them: each
//! box's cut faces are filled from the whole solids and then cut by the
//! other boxes.
use super::surface_export::SurfaceExport;
use super::{Principled, RenderMesh};
use glam::{DMat3, DMat4, DVec3, DVec4, Vec2, Vec3, Vec4};
use operandi_core::Result;
use operandi_core::shader_tree::{ItemMask, NodeKind};
use operandi_core::slicing::box_cut::{Corner, Piece, Side, Surface, cut_box, section};
use operandi_core::slicing::section_fill::{Line, fill};
use std::collections::{BTreeMap, HashMap};

/// Render meshes hold their points in single precision, so a wall flush
/// with a box's side is a little off it. Within this much of the box's
/// size and distance from the origin it counts as flush.
const FLUSH: f64 = 1e-6;

/// How far a cut face is moved to ask which side of another box it is on,
/// in the same measure: past anything [`FLUSH`] evens out.
const ASIDE: f64 = 4. * FLUSH;

/// A Section Cut's box in the world.
struct Cutter<'a> {
    item: &'a operandi_core::Item,
    /// The item's own place.
    world: DMat4,
    /// From the box's space, where it is the cube from -1 to 1. Never
    /// mirrored: a box is the same either way round.
    from_box: DMat4,
    to_box: DMat4,
    /// Its cut faces take a material made for this item.
    own_material: bool,
}

impl<'a> Cutter<'a> {
    /// `None` for a box without a volume, which cuts nothing.
    fn new(export: &SurfaceExport<'a>, item: &'a operandi_core::Item) -> Result<Option<Self>> {
        let Some(cut) = item.section_cut.as_deref() else {
            return Ok(None);
        };
        let world = export.scene.world_matrix(item.id)?;
        let mut size = DVec3::splat(cut.half_side());
        if world.determinant() < 0. {
            size.x = -size.x;
        }
        let from_box = world * DMat4::from_scale(size);
        let to_box = from_box.inverse();
        if from_box.determinant() == 0. || !to_box.is_finite() {
            return Ok(None);
        }
        // Without a material made for it the cut faces take the target's:
        // the bare base material would turn every cut face grey.
        let made_for_it = export.tree.nodes.iter().any(|n| {
            n.layer.enable
                && matches!(&n.kind, NodeKind::Group(g) if g.item == ItemMask::Item(item.id))
        });
        Ok(Some(Self {
            item,
            world,
            from_box,
            to_box,
            own_material: cut.own_material && made_for_it,
        }))
    }

    /// The box's size and distance from the origin, in metres.
    fn reach(&self) -> f64 {
        let axes = DMat3::from_mat4(self.from_box);
        let size = axes.col(0).length() + axes.col(1).length() + axes.col(2).length();
        size + self.from_box.w_axis.truncate().length()
    }

    /// Half the box's side along each of its axes, in metres.
    fn half_sides(&self) -> DVec3 {
        let axes = DMat3::from_mat4(self.from_box);
        DVec3::new(
            axes.col(0).length(),
            axes.col(1).length(),
            axes.col(2).length(),
        )
    }

    /// Whether anything between the corners `low` and `high` of a mesh
    /// placed by `place` can be in the box.
    fn near(&self, [low, high]: [DVec3; 2], place: &DMat4) -> bool {
        let to_box = self.to_box * *place;
        let corner = |k: usize| {
            let pick = |axis: usize| {
                if k >> axis & 1 == 1 {
                    high[axis]
                } else {
                    low[axis]
                }
            };
            to_box.transform_point3(DVec3::new(pick(0), pick(1), pick(2)))
        };
        let (mut least, mut most) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
        for p in (0..8).map(corner) {
            least = least.min(p);
            most = most.max(p);
        }
        (least.cmplt(DVec3::ONE) & most.cmpgt(DVec3::NEG_ONE)).all()
    }

    /// The points of `mesh` in the box's space; those as good as on a side
    /// are put on it.
    fn points(&self, mesh: &RenderMesh, place: &DMat4) -> Vec<DVec3> {
        let to_box = self.to_box * *place;
        let flush = self.half_sides().map(|half| FLUSH * self.reach() / half);
        mesh.positions
            .iter()
            .map(|p| {
                let mut p = to_box.transform_point3(Vec3::from(*p).as_dvec3());
                for axis in 0..3 {
                    let side = p[axis].signum();
                    if (p[axis] - side).abs() < flush[axis] {
                        p[axis] = side;
                    }
                }
                p
            })
            .collect()
    }
}

/// A mesh's place and the corners of the box round its points.
struct Target {
    place: DMat4,
    bounds: [DVec3; 2],
}

impl Target {
    fn of(mesh: &RenderMesh) -> Self {
        let (mut low, mut high) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
        for p in &mesh.positions {
            low = low.min(Vec3::from(*p));
            high = high.max(Vec3::from(*p));
        }
        Self {
            place: matrix(mesh.transform.as_ref()),
            bounds: [low.as_dvec3(), high.as_dvec3()],
        }
    }
}

/// Part of a cut face: triangles in the world and the way they face.
struct Cap {
    triangles: Vec<[DVec3; 3]>,
    facing: DVec3,
    /// Each triangle corner's place on the box's side, in metres.
    uvs: Vec<Vec2>,
}

/// Cuts the scene's Section Cuts out of `meshes`, which `export` made, and
/// adds the cut faces at their end. `finish` completes a mesh made for a
/// Section Cut item, as for any other item's.
///
/// A mesh whose material has Clip Enable off isn't cut (SCT-07).
pub(crate) fn cut_meshes(
    export: &SurfaceExport,
    meshes: &mut Vec<RenderMesh>,
    finish: impl Fn(u64, (Option<Principled>, RenderMesh)) -> RenderMesh,
) -> Result<()> {
    let scene = export.scene;
    let mut cutters = Vec::new();
    for item in scene.items.iter().filter(|i| scene.shows(i)) {
        cutters.extend(Cutter::new(export, item)?);
    }
    if cutters.is_empty() {
        return Ok(());
    }
    // Where two boxes end at the same place the older one's cut face shows
    // (SCT-34).
    cutters.sort_by_key(|c| c.item.id);
    let targets: Vec<Target> = meshes.iter().map(Target::of).collect();
    let mut faces = Vec::new();
    for (n, cutter) in cutters.iter().enumerate() {
        let caps = cut_faces(cutter, meshes, &targets)?;
        let mut own = Vec::new();
        for (surface, cap) in caps {
            let Some(cap) = outside_others(cap, n, &cutters) else {
                continue;
            };
            if cutter.own_material {
                own.push(cap);
            } else {
                faces.push(face_of_target(
                    &meshes[surface],
                    &targets[surface].place,
                    &cap,
                ));
            }
        }
        if !own.is_empty() {
            let item = cap_item(cutter, &own);
            let groups = export.item_surfaces(&item, cutter.world, cutter.item.id);
            faces.extend(groups.into_iter().map(|g| flat(finish(cutter.item.id, g))));
        }
    }
    for cutter in &cutters {
        for (mesh, target) in meshes.iter_mut().zip(&targets) {
            if !mesh.uncut && cutter.near(target.bounds, &target.place) {
                cut_surface(mesh, cutter, &target.place);
            }
        }
    }
    meshes.extend(faces);
    Ok(())
}

/// The cut faces of one box through whole solids, each with the number of
/// the mesh whose surface it goes with.
fn cut_faces(
    cutter: &Cutter,
    meshes: &[RenderMesh],
    targets: &[Target],
) -> Result<Vec<(usize, Cap)>> {
    // An item's meshes make one solid together.
    let mut solids: BTreeMap<u64, Vec<(usize, Vec<DVec3>)>> = BTreeMap::new();
    let near = |n: &usize| cutter.near(targets[*n].bounds, &targets[*n].place);
    let mut reached: Vec<u64> = (0..meshes.len())
        .filter(|n| !meshes[*n].uncut && near(n))
        .map(|n| meshes[n].item_id)
        .collect();
    reached.sort_unstable();
    for (n, mesh) in meshes.iter().enumerate() {
        // All of them: one alone may be past the box and still close it.
        if !mesh.uncut && reached.binary_search(&mesh.item_id).is_ok() {
            let points = cutter.points(mesh, &targets[n].place);
            solids.entry(mesh.item_id).or_default().push((n, points));
        }
    }
    let mut out = Vec::new();
    for side in Side::ALL {
        let outlines: Vec<Vec<Line>> = solids
            .values()
            .map(|parts| {
                let lines = parts.iter().flat_map(|(n, points)| {
                    section(boxed(&meshes[*n], &targets[*n].place, points), side)
                        .into_iter()
                        .map(|ends| Line { ends, surface: *n })
                });
                lines.collect()
            })
            .collect();
        let half = cutter.half_sides();
        let half = side.flat(half).as_vec2();
        // A plane's normal goes through a matrix by its inverse transpose.
        let facing = DMat3::from_mat4(cutter.to_box).transpose() * side.facing();
        for face in fill(&outlines)?.faces {
            let world = |q| cutter.from_box.transform_point3(side.place(q));
            let uvs = face.triangles.iter().flatten().map(|q| q.as_vec2() * half);
            let cap = Cap {
                uvs: uvs.collect(),
                triangles: face.triangles.iter().map(|t| t.map(world)).collect(),
                facing: facing.normalize_or_zero(),
            };
            out.push((face.surface, cap));
        }
    }
    Ok(out)
}

/// A mesh as the cutting reads it.
fn boxed<'a>(mesh: &'a RenderMesh, place: &DMat4, points: &'a [DVec3]) -> Surface<'a> {
    Surface {
        points,
        triangles: &mesh.triangles,
        mirrored: place.determinant() < 0.,
    }
}

/// What the other boxes leave of a cut face of box `own`; `None` when that
/// is nothing.
fn outside_others(mut cap: Cap, own: usize, cutters: &[Cutter]) -> Option<Cap> {
    for (n, other) in cutters.iter().enumerate() {
        if n == own {
            continue;
        }
        let aside = cap.facing * ASIDE * (cutters[own].reach() + other.reach());
        // The solid behind a cut face is gone when the other box takes it:
        // no thin wall stays between two boxes that touch (SCT-32).
        cap = less_box(cap, other, -aside);
        // An older box ending at the same place has the cut face there.
        if n < own {
            cap = less_box(cap, other, aside);
        }
    }
    (!cap.triangles.is_empty()).then_some(cap)
}

/// `cap` less what would be in `other`'s box if it were moved by `aside`.
fn less_box(cap: Cap, other: &Cutter, aside: DVec3) -> Cap {
    let moved = cap.triangles.iter().flatten().map(|p| *p + aside);
    let points: Vec<DVec3> = moved.map(|p| other.to_box.transform_point3(p)).collect();
    let triangles: Vec<[u32; 3]> = (0..cap.triangles.len() as u32)
        .map(|t| [t * 3, t * 3 + 1, t * 3 + 2])
        .collect();
    let cut = cut_box(Surface {
        points: &points,
        triangles: &triangles,
        mirrored: false,
    });
    if !cut.touched {
        return cap;
    }
    let mut out = Cap {
        triangles: cut.whole.iter().map(|&t| cap.triangles[t]).collect(),
        facing: cap.facing,
        uvs: (cut.whole.iter())
            .flat_map(|&t| &cap.uvs[t * 3..t * 3 + 3])
            .copied()
            .collect(),
    };
    for Piece { triangle, corners } in cut.pieces {
        let from = cap.triangles[triangle];
        let uvs = &cap.uvs[triangle * 3..triangle * 3 + 3];
        out.triangles
            .push(corners.map(|c| (0..3).map(|k| from[k] * c.weights[k]).sum()));
        out.uvs
            .extend(corners.map(|c| (0..3).map(|k| uvs[k] * c.weights[k] as f32).sum::<Vec2>()));
    }
    out
}

/// A cut face in the space of whatever `place` places, turned so that it
/// faces the same way there.
fn local(cap: &Cap, place: &DMat4) -> (Vec<[DVec3; 3]>, DVec3) {
    let inverse = place.inverse();
    let mirrored = place.determinant() < 0.;
    let triangles = cap.triangles.iter().map(|t| {
        let [a, b, c] = t.map(|p| inverse.transform_point3(p));
        if mirrored { [a, c, b] } else { [a, b, c] }
    });
    let normal = DMat3::from_mat4(*place).transpose() * cap.facing;
    (triangles.collect(), normal.normalize_or_zero())
}

/// A cut face with the material of `target`, one of the meshes it goes
/// through. It stays in that mesh's own space, so textures placed in it run
/// on through the cut (SCT-22). UV textures lie flat on it, 1 m a tile:
/// there are no UVs inside a solid.
fn face_of_target(target: &RenderMesh, place: &DMat4, cap: &Cap) -> RenderMesh {
    let (triangles, normal) = local(cap, place);
    let corners = triangles.len() * 3;
    let mut uvs: Vec<[f32; 2]> = cap.uvs.iter().map(|uv| uv.to_array()).collect();
    if place.determinant() < 0. {
        uvs.as_chunks_mut::<3>()
            .0
            .iter_mut()
            .for_each(|t| t.swap(1, 2));
    }
    // Vertex maps have no value inside a solid either: the first corner's
    // stands in, which is the right one for what varies by part.
    let names = attributes_per_corner(target);
    let first = target.attributes.get(..names).unwrap_or_default();
    flat(RenderMesh {
        positions: triangles
            .iter()
            .flatten()
            .map(|p| p.as_vec3().to_array())
            .collect(),
        triangles: (0..triangles.len() as u32)
            .map(|t| [t * 3, t * 3 + 1, t * 3 + 2])
            .collect(),
        smooth: vec![0; triangles.len()].into(),
        uvs: if target.uvs.is_empty() {
            Default::default()
        } else {
            uvs.into()
        },
        attributes: first.repeat(corners).into(),
        normals: vec![normal.as_vec3().to_array(); corners].into(),
        motion: Default::default(),
        bake: Default::default(),
        ..target.clone_without_geometry()
    })
}

/// A cut face stays flat whatever its material does to a surface.
fn flat(mut mesh: RenderMesh) -> RenderMesh {
    if let Some(shader) = &mut mesh.shader {
        shader.displacement = -1;
        shader.rounded_edge = 0.;
    }
    mesh.section_cut = true;
    mesh
}

/// `cutter`'s item holding its cut faces as a mesh, to go through the
/// shader tree as any item does.
fn cap_item(cutter: &Cutter, caps: &[Cap]) -> operandi_core::Item {
    let mut mesh = operandi_core::Mesh::default();
    for cap in caps {
        let (triangles, _) = local(cap, &cutter.world);
        for (t, uvs) in triangles.iter().zip(cap.uvs.as_chunks::<3>().0) {
            let first = mesh.vertices.len() as u32;
            mesh.vertices.extend(t);
            let mut uv: Vec<_> = uvs.iter().map(|uv| uv.as_dvec2()).collect();
            if cutter.world.determinant() < 0. {
                uv.swap(1, 2);
            }
            mesh.faces.push(operandi_core::Face {
                vertices: vec![first, first + 1, first + 2],
                uv: Some(uv),
                material: operandi_core::material::DEFAULT_MATERIAL.into(),
                smooth: false,
                part: None,
                material_label: None,
            });
        }
    }
    operandi_core::Item::from(operandi_core::ItemData {
        id: cutter.item.id,
        name: cutter.item.name.clone(),
        mesh: mesh.into(),
        ..Default::default()
    })
}

/// A mesh's place in the world, from its three matrix rows.
fn matrix(rows: Option<&[f32; 12]>) -> DMat4 {
    rows.map_or(DMat4::IDENTITY, |m| {
        let row = |k: usize| Vec4::from_slice(&m[k * 4..]).as_dvec4();
        DMat4::from_cols(row(0), row(1), row(2), DVec4::W).transpose()
    })
}

/// Cuts the box out of one mesh, with what it holds at its corners.
fn cut_surface(r: &mut RenderMesh, cutter: &Cutter, place: &DMat4) {
    let points = cutter.points(r, place);
    let cut = cut_box(boxed(r, place, &points));
    if !cut.touched {
        return;
    }
    let mut out = RenderMesh {
        positions: r.positions.clone(),
        ..Default::default()
    };
    for &t in &cut.whole {
        out.triangles.push(r.triangles[t]);
        copy_corners(r, t, &mut out);
    }
    let from_box = (cutter.to_box * *place).inverse();
    let mut made: HashMap<[u64; 3], u32> = HashMap::new();
    for piece in &cut.pieces {
        let corners = r.triangles[piece.triangle];
        out.triangles.push(piece.corners.map(|c| {
            if let Some(k) = (0..3).find(|&k| c.weights == DVec3::AXES[k]) {
                return corners[k];
            }
            *made
                .entry(c.point.to_array().map(f64::to_bits))
                .or_insert_with(|| {
                    let place = from_box.transform_point3(c.point).as_vec3();
                    out.positions.push(place.to_array());
                    out.positions.len() as u32 - 1
                })
        }));
        blend_corners(r, piece, &mut out);
    }
    // Its points are its own now, whatever mesh they came from.
    r.shared_geometry = None;
    r.positions = out.positions;
    r.triangles = out.triangles;
    r.smooth = out.smooth;
    r.uvs = out.uvs;
    r.normals = out.normals;
    r.attributes = out.attributes;
    r.section_cut = true;
}

/// How many attributes each triangle corner of `r` carries.
fn attributes_per_corner(r: &RenderMesh) -> usize {
    r.attributes.len() / (r.triangles.len() * 3).max(1)
}

/// Triangle `t`'s own values, as they are.
fn copy_corners(r: &RenderMesh, t: usize, out: &mut RenderMesh) {
    let corners = t * 3..t * 3 + 3;
    out.smooth.extend(r.smooth.get(t));
    out.uvs
        .extend(r.uvs.get(corners.clone()).into_iter().flatten());
    out.normals
        .extend(r.normals.get(corners).into_iter().flatten());
    let n = attributes_per_corner(r) * 3;
    out.attributes.extend(&r.attributes[t * n..(t + 1) * n]);
}

/// The values of the triangle `piece` is a part of, blended at its corners.
fn blend_corners(r: &RenderMesh, piece: &Piece, out: &mut RenderMesh) {
    let first = piece.triangle * 3;
    out.smooth.extend(r.smooth.get(piece.triangle));
    let per_corner = attributes_per_corner(r);
    for Corner { weights, .. } in piece.corners {
        let w = weights.as_vec3().to_array();
        if let Some(uvs) = r.uvs.get(first..first + 3) {
            let uv: Vec2 = (0..3).map(|k| Vec2::from(uvs[k]) * w[k]).sum();
            out.uvs.push(uv.to_array());
        }
        if let Some(normals) = r.normals.get(first..first + 3) {
            let normal: Vec3 = (0..3).map(|k| Vec3::from(normals[k]) * w[k]).sum();
            out.normals.push(normal.normalize_or_zero().to_array());
        }
        for a in 0..per_corner {
            let value: Vec4 = (0..3)
                .map(|k| Vec4::from(r.attributes[(first + k) * per_corner + a]) * w[k])
                .sum();
            out.attributes.push(value.to_array());
        }
    }
}

#[cfg(test)]
#[path = "section_cut_tests.rs"]
mod tests;
