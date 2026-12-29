//! Projection and budget planning for Advanced viewport shadow maps.
use super::viewport_lighting::{Kind, Light};
use glam::{Mat4, Vec3};

pub(super) const MIN_SHADOW_SIZE: u32 = 1024;
// In the absence of a driver budget, allow one high-resolution four-split
// directional light. Fit other configurations by dropping resolution first.
pub(super) const FALLBACK_BUDGET: u64 = 4 * 4096 * 4096 * 4;

pub(super) type Bounds = ([f32; 3], [f32; 3]);

pub(super) struct Projection {
    pub matrix: Mat4,
    pub end_depth: f32,
    pub normal_bias: f32,
    pub perspective: bool,
}

impl Projection {
    pub fn intersects(&self, bounds: Bounds) -> bool {
        let clip = corners(bounds).map(|p| self.matrix * p.extend(1.));
        !(clip.iter().all(|p| p.x < -p.w)
            || clip.iter().all(|p| p.x > p.w)
            || clip.iter().all(|p| p.y < -p.w)
            || clip.iter().all(|p| p.y > p.w)
            || clip.iter().all(|p| p.z < 0.)
            || clip.iter().all(|p| p.z > p.w))
    }

    pub fn rows(&self) -> [[f32; 4]; 5] {
        let m = self.matrix.to_cols_array_2d();
        [
            m[0],
            m[1],
            m[2],
            m[3],
            [
                self.end_depth,
                self.normal_bias,
                if self.perspective { 1. } else { 0. },
                0.,
            ],
        ]
    }
}

pub(super) fn layer_count(light: &Light, cascades: u32) -> u32 {
    if !light.casts {
        return 0;
    }
    match light.kind() {
        Kind::Directional => cascades.max(1),
        Kind::Spot if spot_fov(light).is_some() => 1,
        _ => 6,
    }
}

fn spot_fov(light: &Light) -> Option<f32> {
    let fov = 2. * light.rows[2][3].clamp(-1., 1.).acos();
    (fov > 0. && fov < std::f32::consts::PI).then_some(fov)
}

pub(super) fn allocation(
    requested_size: u32,
    requested_layers: u32,
    max_layers: u32,
    bytes: u64,
) -> (u32, u32) {
    let mut size = requested_size;
    let layers = requested_layers.min(max_layers);
    if layers == 0 {
        return (1, 0);
    }
    while size > MIN_SHADOW_SIZE && cost(size, layers) > bytes {
        size = (size / 2).max(MIN_SHADOW_SIZE);
    }
    let layers = layers.min((bytes / cost(size, 1)).min(u64::from(u32::MAX)) as u32);
    if layers == 0 { (1, 0) } else { (size, layers) }
}

/// Admit whole lights. In particular a point light needs six faces or
/// receivers would lose shadows when crossing a face boundary.
pub(super) fn admitted_layers(counts: impl Iterator<Item = u32>, available: u32) -> u32 {
    counts.fold(0, |used, count| {
        if used + count <= available {
            used + count
        } else {
            used
        }
    })
}

pub(super) fn cost(size: u32, layers: u32) -> u64 {
    super::gpu_memory::shadow_map_bytes(size) * u64::from(layers)
}

fn corners((lo, hi): Bounds) -> [Vec3; 8] {
    std::array::from_fn(|i| {
        Vec3::from_array(std::array::from_fn(|axis| {
            if i & (1 << axis) == 0 {
                lo[axis]
            } else {
                hi[axis]
            }
        }))
    })
}

fn extent(points: impl IntoIterator<Item = Vec3>) -> (Vec3, Vec3) {
    points
        .into_iter()
        .fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p), hi.max(p))
        })
}

struct CameraSlice {
    eye: Vec3,
    right: Vec3,
    up: Vec3,
    forward: Vec3,
    scale: [f32; 2],
    perspective: bool,
    near: f32,
}

impl CameraSlice {
    fn new(camera: &[f32; 24]) -> Self {
        let column = |i| Vec3::from_array(camera[i..i + 3].try_into().unwrap());
        let perspective = camera[18] > 0.5;
        Self {
            eye: column(0),
            right: column(4),
            up: column(8),
            forward: column(12),
            scale: [camera[16], camera[17]],
            perspective,
            near: if perspective { camera[19] } else { camera[3] },
        }
    }

