//! How strongly glowing shapes light a surface (#3247): a tube seen from
//! the side, and a closed mesh light, give the light of a flat strip that
//! covers what they cover, which is what their outside alone sends.
#![cfg(feature = "cycles")]
use super::*;
use operandi_core::camera_light::LightSettings;
use operandi_core::mesh::Mesh;
use operandi_core::scene::Transform;

const RADIUS: f64 = 0.1;
const LENGTH: f64 = 0.5;
/// Metres from the floor's surface to the light.
const HEIGHT: f64 = 3.0;

/// The middle of a grey floor (facing +Z at z = 0.5) lit only by `light`,
/// lying across it and hidden from the camera. A mesh light glows with
/// `shape`.
fn floor_under(mut light: LightSettings, mut place: Transform, shape: Option<Mesh>) -> f64 {
    let mut scene = Scene::default();
    scene.new_mesh().unwrap();
    scene.items.last_mut().unwrap().mesh =
        Mesh::box_mesh(DVec3::ZERO, DVec3::new(4.0, 4.0, 1.0), 1)
            .unwrap()
            .into();
    if let Some(shape) = shape {
        scene.new_mesh().unwrap();
        let glowing = scene.items.last_mut().unwrap();
        glowing.mesh = shape.into();
        light.prototype = Some(glowing.id);
        light.use_prototype_transform = false;
    }
    light.intensity = 5.0;
    light.color = [1.0; 3];
    place.translation = DVec3::new(0.0, 0.0, 0.5 + HEIGHT);
    scene.add_light(light, place).unwrap();
    let eye = DVec3::new(0.0, 0.0, 9.0);
    let mut settings = Settings::studio(
        8,
        8,
        View::perspective(eye, DVec3::X, DVec3::Y, -DVec3::Z, 0.02),
    )
    .with_scene_lights(&scene);
    settings.world[0].intensity = 0.0;
    settings.base_color = [0.5; 3];
    settings.roughness = 1.0;
    settings.samples = 256;
    settings.gpu = false;
    settings.denoise = false;
    let img = render(&scene_meshes(&scene).unwrap(), &settings).unwrap();
    img.rgba.chunks(4).map(|p| f64::from(p[1])).sum::<f64>() / 64.0
}

fn tube() -> f64 {
    let mut light = LightSettings::new(LightKind::Cylinder);
    light.radius = RADIUS;
    light.length = LENGTH;
    let lying = Transform {
        rotation: DVec3::new(0.0, std::f64::consts::FRAC_PI_2, 0.0),
        ..Default::default()
    };
    floor_under(light, lying, None)
}

/// An area light covering what the tube covers seen from the floor.
fn strip() -> f64 {
    let mut light = LightSettings::new(LightKind::Area);
    light.width = LENGTH;
    light.height = 2.0 * RADIUS;
    floor_under(light, Transform::default(), None)
}

#[test]
fn a_cylinder_light_lights_like_a_strip_of_its_width() {
    let (tube, strip) = (tube(), strip());
    assert!(strip > 0.0);
    assert!(
        (tube / strip - 1.0).abs() < 0.05,
        "tube {tube}, strip {strip}"
    );
}

/// A negative scale turns the tube's surface over; its outside is still
/// the side that glows.
#[test]
fn a_mirrored_tube_keeps_its_outside_out() {
    for scale in [DVec3::ONE, DVec3::new(-1.0, 1.0, 1.0), -DVec3::ONE] {
        let world = DMat4::from_scale(scale);
        let (positions, triangles) = cylinder_tube(world, RADIUS, LENGTH);
        for t in triangles {
            let [a, b, c] = t.map(|i| DVec3::from(positions[i as usize].map(f64::from)));
            let centre = (a + b + c) / 3.0;
            let out = DVec3::new(centre.x, centre.y, 0.0);
            assert!((b - a).cross(c - a).dot(out) > 0.0, "scale {scale}");
        }
    }
}

/// A thin box as wide and long as the strip, or only its lower side.
fn plate(closed: bool) -> Mesh {
    let size = DVec3::new(LENGTH, 2.0 * RADIUS, 0.01);
    let mut mesh = Mesh::box_mesh(DVec3::ZERO, size, 1).unwrap();
    if !closed {
        let vertices = mesh.vertices.clone();
        (mesh.faces).retain(|f| f.vertices.iter().all(|&v| vertices[v as usize].z < 0.0));
        assert_eq!(mesh.faces.len(), 1);
    }
    mesh
}

fn mesh_light(shape: Mesh, scale: DVec3) -> f64 {
    let place = Transform {
        scale,
        ..Default::default()
    };
    floor_under(LightSettings::new(LightKind::Mesh), place, Some(shape))
}

#[test]
fn a_mesh_light_lights_like_a_strip_whether_closed_or_flat() {
    let strip = strip();
    for (name, shape, scale) in [
        ("closed", plate(true), DVec3::ONE),
        ("flat", plate(false), DVec3::ONE),
        (
            "flat, from behind",
            plate(false),
            DVec3::new(1.0, 1.0, -1.0),
        ),
    ] {
        let light = mesh_light(shape, scale);
        println!("{name}: {light}, strip {strip}");
        assert!(
            (light / strip - 1.0).abs() < 0.05,
            "{name}: {light}, strip {strip}"
        );
    }
}

/// Seen by the camera, a closed mesh light's outside shows its Radiance,
/// also when it is mirrored or its polygons face inwards.
#[test]
fn a_closed_mesh_light_glows_on_the_side_you_see() {
    let mut inside_out = plate(true);
    for f in &mut inside_out.faces {
        f.vertices.reverse();
    }
    let mirror = DVec3::new(-1.0, 1.0, 1.0);
    for (name, shape, scale, own_place) in [
        ("plain", plate(true), DVec3::ONE, false),
        ("mirrored light", plate(true), mirror, false),
        ("mirrored mesh", plate(true), mirror, true),
        ("inside out", inside_out, DVec3::ONE, false),
    ] {
        let mut scene = Scene::default();
        scene.new_mesh().unwrap();
        let glowing = scene.items.last_mut().unwrap();
        glowing.mesh = shape.into();
        let mut light = LightSettings::new(LightKind::Mesh);
        light.prototype = Some(glowing.id);
        light.use_prototype_transform = own_place;
        light.visible_to_camera = true;
        light.intensity = 1.0;
        light.color = [1.0; 3];
        let place = Transform {
            scale,
            ..Default::default()
        };
        if own_place {
            glowing.transform = place.clone();
        }
        scene.add_light(light, place).unwrap();
        let eye = DVec3::new(0.0, 0.0, 9.0);
        let view = View::perspective(eye, DVec3::X, DVec3::Y, -DVec3::Z, 0.01);
        let mut settings = Settings::studio(8, 8, view).with_scene_lights(&scene);
        settings.world[0].intensity = 0.0;
        settings.samples = 16;
        settings.gpu = false;
        settings.denoise = false;
        let img = render(&scene_meshes(&scene).unwrap(), &settings).unwrap();
        let middle = img.rgba[(4 * 8 + 4) * 4 + 1];
        assert!((middle - 1.0).abs() < 0.01, "{name}: {middle}");
    }
}
