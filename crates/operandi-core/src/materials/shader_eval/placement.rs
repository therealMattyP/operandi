//! Where a texture lands on a polygon: contexts, placements and projections.
use super::*;
use crate::texture_locator::TextureLocator;

/// The polygon a surface is evaluated for.
#[derive(Clone, Debug, PartialEq)]
pub struct Context<'a> {
    pub item: u64,
    /// The item and every item group above it.
    pub ancestors: &'a [u64],
    pub material: &'a str,
    pub part: Option<&'a str>,
    /// Every selection set the polygon is in (G-01).
    pub sets: &'a [&'a str],
    /// The Texture Locators as seen from this item
    /// (`Scene::locator_frames`). A layer whose locator isn't here renders
    /// as UV Map with repeat 1.
    pub locators: &'a [LocatorFrame],
}

/// Where a texture layer lands on the surface (texture_locator.rs).
#[derive(Clone, Debug, PartialEq)]
pub enum Placement {
    /// Solid: a 3D locator-space point. Images show nothing; procedurals
    /// read the point, their 2D patterns in the plane perpendicular to
    /// `axis` (the Projection Axis).
    Solid { point: Expr, axis: u8 },
    /// One 2D coordinate vector (Planar, Cylindrical, Spherical, UV Map):
    /// `image` for images (centred, repeated; tiled per axis), `procedural`
    /// for procedurals (depth 0; no repeat or tiling, except as measured,
    /// `pattern_reads`).
    Coords {
        image: Expr,
        procedural: Expr,
        tiling: [Tiling; 2],
    },
    /// Several planar faces mixed by weights (Cubic, Box, Triplanar).
    Faces {
        faces: Vec<Face>,
        tiling: [Tiling; 2],
    },
}

/// How one face reads an image: vector, extension, weight and Reset
/// coverage.
type FaceLookup = (Expr, Tiling, Expr, Option<Expr>);

/// One face of a Cubic, Box or Triplanar projection.
#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    pub image: Expr,
    pub procedural: Expr,
    pub weight: Expr,
}

/// A 4×4 matrix's top three rows, row-major.
pub(super) fn rows3x4(m: &glam::DMat4) -> [f64; 12] {
    let mut out = [0.; 12];
    for r in 0..3 {
        out[r * 4..r * 4 + 4].copy_from_slice(&m.row(r).to_array());
    }
    out
}
fn rows3x3(m: &glam::DMat3) -> [f64; 9] {
    let mut out = [0.; 9];
    for r in 0..3 {
        out[r * 3..r * 3 + 3].copy_from_slice(&m.row(r).to_array());
    }
    out
}

fn planar_expr(of: &Expr, axis: u8, mirror: u8, centre: f64, repeat: [f64; 2]) -> Expr {
    Expr::Planar {
        of: Box::new(of.clone()),
        axis,
        centre,
        repeat,
        mirror,
    }
}

/// One face of a Cubic, Box or Triplanar projection: its axis, which of u
/// and v read mirrored (bits 1 and 2), and the face its weight goes by.
type FaceSpec = (u8, u8, u8);

/// Cubic's and Triplanar's faces: one per axis, for both its sides.
const SIDES: [FaceSpec; 3] = [(0, 0, 0), (1, 0, 1), (2, 0, 2)];

/// Box's faces: each negative one mirrors u so it reads right way round.
const BOX_SIDES: [FaceSpec; 6] = [
    (0, 0, 0),
    (1, 0, 1),
    (2, 0, 2),
    (0, 1, 3),
    (1, 1, 4),
    (2, 1, 5),
];

/// `Expr::Planar`'s mirror bits.
const MIRROR_U: u8 = 1;
const MIRROR_V: u8 = 2;

/// What a picture's planar projection along X, Y and Z mirrors next to
/// `texture_locator::planar` (LTL-15, 92): X reads (z, y), Y reads (x, z).
const MEASURED_PLANES: [u8; 3] = [MIRROR_U, MIRROR_V, 0];

/// What Cubic's negative faces mirror (LTL-16, 93); its positive ones read
/// as `texture_locator::planar` gives them.
const CUBIC_BACKS: [u8; 3] = [MIRROR_U, MIRROR_V, MIRROR_U];

/// The middle of a picture, on both axes.
const MIDDLE: f64 = 0.5;

