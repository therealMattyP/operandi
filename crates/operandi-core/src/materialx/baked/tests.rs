use super::*;
use crate::backdrop::ImageColorspace;
use crate::materials::dot_field::DotField;
use crate::procedural::Pattern;
use crate::shader_eval::{AoToward, Input, Mix, NodeUse, PatternLookup, ShadingPoint};
use crate::shader_tree::NodeKind;
use crate::{Mesh, material::DEFAULT_MATERIAL, mesh::Face};
use glam::{DVec2, DVec3};
use std::path::Path;
use std::sync::Arc;

const SIZE: u32 = 128;
const UV: &str = "Texture";
/// Half the test floor's side, metres.
const HALF: f64 = 2.;

fn surface(inputs: Vec<(Input, Expr)>) -> Principled {
    Principled {
        kit: None,
        inputs,
        shader: Default::default(),
        bump: None,
        normal_map: None,
        displacement: None,
        coat_bump: 1.,
        see_through: None,
        rounded_edge: None,
        absorption: None,
        scatter: None,
        thin_walled: false,
        glass_principled: false,
        node: None,
        stack: None,
        values: Vec::new(),
    }
}

fn rough(e: Expr) -> Principled {
    surface(vec![(Input::Roughness, e)])
}

fn ao(distance: f64) -> Expr {
    Expr::Occlusion {
        rays: 16,
        distance,
        same_surface: false,
        inside: false,
        toward: AoToward::Normal,
    }
}

/// `of` with a setting changed.
fn with(of: Expr, change: impl FnOnce(&mut bool, &mut bool, &mut AoToward)) -> Expr {
    let mut e = of;
    if let Expr::Occlusion {
        same_surface,
        inside,
        toward,
        ..
    } = &mut e
    {
        change(same_surface, inside, toward);
    }
    e
}

fn polygon(corners: &[DVec3], uvs: &[DVec2], mesh: &mut Mesh) {
    let first = mesh.vertices.len() as u32;
    mesh.vertices.extend(corners);
    mesh.faces.push(Face {
        vertices: (first..first + corners.len() as u32).collect(),
        uv: None,
        material: DEFAULT_MATERIAL.into(),
        smooth: false,
        part: None,
        material_label: None,
    });
    let row = uvs.iter().map(|uv| Some(*uv)).collect();
    mesh.uv_maps.entry(UV.into()).or_default().push(row);
}

/// A floor `HALF` each way facing up, x and z running along u and v.
fn floor() -> Mesh {
    let mut mesh = Mesh::default();
    let uvs = [(0., 0.), (0., 1.), (1., 1.), (1., 0.)].map(|(u, v)| DVec2::new(u, v));
    let at = |uv: DVec2| DVec3::new(uv.x * 2. * HALF - HALF, 0., uv.y * 2. * HALF - HALF);
    polygon(&uvs.map(at), &uvs, &mut mesh);
    mesh
}

fn add(scene: &mut Scene, mesh: Mesh) -> u64 {
    scene.new_mesh().unwrap();
    let item = scene.items.last_mut().unwrap();
    item.mesh = mesh.into();
    item.id
}

/// A 1 m box in the middle of the floor: (scene, floor, box).
fn boxed_floor() -> (Scene, u64, u64) {
    let mut scene = Scene::default();
    let floor = add(&mut scene, floor());
    let middle = DVec3::new(0., 0.5, 0.);
    let on_it = add(&mut scene, Mesh::box_mesh(middle, DVec3::ONE, 1).unwrap());
    (scene, floor, on_it)
}

struct Folder(tempfile::TempDir);

impl Folder {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }
    fn options(&self) -> BakeOptions {
        BakeOptions {
            size: SIZE,
            ..BakeOptions::new(self.0.path().join("pictures"))
        }
    }
    fn files(&self) -> usize {
        std::fs::read_dir(self.0.path().join("pictures")).map_or(0, Iterator::count)
    }
}

/// A baked picture's values, top row first.
fn read(path: &str) -> (u32, Vec<f64>) {
    let file = std::io::BufReader::new(std::fs::File::open(path).unwrap());
    let mut reader = png::Decoder::new(file).read_info().unwrap();
    assert_eq!(
        reader.output_color_type(),
        (png::ColorType::Grayscale, png::BitDepth::Sixteen)
    );
    let mut bytes = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut bytes).unwrap();
    let value = |b: &[u8]| f64::from(u16::from_be_bytes([b[0], b[1]])) / 65535.;
    (info.width, bytes.chunks(2).map(value).collect())
}

/// The one picture a bake made.
fn picture(b: &BakedSurface) -> (u32, Vec<f64>) {
    assert_eq!(b.images.len(), 1, "{:?}", b.notes);
    read(&b.images[0].path)
}

/// The pixel of `picture` over floor point (x, z).
fn at((size, pixels): &(u32, Vec<f64>), x: f64, z: f64) -> f64 {
    let n = f64::from(*size);
    let place = |v: f64| (v + HALF) / (2. * HALF) * n;
    pixels[(n - place(z)) as usize * *size as usize + place(x) as usize]
}

fn mean_and_variance(v: &[f64]) -> (f64, f64) {
    let mean = v.iter().sum::<f64>() / v.len() as f64;
    let spread = v.iter().map(|x| (x - mean).powi(2)).sum::<f64>();
    (mean, spread / v.len() as f64)
}

