//! The made-up huge scenes for the huge-scene test (guardrails G2,
//! 2026-12-06): generated when a run starts, never checked in, and the
//! same every time (fixed seed), so two runs can be compared.
//!
//! - (a) [`Shape::OneMesh`]: one editable mesh of 20 million triangles
//!   (a 3,162 x 3,162 grid of quads with a wavy surface), as OBJ.
//! - (b) [`Shape::ManyParts`]: 2,000 named lumpy parts of 10,000
//!   triangles each, 20 million in all, as OBJ (like an imported vehicle).
//! - (c) [`Shape::Instanced`]: 4 lumpy meshes of 4,000 triangles shown by
//!   5,000 items (each source and its instances), 20 million triangles
//!   drawn, as an Operandi scene (OBJ has no instances).
//!
//! OBJ is written straight from the formulas, without a mesh in memory, so
//! generating a scene costs no more memory than its import; the same files
//! serve the timing in another application (G6). `scale` shrinks a scene
//! (0.001 is a quick check) while keeping its shape.
use glam::DVec3;
use operandi_core::Face;
use std::io::Write;
use std::path::{Path, PathBuf};

/// The seed every scene starts from. Change it and every limit changes.
const SEED: u64 = 0x0DE5_A11D_2026_1206;

/// Triangles in each full-size scene.
pub(crate) const TRIANGLES: u64 = 20_000_000;

/// (b): parts, and the lumpy sphere each is made of (segments around,
/// rings from pole to pole): 2 x 100 x 50 = 10,000 triangles.
const PARTS: usize = 2_000;
const PART_SEGMENTS: u32 = 100;
const PART_RINGS: u32 = 51;

/// (c): source meshes, items in all (sources and instances), and each
/// source's sphere: 2 x 80 x 25 = 4,000 triangles.
const SOURCES: usize = 4;
const INSTANCED_ITEMS: usize = 5_000;
const SOURCE_SEGMENTS: u32 = 80;
const SOURCE_RINGS: u32 = 26;

/// How far a part's surface bulges in and out, as a share of its radius.
const LUMP: f64 = 0.15;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shape {
    OneMesh,
    ManyParts,
    Instanced,
}

impl Shape {
    pub(crate) const ALL: [Shape; 3] = [Shape::OneMesh, Shape::ManyParts, Shape::Instanced];

    /// The short name used in result lines and the limits file.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Shape::OneMesh => "a_one_mesh",
            Shape::ManyParts => "b_many_parts",
            Shape::Instanced => "c_instanced",
        }
    }

    pub(crate) fn from_label(s: &str) -> Option<Shape> {
        Shape::ALL
            .into_iter()
            .find(|shape| shape.label() == s || shape.label().starts_with(&format!("{s}_")))
    }

    /// Writes the scene into `dir` (kept if it is already there from the
    /// same scale) and returns its path.
    pub(crate) fn write(self, dir: &Path, scale: f64) -> std::io::Result<PathBuf> {
        std::fs::create_dir_all(dir)?;
        let ext = if self == Shape::Instanced {
            "opscene"
        } else {
            "obj"
        };
        let path = dir.join(format!("huge_{}_x{scale}.{ext}", self.label()));
        if path.exists() {
            return Ok(path);
        }
        // Written beside, then renamed: a run stopped half way leaves no
        // half file that the next run would take for a whole one.
        let partial = dir.join(format!("partial_{}_x{scale}.{ext}", self.label()));
        match self {
            Shape::OneMesh => write_obj(&partial, |out| one_mesh(out, scale))?,
            Shape::ManyParts => write_obj(&partial, |out| many_parts(out, scale, false))?,
            Shape::Instanced => instanced_scene(&partial, scale)?,
        }
        std::fs::rename(&partial, &path)?;
        Ok(path)
    }
}

/// Material tags scene (b)'s tagged copy gives its parts in turn: about
/// as many as the surfaces of a real many-part model (a tester's
/// motorbike had 15 groups in its Shader Tree, 2026-12-06).
pub(crate) const TAGS: usize = 15;

/// The material tag of part `p` in the tagged copy of (b).
pub(crate) fn tag(p: usize) -> String {
    format!("Surface_{:02}", p % TAGS)
}

/// Scene (b) with a material tag on every part ([`tag`]), for the
/// material-edit action; a file of its own, so the other actions' scene
/// stays as their limits were measured on.
pub(crate) fn write_tagged(dir: &Path, scale: f64) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join(format!("huge_b_many_parts_tagged_x{scale}.obj"));
    if path.exists() {
        return Ok(path);
    }
    let partial = dir.join(format!("partial_b_many_parts_tagged_x{scale}.obj"));
    write_obj(&partial, |out| many_parts(out, scale, true))?;
    std::fs::rename(&partial, &path)?;
    Ok(path)
}

