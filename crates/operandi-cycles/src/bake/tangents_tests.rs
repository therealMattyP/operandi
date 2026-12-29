use super::*;
use crate::bake::bake_meshes;
use crate::bake::tests::{MAP, SIZE, add, low, own_look, unwrap_with};
use glam::{DVec2, DVec3, Quat};
use operandi_core::mesh::Mesh;
use operandi_core::scene::Scene;
use operandi_core::texture_locator::TangentType::{self, DpduCross, DpduDpdv};
use std::f64::consts::FRAC_PI_2;

const MIDDLE: usize = (SIZE * SIZE / 2 + SIZE / 2) as usize;

/// A finished bake whose every pixel has the world `normal`.
fn baked_with(normal: Vec3, covered: bool) -> Baked {
    let pixels = (SIZE * SIZE) as usize;
    let picture = |v: Vec3| [v.x, v.y, v.z, 1.0].repeat(pixels);
    let image = crate::Image {
        width: SIZE,
        height: SIZE,
        rgba: picture(Vec3::ZERO),
        device: String::new(),
        used_gpu: false,
        denoised: false,
        samples: 1,
        light_groups: Vec::new(),
        passes: vec![(Pass::Normal, picture(normal))],
        values: Vec::new(),
        cryptomatte_manifests: Vec::new(),
    };
    Baked {
        image,
        covered: vec![covered; pixels],
    }
}

/// The 8-bit colour of the middle of `scene`'s map.
fn middle(map: &[f32]) -> [u8; 3] {
    [0, 1, 2].map(|k| (map[MIDDLE * 4 + k] * 255.0).round() as u8)
}

fn color(scene: &Scene, target: u64, normal: Vec3) -> [u8; 3] {
    color_by(scene, target, normal, DpduDpdv)
}

fn color_by(scene: &Scene, target: u64, normal: Vec3, vectors: TangentType) -> [u8; 3] {
    let setup = own_look(&[target]);
    let meshes = bake_meshes(scene, &setup).unwrap();
    let baked = baked_with(normal, true);
    middle(&tangent_normals(&meshes, &setup, &baked, vectors))
}

/// [`low`] with its UVs moved by `change`, which keeps the middle in place.
fn low_with(change: impl Fn(DVec2) -> DVec2) -> Mesh {
    let mut mesh = low();
    let uvs = mesh.uv_maps[MAP][0].clone();
    let half = DVec2::splat(0.5);
    unwrap_with(&mut mesh, |_, c| uvs[c].map(|uv| change(uv - half) + half));
    mesh
}

/// Up, leaning 30 degrees to where V grows on [`low`]: against z.
fn leaning() -> Vec3 {
    let (sin, cos) = 30_f32.to_radians().sin_cos();
    Vec3::new(0.0, cos, -sin)
}

#[test]
fn green_is_up_and_red_and_green_follow_mirrored_uvs() {
    type Change = fn(DVec2) -> DVec2;
    let to_u = Vec3::new(leaning().z.abs(), leaning().y, 0.0);
    let cases: [(Change, [u8; 3], [u8; 3]); 3] = [
        (|uv| uv, [128, 191, 238], [191, 128, 238]),
        (
            |uv| uv * DVec2::new(-1.0, 1.0),
            [128, 191, 238],
            [64, 128, 238],
        ),
        (
            |uv| uv * DVec2::new(1.0, -1.0),
            [128, 64, 238],
            [191, 128, 238],
        ),
    ];
    for (change, toward_v, toward_u) in cases {
        let mut scene = Scene::default();
        let target = add(&mut scene, low_with(change));
        let near = |got: [u8; 3], want: [u8; 3]| {
            assert!(
                (0..3).all(|k| got[k].abs_diff(want[k]) <= 1),
                "{got:?}, not {want:?}"
            );
        };
        near(color(&scene, target, Vec3::Y), [128, 128, 255]);
        near(color(&scene, target, leaning()), toward_v);
        near(color(&scene, target, to_u), toward_u);
    }
}

