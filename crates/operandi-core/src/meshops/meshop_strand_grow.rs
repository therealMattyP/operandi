//! Grow Strands as a Mesh Stack op (`strand.grow`, Operandi's own id):
//! strands grown out of the surface, for hair, fur, grass or cables that
//! a cloth simulates as strands (physics_strands.rs).
//!
//! Roots are scattered over the selected polygons (all of them without a
//! selection; smooth ones as they are drawn, meshop_strand_ground.rs) by
//! area, from the seed, so the same settings always give
//! the same strands; with a Density Map, by area times the map's weight,
//! and with a Density Image, times the image's brightness at the root's
//! UV. Each strand leaves its root along the surface's smooth normal and
//! turns, by Lean along its length, towards the Comb direction laid flat
//! on the surface there. With a Part axis the comb also turns away from
//! the plane across that axis at Part Offset, to either side, so hair
//! falls from a parting. A Length Map and a Length Image scale each
//! strand's length by their value at the root (white = full length).
//! Strands wind round their own line by Curl Radius and Curl Turns. Clump
//! then gathers strands towards clump centres, more at the tips, and
//! Frizz shakes their points at random, more at the tips. Each strand is
//! one open polyline of Segments spans; the root is its first point.
//!
//! Weight maps that come with it: "Strand Roots" (1 on each root, for
//! attaching the roots to a body), "Strand Along" (0 at the root to 1 at
//! the tip), with Width above 0 "widths" (each point's thickness, from
//! Width at the root to Tip Width times that at the tip; Strand Tubes and
//! USD files read it) and, with Guide Every above 0, "Strand Guides" (1
//! on the roots of every Nth strand: a cloth simulates those and the rest
//! follow them). With Pin Roots each root and the point after it are also
//! weighted in the cloth's Pin map, so they ride on the item and hold the
//! strand's direction. Material names the strands' material.
//!
//! Our own design. Names and defaults are provisional (PHYS-Q15).
use crate::curves::CurveKind;
use crate::mesh_stack_builtin::{check, choice, count, distance};
use crate::meshop_curve_common::push_curve;
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, Typed, TypedOp};
use crate::meshops::meshop_image_values::{ImageValues, image_values};
use crate::meshops::meshop_strand_ground::{Ground, settings_of, settings_reads};
use crate::meshops::meshop_strand_surface::{
    NearSurface, Root, TINY, Tri, image_share, kept_share, root_on, smooth_normals, triangles,
    uv_at, uv_map, value_at,
};
use crate::{Mesh, Result, Scene, Tag, TypedMap};
use glam::{DVec2, DVec3};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

