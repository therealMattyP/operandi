use super::*;
use crate::bake::bake_meshes;
use crate::bake::tests::{SIZE, add, dark, from_sources, low, square};
use operandi_core::scene::Scene;

const MIDDLE: usize = (SIZE * SIZE / 2 + SIZE / 2) as usize;

/// The middle's value for a source `height` above the target, looked for
/// within `distance`; `None` when it isn't found.
fn value(height: f64, distance: f64) -> Option<f32> {
    let mut scene = Scene::default();
    let target = add(&mut scene, low());
    let source = add(&mut scene, square(height, false));
    let setup = from_sources(target, &[source], distance);
    let meshes = bake_meshes(&scene, &setup).unwrap();
    let settings = dark(SIZE, SIZE);
    let baked = displacement(&meshes, &setup, &settings, &RenderControl::default()).unwrap();
    let pixel = &baked.image.rgba[MIDDLE * 4..][..4];
    assert!(pixel[0] == pixel[1] && pixel[1] == pixel[2]);
    baked.covered[MIDDLE].then_some(pixel[0])
}

/// The spec's measured heights and distances (P2).
#[test]
fn middle_grey_is_the_surface_and_white_the_distance_above_it() {
    for (height, distance) in [(0.1, 1.0), (0.25, 1.0), (-0.1, 1.0), (0.1, 0.5), (0.0, 1.0)] {
        let want = 0.5 + height / (2.0 * distance);
        let got = value(height, distance).unwrap();
        assert!((f64::from(got) - want).abs() < 1e-5, "{got}, not {want}");
    }
    assert_eq!(value(0.25, 0.2), None);
}