/// A small, fixed random sequence (SplitMix64): the same numbers on
/// every machine, with no dependency.
struct Random(u64);
impl Random {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        (z >> 11) as f64 / (1u64 << 53) as f64
    }
    fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.next()
    }
}

fn write_obj(
    path: &Path,
    body: impl FnOnce(&mut dyn Write) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let mut out = std::io::BufWriter::with_capacity(4 << 20, std::fs::File::create(path)?);
    writeln!(
        out,
        "# Operandi huge-scene test scene (generated; seed {SEED:#x})"
    )?;
    body(&mut out)?;
    out.flush()
}

/// The grid size for (a): `n` x `n` quads, two triangles each.
fn grid_size(scale: f64) -> u32 {
    ((TRIANGLES as f64 * scale / 2.).sqrt().round() as u32).max(2)
}

/// (a) One wavy grid, 100 units across.
fn one_mesh(out: &mut dyn Write, scale: f64) -> std::io::Result<()> {
    let n = grid_size(scale);
    writeln!(out, "o Terrain")?;
    for j in 0..=n {
        for i in 0..=n {
            let (x, y) = (i as f64 / n as f64 - 0.5, j as f64 / n as f64 - 0.5);
            let z = 0.02 * (x * 37.).sin() * (y * 29.).cos() + 0.05 * (x * 5.).cos();
            writeln!(out, "v {:.5} {:.5} {:.5}", x * 100., z * 100., y * 100.)?;
        }
    }
    for j in 0..n {
        for i in 0..n {
            // OBJ counts points from 1.
            let a = j * (n + 1) + i + 1;
            writeln!(out, "f {a} {} {} {}", a + 1, a + n + 2, a + n + 1)?;
        }
    }
    Ok(())
}

/// A lumpy sphere's points: the two poles, then `rings - 1` rings of
/// `segments` points, `bulge` shaping the radius.
fn lumpy_points(segments: u32, rings: u32, bulge: impl Fn(f64, f64) -> f64) -> Vec<DVec3> {
    let mut points = vec![DVec3::new(0., 1., 0.), DVec3::new(0., -1., 0.)];
    for r in 1..rings {
        let phi = std::f64::consts::PI * r as f64 / rings as f64;
        for s in 0..segments {
            let theta = std::f64::consts::TAU * s as f64 / segments as f64;
            let radius = bulge(theta, phi);
            points.push(
                DVec3::new(phi.sin() * theta.cos(), phi.cos(), phi.sin() * theta.sin()) * radius,
            );
        }
    }
    points
}

/// The polygons of [`lumpy_points`] (0-based): a fan of triangles at each
/// pole, quads between.
fn lumpy_polygons(segments: u32, rings: u32) -> Vec<Vec<u32>> {
    let ring = |r: u32, s: u32| 2 + (r - 1) * segments + s % segments;
    let mut polygons = Vec::new();
    for s in 0..segments {
        polygons.push(vec![0, ring(1, s + 1), ring(1, s)]);
        polygons.push(vec![1, ring(rings - 1, s), ring(rings - 1, s + 1)]);
    }
    for r in 1..rings - 1 {
        for s in 0..segments {
            polygons.push(vec![
                ring(r, s),
                ring(r, s + 1),
                ring(r + 1, s + 1),
                ring(r + 1, s),
            ]);
        }
    }
    polygons
}

/// A random bulge pattern for one part.
fn random_bulge(random: &mut Random) -> impl Fn(f64, f64) -> f64 + use<> {
    let (k1, k2) = (
        random.between(2., 7.).round(),
        random.between(2., 7.).round(),
    );
    let (p1, p2) = (random.between(0., 6.3), random.between(0., 6.3));
    move |theta: f64, phi: f64| 1. + LUMP * (k1 * theta + p1).sin() * (k2 * phi + p2).cos()
}

/// Room each part gets on the field, in units.
const SPACING: f64 = 2.5;

/// Where row or column `k` of a `side`-wide field lies, the field centred
/// on the origin so the view's first framing sees all of it.
fn field(k: usize, side: usize) -> f64 {
    (k as f64 - (side as f64 - 1.) / 2.) * SPACING
}

/// Scaled counts, never below a handful so a tiny run still has shape.
fn scaled(count: usize, scale: f64) -> usize {
    ((count as f64 * scale).round() as usize).max(4)
}