/// Skewed UVs keep their true directions: here V grows halfway between x
/// and -z, so the lean along -z is that direction less some U.
#[test]
fn skewed_uvs_are_solved_with_their_own_directions() {
    let mut scene = Scene::default();
    // u = x + z, v = -z: at a fixed U, V grows along x - z.
    let target = add(&mut scene, low_with(|uv| DVec2::new(uv.x - uv.y, uv.y)));
    let n = Vec3::new(-0.5, 0.5_f32.sqrt(), leaning().y).normalize() * 0.5 + 0.5;
    let want = n.to_array().map(|v| (v * 255.0).round() as u8);
    assert_eq!(color(&scene, target, leaning()), want);
}

/// The cross product puts V at right angles to U, on the side the UVs' own
/// V is on: skewed UVs then read like straight ones along U.
#[test]
fn the_cross_product_squares_skewed_uvs() {
    let mut scene = Scene::default();
    let skewed = add(&mut scene, low_with(|uv| DVec2::new(uv.x, uv.y + uv.x)));
    let straight = |scene: &Scene| color_by(scene, skewed, leaning(), DpduCross);
    // v = x - z and u = x: at a fixed V, U grows along x + z.
    let along_u = Vec3::new(1.0, 0.0, 1.0).normalize();
    let along_v = Vec3::new(1.0, 0.0, -1.0).normalize();
    let n = leaning();
    let want = Vec3::new(n.dot(along_u), n.dot(along_v), n.y) * 0.5 + 0.5;
    let want = want.to_array().map(|v| (v * 255.0).round() as u8);
    assert_eq!(straight(&scene), want);
    assert_ne!(color(&scene, skewed, leaning()), want);
}

#[test]
fn world_normals_are_kept_and_black_outside() {
    let mut scene = Scene::default();
    let setup = own_look(&[add(&mut scene, low())]);
    let meshes = bake_meshes(&scene, &setup).unwrap();
    let map = world_normals(&meshes, &setup, &baked_with(Vec3::NEG_X, true));
    assert_eq!(middle(&map), [0, 128, 128]);
    assert_eq!(map[..4], [0.0, 0.0, 0.0, 1.0]);
}

#[test]
fn turning_the_meshes_does_not_change_the_map() {
    let mut scene = Scene::default();
    let target = add(&mut scene, low());
    let still = color(&scene, target, leaning());
    let item = scene.items.iter_mut().find(|i| i.id == target).unwrap();
    item.transform.rotation = DVec3::Z * FRAC_PI_2;
    let turned = Quat::from_rotation_z(FRAC_PI_2 as f32) * leaning();
    assert_eq!(color(&scene, target, turned), still);
}

#[test]
fn what_nothing_was_baked_to_is_flat() {
    let mut scene = Scene::default();
    let setup = own_look(&[add(&mut scene, low())]);
    let meshes = bake_meshes(&scene, &setup).unwrap();
    let is_flat = |p: &[f32; 4]| *p == [0.5, 0.5, 1.0, 1.0];
    let map = |covered| {
        let baked = baked_with(leaning(), covered);
        tangent_normals(&meshes, &setup, &baked, DpduDpdv)
    };
    let missed = map(false);
    assert!(missed.as_chunks::<4>().0.iter().all(is_flat));
    let hit = map(true);
    // The island is the middle quarter.
    let leaning = hit.as_chunks::<4>().0.iter().filter(|p| !is_flat(p));
    assert_eq!(leaning.count(), 16 * 16);
}

#[cfg(feature = "cycles")]
mod rendered {
    use super::*;
    use crate::Settings;
    use crate::bake::tests::rendered::bake_scene;
    use crate::bake::tests::{base_material, dark, flipped, from_sources, square};
    use std::f64::consts::FRAC_PI_6;

    fn normals() -> Settings {
        let mut settings = dark(SIZE, SIZE);
        settings.passes = vec![Pass::Normal];
        settings
    }