pub const ID: &str = "strand.grow";
/// The weight map of the roots.
pub const ROOTS_MAP: &str = "Strand Roots";
/// The weight map of the distance along each strand, 0 to 1.
pub const ALONG_MAP: &str = "Strand Along";
/// The weight map of the guide strands' roots.
pub const GUIDES_MAP: &str = "Strand Guides";
/// The weight map of each point's thickness, metres (the name USD files
/// use for curve widths).
pub const WIDTHS_MAP: &str = "widths";
/// The most strands one op grows.
const MOST_STRANDS: u32 = 200_000;
/// The most spans a strand has.
const MOST_SEGMENTS: u32 = 256;
/// With a Density Map a root that lands where the map is low may be
/// turned down; this many tries per strand at most.
const DENSITY_TRIES: usize = 8;
/// With a Density Image, which can be dark over most of the surface,
/// this many.
const IMAGE_TRIES: usize = 64;
/// The share of a strand's length its curl grows in over, so the root
/// leaves the surface along the normal.
const CURL_RAMP: f64 = 0.1;
/// A comb laid flat on the surface shorter than this (the comb points
/// along the normal) leaves the strand along the normal.
const NO_COMB: f64 = 1.0e-6;
/// The share of its length over which a combed strand turns from the
/// normal to the comb (smoothly, starting along the normal).
const LIE_DOWN: f64 = 0.3;
/// How much of its height above the surface (up to a step) a combed
/// strand settles back per step.
const SETTLE: f64 = 0.5;
/// How far past side-on (normal · comb, 0 to 1) the surface turns to
/// face the comb before a combed strand hangs along it outright, with no
/// push out from the surface or settle back onto it. Blending over this
/// band leaves no step where hair from above meets hair rooted below.
const HANG_BAND: f64 = 0.3;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct StrandGrowOp {
    /// How many strands.
    pub count: u32,
    /// Each strand's length, metres.
    pub length: f64,
    /// Up to this share shorter, at random.
    pub length_random: f64,
    /// Spans per strand.
    pub segments: u32,
    /// How far each strand turns from the normal towards the comb by its
    /// tip, 0 to 1.
    pub lean: f64,
    /// The comb direction, in the item's space.
    pub comb_x: f64,
    pub comb_y: f64,
    pub comb_z: f64,
    /// 0 none, 1 X, 2 Y, 3 Z: the axis across the parting.
    pub part_axis: u32,
    /// Where the parting crosses that axis, metres.
    pub part_offset: f64,
    /// The radius strands wind round their line by, metres (0: straight).
    pub curl_radius: f64,
    /// How many times a strand winds round over its length.
    pub curl_turns: f64,
    /// A weight map of the surface: where it is higher, more strands grow
    /// (empty: evenly).
    pub density_map: String,
    /// A weight map of the surface that scales each strand's length
    /// (empty: none).
    pub length_map: String,
    /// The UV map the images are read through (empty: the first).
    pub uv_map: String,
    /// An image file: where it is brighter, more strands grow.
    pub density_image: String,
    /// An image file that scales each strand's length (white = 1).
    pub length_image: String,
    /// Every this-many-th strand is a guide (0: no guides).
    pub guide_every: u32,
    /// How many clump centres without guides (with guides, the guides
    /// are the centres; 0: none).
    pub clumps: u32,
    /// How far strands gather to their clump centre by the tip, 0 to 1.
    pub clump: f64,
    /// How far, at most, each point is shaken at random by the tip.
    pub frizz: f64,
    /// Each strand's thickness at the root, metres (0: no widths map).
    pub width: f64,
    /// The thickness at the tip, a share of Width.
    pub tip_width: f64,
    /// The strands' material (empty: the default).
    pub material: String,
    pub seed: u32,
    /// Keep the polygons the strands grow from.
    pub keep_surface: bool,
    /// Weight roots in the Pin map.
    pub pin_roots: bool,
}

impl Default for StrandGrowOp {
    /// Provisional: a sparse short fur.
    fn default() -> Self {
        Self {
            count: 200,
            length: 0.1,
            length_random: 0.2,
            segments: 12,
            lean: 0.0,
            comb_x: 0.0,
            comb_y: -1.0,
            comb_z: 0.0,
            part_axis: 0,
            part_offset: 0.0,
            curl_radius: 0.0,
            curl_turns: 3.0,
            density_map: String::new(),
            length_map: String::new(),
            uv_map: String::new(),
            density_image: String::new(),
            length_image: String::new(),
            guide_every: 0,
            clumps: 0,
            clump: 0.0,
            frizz: 0.0,
            width: 0.001,
            tip_width: 0.2,
            material: String::new(),
            seed: 1,
            keep_surface: true,
            pin_roots: false,
        }
    }
}

/// A small deterministic random stream (SplitMix64).
struct Stream(u64);

impl Stream {
    fn new(seed: u32, salt: u64) -> Stream {
        Stream((u64::from(seed) ^ salt).wrapping_mul(0x2545_F491_4F6C_DD1D))
    }

    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        (z >> 11) as f64 / (1u64 << 53) as f64
    }

    /// A random vector, each part −1 to 1.
    fn vector(&mut self) -> DVec3 {
        DVec3::new(self.next(), self.next(), self.next()) * 2.0 - DVec3::ONE
    }
}

/// What the strands grow from: the input with its triangles, normals,
/// maps and images.
struct Surface<'a> {
    mesh: &'a Mesh,
    tris: Vec<Tri>,
    normals: Vec<DVec3>,
    density: Option<&'a [f64]>,
    length: Option<&'a [f64]>,
    uvs: Option<&'a [Vec<Option<DVec2>>]>,
    density_image: Option<Arc<ImageValues>>,
    length_image: Option<Arc<ImageValues>>,
    /// For combed strands, the whole mesh's polygons (not only the
    /// chosen ones, so hair follows the head past its scalp).
    whole: Option<NearSurface>,
}