fn noise(frequency: f64) -> Pattern {
    Pattern::Gabor {
        orientation: 30.,
        frequency,
        bandwidth: 0.2,
        random_offset: 3.7,
        brightness: 0.,
        contrast: 0.,
    }
}

// ------------------------------------------------------------ Gabor Noise

/// The tile is the pattern itself round the origin short of its last cell,
/// and over the seam it runs on as smoothly as inside.
#[test]
fn a_gabor_tile_is_the_pattern_and_repeats_without_a_seam() {
    let pattern = noise(0.0625);
    let period = 8;
    let metres = f64::from(period) / crate::procedural::GABOR_SCALE;
    for i in 0..400 {
        // Between the cells next to the seam, half a period from the origin.
        let s = [-0.37 + 0.0018 * f64::from(i), 0.36 - 0.0017 * f64::from(i)];
        let want = pattern.value(2, [s[0] * metres, s[1] * metres, 0.]);
        assert!((gabor::tile_value(&pattern, period, s) - want).abs() < 1e-9);
    }
    // Kernels are cut off a little above nothing, so steps of up to that
    // height are the noise's own, at a seam and everywhere else.
    let step = 1e-6;
    let jump = |a: [f64; 2], b: [f64; 2]| {
        let [a, b] = [a, b].map(|p| gabor::tile_value(&pattern, period, p));
        (a - b).abs()
    };
    let (mut seam, mut inside) = (0f64, 0f64);
    for i in 0..2000 {
        let t = f64::from(i) / 2000.;
        seam = seam.max(jump([0.5 - step, t], [-0.5, t]));
        seam = seam.max(jump([t, 0.5 - step], [t, -0.5]));
        inside = inside.max(jump([0.4 - step, t], [0.4, t]));
        inside = inside.max(jump([t, 0.4 - step], [t, 0.4]));
        assert!(jump([1., t], [0., t]) < 1e-9 && jump([t, 1.], [t, 0.]) < 1e-9);
    }
    assert!(seam <= inside.max(0.05), "seam {seam}, inside {inside}");
}

/// A tile of 16 cells a side has 256 of them, each with 8 kernels of its
/// own, so its mean strays from the endless pattern's by about the pattern's
/// spread over √256: three times that is allowed. (The endless one is taken
/// over sixteen times as many.)
#[test]
fn a_gabor_tile_is_as_dark_and_as_uneven_as_the_pattern() {
    let pattern = noise(0.0625);
    let folder = Folder::new();
    let options = BakeOptions {
        size: 1024,
        ..folder.options()
    };
    let e = Expr::Pattern(Box::new(PatternLookup {
        pattern: pattern.clone(),
        axis: 2,
        vector: Expr::Const([0.; 3]),
    }));
    let (_, tile) = picture(&bake(&Scene::default(), None, &rough(e), &options));
    // The endless pattern far from the tile.
    let n = 1024;
    let step = 64. / crate::procedural::GABOR_SCALE / f64::from(n);
    let far = |i: i32| 500. + f64::from(i) * step;
    let endless: Vec<f64> = (0..n * n)
        .map(|k| pattern.value(2, [far(k % n), far(k / n), 0.]))
        .collect();
    let (tile, endless) = (mean_and_variance(&tile), mean_and_variance(&endless));
    println!("Gabor tile (mean, variance) {tile:?}, pattern {endless:?}");
    let allowed = 3. * (endless.1 / 256.).sqrt();
    assert!((tile.0 - endless.0).abs() < allowed, "{allowed}");
    // The variance of values between 0 and 1 moves no more than their mean.
    assert!((tile.1 - endless.1).abs() < allowed, "{allowed}");
}

/// Read through the lookup that takes its place, on each axis and through
/// a locator, the picture gives the pattern's value.
#[test]
fn a_baked_gabor_reads_as_the_pattern_did() {
    let folder = Folder::new();
    let options = BakeOptions {
        size: 1024,
        ..folder.options()
    };
    let locator = Expr::Locator(Box::new([
        0., 2., 0., 0.3, 2., 0., 0., 0.4, 0., 0., 1., 0.2,
    ]));
    for axis in 0..3 {
        let before = Expr::Pattern(Box::new(PatternLookup {
            pattern: noise(0.0625),
            axis,
            vector: locator.clone(),
        }));
        let b = bake(&Scene::default(), None, &rough(before.clone()), &options);
        assert!(b.notes.is_empty(), "{:?}", b.notes);
        assert_eq!(b.images[0].colorspace, ImageColorspace::Raw);
        let (size, pixels) = picture(&b);
        let n = f64::from(size);
        let sample = |l: &ImageLookup, uv: [f64; 2]| {
            assert_eq!((l.image, l.extension), (b.images[0].id, Tiling::Repeat));
            let [x, y] = [
                uv[0].rem_euclid(1.) * n - 0.5,
                (1. - uv[1].rem_euclid(1.)) * n - 0.5,
            ];
            let pixel = |i: f64, j: f64| {
                let [i, j] = [i, j].map(|v| v.rem_euclid(n) as usize);
                pixels[j * size as usize + i]
            };
            let (fx, fy) = (x - x.floor(), y - y.floor());
            let row = |j: f64| pixel(x.floor(), j) * (1. - fx) + pixel(x.floor() + 1., j) * fx;
            let v = row(y.floor()) * (1. - fy) + row(y.floor() + 1.) * fy;
            [v, v, v, 1.]
        };
        let (mut worst, mut sum) = (0f64, 0f64);
        for i in 0..200 {
            // Within half a period of the origin, but for its last cell.
            let k = f64::from(i) / 2.;
            let position = [0.1 + 0.0031 * k, 0.2 + 0.0023 * k, 0.05 + 0.0037 * k];
            let point = ShadingPoint {
                position,
                ..Default::default()
            };
            let none = |_: &ImageLookup, _: [f64; 2]| [0.; 4];
            let want = before.eval_at(&point, &none)[0];
            let got = b.surface.inputs[0].1.eval_at(&point, &sample)[0];
            worst = worst.max((want - got).abs());
            sum += (want - got).abs();
        }
        let mean = sum / 200.;
        println!("Gabor lookup, axis {axis}: off by {mean} on average, {worst} at worst");
        // The worst is between two pixels across a speck's steep edge: a
        // quarter wave of slope in 8 pixels, bent most where it turns.
        assert!(mean < 0.005 && worst < 0.1, "axis {axis}: {mean}, {worst}");
    }
}