/// The 2D vector `of` turned by the locator's UV Rotation about the middle
/// (LTL-12, 121).
fn turned(l: &TextureLocator, of: Expr) -> Expr {
    if l.uv_rotation == 0. {
        return of;
    }
    let turn = |uv| crate::texture_locator::uv_transform(uv, [1., 1.], l.uv_rotation);
    let along = |k: u8, [u, v]: [f64; 2]| {
        Expr::times(Expr::channel(of.clone(), k), Expr::Const([u, v, 0.]))
    };
    let [u, v] = turn([MIDDLE; 2]).map(|c| MIDDLE - c);
    Expr::plus(
        Expr::plus(along(0, turn([1., 0.])), along(1, turn([0., 1.]))),
        Expr::Const([u, v, 0.]),
    )
}

/// What a measured pattern reads where a picture reads `picture`: the same
/// place after the tiling (LTL-122). Reset cuts pictures only: a pattern
/// runs on past 0..1 (LTL-124).
fn pattern_reads(l: &TextureLocator, picture: Expr) -> Expr {
    if l.tiling == [Tiling::Reset; 2] {
        picture
    } else {
        Expr::Tile(Box::new(picture), l.tiling)
    }
}

/// Several planar faces of the point `of`, mixed by where `normal` points.
fn faces(
    l: &TextureLocator,
    of: &Expr,
    normal: Expr,
    list: &[FaceSpec],
    kind: FaceKind,
) -> Placement {
    let face = |&(axis, mirror, face): &FaceSpec| Face {
        image: planar_expr(of, axis, mirror, 0.5, l.repeat),
        procedural: planar_expr(of, axis, mirror, 0., [1., 1.]),
        weight: face_weight_expr(&normal, face, kind),
    };
    Placement::Faces {
        faces: list.iter().map(face).collect(),
        tiling: l.tiling,
    }
}

fn face_weight_expr(normal: &Expr, face: u8, kind: FaceKind) -> Expr {
    Expr::FaceWeight {
        normal: Box::new(normal.clone()),
        face,
        kind,
    }
}

/// `placement` with its patterns read where its pictures are, face by face
/// (LTL-125).
fn patterns_as_pictures(l: &TextureLocator, placement: Placement) -> Placement {
    let Placement::Faces { mut faces, tiling } = placement else {
        return placement;
    };
    for face in &mut faces {
        face.procedural = pattern_reads(l, face.image.clone());
    }
    Placement::Faces { faces, tiling }
}

/// `placement` with its faces' pictures read at `image(face)`.
fn with_pictures(placement: Placement, image: impl Fn(usize) -> Expr) -> Placement {
    let Placement::Faces { mut faces, tiling } = placement else {
        return placement;
    };
    for (i, face) in faces.iter_mut().enumerate() {
        face.image = image(i);
    }
    Placement::Faces { faces, tiling }
}

/// Cubic as measured (LTL-16, 93): both sides of each axis read the right
/// way round. One picture read per axis, turned by which side it is on.
fn measured_cubic(l: &TextureLocator, locator: &Expr, normal: Expr) -> Placement {
    let placement = faces(l, locator, normal.clone(), &SIDES, FaceKind::Dominant);
    let placed = with_pictures(placement, |i| {
        let axis = i as u8;
        let face = Expr::mix(
            Mix::Blend,
            Expr::Facing(Box::new(normal.clone()), axis),
            planar_expr(locator, axis, CUBIC_BACKS[i], MIDDLE, [1., 1.]),
            planar_expr(locator, axis, 0, MIDDLE, [1., 1.]),
        );
        turned(l, face)
    });
    patterns_as_pictures(l, placed)
}

/// Triplanar as measured (LTL-16): each axis reads as Planar does. Patterns
/// there aren't measured.
fn measured_triplanar(l: &TextureLocator, locator: &Expr, normal: Expr) -> Placement {
    let kind = FaceKind::Power(l.triplanar_exponent());
    with_pictures(faces(l, locator, normal, &SIDES, kind), |i| {
        let face = planar_expr(locator, i as u8, MEASURED_PLANES[i], MIDDLE, [1., 1.]);
        turned(l, face)
    })
}