impl<'a> Surface<'a> {
    fn new(op: &StrandGrowOp, ground: &'a Ground) -> Result<Surface<'a>> {
        let (mesh, faces) = (&*ground.mesh, ground.faces.as_slice());
        let density = ground.density.as_deref();
        let image = |path: &str| -> Result<Option<Arc<ImageValues>>> {
            match path.trim() {
                "" => Ok(None),
                path => image_values(path).map(Some),
            }
        };
        let uvs = uv_map(mesh, &op.uv_map);
        let wants_uvs = !op.density_image.trim().is_empty() || !op.length_image.trim().is_empty();
        if wants_uvs && uvs.is_none() {
            return Err(format!("the surface has no UV map {:?}", op.uv_map.trim()));
        }
        let tris = triangles(mesh, faces, density);
        Ok(Surface {
            mesh,
            tris,
            whole: (op.lean > 0.0).then(|| NearSurface::new(mesh)),
            normals: smooth_normals(mesh, faces),
            density,
            length: ground.length.as_deref(),
            uvs,
            density_image: image(&op.density_image)?,
            length_image: image(&op.length_image)?,
        })
    }

    /// The smooth normal of the surface's nearest place to `p`, and how
    /// far `p` is above it (0 below it).
    fn near(&self, p: DVec3) -> Option<(DVec3, f64)> {
        let (place, normal) = self.whole.as_ref()?.nearest(self.mesh, p)?;
        Some((normal, (p - place).dot(normal).max(0.0)))
    }

    /// The share of strands kept at `root`.
    fn kept(&self, root: &Root) -> f64 {
        let tri = &self.tris[root.tri];
        let mut keep = kept_share(self.density, tri, root);
        if let Some(image) = &self.density_image {
            keep *= image_share(image, self.uvs, tri, root);
        }
        keep
    }

    /// What the maps and images scale the length at `root` by.
    fn length_scale(&self, root: &Root) -> f64 {
        let tri = &self.tris[root.tri];
        let mut scale: f64 = self.length.map_or(1.0, |l| value_at(l, tri, root));
        if let Some(image) = &self.length_image {
            let uv = self.uvs.and_then(|uvs| uv_at(uvs, tri, root));
            scale *= uv.map_or(0.0, |uv| image.at(uv.x, uv.y));
        }
        scale.max(0.0)
    }
}

impl TypedOp for StrandGrowOp {
    /// How the item draws smooth polygons: roots sit on that surface.
    fn scene_reads(_values: &serde_json::Value, scene: &Scene, item: u64) -> Vec<f64> {
        settings_reads(scene, item)
    }

    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        let input = ctx.input;
        let chosen = ctx.chosen()?;
        let faces: Vec<usize> = if chosen.is_empty() {
            (0..input.faces.len()).collect()
        } else {
            chosen.iter().map(|&f| f as usize).collect()
        };
        let settings = settings_of(ctx.reads);
        let ground = Ground::new(
            input,
            faces,
            &settings,
            [&self.density_map, &self.length_map],
        );
        let surface = Surface::new(self, &ground)?;
        let mut out = if self.keep_surface {
            input.clone()
        } else {
            Mesh::default()
        };
        if surface.tris.last().is_none_or(|t| t.upto <= TINY) {
            return Ok(out);
        }
        let mut strands = self.grow(&surface);
        self.gather(&mut strands);
        self.shake(&mut strands);
        self.write(&mut out, &strands);
        Ok(out)
    }
}

impl StrandGrowOp {
    /// Every strand's points, root first.
    fn grow(&self, surface: &Surface) -> Vec<Vec<DVec3>> {
        let tris = &surface.tris;
        let total = tris.last().map_or(0.0, |t| t.upto);
        let segments = self.segments.clamp(1, MOST_SEGMENTS);
        let want = self.count.min(MOST_STRANDS) as usize;
        let tries = match surface.density_image {
            Some(_) => IMAGE_TRIES,
            None => DENSITY_TRIES,
        };
        let mut random = Stream::new(self.seed, 0);
        let mut out = Vec::with_capacity(want);
        for _ in 0..want * tries {
            if out.len() == want {
                break;
            }
            let pick = random.next() * total;
            let k = tris.partition_point(|t| t.upto < pick).min(tris.len() - 1);
            let at = (random.next(), random.next());
            let root = root_on(surface.mesh, &surface.normals, (tris, k), at);
            let long = self.length * (1.0 - self.length_random.clamp(0.0, 1.0) * random.next());
            let long = long * surface.length_scale(&root);
            let phase = random.next() * std::f64::consts::TAU;
            if random.next() <= surface.kept(&root) && long > TINY {
                out.push(self.strand(surface, &root, (long, phase), segments));
            }
        }
        out
    }