#[test]
fn a_gabor_tile_grows_for_fine_lines_and_gives_up_past_the_largest() {
    // The starting frequency: 2 waves in 64 pixels.
    assert_eq!(gabor::tile_size(2., 1024), Some((16, 1024)));
    assert_eq!(gabor::tile_size(10., 1024), Some((8, 2560)));
    assert_eq!(gabor::tile_size(50., 1024), Some((8, gabor::MAX_TILE)));
    assert_eq!(gabor::tile_size(65., 1024), None);
    let folder = Folder::new();
    let e = Expr::Pattern(Box::new(PatternLookup {
        pattern: noise(100.),
        axis: 2,
        vector: Expr::Const([0.; 3]),
    }));
    let p = rough(e);
    let b = bake(&Scene::default(), None, &p, &folder.options());
    assert_eq!(b.surface, p);
    assert!(b.notes[0].contains("too fine"), "{:?}", b.notes);
}

// ------------------------------------------------------------- Occlusion

#[test]
fn a_floor_is_dark_by_a_box_and_open_far_from_it() {
    let (scene, floor, _) = boxed_floor();
    let folder = Folder::new();
    let b = bake(&scene, Some(floor), &rough(ao(0.)), &folder.options());
    assert!(b.notes.is_empty(), "{:?}", b.notes);
    let p = picture(&b);
    // Half the sky by an endless wall, a little more by one of 1 m.
    let near = at(&p, 0.52, 0.);
    assert!((0.45..0.65).contains(&near), "near {near}");
    let far = at(&p, 1.95, 1.95);
    assert!(far > 0.95, "far {far}");
    // Under the box, on whose bottom the floor lies: nothing gets out.
    assert!(at(&p, 0., 0.) < 0.02);
    // A distance shorter than the way to the box.
    let short = picture(&bake(
        &scene,
        Some(floor),
        &rough(ao(0.2)),
        &folder.options(),
    ));
    assert!(at(&short, 0.52, 0.) < 0.7);
    assert_eq!(at(&short, 0.8, 0.), 1.);
    assert!(at(&p, 0.8, 0.) < 0.95);
}

/// Cosine-weighted rays: a disc of radius r at height h hides
/// r² / (r² + h²) of them.
#[test]
fn occlusion_under_a_disc_is_the_form_factor() {
    let mut scene = Scene::default();
    let floor = add(&mut scene, floor());
    let mut disc = Mesh::default();
    let corners: Vec<DVec3> = (0..256)
        .map(|k| {
            let a = f64::from(k) / 256. * std::f64::consts::TAU;
            DVec3::new(a.cos(), 0.75, a.sin())
        })
        .collect();
    polygon(&corners, &vec![DVec2::ZERO; 256], &mut disc);
    add(&mut scene, disc);
    let folder = Folder::new();
    let options = BakeOptions {
        rays: 1024,
        size: 64,
        ..folder.options()
    };
    let p = picture(&bake(&scene, Some(floor), &rough(ao(0.)), &options));
    let want = 1. - 1. / (1. + 0.75 * 0.75);
    let got = at(&p, 0., 0.);
    assert!((got - want).abs() < 0.01, "{got} vs {want}");
}

/// Of the default rays, where the box stops half.
#[test]
fn occlusion_noise_is_small_at_the_default_rays() {
    let (scene, floor, _) = boxed_floor();
    let folder = Folder::new();
    let p = picture(&bake(
        &scene,
        Some(floor),
        &rough(ao(0.)),
        &folder.options(),
    ));
    // Along the box's side the true value hardly changes.
    let along: Vec<f64> = (0..12)
        .map(|k| at(&p, 0.55, -0.2 + 0.0333 * f64::from(k)))
        .collect();
    let noise = mean_and_variance(&along).1.sqrt();
    println!("occlusion noise at {DEFAULT_RAYS} rays: {noise}");
    assert!(noise < 0.02, "{noise}");
}