    fn points(&self, start: f32, end: f32) -> [Vec3; 8] {
        std::array::from_fn(|i| {
            let depth = if i & 4 == 0 { start } else { end };
            let width = if self.perspective { depth } else { 1. };
            let side = |bit| if i & bit == 0 { -width } else { width };
            self.eye
                + self.forward * depth
                + self.right * side(1) / self.scale[0]
                + self.up * side(2) / self.scale[1]
        })
    }
}

fn up_axis(direction: Vec3) -> Vec3 {
    if direction.y.abs() > 0.95 {
        Vec3::Z
    } else {
        Vec3::Y
    }
}

fn directional(
    light: &Light,
    bounds: Bounds,
    camera: &[f32; 24],
    count: u32,
    size: u32,
) -> Vec<Projection> {
    let camera = CameraSlice::new(camera);
    let points = corners(bounds);
    let reference = (Vec3::from_array(bounds.0) + Vec3::from_array(bounds.1)) * 0.5;
    let facing = light.facing();
    let view = Mat4::look_to_rh(reference, facing, up_axis(facing));
    let (lo, hi) = extent(points.map(|p| view.transform_point3(p)));
    let (near, far) = points
        .iter()
        .map(|p| (*p - camera.eye).dot(camera.forward))
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), d| {
            (a.min(d), b.max(d))
        });
    let near = near.max(camera.near);
    let far = far.max(near + 0.001);
    let split = |i| {
        let t = i as f32 / count as f32;
        let linear = near + (far - near) * t;
        if camera.perspective && near > 0. {
            // Mix even depth intervals with a logarithmic distribution for
            // more near-camera texels across scenes at different scales.
            (linear + near * (far / near).powf(t)) * 0.5
        } else {
            linear
        }
    };
    (0..count)
        .map(|i| {
            let end = split(i + 1);
            let (mut a, mut b) = (lo, hi);
            if count > 1 {
                let (start, finish) = (split(i), end);
                // Small overlap lets the shader blend across adjacent splits.
                let pad = (finish - start) * 0.1;
                let (slice_lo, slice_hi) = extent(
                    camera
                        .points(start - pad, finish + pad)
                        .map(|p| view.transform_point3(p)),
                );
                a = lo.max(slice_lo).min(hi);
                b = hi.min(slice_hi).max(a);
            }
            // Keep the full scene depth along the light axis. An off-camera
            // caster can still shadow a visible receiver.
            let center = (a + b) * 0.5;
            let half = ((b - a) * 0.5).max(Vec3::splat(0.001));
            let texel = half.x.max(half.y) * 2. / size as f32;
            let half = half + Vec3::splat(texel * 2.);
            let projection = Mat4::orthographic_rh(
                center.x - half.x,
                center.x + half.x,
                center.y - half.y,
                center.y + half.y,
                -hi.z - texel,
                -lo.z + texel + 0.001,
            );
            Projection {
                matrix: projection * view,
                end_depth: end,
                normal_bias: texel,
                perspective: false,
            }
        })
        .collect()
}