    /// The comb and the parting's way away from it at `root` (zero
    /// without Lean or a parting).
    fn comb_at(&self, root: &Root) -> (DVec3, DVec3) {
        if self.lean <= 0.0 {
            return (DVec3::ZERO, DVec3::ZERO);
        }
        let comb = DVec3::new(self.comb_x, self.comb_y, self.comb_z).normalize_or_zero();
        let mut away = DVec3::ZERO;
        if let 1..=3 = self.part_axis {
            let axis = (self.part_axis - 1) as usize;
            away[axis] = (root.place[axis] - self.part_offset).signum();
        }
        (comb, away)
    }

    /// One strand's points from `root`, `long` metres, its curl starting
    /// at `phase`. Each step goes between the surface's normal nearest it
    /// and the comb laid flat on the surface there, so a combed strand
    /// follows the surface's curve.
    fn strand(
        &self,
        surface: &Surface,
        root: &Root,
        (long, phase): (f64, f64),
        segments: u32,
    ) -> Vec<DVec3> {
        let step = long / f64::from(segments);
        let side = root.normal.any_orthonormal_vector();
        let other = root.normal.cross(side);
        let (comb, away) = self.comb_at(root);
        let lean = self.lean.clamp(0.0, 1.0);
        let mut line = root.place;
        let mut points = Vec::with_capacity(segments as usize + 1);
        for i in 0..=segments {
            let u = f64::from(i) / f64::from(segments);
            let ramp = (u / CURL_RAMP).min(1.0);
            let angle = phase + self.curl_turns * std::f64::consts::TAU * u;
            let curl = (side * angle.cos() + other * angle.sin()) * (self.curl_radius * ramp);
            points.push(line + curl);
            let near = match i {
                0 => None,
                _ => surface.near(line),
            };
            let (normal, height) = near.unwrap_or((root.normal, 0.0));
            // The comb laid flat while the surface faces away from it;
            // where it turns to face it (under a head), straight on
            // instead of wrapping under. The parting turns strands only as
            // far as the comb has no way along the surface (on the crown).
            let lay = |v: DVec3| v - normal * normal.dot(v).min(0.0);
            let flat = lay(comb);
            let flat = flat + lay(away) * (1.0 - flat.length()).max(0.0);
            let dir = if flat.length() > NO_COMB {
                // The turn is over by Lie Down along, so hair lies down
                // close to the surface, and it settles back towards it.
                // Measured at the middle of the step, so the first step
                // already leans instead of standing straight up (which
                // left small arches where hair lies flat at once).
                let t = ((u + 0.5 / f64::from(segments)) / LIE_DOWN).min(1.0);
                let w = lean * t * t * (3.0 - 2.0 * t);
                // Where the surface turns to face the comb the strand
                // hangs along it: no push out, no settle.
                let f = (normal.dot(comb) / HANG_BAND).clamp(0.0, 1.0);
                let hang = f * f * (3.0 - 2.0 * f);
                // Settling starts as the turn does, so the root doesn't
                // hook back onto the surface after its first step.
                let settle = (height / step).min(1.0) * SETTLE * w * t * (1.0 - hang);
                normal * ((1.0 - w) * (1.0 - hang) - settle) + flat.normalize() * w
            } else {
                normal
            };
            line += dir.normalize_or(normal) * step;
        }
        points
    }

    /// The clump centres: the guides, else the first Clumps strands.
    fn centres(&self, count: usize) -> Vec<usize> {
        match (self.guide_every, self.clumps) {
            (0, n) => (0..count.min(n as usize)).collect(),
            (every, _) => (0..count).step_by(every as usize).collect(),
        }
    }

    /// Pulls each strand towards its nearest clump centre (moved so their
    /// roots meet), by Clump at the tip and less towards the root.
    fn gather(&self, strands: &mut [Vec<DVec3>]) {
        let share = self.clump.clamp(0.0, 1.0);
        let centres = self.centres(strands.len());
        if share <= 0.0 || centres.is_empty() {
            return;
        }
        let shapes: Vec<Vec<DVec3>> = centres.iter().map(|&c| strands[c].clone()).collect();
        for (i, strand) in strands.iter_mut().enumerate() {
            if centres.binary_search(&i).is_ok() {
                continue;
            }
            let root = strand[0];
            let near = |c: &&Vec<DVec3>| c[0].distance_squared(root);
            let Some(centre) = shapes.iter().min_by(|a, b| near(a).total_cmp(&near(b))) else {
                continue;
            };
            let n = (strand.len() - 1).max(1) as f64;
            for (k, p) in strand.iter_mut().enumerate().skip(1) {
                let Some(c) = centre.get(k) else {
                    break;
                };
                let target = *c - centre[0] + root;
                *p += (target - *p) * (share * k as f64 / n);
            }
        }
    }

