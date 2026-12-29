//! Bump and displacement in Storm: how much the light on a bumped face
//! changes, and how far a displaced one reaches. Skipped where the Hydra
//! helper isn't built (kit_renderer_hydra_tests.rs).
use super::kit_renderer_hydra_tests::{built_kit, lit_cube, storm, temp, view};
use super::*;
use std::sync::Arc;

const SIZE: [u32; 2] = [320, 240];

/// The lit cube, all matt, drawn by Storm with `relief` set on its
/// surface.
fn cube(tag: &str, relief: impl Fn(&mut Principled)) -> Option<Image> {
    cube_reading(tag, None, relief)
}

/// The scene image [`cube_reading`] adds.
const PICTURE: u64 = 71;

/// [`cube`], in a scene with `picture` loaded.
fn cube_reading(
    tag: &str,
    picture: Option<&std::path::Path>,
    relief: impl Fn(&mut Principled),
) -> Option<Image> {
    let kits = built_kit()?;
    let dir = temp(tag);
    let mut e = lit_cube();
    if let Some(path) = picture {
        e.scene.images.push(operandi_core::backdrop::SceneImage {
            id: PICTURE,
            name: "height".into(),
            path: path.to_string_lossy().into_owned(),
            width: 256,
            height: 1,
            colorspace: Default::default(),
            sequence: None,
        });
    }
    let mut meshes = scene_meshes(&e.scene).unwrap();
    for m in &mut meshes {
        let p = m.principled.get_or_insert_with(|| Arc::new(matt()));
        *p = Arc::new(matt());
        relief(Arc::make_mut(p));
    }
    let settings = final_settings(&e.scene, SIZE[0], SIZE[1], view(), &[]);
    let names = vec!["combined".to_owned()];
    let control = RenderControl::default();
    let image = kit_renderer::render(
        &storm(&kits, &dir.join("caches")),
        snapshot::prepare(&e.scene, &meshes, &settings, &names),
        &meshes,
        &settings,
        None,
        &control,
    )
    .unwrap();
    let notes = control.notes();
    assert!(
        !notes
            .iter()
            .any(|n| n.contains("bump") || n.contains("isplace")),
        "{notes:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
    Some(image)
}

fn matt() -> Principled {
    let tree = operandi_core::shader_tree::ShaderTree::default();
    let ctx = operandi_core::shader_eval::Context {
        item: 0,
        ancestors: &[],
        material: operandi_core::material::DEFAULT_MATERIAL,
        part: None,
        sets: &[],
        locators: &[],
    };
    let mut p = tree.evaluate(&ctx).principled();
    p.inputs = vec![
        (Input::BaseColor, Expr::Const([0.6; 3])),
        (Input::SpecularIorLevel, Expr::scalar(0.)),
    ];
    p
}

/// The brightness in the middle of the cube's front face.
fn middle(image: &Image) -> f32 {
    let [w, h] = SIZE.map(|s| s as usize);
    let mut sum = 0.;
    for y in h / 2 - 5..h / 2 + 5 {
        for x in w / 2 - 5..w / 2 + 5 {
            sum += image.rgba[(y * w + x) * 4];
        }
    }
    sum / 100.
}

#[test]
fn storm_tilts_a_bumped_face_by_its_slope_in_metres() {
    let Some(flat) = cube("bump-flat", |_| {}) else {
        return;
    };
    // A height that climbs `slope` metres a metre along X: how far it is
    // to a point well to the left. The cube has no UVs.
    let climbing = |slope: f64| {
        move |p: &mut Principled| {
            let along = Expr::DistanceTo([-40., 0., 0.]);
            p.bump = Some(Expr::times(along, Expr::scalar(slope)));
        }
    };
    for slope in [0.3, -0.3, 0.8] {
        let bumped = cube("bump", climbing(slope)).unwrap();
        let want = tilted(slope);
        let got = middle(&bumped) / middle(&flat);
        assert!((got - want).abs() < 0.03 * want, "{slope}: {got} {want}");
    }
}

/// How much brighter the face gets when tilted by `slope` along X.
fn tilted(slope: f64) -> f32 {
    // lit_cube's light, seen from the face.
    let turn = glam::DQuat::from_euler(
        glam::EulerRot::ZYX,
        0.,
        30f64.to_radians(),
        -50f64.to_radians(),
    );
    let light = turn * DVec3::Z;
    let normal = DVec3::new(-slope, 0., 1.).normalize();
    (normal.dot(light) / light.z) as f32
}

#[test]
fn storm_reads_a_height_from_a_grey_and_a_colour_picture_alike() {
    use operandi_core::shader_eval::ImageLookup;
    use operandi_core::shader_tree::Filtering;
    if std::env::var("OPERANDI_HYDRA_MATERIALX_IMAGES").is_ok_and(|v| v.starts_with('0')) {
        return; // Materials with pictures are simplified: no bump.
    }
    let Some(flat) = cube("picture-flat", |_| {}) else {
        return;
    };
    // Black to white from left to right, one metre across the face.
    let dir = temp("height-pictures");
    let grey = image::ImageBuffer::from_fn(256, 1, |x, _| image::Luma([x as u16 * 257]));
    let grey = image::DynamicImage::ImageLuma16(grey);
    let slope = 0.3;
    for (name, picture) in [
        ("grey-alpha.png", grey.to_luma_alpha16().into()),
        ("colour.png", grey.to_rgb16().into()),
        ("grey.png", grey),
    ] {
        let path = dir.join(name);
        image::DynamicImage::save(&picture, &path).unwrap();
        let bumped = cube_reading("picture", Some(&path), |p| {
            let across = Expr::plus(Expr::DistanceTo([-40., 0., 0.]), Expr::scalar(-39.5));
            let lookup = ImageLookup {
                vector: across,
                ..ImageLookup::uv(PICTURE, Filtering::Bilinear)
            };
            let height = Expr::luma(Expr::ImageColor(Box::new(lookup)));
            p.bump = Some(Expr::times(height, Expr::scalar(slope)));
        })
        .unwrap();
        let (got, want) = (middle(&bumped) / middle(&flat), tilted(slope));
        assert!((got - want).abs() < 0.03 * want, "{name}: {got} {want}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn storm_draws_a_displaced_cube_where_its_surface_went() {
    let Some(flat) = cube("displaced-not", |_| {}) else {
        return;
    };
    let moved = cube("displaced", |p| {
        p.displacement = Some(Expr::scalar(0.25));
    })
    .unwrap();
    // How far the lit cube (black around it) reaches to the right of the
    // picture's middle, in pixels.
    let reach = |i: &Image| {
        let [w, h] = SIZE.map(|s| s as usize);
        (w / 2..w)
            .filter(|&x| i.rgba[(h / 2 * w + x) * 4] > 0.01)
            .count() as f64
    };
    // Its right side, 0.5 m out and 3.5 m away.
    let edge = 0.5 / 3.5 * f64::from(SIZE[1]) / 2. / view().half_height_tan;
    assert!((reach(&flat) - edge).abs() < 1.5, "{}", reach(&flat));
    // Displaced, Cycles draws it bulging to 121 pixels of a picture 480
    // high (measured on the Mac, 2026-12-27). Flat sides would reach 127.
    let cycles = 121. * f64::from(SIZE[1]) / 480.;
    assert!((reach(&moved) - cycles).abs() < 1., "{}", reach(&moved));
}