#[test]
fn an_open_floor_is_open_everywhere() {
    let mut scene = Scene::default();
    let floor = add(&mut scene, floor());
    let folder = Folder::new();
    let (_, p) = picture(&bake(
        &scene,
        Some(floor),
        &rough(ao(0.)),
        &folder.options(),
    ));
    assert!(p.iter().all(|v| *v == 1.));
}

#[test]
fn same_surface_sees_the_item_alone() {
    let (scene, floor, on_it) = boxed_floor();
    let folder = Folder::new();
    let same = rough(with(ao(0.), |same, _, _| *same = true));
    let (_, p) = picture(&bake(&scene, Some(floor), &same, &folder.options()));
    assert!(p.iter().all(|v| *v == 1.));
    // Rays into a closed box don't get out, and with a short distance they
    // do except near its edges.
    let into = |distance: f64| {
        let e = with(ao(distance), |same, inside, _| {
            *same = true;
            *inside = true;
        });
        let mut scene = scene.clone();
        let mesh = &mut scene.items.iter_mut().find(|i| i.id == on_it).unwrap().mesh;
        // Each side its own cell of the picture.
        let cell = |f: usize| DVec2::new((f % 3) as f64 / 3., (f / 3) as f64 / 2.);
        let corners = [(0.05, 0.05), (0.28, 0.05), (0.28, 0.45), (0.05, 0.45)];
        let row = |f: usize| {
            corners
                .map(|(u, v)| Some(cell(f) + DVec2::new(u, v)))
                .to_vec()
        };
        let rows = (0..6).map(row).collect();
        mesh.uv_maps.clear();
        mesh.uv_maps.insert(UV.into(), rows);
        let b = bake(&scene, Some(on_it), &rough(e), &folder.options());
        let (size, p) = picture(&b);
        let n = f64::from(size);
        p[((1. - 0.25) * n) as usize * size as usize + (0.165 * n) as usize]
    };
    assert_eq!(into(0.), 0.);
    assert_eq!(into(0.2), 1.);
}

#[test]
fn the_direction_turns_the_rays() {
    let (mut scene, floor, on_it) = boxed_floor();
    // The box hangs under the floor; the floor's front still faces up.
    let hang = |scene: &mut Scene, y: f64| {
        let i = scene.items.iter_mut().find(|i| i.id == on_it).unwrap();
        i.transform.translation.y = y;
    };
    let folder = Folder::new();
    let toward = |scene: &Scene, t: AoToward| {
        let p = rough(with(ao(0.), |_, _, toward| *toward = t));
        bake(scene, Some(floor), &p, &folder.options())
    };
    // Up is the normal's own direction here, so only the name differs.
    let up = picture(&toward(&scene, AoToward::Up));
    assert!(at(&up, 0.52, 0.) < 0.65);
    // Straight up there is no way down: open, as in Cycles.
    let slope = picture(&toward(&scene, AoToward::DownSlope));
    assert_eq!(at(&slope, 0.52, 0.), 1.);
    // Rays go by the world: stand the floor on its edge.
    {
        let i = scene.items.iter_mut().find(|i| i.id == floor).unwrap();
        i.transform.rotation.x = 90.;
    }
    hang(&mut scene, 1.);
    let normal = picture(&toward(&scene, AoToward::Normal));
    let up = picture(&toward(&scene, AoToward::Up));
    assert_ne!(normal.1, up.1);
    let mirror = toward(&scene, AoToward::Reflection);
    assert!(mirror.images.is_empty());
    assert!(mirror.notes[0].contains("Reflection"), "{:?}", mirror.notes);
}

#[test]
fn a_moved_item_makes_another_picture() {
    let (mut scene, floor, on_it) = boxed_floor();
    let folder = Folder::new();
    let p = rough(ao(0.));
    let before = bake(&scene, Some(floor), &p, &folder.options());
    assert_eq!(before, bake(&scene, Some(floor), &p, &folder.options()));
    assert_eq!(folder.files(), 1);
    let i = scene.items.iter_mut().find(|i| i.id == on_it).unwrap();
    i.transform.translation.x = 1.;
    let after = bake(&scene, Some(floor), &p, &folder.options());
    assert_eq!(folder.files(), 2);
    assert_ne!(before.images[0].path, after.images[0].path);
    assert_ne!(before.images[0].id, after.images[0].id);
    let (before, after) = (picture(&before), picture(&after));
    assert!(at(&before, 0., 0.) < 0.02 && at(&after, 0., 0.) > 0.3);
    // Settings count too, and so does the eye: a hidden box hides nothing.
    let i = scene.items.iter_mut().find(|i| i.id == on_it).unwrap();
    i.visible = false;
    let hidden = bake(&scene, Some(floor), &p, &folder.options());
    assert!(picture(&hidden).1.iter().all(|v| *v == 1.));
    let fewer = BakeOptions {
        rays: 32,
        ..folder.options()
    };
    bake(&scene, Some(floor), &p, &fewer);
    assert_eq!(folder.files(), 4);
}

/// What is out of the rays' reach isn't in the picture's name.
#[test]
fn far_off_items_dont_bake_a_floor_again() {
    let (mut scene, floor, on_it) = boxed_floor();
    let folder = Folder::new();
    let p = rough(ao(0.2));
    let i = scene.items.iter_mut().find(|i| i.id == on_it).unwrap();
    i.transform.translation.x = 40.;
    let before = bake(&scene, Some(floor), &p, &folder.options());
    let i = scene.items.iter_mut().find(|i| i.id == on_it).unwrap();
    i.transform.translation.x = 41.;
    assert_eq!(before, bake(&scene, Some(floor), &p, &folder.options()));
}