/// (b) Parts on a jittered square field, each named, sized and lumped at
/// random.
fn many_parts(out: &mut dyn Write, scale: f64, tagged: bool) -> std::io::Result<()> {
    let parts = scaled(PARTS, scale);
    let polygons = lumpy_polygons(PART_SEGMENTS, PART_RINGS);
    let side = (parts as f64).sqrt().ceil() as usize;
    let mut random = Random(SEED);
    let mut first = 1u64;
    for p in 0..parts {
        let bulge = random_bulge(&mut random);
        let size = random.between(0.3, 1.0);
        let at = DVec3::new(
            field(p % side, side) + random.between(-0.4, 0.4),
            random.between(0., 1.5),
            field(p / side, side) + random.between(-0.4, 0.4),
        );
        let points = lumpy_points(PART_SEGMENTS, PART_RINGS, bulge);
        writeln!(out, "o Part_{p:04}")?;
        if tagged {
            writeln!(out, "usemtl {}", tag(p))?;
        }
        for v in &points {
            let v = at + *v * size;
            writeln!(out, "v {:.5} {:.5} {:.5}", v.x, v.y, v.z)?;
        }
        for polygon in &polygons {
            write!(out, "f")?;
            for &i in polygon {
                write!(out, " {}", first + u64::from(i))?;
            }
            writeln!(out)?;
        }
        first += points.len() as u64;
    }
    Ok(())
}

/// (c) Built as a scene and saved in Operandi's own format.
fn instanced_scene(path: &Path, scale: f64) -> std::io::Result<()> {
    let to_io = |e: String| std::io::Error::other(e);
    let mut scene = operandi_core::Scene::default();
    let mut random = Random(SEED ^ 0xC);
    let polygons = lumpy_polygons(SOURCE_SEGMENTS, SOURCE_RINGS);
    let mut sources = Vec::new();
    for s in 0..SOURCES {
        scene
            .new_mesh_named(Some(format!("Source_{s}")))
            .map_err(to_io)?;
        let item = scene.items.last_mut().expect("just added");
        let mut mesh = operandi_core::Mesh {
            vertices: lumpy_points(SOURCE_SEGMENTS, SOURCE_RINGS, random_bulge(&mut random)),
            ..Default::default()
        };
        for p in &polygons {
            mesh.faces.push(Face {
                vertices: p.clone(),
                uv: None,
                material: Default::default(),
                smooth: false,
                part: None,
                material_label: None,
            });
        }
        item.mesh = mesh.into();
        sources.push(item.id);
    }
    let items = scaled(INSTANCED_ITEMS, scale).max(SOURCES);
    let side = (items as f64).sqrt().ceil() as usize;
    for k in 0..items {
        let at = DVec3::new(
            field(k % side, side) + random.between(-0.4, 0.4),
            random.between(0., 1.5),
            field(k / side, side) + random.between(-0.4, 0.4),
        );
        let turn = random.between(0., 360.);
        let size = random.between(0.3, 1.0);
        if k < SOURCES {
            let item = scene.item_mut(sources[k]).expect("source");
            item.transform.translation = at;
            continue;
        }
        let source = sources[k % SOURCES];
        let mut instance = scene.item(source).expect("source").clone();
        instance.id = scene.next_id;
        scene.next_id += 1;
        instance.name = format!("Instance_{k:04}");
        instance.instance_of = Some(source);
        instance.transform.translation = at;
        instance.transform.rotation = DVec3::new(0., turn, 0.);
        instance.transform.scale = DVec3::splat(size);
        scene.items.push(instance);
    }
    scene.select_item(None);
    operandi_core::persistence::save(path, &scene).map_err(to_io)
}

/// A box around everything in the scene at `scale`, for the first view.
pub(crate) fn bounds(shape: Shape, scale: f64) -> (DVec3, DVec3) {
    let count = match shape {
        // The grid is 100 units across, its waves within 7 units.
        Shape::OneMesh => return (DVec3::new(-50., -7., -50.), DVec3::new(50., 7., 50.)),
        Shape::ManyParts => scaled(PARTS, scale),
        Shape::Instanced => scaled(INSTANCED_ITEMS, scale).max(SOURCES),
    };
    let side = (count as f64).sqrt().ceil() as usize;
    // The outermost centres, plus jitter and the largest part's radius
    // with its lumps.
    let reach = field(side - 1, side) + 0.4 + 1.0 * (1. + LUMP);
    (
        DVec3::new(-reach, -1.2, -reach),
        DVec3::new(reach, 2.7, reach),
    )
}