pub(super) fn project(
    light: &Light,
    bounds: Bounds,
    camera: &[f32; 24],
    count: u32,
    size: u32,
) -> Vec<Projection> {
    if light.kind() == Kind::Directional {
        return directional(light, bounds, camera, count, size);
    }
    let origin = light.origin();
    let far = corners(bounds)
        .iter()
        .map(|p| p.distance(origin))
        .fold(0.001, f32::max);
    // Match the near plane to the distance to the caster bounds when the
    // light is outside them. This preserves precision for remote lights.
    let [lo, hi] = [Vec3::from_array(bounds.0), Vec3::from_array(bounds.1)];
    let nearest = origin.distance(origin.clamp(lo, hi));
    let make = |direction, fov: f32| {
        // Leave a border for the comparison filter and normal offset at
        // cube-face boundaries. The receiver still chooses the major axis.
        let radius = (fov * 0.5).tan() * (1. + 4. / size as f32);
        let near = (nearest / (1. + 2. * radius * radius).sqrt()).max(far * 0.00001);
        Projection {
            matrix: Mat4::perspective_rh(2. * radius.atan(), 1., near, far * 1.01)
                * Mat4::look_to_rh(origin, direction, up_axis(direction)),
            end_depth: 0.,
            normal_bias: 2. * radius / size as f32,
            perspective: true,
        }
    };
    if count == 1 {
        return vec![make(light.facing(), spot_fov(light).unwrap())];
    }
    [
        Vec3::X,
        Vec3::NEG_X,
        Vec3::Y,
        Vec3::NEG_Y,
        Vec3::Z,
        Vec3::NEG_Z,
    ]
    .map(|direction| make(direction, std::f32::consts::FRAC_PI_2))
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graphics::viewport_lighting;
    use crate::view::advanced_view::Lighting;
    use glam::DVec3;
    use operandi_core::camera_light::{LightKind, LightSettings};
    use operandi_core::{Scene, Transform};

    fn light(kind: LightKind, position: DVec3) -> Light {
        let mut scene = Scene::default();
        scene
            .add_light(
                LightSettings::new(kind),
                Transform {
                    translation: position,
                    ..Default::default()
                },
            )
            .unwrap();
        viewport_lighting::lights(&scene, Some(Lighting::Scene), false, Vec3::Y).remove(0)
    }

    #[test]
    fn shadow_budget_prefers_resolution_reduction_and_keeps_whole_lights() {
        let reserved = cost(2048, 8);
        assert_eq!(allocation(4096, 8, 256, reserved), (2048, 8));
        assert_eq!(allocation(4096, 8, 256, reserved - 1), (1024, 8));
        assert_eq!(allocation(4096, 8, 256, 0), (1, 0));
        assert_eq!(admitted_layers([6, 2, 1].into_iter(), 5), 3);
        assert_eq!(admitted_layers([6, 2, 1].into_iter(), 8), 8);
    }

    #[test]
    fn local_shadows_project_from_position_and_spot_cone() {
        let bounds = ([-3.; 3], [3.; 3]);
        let camera = [0.; 24];
        let point = light(LightKind::Point, DVec3::ZERO);
        let maps = project(&point, bounds, &camera, layer_count(&point, 4), 1024);
        assert_eq!(maps.len(), 6);
        for (map, axis) in maps.iter().zip([
            Vec3::X,
            Vec3::NEG_X,
            Vec3::Y,
            Vec3::NEG_Y,
            Vec3::Z,
            Vec3::NEG_Z,
        ]) {
            let near = map.matrix.project_point3(axis);
            let far = map.matrix.project_point3(axis * 2.);
            assert!(near.truncate().length() < 1e-6 && (0. ..far.z).contains(&near.z));
            let other = -axis * 1.5;
            assert!(!map.intersects((
                (other - Vec3::splat(0.1)).to_array(),
                (other + Vec3::splat(0.1)).to_array()
            )));
        }
        let spot = light(LightKind::Spot, DVec3::Z * 3.);
        let map = &project(&spot, bounds, &camera, layer_count(&spot, 4), 1024)[0];
        assert!(map.intersects(([-0.1; 3], [0.1; 3])));
        assert!(!map.intersects(([2.8, -0.1, 1.], [3., 0.1, 1.2])));
    }

    #[test]
    fn near_split_has_more_texels_and_preserves_caster_depth() {
        let mut camera = [0.; 24];
        camera[4] = 1.;
        camera[9] = 1.;
        camera[14] = -1.;
        camera[16..20].copy_from_slice(&[2., 2., 1., 0.1]);
        // The camera looks down -Z, while the light shines down -Y.
        let mut sun = light(LightKind::Directional, DVec3::ZERO);
        sun.rows[1] = [0., -1., 0., 0.];
        let bounds = ([-20., -1., -100.], [20., 10., -0.1]);
        let maps = project(&sun, bounds, &camera, 3, 1024);
        let near = &maps[0];
        let far = &maps[2];
        assert!(near.end_depth < maps[1].end_depth && maps[1].end_depth < far.end_depth);
        assert!(near.normal_bias < far.normal_bias);
        assert!(near.intersects(([-0.1, 9., -1.], [0.1, 10., -0.9])));
        assert!(far.intersects(([-1., -1., -99.], [1., 0., -98.])));
    }
}