#[test]
fn unchanged_inputs_reuse_the_file() {
    let (scene, floor, _) = boxed_floor();
    let folder = Folder::new();
    let p = rough(ao(0.));
    let b = bake(&scene, Some(floor), &p, &folder.options());
    let path = Path::new(&b.images[0].path);
    // Bytes no bake would write show whether one did.
    std::fs::write(path, b"kept").unwrap();
    let again = bake(&scene, Some(floor), &p, &folder.options());
    assert_eq!(again, b);
    assert_eq!(std::fs::read(path).unwrap(), b"kept");
}

#[test]
fn a_live_preview_never_waits() {
    let (scene, floor, _) = boxed_floor();
    let folder = Folder::new();
    let live = BakeOptions {
        cached_only: true,
        ..folder.options()
    };
    let p = rough(ao(0.));
    let b = bake(&scene, Some(floor), &p, &live);
    assert_eq!((&b.surface, b.waiting, folder.files()), (&p, 1, 0));
    let done = bake(&scene, Some(floor), &p, &folder.options());
    assert_eq!(bake(&scene, Some(floor), &p, &live), done);
}

/// Every polygon of an item with the baked surface, and those alone, is
/// what Same Surface Only sees; the item's others stand in the way as any
/// item's do, unless their Shader casts no shadows.
#[test]
fn an_items_other_materials_are_other_surfaces() {
    use crate::shader_tree::{NewLayer, ShaderTreeEdit, TagType};
    let mut mesh = floor();
    let mut roof = Mesh::default();
    let uvs = [DVec2::ZERO; 4];
    let corners = [(-2., -2.), (2., -2.), (2., 2.), (-2., 2.)];
    polygon(
        &corners.map(|(x, z)| DVec3::new(x, 0.5, z)),
        &uvs,
        &mut roof,
    );
    let first = mesh.vertices.len() as u32;
    mesh.vertices.extend(&roof.vertices);
    let mut face = roof.faces[0].clone();
    face.vertices.iter_mut().for_each(|v| *v += first);
    face.material = "Roof".into();
    mesh.faces.push(face);
    mesh.uv_maps
        .get_mut(UV)
        .unwrap()
        .push(vec![Some(DVec2::ZERO); 4]);
    let mut editor = crate::Editor::default();
    let floor = add(&mut editor.scene, mesh);
    let edit = |editor: &mut crate::Editor, e: ShaderTreeEdit| {
        editor.dispatch(crate::Command::ShaderTree(e)).unwrap();
    };
    edit(
        &mut editor,
        ShaderTreeEdit::AddGroup {
            tag_type: TagType::Material,
            tag: "Roof".into(),
            selected: None,
        },
    );
    let group = |n: &&crate::shader_tree::Node| {
        n.name.contains("Roof") && matches!(n.kind, NodeKind::Group(_))
    };
    let roof = editor
        .scene
        .shader_tree
        .nodes
        .iter()
        .find(group)
        .unwrap()
        .id;
    edit(
        &mut editor,
        ShaderTreeEdit::Add {
            layer: NewLayer::Material,
            selected: Some(roof),
        },
    );
    let scene = &mut editor.scene;
    for n in &mut scene.shader_tree.nodes {
        if let (Some(_), NodeKind::Material(m)) = (n.parent, &mut n.kind) {
            m.roughness = 0.123;
        }
    }
    let locators = scene.locator_frames(floor);
    let ctx = crate::shader_eval::Context {
        item: floor,
        ancestors: &[],
        material: DEFAULT_MATERIAL,
        part: None,
        sets: &[],
        locators: &locators,
    };
    // The floor's surface as the tree gives it, its occlusion where a value
    // output has it, which doesn't tell surfaces apart.
    let mut p = scene.shading_tree().evaluate(&ctx).principled();
    let value = crate::material_values::MaterialValue::DriverA;
    let folder = Folder::new();
    p.values = vec![(value, with(ao(0.), |same, _, _| *same = true))];
    let same = picture(&bake(scene, Some(floor), &p, &folder.options()));
    assert_eq!(at(&same, 0., 0.), 1.);
    p.values = vec![(value, ao(0.))];
    let all = picture(&bake(scene, Some(floor), &p, &folder.options()));
    assert!(at(&all, 0., 0.) < 0.1);
}

// ---------------------------------------------------------- Stitch Holes

fn dots(points: &[DVec3], radius: f64) -> Expr {
    let world = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0.];
    Expr::Dots {
        of: Box::new(Expr::Locator(Box::new(world))),
        field: Arc::new(DotField::new(points.iter().copied(), radius).unwrap()),
    }
}

