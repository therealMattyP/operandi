//! Depth and normal pictures for conditioning image generators: normals
//! in camera space (a normal output's Normal Space) and Depth normalized
//! to the picture's nearest and farthest surface. They only read passes
//! every renderer makes (Cycles and the Hydra kit's Storm alike), so they
//! work the same with both.
use operandi_core::render_outputs::NormalSpace;

/// Normals shorter than this are nothing hit.
const NO_NORMAL: f32 = 1e-6;

/// A world-space normal in `space`; `axes` are the camera's right, up and
/// into-the-scene directions. Nothing hit stays black.
pub fn normal_in_space(n: [f32; 3], space: NormalSpace, axes: Option<[[f32; 3]; 3]>) -> [f32; 3] {
    let Some([right, up, forward]) = axes else {
        return n;
    };
    if space == NormalSpace::World || dot(n, n) < NO_NORMAL {
        return n;
    }
    // Camera space: x right, y up, z toward the camera.
    let c = [dot(n, right), dot(n, up), -dot(n, forward)];
    match space {
        NormalSpace::ImageGeneration => {
            let l = dot(c, c).sqrt();
            let c = c.map(|v| v / l);
            // Red faces left, green up, blue toward the camera.
            [0.5 - 0.5 * c[0], 0.5 + 0.5 * c[1], 0.5 + 0.5 * c[2]]
        }
        _ => c,
    }
}

/// Depths from here on (metres) are the background: the renderers store
/// 10^10 m where nothing was hit, and an outline pixel can hold a mix.
const BACKGROUND_DEPTH: f32 = 1e8;

/// Depth with Normalize on (and Remap): white at the picture's nearest
/// surface, black at its farthest and behind everything. `shown[i]` says
/// whether pixel `i` shows anything (its alpha isn't 0). That isn't enough
/// to call it a surface: a visible environment is opaque too, and counting
/// its depth would turn every surface white.
pub fn normalized_depth(depth: &[f32], shown: &[bool]) -> Vec<f32> {
    let surface = |d: f32, shown: bool| shown && d < BACKGROUND_DEPTH;
    let (mut near, mut far) = (f32::MAX, f32::MIN);
    for (d, _) in depth.iter().zip(shown).filter(|(d, s)| surface(**d, **s)) {
        near = near.min(*d);
        far = far.max(*d);
    }
    let range = far - near;
    depth
        .iter()
        .zip(shown)
        .map(|(d, s)| match (surface(*d, *s), range > 0.) {
            (false, _) => 0.,
            (true, true) => 1. - (d - near) / range,
            (true, false) => 1.,
        })
        .collect()
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camera_normals_face_the_camera_in_blue() {
        // Camera looking down -Z (forward), right +X, up +Y.
        let axes = Some([[1., 0., 0.], [0., 1., 0.], [0., 0., -1.]]);
        let facing = [0., 0., 1.];
        assert_eq!(
            normal_in_space(facing, NormalSpace::Camera, axes),
            [0., 0., 1.]
        );
        assert_eq!(
            normal_in_space(facing, NormalSpace::ImageGeneration, axes),
            [0.5, 0.5, 1.]
        );
        // Facing left is red; facing up is green.
        let left = normal_in_space([-1., 0., 0.], NormalSpace::ImageGeneration, axes);
        assert_eq!(left, [1., 0.5, 0.5]);
        let up = normal_in_space([0., 1., 0.], NormalSpace::ImageGeneration, axes);
        assert_eq!(up, [0.5, 1., 0.5]);
        assert_eq!(
            normal_in_space([0.; 3], NormalSpace::ImageGeneration, axes),
            [0.; 3]
        );
        assert_eq!(normal_in_space(left, NormalSpace::World, axes), left);
    }

    #[test]
    fn camera_space_follows_a_turned_camera() {
        // Camera looking down +X, right -Z: a normal facing it (-X) points
        // at the camera, one facing +Z points left in the picture.
        let axes = Some([[0., 0., -1.], [0., 1., 0.], [1., 0., 0.]]);
        let c = normal_in_space([-1., 0., 0.], NormalSpace::Camera, axes);
        assert_eq!(c, [0., 0., 1.]);
        let side = normal_in_space([0., 0., 1.], NormalSpace::Camera, axes);
        assert_eq!(side, [-1., 0., 0.]);
    }

    #[test]
    fn a_visible_background_leaves_the_depth_range_alone() {
        // An environment the camera sees is opaque, at the background's
        // depth; pixel 2 is an outline that mixes both.
        let d = normalized_depth(&[2., 6., 5e9, 4., 1e10], &[true; 5]);
        assert_eq!(d, [1., 0., 0., 0.5, 0.]);
        assert_eq!(normalized_depth(&[1e10], &[true]), [0.]);
    }

    #[test]
    fn normalized_depth_runs_white_to_black_over_the_surfaces() {
        let d = normalized_depth(&[2., 4., 3., 9.], &[true, true, true, false]);
        assert_eq!(d, [1., 0., 0.5, 0.]);
        assert_eq!(normalized_depth(&[5.], &[true]), [1.]);
    }
}