    fn turn(scene: &mut Scene, item: u64, angles: DVec3) {
        let item = scene.items.iter_mut().find(|i| i.id == item).unwrap();
        item.transform.rotation = angles;
    }

    /// The middle's world normal and its colour in the map.
    fn bake_middle(scene: &Scene, target: u64, source: u64) -> (Vec3, [u8; 3]) {
        let setup = from_sources(target, &[source], 0.5);
        let baked = bake_scene(scene, &setup, &normals());
        assert!(baked.covered[MIDDLE]);
        let world = Vec3::from_slice(&baked.image.passes[0].1[MIDDLE * 4..]);
        let meshes = bake_meshes(scene, &setup).unwrap();
        let map = tangent_normals(&meshes, &setup, &baked, DpduDpdv);
        (world, middle(&map))
    }

    #[test]
    fn a_leaning_source_bakes_the_measured_colour_however_both_are_turned() {
        let mut scene = Scene::default();
        let target = add(&mut scene, low());
        let source = add(&mut scene, square(0.0, false));
        turn(&mut scene, source, DVec3::new(-FRAC_PI_6, 0.0, 0.0));
        let (world, map) = bake_middle(&scene, target, source);
        assert!(world.distance(leaning()) < 1e-3, "{world}");
        assert!(
            map[0].abs_diff(128) <= 1 && map[1].abs_diff(191) <= 1,
            "{map:?}"
        );
        assert!(map[2].abs_diff(238) <= 1, "{map:?}");
        // Both a quarter turn about y more: the world normal turns, the map
        // doesn't.
        turn(&mut scene, target, DVec3::new(0.0, FRAC_PI_2, 0.0));
        turn(&mut scene, source, DVec3::new(-FRAC_PI_6, FRAC_PI_2, 0.0));
        let (turned, same) = bake_middle(&scene, target, source);
        assert!(turned.distance(world) > 0.5, "{turned}");
        assert!((0..3).all(|k| same[k].abs_diff(map[k]) <= 1), "{same:?}");
    }

    #[test]
    fn a_double_sided_source_from_behind_bakes_as_if_it_faced_the_target() {
        let mut scene = Scene::default();
        let target = add(&mut scene, low());
        let source = add(&mut scene, flipped(square(0.1, false)));
        base_material(&mut scene).double_sided = true;
        let (world, map) = bake_middle(&scene, target, source);
        assert!(world.distance(Vec3::Y) < 1e-3, "{world}");
        assert!(
            (0..3).all(|k| map[k].abs_diff([128, 128, 255][k]) <= 1),
            "{map:?}"
        );
    }

    /// Occlusion of a floor under a wide ceiling 0.4 above it.
    #[test]
    fn occlusion_reaches_its_range_and_unlisted_meshes_only_count_without_sources() {
        let mut scene = Scene::default();
        let floor = add(&mut scene, low());
        let ceiling = add(&mut scene, square(0.4, false));
        let wide = scene.items.iter_mut().find(|i| i.id == ceiling).unwrap();
        wide.transform.scale = DVec3::new(1000.0, 1.0, 1000.0);
        let open = |setup: &BakeSetup, range: f32| {
            let mut settings = dark(SIZE, SIZE);
            settings.samples = 256;
            settings.passes = vec![Pass::Ao];
            settings.ao_distance = range;
            let baked = bake_scene(&scene, setup, &settings);
            baked.image.passes[0].1[MIDDLE * 4]
        };
        let own = own_look(&[floor]);
        for (range, want) in [(0.3, 1.0), (0.6, 0.444), (0.0, 0.0)] {
            let got = open(&own, range);
            assert!(
                (got - want).abs() < 0.08,
                "range {range}: {got}, not {want}"
            );
        }
        // Baked from itself, only the floor is there to shade it.
        assert!(open(&from_sources(floor, &[floor], 0.1), 0.0) > 0.99);
    }
}