#[test]
fn dots_land_where_the_field_says() {
    let mut scene = Scene::default();
    let floor = add(&mut scene, floor());
    let i = scene.items.last_mut().unwrap();
    i.transform.translation = DVec3::new(100., 1., 0.);
    let folder = Folder::new();
    // On the floor where it stands: at (0.5, -1) of its own.
    let hole = DVec3::new(100.5, 1., -1.);
    let e = dots(&[hole], 0.4);
    let b = bake(&scene, Some(floor), &rough(e.clone()), &folder.options());
    assert!(b.notes.is_empty(), "{:?}", b.notes);
    let p = picture(&b);
    let Expr::Dots { field, .. } = &e else {
        unreachable!()
    };
    let pixel = 2. * HALF / f64::from(SIZE);
    for k in 0..SIZE * SIZE {
        let middle = |v: u32| (f64::from(v) + 0.5) * pixel - HALF;
        let (x, z) = (middle(k % SIZE), middle(k / SIZE));
        let want = field.strength([x + 100., 1., z]);
        // Dots change by at most 4 / radius per metre at half strength.
        assert!((at(&p, x, z) - want).abs() < 2. * pixel, "{x} {z}");
    }
    assert!(at(&p, 0.5, -1.) > 0.9);
    // A dot no surface of the item passes through needs no picture.
    let away = dots(&[hole + DVec3::Y], 0.4);
    let b = bake(&scene, Some(floor), &rough(away), &folder.options());
    assert_eq!(b.surface, rough(Expr::scalar(0.)));
    assert!(b.images.is_empty() && b.notes.is_empty());
    // One finer than a pixel is said to blur, but isn't lost.
    let fine = dots(&[hole], 0.02);
    let b = bake(&scene, Some(floor), &rough(fine), &folder.options());
    assert!(b.notes[0].contains("smaller than a pixel"), "{:?}", b.notes);
    assert!(picture(&b).1.iter().sum::<f64>() > 0.);
}

// ------------------------------------------------------------------ UVs

#[test]
fn uvs_that_cant_be_baked_into_give_a_note() {
    let folder = Folder::new();
    let refused = |change: &dyn Fn(&mut Mesh), p: &Principled| {
        let mut mesh = floor();
        change(&mut mesh);
        let mut scene = Scene::default();
        let id = add(&mut scene, mesh);
        let b = bake(&scene, Some(id), p, &folder.options());
        assert_eq!((&b.surface, b.images.len()), (p, 0));
        assert_eq!((b.notes.len(), folder.files()), (1, 0));
        b.notes[0].clone()
    };
    let p = rough(ao(0.));
    let none = refused(&|m| m.uv_maps.clear(), &p);
    assert!(none.contains("has no UVs"), "{none}");
    let out = refused(
        &|m| m.uv_maps.get_mut(UV).unwrap()[0][0] = Some(DVec2::splat(-0.5)),
        &p,
    );
    assert!(out.contains("0-1 square"), "{out}");
    let twice = |m: &mut Mesh| {
        let below = m.vertices.iter().map(|v| *v - DVec3::Y);
        let corners: Vec<DVec3> = below.collect();
        let uvs: Vec<DVec2> = m.uv_maps[UV][0].iter().flatten().copied().collect();
        polygon(&corners, &uvs, m);
    };
    let over = refused(&twice, &p);
    assert!(over.contains("overlap"), "{over}");
    let part = refused(
        &|m| {
            twice(m);
            m.uv_maps.get_mut(UV).unwrap()[1] = vec![None; 4];
        },
        &p,
    );
    assert!(part.contains("polygons without UVs"), "{part}");
    // The map the surface's own pictures read, when the mesh lacks it.
    let named = surface(vec![
        (
            Input::Metallic,
            Expr::mesh_uv(Some("Other".into()), [1.; 2], 0.),
        ),
        (Input::Roughness, ao(0.)),
    ]);
    let other = refused(&|_| (), &named);
    assert!(other.contains("no UVs in Other"), "{other}");
    // And nothing to bake for at all.
    let b = bake(&Scene::default(), None, &p, &folder.options());
    assert!(b.notes[0].contains("need a mesh item"), "{:?}", b.notes);
}

/// A subdivided grid's many shared edges aren't overlaps, and pictures go
/// into the map the surface reads.
#[test]
fn neighbours_dont_overlap_and_the_surfaces_own_map_is_used() {
    let mut mesh = grid(37);
    let rows = mesh.uv_maps.remove(UV).unwrap();
    let flat = rows.iter().map(|r| vec![Some(DVec2::ZERO); r.len()]);
    mesh.uv_maps.insert("A".into(), flat.collect());
    mesh.uv_maps.insert("B".into(), rows);
    let mut scene = Scene::default();
    let id = add(&mut scene, mesh);
    let folder = Folder::new();
    let read = Expr::mesh_uv(Some("B".into()), [1.; 2], 0.);
    let p = surface(vec![(Input::Metallic, read), (Input::Roughness, ao(0.))]);
    let b = bake(&scene, Some(id), &p, &folder.options());
    assert!(b.notes.is_empty(), "{:?}", b.notes);
    let want = Expr::mesh_uv(Some("B".into()), [1.; 2], 0.);
    let got = &b.surface.inputs[1].1;
    let mut found = false;
    got.map(&mut |e| {
        found |= *e == want;
        None
    });
    assert!(found, "{got:?}");
}

// ----------------------------------------------------------- the surface