/// Box as measured (LTL-16), in `BOX_SIDES`' order: +X (y, z), +Y (-x, z),
/// +Z (x, y), -X (-y, z), -Y (x, z), -Z (x, -y).
fn measured_box(l: &TextureLocator, to_box: &glam::DMat4, normal: Expr) -> Placement {
    const FLAT: u8 = 2;
    const READS: [(u8, u8); 6] = [
        (FLAT, 0),
        (1, MIRROR_U | MIRROR_V),
        (2, 0),
        (FLAT, MIRROR_U),
        (1, MIRROR_V),
        (2, MIRROR_V),
    ];
    let boxed = Expr::Locator(Box::new(rows3x4(to_box)));
    // The X faces lie along y and z: the same point with its axes in turn,
    // so reading it flat gives (y, z).
    let [x, y, z] = [0, 1, 2].map(|r| to_box.row(r));
    let sideways = glam::DMat4::from_cols(y, z, x, to_box.row(3)).transpose();
    let sideways = Expr::Locator(Box::new(rows3x4(&sideways)));
    let placed = with_pictures(
        faces(l, &boxed, normal, &BOX_SIDES, FaceKind::Signed),
        |i| {
            let (axis, mirror) = READS[i];
            let of = if i % 3 == 0 { &sideways } else { &boxed };
            turned(l, planar_expr(of, axis, mirror, MIDDLE, [1., 1.]))
        },
    );
    patterns_as_pictures(l, placed)
}

/// Cylindrical and Spherical. The measured Z turns from +Y toward +X
/// (LTL-15), the other way from X and Y: the point's x and y swapped. The
/// repeats count from 0, except along a cylinder, and the turn comes after
/// them (LTL-121). Patterns read what pictures do (LTL-125).
fn wrapped(l: &TextureLocator, to_locator: &glam::DMat4, spherical: bool) -> Placement {
    let axis = l.axis.min(2);
    let wrap = |m: &glam::DMat4, centre, repeat| Expr::Wrap {
        of: Box::new(Expr::Locator(Box::new(rows3x4(m)))),
        axis,
        spherical,
        centre,
        repeat,
    };
    let [x, y, z] = [0, 1, 2].map(|r| to_locator.row(r));
    let picture = if l.measured && axis == 2 {
        glam::DMat4::from_cols(y, x, z, to_locator.row(3)).transpose()
    } else {
        *to_locator
    };
    let mut image = wrap(&picture, MIDDLE, l.repeat);
    if l.measured {
        let down = MIDDLE * (1. - l.repeat[1]);
        if !spherical && down != 0. {
            image = Expr::plus(image, Expr::Const([0., down, 0.]));
        }
        image = turned(l, image);
    }
    Placement::Coords {
        procedural: if l.measured {
            pattern_reads(l, image.clone())
        } else {
            wrap(to_locator, 0., [1., 1.])
        },
        image,
        tiling: l.tiling,
    }
}

/// Mesh UVs through the locator's Repeat and UV Rotation.
fn from_uvs(l: &TextureLocator, map: Option<String>) -> Placement {
    Placement::Coords {
        image: Expr::mesh_uv(map.clone(), l.repeat, l.uv_rotation),
        procedural: Expr::mesh_uv(map, l.repeat, 0.),
        tiling: l.tiling,
    }
}

/// UV Map as measured: about the middle (LTL-95). A pattern reads the same
/// place, counted from the corner in the locator's own Size (LTL-122, 123).
fn measured_uvs(frame: &LocatorFrame) -> Placement {
    let l = &frame.settings;
    let image = Expr::mesh_uv_about_middle(l.uv_map.clone(), l.repeat, l.uv_rotation);
    let [u, v] = frame.size.map(|s| 1. / s);
    Placement::Coords {
        procedural: Expr::times(pattern_reads(l, image.clone()), Expr::Const([u, v, 1.])),
        image,
        tiling: l.tiling,
    }
}

/// Planar, with back faces mirrored when Front Culling flips them.
fn planar(l: &TextureLocator, locator: &Expr, normal: impl Fn() -> Expr) -> Placement {
    use crate::texture_locator::FrontCulling as C;
    let axis = l.axis.min(2);
    // As measured, X and Y read mirrored and Planar has no repeats
    // (LTL-14, 15); patterns read what pictures do (LTL-122).
    let (own, repeat) = if l.measured {
        (MEASURED_PLANES[usize::from(axis)], [1., 1.])
    } else {
        (0, l.repeat)
    };
    let mut image = planar_expr(locator, axis, own, 0.5, repeat);
    let mut procedural = planar_expr(locator, axis, 0, 0., [1., 1.]);
    let flip = match l.front_culling {
        C::FlipBackfacing => MIRROR_U | MIRROR_V,
        C::FlipUBackfacing => MIRROR_U,
        C::FlipVBackfacing => MIRROR_V,
        C::ProjectThrough | C::CullBackfacing => 0,
    };
    if flip != 0 {
        // Back faces read the projection mirrored.
        let back = Expr::one_minus(Expr::Facing(Box::new(normal()), axis));
        image = Expr::mix(
            Mix::Blend,
            back.clone(),
            image,
            planar_expr(locator, axis, own ^ flip, 0.5, repeat),
        );
        procedural = Expr::mix(
            Mix::Blend,
            back,
            procedural,
            planar_expr(locator, axis, flip, 0., [1., 1.]),
        );
    }
    if l.measured {
        image = turned(l, image);
        procedural = pattern_reads(l, image.clone());
    }
    Placement::Coords {
        image,
        procedural,
        tiling: l.tiling,
    }
}