/// Triangles each scene draws at `scale` (what its import should show).
pub(crate) fn triangles(shape: Shape, scale: f64) -> u64 {
    let sphere = |s: u32, r: u32| 2 * u64::from(s) * u64::from(r - 1);
    match shape {
        Shape::OneMesh => 2 * u64::from(grid_size(scale)).pow(2),
        Shape::ManyParts => scaled(PARTS, scale) as u64 * sphere(PART_SEGMENTS, PART_RINGS),
        Shape::Instanced => {
            scaled(INSTANCED_ITEMS, scale).max(SOURCES) as u64
                * sphere(SOURCE_SEGMENTS, SOURCE_RINGS)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_size_scenes_hold_20_million_triangles() {
        for shape in Shape::ALL {
            let t = triangles(shape, 1.);
            assert!(
                t.abs_diff(TRIANGLES) < TRIANGLES / 100,
                "{shape:?} has {t} triangles"
            );
        }
    }

    #[test]
    fn the_random_sequence_is_fixed() {
        let mut r = Random(SEED);
        let first: Vec<f64> = (0..3).map(|_| r.next()).collect();
        let mut again = Random(SEED);
        assert_eq!(first, (0..3).map(|_| again.next()).collect::<Vec<_>>());
        assert!(first.iter().all(|v| (0. ..1.).contains(v)));
    }

    #[test]
    fn lumpy_spheres_are_closed() {
        let polygons = lumpy_polygons(8, 5);
        // Every edge is used twice, once each way.
        let mut edges = std::collections::HashMap::new();
        for p in &polygons {
            for k in 0..p.len() {
                *edges.entry((p[k], p[(k + 1) % p.len()])).or_insert(0) += 1;
            }
        }
        for (&(a, b), &n) in &edges {
            assert_eq!(n, 1, "edge {a}-{b}");
            assert_eq!(edges.get(&(b, a)), Some(&1), "edge {a}-{b} has its twin");
        }
        assert_eq!(lumpy_points(8, 5, |_, _| 1.).len(), 2 + 4 * 8);
    }

    #[test]
    fn labels_name_each_scene_by_letter_or_whole() {
        for (letter, shape) in ["a", "b", "c"].into_iter().zip(Shape::ALL) {
            assert_eq!(Shape::from_label(letter), Some(shape));
            assert_eq!(Shape::from_label(shape.label()), Some(shape));
        }
        assert_eq!(Shape::from_label("d"), None);
    }

    /// The box a first view frames holds every point a part can reach.
    #[test]
    fn bounds_hold_the_outermost_parts() {
        for shape in [Shape::ManyParts, Shape::Instanced] {
            let (lo, hi) = bounds(shape, 1.);
            let count = if shape == Shape::ManyParts {
                PARTS
            } else {
                INSTANCED_ITEMS
            };
            let side = (count as f64).sqrt().ceil() as usize;
            let far = field(side - 1, side) + 0.4 + 1. + LUMP;
            assert!(hi.x >= far && lo.x <= -far, "{shape:?}: {lo} {hi}");
            assert!(hi.z >= far && lo.z <= -far, "{shape:?}: {lo} {hi}");
        }
        let (lo, hi) = bounds(Shape::OneMesh, 1.);
        assert!(lo.x <= -50. && hi.x >= 50.);
    }

    /// Small copies of all three import and show the triangles they
    /// should, and writing again gives the same bytes.
    #[test]
    fn small_scenes_import_whole_and_repeat_exactly() {
        let dir = std::env::temp_dir().join(format!("operandi-huge-shapes-{}", std::process::id()));
        let scale = 0.0005;
        for shape in Shape::ALL {
            let path = shape.write(&dir, scale).unwrap();
            let bytes = std::fs::read(&path).unwrap();
            std::fs::remove_file(&path).unwrap();
            let again = shape.write(&dir, scale).unwrap();
            assert!(std::fs::read(&again).unwrap() == bytes, "{shape:?} repeats");

            let mut a = crate::Operandi::empty();
            if shape == Shape::Instanced {
                a.open(path.clone());
            } else {
                a.import_interchange(path.clone());
            }
            let scene = &a.editor.scene;
            let by_id: std::collections::HashMap<u64, &operandi_core::Item> =
                scene.items.iter().map(|i| (i.id, i)).collect();
            let drawn: u64 = scene
                .items
                .iter()
                .map(|i| {
                    let shown = i.instance_of.and_then(|s| by_id.get(&s)).unwrap_or(&i);
                    shown
                        .mesh
                        .faces
                        .iter()
                        .map(|f| f.vertices.len() as u64 - 2)
                        .sum::<u64>()
                })
                .sum();
            assert_eq!(drawn, triangles(shape, scale), "{shape:?}: {}", a.status);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