/// One of every kind of value, with `leaf` inside each.
fn everything(leaf: &Expr) -> Vec<Expr> {
    use crate::shader_eval::{FaceKind, GeometryInput};
    use crate::texture_locator::FalloffType;
    let of = || Box::new(leaf.clone());
    let image = || {
        Box::new(ImageLookup {
            image: 7,
            filtering: Filtering::Bicubic,
            vector: leaf.clone(),
            extension: Tiling::Mirror,
        })
    };
    let pattern = || {
        Box::new(PatternLookup {
            pattern: Pattern::Weave {
                yarn_width: 0.6,
                roundness: 0.4,
                measured: true,
            },
            axis: 1,
            vector: leaf.clone(),
        })
    };
    vec![
        Expr::Const([0.1, 0.2, 0.3]),
        Expr::ImageColor(image()),
        Expr::ImageAlpha(image()),
        Expr::Locator(Box::new([0.5; 12])),
        Expr::Planar {
            of: of(),
            axis: 1,
            centre: 0.5,
            repeat: [2., 3.],
            mirror: 1,
        },
        Expr::Wrap {
            of: of(),
            axis: 2,
            spherical: true,
            centre: 0.5,
            repeat: [2., 3.],
        },
        Expr::Probe {
            of: of(),
            axis: 0,
            repeat: [2., 3.],
        },
        Expr::Normal(Box::new([0.5; 9])),
        Expr::FaceWeight {
            normal: of(),
            face: 2,
            kind: FaceKind::Power(4.),
        },
        Expr::Facing(of(), 1),
        Expr::Falloff {
            of: of(),
            kind: FalloffType::Spherical,
            amount: [1., 2., 3.],
        },
        Expr::mesh_uv(Some(UV.into()), [2., 2.], 15.),
        Expr::Tile(of(), [Tiling::Repeat, Tiling::Reset]),
        Expr::Inside(of(), [true, false]),
        Expr::Pattern(pattern()),
        Expr::BiasGain(of(), 0.3, 0.6),
        Expr::CellRandom(pattern()),
        Expr::HsvVary {
            color: of(),
            random: of(),
            amounts: [0.1, 0.2, 0.3],
        },
        Expr::Luma(of()),
        Expr::Channel(of(), 2),
        Expr::Gamma(of(), 2.2),
        // One that the usual way of making it would fold away.
        Expr::Mix {
            mode: Mix::Multiply,
            fac: Box::new(Expr::scalar(0.)),
            a: of(),
            b: of(),
        },
        Expr::Geometry(GeometryInput::Slope),
        Expr::DistanceTo([1., 2., 3.]),
        Expr::LocatorIncidence([1., 2., 3.]),
        Expr::Hsv {
            of: of(),
            hue_scale: 1.,
            hue_shift: 90.,
            saturation_scale: 0.5,
        },
        Expr::Attribute {
            name: "Weight".into(),
            alpha: true,
        },
        Expr::Ramp {
            input: of(),
            lo: 0.,
            hi: 2.,
            stops: Arc::new(vec![[0.; 4], [1.; 4]]),
            alpha: false,
        },
        Expr::Func(Box::new(crate::shader_eval::FuncCall {
            func: crate::shader_func::Func::Average,
            args: vec![Expr::DistanceTo([0.; 3])],
        })),
    ]
}

/// A surface with `e` in every place one can be.
fn filled(e: &[Expr]) -> Principled {
    let k = |i: usize| e[i % e.len()].clone();
    let mut p = surface(e.iter().map(|e| (Input::BaseColor, e.clone())).collect());
    p.bump = Some(k(0));
    p.normal_map = Some(k(1));
    p.displacement = Some(k(2));
    p.see_through = Some(crate::shader_eval::SeeThrough {
        kind: crate::shader_eval::SeeThroughKind::Glass,
        amount: k(3),
        color: k(4),
        ior: k(5),
        roughness: k(6),
    });
    p.node = Some(NodeUse {
        layer: 3,
        graph: 4,
        coverage: k(7),
        values: Default::default(),
        drivers: vec![("In".into(), k(8))],
    });
    p.values = vec![(crate::material_values::MaterialValue::DriverA, k(9))];
    p.rounded_edge = Some(0.01);
    p
}

#[test]
fn a_surface_with_nothing_to_bake_comes_back_equal() {
    let p = filled(&everything(&Expr::DistanceTo([0.; 3])));
    let folder = Folder::new();
    let b = bake(&Scene::default(), None, &p, &folder.options());
    assert_eq!(b.surface, p);
    assert!(b.images.is_empty() && b.notes.is_empty() && b.waiting == 0);
    // Tables stay shared.
    let table = |p: &Principled| {
        p.inputs.iter().find_map(|(_, e)| match e {
            Expr::Ramp { stops, .. } => Some(Arc::as_ptr(stops)),
            _ => None,
        })
    };
    assert_eq!(table(&b.surface), table(&p));
}

#[test]
fn every_place_a_value_can_be_is_baked() {
    let mut scene = Scene::default();
    let id = add(&mut scene, floor());
    let folder = Folder::new();
    let leaf = ao(0.);
    let p = filled(&everything(&leaf));
    let b = bake(&scene, Some(id), &p, &folder.options());
    // One picture for all of them.
    assert_eq!(b.images.len(), 1, "{:?}", b.notes);
    b.surface.map_values(&mut |e| {
        assert!(!occludes(e), "{e:?}");
        e.clone()
    });
    // Displacement happens before there are rays: open.
    let mut p = rough(leaf.clone());
    p.displacement = Some(leaf.clone());
    p.bump = Some(leaf);
    let b = bake(&scene, Some(id), &p, &folder.options());
    assert_eq!(b.surface.displacement, Some(Expr::scalar(1.)));
    assert_eq!(b.surface.bump.as_ref(), Some(&b.surface.inputs[0].1));
    assert_eq!(b.notes.len(), 2, "{:?}", b.notes);
}