impl Placement {
    /// A layer's placement for this context.
    pub fn of(t: &TextureLayer, ctx: &Context) -> Placement {
        use crate::shader_tree::Projection as P;
        let Some(frame) = t
            .locator
            .and_then(|id| ctx.locators.iter().find(|f| f.id == id))
        else {
            let uv = Expr::mesh_uv(None, [1., 1.], 0.);
            return Placement::Coords {
                image: uv.clone(),
                procedural: uv,
                tiling: [Tiling::Repeat; 2],
            };
        };
        let l = &frame.settings;
        let axis = l.axis.min(2);
        let locator = Expr::Locator(Box::new(rows3x4(&frame.world_to_locator)));
        let normal = || Expr::Normal(Box::new(rows3x3(&frame.normal_to_locator)));
        match l.rendered_projection() {
            P::Solid => Placement::Solid {
                point: locator,
                axis,
            },
            P::Planar => planar(l, &locator, normal),
            p @ (P::Cylindrical | P::Spherical) => {
                wrapped(l, &frame.world_to_locator, p == P::Spherical)
            }
            P::Cubic if l.measured => measured_cubic(l, &locator, normal()),
            P::Triplanar if l.measured => measured_triplanar(l, &locator, normal()),
            P::Cubic => faces(l, &locator, normal(), &SIDES, FaceKind::Dominant),
            P::Triplanar => {
                let kind = FaceKind::Power(l.triplanar_exponent());
                faces(l, &locator, normal(), &SIDES, kind)
            }
            P::Box => {
                // World aligned: the locator's position and Size only.
                let n = Expr::Normal(Box::new(rows3x3(&frame.normal_to_space)));
                if l.measured {
                    measured_box(l, &frame.world_to_box, n)
                } else {
                    let boxed = Expr::Locator(Box::new(rows3x4(&frame.world_to_box)));
                    faces(l, &boxed, n, &BOX_SIDES, FaceKind::Signed)
                }
            }
            P::LightProbe => Placement::Coords {
                image: Expr::Probe {
                    of: Box::new(locator.clone()),
                    axis,
                    repeat: l.repeat,
                },
                procedural: Expr::Probe {
                    of: Box::new(locator),
                    axis,
                    repeat: [1., 1.],
                },
                tiling: l.tiling,
            },
            P::Front if frame.front.is_some() => {
                // (u·w, v·w, w) / w, then Planar Z keeps (u, v) × repeat.
                let m = frame.front.as_ref().map_or([0.; 12], rows3x4);
                let h = Expr::Locator(Box::new(m));
                let uvw = Expr::mix(
                    Mix::Divide,
                    Expr::scalar(1.),
                    h.clone(),
                    Expr::channel(h, 2),
                );
                Placement::Coords {
                    image: planar_expr(&uvw, 2, 0, 0., l.repeat),
                    procedural: planar_expr(&uvw, 2, 0, 0., [1., 1.]),
                    tiling: l.tiling,
                }
            }
            P::ImplicitUv => from_uvs(l, Some(crate::texture_locator::IMPLICIT_UV_MAP.to_owned())),
            // Front without a usable camera isn't measured.
            P::UvMap if l.measured => measured_uvs(frame),
            // UV Map, and Front without a usable camera.
            _ => from_uvs(l, l.uv_map.clone()),
        }
    }
    /// Where a layer's picture lands: `of`, but a measured Solid shows it
    /// as Cubic does (LTL-17, 93).
    pub fn of_picture(t: &TextureLayer, ctx: &Context) -> Placement {
        let placement = Placement::of(t, ctx);
        let frame = t
            .locator
            .and_then(|id| ctx.locators.iter().find(|f| f.id == id));
        match (&placement, frame) {
            (Placement::Solid { point, .. }, Some(f)) if f.settings.measured => {
                let normal = Expr::Normal(Box::new(rows3x3(&f.normal_to_locator)));
                measured_cubic(&f.settings, point, normal)
            }
            _ => placement,
        }
    }
    /// The coordinates a procedural texture reads (the first face's for
    /// Cubic, Box and Triplanar).
    pub fn procedural_vector(&self) -> Expr {
        self.procedural_coords()
            .into_iter()
            .next()
            .map(|(v, _, _)| v)
            .unwrap_or(Expr::scalar(0.))
    }
    /// What a procedural reads: (vector, the axis 2D patterns are
    /// perpendicular to, weight) per face. Solid gives L with the
    /// Projection Axis; the flat projections give depth-0 vectors (axis Z).
    /// Tiling and UV Rotation apply to procedurals only as measured
    /// (`pattern_reads`).
    pub fn procedural_coords(&self) -> Vec<(Expr, u8, Expr)> {
        match self {
            Placement::Solid { point, axis } => vec![(point.clone(), *axis, Expr::scalar(1.))],
            Placement::Coords { procedural, .. } => vec![(procedural.clone(), 2, Expr::scalar(1.))],
            Placement::Faces { faces, .. } => faces
                .iter()
                .map(|f| (f.procedural.clone(), 2, f.weight.clone()))
                .collect(),
        }
    }
    /// How an image is read here: per face its vector, extension, weight
    /// and Reset coverage. `None` for Solid.
    pub(super) fn image_lookups(&self) -> Option<Vec<FaceLookup>> {
        let (list, tiling): (Vec<(Expr, Expr)>, [Tiling; 2]) = match self {
            Placement::Solid { .. } => return None,
            Placement::Coords { image, tiling, .. } => {
                (vec![(image.clone(), Expr::scalar(1.))], *tiling)
            }
            Placement::Faces { faces, tiling } => (
                faces
                    .iter()
                    .map(|f| (f.image.clone(), f.weight.clone()))
                    .collect(),
                *tiling,
            ),
        };
        let clip = tiling.map(|t| t == Tiling::Reset);
        Some(
            list.into_iter()
                .map(|(vector, weight)| {
                    let reset = clip
                        .contains(&true)
                        .then(|| Expr::Inside(Box::new(vector.clone()), clip));
                    // One mode on both axes is the image's own extension;
                    // mixed modes tile the vector first (Reset clips, so
                    // the image clips too).
                    let (vector, ext) = if tiling[0] == tiling[1] {
                        (vector, tiling[0])
                    } else {
                        let ext = if clip.contains(&true) {
                            Tiling::Reset
                        } else {
                            Tiling::Edge
                        };
                        (Expr::Tile(Box::new(vector), tiling), ext)
                    };
                    (vector, ext, weight, reset)
                })
                .collect(),
        )
    }
}