    /// Shakes each point (the roots excepted) at random by up to Frizz,
    /// growing towards the tip.
    fn shake(&self, strands: &mut [Vec<DVec3>]) {
        if self.frizz <= 0.0 {
            return;
        }
        let mut random = Stream::new(self.seed, 0x5EED_F122);
        for strand in strands {
            let n = (strand.len() - 1).max(1) as f64;
            for (k, p) in strand.iter_mut().enumerate().skip(1) {
                *p += random.vector() * (self.frizz * k as f64 / n);
            }
        }
    }

    /// The strands as polylines of `out`, with their weight maps.
    fn write(&self, out: &mut Mesh, strands: &[Vec<DVec3>]) {
        let (mut roots, mut pins) = (BTreeMap::new(), Vec::new());
        let (mut guides, mut along) = (BTreeMap::new(), BTreeMap::new());
        let mut widths = BTreeMap::new();
        let material = Tag::new(self.material.trim());
        for (s, points) in strands.iter().enumerate() {
            let first = out.vertices.len() as u32;
            let f = push_curve(out, points, CurveKind::Line, false, None);
            if !material.is_empty() {
                out.faces[f].material = material;
            }
            roots.insert(first, vec![1.0]);
            pins.extend([first, first + 1]);
            if self.guide_every > 0 && s % self.guide_every as usize == 0 {
                guides.insert(first, vec![1.0]);
            }
            let n = (points.len() - 1).max(1) as f64;
            for k in 0..points.len() {
                let u = k as f64 / n;
                along.insert(first + k as u32, vec![u]);
                let thick = self.width * (1.0 + (self.tip_width - 1.0) * u);
                widths.insert(first + k as u32, vec![thick.max(0.0)]);
            }
        }
        if self.width > 0.0 {
            weight(out, WIDTHS_MAP, widths);
        }
        weight(out, ROOTS_MAP, roots);
        weight(out, ALONG_MAP, along);
        weight(out, GUIDES_MAP, guides);
        if self.pin_roots {
            crate::physics_cloth::set_weights(out, crate::physics_cloth::PIN_MAP, &pins, true);
        }
    }
}

/// Sets weight map `name` of `mesh` to `points`.
fn weight(mesh: &mut Mesh, name: &str, points: BTreeMap<u32, Vec<f64>>) {
    if points.is_empty() {
        return;
    }
    mesh.attributes.typed_maps.insert(
        name.into(),
        TypedMap {
            kind: "weight1".into(),
            dimension: 1,
            zero_default: true,
            points,
            corners: Vec::new(),
        },
    );
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    vec![Arc::new(Typed::<StrandGrowOp>::new(
        ID,
        "Grow Strands",
        "Curves",
        true,
        vec![
            count("count", "Strands", 1, MOST_STRANDS),
            distance("length", "Length"),
            Field::new("lengthRandom", "Length Random", FieldKind::Percent),
            count("segments", "Segments", 1, MOST_SEGMENTS),
            Field::new("lean", "Lean", FieldKind::Percent),
            Field::new("combX", "Comb X", FieldKind::Number),
            Field::new("combY", "Comb Y", FieldKind::Number),
            Field::new("combZ", "Comb Z", FieldKind::Number),
            choice("partAxis", "Part", &["None", "X", "Y", "Z"]),
            distance("partOffset", "Part Offset"),
            distance("curlRadius", "Curl Radius"),
            Field::new("curlTurns", "Curl Turns", FieldKind::Number),
            Field::new("densityMap", "Density Map", FieldKind::Text),
            Field::new("lengthMap", "Length Map", FieldKind::Text),
            Field::new("uvMap", "UV Map", FieldKind::Text),
            Field::new("densityImage", "Density Image", FieldKind::Text),
            Field::new("lengthImage", "Length Image", FieldKind::Text),
            count("guideEvery", "Guide Every", 0, 10_000),
            count("clumps", "Clumps", 0, MOST_STRANDS),
            Field::new("clump", "Clump", FieldKind::Percent),
            distance("frizz", "Frizz"),
            distance("width", "Width"),
            Field::new("tipWidth", "Tip Width", FieldKind::Percent),
            Field::new("material", "Material", FieldKind::Text),
            count("seed", "Seed", 0, 100_000),
            check("keepSurface", "Keep Surface"),
            check("pinRoots", "Pin Roots"),
        ],
    ))]
}