/// The whole way out: the standard document reads the picture, as numbers
/// even where it drives a colour.
#[test]
fn baked_pictures_reach_the_document_as_plain_numbers() {
    let (mut scene, floor, _) = boxed_floor();
    let file = |id: u64, colorspace| SceneImage {
        id,
        name: "Paint".into(),
        path: format!("/{id}.png"),
        width: 4,
        height: 4,
        colorspace,
        sequence: None,
    };
    scene.images.push(file(1, ImageColorspace::Default));
    scene.images.push(file(2, ImageColorspace::Linear));
    let paint = |id| Expr::ImageColor(Box::new(ImageLookup::uv(id, Filtering::Bilinear)));
    let mix = |a, b| Expr::mix(Mix::Multiply, Expr::scalar(1.), a, b);
    let p = surface(vec![(
        Input::BaseColor,
        mix(ao(0.), mix(paint(1), paint(2))),
    )]);
    let folder = Folder::new();
    let b = bake(&scene, Some(floor), &p, &folder.options());
    let mut with_pictures = scene.clone();
    b.add_images(&mut with_pictures);
    b.add_images(&mut with_pictures);
    assert_eq!(with_pictures.images.len(), 3);
    let (text, _) =
        crate::materialx::tree_standard::document(&b.surface, &with_pictures, "Floor").unwrap();
    let line = |path: &str| {
        let found = text
            .lines()
            .find(|l| l.contains(path) && l.contains("filename"));
        found.unwrap_or_else(|| panic!("no {path} in {text}"))
    };
    assert!(!line(&b.images[0].path).contains("srgb"), "{text}");
    assert!(line("/1.png").contains("srgb_texture"), "{text}");
    assert!(!line("/2.png").contains("srgb"), "{text}");
}

// --------------------------------------------------------------- timings

/// A bumpy sheet of `n` × `n` squares with its own place in the UVs.
fn grid(n: usize) -> Mesh {
    let mut mesh = floor();
    let height = |u: f64, v: f64| 0.1 * (u * 40.).sin() * (v * 40.).cos();
    let uv = |x: usize, z: usize| DVec2::new(x as f64, z as f64) / n as f64;
    mesh.vertices = (0..(n + 1) * (n + 1))
        .map(|k| {
            let p = uv(k % (n + 1), k / (n + 1));
            DVec3::new(p.x * 4. - 2., height(p.x, p.y), p.y * 4. - 2.)
        })
        .collect();
    let face = mesh.faces[0].clone();
    let (mut faces, mut rows) = (Vec::new(), Vec::new());
    for z in 0..n {
        for x in 0..n {
            let corners = [(x, z), (x, z + 1), (x + 1, z + 1), (x + 1, z)];
            let mut f = face.clone();
            f.vertices = corners.map(|(x, z)| (z * (n + 1) + x) as u32).to_vec();
            faces.push(f);
            rows.push(corners.map(|(x, z)| Some(uv(x, z))).to_vec());
        }
    }
    mesh.faces = faces.into();
    mesh.uv_maps.insert(UV.into(), rows);
    mesh
}

/// Bake times, with optimised code:
/// `CARGO_PROFILE_TEST_OPT_LEVEL=3 cargo test -p operandi-core --lib
/// materialx::baked::tests::bake_times -- --ignored --nocapture`
#[test]
#[ignore = "a measurement, not a check"]
fn bake_times() {
    let mut scene = Scene::default();
    let sheet = add(&mut scene, grid(224));
    let above = DVec3::new(0., 0.7, 0.);
    add(&mut scene, Mesh::box_mesh(above, DVec3::ONE, 1).unwrap());
    let holes: Vec<DVec3> = (0..2000)
        .map(|k| DVec3::new(f64::from(k) * 0.002 - 2., 0., 0.3))
        .collect();
    let gabor = Expr::Pattern(Box::new(PatternLookup {
        pattern: noise(0.0625),
        axis: 1,
        vector: Expr::Const([0.; 3]),
    }));
    for size in [512, 1024] {
        for (name, e) in [
            ("occlusion, no limit", ao(0.)),
            ("occlusion, 0.2 m", ao(0.2)),
            ("stitch holes", dots(&holes, 0.05)),
            ("gabor", gabor.clone()),
        ] {
            let folder = Folder::new();
            let options = BakeOptions {
                size,
                ..folder.options()
            };
            let time = |options: &BakeOptions| {
                let start = std::time::Instant::now();
                let b = bake(&scene, Some(sheet), &rough(e.clone()), options);
                assert_eq!(b.images.len(), 1, "{:?}", b.notes);
                start.elapsed().as_secs_f64() * 1e3
            };
            let (new, again) = (time(&options), time(&options));
            println!("{size} {name}: {new:.0} ms, from disk {again:.0} ms");
        }
    }
}
