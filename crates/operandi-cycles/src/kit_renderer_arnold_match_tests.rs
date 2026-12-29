//! Arnold against Cycles, as `kit_renderer_3delight_match_tests` does for
//! 3Delight: glow, picture colours and pictures with alpha, which Arnold
//! reads its own way (the helper's `arnold.cpp`). These need Cycles built in
//! and the Hydra and Arnold kits; without them they say so and pass.
use super::kit_renderer_3delight_match_tests::{
    against_cycles, assert_matches, facing_plane, no_world, plane_of, view_from, white_world,
};
use super::kit_renderer_arnold_tests::{arnold, kit_with_arnold, temp};
use super::kit_renderer_hydra_tests::{add_picture, lay_out_from_the_front, normal_mapped_cube};
use super::*;
use operandi_core::evaluate::Purpose;
use operandi_core::shader_tree::TextureEffect;
use operandi_core::{Editor, Scene};

/// How far Arnold may stray from Cycles: both are right about these scenes
/// but for noise and the way gloss and base share the light.
const TOLERANCE: f32 = 0.08;

fn both(tag: &str, scene: &Scene, world: Vec<EnvironmentLayer>) -> Option<([f32; 3], [f32; 3])> {
    let kits = kit_with_arnold()?;
    let out = temp(tag);
    let renderer = arnold(&kits, &out.join("caches"));
    let found = against_cycles(&renderer, tag, scene, Some(world), view_from(0.));
    let _ = std::fs::remove_dir_all(&out);
    found
}

/// The plane, grey, with a one-colour picture over its diffuse colour.
fn pictured_plane(picture: &std::path::Path, rgba: [u8; 4]) -> Editor {
    image::RgbaImage::from_pixel(4, 4, image::Rgba(rgba))
        .save(picture)
        .unwrap();
    let mut e = facing_plane([0.5; 3]);
    lay_out_from_the_front(&mut e);
    add_picture(&mut e, picture, TextureEffect::DiffuseColor);
    e
}

#[test]
fn a_glowing_plane_matches_cycles_in_arnold() {
    let e = plane_of(|m| {
        m.luminous_color = [0.8, 0.4, 0.1];
        m.luminous_intensity = 1.5;
    });
    let Some((c, a)) = both("glow", &e.scene, no_world()) else {
        return;
    };
    assert!(c[0] > 0.1, "Cycles glows: {c:?}");
    assert_matches("glow", c, a, TOLERANCE);
}

/// Colours come through as they are, whether the picture's alpha is full,
/// which Arnold drops, or half, which it multiplies them by. Its converted
/// copies of the pictures stay out of their folder.
#[test]
fn pictures_with_alpha_match_cycles_in_arnold() {
    let dir = temp("alpha-pictures");
    for (name, alpha) in [("full", 255), ("half", 128)] {
        let e = pictured_plane(&dir.join(format!("{name}.png")), [230, 128, 51, alpha]);
        let scene = e.evaluated(Purpose::Final).into_owned();
        let Some((c, a)) = both(name, &scene, white_world()) else {
            break;
        };
        assert!(c[0] > 1.5 * c[2], "{name}: Cycles shows the picture: {c:?}");
        assert_matches(&format!("{name} alpha"), c, a, TOLERANCE);
    }
    let beside: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|file| file.unwrap().file_name())
        .filter(|name| !name.to_string_lossy().ends_with(".png"))
        .collect();
    assert!(beside.is_empty(), "left beside the pictures: {beside:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_normal_map_with_alpha_leans_in_arnold() {
    let dir = temp("alpha-lean");
    for (name, lean) in [
        ("right", [166, 128, 249, 255]),
        ("left", [90, 128, 249, 255]),
    ] {
        let picture = dir.join(format!("{name}.png"));
        image::RgbaImage::from_pixel(4, 4, image::Rgba(lean))
            .save(&picture)
            .unwrap();
        let e = normal_mapped_cube(Some(&picture));
        let scene = e.evaluated(Purpose::Final).into_owned();
        let Some((c, a)) = both(name, &scene, no_world()) else {
            break;
        };
        assert_matches(name, c, a, TOLERANCE);
    }
    let _ = std::fs::remove_dir_all(&dir);
}