/// The locator's coverage besides the pattern: Falloff, and Front
/// Culling's Cull Backfacing (Planar). `None` when neither applies.
pub(super) fn locator_mask(t: &TextureLayer, ctx: &Context) -> Option<Expr> {
    let frame = t
        .locator
        .and_then(|id| ctx.locators.iter().find(|f| f.id == id))?;
    let l = &frame.settings;
    let locator = || Expr::Locator(Box::new(rows3x4(&frame.world_to_locator)));
    let mut mask: Option<Expr> = None;
    if falloff_on(l.falloff_type, l.falloff) {
        mask = Some(Expr::Falloff {
            of: Box::new(locator()),
            kind: l.falloff_type,
            amount: l.falloff,
        });
    }
    if l.front_culling == crate::texture_locator::FrontCulling::CullBackfacing
        && l.rendered_projection() == crate::shader_tree::Projection::Planar
    {
        let facing = Expr::Facing(
            Box::new(Expr::Normal(Box::new(rows3x3(&frame.normal_to_locator)))),
            l.axis.min(2),
        );
        mask = Some(match mask {
            Some(m) => Expr::times(m, facing),
            None => facing,
        });
    }
    mask
}

/// Σ weight × value, folding a single full-weight term to the value.
pub(super) fn weighted_sum(terms: Vec<(Expr, Expr)>) -> Expr {
    let mut out: Option<Expr> = None;
    for (weight, value) in terms {
        let term = Expr::times(weight, value);
        out = Some(match out {
            Some(acc) => Expr::plus(acc, term),
            None => term,
        });
    }
    out.unwrap_or(Expr::scalar(0.))
}
